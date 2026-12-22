//! `M-16` — a Windows session lock seals the vault — and `BUG-27` — a Windows
//! session that ends does not take the user's edits with it. And `SEC-05`: an open
//! menu of the window does not hold up what is due by the clock.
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
//! # While Windows takes the messages itself (`SEC-05`)
//!
//! A click on the title bar with the right button opens the menu of the window.
//! Until it is closed Windows hands out this thread's messages from a loop of its
//! own, and it does the same while the window is moved, with the mouse or with
//! [Move] in that menu. A message still arrives, so the two above were acted on.
//! But `winit` waits for a time in its own loop alone: the countdown stood still,
//! and the auto-lock and the clipboard clear came when somebody closed the menu.
//!
//! Windows says when such a loop begins and when it ends. In between the hook keeps
//! a timer of the window, whose messages that loop hands out like all others, and
//! has a frame run once a second.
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

/// How often a frame is run while Windows takes the messages itself (`SEC-05`), in
/// milliseconds. The countdown shows seconds in its last minute.
#[cfg(target_os = "windows")]
const TICK_MS: winapi::shared::minwindef::UINT = 1_000;

/// The number of that timer. Each window numbers its own, and `winit` sets none.
#[cfg(target_os = "windows")]
const TICK: winapi::shared::basetsd::UINT_PTR = 0x4147_414D;

/// Whether `msg` is a tick of the timer that runs while Windows takes the messages
/// itself (`SEC-05`). Starts and stops it.
///
/// A timer Windows refuses leaves the application as it was without one.
#[cfg(target_os = "windows")]
#[allow(unsafe_code)]
fn ticks(
    hwnd: winapi::shared::windef::HWND,
    msg: winapi::shared::minwindef::UINT,
    wparam: winapi::shared::minwindef::WPARAM,
) -> bool {
    use winapi::um::winuser::{
        KillTimer, SetTimer, WM_ENTERMENULOOP, WM_ENTERSIZEMOVE, WM_EXITMENULOOP, WM_EXITSIZEMOVE,
        WM_TIMER,
    };

    match msg {
        WM_ENTERMENULOOP | WM_ENTERSIZEMOVE => {
            // SAFETY: the window is the hooked one, on its own thread, and there is
            // no callback: a tick is a message to it.
            unsafe { SetTimer(hwnd, TICK, TICK_MS, None) };
            false
        }
        WM_EXITMENULOOP | WM_EXITSIZEMOVE => {
            // SAFETY: as above. It says no when there is no such timer.
            unsafe { KillTimer(hwnd, TICK) };
            false
        }
        WM_TIMER => wparam == TICK,
        _ => false,
    }
}

