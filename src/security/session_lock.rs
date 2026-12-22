//! `M-16` — a Windows session lock seals the vault — and `BUG-27` — a Windows
//! session that ends does not take the user's edits with it.
//!
//! `Win+L` used to leave an unlocked vault unlocked behind the lock screen, so
//! anyone who knew the *Windows* password walked up to open notes without ever
//! being asked for the vault's. And shutting down, restarting or signing out with
//! an edit in the editor ended the process with the edit in it: the window is
//! never asked to close, so the `✕` guard that would have said something never
//! ran. The mechanism for both already existed — `App::lock` and the save that
//! precedes it — and what was missing was only the trigger. This is that
//! trigger, and nothing else: it decides nothing, saves nothing and locks
//! nothing.
//!
//! # How the messages are seen
//!
//! Windows reports both to a window, through its **window procedure**:
//! `WM_WTSSESSION_CHANGE`, which `WTSRegisterSessionNotification` asks for, and
//! `WM_ENDSESSION`, which every top-level window gets. The window belongs to
//! `winit`, which has no hook for a raw message, so the procedure is subclassed:
//! [`watch_session_state`] takes the application's own window
//! (`security::app_window`), swaps in [`hooked_wndproc`] with
//! `SetWindowLongPtrW(GWLP_WNDPROC)`, and keeps the original to chain to.
//!
//! **Every message is chained, these included.** The hook reads the message,
//! sets one flag, has the application run a frame and passes the message on, so
//! `winit` sees the stream it would have seen without the hook. A subclass that
//! swallowed a message would be a subclass that could break input, IME or DPI
//! handling in ways nothing here would notice.
//!
//! # Why a frame is run from the hook
//!
//! The flag is acted on by the frame loop, and only there: the save and the
//! teardown read and wipe application state that nothing outside a frame may
//! touch. But a frame has to come, and **in time**:
//!
//! * once `WM_ENDSESSION` has been answered Windows may end the process, so the
//!   edits have to be on disk before the hook returns;
//! * on a session lock an idle window has no reason of its own to paint before
//!   the countdown label changes, which is up to a minute away — a minute in
//!   which the vault stayed open behind the Windows lock screen.
//!
//! So the hook hands `winit`'s own procedure a `WM_PAINT` before it chains the
//! message. That is the message `winit` turns into one frame of the application,
//! synchronously — `App::logic` first, which is what reads the flag — and it
//! does so for a minimised window too. A message that arrives while a frame is
//! already running is the one case that cannot be answered at once: `winit`
//! keeps the request and paints as soon as that frame is over.
//!
//! # What it hooks, and what it does not
//!
//! `WTS_SESSION_LOCK` — the desktop lock, which is what `Win+L` does and what
//! `M-16` decided — and `WM_ENDSESSION` with the session really ending. A
//! console disconnect and a remote disconnect are different notifications and
//! are deliberately not wired: each is a separate decision about a different
//! situation, and widening the trigger here would be answering questions the
//! owner has not been asked. §16 records the boundary.
//!
//! `WM_QUERYENDSESSION`, the question before the end, is left to `winit` and
//! `DefWindowProcW`, which answer "go ahead": this application never holds up a
//! shutdown.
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
//! The Win32 half executes nowhere but on Windows, and Windows sends these
//! messages only for a real session — §15 has what a test can and cannot reach.

#[cfg(any(target_os = "windows", feature = "frame-trace"))]
use std::sync::atomic::AtomicBool;
use std::sync::atomic::AtomicU8;
use std::sync::atomic::Ordering;

/// What Windows can report about the session that the application acts on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Signal {
    /// The session was locked (`WTS_SESSION_LOCK`).
    Locked = 0b01,
    /// The session is ending: a shutdown, a restart, a sign-out, or Windows
    /// asking this application to close for an update (`WM_ENDSESSION`).
    Ending = 0b10,
}

/// The signals [`hooked_wndproc`] has raised and the frame loop has not yet
/// taken, one bit each.
///
/// Flags rather than a channel, and `Relaxed` is enough: they are written from
/// the window procedure and read from the frame loop, both of which are the UI
/// thread — the procedure runs inside `winit`'s own pump. What each carries is
/// one bit about an event that has already happened, so a second lock arriving
/// before the first has been read is the same answer, not a lost one.
static RAISED: AtomicU8 = AtomicU8::new(0);

#[cfg(test)]
thread_local! {
    /// The signals raised on *this* thread, which is where a test build keeps
    /// them.
    ///
    /// `cargo test` runs tests in parallel and [`RAISED`] stands for
    /// process-global Windows notifications: per-thread signals in a test build
    /// are the difference between a suite that proves the routing and a suite
    /// that locks other tests' vaults at random. The same shape as
    /// `platform::vault_dir()`'s override, and [`RAISED`] is still what
    /// production reads.
    static RAISED_HERE: std::cell::Cell<u8> = const { std::cell::Cell::new(0) };
}

