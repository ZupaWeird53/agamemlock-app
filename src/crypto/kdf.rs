//! Argon2id key derivation.
//!
//! Derives a 32-byte key from a master password, a per-vault salt, and the cost
//! parameters the container being opened carries. Salt must be 32 bytes of
//! `OsRng` output (never reused, never timestamp).
//!
//! The derived key is returned in a [`DerivedKey`] guard that pins its pages
//! with `VirtualLock` (F16) so the key is never swapped to disk, and zeroizes
//! then unlocks them on drop.
//!
//! A derivation owns a second buffer, far larger and not locked: the Argon2id
//! working set, 256 MiB at the default profile. [`Argon2Arena`] is it. The
//! crate's own `zeroize` feature does not reach that array (`M-01`, `P-06`), so
//! this module allocates it, hands it to the crate through
//! `hash_password_into_with_memory`, and wipes it on the way out of
//! [`derive_key`] — on every exit path, because a guard's `Drop` is what does
//! it. Nothing in `vendor/` is modified for this; the entry point is one the
//! crate already publishes.
//!
//! ## The cost belongs to the file, not to the build
//!
//! The three Argon2id costs were compile-time constants, and that was a one-way
//! door. Raising the cost — the one lever that keeps a twenty-year product ahead
//! of the hardware guessing at its passwords — changes the key derived from
//! every password, so every file already written becomes unopenable by the build
//! that could afford the new cost. With the cost compiled in, the only way
//! forward was to break the format again.
//!
//! So the cost is carried *by the container*: [`KdfParams`] is read out of the
//! header and handed to [`derive_key`], and nothing here asks what this build
//! was compiled with. [`KdfParams::DEFAULT`] is the profile every write path in
//! this build uses — it is a default, not a constant the reader consults — and a
//! future build may raise it without any file written under the old one becoming
//! unreadable.
//!
//! [`KdfParams::algorithm`] exists for the same reason one layer up: Argon2id is
//! the only legal value today, and the field is what lets the algorithm itself be
//! replaced later without a second format break.
//!
//! ## Why the ranges are a resource-exhaustion control
//!
//! Parameters have to be read before the header HMAC can be verified: verifying
//! it needs a key, and deriving that key needs the parameters. That is not a
//! confidentiality problem — tampered parameters derive a different key and the
//! HMAC then fails — but it does mean a hostile file gets to name a memory cost
//! before anything has authenticated it. [`KdfParams::validate`] bounds what may
//! be named, and [`derive_key`] runs it **before** the memory pre-flight, which
//! is itself before Argon2id's own allocation. `vault::format::parse_header`
//! applies the same bounds a layer earlier, so an out-of-range file is refused as
//! a malformed container rather than reaching a derivation at all.

use argon2::{Algorithm, Argon2, Block, Params, Version};
use hkdf::Hkdf;
use hmac::{Hmac, Mac};
use sha2::Sha256;
use zeroize::{Zeroize, Zeroizing};

use crate::crypto::recovery_code::RecoveryCode;
use crate::security::memlock::{lock_memory, unlock_memory};

type HmacSha256 = Hmac<Sha256>;

const OUTPUT_LEN: usize = 32;

/// Which algorithm derived a file's key.
///
/// One variant, and deliberately an enum rather than a bare byte. Argon2id is
/// the only legal value today; the type is what makes replacing it later a
/// matter of adding a variant — a compile error at every `match` until each has
/// decided what the new algorithm means — rather than a second format break.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KdfAlgorithm {
    /// Argon2id, version 0x13.
    Argon2id,
}

impl KdfAlgorithm {
    /// The byte that names Argon2id in a container header.
    ///
    /// `0x01`, not `0x00`: a zeroed byte must not name a known algorithm, so a
    /// header of zeros is refused on this field exactly as it is on the magic.
    pub const ARGON2ID_ID: u8 = 0x01;

    /// The byte this algorithm is written as.
    #[must_use]
    pub const fn id(self) -> u8 {
        match self {
            Self::Argon2id => Self::ARGON2ID_ID,
        }
    }

    /// The algorithm `id` names, or `None` if this build does not know it.
    ///
    /// `None` is a malformed container, never an authentication failure — see
    /// `vault::format::parse_header`.
    #[must_use]
    pub const fn from_id(id: u8) -> Option<Self> {
        match id {
            Self::ARGON2ID_ID => Some(Self::Argon2id),
            _ => None,
        }
    }

    /// The `argon2` crate's name for this algorithm.
    const fn as_argon2(self) -> Algorithm {
        match self {
            Self::Argon2id => Algorithm::Argon2id,
        }
    }
}

/// The key-derivation cost a container was written under.
///
/// Carried in the header and read back from it on every unlock. Nothing in this
/// module consults a compile-time cost; [`Self::DEFAULT`] is what write paths
/// *choose*, not what read paths *assume*.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KdfParams {
    pub algorithm: KdfAlgorithm,
    /// Memory cost, in KiB.
    pub m_cost: u32,
    /// Time cost, in iterations.
    pub t_cost: u32,
    /// Degree of parallelism, in lanes.
    pub p_cost: u32,
}

impl KdfParams {
    /// Smallest memory cost a container may declare: 64 MiB.
    ///
    /// The floor is a security floor, not a parsing convenience. 64 MiB cost one
    /// guess ~140 ms in a release build on a 4-core 2.8 GHz machine — an order of
    /// magnitude cheaper than the documentation long claimed for it, and cheap
    /// enough to be worth an attacker's while. It is where this product's own
    /// cost used to sit, so it is the lowest figure a file is allowed to ask to
    /// be read under; nothing weaker will ever be accepted.
    pub const MIN_M_COST: u32 = 64 * 1024;

    /// Largest memory cost a container may declare: 1 GiB.
    ///
    /// The ceiling is the resource-exhaustion control. The parameters are read
    /// before the header HMAC can be verified, so a hostile file gets to name a
    /// figure before anything has authenticated it; without a ceiling it could
    /// name 4 TiB and the allocation would either fail the process outright — the
    /// release profile sets `panic = "abort"` — or thrash the machine. 1 GiB is
    /// four times the current cost, so it leaves room for a decade of raises,
    /// while being a number any machine that can run this application can refuse
    /// politely.
    pub const MAX_M_COST: u32 = 1024 * 1024;

    /// Smallest time cost a container may declare.
    pub const MIN_T_COST: u32 = 1;

    /// Largest time cost a container may declare.
    ///
    /// Iterations are the cheap lever and the one that scales an attacker's
    /// hardware right along with the defender's, so there is no reason for a file
    /// to name a large one — and a large one is a wall-clock denial of service on
    /// the unlock path, which a ceiling on memory alone would not catch.
    pub const MAX_T_COST: u32 = 10;

    /// Smallest parallelism a container may declare.
    pub const MIN_P_COST: u32 = 1;

    /// Largest parallelism a container may declare.
    pub const MAX_P_COST: u32 = 8;

    /// The profile every write path in this build uses: m = 256 MiB, t = 3,
    /// p = 4.
    ///
    /// Memory is the lever, not iterations. Both buy the same wall-clock — t=15
    /// at 64 MiB measures the same ~580 ms as t=3 at 256 MiB — but only memory
    /// raises the *area* cost of a guess, which is what denies a GPU or an ASIC
    /// the parallelism that makes them worth building.
    ///
    /// Raising this is no longer a format-breaking change, which is the whole
    /// point of the field it is written into: a file carries the cost it was
    /// written under, so a build that raises this default still opens every file
    /// written before the raise. What it does change is [`KAT_EXPECTED_KEY`],
    /// which is the Known-Answer Test *for this profile* — and that vector is
    /// regenerated only alongside a deliberate, documented change to these three
    /// numbers, never to make a failing test pass.
    pub const DEFAULT: Self = Self {
        algorithm: KdfAlgorithm::Argon2id,
        m_cost: 262_144, // 256 MiB
        t_cost: 3,
        p_cost: 4,
    };

    /// Whether every cost is inside the accepted range.
    ///
    /// The algorithm is not checked here: it is a [`KdfAlgorithm`], so this build
    /// knows it by construction. An unknown *byte* is refused where bytes are
    /// read, by [`KdfAlgorithm::from_id`].
    #[must_use]
    pub const fn in_range(&self) -> bool {
        self.m_cost >= Self::MIN_M_COST
            && self.m_cost <= Self::MAX_M_COST
            && self.t_cost >= Self::MIN_T_COST
            && self.t_cost <= Self::MAX_T_COST
            && self.p_cost >= Self::MIN_P_COST
            && self.p_cost <= Self::MAX_P_COST
    }

    /// [`Self::in_range`] as the error the derivation reports.
    ///
    /// # Errors
    /// Returns a message naming the three costs when any is out of range.
    pub fn validate(&self) -> Result<(), String> {
        if self.in_range() {
            return Ok(());
        }
        Err(format!(
            "Argon2id cost parameters out of range: m={}, t={}, p={}",
            self.m_cost, self.t_cost, self.p_cost
        ))
    }

    /// How much memory one derivation under these parameters needs, in bytes.
    ///
    /// Computed from [`Self::m_cost`] rather than written out again, so the
    /// pre-flight and the parameter it checks cannot disagree.
    #[must_use]
    pub const fn memory_bytes(&self) -> usize {
        self.m_cost as usize * 1024
    }

    /// The same figure as a human-readable approximation, for the message the
    /// user sees.
    #[must_use]
    pub const fn memory_mib(&self) -> usize {
        self.memory_bytes() / (1024 * 1024)
    }
}

/// The default profile has to be a profile a container may declare, or this
/// build could write files it would then refuse to read.
const _: () = assert!(KdfParams::DEFAULT.in_range());

const ENC_SUBKEY_LABEL: &[u8] = b"agamemlock-enc-key-v1";
const MAC_SUBKEY_LABEL: &[u8] = b"agamemlock-mac-key-v1";

/// HKDF `info` for the TPM-bound encryption key.
///
/// One of the two second-secret labels, written here beside the other so the
/// pair can be read — and tested — together. See [`RECOVERY_MIX_INFO`].
const TPM_MIX_INFO: &[u8] = b"agamemlock-tpm-enc-v4";

/// HKDF `info` for the recovery-code mix.
///
/// SECURITY — why the two labels are deliberately unalike. Both mix a second
/// 32-or-16-byte secret into password-derived key material with HKDF-SHA256
/// over the vault UUID, and the two secrets must never be substitutable for one
/// another: a container is either hardware-bound or recovery-code protected and
/// can never be both (`vault::format::build_header` refuses to write one that
/// claims both, and `parse_header` refuses to read one). The labels are what
/// makes a mix under one unusable as a mix under the other, so they share no
/// prefix beyond the product name and neither is a prefix of the other —
/// pinned by `the_two_second_secret_labels_cannot_be_mistaken_for_each_other`.
const RECOVERY_MIX_INFO: &[u8] = b"agamemlock-recovery-code-master-v1";

/// A 32-byte master key held in memory-locked, zeroize-on-drop storage.
///
/// The bytes live in a heap allocation so their address stays stable when the
/// guard is moved — the `VirtualLock` taken at construction always refers to
/// the same pages that are released on drop.
///
/// Drop order is: zeroize the bytes, then `VirtualUnlock` the pages.
pub struct DerivedKey {
    key: Box<Zeroizing<[u8; OUTPUT_LEN]>>,
}

impl DerivedKey {
    /// Allocates a zeroed, memory-locked key buffer ready to be filled in place.
    fn locked_zeroed() -> Self {
        let key = Box::new(Zeroizing::new([0u8; OUTPUT_LEN]));
        lock_memory((**key).as_ptr(), OUTPUT_LEN);
        Self { key }
    }
}

impl Drop for DerivedKey {
    fn drop(&mut self) {
        let ptr = (**self.key).as_ptr();
        (**self.key).zeroize();
        unlock_memory(ptr, OUTPUT_LEN);
    }
}

impl std::ops::Deref for DerivedKey {
    type Target = [u8; OUTPUT_LEN];

    fn deref(&self) -> &Self::Target {
        &self.key
    }
}

impl std::ops::DerefMut for DerivedKey {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.key
    }
}

impl AsRef<[u8]> for DerivedKey {
    fn as_ref(&self) -> &[u8] {
        &self.key[..]
    }
}

