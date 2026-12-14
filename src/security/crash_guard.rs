//! Crash reports must not carry secrets (`PRIV-01`, option (б), decided
//! 2026-12-06).
//!
//! The release profile is `panic = "abort"`, so every crash — a Rust panic, an
//! access violation inside a Win32 call, a fail-fast — ends in Windows Error
//! Reporting (WER). Depending on the user's diagnostic-data settings WER may
//! send a report to Microsoft, and a report can carry a memory dump of the
//! process. While the vault is unlocked that memory holds decrypted notes,
//! password input, derived keys and identity private keys.
//!
//! This module is the defence, in three layers, each covering what the one
//! before it cannot reach. ARCHITECTURE.md §6.4 ("Crash reports") has the whole
//! argument and the residual risk; `security::crash_drill` is how it is
//! proven on Windows against a real WER dump.
//!
//! 1. **On the panic path, secrets are wiped before the process ends.** A panic
//!    hook, installed only where a panic aborts (`cfg(panic = "abort")`, the
//!    release profile), runs before the abort and
//!    * wipes the application state through the **owner** registered with
//!      [`register_owner`] — the `App`, whose `zeroize_secrets` is the one list
//!      of every password buffer and every piece of decrypted content the
//!      interface holds — and drops the in-flight job result, if any;
//!    * zeroes every **registered region**: each page-locked key buffer
//!      (`security::memlock::lock_memory` registers what it locks, so every
//!      `DerivedKey` and every `RecoveryCode` is in the table for exactly its
//!      lifetime) and the Argon2id working set, wherever they are — on the
//!      worker thread included;
//!    * then hands the panic to the hook that was installed before it (the
//!      standard one, which prints the message), after which the standard
//!      library aborts exactly as it did before this module existed.
//!
//!    Nothing here catches, swallows or recovers from a panic, and nothing
//!    changes how the process ends.
//! 2. **Registered regions are excluded from WER dumps.** Every region in the
//!    table is also handed to `WerRegisterExcludedMemoryBlock`, so a dump WER
//!    writes leaves those bytes out even when it would otherwise include them
//!    (a dump that follows pointers from the stack, for instance). This also
//!    covers crashes the panic hook never sees: an access violation, a
//!    fail-fast raised by Windows itself.
//! 3. **The process asks WER to collect no heap.** [`install`] calls
//!    `WerSetFlags(WER_FAULT_REPORTING_FLAG_NOHEAP)` — "Do not collect heap
//!    information in the event of an application crash or non-response" —
//!    which reaches every allocation this process makes, including the ones no
//!    table can name: egui's text-layout cache, a `String`'s old buffer left
//!    behind by a reallocation, a payload the worker is half-way through
//!    decoding.
//!
//! **What Windows does not let an application control** — and therefore what
//! none of this can promise — is in ARCHITECTURE.md §6.4: a full or custom
//! dump an administrator configures under `LocalDumps` ("These dumps are
//! configured and controlled independently of the rest of the WER
//! infrastructure"), a dump taken from Task Manager, a debugger,
//! kernel and full-memory dumps, hibernation and the page file, and a fault
//! inside a Win32 call or a driver that corrupts memory before anything here
//! runs.
//!
//! **Mechanisms rejected**, with their reasons, are in ARCHITECTURE.md §6.4 as
//! well: `WerAddExcludedApplication` (turns crash reporting off for the
//! executable altogether — no aggregate statistics left for the publisher —
//! by writing a persistent per-user registry value outside the app, which the
//! package's registry virtualization would in any case keep away from WER),
//! and excluding whole thread stacks (it would remove the stack every crash
//! bucket is computed from).
//!
//! # The two `unsafe` operations, and why they are confined here
//!
//! Wiping from a panic hook means writing to memory the hook does not own: the
//! registered regions, through their addresses, and the registered owner,
//! through a pointer to it. Both are here and nowhere else — the owner is
//! reached through a generic trampoline ([`register_owner`]), so the code that
//! registers itself contains no `unsafe` of its own. What makes each sound
//! enough to rely on is stated at the site: a region is in the table only while
//! its owner has not freed it (deregistration happens before the free, and the
//! wipe holds the table's lock), and the owner is touched from another thread
//! only after that thread has claimed the owner's turn, which its own thread
//! must hold to touch it at all (see [`Owners`]).