/// Records that Windows reported `signal`.
#[cfg(any(target_os = "windows", test))]
fn raise(signal: Signal) {
    #[cfg(test)]
    RAISED_HERE.with(|raised| raised.set(raised.get() | signal as u8));
    #[cfg(not(test))]
    RAISED.fetch_or(signal as u8, Ordering::Relaxed);
}

/// Whether `signal` has been raised since this was last called, and clears it.
///
/// Taking rather than peeking is what makes one `Win+L` lock once: the signal is
/// about an event, and an event that has been acted on is spent.
fn take(signal: Signal) -> bool {
    let bit = signal as u8;
    #[cfg(test)]
    if RAISED_HERE.with(|raised| raised.replace(raised.get() & !bit) & bit) != 0 {
        return true;
    }
    RAISED.fetch_and(!bit, Ordering::Relaxed) & bit != 0
}

/// Whether a session lock has been reported since this was last called, and
/// clears it.
#[must_use]
pub fn take_session_lock_signal() -> bool {
    take(Signal::Locked)
}

/// Whether Windows has reported the end of the session since this was last
/// called, and clears it (`BUG-27`).
#[must_use]
pub fn take_session_end_signal() -> bool {
    take(Signal::Ending)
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
    raise(Signal::Locked);
}

/// Pretends Windows is ending the session; the same door for `BUG-27`.
#[cfg(test)]
pub(crate) fn signal_session_end_for_test() {
    raise(Signal::Ending);
}

/// Whether the session-change hook is installed — for the development frame
/// trace, which records every frame on which [`watch_session_state`] still had
/// to touch the window. Always `true` off Windows, where there is nothing to
/// install.
#[cfg(feature = "frame-trace")]
pub fn watching() -> bool {
    #[cfg(target_os = "windows")]
    {
        HOOKED.load(Ordering::Relaxed) && REGISTERED.load(Ordering::Relaxed)
    }
    #[cfg(not(target_os = "windows"))]
    {
        true
    }
}

/// Asks Windows to report session state changes to this process, once.
///
/// Called once a frame and idempotent: the first call hooks the application's
/// window and registers it, and every later one returns immediately. It is a
/// frame retry because Windows can refuse the registration for a moment — an
/// application started with the session, before the Remote Desktop Services are
/// up — and it is not a field of `App` because there is one window and one
/// process, so there is nothing per-instance to remember.
///
/// Does nothing on a non-Windows target.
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

/// Whether the window procedure is hooked.
#[cfg(target_os = "windows")]
static HOOKED: AtomicBool = AtomicBool::new(false);

/// Whether Windows has accepted the registration for session changes, so the
/// frame retry stops.
#[cfg(target_os = "windows")]
static REGISTERED: AtomicBool = AtomicBool::new(false);

/// Hooks the application's own window and registers it for session changes.
///
/// `BUG-34`: the window is the one eframe created the application with
/// (`security::app_window`). It used to be the first top-level window of this
/// thread that `EnumWindows` listed, and nothing says that is the application's:
/// `winit` keeps a window for its own events on the same thread, and the input
/// method adds one. A hook on such a window works for as long as that window
/// stands, and then `Win+L` locks nothing, silently.
///
/// The two steps are separate because they serve different messages:
/// `WM_ENDSESSION` reaches a hooked window with no registration at all, so a
/// registration that is refused must not cost that half. Only the registration
/// is retried.
#[cfg(target_os = "windows")]
fn windows_watch_session_state() {
    if REGISTERED.load(Ordering::Relaxed) {
        return;
    }
    let Some(window) = super::app_window::get() else {
        return;
    };
    let hwnd = window.get() as winapi::shared::windef::HWND;
    if hook(hwnd) && register(hwnd) {
        REGISTERED.store(true, Ordering::Relaxed);
    }
}