/// The Argon2id working set — the block array a derivation grows the key in —
/// owned by this module so that it is wiped rather than dropped intact
/// (`P-06`).
///
/// At the default profile this is **256 MiB**, and until this guard existed it
/// was the largest un-wiped secret this application left behind. `argon2`'s
/// `zeroize` feature (`M-01`) reaches the 64-byte initial hash and, in
/// `finalize`, the 1024-byte final block and its byte rendering — and nothing
/// else. [`Argon2::hash_password_into`] allocates the array as a plain
/// `Vec<Block>`, the feature gives `Block` a `Zeroize` impl, and **nothing in
/// the crate ever calls it on that vector**, so the array went back to the
/// allocator with its contents intact. That matters concretely: the last block
/// of each lane is inside it, and the pre-image the feature *does* wipe is the
/// XOR of exactly those blocks — so freed memory still carried material this
/// vault's key could be recomputed from.
///
/// The crate already exposes the way out, so **nothing in `vendor/` is
/// touched**: [`Argon2::hash_password_into_with_memory`] takes its backing
/// store from the caller. This is that buffer, and its [`Drop`] wipes it.
///
/// **Why a guard type rather than a wipe at the end of [`derive_key`].** A wipe
/// written as a statement is a wipe the next early return skips. `Drop` is taken
/// on every exit from the scope that owns it: the error path, the `?` above it,
/// and a derivation whose result nobody ends up wanting — a cancelled `jobs`
/// task still *leaves* `derive_key`, and leaving is all that is needed.
///
/// **It is not a second lifetime for the same material.** The crate is handed
/// this buffer instead of allocating one of its own, so there is one array,
/// owned here, rather than one here and one inside the crate.
///
/// **Not memory-locked**, deliberately. `VirtualLock` over a quarter of a
/// gigabyte is `M-01`'s own option B, declined there because it is aggressive
/// against the per-process working-set limit and an unlock that fails for want
/// of locked pages is a worse failure than this one. These pages are wiped and
/// still pageable; ARCHITECTURE.md §6.4 and §9 say exactly that.
struct Argon2Arena {
    blocks: Vec<Block>,
}

impl Argon2Arena {
    /// Allocates `block_count` zeroed 1 KiB blocks.
    ///
    /// The same allocation the crate used to make for itself, from the same
    /// figure: `block_count` is read off the [`Params`] the derivation will run
    /// under, which is what `fill_blocks` requires and refuses to run without.
    /// So the memory pre-flight standing in front of it still describes what is
    /// about to be asked for.
    ///
    /// `None` when the allocator refuses (`BUG-29`). The pre-flight lets go of
    /// its probe before this asks, so another program can take the memory in
    /// between; `vec!` would then abort the process, which is the very thing
    /// [`ensure_memory_available`] is there to prevent.
    ///
    /// `PRIV-01`: the array is registered with the crash guard for its whole
    /// life — zeroed by the panic wipe, left out of a Windows crash report — and
    /// forgotten in [`Drop`] after the wipe, before the free. It is not page
    /// locked (above), so it registers directly rather than through
    /// `memlock::lock_memory`.
    fn zeroed(block_count: usize) -> Option<Self> {
        let mut blocks: Vec<Block> = Vec::new();
        blocks.try_reserve_exact(block_count).ok()?;
        blocks.resize(block_count, Block::default());
        let arena = Self { blocks };
        crate::security::crash_guard::register_secret(
            arena.blocks.as_ptr().cast(),
            std::mem::size_of_val(arena.blocks.as_slice()),
        );
        Some(arena)
    }

    /// The backing store, for the crate to fill.
    fn blocks_mut(&mut self) -> &mut [Block] {
        &mut self.blocks
    }

    /// Zeroizes every block.
    ///
    /// `Block`'s `Zeroize` impl is the crate's own — the one the `zeroize`
    /// feature adds and nothing in the crate calls. It writes through
    /// `zeroize`, so the stores are volatile and the optimiser may not drop
    /// them as dead writes to memory that is about to be freed.
    fn wipe(&mut self) {
        for block in &mut self.blocks {
            block.zeroize();
        }
    }

    /// One `u64` out of every [`WIPE_PROBE_STRIDE_BLOCKS`] blocks: how many were
    /// sampled, and how many of those were non-zero.
    ///
    /// A sample rather than a sweep, because this runs inside [`Drop`] on every
    /// derivation a test build makes and a full scan of 32 Mi words would be a
    /// tax on the whole suite. It is spread across the entire arena, one word
    /// per 4 KiB page, which is what makes "non-zero before, zero after" a
    /// statement about the array and not about its first block.
    #[cfg(test)]
    fn nonzero_probe(&self) -> (usize, usize) {
        let mut samples = 0usize;
        let mut nonzero = 0usize;
        for block in self.blocks.iter().step_by(WIPE_PROBE_STRIDE_BLOCKS) {
            samples += 1;
            nonzero += usize::from(block.as_ref()[0] != 0);
        }
        (samples, nonzero)
    }
}

impl Drop for Argon2Arena {
    fn drop(&mut self) {
        #[cfg(test)]
        let (samples, nonzero_before) = self.nonzero_probe();
        self.wipe();
        crate::security::crash_guard::forget_secret(self.blocks.as_ptr().cast());
        #[cfg(test)]
        {
            let (_, nonzero_after) = self.nonzero_probe();
            LAST_ARENA_WIPE.with(|seen| {
                seen.set(Some(ArenaWipe {
                    samples,
                    nonzero_before,
                    nonzero_after,
                }));
            });
        }
    }
}

/// How far apart [`Argon2Arena::nonzero_probe`] samples: one word per 4 KiB.
#[cfg(test)]
const WIPE_PROBE_STRIDE_BLOCKS: usize = 4;

/// What one [`Argon2Arena`] wipe saw, as [`Argon2Arena::nonzero_probe`]
/// sampled it either side of the wipe.
#[cfg(test)]
#[derive(Clone, Copy, Debug)]
struct ArenaWipe {
    /// How many words the probe sampled. Zero would make the rest vacuous.
    samples: usize,
    /// How many of them held something before the wipe.
    nonzero_before: usize,
    /// How many of them still held something after it.
    nonzero_after: usize,
}

#[cfg(test)]
thread_local! {
    /// The last arena wipe on this thread, so a test can see that the real
    /// buffer of a real derivation was wiped before it was freed.
    ///
    /// Private to this file: `mod tests` below is a child of this module, which
    /// is the whole audience. It is not a `pub(crate)` test-only door and does
    /// not belong in `release::TEST_ONLY_DOORS`.
    ///
    /// Per thread, because tests run in parallel. Reading it takes it, so one
    /// test cannot be handed another's observation.
    static LAST_ARENA_WIPE: std::cell::Cell<Option<ArenaWipe>> =
        const { std::cell::Cell::new(None) };
}

/// Takes the last [`Argon2Arena`] wipe observed on this thread, if any.
#[cfg(test)]
fn take_arena_wipe_on_this_thread() -> Option<ArenaWipe> {
    LAST_ARENA_WIPE.with(std::cell::Cell::take)
}

/// A pair of independent 32-byte subkeys: `(encryption_key, mac_key)`.
pub type Subkeys = (Zeroizing<[u8; 32]>, Zeroizing<[u8; 32]>);

/// Derives an encryption key from `password` and `salt`, under `kdf`.
///
/// The returned key's pages are locked into RAM for its lifetime.
///
/// SECURITY — the order of the first two statements is the whole of the
/// resource-exhaustion control, and it is pinned by
/// `the_probe_guards_the_only_derivation`. `kdf` may have come out of a file
/// this process did not write and has not yet authenticated, so the costs are
/// bounded *first*, and the memory pre-flight — which asks the allocator for
/// the figure they name — runs only once they are inside the accepted range.
/// Argon2id's own allocation is last.
///
/// # Errors
/// Returns an error string if `kdf` names a cost outside the accepted range, if
/// the memory it needs cannot be obtained, or if Argon2id fails.
pub fn derive_key(password: &[u8], salt: &[u8; 32], kdf: &KdfParams) -> Result<DerivedKey, String> {
    kdf.validate()?;
    ensure_memory_available(kdf)?;

    let params = Params::new(kdf.m_cost, kdf.t_cost, kdf.p_cost, Some(OUTPUT_LEN))
        .map_err(|e| format!("Argon2 params error: {e}"))?;

    let argon2 = Argon2::new(kdf.algorithm.as_argon2(), Version::V0x13, params);

    let mut key = DerivedKey::locked_zeroed();

    // SECURITY (`P-06`) — the 256 MiB working set is this function's own
    // allocation, handed to the crate, and wiped here. The crate's `zeroize`
    // feature does not reach it (see `Argon2Arena`), and `Drop` is what covers
    // every exit path, the error one below included. The explicit `drop` is
    // there so that the wipe also precedes the key being returned, rather than
    // trailing the end of the scope.
    let blocks = argon2.params().block_count();
    let mut arena = Argon2Arena::zeroed(blocks).ok_or_else(|| not_enough_memory(kdf))?;
    let outcome = argon2.hash_password_into_with_memory(
        password,
        salt.as_ref(),
        &mut key[..],
        arena.blocks_mut(),
    );
    drop(arena);
    outcome.map_err(|e| format!("Argon2id derivation failed: {e}"))?;

    #[cfg(test)]
    DERIVATIONS.with(|n| n.set(n.get() + 1));

    Ok(key)
}