use std::sync::atomic::{AtomicBool, AtomicU8, AtomicUsize, Ordering};
use std::sync::{Mutex, TryLockError};
use std::thread::ThreadId;
use std::time::{Duration, Instant};

// ── Registered regions ───────────────────────────────────────────────────────

/// How many regions the table holds at once.
///
/// The application holds far fewer page-locked buffers than this at any one
/// time: the session key, at most one key on the worker, a staged backup's key,
/// a held unlock's key, a recovery code or two and one Argon2id working set. A
/// registration past the limit is refused and the buffer simply goes
/// unregistered — layers 2 and 3 still apply to it. WER's own limit is
/// `WER_MAX_REGISTERED_ENTRIES` (512) for the whole process.
const CAPACITY: usize = 64;

/// A table of memory regions that hold secrets: what the panic hook zeroes and
/// what WER is asked to leave out of a dump.
///
/// A slot is `(address, length)`; address 0 is an empty slot. Every change is
/// made under `lock`, a spin lock held for a handful of stores, so no thread
/// can free a region while [`Registry::wipe_all`] is writing to it: the owner
/// deregisters *before* it frees (`memlock::unlock_memory` is called from the
/// key types' `Drop` before their `Box` is released), and the wipe holds the
/// lock — for good, on the crash path, so a region in the table when the wipe
/// started cannot leave it before the process ends.
pub(crate) struct Registry {
    lock: AtomicBool,
    slots: [(AtomicUsize, AtomicUsize); CAPACITY],
}

impl Registry {
    /// An empty table.
    pub(crate) const fn new() -> Self {
        Self {
            lock: AtomicBool::new(false),
            slots: [const { (AtomicUsize::new(0), AtomicUsize::new(0)) }; CAPACITY],
        }
    }

    /// Takes the lock, waiting for as long as it takes. Holders keep it for a
    /// few stores; the one holder that never lets go is the crash wipe, and a
    /// thread that waits behind it waits for a process that is about to end.
    fn acquire(&self) {
        while self
            .lock
            .compare_exchange_weak(false, true, Ordering::Acquire, Ordering::Relaxed)
            .is_err()
        {
            std::hint::spin_loop();
            std::thread::yield_now();
        }
    }

    /// Takes the lock if it comes free within `within`.
    fn acquire_within(&self, within: Duration) -> bool {
        let deadline = Instant::now() + within;
        loop {
            if self
                .lock
                .compare_exchange_weak(false, true, Ordering::Acquire, Ordering::Relaxed)
                .is_ok()
            {
                return true;
            }
            if Instant::now() >= deadline {
                return false;
            }
            std::hint::spin_loop();
            std::thread::yield_now();
        }
    }

    fn release(&self) {
        self.lock.store(false, Ordering::Release);
    }

    /// Records `len` bytes at `addr`. `false` when the region is empty or the
    /// table is full; the caller carries on either way.
    pub(crate) fn register(&self, addr: usize, len: usize) -> bool {
        if addr == 0 || len == 0 {
            return false;
        }
        self.acquire();
        let stored = self
            .slots
            .iter()
            .find(|(a, _)| a.load(Ordering::Relaxed) == 0)
            .is_some_and(|(a, l)| {
                // Length first, so a reader that sees the address sees it too.
                l.store(len, Ordering::Relaxed);
                a.store(addr, Ordering::Release);
                true
            });
        self.release();
        stored
    }

    /// Forgets the region at `addr`. `false` when it was not in the table.
    pub(crate) fn deregister(&self, addr: usize) -> bool {
        if addr == 0 {
            return false;
        }
        self.acquire();
        let found = self
            .slots
            .iter()
            .find(|(a, _)| a.load(Ordering::Relaxed) == addr)
            .is_some_and(|(a, l)| {
                a.store(0, Ordering::Release);
                l.store(0, Ordering::Relaxed);
                true
            });
        self.release();
        found
    }