/// Puts [`hooked_wndproc`] in front of `hwnd`'s own window procedure, once.
/// `false` when Windows refused, and the window keeps the procedure it had.
///
/// **`hwnd` must belong to the calling thread.** Messages are dispatched by the
/// thread that owns the window, and the hook's state is read by the frame loop
/// on that same thread. The application's window does: eframe creates it on the
/// thread that runs the event loop, which is the one every frame runs on.
#[cfg(target_os = "windows")]
#[allow(unsafe_code)]
fn hook(hwnd: winapi::shared::windef::HWND) -> bool {
    use winapi::shared::basetsd::LONG_PTR;
    use winapi::um::winuser::{SetWindowLongPtrW, GWLP_WNDPROC};

    if HOOKED.load(Ordering::Relaxed) {
        return true;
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
    let previous =
        unsafe { SetWindowLongPtrW(hwnd, GWLP_WNDPROC, hooked_wndproc as *const () as LONG_PTR) };
    if previous == 0 {
        // The swap failed; the window keeps the procedure it had. Nothing to
        // undo, and the next frame tries again.
        return false;
    }
    #[allow(clippy::cast_sign_loss)]
    ORIGINAL_WNDPROC.store(previous as usize, Ordering::Relaxed);
    HOOKED.store(true, Ordering::Relaxed);
    true
}

/// Asks Windows to post this session's changes to `hwnd`.
#[cfg(target_os = "windows")]
#[allow(unsafe_code)]
fn register(hwnd: winapi::shared::windef::HWND) -> bool {
    // SAFETY: a plain Win32 call on a window this process owns, taking a
    // documented flag by value. It reports failure through its return value
    // and touches no memory of ours.
    unsafe { WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION) != 0 }
}

/// What `msg` says about the session, or `None` for every other message.
///
/// `WM_ENDSESSION` carries in `wparam` whether the session is really ending:
/// zero means another application, or the user, called the shutdown off after
/// this one had been asked, and there is nothing to act on.
#[cfg(target_os = "windows")]
fn signal_of(
    msg: winapi::shared::minwindef::UINT,
    wparam: winapi::shared::minwindef::WPARAM,
) -> Option<Signal> {
    use winapi::um::winuser::{WM_ENDSESSION, WM_WTSSESSION_CHANGE, WTS_SESSION_LOCK};

    match msg {
        WM_WTSSESSION_CHANGE if wparam == WTS_SESSION_LOCK => Some(Signal::Locked),
        WM_ENDSESSION if wparam != 0 => Some(Signal::Ending),
        _ => None,
    }
}

/// The subclassed window procedure: raises a [`Signal`], has the application
/// run a frame on it, and chains the message.
///
/// **It touches no application state.** It runs inside `winit`'s message pump,
/// on the UI thread. The vault is saved and locked by the frame —
/// `App::lock_if_session_locked` and `App::close_if_session_ending`, from
/// `App::logic` — which `winit` runs from its own procedure when it is handed
/// `WM_PAINT`. If the message arrived in the middle of a frame, `winit` answers
/// that `WM_PAINT` by asking for another frame after this one, and the signal
/// is still there for it.
///
/// **Every message is chained, these included.** `winit` sees the stream it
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
    use winapi::um::winuser::WM_PAINT;

    if let Some(signal) = signal_of(msg, wparam) {
        raise(signal);
        // SAFETY: the window's own earlier procedure, given a message with no
        // parameters. Windows leaves painting outside a paint request to the
        // application: `BeginPaint` then reports an empty area, which is what
        // `winit`'s procedure makes of it after it has run the frame.
        unsafe { call_original(hwnd, WM_PAINT, 0, 0) };
    }
    // SAFETY: the four arguments are the ones Windows handed this procedure,
    // unmodified.
    unsafe { call_original(hwnd, msg, wparam, lparam) }
}