/// The subclassed window procedure: has the application run a frame when a
/// [`Signal`] is raised or the timer [`ticks`], and chains the message.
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

    let signal = signal_of(msg, wparam);
    if let Some(signal) = signal {
        raise(signal);
    }
    if signal.is_some() || ticks(hwnd, msg, wparam) {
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
    /// shutdown that was called off. The messages are sent the way Windows sends
    /// them.
    #[cfg(target_os = "windows")]
    #[test]
    fn a_hooked_window_runs_a_frame_before_it_answers_that_the_session_ends() {
        use winapi::um::winuser::{
            WM_ENDSESSION, WM_QUERYENDSESSION, WM_WTSSESSION_CHANGE, WTS_SESSION_LOCK,
            WTS_SESSION_UNLOCK,
        };

        let window = Hooked::new();
        assert_eq!(
            window.send(WM_WTSSESSION_CHANGE, WTS_SESSION_LOCK),
            (
                0,
                vec![
                    "frame: locked true, ending false".to_owned(),
                    format!("session change {WTS_SESSION_LOCK}"),
                ]
            )
        );
        assert_eq!(
            window.send(WM_WTSSESSION_CHANGE, WTS_SESSION_UNLOCK),
            (0, vec![format!("session change {WTS_SESSION_UNLOCK}")]),
            "only the lock is acted on"
        );
        assert_eq!(
            window.send(WM_QUERYENDSESSION, 0),
            (1, vec!["may it end?".to_owned()]),
            "the application held up a shutdown"
        );
        assert_eq!(
            window.send(WM_ENDSESSION, 0),
            (0, vec!["it ends: 0".to_owned()]),
            "a shutdown that was called off was acted on"
        );
        assert_eq!(
            window.send(WM_ENDSESSION, 1),
            (
                0,
                vec![
                    "frame: locked false, ending true".to_owned(),
                    "it ends: 1".to_owned(),
                ]
            ),
            "the message was answered before the frame that saves the edits"
        );
    }

    /// `SEC-05`: frames go on, one a second, while the menu of the window is open and
    /// while the window is moved from the keyboard, and stop when that is over. Both
    /// loops are Windows' own.
    #[cfg(target_os = "windows")]
    #[test]
    fn frames_go_on_while_windows_takes_the_messages_itself() {
        let window = Hooked::new();
        window.show();
        window.goes_on_for_two_frames("menu", Hooked::open_its_menu);
        window.goes_on_for_two_frames("move", Hooked::move_from_the_keyboard);
    }

    #[cfg(target_os = "windows")]
    thread_local! {
        /// What has reached the procedure behind the hook, on this thread.
        static SEEN: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
        /// Whether the window of this thread is given an Escape after two frames.
        static LEAVE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }

    /// A real window with the hook on it.
    #[cfg(target_os = "windows")]
    struct Hooked(winapi::shared::windef::HWND);

    #[cfg(target_os = "windows")]
    #[allow(unsafe_code)]
    impl Hooked {
        /// The hook is on one window of the process, and tests run side by side. So the
        /// procedure behind it is the same one here for every window, and where the
        /// hook is already on another, it is put on this one by hand.
        fn new() -> Self {
            use winapi::um::winuser::{
                CreateWindowExW, GetWindowLongPtrW, SetWindowLongPtrW, GWLP_WNDPROC, WS_CAPTION,
                WS_POPUP, WS_SYSMENU,
            };

            let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
            let hooked = hooked_wndproc as *const () as isize;
            // SAFETY: a system class, no parent, no menu and no instance; the window
            // belongs to this thread and is destroyed with this value. Both procedures
            // have the `WNDPROC` signature.
            let hwnd = unsafe {
                let hwnd = CreateWindowExW(
                    0,
                    class.as_ptr(),
                    std::ptr::null(),
                    WS_POPUP | WS_CAPTION | WS_SYSMENU,
                    0,
                    0,
                    200,
                    100,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                );
                assert!(!hwnd.is_null(), "no window to hook");
                let behind = standing_in_for_winit as *const () as isize;
                assert_ne!(SetWindowLongPtrW(hwnd, GWLP_WNDPROC, behind), 0);
                assert!(hook(hwnd), "the window could not be hooked");
                assert!(hook(hwnd), "hooking is not repeatable");
                if GetWindowLongPtrW(hwnd, GWLP_WNDPROC) != hooked {
                    SetWindowLongPtrW(hwnd, GWLP_WNDPROC, hooked);
                }
                hwnd
            };
            SEEN.take();
            Self(hwnd)
        }

        /// Sends the window a message, and returns its answer and what it saw.
        fn send(
            &self,
            msg: winapi::shared::minwindef::UINT,
            wparam: winapi::shared::minwindef::WPARAM,
        ) -> (winapi::shared::minwindef::LRESULT, Vec<String>) {
            // SAFETY: a message with no pointers in it, to a live window of this
            // thread.
            let answer = unsafe { winapi::um::winuser::SendMessageW(self.0, msg, wparam, 0) };
            (answer, SEEN.take())
        }

        /// Windows has no menu open for a hidden window, and moves none.
        fn show(&self) {
            use winapi::um::winuser::{ShowWindow, SW_SHOWNOACTIVATE};

            // SAFETY: a live window of this thread.
            unsafe { ShowWindow(self.0, SW_SHOWNOACTIVATE) };
        }

        /// The menu a click on the title bar with the right button opens. Returns when
        /// it is closed.
        fn open_its_menu(&self) {
            use winapi::um::winuser::{GetSystemMenu, TrackPopupMenu};

            // SAFETY: the menu belongs to the window, which lives on.
            unsafe {
                let menu = GetSystemMenu(self.0, 0);
                TrackPopupMenu(menu, 0, 0, 0, 0, self.0, std::ptr::null());
            }
        }

        /// What [Move] in that menu does. Returns when the move is over.
        fn move_from_the_keyboard(&self) {
            use winapi::um::winuser::{SendMessageW, SC_MOVE, WM_SYSCOMMAND};

            // SAFETY: a message with no pointers in it, to a live window of this
            // thread.
            unsafe { SendMessageW(self.0, WM_SYSCOMMAND, SC_MOVE, 0) };
        }

        /// Has Windows run a loop of its own, and leaves it after two frames, or after
        /// half a minute without them.
        fn goes_on_for_two_frames(&self, what: &str, enter: impl FnOnce(&Self)) {
            use std::time::{Duration, Instant};

            let started = Instant::now();
            let (over, until) = std::sync::mpsc::channel::<()>();
            let hwnd = self.0 as isize;
            let guard = std::thread::spawn(move || {
                if until.recv_timeout(Duration::from_secs(30)).is_err() {
                    press_escape(hwnd as winapi::shared::windef::HWND);
                }
            });
            SEEN.take();
            LEAVE.set(true);
            enter(self);
            LEAVE.set(false);
            over.send(()).ok();
            guard.join().unwrap();
            assert_eq!(
                SEEN.take(),
                ["frame: locked false, ending false"; 2],
                "{what}, over after {:?}",
                started.elapsed()
            );
            // One more may have been on its way.
            let after = self.pump(Duration::from_millis(2_500));
            assert!(after.len() < 2, "the timer outlived the {what}: {after:?}");
        }

        /// Hands out the messages of this thread for `time`, and returns what was seen.
        fn pump(&self, time: std::time::Duration) -> Vec<String> {
            use winapi::um::winuser::{DispatchMessageW, PeekMessageW, MSG, PM_REMOVE};

            let started = std::time::Instant::now();
            while started.elapsed() < time {
                // SAFETY: a message is plain data, and is dispatched as it was read.
                unsafe {
                    let mut message: MSG = std::mem::zeroed();
                    while PeekMessageW(&raw mut message, self.0, 0, 0, PM_REMOVE) != 0 {
                        DispatchMessageW(&raw const message);
                    }
                }
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            SEEN.take()
        }
    }

    #[cfg(target_os = "windows")]
    #[allow(unsafe_code)]
    impl Drop for Hooked {
        fn drop(&mut self) {
            // SAFETY: the window `new` made, on the thread it was made on.
            unsafe { winapi::um::winuser::DestroyWindow(self.0) };
        }
    }

    /// Closes the menu of a window, or ends its move.
    #[cfg(target_os = "windows")]
    #[allow(unsafe_code)]
    fn press_escape(hwnd: winapi::shared::windef::HWND) {
        use winapi::um::winuser::{PostMessageW, VK_ESCAPE, WM_KEYDOWN};

        #[allow(clippy::cast_sign_loss)]
        // SAFETY: a message with no pointers in it.
        unsafe {
            PostMessageW(hwnd, WM_KEYDOWN, VK_ESCAPE as usize, 0)
        };
    }

    /// The procedure behind the hook. `WM_PAINT` is where `winit` runs a frame, so
    /// that is where the signals are read here, as `App::logic` reads them. One with
    /// something to paint is Windows' own, for a window that has just been shown.
    #[cfg(target_os = "windows")]
    #[allow(unsafe_code)]
    unsafe extern "system" fn standing_in_for_winit(
        hwnd: winapi::shared::windef::HWND,
        msg: winapi::shared::minwindef::UINT,
        wparam: winapi::shared::minwindef::WPARAM,
        lparam: winapi::shared::minwindef::LPARAM,
    ) -> winapi::shared::minwindef::LRESULT {
        use winapi::um::winuser::{
            DefWindowProcW, GetUpdateRect, WM_ENDSESSION, WM_PAINT, WM_QUERYENDSESSION,
            WM_WTSSESSION_CHANGE,
        };

        // SAFETY: asks a live window whether it has anything to paint, not where.
        let painted_by_windows =
            msg == WM_PAINT && unsafe { GetUpdateRect(hwnd, std::ptr::null_mut(), 0) } != 0;
        let what = match msg {
            WM_PAINT if !painted_by_windows => Some(format!(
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
            SEEN.with_borrow_mut(|seen| seen.push(what));
            if LEAVE.get() && SEEN.with_borrow(Vec::len) >= 2 {
                press_escape(hwnd);
            }
        }
        // SAFETY: the arguments Windows handed this procedure.
        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
    }
}