    /// Zeroes every region in the table and returns how many it zeroed.
    ///
    /// `hold` keeps the lock afterwards — the crash path, where nothing may
    /// leave the table (and be freed) before the process ends. If the lock
    /// does not come free within [`WIPE_WAIT`] — a thread stopped part-way
    /// through a registration, which takes a few stores — nothing is written:
    /// a region whose owner might be freeing it is not written to.
    pub(crate) fn wipe_all(&self, hold: bool) -> usize {
        if !self.acquire_within(WIPE_WAIT) {
            return 0;
        }
        let mut wiped = 0;
        for (a, l) in &self.slots {
            let addr = a.load(Ordering::Acquire);
            if addr == 0 {
                continue;
            }
            let len = l.load(Ordering::Relaxed);
            zero_region(addr, len);
            wiped += 1;
        }
        if !hold {
            self.release();
        }
        wiped
    }

    /// Whether `addr` is in the table.
    #[cfg(test)]
    fn contains(&self, addr: usize) -> bool {
        self.slots
            .iter()
            .any(|(a, _)| a.load(Ordering::Acquire) == addr)
    }
}

/// How long the crash wipe waits for a lock someone else holds.
const WIPE_WAIT: Duration = Duration::from_millis(250);

/// Writes zeros over `len` bytes at `addr`, through volatile stores the
/// optimiser may not remove.
fn zero_region(addr: usize, len: usize) {
    let ptr = addr as *mut u8;
    for i in 0..len {
        #[allow(unsafe_code)]
        // SAFETY: `addr`/`len` come from the registry, which holds only regions
        // whose owner has not freed them: owners deregister before they free,
        // and the caller holds the registry's lock, which deregistration needs.
        // No reference to the bytes is formed — each store is a raw volatile
        // write of a `u8`, which every bit pattern of the region tolerates.
        unsafe {
            std::ptr::write_volatile(ptr.add(i), 0);
        }
    }
    std::sync::atomic::compiler_fence(Ordering::SeqCst);
}

/// The process's table.
static REGIONS: Registry = Registry::new();

/// Registers `len` bytes at `ptr` as secret: zeroed by the crash wipe and, on
/// Windows, excluded from WER reports. The caller must call
/// [`forget_secret`] with the same `ptr` **before** the memory is freed.
///
/// Best-effort and silent: a full table or a refusal from WER leaves the region
/// unregistered, and the other two layers still cover it.
pub fn register_secret(ptr: *const u8, len: usize) {
    if REGIONS.register(ptr as usize, len) {
        #[cfg(target_os = "windows")]
        exclude_from_reports(ptr, len);
    }
}

/// Forgets a region [`register_secret`] recorded. Call it before the memory is
/// freed and after it has been wiped.
pub fn forget_secret(ptr: *const u8) {
    if REGIONS.deregister(ptr as usize) {
        #[cfg(target_os = "windows")]
        include_in_reports_again(ptr);
    }
}

/// Whether `ptr` is registered right now.
#[cfg(test)]
pub(crate) fn is_registered(ptr: *const u8) -> bool {
    REGIONS.contains(ptr as usize)
}

// ── The owner: the application state ─────────────────────────────────────────

/// A type the crash wipe can clear: in the application, `App`.
pub(crate) trait CrashWipe {
    /// Wipes every secret the value holds, in place. Called at most once, on
    /// the crash path, by the thread that has claimed the owner's turn.
    fn wipe_for_crash(&mut self);
}

/// The registered owner.
#[derive(Clone, Copy)]
struct Owner {
    addr: usize,
    wipe: fn(usize),
    thread: ThreadId,
}

/// Nobody is inside the owner.
const IDLE: u8 = 0;
/// The owner's thread is inside it (a frame, a drop).
const IN_TURN: u8 = 1;
/// The crash wipe has claimed it; the owner's thread may never enter again.
const CLAIMED: u8 = 2;