/// Calls the procedure [`hooked_wndproc`] replaced.
///
/// # Safety
///
/// `hwnd` is the hooked window, and the other three are a message its original
/// procedure may be given.
#[cfg(target_os = "windows")]
#[allow(unsafe_code)]
unsafe fn call_original(
    hwnd: winapi::shared::windef::HWND,
    msg: winapi::shared::minwindef::UINT,
    wparam: winapi::shared::minwindef::WPARAM,
    lparam: winapi::shared::minwindef::LPARAM,
) -> winapi::shared::minwindef::LRESULT {
    use winapi::um::winuser::{CallWindowProcW, DefWindowProcW};

    let original = ORIGINAL_WNDPROC.load(Ordering::Relaxed);
    if original == 0 {
        // Unreachable in practice — the procedure is only installed once the
        // original has been stored — but a window procedure must answer, and
        // `DefWindowProcW` is the answer for a message nobody handled.
        //
        // SAFETY: a plain Win32 call with the arguments the caller vouches for.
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
    // SAFETY: `previous` is that window's own earlier procedure, and the caller
    // vouches for the message.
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

    /// A session lock and a session end are two events, and taking one leaves
    /// the other for its own reader.
    #[test]
    fn the_two_signals_do_not_stand_in_for_each_other() {
        signal_session_lock_for_test();
        assert!(!take_session_end_signal(), "Win+L was read as a shutdown");
        signal_session_end_for_test();
        assert!(take_session_end_signal());
        assert!(
            take_session_lock_signal(),
            "taking the end of the session spent the lock as well"
        );
        assert!(!take_session_end_signal());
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

    /// `BUG-27`, the Win32 half: a hooked window turns the two messages into a
    /// signal and a frame **before** the message is answered, answers every
    /// message as the window itself would have, and does nothing about a
    /// shutdown that was called off.
    ///
    /// The window is a real one, with a procedure that stands in for `winit`'s:
    /// `WM_PAINT` is where `winit` runs a frame, so that is where the signal is
    /// read here, as `App::logic` reads it. The messages are sent the way
    /// Windows sends them. This is the one test that hooks a window — the hook's
    /// state is process-wide.
    #[cfg(target_os = "windows")]
    #[test]
    #[allow(unsafe_code, clippy::too_many_lines)]
    fn a_hooked_window_runs_a_frame_before_it_answers_that_the_session_ends() {
        use std::cell::RefCell;

        use winapi::shared::minwindef::{LPARAM, LRESULT, UINT, WPARAM};
        use winapi::shared::windef::HWND;
        use winapi::um::winuser::{
            CreateWindowExW, DefWindowProcW, DestroyWindow, SendMessageW, SetWindowLongPtrW,
            GWLP_WNDPROC, WM_ENDSESSION, WM_PAINT, WM_QUERYENDSESSION, WM_WTSSESSION_CHANGE,
            WS_POPUP, WTS_SESSION_LOCK, WTS_SESSION_UNLOCK,
        };

        thread_local! {
            static SEEN: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
        }

        unsafe extern "system" fn standing_in_for_winit(
            hwnd: HWND,
            msg: UINT,
            wparam: WPARAM,
            lparam: LPARAM,
        ) -> LRESULT {
            let what = match msg {
                WM_PAINT => Some(format!(
                    "frame: locked {}, ending {}",
                    take_session_lock_signal(),
                    take_session_end_signal()
                )),
                WM_WTSSESSION_CHANGE => Some(format!("session change {wparam}")),
                WM_QUERYENDSESSION => Some("may it end?".to_owned()),
                WM_ENDSESSION => Some(format!("it ends: {wparam}")),
                _ => None,
            };
            if let Some(what) = what {
                SEEN.with(|seen| seen.borrow_mut().push(what));
            }
            // SAFETY: the arguments Windows handed this procedure.
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }

        let send = |hwnd: HWND, msg: UINT, wparam: WPARAM| {
            // SAFETY: a message with no pointers in it, to a live window of
            // this thread.
            let answer = unsafe { SendMessageW(hwnd, msg, wparam, 0) };
            (answer, SEEN.with(RefCell::take))
        };

        // SAFETY: a system class, no parent, no menu and no instance; the
        // window belongs to this thread and is destroyed below. Its procedure is
        // replaced by one with the `WNDPROC` signature, as `hook` itself does.
        let hwnd = unsafe {
            let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
            let hwnd = CreateWindowExW(
                0,
                class.as_ptr(),
                std::ptr::null(),
                WS_POPUP,
                0,
                0,
                10,
                10,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            );
            assert!(!hwnd.is_null(), "no window to hook");
            assert_ne!(
                SetWindowLongPtrW(
                    hwnd,
                    GWLP_WNDPROC,
                    standing_in_for_winit as *const () as isize
                ),
                0
            );
            hwnd
        };
        assert!(hook(hwnd), "the window could not be hooked");
        assert!(hook(hwnd), "hooking is not repeatable");
        SEEN.with(|seen| seen.borrow_mut().clear());

        assert_eq!(
            send(hwnd, WM_WTSSESSION_CHANGE, WTS_SESSION_LOCK),
            (
                0,
                vec![
                    "frame: locked true, ending false".to_owned(),
                    format!("session change {WTS_SESSION_LOCK}"),
                ]
            )
        );
        assert_eq!(
            send(hwnd, WM_WTSSESSION_CHANGE, WTS_SESSION_UNLOCK),
            (0, vec![format!("session change {WTS_SESSION_UNLOCK}")]),
            "only the lock is acted on"
        );
        assert_eq!(
            send(hwnd, WM_QUERYENDSESSION, 0),
            (1, vec!["may it end?".to_owned()]),
            "the application held up a shutdown"
        );
        assert_eq!(
            send(hwnd, WM_ENDSESSION, 0),
            (0, vec!["it ends: 0".to_owned()]),
            "a shutdown that was called off was acted on"
        );
        assert_eq!(
            send(hwnd, WM_ENDSESSION, 1),
            (
                0,
                vec![
                    "frame: locked false, ending true".to_owned(),
                    "it ends: 1".to_owned(),
                ]
            ),
            "the message was answered before the frame that saves the edits"
        );

        // SAFETY: the window this test created, on its own thread.
        unsafe { DestroyWindow(hwnd) };
    }
}