#[cfg(test)]
thread_local! {
    /// How many Argon2id derivations this thread has run — so a test can pin
    /// how many an operation costs. Per thread, because tests run in parallel
    /// and each drives its work on its own thread.
    static DERIVATIONS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The number of derivations [`derive_key`] has run on this thread.
#[cfg(test)]
#[allow(dead_code)] // the decryptor compiles this file and counts nothing
pub(crate) fn derivations_on_this_thread() -> usize {
    DERIVATIONS.with(std::cell::Cell::get)
}

/// Checks that the memory `kdf` names can actually be obtained, before Argon2id
/// tries.
///
/// SECURITY / RELIABILITY — why this exists. `argon2` allocates its memory block
/// through the ordinary allocator, and a failure to allocate a quarter of a
/// gigabyte is not an error it can return: it is an allocation failure, and the
/// release profile sets `panic = "abort"`. On a constrained machine, a fragmented
/// address space, or one running other heavy applications, the process would
/// simply **vanish** — on the unlock path, with nothing printed anywhere the
/// user could see it.
///
/// So the allocation is attempted here first, where it *can* fail politely.
///
/// * **Cheap.** `try_reserve_exact` asks the allocator for the block without
///   writing a byte of it, so no page is faulted in. It costs a syscall.
/// * **Holds nothing.** The probe is dropped on the next line, before the real
///   allocation is attempted. It is a question, not a reservation.
/// * **Both shipping architectures.** `x86_64-pc-windows-msvc` and
///   `aarch64-pc-windows-msvc` are the same code path; nothing here is
///   architecture-specific.
/// * **A platform where it means nothing.** Linux overcommits by default, so a
///   reservation succeeds whether or not the memory exists and the check passes
///   vacuously — it is a no-op there rather than a false negative, which is the
///   right direction. Windows does not overcommit: a commit beyond the system
///   commit limit fails, which is exactly the case this is here to catch, and
///   which is the platform AgamemLock ships on.
///
/// * **The figure is the file's, not the build's.** The container being opened
///   declares what its key was derived under, so the message names what *this*
///   vault needs rather than a number compiled in here. A file written under a
///   future, higher cost that this machine cannot afford says so in its own
///   terms.
///
/// # Errors
/// Returns a message naming the approximate requirement, for the UI to show.
pub fn ensure_memory_available(kdf: &KdfParams) -> Result<(), String> {
    #[cfg(test)]
    if REFUSE_MEMORY.with(std::cell::Cell::get) {
        return Err(not_enough_memory(kdf));
    }
    let mut probe: Vec<u8> = Vec::new();
    let outcome = probe.try_reserve_exact(kdf.memory_bytes());
    drop(probe);
    outcome.map_err(|_| not_enough_memory(kdf))
}

/// What the user is told when `kdf`'s memory cannot be had.
///
/// One function, because it has two callers that mean one thing — the
/// pre-flight above, and the allocation it stands in front of — and because
/// [`known_answers`] tells a shortage of memory from a wrong answer by it.
fn not_enough_memory(kdf: &KdfParams) -> String {
    let memory_mib = kdf.memory_mib();
    format!(
        "Not enough memory to unlock. AgamemLock needs about {memory_mib} MiB free to \
         derive the vault key. Close some applications and try again."
    )
}

#[cfg(test)]
thread_local! {
    /// Tests only: makes [`ensure_memory_available`] answer as a machine that
    /// is out of memory does. No test can bring that about for real — Linux
    /// overcommits, and a Windows runner has the memory. Private to this file,
    /// and per thread, so it cannot reach a test running beside it.
    static REFUSE_MEMORY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Derives two independent subkeys from the master key via HMAC-SHA256
/// domain separation: one for AEAD encryption, one for the header HMAC.
///
/// The raw Argon2id output is never used directly as a cryptographic key —
/// this ensures the cipher key and the MAC key are never the same bytes.
///
/// # Errors
/// Returns an error string if HMAC initialisation fails.
pub fn derive_subkeys(master: &DerivedKey) -> Result<Subkeys, String> {
    let enc = hmac_subkey(&master[..], ENC_SUBKEY_LABEL)?;
    let mac = hmac_subkey(&master[..], MAC_SUBKEY_LABEL)?;
    Ok((enc, mac))
}

/// Derives a 32-byte TPM-bound encryption key by mixing the Argon2id `enc_subkey`
/// with the TPM-sealed `supplement` via HKDF-SHA256.
///
/// - IKM  = enc_subkey (32 bytes) || supplement (32 bytes)
/// - Salt = vault_uuid (16 bytes)
/// - Info = b"agamemlock-tpm-enc-v4"
///
/// The 64-byte IKM concatenation is zeroized before return in all code paths.
///
/// # Errors
/// Returns an error string if HKDF expand fails.
pub fn derive_tpm_enc_key(
    enc_subkey: &[u8; 32],
    supplement: &[u8; 32],
    vault_uuid: &[u8; 16],
) -> Result<DerivedKey, String> {
    // Build IKM = enc_subkey || supplement (64 bytes)
    let mut ikm = Zeroizing::new([0u8; 64]);
    ikm[..32].copy_from_slice(enc_subkey.as_ref());
    ikm[32..].copy_from_slice(supplement.as_ref());

    let hk = Hkdf::<Sha256>::new(Some(vault_uuid.as_ref()), ikm.as_ref());
    // ikm is zeroized when this block ends (Zeroizing<[u8;64]> Drop)

    let mut out = DerivedKey::locked_zeroed();
    hk.expand(TPM_MIX_INFO, &mut out[..])
        .map_err(|e| format!("HKDF expand failed: {e}"))?;

    Ok(out)
}

/// Mixes a backup's [`RecoveryCode`] into the Argon2id `master` key, producing
/// the master key the subkey split then runs on.
///
/// - IKM  = master (32 bytes) || code (16 bytes)
/// - Salt = vault_uuid (16 bytes)
/// - Info = [`RECOVERY_MIX_INFO`]
///
/// The 48-byte IKM concatenation is zeroized before return on every path.
///
/// # Why this mixes into the master and not into the encryption subkey
///
/// SECURITY — this is the one place the recovery code deliberately departs from
/// the shape [`derive_tpm_enc_key`] established, and the reason is the whole
/// point of the feature.
///
/// `derive_tpm_enc_key` mixes its supplement into the **encryption** subkey
/// only. The header HMAC is keyed by the **MAC** subkey, which comes from the
/// password alone, so for a hardware-bound vault the header verifying proves the
/// password and a wrong supplement then shows up as a failing AEAD tag — which
/// `vault::storage::open_with_session` reports as
/// [`crate::vault::error::UnlockFailure::DamagedBody`], the category whose
/// message is *"the password is correct; this vault's contents are damaged"*.
///
/// For the TPM that is sound: the supplement comes out of hardware, not out of
/// a person, so there is nothing for an attacker to guess and nothing to learn
/// from being told the password was right. For a recovery code it would be a
/// password oracle. A code is a secret somebody holds, and copying the TPM's
/// injection point literally would mean a wrong code answered
/// `DamagedBody` — *the password is correct* — while a wrong password answered
/// `Auth`. An attacker with a stolen backup could then separate the two
/// problems and attack the password alone, which is exactly the attack the code
/// exists to make impossible.
///
/// Mixing into the master key instead puts **both** secrets behind the subkey
/// split, so the MAC subkey — and therefore the header HMAC — depends on the
/// password and the code together. One HMAC verification decides both, in one
/// branch, with no ordering between them: a wrong password, a wrong code and
/// two wrong secrets are one indistinguishable [`crate::vault::error::UnlockFailure::Auth`].
/// That is the mechanism, not a convention, and it is pinned by
/// `vault::storage`'s `a_wrong_password_and_a_wrong_recovery_code_are_indistinguishable`.
///
/// The mechanism itself is unchanged and deliberately so: HKDF-SHA256, IKM of
/// key material concatenated with the second secret, the vault UUID as salt, and
/// a distinct `info` label. Nothing new was invented.
///
/// # Errors
/// Returns an error string if HKDF expand fails.
pub fn derive_recovery_master(
    master: &DerivedKey,
    code: &RecoveryCode,
    vault_uuid: &[u8; 16],
) -> Result<DerivedKey, String> {
    // IKM = master || code (48 bytes), wiped when this function returns.
    let mut ikm = Zeroizing::new([0u8; 48]);
    ikm[..32].copy_from_slice(&master[..]);
    ikm[32..].copy_from_slice(code.as_bytes());

    let hk = Hkdf::<Sha256>::new(Some(vault_uuid.as_ref()), ikm.as_ref());

    let mut out = DerivedKey::locked_zeroed();
    hk.expand(RECOVERY_MIX_INFO, &mut out[..])
        .map_err(|e| format!("HKDF expand failed: {e}"))?;

    Ok(out)
}

/// An open vault's Argon2id output, together with the salt it was derived under.
///
/// WHY THIS EXISTS: `encode_vault` used to take the master password and draw a
/// fresh salt on every call, so *every save* — every Ctrl+S, every contact
/// added, every settings change — paid a full Argon2id derivation on the UI
/// thread. At the old m=64 MiB that was a ~140 ms hitch; at any cost worth
/// having it is a visible freeze, and the cost of a KDF is supposed to be paid
/// by someone guessing the password, not by the owner saving a note.
///
/// It carries the [`KdfParams`] it was derived under as well as the salt, for
/// the same reason it carries the salt: both are header material, and
/// `encode_vault` writes what the key it was handed was actually derived under
/// rather than what this build would have chosen. A vault opened under the
/// parameters in its header is re-saved under those same parameters.
///
/// Deriving once per unlock and carrying the result costs nothing in security.
/// A salt exists to defeat precomputation and to separate identical passwords
/// across different vaults; it is not a per-message value. Nonce uniqueness is
/// what each encryption needs, and [`crate::crypto::cipher::encrypt`] still
/// draws a fresh 24-byte nonce from `OsRng` every time. Two saves of the same
/// vault under the same password sharing a salt tells an attacker only that the
/// password did not change between them, which the two files already say.
///
/// The salt still rotates whenever the *password* behind it does: a new vault,
/// a password change, a restore and a TPM enable/disable each build a fresh
/// `SessionKey` through [`SessionKey::fresh`].
///
/// SECURITY: this is strictly less exposed than what it replaced. `App` used to
/// hold the master password as a plain `String` for the whole unlocked session
/// — heap memory that is not page-locked and that `VirtualLock` never covered.
/// It now holds this instead, whose bytes live in the memory-locked,
/// zeroize-on-drop [`DerivedKey`] guard. The password itself is wiped as soon
/// as the vault opens.
pub struct SessionKey {
    salt: [u8; 32],
    kdf: KdfParams,
    master: DerivedKey,
    /// Whether a [`RecoveryCode`] was mixed into `master`.
    ///
    /// SECURITY: carried for the same reason `salt` and `kdf` are — it is header
    /// material, and `vault::storage::encode_vault` writes it from the key
    /// rather than from an option passed alongside. That makes a container whose
    /// `recovery_code_required` flag disagrees with how its key was actually
    /// made **unrepresentable**: the only way to set the flag is to have mixed a
    /// code in, and the only way to have mixed one in is to set the flag.
    recovery_code_used: bool,
}

impl SessionKey {
    /// Derives under a brand-new random salt and [`KdfParams::DEFAULT`].
    ///
    /// The path for every moment the password behind the key is new or may be:
    /// creating a vault, changing the master password, restoring a backup, and
    /// turning the TPM binding on or off. Every one of them is a *write*, and a
    /// write chooses the profile rather than reading one — which is why this is
    /// the one place in the module that mentions a default at all, and why it
    /// takes no parameters: there is no user-facing choice of profile.
    ///
    /// # Errors
    /// Returns an error string if `OsRng` or Argon2id fails.
    pub fn fresh(password: &[u8]) -> Result<Self, String> {
        let salt = crate::crypto::random::random_salt()?;
        Self::for_salt(password, salt, &KdfParams::DEFAULT)
    }

    /// Derives under the salt and cost parameters a vault already carries — the
    /// unlock path.
    ///
    /// `kdf` comes out of the header being opened, which is why [`derive_key`]
    /// bounds it before the pre-flight: see its SECURITY note.
    ///
    /// # Errors
    /// Returns an error string if `kdf` is out of range or Argon2id fails.
    pub fn for_salt(password: &[u8], salt: [u8; 32], kdf: &KdfParams) -> Result<Self, String> {
        let master = derive_key(password, &salt, kdf)?;
        Ok(Self {
            salt,
            kdf: *kdf,
            master,
            recovery_code_used: false,
        })
    }

    /// Derives under a brand-new random salt, [`KdfParams::DEFAULT`], **and** a
    /// recovery code — the backup write path.
    ///
    /// The only constructor a two-secret container is ever written from. A
    /// backup takes a fresh code for every file (see
    /// [`RecoveryCode::generate`]), and a fresh salt comes with it, so this is
    /// `fresh` plus the mix.
    ///
    /// # Errors
    /// Returns an error string if `OsRng`, Argon2id or HKDF fails.
    pub fn fresh_with_recovery_code(
        password: &[u8],
        code: &RecoveryCode,
        vault_uuid: &[u8; 16],
    ) -> Result<Self, String> {
        let salt = crate::crypto::random::random_salt()?;
        Self::for_salt_with_recovery_code(password, salt, &KdfParams::DEFAULT, code, vault_uuid)
    }

    /// Derives under the salt and cost a container carries **and** a recovery
    /// code — the two-secret read path.
    ///
    /// Both secrets land behind the subkey split, so the header HMAC the caller
    /// then verifies depends on the two of them together. See
    /// [`derive_recovery_master`] for why that, and not the TPM's injection
    /// point, is where the mix belongs.
    ///
    /// The password still goes through Argon2id exactly as it does without a
    /// code, under the cost `kdf` names: the code is mixed into the *output* of
    /// that work, never substituted for any of it.
    ///
    /// # Errors
    /// Returns an error string if `kdf` is out of range, or Argon2id or HKDF
    /// fails.
    pub fn for_salt_with_recovery_code(
        password: &[u8],
        salt: [u8; 32],
        kdf: &KdfParams,
        code: &RecoveryCode,
        vault_uuid: &[u8; 16],
    ) -> Result<Self, String> {
        let from_password = derive_key(password, &salt, kdf)?;
        let master = derive_recovery_master(&from_password, code, vault_uuid)?;
        drop(from_password);
        Ok(Self {
            salt,
            kdf: *kdf,
            master,
            recovery_code_used: true,
        })
    }

    /// The salt this key was derived under, to be written into the header.
    #[must_use]
    pub fn salt(&self) -> &[u8; 32] {
        &self.salt
    }

    /// The cost parameters this key was derived under, to be written into the
    /// header.
    #[must_use]
    pub fn kdf(&self) -> &KdfParams {
        &self.kdf
    }

    /// Whether a recovery code was mixed into this key, and so whether the
    /// container it writes must declare one.
    ///
    /// Read by `vault::storage::encode_vault` and by nothing else: it is the
    /// single source of the header's `recovery_code_required` flag.
    #[must_use]
    pub fn requires_recovery_code(&self) -> bool {
        self.recovery_code_used
    }

    /// The AEAD and header-MAC subkeys.
    ///
    /// Two HMAC-SHA256 invocations, so callers may ask per save without
    /// re-entering Argon2id — which is the whole point of holding the master
    /// key rather than the password.
    ///
    /// # Errors
    /// Returns an error string if HMAC initialisation fails.
    pub fn subkeys(&self) -> Result<Subkeys, String> {
        derive_subkeys(&self.master)
    }
}

fn hmac_subkey(master: &[u8], label: &[u8]) -> Result<Zeroizing<[u8; 32]>, String> {
    let mut mac =
        HmacSha256::new_from_slice(master).map_err(|e| format!("HMAC init failed: {e}"))?;
    mac.update(label);
    let tag = mac.finalize().into_bytes();
    let mut out = Zeroizing::new([0u8; 32]);
    out.copy_from_slice(&tag);
    Ok(out)
}

// ── Known-Answer Tests (KATs) ────────────────────────────────────────────────
//
// The other tests in this module prove that `derive_key` is *self-consistent*:
// the same input twice gives the same output. That is not the property vaults
// depend on. What they depend on is that this build derives the same key as the
// build that wrote the file — possibly years earlier, against a different
// version of the `argon2` crate. A dependency update that silently changed the
// Argon2id output would keep every consistency test green while turning every
// existing vault into unopenable ciphertext.
//
// The vectors below are that external reference. There are two, and the second
// is not redundant.
//
// `KAT_EXPECTED_KEY` is the KAT for `KdfParams::DEFAULT` — the profile every
// write path in this build uses. It was produced by this code at m = 262144,
// t = 3, p = 4, OUTPUT_LEN = 32, Argon2id version 0x13, and verified on the
// toolchain pinned in `rust-toolchain.toml`.
//
// `KAT_ALT_EXPECTED_KEY` is the KAT for `KAT_ALT_PARAMS`, a deliberately
// *different* parameter set. Now that the cost comes out of the file rather than
// out of the build, the failure that matters most is a build that reads the
// parameters and then ignores them — deriving under its own default regardless.
// Such a build reproduces the first vector perfectly and would pass a suite that
// had only that one, while being unable to open any file not written at the
// default profile, and silently writing files whose headers lie about how their
// keys were made. The second vector is what makes that build fail loudly: it can
// only be reproduced by a derivation that actually used the parameters it was
// handed.
//
// These bytes MUST NOT be regenerated to make a failing test pass. A KAT
// failure means the compiled Argon2id no longer matches the one that encrypted
// users' vaults, and the correct response is to find out why — not to adopt the
// new output. The only legitimate reason to change `KAT_EXPECTED_KEY` is a
// deliberate, documented change to `KdfParams::DEFAULT`; `KAT_ALT_EXPECTED_KEY`
// has no such reason at all, because `KAT_ALT_PARAMS` is not a profile anything
// writes and so is never to be moved.

/// Fixed password for both Argon2id KATs. Not a credential — it never touches
/// a real vault and exists only to make these derivations reproducible.
const KAT_PASSWORD: &[u8] = b"AgamemLock-KAT-Password-v1";

/// Fixed 32-byte KAT salt: the bytes `0x00..=0x1F` in ascending order.
///
/// Unchanged across the m=64 MiB → 256 MiB move; only the expected output
/// below moved, because only the cost did.
const KAT_SALT: [u8; 32] = [
    0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0A, 0x0B, 0x0C, 0x0D, 0x0E, 0x0F,
    0x10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17, 0x18, 0x19, 0x1A, 0x1B, 0x1C, 0x1D, 0x1E, 0x1F,
];

/// `derive_key(KAT_PASSWORD, &KAT_SALT, &KdfParams::DEFAULT)`, byte for byte.
///
/// Regenerated once, for the m=256 MiB cost, when that cost was a compile-time
/// constant. The previous vector (`886BB18D…36101BB5`) was the same derivation
/// at m=64 MiB; it is recorded here so that a build which reproduces *it* is
/// recognisable as one compiled against the old cost rather than as a broken
/// Argon2id. These bytes were **not** regenerated when the cost moved into the
/// header: the default profile is numerically unchanged, so the derivation is
/// unchanged, and a vector that moved here would have been proof of a bug.
const KAT_EXPECTED_KEY: [u8; OUTPUT_LEN] = [
    0x63, 0xC1, 0x63, 0x4E, 0x10, 0xCC, 0xEA, 0x9E, 0xFB, 0xE0, 0xE0, 0x2E, 0xBE, 0xD5, 0xCD, 0x82,
    0xE4, 0xF4, 0xD0, 0x50, 0x2A, 0x12, 0x48, 0x60, 0x4B, 0x9A, 0x4B, 0xC2, 0x5A, 0xF9, 0x3C, 0x3E,
];

/// The second KAT's parameter set: different from [`KdfParams::DEFAULT`] in all
/// three costs, and nothing writes it.
///
/// m is [`KdfParams::MIN_M_COST`] — the bottom of the accepted range, so the
/// second derivation is the cheapest one a container may legally ask for and the
/// startup self-test pays as little as the property allows. t and p differ too,
/// so a build that honoured only one of the three fields would still fail.
const KAT_ALT_PARAMS: KdfParams = KdfParams {
    algorithm: KdfAlgorithm::Argon2id,
    m_cost: KdfParams::MIN_M_COST,
    t_cost: 1,
    p_cost: 2,
};

/// It has to be a parameter set a container may declare, or the vector below
/// would be testing a derivation no file can ask for.
const _: () = assert!(KAT_ALT_PARAMS.in_range());

/// `derive_key(KAT_PASSWORD, &KAT_SALT, &KAT_ALT_PARAMS)`, byte for byte.
///
/// The same password and the same salt as [`KAT_EXPECTED_KEY`], so the *only*
/// thing that can make these bytes differ from those is the parameters actually
/// reaching Argon2id.
///
/// Cross-checked against the reference C implementation of Argon2 (through
/// `argon2-cffi`) rather than only against the `argon2` crate that produced it,
/// so the vector pins the *specification* and not this dependency's reading of
/// it. The same check was run against [`KAT_EXPECTED_KEY`], which it reproduces
/// unchanged.
const KAT_ALT_EXPECTED_KEY: [u8; OUTPUT_LEN] = [
    0x7C, 0xB8, 0x2F, 0xCE, 0x1D, 0xA9, 0x76, 0x1D, 0x90, 0xBD, 0xC7, 0x5B, 0xC1, 0x41, 0x0F, 0x3A,
    0x1B, 0x4F, 0x0A, 0x61, 0x58, 0xF5, 0x04, 0x19, 0x40, 0xEC, 0x1F, 0xB7, 0x12, 0x41, 0x6E, 0xC0,
];

/// Runs both Argon2id Known-Answer Tests and reports whether both matched.
///
/// Called from `main` — and from `agamemlock-decrypt`'s `main` — before any
/// application state exists, so it deliberately has no side effects: it
/// allocates a key buffer, derives into it, compares, and drops the buffer
/// (which zeroizes and unlocks it). It touches no file, no environment variable,
/// and no global state, and it never panics — a broken derivation returns
/// `false` rather than unwinding.
///
/// **Both vectors run here, not only the default one.** The gate exists to stop
/// a build that cannot reproduce the derivation users' vaults were written with
/// from ever touching a vault, and since the cost moved into the header the most
/// damaging such build is one that ignores the parameters it is handed: it opens
/// and writes default-profile files perfectly while being unable to read a file
/// written at any other cost. Only [`KAT_ALT_EXPECTED_KEY`] catches it, so it is
/// part of the startup gate rather than a test the shipped binary never runs.
/// The second derivation is at [`KdfParams::MIN_M_COST`], t = 1, which is the
/// cheapest profile a container may declare — a small fraction of the first.
///
/// Returns `true` only if each derived key equals its vector. `false` does not
/// by itself say the build is wrong: a caller about to say so asks
/// [`known_answers`] first.
#[must_use]
pub fn selftest() -> bool {
    known_answers() == KnownAnswers::Matched
}

/// What running the two Argon2id vectors found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KnownAnswers {
    /// Each derived key is its vector's, byte for byte.
    Matched,
    /// A key came out different, or a derivation this build must be able to run
    /// failed. The build's cryptography is not the one vaults were written with.
    Mismatched,
    /// `BUG-29`: a derivation could not get its memory, so nothing was compared
    /// and nothing is known about the build. Carries the sentence for the user.
    ///
    /// Apart from [`Self::Mismatched`] because the two ask opposite things of
    /// the reader. "This copy failed its self-test, reinstall it" is right for a
    /// broken build and harmful on a sound one: uninstalling a Store application
    /// deletes its data folder, and that is where the vault is.
    NotEnoughMemory(String),
}

/// Runs both Argon2id vectors and says which of three things happened.
///
/// [`selftest`] is this with the last two told apart no further; everything its
/// documentation says about what runs and what does not is about this function.
#[must_use]
pub fn known_answers() -> KnownAnswers {
    for (params, expected) in [
        (KdfParams::DEFAULT, KAT_EXPECTED_KEY),
        (KAT_ALT_PARAMS, KAT_ALT_EXPECTED_KEY),
    ] {
        match derive_key(KAT_PASSWORD, &KAT_SALT, &params) {
            Ok(key) if *key == expected => {}
            Err(e) if e == not_enough_memory(&params) => {
                return KnownAnswers::NotEnoughMemory(e);
            }
            Ok(_) | Err(_) => return KnownAnswers::Mismatched,
        }
    }
    KnownAnswers::Matched
}

// ── HMAC-SHA256 and HKDF-SHA256 Known-Answer Tests ──────────────────────────
//
// `M-05`. The startup gate used to cover two primitives of the six a vault
// depends on, and these are two of the four it did not. They are not
// incidental to this module: `hmac_subkey` is the whole of the subkey split, so
// HMAC-SHA256 is what produces the key the container's header HMAC is verified
// under, and HKDF-SHA256 is the mixing step for both second secrets — the TPM
// supplement in `derive_tpm_enc_key` and the recovery code in
// `derive_recovery_master`. A dependency update that silently changed either
// output would keep every round-trip test in this repository green while making
// every header on disk fail to verify and every backup impossible to open.
//
// **These vectors are published, and that is the point.** The Argon2id vectors
// above were produced by this project, which is unavoidable there — RFC 9106
// carries no vector at a 256 MiB memory cost, so a vector at the parameters
// this product actually writes has to be generated and cross-checked. Nothing
// of the kind is true here: RFC 4231 and RFC 5869 publish test vectors for
// exactly these constructions, so a self-generated vector would only have
// pinned this dependency's reading of the specification against itself.
//
// Two vectors each, not one. One vector proves the algorithm; the second
// exercises a different shape of input — a key shorter than the block size for
// HMAC, and an absent salt and info for HKDF, which is the `None` salt case
// `crypto::ecdh` does not use but which costs nothing to hold.
//
// Cost: four HMAC invocations and two HKDF derivations, which is microseconds.
// `R-06` is about the Argon2id derivation on the startup path and nothing here
// adds to it.

/// RFC 4231 §4.2, Test Case 1 — key of 20 × `0x0b`, data `"Hi There"`.
const HMAC_KAT_1_KEY: [u8; 20] = [0x0b; 20];
/// RFC 4231 §4.2, Test Case 1 — the data.
const HMAC_KAT_1_DATA: &[u8] = b"Hi There";
/// RFC 4231 §4.2, Test Case 1 — the published HMAC-SHA-256 output.
const HMAC_KAT_1_TAG: [u8; 32] = [
    0xB0, 0x34, 0x4C, 0x61, 0xD8, 0xDB, 0x38, 0x53, 0x5C, 0xA8, 0xAF, 0xCE, 0xAF, 0x0B, 0xF1, 0x2B,
    0x88, 0x1D, 0xC2, 0x00, 0xC9, 0x83, 0x3D, 0xA7, 0x26, 0xE9, 0x37, 0x6C, 0x2E, 0x32, 0xCF, 0xF7,
];

/// RFC 4231 §4.3, Test Case 2 — key `"Jefe"`, shorter than SHA-256's block.
///
/// Both cases here take HMAC's short-key path — a key shorter than the 64-byte
/// block is zero-padded, not hashed — Test Case 1's 20 bytes as much as this
/// one's 4. That is the only path this program uses: the master key handed to
/// [`hmac_subkey`] is 32 bytes, the counter trailer's key 16 + 32 and the
/// machine-local counter's 16 + the 36-character `MachineGuid`. What the second
/// case adds is a different key and different data, not a different path; the
/// hashed long-key path (RFC 4231 Test Cases 6 and 7) is not exercised.
const HMAC_KAT_2_KEY: &[u8] = b"Jefe";
/// RFC 4231 §4.3, Test Case 2 — the data.
const HMAC_KAT_2_DATA: &[u8] = b"what do ya want for nothing?";
/// RFC 4231 §4.3, Test Case 2 — the published HMAC-SHA-256 output.
const HMAC_KAT_2_TAG: [u8; 32] = [
    0x5B, 0xDC, 0xC1, 0x46, 0xBF, 0x60, 0x75, 0x4E, 0x6A, 0x04, 0x24, 0x26, 0x08, 0x95, 0x75, 0xC7,
    0x5A, 0x00, 0x3F, 0x08, 0x9D, 0x27, 0x39, 0x83, 0x9D, 0xEC, 0x58, 0xB9, 0x64, 0xEC, 0x38, 0x43,
];

/// RFC 5869 §A.1, Test Case 1 — "Basic test case with SHA-256". IKM.
const HKDF_KAT_1_IKM: [u8; 22] = [0x0b; 22];
/// RFC 5869 §A.1, Test Case 1 — salt `0x000102…0c`.
const HKDF_KAT_1_SALT: [u8; 13] = [
    0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0A, 0x0B, 0x0C,
];
/// RFC 5869 §A.1, Test Case 1 — info `0xf0f1…f9`.
const HKDF_KAT_1_INFO: [u8; 10] = [0xF0, 0xF1, 0xF2, 0xF3, 0xF4, 0xF5, 0xF6, 0xF7, 0xF8, 0xF9];
/// RFC 5869 §A.1, Test Case 1 — the published 42-byte OKM.
///
/// 42 bytes, which is more than one SHA-256 block of output: the expand step
/// has to chain `T(2)` onto `T(1)` to produce it, so a vector of 32 bytes or
/// fewer would not exercise the chaining at all.
const HKDF_KAT_1_OKM: [u8; 42] = [
    0x3C, 0xB2, 0x5F, 0x25, 0xFA, 0xAC, 0xD5, 0x7A, 0x90, 0x43, 0x4F, 0x64, 0xD0, 0x36, 0x2F, 0x2A,
    0x2D, 0x2D, 0x0A, 0x90, 0xCF, 0x1A, 0x5A, 0x4C, 0x5D, 0xB0, 0x2D, 0x56, 0xEC, 0xC4, 0xC5, 0xBF,
    0x34, 0x00, 0x72, 0x08, 0xD5, 0xB8, 0x87, 0x18, 0x58, 0x65,
];

/// RFC 5869 §A.3, Test Case 3 — "with SHA-256 and zero-length salt/info". IKM.
///
/// The same IKM as Test Case 1 and a different output, which is what makes the
/// pair worth having: it is the salt and the info, and nothing else, that moved.
const HKDF_KAT_3_IKM: [u8; 22] = [0x0b; 22];
/// RFC 5869 §A.3, Test Case 3 — the published 42-byte OKM, derived with no
/// salt and no info.
const HKDF_KAT_3_OKM: [u8; 42] = [
    0x8D, 0xA4, 0xE7, 0x75, 0xA5, 0x63, 0xC1, 0x8F, 0x71, 0x5F, 0x80, 0x2A, 0x06, 0x3C, 0x5A, 0x31,
    0xB8, 0xA1, 0x1F, 0x5C, 0x5E, 0xE1, 0x87, 0x9E, 0xC3, 0x45, 0x4E, 0x5F, 0x3C, 0x73, 0x8D, 0x2D,
    0x9D, 0x20, 0x13, 0x95, 0xFA, 0xA4, 0xB6, 0x1A, 0x96, 0xC8,
];

/// Runs both HMAC-SHA256 Known-Answer Tests and reports whether both matched.
///
/// Part of the startup gate in both binaries, beside [`selftest`]. Like it, it
/// has no side effects and never panics: a broken construction returns `false`
/// rather than unwinding.
///
/// It goes through `hmac::Hmac<Sha256>` directly rather than through
/// [`hmac_subkey`], because what is being pinned is the primitive and not this
/// module's use of it — a vector run through `hmac_subkey` would be a vector
/// for `hmac_subkey`, and `subkeys_are_deterministic` already covers that side.
#[must_use]
pub fn hmac_selftest() -> bool {
    let tag_of = |key: &[u8], data: &[u8]| -> Option<[u8; 32]> {
        let mut mac = HmacSha256::new_from_slice(key).ok()?;
        mac.update(data);
        let tag = mac.finalize().into_bytes();
        let mut out = [0u8; 32];
        out.copy_from_slice(&tag);
        Some(out)
    };
    tag_of(&HMAC_KAT_1_KEY, HMAC_KAT_1_DATA) == Some(HMAC_KAT_1_TAG)
        && tag_of(HMAC_KAT_2_KEY, HMAC_KAT_2_DATA) == Some(HMAC_KAT_2_TAG)
}

/// Runs both HKDF-SHA256 Known-Answer Tests and reports whether both matched.
///
/// Part of the startup gate in both binaries, beside [`selftest`]. The second
/// vector passes `None` for the salt, which is HKDF's "absent salt" case and
/// not the same thing as a salt of 32 zero bytes passed explicitly — the RFC
/// defines the absent case as `HashLen` zeros, and `Hkdf::new(None, …)` is what
/// implements that.
#[must_use]
pub fn hkdf_selftest() -> bool {
    let mut okm = [0u8; 42];
    let case_1 = Hkdf::<Sha256>::new(Some(&HKDF_KAT_1_SALT), &HKDF_KAT_1_IKM)
        .expand(&HKDF_KAT_1_INFO, &mut okm)
        .is_ok()
        && okm == HKDF_KAT_1_OKM;

    let mut okm = [0u8; 42];
    let case_3 = Hkdf::<Sha256>::new(None, &HKDF_KAT_3_IKM)
        .expand(&[], &mut okm)
        .is_ok()
        && okm == HKDF_KAT_3_OKM;

    case_1 && case_3
}

#[cfg(test)]
mod tests {

    // ── The memory pre-flight ────────────────────────────────────────────────

    /// The probe answers, costs nothing, and holds nothing.
    ///
    /// It is called before *every* derivation, so a probe that was slow or that
    /// kept its allocation would be a tax on the thing it protects. Running it
    /// many times in a row is the check: if it held 256 MiB each time, this
    /// test would exhaust a small machine rather than pass.
    #[test]
    fn the_memory_probe_is_cheap_and_keeps_nothing() {
        let default_mib = KdfParams::DEFAULT.memory_mib();
        for _ in 0..64 {
            assert!(
                ensure_memory_available(&KdfParams::DEFAULT).is_ok(),
                "a test host that cannot reserve {default_mib} MiB cannot run this suite anyway"
            );
        }
    }

    /// The figure the probe asks for is the figure the parameters name — for
    /// whatever parameters it is handed, not for one profile.
    #[test]
    fn the_probe_asks_for_what_the_parameters_name() {
        assert_eq!(
            KdfParams::DEFAULT.memory_bytes(),
            KdfParams::DEFAULT.m_cost as usize * 1024
        );
        assert_eq!(KdfParams::DEFAULT.memory_bytes(), 256 * 1024 * 1024);
        assert_eq!(KdfParams::DEFAULT.memory_mib(), 256);
        // …and it moves with the parameters, which is the whole change.
        let floor = KdfParams {
            m_cost: KdfParams::MIN_M_COST,
            ..KdfParams::DEFAULT
        };
        assert_eq!(floor.memory_bytes(), 64 * 1024 * 1024);
        assert_eq!(floor.memory_mib(), 64);
        let ceiling = KdfParams {
            m_cost: KdfParams::MAX_M_COST,
            ..KdfParams::DEFAULT
        };
        assert_eq!(ceiling.memory_mib(), 1024);
    }

    /// The failure a user would see names the requirement and what to do — and
    /// the requirement is **the file's**, not a figure compiled in here.
    ///
    /// What matters is that it is a sentence rather than an allocator error,
    /// because the alternative this replaced was the process vanishing with
    /// nothing printed at all. That the pre-flight answers with this sentence is
    /// `a_shortage_of_memory_is_not_a_failed_vector`.
    #[test]
    fn the_out_of_memory_message_names_the_figure_the_file_declares() {
        let default = not_enough_memory(&KdfParams::DEFAULT);
        assert!(default.contains("256 MiB"), "{default}");
        assert!(default.contains("Close some applications"), "{default}");
        assert!(!default.contains("alloc"), "{default}");

        // A file written at another cost says *its* figure. A hardcoded 256
        // would fail both of these.
        let ceiling = not_enough_memory(&KdfParams {
            m_cost: KdfParams::MAX_M_COST,
            ..KdfParams::DEFAULT
        });
        assert!(ceiling.contains("1024 MiB"), "{ceiling}");
        assert!(!ceiling.contains("256 MiB"), "{ceiling}");
        let floor = not_enough_memory(&KdfParams {
            m_cost: KdfParams::MIN_M_COST,
            ..KdfParams::DEFAULT
        });
        assert!(floor.contains("64 MiB"), "{floor}");
    }

    /// The lines of a top-level item, from the one that opens it to the `}`
    /// that closes it.
    ///
    /// Both source-order pins below read this, and it is **newline-agnostic by
    /// construction**. The first version split on `"\n}\n"`, which **cannot**
    /// match a CRLF file — the `\r` sits between the `}` and the `\n` — so on
    /// `windows-latest`, where `.gitattributes` disables translation for
    /// `vendor/` and nothing else, both pins panicked instead of reading
    /// anything: `1318 passed; 2 failed` on CI run `42901921076`.
    /// ARCHITECTURE.md §15 names that needle as the one shape that genuinely
    /// cannot survive CRLF; this is the file that proved it, one commit after
    /// the sentence was written. [`str::lines`] strips `\r` along with `\n`, and
    /// no needle here contains a newline.
    ///
    /// Stopping at the closing brace is the other half of the job: unbounded,
    /// a needle one of these pins requires could be satisfied by a test further
    /// down, and a scan reading the wrong text reports it by passing.
    fn item_body<'a>(source: &'a str, opens_with: &str) -> Vec<&'a str> {
        let mut body: Vec<&str> = Vec::new();
        for line in source.lines() {
            if body.is_empty() {
                if line.contains(opens_with) {
                    body.push(line);
                }
                continue;
            }
            body.push(line);
            if line == "}" {
                return body;
            }
        }
        panic!("no top-level item opening with {opens_with:?} was found, or it never closed");
    }

    /// Which line of `body` first carries `needle`.
    fn line_of(body: &[&str], needle: &str, what: &str) -> usize {
        body.iter()
            .position(|line| line.contains(needle))
            .unwrap_or_else(|| panic!("{what}"))
    }

    /// Every derivation bounds its parameters, then goes through the probe,
    /// then allocates.
    ///
    /// Read off the source, in order: the parameters may have come from a file
    /// nothing has authenticated, so the range check has to come before the
    /// pre-flight asks the allocator for the figure they name, and the
    /// pre-flight before Argon2id's own allocation. The probe is only worth
    /// anything if it cannot be bypassed, and the one function that runs
    /// Argon2id is the one place both have to sit.
    #[test]
    fn the_probe_guards_the_only_derivation() {
        let source = include_str!("kdf.rs");
        // Bounded to this function's own body, and read line by line.
        // Unbounded, the slice ran to the end of the file and these three
        // needles could be satisfied by the tests below — a scan that reads the
        // wrong text reports it by passing.
        let body = item_body(source, "pub fn derive_key(");
        let validate = line_of(
            &body,
            "kdf.validate()",
            "derive_key must bound the parameters it was handed",
        );
        let probe = line_of(
            &body,
            "ensure_memory_available(",
            "derive_key must run the pre-flight",
        );
        let hash = line_of(
            &body,
            concat!("hash_password_", "into_with_memory"),
            "derive_key must run Argon2id through the entry point it owns the memory for",
        );
        assert!(
            validate < probe,
            "the parameters must be bounded before the probe asks for the memory they name"
        );
        assert!(
            probe < hash,
            "the memory probe must come before the allocation it protects"
        );
    }

    // ── The Argon2id working set is wiped (`P-06`) ───────────────────────────

    /// The profile these three tests derive under: the cheapest a container may
    /// legally declare in memory, so they exercise the real arena without
    /// paying 256 MiB three times over.
    const CHEAP_IN_RANGE: KdfParams = KdfParams {
        algorithm: KdfAlgorithm::Argon2id,
        m_cost: KdfParams::MIN_M_COST,
        t_cost: KdfParams::MIN_T_COST,
        p_cost: KdfParams::MIN_P_COST,
    };

    /// …and it has to be one a container may ask to be read under, or these
    /// tests would be watching a derivation no file can request.
    const _: () = assert!(CHEAP_IN_RANGE.in_range());

    /// A derivation that succeeded wiped its working set before freeing it.
    ///
    /// `P-06`. The observation is taken inside [`Argon2Arena`]'s own `Drop`, on
    /// the real buffer of a real [`derive_key`] call, while that buffer is still
    /// alive — reading it after the free would be undefined behaviour, and
    /// asserting it on a buffer the test built itself would prove only that the
    /// wipe loop works, not that the derivation path runs it.
    ///
    /// Both halves matter. `nonzero_before` is what makes this non-vacuous: the
    /// arena really did hold Argon2id state, spread across the whole
    /// allocation, so `nonzero_after == 0` is a wipe and not an array that was
    /// empty all along.
    #[test]
    fn the_block_arena_is_wiped_after_a_successful_derivation() {
        // Anything an earlier derivation on this thread left recorded.
        let _ = take_arena_wipe_on_this_thread();

        let key = derive_key(TEST_PASS, &TEST_SALT, &CHEAP_IN_RANGE).expect("a derivation");
        assert_ne!(*key, [0u8; OUTPUT_LEN], "the derivation produced nothing");

        let wipe = take_arena_wipe_on_this_thread()
            .expect("`P-06`: the derivation's working set was never wiped — no `Drop` observed it");
        assert!(
            wipe.samples > 0,
            "the wipe probe sampled nothing, so it would report a missing wipe by passing"
        );
        assert!(
            wipe.nonzero_before > wipe.samples / 2,
            "the arena held almost nothing before the wipe ({} of {} sampled words), so this \
             test proves nothing about a wipe",
            wipe.nonzero_before,
            wipe.samples
        );
        assert_eq!(
            wipe.nonzero_after, 0,
            "`P-06`: {} of {} sampled words of the Argon2id working set were still set when it \
             was freed. The last block of each lane is in there and the vault key's pre-image is \
             the XOR of exactly those blocks, so a dump of freed memory can recompute the key.",
            wipe.nonzero_after, wipe.samples
        );
    }

    /// A derivation that *failed* wiped its working set too.
    ///
    /// `P-06`'s acceptance criterion is every exit path, and an error path is
    /// the one a wipe written as a trailing statement would skip. This one is
    /// reached through the crate's own refusal: an arena one block short of what
    /// the parameters require makes `fill_blocks` return `MemoryTooLittle`, so
    /// the call this project makes on the production path returns `Err` with the
    /// buffer already in hand.
    ///
    /// It is **not** a second derivation site — it derives nothing, by
    /// construction. `derive_key` sizes the arena off the same `Params` the
    /// derivation runs under, so it cannot produce this error itself; the
    /// property under test is the guard's behaviour on an `Err`, and this is the
    /// only way to make the real entry point produce one. The material is a
    /// pattern rather than Argon2id state for the same reason, and says so.
    #[test]
    fn the_block_arena_is_wiped_after_a_failed_derivation() {
        let params = Params::new(1024, 1, 1, Some(OUTPUT_LEN)).expect("valid test parameters");
        let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
        let short = argon2
            .params()
            .block_count()
            .checked_sub(1)
            .expect("the parameters need at least one block");

        let mut arena = Argon2Arena::zeroed(short).expect("a small working set");
        for block in arena.blocks_mut() {
            block.as_mut().fill(0xA5A5_A5A5_A5A5_A5A5);
        }

        let mut out = [0u8; OUTPUT_LEN];
        let outcome = argon2.hash_password_into_with_memory(
            b"a password",
            &[0x11u8; 32],
            &mut out,
            arena.blocks_mut(),
        );
        assert!(
            outcome.is_err(),
            "this test needs the derivation to fail with the arena already allocated"
        );
        assert_eq!(out, [0u8; OUTPUT_LEN], "a failed derivation wrote a key");

        let _ = take_arena_wipe_on_this_thread();
        drop(arena);

        let wipe = take_arena_wipe_on_this_thread()
            .expect("`P-06`: a failed derivation's working set was never wiped");
        assert!(wipe.samples > 0, "the wipe probe sampled nothing");
        assert_eq!(
            wipe.nonzero_before, wipe.samples,
            "the test did not fill the arena it then checked"
        );
        assert_eq!(
            wipe.nonzero_after, 0,
            "`P-06`: {} of {} sampled words survived the error path",
            wipe.nonzero_after, wipe.samples
        );
    }

    /// The arena is a local of `derive_key`, and the wipe is `Drop`'s.
    ///
    /// The structural half of "every exit path", read off the source, because
    /// the two tests above can only reach the paths a test can provoke. What
    /// this holds is the shape that makes the rest of the paths safe without a
    /// test each: the buffer is owned by one function scope, so **leaving**
    /// `derive_key` wipes it — a panic in release aside, which §6.4 already
    /// concedes under `panic = "abort"`. That is what covers a derivation
    /// abandoned by a cancelled `jobs` task, whose result nobody waits for: the
    /// job thread still returns from this function.
    ///
    /// It also pins the order inside the function, which the behavioural tests
    /// cannot see: allocate, derive, wipe, and only then hand the key back.
    ///
    /// And it carries the line-ending check for [`item_body`], which both
    /// source-order pins read: a scanner that cannot read a CRLF checkout
    /// checks nothing on the one platform this product ships to, and says so by
    /// passing. See ARCHITECTURE.md §15.
    #[test]
    fn the_derivation_owns_its_arena_and_wipes_it_on_every_exit_path() {
        let source = include_str!("kdf.rs");

        // `Drop` is the mechanism, and it is what the exit paths rely on.
        // The end-of-line check, before the scans that depend on it — and it
        // is not hypothetical here: the first version of `item_body` split on
        // `"\n}\n"` and failed on `windows-latest` for exactly this reason.
        let probe = concat!(
            "impl Drop for X {\n",
            "    fn drop(&mut self) {\n",
            "        self.wipe();\n",
            "    }\n",
            "}\n",
            "after\n",
        );
        for (ending, what) in [("\n", "LF"), ("\r\n", "CRLF")] {
            let text = probe.replace('\n', ending);
            let found = item_body(&text, "impl Drop for X {");
            assert_eq!(
                found.len(),
                5,
                "`item_body` cannot read an item under {what} line endings, so on the one \
                 platform this product ships to these pins would read nothing"
            );
            assert!(found.iter().any(|line| line.contains("self.wipe()")));
            assert!(
                !found.iter().any(|line| line.contains("after")),
                "`item_body` ran past the closing brace under {what}"
            );
        }

        let dropped = item_body(source, "impl Drop for Argon2Arena {");
        assert!(
            dropped.iter().any(|line| line.contains("self.wipe()")),
            "`P-06`: `Argon2Arena`'s `Drop` no longer wipes the working set, so every exit path \
             from `derive_key` leaves 256 MiB of Argon2id state in freed, pageable memory"
        );

        let body = item_body(source, "pub fn derive_key(");
        let allocated = line_of(
            &body,
            "let mut arena = Argon2Arena::zeroed(",
            "derive_key must own the working set as a local, so that leaving it wipes it",
        );
        let derived = line_of(
            &body,
            concat!("hash_password_", "into_with_memory"),
            "derive_key must run Argon2id",
        );
        let wiped = line_of(&body, "drop(arena)", "derive_key must wipe the working set");
        let returned = line_of(&body, "Ok(key)", "derive_key must return the key");

        assert!(
            allocated < derived,
            "the arena must exist before the derivation that fills it"
        );
        assert!(
            derived < wiped,
            "the wipe must follow the derivation, not precede it"
        );
        assert!(
            wiped < returned,
            "`P-06`: the working set must be wiped before the key is handed back, not left to \
             the end of the scope"
        );
    }

    /// Measures what wiping the Argon2id working set costs — **evidence for
    /// the `P-06` decision, no longer its condition.**
    ///
    /// Option B was ruled on 2026-11-03 *conditionally*: measure the 256 MiB
    /// `memset` on the weakest target this product ships to — a low-end Windows
    /// ARM64 tablet — and revert to option C if it is material against the
    /// startup path `R-06` has just relieved. On 2026-12-06 the owner closed it
    /// on a bound instead: one pass of stores against three Argon2id passes,
    /// each of which writes the same memory and computes 4,096 operations per
    /// block on top (ARCHITECTURE.md §17). Option B stays, and this
    /// measurement stays with it, for anyone who wants the figure on a given
    /// machine. Nothing in this repository's CI runs it: ARCHITECTURE.md §15 is
    /// explicit that **no test here has ever run on an ARM64 host**, and a
    /// figure from a Linux container is a figure for a machine AgamemLock does
    /// not ship to.
    ///
    /// So this is a measurement, not a check, and it is shaped like the one this
    /// repository already had for the save path —
    /// `vault::storage::tests::measure_save_latency` — for its reason as well:
    /// a wall-clock assertion on a shared runner is decided by the runner's
    /// neighbours rather than by the code, so **nothing here asserts a
    /// duration**. Run it by hand:
    ///
    /// ```text
    /// cargo test --release --frozen measure_derivation_memset_cost -- --ignored --nocapture
    /// ```
    ///
    /// It prints both profiles the startup gate derives under (§6.8) and the
    /// architecture it ran on, so an ARM64 run is self-labelling. Recorded
    /// figures belong in ARCHITECTURE.md §17.
    ///
    /// **Two caveats on the figures, so they are not over-read.** The wipe is
    /// timed on its own over an arena made dirty first, which is the state a
    /// derivation leaves its pages in; the fill is outside the timed region. And
    /// a test build has `Argon2Arena`'s sampling probe in `Drop`, one word per
    /// 4 KiB read twice, which is inside the `derive` column and nowhere near
    /// the wipe column.
    #[test]
    #[ignore = "measurement, not a check: run by hand with --nocapture"]
    fn measure_derivation_memset_cost() {
        use std::time::{Duration, Instant};

        println!();
        println!(
            "Argon2id derivation and arena wipe — {}",
            std::env::consts::ARCH
        );
        println!("  profile           |      derive |  wipe alone | wipe share");

        let mut rows: Vec<(&str, Duration, Duration)> = Vec::new();

        for (label, kdf) in [
            ("m=256 MiB t=3 p=4", KdfParams::DEFAULT),
            ("m=64 MiB  t=1 p=2", KAT_ALT_PARAMS),
        ] {
            let params = Params::new(kdf.m_cost, kdf.t_cost, kdf.p_cost, Some(OUTPUT_LEN))
                .expect("a profile in range");
            let block_count = params.block_count();

            // Best of three, so one scheduling hiccup does not decide a figure
            // the owner is going to make a decision on.
            let mut best_derive = Duration::MAX;
            let mut best_wipe = Duration::MAX;
            for _ in 0..3 {
                let t0 = Instant::now();
                let key = derive_key(KAT_PASSWORD, &KAT_SALT, &kdf).expect("a derivation");
                best_derive = best_derive.min(t0.elapsed());
                drop(key);

                let mut arena = Argon2Arena::zeroed(block_count).expect("the working set");
                for block in arena.blocks_mut() {
                    block.as_mut().fill(0xA5A5_A5A5_A5A5_A5A5);
                }
                let t1 = Instant::now();
                arena.wipe();
                best_wipe = best_wipe.min(t1.elapsed());
            }

            println!(
                "  {label} | {:>8.1} ms | {:>8.1} ms | {:>8.1} %",
                best_derive.as_secs_f64() * 1000.0,
                best_wipe.as_secs_f64() * 1000.0,
                best_wipe.as_secs_f64() / best_derive.as_secs_f64() * 100.0,
            );
            rows.push((label, best_derive, best_wipe));
        }

        let total_derive: Duration = rows.iter().map(|(_, d, _)| *d).sum();
        let total_wipe: Duration = rows.iter().map(|(_, _, w)| *w).sum();
        let (_, unlock_derive, unlock_wipe) = rows[0];

        println!();
        println!(
            "  An unlock is one derivation at the default profile: {:.1} ms, of which the wipe \
             is {:.1} ms.",
            unlock_derive.as_secs_f64() * 1000.0,
            unlock_wipe.as_secs_f64() * 1000.0,
        );
        println!(
            "  The startup gate (§6.8) derives at both profiles: {:.1} ms, of which the wipe is \
             {:.1} ms.",
            total_derive.as_secs_f64() * 1000.0,
            total_wipe.as_secs_f64() * 1000.0,
        );
        println!(
            "  Since `R-06` the startup gate runs behind the first painted frame, so that figure \
             is time the lock screen is held still, not time with nothing on the screen."
        );
        println!();
    }

    // ── The accepted ranges ──────────────────────────────────────────────────

    /// The ranges are the ones the format documents, by value.
    ///
    /// SECURITY: these are the bounds a hostile file is held to before anything
    /// is allocated on its word, so widening one is a decision rather than an
    /// edit. The floor is where this product's own cost used to sit; the ceiling
    /// is four times the current cost, which leaves room to raise it without
    /// letting a file name a figure that would take the machine down.
    #[test]
    fn the_accepted_ranges_are_pinned() {
        assert_eq!(KdfParams::MIN_M_COST, 65_536, "the floor is 64 MiB");
        assert_eq!(KdfParams::MAX_M_COST, 1_048_576, "the ceiling is 1 GiB");
        assert_eq!(KdfParams::MIN_T_COST, 1);
        assert_eq!(KdfParams::MAX_T_COST, 10);
        assert_eq!(KdfParams::MIN_P_COST, 1);
        assert_eq!(KdfParams::MAX_P_COST, 8);
    }

    /// Every boundary is inclusive, and one step outside each is refused.
    #[test]
    fn the_range_boundaries_are_inclusive_and_one_step_outside_is_refused() {
        let at = |m, t, p| KdfParams {
            algorithm: KdfAlgorithm::Argon2id,
            m_cost: m,
            t_cost: t,
            p_cost: p,
        };
        for params in [
            at(KdfParams::MIN_M_COST, 1, 1),
            at(KdfParams::MAX_M_COST, 1, 1),
            at(KdfParams::MIN_M_COST, KdfParams::MAX_T_COST, 1),
            at(KdfParams::MIN_M_COST, 1, KdfParams::MAX_P_COST),
            KdfParams::DEFAULT,
        ] {
            assert!(params.in_range(), "{params:?} is inside the range");
            assert!(params.validate().is_ok(), "{params:?}");
        }
        for params in [
            at(KdfParams::MIN_M_COST - 1, 1, 1),
            at(KdfParams::MAX_M_COST + 1, 1, 1),
            at(0, 1, 1),
            at(u32::MAX, 1, 1),
            at(KdfParams::MIN_M_COST, 0, 1),
            at(KdfParams::MIN_M_COST, KdfParams::MAX_T_COST + 1, 1),
            at(KdfParams::MIN_M_COST, u32::MAX, 1),
            at(KdfParams::MIN_M_COST, 1, 0),
            at(KdfParams::MIN_M_COST, 1, KdfParams::MAX_P_COST + 1),
            at(KdfParams::MIN_M_COST, 1, u32::MAX),
        ] {
            assert!(!params.in_range(), "{params:?} is outside the range");
            let message = params.validate().unwrap_err();
            assert!(message.contains("out of range"), "{message}");
        }
    }

    /// An out-of-range parameter set never reaches a derivation — and so never
    /// reaches the memory the file asked for.
    ///
    /// The pre-flight's `try_reserve_exact` would ask the allocator for the
    /// declared figure, which on a platform that overcommits would succeed. The
    /// range check in front of it is what makes a declared 4 TiB cost nothing
    /// at all.
    #[test]
    fn an_out_of_range_parameter_set_is_refused_before_anything_is_asked_for() {
        let hostile = KdfParams {
            algorithm: KdfAlgorithm::Argon2id,
            m_cost: u32::MAX,
            t_cost: u32::MAX,
            p_cost: u32::MAX,
        };
        // `.err()` rather than `.unwrap_err()`: the success type is the key
        // guard, and that type deliberately does not implement `Debug`.
        let error = derive_key(TEST_PASS, &TEST_SALT, &hostile)
            .err()
            .expect("an out-of-range parameter set must not derive a key");
        assert!(error.contains("out of range"), "{error}");
        // Not the pre-flight's message: nothing was asked for.
        assert!(!error.contains("Not enough memory"), "{error}");
    }

    /// The algorithm identifier round-trips, `0x00` names nothing, and no byte
    /// this build does not know is accepted.
    #[test]
    fn the_algorithm_identifier_round_trips_and_zero_names_nothing() {
        assert_eq!(KdfAlgorithm::Argon2id.id(), 0x01);
        assert_eq!(
            KdfAlgorithm::from_id(KdfAlgorithm::Argon2id.id()),
            Some(KdfAlgorithm::Argon2id)
        );
        assert_eq!(
            KdfAlgorithm::from_id(0x00),
            None,
            "a zeroed byte must not name a known algorithm"
        );
        for id in 2u8..=255 {
            assert_eq!(KdfAlgorithm::from_id(id), None, "{id:#04x} was accepted");
        }
    }
    use super::*;
    use zeroize::Zeroize;

    // ── Known-Answer Tests ───────────────────────────────────────────────────

    #[test]
    fn kdf_kat_matches_fixed_vector() {
        let key = derive_key(KAT_PASSWORD, &KAT_SALT, &KdfParams::DEFAULT).unwrap();
        assert_eq!(
            *key, KAT_EXPECTED_KEY,
            "Argon2id KAT mismatch: this build derives different keys than the \
             build that wrote existing vaults. Do NOT update the expected bytes."
        );
    }

    /// The second KAT: the same password and salt, a different parameter set,
    /// different bytes.
    ///
    /// SECURITY: this is the vector that fails on a build which reads a file's
    /// parameters and then derives under its own anyway. Such a build reproduces
    /// `KAT_EXPECTED_KEY` perfectly — it *is* the default profile — so the first
    /// KAT cannot see it. Here it would produce the default key for
    /// `KAT_ALT_PARAMS`, which is what the second assertion below forbids by
    /// name.
    #[test]
    fn kdf_kat_at_a_second_parameter_set_matches_its_own_vector() {
        let key = derive_key(KAT_PASSWORD, &KAT_SALT, &KAT_ALT_PARAMS).unwrap();
        assert_eq!(
            *key, KAT_ALT_EXPECTED_KEY,
            "Argon2id KAT mismatch at the alternate parameter set. Do NOT update \
             the expected bytes: this vector is how a build that ignores the \
             parameters a container carries is caught."
        );
        assert_ne!(
            *key, KAT_EXPECTED_KEY,
            "the alternate parameter set derived the default profile's key — this \
             build is not using the parameters it was handed"
        );
    }

    #[test]
    fn kdf_selftest_passes() {
        assert!(
            selftest(),
            "crypto::kdf::selftest() must pass on a sound build"
        );
    }

    /// `BUG-29`: a machine short of memory is not a broken build. With the
    /// memory refused the vectors report the shortage, with the sentence an
    /// unlock would have shown; with it back they match, on the same thread.
    #[test]
    fn a_shortage_of_memory_is_not_a_failed_vector() {
        struct Refusing;
        impl Drop for Refusing {
            fn drop(&mut self) {
                REFUSE_MEMORY.with(|r| r.set(false));
            }
        }
        REFUSE_MEMORY.with(|r| r.set(true));
        {
            let _refusing = Refusing;
            let KnownAnswers::NotEnoughMemory(message) = known_answers() else {
                panic!("a shortage of memory was reported as {:?}", known_answers());
            };
            assert_eq!(message, not_enough_memory(&KdfParams::DEFAULT));
            assert!(message.contains("256 MiB"), "{message}");
            assert!(!selftest(), "nothing was compared, so nothing passed");
            assert!(derive_key(b"x", &KAT_SALT, &KdfParams::DEFAULT).is_err_and(|e| e == message));
        }
        assert_eq!(known_answers(), KnownAnswers::Matched);
    }

    /// `BUG-29`: the working set is refused, not aborted on, when the allocator
    /// has nothing to give — the probe before it cannot promise it will.
    #[test]
    fn a_working_set_that_cannot_be_allocated_is_an_answer_not_an_abort() {
        assert!(Argon2Arena::zeroed(usize::MAX / 1024).is_none());
        let blocks = CHEAP_IN_RANGE.m_cost as usize;
        assert_eq!(
            Argon2Arena::zeroed(blocks).map(|a| a.blocks.len()),
            Some(blocks)
        );
    }

    /// Both vectors are in the startup gate, not only the default one.
    ///
    /// Read off the source. `selftest()`, which is `known_answers()`, is what
    /// `main` and `agamemlock-decrypt`'s `main` run before any vault path
    /// exists, and a gate that checked only the default profile would pass a
    /// build that ignores a container's parameters.
    #[test]
    fn the_startup_gate_runs_both_vectors() {
        let source = include_str!("kdf.rs");
        assert!(
            item_body(source, "pub fn selftest() -> bool {")
                .iter()
                .any(|line| line.trim() == "known_answers() == KnownAnswers::Matched"),
            "the startup self-test no longer runs the vectors"
        );
        let body = item_body(source, "pub fn known_answers() -> KnownAnswers {").join("\n");
        for needle in [
            "KdfParams::DEFAULT",
            "KAT_EXPECTED_KEY",
            "KAT_ALT_PARAMS",
            "KAT_ALT_EXPECTED_KEY",
        ] {
            assert!(
                body.contains(needle),
                "the startup self-test no longer references {needle}"
            );
        }
    }

    // ── `M-05` — the published vectors ───────────────────────────────────────

    /// RFC 4231's two HMAC-SHA-256 vectors reproduce, byte for byte.
    #[test]
    fn hmac_sha256_matches_the_rfc_4231_vectors() {
        assert!(
            hmac_selftest(),
            "HMAC-SHA256 no longer reproduces RFC 4231's published vectors. \
             Do NOT update the expected bytes: they are the specification, not \
             this build's output. The header MAC key is HMAC-SHA256 over the \
             master key, so a changed output means every container already on \
             disk fails its header check."
        );
    }

    /// RFC 5869's HKDF-SHA256 vectors reproduce, byte for byte.
    #[test]
    fn hkdf_sha256_matches_the_rfc_5869_vectors() {
        assert!(
            hkdf_selftest(),
            "HKDF-SHA256 no longer reproduces RFC 5869's published vectors. \
             Do NOT update the expected bytes. Both second secrets are mixed in \
             with HKDF-SHA256 — the TPM supplement and the backup recovery code \
             — so a changed output means no hardware-bound vault opens and no \
             backup opens."
        );
    }

    /// The two new vectors are genuinely different cases, not the same one
    /// twice.
    ///
    /// A pair of vectors is only worth two if they exercise two things. The
    /// HMAC pair differs in key length and data, both keys below SHA-256's
    /// block size — the only path this program's keys take; the HKDF
    /// pair shares an IKM and differs only in salt and info, which is what
    /// makes it prove that the salt and the info reach the derivation.
    #[test]
    fn the_published_vectors_cover_two_cases_each() {
        assert_ne!(
            HMAC_KAT_1_KEY.len(),
            HMAC_KAT_2_KEY.len(),
            "both HMAC vectors use the same key length"
        );
        assert!(
            HMAC_KAT_2_KEY.len() < 64,
            "the second HMAC vector must take the short-key path, as the \
             32-byte master key does"
        );
        assert_ne!(HMAC_KAT_1_TAG, HMAC_KAT_2_TAG);

        assert_eq!(
            HKDF_KAT_1_IKM, HKDF_KAT_3_IKM,
            "the HKDF pair is only a pair because the IKM is held constant"
        );
        assert_ne!(
            HKDF_KAT_1_OKM, HKDF_KAT_3_OKM,
            "the same IKM produced the same output under a different salt and \
             info — the salt and the info are not reaching the derivation"
        );
        // Both outputs are longer than one SHA-256 block, so the expand step's
        // chaining is exercised rather than only its first round.
        assert!(HKDF_KAT_1_OKM.len() > 32 && HKDF_KAT_3_OKM.len() > 32);
    }

    /// `M-01` — `argon2` is compiled with its `zeroize` feature enabled.
    ///
    /// The feature is a line in `Cargo.toml`, and nothing compiled here can
    /// observe it at run time: a `cfg` on a feature reads *this* package's
    /// feature set, never a dependency's, so there is no expression that
    /// returns `false` the day the feature is dropped. The line itself is the
    /// only observable, so the line is what this reads.
    ///
    /// **Why it needs a test rather than a comment.** Dropping the feature
    /// changes no derived byte and fails nothing: both Argon2id vectors above
    /// still match, every round trip still round-trips, and the one difference
    /// is that the crate stops wiping its own copy of the vault key's
    /// pre-image out of freed, pageable memory. A protection whose presence is
    /// invisible is exactly the kind that disappears in a dependency tidy-up
    /// and is noticed by nobody.
    ///
    /// The two KATs are the other half of this pin, in the other direction:
    /// they are what proves that turning the feature *on* changed no output.
    #[test]
    fn argon2_is_built_with_zeroize_enabled() {
        // The manifest, not a generated artefact: `Cargo.lock` records which
        // packages depend on which, and would also move if some *other* crate
        // in the tree pulled `zeroize` into `argon2`. Only this line says that
        // this project asked for it.
        let manifest = include_str!("../../Cargo.toml");
        let declaration = manifest
            .lines()
            .map(str::trim)
            .find(|line| line.starts_with("argon2 ="))
            .expect("Cargo.toml must declare argon2");
        assert!(
            declaration.contains("\"zeroize\""),
            "M-01: Cargo.toml declares argon2 without its `zeroize` feature \
             ({declaration:?}). The feature is what makes the crate wipe the \
             64-byte initial hash and, in `finalize`, the 1024-byte final block \
             and its byte rendering — the direct pre-image of the vault key — \
             instead of dropping them into pageable memory. Re-enabling it \
             changes no derived byte; the two KATs above are the proof."
        );
    }

    #[test]
    fn kdf_kat_uses_the_default_profile() {
        // Guards the vector itself: if someone weakens the default cost
        // profile, the KAT above would still pass only because it was
        // regenerated. Pinning the numbers makes that edit visible.
        //
        // It pins the **default profile** now rather than a global constant,
        // because there is no global constant any more: a container carries its
        // own cost. What this still owns is the profile every write path in this
        // build chooses, which is the cost a new vault is protected by.
        assert_eq!(
            KdfParams::DEFAULT.algorithm,
            KdfAlgorithm::Argon2id,
            "Argon2id is the only algorithm anything writes"
        );
        assert_eq!(
            KdfParams::DEFAULT.m_cost,
            262_144,
            "the default Argon2id memory cost must stay at 256 MiB"
        );
        assert_eq!(
            KdfParams::DEFAULT.t_cost,
            3,
            "the default Argon2id time cost must stay at 3 iterations"
        );
        assert_eq!(
            KdfParams::DEFAULT.p_cost,
            4,
            "the default Argon2id parallelism must stay at 4"
        );
        assert_eq!(OUTPUT_LEN, 32);
        // …and the second vector's profile is genuinely a different one, in all
        // three costs, or it would not catch a build that ignores them.
        assert_ne!(KAT_ALT_PARAMS.m_cost, KdfParams::DEFAULT.m_cost);
        assert_ne!(KAT_ALT_PARAMS.t_cost, KdfParams::DEFAULT.t_cost);
        assert_ne!(KAT_ALT_PARAMS.p_cost, KdfParams::DEFAULT.p_cost);
    }

    const TEST_PASS: &[u8] = b"CorrectHorseBatteryStaple1!";
    const TEST_SALT: [u8; 32] = [0x42u8; 32];

    #[test]
    fn derive_key_is_deterministic() {
        let k1 = derive_key(TEST_PASS, &TEST_SALT, &KdfParams::DEFAULT).unwrap();
        let k2 = derive_key(TEST_PASS, &TEST_SALT, &KdfParams::DEFAULT).unwrap();
        assert_eq!(*k1, *k2);
    }

    #[test]
    fn different_passwords_yield_different_keys() {
        let k1 = derive_key(b"PasswordAbc1!", &TEST_SALT, &KdfParams::DEFAULT).unwrap();
        let k2 = derive_key(b"PasswordXyz9@", &TEST_SALT, &KdfParams::DEFAULT).unwrap();
        assert_ne!(*k1, *k2);
    }

    #[test]
    fn different_salts_yield_different_keys() {
        let salt_a = [0x11u8; 32];
        let salt_b = [0x22u8; 32];
        let k1 = derive_key(TEST_PASS, &salt_a, &KdfParams::DEFAULT).unwrap();
        let k2 = derive_key(TEST_PASS, &salt_b, &KdfParams::DEFAULT).unwrap();
        assert_ne!(*k1, *k2);
    }

    #[test]
    fn derived_key_is_32_bytes() {
        let key = derive_key(TEST_PASS, &TEST_SALT, &KdfParams::DEFAULT).unwrap();
        assert_eq!(key.len(), 32);
    }

    #[test]
    fn derived_key_implements_zeroize() {
        let mut key = derive_key(TEST_PASS, &TEST_SALT, &KdfParams::DEFAULT).unwrap();
        key.zeroize();
        assert_eq!(*key, [0u8; 32]);
    }

    // ── derive_subkeys ────────────────────────────────────────────────────────

    #[test]
    fn subkeys_are_deterministic() {
        let master = derive_key(TEST_PASS, &TEST_SALT, &KdfParams::DEFAULT).unwrap();
        let (enc1, mac1) = derive_subkeys(&master).unwrap();
        let (enc2, mac2) = derive_subkeys(&master).unwrap();
        assert_eq!(*enc1, *enc2);
        assert_eq!(*mac1, *mac2);
    }

    /// `M-02` — nothing caches a derived subkey, and `subkeys()` re-derives on
    /// every call.
    ///
    /// Read off this module's own source, because the property is structural
    /// and no value a test can hold proves it. `M-02` option B — hold only the
    /// master key and derive the subkeys per operation — is what this module
    /// already does, and three things together are what make a subkey's
    /// lifetime one operation:
    ///
    /// 1. [`Subkeys`] is a pair of `Zeroizing`, so dropping the binding wipes
    ///    the bytes instead of handing them back to the allocator intact.
    /// 2. [`SessionKey`] carries no field that could hold a pair. A cache is
    ///    the one edit that would silently turn "for one operation" into "for
    ///    the whole session", and it is the edit a reviewer waves through as a
    ///    performance fix — two HMACs per save look like something to avoid
    ///    until you notice what they buy.
    /// 3. [`SessionKey::subkeys`] takes `&self` and its body is the single call
    ///    to [`derive_subkeys`]: no memoisation, and no `&mut self` to hang one
    ///    off.
    ///
    /// The call sites are the other half, and they are pinned where they can be
    /// seen all at once: `release::no_production_code_holds_a_derived_subkey_past_one_operation`.
    #[test]
    fn nothing_caches_a_derived_subkey() {
        let source = include_str!("kdf.rs");

        // 1. The pair wipes itself when the binding goes out of scope.
        assert!(
            source.contains("pub type Subkeys = (Zeroizing<[u8; 32]>, Zeroizing<[u8; 32]>);"),
            "M-02: `Subkeys` is no longer a pair of `Zeroizing`, so a derived \
             subkey is no longer wiped when the operation that asked for it ends"
        );

        // 2. `SessionKey` holds the master key and header material — and no
        //    derived subkey.
        let fields = source
            .split_once("pub struct SessionKey {")
            .expect("SessionKey must exist")
            .1
            .split_once("\n}")
            .expect("SessionKey must end")
            .0;
        let declared: Vec<&str> = fields
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with("//"))
            .collect();
        assert_eq!(
            declared,
            [
                "salt: [u8; 32],",
                "kdf: KdfParams,",
                "master: DerivedKey,",
                "recovery_code_used: bool,",
            ],
            "M-02: `SessionKey`'s fields changed. A field that can hold a \
             derived subkey turns a per-operation secret into a per-session \
             one, which is the whole of what this finding was about."
        );

        // 3. One derivation per call, and `&self` so there is nowhere to put a
        //    cache even if someone wanted one.
        let body = source
            .split_once("pub fn subkeys(&self) -> Result<Subkeys, String> {")
            .expect(
                "SessionKey::subkeys must keep this signature: `&mut self` is the \
                 room a cache would need",
            )
            .1
            .split_once("\n    }")
            .expect("subkeys must end")
            .0;
        assert_eq!(
            body.trim(),
            "derive_subkeys(&self.master)",
            "M-02: `subkeys()` is no longer exactly one derivation per call"
        );
    }

    #[test]
    fn enc_and_mac_subkeys_differ() {
        let master = derive_key(TEST_PASS, &TEST_SALT, &KdfParams::DEFAULT).unwrap();
        let (enc, mac) = derive_subkeys(&master).unwrap();
        assert_ne!(*enc, *mac, "encryption and MAC subkeys must never be equal");
    }

    // ── F16: memory-locked key guard ──────────────────────────────────────────

    #[test]
    fn derived_key_survives_being_moved() {
        // The key bytes live behind a Box, so moving the guard must not
        // invalidate the VirtualLock taken at construction.
        let key = derive_key(TEST_PASS, &TEST_SALT, &KdfParams::DEFAULT).unwrap();
        let expected = *key;
        let moved = key;
        assert_eq!(*moved, expected);
    }

    #[test]
    fn derived_key_exposes_bytes_as_slice() {
        let key = derive_key(TEST_PASS, &TEST_SALT, &KdfParams::DEFAULT).unwrap();
        assert_eq!(key.as_ref().len(), 32);
        assert_eq!(key.as_ref(), &key[..]);
    }

    #[test]
    fn subkeys_differ_from_master_key() {
        let master = derive_key(TEST_PASS, &TEST_SALT, &KdfParams::DEFAULT).unwrap();
        let (enc, mac) = derive_subkeys(&master).unwrap();
        assert_ne!(*enc, *master);
        assert_ne!(*mac, *master);
    }

    // ── Tests migrated from tests/crypto_correctness.rs (kdf subset) ─────────

    const KDF_TEST_PASSWORD: &[u8] = b"CryptoTest123!@#Secure";
    const KDF_TEST_SALT: [u8; 32] = [0x5Au8; 32];

    #[test]
    fn test_subkey_separation() {
        let master = derive_key(KDF_TEST_PASSWORD, &KDF_TEST_SALT, &KdfParams::DEFAULT).unwrap();
        let (enc_key, mac_key) = derive_subkeys(&master).unwrap();
        assert_ne!(*enc_key, *mac_key);
    }

    #[test]
    fn test_enc_key_not_master() {
        let master = derive_key(KDF_TEST_PASSWORD, &KDF_TEST_SALT, &KdfParams::DEFAULT).unwrap();
        let (enc_key, _mac_key) = derive_subkeys(&master).unwrap();
        assert_ne!(*enc_key, *master);
    }

    // ── derive_recovery_master ───────────────────────────────────────────────

    /// The two second-secret labels cannot be mistaken for one another.
    ///
    /// SECURITY: both mix a second secret into password-derived key material
    /// with HKDF-SHA256 over the vault UUID, and the `info` label is the only
    /// thing that separates the two constructions. They must differ, and neither
    /// may be a prefix of the other — a prefix relationship is the shape in
    /// which two "different" labels can still collide once something
    /// concatenates.
    #[test]
    fn the_two_second_secret_labels_cannot_be_mistaken_for_each_other() {
        assert_ne!(TPM_MIX_INFO, RECOVERY_MIX_INFO);
        assert!(!RECOVERY_MIX_INFO.starts_with(TPM_MIX_INFO));
        assert!(!TPM_MIX_INFO.starts_with(RECOVERY_MIX_INFO));
        // …and neither is one of the subkey labels, which are HMAC keys rather
        // than HKDF info but are the other two domain separators in this file.
        for other in [ENC_SUBKEY_LABEL, MAC_SUBKEY_LABEL] {
            assert_ne!(other, TPM_MIX_INFO);
            assert_ne!(other, RECOVERY_MIX_INFO);
        }
        assert_eq!(RECOVERY_MIX_INFO, b"agamemlock-recovery-code-master-v1");
    }

    /// Mixing a code in changes the master key, so it changes both subkeys —
    /// which is what makes the header HMAC depend on the code.
    ///
    /// SECURITY: this is the difference from the TPM path, measured. The TPM
    /// mix changes only the encryption key; this one changes the MAC key too,
    /// and the MAC key is what the header HMAC is verified under. Without that,
    /// a wrong code would verify the header and fail the body — reporting *"the
    /// password is correct"* for a file whose second secret was wrong.
    #[test]
    fn the_recovery_mix_changes_both_subkeys() {
        let code = RecoveryCode::generate().unwrap();
        let uuid = [0x5Au8; 16];

        let password_only = derive_key(TEST_PASS, &TEST_SALT, &KdfParams::DEFAULT).unwrap();
        let (enc_plain, mac_plain) = derive_subkeys(&password_only).unwrap();

        let mixed = derive_recovery_master(&password_only, &code, &uuid).unwrap();
        let (enc_mixed, mac_mixed) = derive_subkeys(&mixed).unwrap();

        assert_ne!(*mixed, *password_only, "the master key did not change");
        assert_ne!(
            *enc_mixed, *enc_plain,
            "the encryption subkey did not change"
        );
        assert_ne!(
            *mac_mixed, *mac_plain,
            "the MAC subkey did not change — a wrong code would verify the header"
        );
    }

    /// The mix is deterministic in all three of its inputs, and changing any one
    /// of them changes the key.
    #[test]
    fn the_recovery_mix_depends_on_every_input() {
        let master = derive_key(TEST_PASS, &TEST_SALT, &KdfParams::DEFAULT).unwrap();
        let other_master = derive_key(b"PasswordXyz9@", &TEST_SALT, &KdfParams::DEFAULT).unwrap();
        let code = RecoveryCode::generate().unwrap();
        let other_code = RecoveryCode::generate().unwrap();
        let uuid = [0x11u8; 16];
        let other_uuid = [0x22u8; 16];

        let base = derive_recovery_master(&master, &code, &uuid).unwrap();
        assert_eq!(
            *derive_recovery_master(&master, &code, &uuid).unwrap(),
            *base,
            "the mix is not deterministic"
        );
        assert_ne!(
            *derive_recovery_master(&other_master, &code, &uuid).unwrap(),
            *base,
            "a different password gave the same key"
        );
        assert_ne!(
            *derive_recovery_master(&master, &other_code, &uuid).unwrap(),
            *base,
            "a different recovery code gave the same key"
        );
        assert_ne!(
            *derive_recovery_master(&master, &code, &other_uuid).unwrap(),
            *base,
            "a different vault UUID gave the same key"
        );
    }

    /// A code never replaces any of the Argon2id work.
    ///
    /// The password still goes through Argon2id under the cost the file carries,
    /// and the code is mixed into the *output* of that. Read off the source,
    /// because the failure mode is a derivation that quietly skips the expensive
    /// half — which no return value would show.
    #[test]
    fn the_recovery_path_still_pays_for_argon2id() {
        let source = include_str!("kdf.rs");
        let body = source
            .split_once("pub fn for_salt_with_recovery_code(")
            .expect("for_salt_with_recovery_code must exist")
            .1;
        let body = body.split_once("\n    }").expect("the function must end").0;
        let at = |needle: &str| {
            body.find(needle)
                .unwrap_or_else(|| panic!("the recovery path no longer contains {needle:?}"))
        };
        assert!(
            at("derive_key(password, &salt, kdf)") < at("derive_recovery_master("),
            "the code must be mixed into the Argon2id output, not instead of it"
        );
        assert!(
            body.contains("recovery_code_used: true"),
            "the key must record that a code went into it"
        );
    }

    /// The two constructors differ in exactly one visible way: whether the key
    /// they build requires a recovery code.
    #[test]
    fn only_the_recovery_constructors_mark_the_key() {
        let code = RecoveryCode::generate().unwrap();
        let uuid = [0x33u8; 16];

        assert!(!SessionKey::fresh(TEST_PASS)
            .unwrap()
            .requires_recovery_code());
        assert!(
            !SessionKey::for_salt(TEST_PASS, TEST_SALT, &KdfParams::DEFAULT)
                .unwrap()
                .requires_recovery_code()
        );
        assert!(
            SessionKey::fresh_with_recovery_code(TEST_PASS, &code, &uuid)
                .unwrap()
                .requires_recovery_code()
        );
        assert!(SessionKey::for_salt_with_recovery_code(
            TEST_PASS,
            TEST_SALT,
            &KdfParams::DEFAULT,
            &code,
            &uuid
        )
        .unwrap()
        .requires_recovery_code());

        // A fresh key rotates the salt; the pinned one does not — the same rule
        // as without a code.
        let a = SessionKey::fresh_with_recovery_code(TEST_PASS, &code, &uuid).unwrap();
        let b = SessionKey::fresh_with_recovery_code(TEST_PASS, &code, &uuid).unwrap();
        assert_ne!(a.salt(), b.salt());
        assert_eq!(a.kdf(), &KdfParams::DEFAULT);
    }

    // ── derive_tpm_enc_key ────────────────────────────────────────────────────

    #[test]
    fn tpm_enc_key_is_deterministic() {
        let enc = [0x11u8; 32];
        let sup = [0x22u8; 32];
        let uuid = [0x33u8; 16];
        let k1 = derive_tpm_enc_key(&enc, &sup, &uuid).unwrap();
        let k2 = derive_tpm_enc_key(&enc, &sup, &uuid).unwrap();
        assert_eq!(*k1, *k2);
    }

    #[test]
    fn tpm_enc_key_differs_from_enc_subkey() {
        let enc = [0x11u8; 32];
        let sup = [0x22u8; 32];
        let uuid = [0x33u8; 16];
        let k = derive_tpm_enc_key(&enc, &sup, &uuid).unwrap();
        assert_ne!(*k, enc);
    }

    #[test]
    fn tpm_enc_key_changes_with_different_supplement() {
        let enc = [0x11u8; 32];
        let sup1 = [0x22u8; 32];
        let sup2 = [0x33u8; 32];
        let uuid = [0x44u8; 16];
        let k1 = derive_tpm_enc_key(&enc, &sup1, &uuid).unwrap();
        let k2 = derive_tpm_enc_key(&enc, &sup2, &uuid).unwrap();
        assert_ne!(*k1, *k2);
    }

    #[test]
    fn tpm_enc_key_changes_with_different_uuid() {
        let enc = [0x11u8; 32];
        let sup = [0x22u8; 32];
        let uuid1 = [0x44u8; 16];
        let uuid2 = [0x55u8; 16];
        let k1 = derive_tpm_enc_key(&enc, &sup, &uuid1).unwrap();
        let k2 = derive_tpm_enc_key(&enc, &sup, &uuid2).unwrap();
        assert_ne!(*k1, *k2);
    }

    #[test]
    fn tpm_enc_key_is_32_bytes() {
        let enc = [0x11u8; 32];
        let sup = [0x22u8; 32];
        let uuid = [0x33u8; 16];
        let k = derive_tpm_enc_key(&enc, &sup, &uuid).unwrap();
        assert_eq!(k.len(), 32);
    }
}