/// How long the crash wipe, running on another thread, waits for the owner's
/// thread to finish the frame it is in. A frame takes milliseconds; the wait
/// is bounded so that a thread stuck inside one cannot hold the process alive.
const TURN_WAIT: Duration = Duration::from_secs(2);

/// The one owner the crash wipe may clear, and whose turn it is.
///
/// **Why a turn.** The owner lives on one thread (the `App` on the UI thread)
/// and is touched through `&mut` there. A panic on that thread can wipe it
/// directly: no other thread touches it, and at a panic point the standard
/// library leaves every data structure memory-safe. A panic on **another**
/// thread — the worker — must not write to it while its thread is part-way
/// through a frame. So the owner's thread holds the turn ([`Owners::turn`])
/// for the length of every call into the owner, and a crash wipe from another
/// thread first claims the turn between two calls, waiting at most
/// [`TURN_WAIT`]. Once claimed, the owner's thread never gets it back: it
/// parks at the start of its next call, and the process ends.
///
/// A value that is not the registered owner takes no turn — which is what
/// every `App` the test suite builds is, so the tests run exactly as before.
pub(crate) struct Owners {
    owner: Mutex<Option<Owner>>,
    /// The owner's address, readable without the lock on every frame.
    addr: AtomicUsize,
    turn: AtomicU8,
}

impl Owners {
    /// No owner.
    pub(crate) const fn new() -> Self {
        Self {
            owner: Mutex::new(None),
            addr: AtomicUsize::new(0),
            turn: AtomicU8::new(IDLE),
        }
    }

    /// Registers `owner`, from its own thread.
    pub(crate) fn register<T: CrashWipe>(&self, owner: &mut T) {
        let addr = std::ptr::from_mut(owner) as usize;
        let entry = Owner {
            addr,
            wipe: wipe_trampoline::<T>,
            thread: std::thread::current().id(),
        };
        *self
            .owner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(entry);
        self.addr.store(addr, Ordering::Release);
    }

    /// Forgets `owner` if it is the registered one. Call it inside a turn, at
    /// the start of the owner's `Drop`, so the crash wipe can never reach a
    /// value being dropped.
    pub(crate) fn forget<T>(&self, owner: &T) {
        let addr = std::ptr::from_ref(owner) as usize;
        if self
            .addr
            .compare_exchange(addr, 0, Ordering::AcqRel, Ordering::Relaxed)
            .is_ok()
        {
            *self
                .owner
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
        }
    }

    /// Takes the turn for a call into `owner`. A no-op guard for anything but
    /// the registered owner, and for a call nested inside one already holding
    /// the turn.
    pub(crate) fn turn<T>(&self, owner: &T) -> Turn<'_> {
        let addr = std::ptr::from_ref(owner) as usize;
        if addr == 0 || self.addr.load(Ordering::Acquire) != addr {
            return Turn {
                owners: self,
                held: false,
            };
        }
        match self
            .turn
            .compare_exchange(IDLE, IN_TURN, Ordering::Acquire, Ordering::Relaxed)
        {
            Ok(_) => Turn {
                owners: self,
                held: true,
            },
            Err(CLAIMED) => loop {
                // The crash wipe has the owner; the process is ending. Touch
                // nothing.
                std::thread::park();
            },
            Err(_) => Turn {
                owners: self,
                held: false,
            },
        }
    }

    /// The crash path: wipes the owner if there is one and the turn can be
    /// had. `true` when the owner was wiped.
    pub(crate) fn wipe_for_crash(&self, wait: Duration) -> bool {
        let owner = match self.owner.try_lock() {
            Ok(guard) => *guard,
            Err(TryLockError::Poisoned(p)) => *p.into_inner(),
            // Held for a store by a registration on another thread at this very
            // moment: nothing safe to do but leave the owner to layers 2 and 3.
            Err(TryLockError::WouldBlock) => return false,
        };
        let Some(owner) = owner else {
            return false;
        };
        if std::thread::current().id() == owner.thread {
            // The owner's own thread: it is inside the owner or between two
            // calls, and nothing else touches it.
            self.turn.store(CLAIMED, Ordering::Release);
        } else {
            let deadline = Instant::now() + wait;
            while self
                .turn
                .compare_exchange(IDLE, CLAIMED, Ordering::Acquire, Ordering::Relaxed)
                .is_err()
            {
                if Instant::now() >= deadline {
                    return false;
                }
                std::thread::sleep(Duration::from_millis(1));
            }
        }
        (owner.wipe)(owner.addr);
        true
    }
}

