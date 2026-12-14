//! `M-16` — a Windows session lock seals the vault.
//!
//! `Win+L` used to leave an unlocked vault unlocked behind the lock screen, so
//! anyone who knew the *Windows* password walked up to open notes without ever
//! being asked for the vault's. The mechanism to close it already existed —
//! `App::lock` and the save that precedes it — and what was missing was only the
//! trigger. This is that trigger, and nothing else: it decides nothing, saves
//! nothing and locks nothing.
//!
//! # How the message is seen
//!
//! `WTSRegisterSessionNotification` asks Windows to post `WM_WTSSESSION_CHANGE`
//! to a window, and Windows posts it to that window's **window procedure**. The
//! window belongs to `winit`, which has no hook for a raw message, so the
//! procedure is subclassed: [`watch_session_state`] finds this process's
//! top-level window, swaps in [`hooked_wndproc`] with
//! `SetWindowLongPtrW(GWLP_WNDPROC)`, and keeps the original to chain to.
//!
//! **Every message is chained, including this one.** The hook reads
//! `WTS_SESSION_LOCK`, sets one flag and passes the message on, so `winit` sees
//! exactly the stream it would have seen without the hook. A subclass that
//! swallowed a message would be a subclass that could break input, IME or DPI
//! handling in ways nothing here would notice.
//!
//! # What it hooks, and what it does not
//!
//! `WTS_SESSION_LOCK` only — the desktop lock, which is what `Win+L` does and
//! what `M-16` decided. A logoff, a console disconnect and a remote disconnect
//! are different notifications and are deliberately not wired: each is a
//! separate decision about a different situation, and widening the trigger here
//! would be answering questions the owner has not been asked. §16 records the
//! boundary.
//!
//! # Fail-open
//!
//! A registration Windows refuses, or a window that is not there yet, leaves
//! the application exactly as it was — the vault still opens, the auto-lock
//! countdown still runs, and `Win+L` simply does not lock. Same rule as
//! `security::single_instance` (§6.9) and `security::screenshot` (§6.6): a
//! platform call that does not take must never become an inability to open your
//! own notes.
//!
//! None of this path executes anywhere but Windows, and the message cannot be
//! produced without a real session — §15.

use std::sync::atomic::{AtomicBool, Ordering};

/// Set by [`hooked_wndproc`] when Windows reports the session locked, and
/// cleared by the one reader.
///
/// A flag rather than a channel, and `Relaxed` is enough: it is written from the
/// window procedure and read from the frame loop, both of which are the UI
/// thread — the procedure runs inside `winit`'s own pump. What it carries is one
/// bit about an event that has already happened, so a second lock arriving
/// before the first has been read is the same answer, not a lost one.
static SESSION_LOCKED: AtomicBool = AtomicBool::new(false);

/// Whether a session lock has been reported since this was last called, and
/// clears it.
///
/// Taking rather than peeking is what makes one `Win+L` lock once: the signal is
/// about an event, and an event that has been acted on is spent.
#[must_use]
pub fn take_session_lock_signal() -> bool {
    // A test raises the signal on its own thread, because `cargo test` runs
    // them in parallel and this one flag stands for a process-global Windows
    // notification: a per-thread signal in a test build is the difference
    // between a suite that proves the routing and a suite that locks other
    // tests' vaults at random. The statement is `#[cfg(test)]`, the same shape
    // as `platform::vault_dir()`'s override, and the real flag below is still
    // the one production reads.
    #[cfg(test)]
    if TEST_SIGNAL.with(std::cell::Cell::take) {
        return true;
    }
    SESSION_LOCKED.swap(false, Ordering::Relaxed)
}

