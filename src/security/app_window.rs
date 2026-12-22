//! The application's own window, for the calls that must reach that window and
//! no other.
//!
//! **`BUG-34`.** The process owns more top-level windows than the one the user
//! sees: `winit` keeps a hidden one for its own events, and Windows adds the
//! input method's. The capture exclusion used to count as applied when *any* of
//! them accepted it, and the session hook used to go on whichever one Windows
//! listed first. A window that shows no notes answering for the one that does is
//! exactly the silence `M-04` was about, and a hook on a window that somebody
//! else may destroy is a hook that can be lost without a sign.
//!
//! So the window is named here once, from the handle eframe created the
//! application with, and these ask for it by name:
//!
//! * `security::screenshot` — whether *this* window left screen capture;
//! * `security::session_lock` — the window whose procedure is hooked.
//!
//! Off Windows there is nothing to name, and nothing that would ask.

use std::sync::atomic::{AtomicIsize, Ordering};

use eframe::wgpu::rwh::{HasWindowHandle, RawWindowHandle};

/// The window's `HWND`, or 0 before eframe has created it.
///
/// An integer, because that is all a window handle is and because a raw pointer
/// could not sit in a `static`. It is written once, before the first frame, and
/// the window it names lives as long as the event loop does.
static WINDOW: AtomicIsize = AtomicIsize::new(0);

/// Remembers the window eframe created for the application.
///
/// Called once, from `App::new`: the native window exists by then.
pub fn remember(window: &impl HasWindowHandle) {
    let Ok(handle) = window.window_handle() else {
        return;
    };
    if let RawWindowHandle::Win32(win32) = handle.as_raw() {
        WINDOW.store(win32.hwnd.get(), Ordering::Relaxed);
    }
}

/// The application's window as an `HWND`, or `None` before there is one.
#[cfg(target_os = "windows")]
#[must_use]
pub fn get() -> Option<std::num::NonZeroIsize> {
    std::num::NonZeroIsize::new(WINDOW.load(Ordering::Relaxed))
}