/// Calls `T::wipe_for_crash` on the owner at `addr`.
fn wipe_trampoline<T: CrashWipe>(addr: usize) {
    #[allow(unsafe_code)]
    // SAFETY: `addr` is the address `Owners::register` took from a live
    // `&mut T`, and the owner forgets itself (`Owners::forget`) inside a turn
    // at the start of its `Drop`, so it is still alive here. The caller holds
    // the claimed turn: on another thread it was taken between two calls into
    // the owner, so no `&mut T` of the owner's own thread is in use; on the
    // owner's thread any such borrow belongs to a frame that will never resume,
    // because the process aborts when this hook returns.
    let owner = unsafe { &mut *(addr as *mut T) };
    owner.wipe_for_crash();
}

/// A held (or empty) turn; dropping it gives the turn back.
pub(crate) struct Turn<'a> {
    owners: &'a Owners,
    held: bool,
}

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        if self.held {
            // Back to idle — unless the crash wipe has claimed it meanwhile,
            // which it cannot have while we hold it, so this always succeeds.
            let _ = self.owners.turn.compare_exchange(
                IN_TURN,
                IDLE,
                Ordering::Release,
                Ordering::Relaxed,
            );
        }
    }
}

/// The process's owner.
static OWNERS: Owners = Owners::new();

/// Registers the application state as the owner the crash wipe clears. Call it
/// once, on the UI thread, with the value at the address it will keep for its
/// whole life (inside eframe's `Box`).
pub(crate) fn register_owner<T: CrashWipe>(owner: &mut T) {
    OWNERS.register(owner);
}

/// Forgets the owner; see [`Owners::forget`].
pub(crate) fn forget_owner<T>(owner: &T) {
    OWNERS.forget(owner);
}

/// Takes the owner's turn; see [`Owners::turn`].
pub(crate) fn turn<T>(owner: &T) -> Turn<'static> {
    OWNERS.turn(owner)
}

// ── Installing ───────────────────────────────────────────────────────────────

/// Arms all three layers. Called first thing in `main`.
///
/// On Windows it asks WER to collect no heap for this process (layer 3). Where
/// a panic aborts — the release profile — it installs the wiping panic hook
/// (layer 1) in front of the hook already installed, which it then calls, so
/// the panic message and the abort are exactly what they were. In a build where
/// a panic unwinds (debug, test) no hook is installed: wiping keys that the
/// rest of the process would go on using after an unwind would turn a panic on
/// one thread into a save under an all-zero key on another.
pub fn install() {
    #[cfg(target_os = "windows")]
    let _ = exclude_heap_from_reports();
    // Compiled, type-checked and linted in every build; armed only where a
    // panic aborts.
    #[cfg(not(panic = "abort"))]
    let _ = wipe_for_crash;
    #[cfg(panic = "abort")]
    {
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            wipe_for_crash();
            previous(info);
        }));
    }
}

/// What the panic hook does before it hands over: the owner first — its wipe
/// drops key guards, which deregister through the table's lock — then every
/// region still in the table, keeping the lock so none leaves it.
pub fn wipe_for_crash() {
    let _ = OWNERS.wipe_for_crash(TURN_WAIT);
    let _ = REGIONS.wipe_all(true);
}

// ── Windows Error Reporting ──────────────────────────────────────────────────

/// `WerSetFlags(WER_FAULT_REPORTING_FLAG_NOHEAP)`: "Do not collect heap
/// information in the event of an application crash or non-response."
/// Process-wide, needs no rights, and changes no setting outside this process.
#[cfg(target_os = "windows")]
fn exclude_heap_from_reports() -> bool {
    use windows::Win32::System::ErrorReporting::{WerSetFlags, WER_FAULT_REPORTING_FLAG_NOHEAP};
    #[allow(unsafe_code)]
    // SAFETY: takes a flag value and no pointer; it sets this process's WER
    // registration and nothing else.
    let set = unsafe { WerSetFlags(WER_FAULT_REPORTING_FLAG_NOHEAP) };
    set.is_ok()
}