#[cfg(test)]
thread_local! {
    /// The session-lock signal a test raised on *this* thread. See
    /// [`take_session_lock_signal`] for why it is not the static.
    static TEST_SIGNAL: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Pretends Windows reported a session lock, so the routing can be driven here.
///
/// **Test-only door.** Everything between the Win32 notification and the flag
/// is Windows-only and cannot be executed on this platform at all; what *can* be
/// executed is what the application does once the flag is set, and that is the
/// half that decides whether the vault is sealed. Without this there would be no
/// test of it.
#[cfg(test)]
pub(crate) fn signal_session_lock_for_test() {
    TEST_SIGNAL.with(|signal| signal.set(true));
}

/// Asks Windows to report session state changes to this process, once.
///
/// Called once a frame and idempotent: the first call that finds a window
/// installs the hook and every later one returns immediately. It is a frame
/// retry for the same reason the screen-capture exclusion is one — the native
/// window does not exist on the first egui passes — and it is not a field of
/// `App` because there is one window and one process, so there is nothing
/// per-instance to remember.
///
/// Does nothing on a non-Windows target.
/// Whether the session-change hook is installed — for the development frame
/// trace, which records every frame on which [`watch_session_state`] still had
/// to touch the window. Always `true` off Windows, where there is nothing to
/// install.
#[cfg(feature = "frame-trace")]
pub fn watching() -> bool {
    #[cfg(target_os = "windows")]
    {
        INSTALLED.load(Ordering::Relaxed)
    }
    #[cfg(not(target_os = "windows"))]
    {
        true
    }
}

pub fn watch_session_state() {
    #[cfg(target_os = "windows")]
    windows_watch_session_state();
}

// ── Windows ───────────────────────────────────────────────────────────────────

/// `NOTIFY_FOR_THIS_SESSION`, from the Win32 headers.
///
/// Not present in winapi 0.3.9's `um::wtsapi32`, which declares one function and
/// no constants — see this module's header and the `wtsapi32` note in
/// `Cargo.toml`. This process wants its *own* session's notifications: it runs
/// as one user in one session, and `NOTIFY_FOR_ALL_SESSIONS` would report locks
/// in other users' sessions, which say nothing about whether this vault's
/// screen is covered.
#[cfg(target_os = "windows")]
const NOTIFY_FOR_THIS_SESSION: winapi::shared::minwindef::DWORD = 0;

// `WTSRegisterSessionNotification` is in `wtsapi32.lib` — which the `wtsapi32`
// feature is enabled to link — but is not declared by winapi 0.3.9, whose
// `um::wtsapi32` module contains only `WTSQueryUserToken`. Declared here per the
// Win32 headers, the same way `security::screenshot` defines the
// `WDA_EXCLUDEFROMCAPTURE` constant that crate also lacks.
#[cfg(target_os = "windows")]
#[allow(unsafe_code)]
extern "system" {
    fn WTSRegisterSessionNotification(
        hWnd: winapi::shared::windef::HWND,
        dwFlags: winapi::shared::minwindef::DWORD,
    ) -> winapi::shared::minwindef::BOOL;
}

/// The window procedure that was in place before [`hooked_wndproc`] replaced it,
/// as the integer `SetWindowLongPtrW` returned.
///
/// Stored as an integer because that is what the Win32 API deals in; turned back
/// into a function pointer at the one place it is called.
#[cfg(target_os = "windows")]
static ORIGINAL_WNDPROC: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Whether the hook is in place, so the frame retry stops.
#[cfg(target_os = "windows")]
static INSTALLED: AtomicBool = AtomicBool::new(false);

/// Finds this process's top-level window, subclasses it and registers for
/// session notifications.
///
/// The window is found with the same `EnumWindows` + `GetCurrentProcessId` pass
/// `security::screenshot` uses, and for the same reason: `GetForegroundWindow`
/// is whichever window the *desktop* has in front, which during start-up may be
/// the shell or the terminal that launched this.
///
/// **It must be a window on *this* thread**, which is the one condition
/// `screenshot`'s pass does not need and this one does. Window messages are
/// dispatched by whichever thread's message pump owns the window, and the pump
/// that runs is `winit`'s, on the thread this function is called from. A window
/// belonging to another thread of this process would be hooked successfully,
/// registered successfully, and would never have `WM_WTSSESSION_CHANGE`
/// dispatched to it — a failure with nothing to see. `GetWindowThreadProcessId`
/// answers both halves in one call, so the check costs nothing.
///
/// Both halves have to succeed for the hook to be worth having — a registration
/// with no subclass posts a message nothing reads, and a subclass with no
/// registration reads a message Windows never sends — so `INSTALLED` is set only
/// when both did, and the frame retry goes on until then.
#[cfg(target_os = "windows")]
#[allow(unsafe_code)]
fn windows_watch_session_state() {
    use winapi::shared::basetsd::LONG_PTR;
    use winapi::shared::minwindef::{BOOL, LPARAM, TRUE};
    use winapi::shared::windef::HWND;
    use winapi::um::processthreadsapi::{GetCurrentProcessId, GetCurrentThreadId};
    use winapi::um::winuser::{
        EnumWindows, GetWindowThreadProcessId, SetWindowLongPtrW, GWLP_WNDPROC,
    };

    // Declared before any statement in this function: `clippy::pedantic`'s
    // `items_after_statements` is denied here, and `security::screenshot`'s
    // enumeration has the same shape for the same reason.
    unsafe extern "system" fn callback(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let mut pid = 0u32;
        // SAFETY: `hwnd` is supplied by EnumWindows and is valid for the
        // duration of the callback; `pid` is a live local. The return value is
        // the owning *thread*, which is the other half of the test below.
        let thread = unsafe { GetWindowThreadProcessId(hwnd, &raw mut pid) };
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let want_pid = lparam as u32;
        // SAFETY: a parameterless Win32 call returning this thread's id.
        let want_thread = unsafe { GetCurrentThreadId() };
        if pid != want_pid || thread != want_thread || INSTALLED.load(Ordering::Relaxed) {
            return TRUE;
        }

        // SAFETY: `hooked_wndproc` has exactly the `WNDPROC` signature, and a
        // function pointer is a valid `LONG_PTR` on both Windows targets this
        // builds for (64-bit, where `LONG_PTR` is pointer-sized). The call
        // installs it on a window this process owns and returns the procedure it
        // replaced, which is kept so every message can be chained to it.
        //
        // Through `*const ()` rather than straight to the integer: a direct
        // function-item-to-integer cast is `function_casts_as_integer`, and this
        // crate is built with `-D warnings`.
        let previous = unsafe {
            SetWindowLongPtrW(hwnd, GWLP_WNDPROC, hooked_wndproc as *const () as LONG_PTR)
        };
        if previous == 0 {
            // The swap failed; the window keeps the procedure it had. Nothing to
            // undo, and the next frame tries again.
            return TRUE;
        }
        #[allow(clippy::cast_sign_loss)]
        ORIGINAL_WNDPROC.store(previous as usize, Ordering::Relaxed);

        // SAFETY: a plain Win32 call on a window this process owns, taking a
        // documented flag by value. It reports failure through its return value
        // and touches no memory of ours.
        let registered = unsafe { WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION) };
        if registered != 0 {
            INSTALLED.store(true, Ordering::Relaxed);
            return 0; // stop enumerating: one window is enough
        }

        // Registration refused. The subclass is harmless — it chains every
        // message — but it is put back so a later retry starts from the state it
        // found, and so nothing is left hooked for a notification that will
        // never arrive.
        //
        // SAFETY: as above, with the procedure this function replaced.
        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_WNDPROC, previous);
        }
        ORIGINAL_WNDPROC.store(0, Ordering::Relaxed);
        TRUE
    }

    if INSTALLED.load(Ordering::Relaxed) {
        return;
    }

    // SAFETY: `callback` matches the WNDENUMPROC signature and the LPARAM is a
    // plain integer, not a pointer.
    #[allow(clippy::cast_possible_wrap)]
    unsafe {
        EnumWindows(Some(callback), GetCurrentProcessId() as LPARAM);
    }
}