/// `WerRegisterExcludedMemoryBlock`: "Marks a memory block (that is normally
/// included by default in error reports) to be excluded from the Windows Error
/// Reporting (WER) error report." A region larger than `u32::MAX` bytes is not
/// passed (the call's size is 32-bit); nothing here is that large.
#[cfg(target_os = "windows")]
fn exclude_from_reports(ptr: *const u8, len: usize) {
    use windows::Win32::System::ErrorReporting::WerRegisterExcludedMemoryBlock;
    let Ok(size) = u32::try_from(len) else {
        return;
    };
    #[allow(unsafe_code)]
    // SAFETY: WER records the address and size; it does not read or write the
    // block now. `ptr`/`len` describe a live allocation the caller will forget
    // (`include_in_reports_again`) before freeing it.
    let _ = unsafe { WerRegisterExcludedMemoryBlock(ptr.cast(), size) };
}

/// `WerUnregisterExcludedMemoryBlock`, for a block [`exclude_from_reports`]
/// registered.
#[cfg(target_os = "windows")]
fn include_in_reports_again(ptr: *const u8) {
    use windows::Win32::System::ErrorReporting::WerUnregisterExcludedMemoryBlock;
    #[allow(unsafe_code)]
    // SAFETY: removes an entry from this process's WER registration by
    // address; it does not touch the memory.
    let _ = unsafe { WerUnregisterExcludedMemoryBlock(ptr.cast()) };
}