/// The subclassed window procedure: reads `WTS_SESSION_LOCK` and chains.
///
/// **It does the least a window procedure can do.** It runs inside `winit`'s
/// message pump, on the UI thread, in the middle of whatever the application
/// was doing — so it sets one flag and returns the original procedure's answer.
/// The vault is locked later, from the frame loop, by
/// `App::lock_if_session_locked`: the save that precedes a lock writes a file,
/// and the teardown reads and wipes application state that nothing outside the
/// frame loop may touch.
///
/// **Every message is chained, this one included.** `winit` sees the stream it
/// would have seen without the hook. A procedure that swallowed a message could
/// break input, IME or DPI handling in ways nothing in this repository would
/// notice.
#[cfg(target_os = "windows")]
#[allow(unsafe_code)]
unsafe extern "system" fn hooked_wndproc(
    hwnd: winapi::shared::windef::HWND,
    msg: winapi::shared::minwindef::UINT,
    wparam: winapi::shared::minwindef::WPARAM,
    lparam: winapi::shared::minwindef::LPARAM,
) -> winapi::shared::minwindef::LRESULT {
    use winapi::um::winuser::{
        CallWindowProcW, DefWindowProcW, WM_WTSSESSION_CHANGE, WTS_SESSION_LOCK,
    };

    if msg == WM_WTSSESSION_CHANGE && wparam == WTS_SESSION_LOCK {
        SESSION_LOCKED.store(true, Ordering::Relaxed);
    }

    let original = ORIGINAL_WNDPROC.load(Ordering::Relaxed);
    if original == 0 {
        // Unreachable in practice — the procedure is only installed once the
        // original has been stored — but a window procedure must answer, and
        // `DefWindowProcW` is the answer for a message nobody handled.
        //
        // SAFETY: a plain Win32 call with the arguments Windows handed us.
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }
    // SAFETY: `original` is the `LONG_PTR` `SetWindowLongPtrW` returned for this
    // same window, which is by definition a `WNDPROC` — the previous procedure
    // of the window being subclassed — and it is never written back to zero
    // while the hook is installed. `transmute` rather than a cast because Rust
    // has no integer-to-function-pointer cast; the width is the same on both
    // 64-bit Windows targets this builds for.
    let previous: winapi::um::winuser::WNDPROC = Some(unsafe {
        std::mem::transmute::<
            usize,
            unsafe extern "system" fn(
                winapi::shared::windef::HWND,
                winapi::shared::minwindef::UINT,
                winapi::shared::minwindef::WPARAM,
                winapi::shared::minwindef::LPARAM,
            ) -> winapi::shared::minwindef::LRESULT,
        >(original)
    });
    // SAFETY: `previous` is that window's own earlier procedure and the four
    // arguments are the ones Windows handed this one, unmodified.
    unsafe { CallWindowProcW(previous, hwnd, msg, wparam, lparam) }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    /// The signal is consumed by the one reader, so one session lock locks once.
    ///
    /// `take` rather than peek is what makes that true: a signal left set would
    /// lock the vault again on the next frame, and again, which on the lock
    /// screen is a teardown repeated for ever over an event that happened once.
    #[test]
    fn the_signal_is_taken_rather_than_left_set() {
        signal_session_lock_for_test();
        assert!(take_session_lock_signal(), "the signal was not seen");
        assert!(
            !take_session_lock_signal(),
            "the signal survived being read, so one Win+L would lock twice"
        );
    }

    /// Asking for the watch is safe on any platform and never panics.
    ///
    /// On Windows it is called once a frame until it takes; here it does
    /// nothing, and what is asserted is that "does nothing" is really nothing —
    /// the frame loop calls it unconditionally.
    #[test]
    fn watching_is_harmless_and_repeatable() {
        for _ in 0..3 {
            watch_session_state();
        }
    }
}