// ── Tests ────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    /// The wipe zeroes every registered region, and only those.
    #[test]
    fn the_wipe_zeroes_every_registered_region_and_nothing_else() {
        let table = Registry::new();
        let a = Box::new([0xAAu8; 32]);
        let b = vec![0xBBu8; 4096];
        let untouched = Box::new([0xCCu8; 32]);
        assert!(table.register(a.as_ptr() as usize, a.len()));
        assert!(table.register(b.as_ptr() as usize, b.len()));
        assert_eq!(table.wipe_all(false), 2);
        assert!(a.iter().all(|&x| x == 0), "a registered key survived");
        assert!(b.iter().all(|&x| x == 0), "a registered buffer survived");
        assert!(
            untouched.iter().all(|&x| x == 0xCC),
            "memory nobody registered was written"
        );
        assert!(table.deregister(a.as_ptr() as usize));
        assert!(table.deregister(b.as_ptr() as usize));
    }

    /// A region is in the table from registration to deregistration, and a
    /// deregistered region is never written by a later wipe.
    #[test]
    fn a_deregistered_region_is_left_alone() {
        let table = Registry::new();
        let key = Box::new([7u8; 32]);
        let addr = key.as_ptr() as usize;
        assert!(table.register(addr, 32));
        assert!(table.contains(addr));
        assert!(table.deregister(addr));
        assert!(!table.contains(addr));
        assert!(!table.deregister(addr), "deregistered twice");
        assert_eq!(table.wipe_all(false), 0);
        assert!(key.iter().all(|&x| x == 7));
    }

    /// An empty region and a null address are refused, and a full table
    /// refuses the next registration instead of overwriting a slot.
    #[test]
    fn a_full_table_refuses_rather_than_overwrites() {
        let table = Registry::new();
        assert!(!table.register(0, 32));
        assert!(!table.register(0x1000, 0));
        let buffers: Vec<Box<[u8; 8]>> = (0..=CAPACITY).map(|_| Box::new([1u8; 8])).collect();
        for (i, buf) in buffers.iter().enumerate() {
            let stored = table.register(buf.as_ptr() as usize, buf.len());
            assert_eq!(stored, i < CAPACITY, "slot {i}");
        }
        assert_eq!(table.wipe_all(false), CAPACITY);
        assert!(
            buffers[CAPACITY].iter().all(|&x| x == 1),
            "the refused region was wiped"
        );
        for buf in &buffers[..CAPACITY] {
            assert!(buf.iter().all(|&x| x == 0));
            assert!(table.deregister(buf.as_ptr() as usize));
        }
    }

    /// On the crash path the wipe keeps the lock: a region in the table cannot
    /// be deregistered — and so cannot be freed — before the process ends.
    #[test]
    fn the_crash_wipe_keeps_the_table_shut() {
        let table = Registry::new();
        let key = Box::new([9u8; 32]);
        assert!(table.register(key.as_ptr() as usize, 32));
        assert_eq!(table.wipe_all(true), 1);
        assert!(
            !table.acquire_within(Duration::from_millis(20)),
            "the table came open again after the crash wipe"
        );
        // A second wipe cannot get the lock either, and writes nothing.
        assert_eq!(table.wipe_all(true), 0);
    }

    /// A wipe that cannot get the lock writes nothing.
    #[test]
    fn a_wipe_that_cannot_lock_the_table_writes_nothing() {
        let table = Registry::new();
        let key = Box::new([5u8; 32]);
        assert!(table.register(key.as_ptr() as usize, 32));
        table.acquire();
        assert_eq!(table.wipe_all(false), 0);
        assert!(key.iter().all(|&x| x == 5));
        table.release();
        assert!(table.deregister(key.as_ptr() as usize));
    }

    /// A test owner: a secret, and a count of how often it was wiped.
    struct Holder {
        secret: String,
        wiped: u32,
    }

    impl CrashWipe for Holder {
        fn wipe_for_crash(&mut self) {
            use zeroize::Zeroize;
            self.secret.zeroize();
            self.wiped += 1;
        }
    }

    /// On the owner's own thread the crash wipe clears it at once — even from
    /// inside a turn, which is where a panic in a frame happens.
    #[test]
    fn the_owner_is_wiped_on_its_own_thread_even_inside_a_turn() {
        let owners = Owners::new();
        let mut holder = Box::new(Holder {
            secret: "correct horse".to_owned(),
            wiped: 0,
        });
        owners.register(&mut *holder);
        let turn = owners.turn(&*holder);
        assert!(turn.held);
        assert!(owners.wipe_for_crash(Duration::ZERO));
        std::mem::forget(turn); // the frame that held it never resumes
        assert!(holder.secret.is_empty());
        assert_eq!(holder.wiped, 1);
        assert_eq!(owners.turn.load(Ordering::Relaxed), CLAIMED);
    }

    /// A test owner shared between two threads: the secret behind a lock, so
    /// the thread that holds the turn can read it while another wipes it.
    struct SharedHolder {
        secret: Mutex<String>,
        wiped: AtomicU8,
    }

    impl CrashWipe for SharedHolder {
        fn wipe_for_crash(&mut self) {
            use zeroize::Zeroize;
            self.secret.lock().unwrap().zeroize();
            self.wiped.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// From another thread the wipe waits for the owner's turn to end, and
    /// takes it then — never while the owner's thread is inside it.
    #[test]
    fn another_thread_waits_for_the_turn_and_then_wipes() {
        let owners: &'static Owners = Box::leak(Box::new(Owners::new()));
        let holder: &'static mut SharedHolder = Box::leak(Box::new(SharedHolder {
            secret: Mutex::new("battery staple".to_owned()),
            wiped: AtomicU8::new(0),
        }));
        owners.register(holder);
        let holder: &'static SharedHolder = holder;
        let turn = owners.turn(holder);
        assert!(turn.held);
        let crasher = std::thread::spawn(move || owners.wipe_for_crash(Duration::from_secs(5)));
        std::thread::sleep(Duration::from_millis(50));
        assert!(!crasher.is_finished(), "the wipe did not wait for the turn");
        assert_eq!(*holder.secret.lock().unwrap(), "battery staple");
        drop(turn);
        assert!(crasher.join().unwrap(), "the wipe did not take the turn");
        assert_eq!(owners.turn.load(Ordering::Relaxed), CLAIMED);
        assert!(holder.secret.lock().unwrap().is_empty());
        assert_eq!(holder.wiped.load(Ordering::Relaxed), 1);
    }

    /// From another thread, a turn that never ends is waited for no longer
    /// than the bound, and the owner is then left alone.
    #[test]
    fn a_turn_that_never_ends_is_not_waited_for_forever() {
        let owners = Owners::new();
        let mut holder = Box::new(Holder {
            secret: "kept".to_owned(),
            wiped: 0,
        });
        owners.register(&mut *holder);
        let turn = owners.turn(&*holder);
        assert!(turn.held);
        let started = Instant::now();
        let wiped = std::thread::scope(|s| {
            s.spawn(|| owners.wipe_for_crash(Duration::from_millis(30)))
                .join()
                .unwrap()
        });
        assert!(!wiped);
        assert!(started.elapsed() < Duration::from_secs(5));
        drop(turn);
        assert_eq!(holder.secret, "kept");
        assert_eq!(holder.wiped, 0);
    }

    /// Anything that is not the registered owner takes no turn and is never
    /// wiped — every `App` the test suite builds — and a forgotten owner is
    /// out of the wipe's reach.
    #[test]
    fn only_the_registered_owner_takes_turns_or_is_wiped() {
        let owners = Owners::new();
        let mut stranger = Box::new(Holder {
            secret: "stranger".to_owned(),
            wiped: 0,
        });
        assert!(!owners.turn(&*stranger).held);
        assert!(!owners.wipe_for_crash(Duration::ZERO));
        owners.register(&mut *stranger);
        {
            let outer = owners.turn(&*stranger);
            assert!(outer.held);
            assert!(
                !owners.turn(&*stranger).held,
                "a nested call took the turn twice"
            );
        }
        assert_eq!(owners.turn.load(Ordering::Relaxed), IDLE);
        owners.forget(&*stranger);
        assert!(!owners.turn(&*stranger).held);
        assert!(!owners.wipe_for_crash(Duration::ZERO));
        assert_eq!(stranger.secret, "stranger");
    }

    /// The process-wide functions reach the process-wide table.
    #[test]
    fn a_registered_secret_is_in_the_process_table_until_forgotten() {
        let key = Box::new([3u8; 32]);
        register_secret(key.as_ptr(), key.len());
        // The table is shared with every other test running now; it holds far
        // more slots than they can fill at once, so a refusal here is a bug.
        assert!(is_registered(key.as_ptr()));
        forget_secret(key.as_ptr());
        assert!(!is_registered(key.as_ptr()));
    }

    /// On Windows the process really is registered with WER: the heap flag is
    /// set, and a block is accepted for exclusion and released again.
    #[cfg(target_os = "windows")]
    #[test]
    fn windows_error_reporting_accepts_the_registration() {
        use windows::Win32::Foundation::HANDLE;
        use windows::Win32::System::ErrorReporting::{
            WerGetFlags, WerRegisterExcludedMemoryBlock, WerUnregisterExcludedMemoryBlock,
            WER_FAULT_REPORTING_FLAG_NOHEAP,
        };
        assert!(exclude_heap_from_reports(), "WerSetFlags refused NOHEAP");
        #[allow(unsafe_code)]
        // SAFETY: the pseudo-handle of the current process, which needs no
        // closing; the calls take plain values and an address they record.
        unsafe {
            let me = HANDLE(winapi::um::processthreadsapi::GetCurrentProcess() as isize);
            let flags = WerGetFlags(me).expect("WerGetFlags");
            assert!(
                flags.0 & WER_FAULT_REPORTING_FLAG_NOHEAP.0 != 0,
                "NOHEAP is not among this process's WER flags: {:#x}",
                flags.0
            );
            let block = Box::new([0u8; 64]);
            WerRegisterExcludedMemoryBlock(block.as_ptr().cast(), 64)
                .expect("WerRegisterExcludedMemoryBlock");
            WerUnregisterExcludedMemoryBlock(block.as_ptr().cast())
                .expect("WerUnregisterExcludedMemoryBlock");
        }
    }
}
