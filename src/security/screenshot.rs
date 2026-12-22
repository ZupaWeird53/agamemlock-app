//! Screen-capture protection, and the one other window attribute this
//! application sets.
//!
//! Windows: calls `SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE)` on every
//!          top-level window owned by *this* process, making them invisible to
//!          capture tools and screen-sharing software — or, to take that away
//!          again, `SetWindowDisplayAffinity(WDA_NONE)`.
//!
//! **Optional since `REL-04` (2026-12-06).** Whether it is wanted is the open
//! vault's own setting (`VaultPayload::screen_capture_protection`, on for a new
//! vault since `N3`, 2026-12-15, and turned off in Settings), and
//! `App::sync_capture_protection` decides when to ask for which
//! affinity: with no vault open there is nothing to protect and the window is
//! left capturable.
//!
//! It also clears `DWMWA_TRANSITIONS_FORCEDISABLED` on those same windows — see
//! [`disable_dwm_transitions`], which is *not* a security measure and lives here
//! only because this is the one place in the application that has an `HWND` in
//! hand. Both are set in the same `EnumWindows` pass, once.
//!
//! Failures are non-fatal — the application continues; protection simply may
//! not apply on that desktop. **They are no longer silent**: [`ExclusionWatch`]
//! counts the consecutive frames on which the exclusion was not in effect and
//! decides when the user is told, which is `M-04` option B's half of this
//! module. What it does *not* do is refuse anything — see that type for why
//! fail-open is the rule here as it is in `security::single_instance` (§6.9).

/// Turns screen-capture protection on (`exclude`) or off for this process's own
/// windows.
///
/// Returns `true` when **the application's own window** accepted it
/// (`BUG-34`), so the caller can retry on a later frame if the native window did
/// not exist yet. The answer used to be "at least one window accepted", and the
/// process owns windows that show nothing: `winit`'s hidden event window and the
/// input method's. One of those accepting while the vault's window refused left
/// the notes capturable with no warning. Always returns `true` on non-Windows
/// targets (nothing to do).
///
/// Silent errors are expected on headless / minimal environments.
pub fn set_screenshot_protection(exclude: bool) -> bool {
    #[cfg(target_os = "windows")]
    {
        apply_windows(if exclude {
            WDA_EXCLUDEFROMCAPTURE
        } else {
            WDA_NONE
        })
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = exclude;
        #[cfg(test)]
        let refused = REFUSE_FOR_TEST.with(std::cell::Cell::get);
        #[cfg(not(test))]
        let refused = false;
        !refused
    }
}

// ── Windows ───────────────────────────────────────────────────────────────────

// Not present in winapi 0.3.9's um::winuser (added in the Windows 10 2004
// SDK, after winapi's last release) — defined here per the Win32 headers.
#[cfg(target_os = "windows")]
const WDA_EXCLUDEFROMCAPTURE: winapi::shared::minwindef::DWORD = 0x0000_0011;

/// No affinity: the window is captured like any other. Per the Win32 headers.
#[cfg(target_os = "windows")]
const WDA_NONE: winapi::shared::minwindef::DWORD = 0x0000_0000;

/// Sets `affinity` on every top-level window of this process and answers for
/// the application's own.
///
/// SECURITY: this used to call `SetWindowDisplayAffinity` on
/// `GetForegroundWindow()`. That is whichever window the *desktop* has in front
/// at the moment of the call — during start-up, quite possibly the installer,
/// the shell, or the terminal that launched AgamemLock. Two things went wrong
/// with it: the vault window could be left completely unprotected, and an
/// unrelated application could be silently excluded from capture, which looks
/// to its user like their screen recorder is broken. Enumerating this
/// process's own top-level windows targets exactly the right ones and nothing
/// else.
#[cfg(target_os = "windows")]
fn apply_windows(affinity: winapi::shared::minwindef::DWORD) -> bool {
    apply_to_this_process(affinity, super::app_window::get())
}

/// One pass over this process's top-level windows, for [`apply_windows`].
#[cfg(target_os = "windows")]
struct Pass {
    /// The affinity being set.
    affinity: winapi::shared::minwindef::DWORD,
    /// The application's own window, whose answer is the pass's answer.
    own: Option<std::num::NonZeroIsize>,
    /// Whether that window accepted the affinity.
    accepted: bool,
}

/// Sets `affinity` on every top-level window of this process, and returns
/// whether `own` was among them and accepted it (`BUG-34`).
///
/// The other windows are set as well — nothing of this process should be in a
/// recording — but none of them can answer for the one that shows the vault.
#[cfg(target_os = "windows")]
#[allow(unsafe_code)]
fn apply_to_this_process(
    affinity: winapi::shared::minwindef::DWORD,
    own: Option<std::num::NonZeroIsize>,
) -> bool {
    use winapi::shared::minwindef::{BOOL, LPARAM, TRUE};
    use winapi::shared::windef::HWND;
    use winapi::um::processthreadsapi::GetCurrentProcessId;
    use winapi::um::winuser::{EnumWindows, GetWindowThreadProcessId, SetWindowDisplayAffinity};

    unsafe extern "system" fn callback(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let mut pid = 0u32;
        // SAFETY: `hwnd` is supplied by EnumWindows and is valid for the
        // duration of the callback; `pid` is a live local.
        unsafe { GetWindowThreadProcessId(hwnd, &raw mut pid) };
        // SAFETY: a parameterless Win32 call returning this process's id.
        if pid != unsafe { GetCurrentProcessId() } {
            return TRUE;
        }
        // SAFETY: `lparam` is the address of the `Pass` the caller below holds
        // for the whole of the synchronous enumeration and does not touch
        // meanwhile, and EnumWindows calls back on the caller's own thread.
        let pass = unsafe { &mut *(lparam as *mut Pass) };
        // SAFETY: plain Win32 call on a window this process owns; reports
        // failure through its return value and touches no memory of ours.
        let ok = unsafe { SetWindowDisplayAffinity(hwnd, pass.affinity) } != 0;
        if ok && pass.own.is_some_and(|own| own.get() == hwnd as isize) {
            pass.accepted = true;
        }
        // Unconditional, and deliberately not folded into `ok` above: the
        // two attributes are independent, and a desktop that refuses the
        // capture affinity is no reason to leave the transition animation
        // on.
        disable_dwm_transitions(hwnd);
        TRUE // keep enumerating: a process may own more than one top-level window
    }

    let mut pass = Pass {
        affinity,
        own,
        accepted: false,
    };
    // SAFETY: `callback` matches the WNDENUMPROC signature, and the LPARAM is
    // the address of `pass`, which outlives the synchronous call.
    unsafe {
        EnumWindows(Some(callback), &raw mut pass as LPARAM);
    }
    pass.accepted
}

/// Turns off the compositor's transition animation for `hwnd`.
///
/// WHY: switching focus into AgamemLock — alt-tab, or clicking its taskbar
/// button — showed a brief flash of the whole window. The render path was
/// traced and cleared first: `Focused(true)` reaches eframe as an ordinary
/// repaint request (`egui-winit` returns `repaint: true`, eframe turns that into
/// `RepaintNext`, which schedules the repaint at `Instant::now()`), the egui
/// pass runs `logic` and `ui` before anything is presented, and the clear and
/// the geometry go into one render pass — so there is no frame that presents a
/// bare clear, and no surface reconfigure on focus change. That leaves the
/// compositor's own activation animation, which is not something an application
/// can out-draw; `DWMWA_TRANSITIONS_FORCEDISABLED` is the documented way to
/// switch it off for one window.
///
/// This also switches off the minimise and restore animations for this window,
/// because the attribute covers every DWM transition rather than activation
/// alone. That is a deliberate trade: a fixed 599x414 vault window has no
/// resize animation to lose, and the flash is the thing being removed.
///
/// Best-effort. A failure means the window animates as it did before, which is
/// cosmetic, so it is reported on stderr and otherwise ignored — never fatal.
/// Under `windows_subsystem = "windows"` that message reaches a console only
/// when the binary is launched from one, which is exactly when someone is
/// looking for it.
#[cfg(target_os = "windows")]
#[allow(unsafe_code)]
fn disable_dwm_transitions(hwnd: winapi::shared::windef::HWND) {
    use winapi::shared::minwindef::{BOOL, DWORD, TRUE};
    use winapi::um::dwmapi::{DwmSetWindowAttribute, DWMWA_TRANSITIONS_FORCEDISABLED};

    let disable: BOOL = TRUE;

    // `BOOL` is `i32`, so this is always 4. `try_from` rather than `as` because
    // the crate denies pedantic lints and a truncating cast would need an
    // allow; there is nothing to truncate, and returning on the impossible
    // branch costs nothing.
    let Ok(size) = DWORD::try_from(core::mem::size_of::<BOOL>()) else {
        return;
    };

    // SAFETY: `hwnd` comes from EnumWindows and is a window this process owns,
    // valid for the duration of the callback. The attribute is documented to
    // take a `BOOL`, and it is handed a pointer to this live `BOOL` together
    // with exactly its size, so the callee reads four initialised bytes and
    // writes nothing back. Failure is reported in the returned HRESULT.
    let hr = unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_TRANSITIONS_FORCEDISABLED,
            (&raw const disable).cast(),
            size,
        )
    };

    if hr < 0 {
        eprintln!("AgamemLock: could not disable window transitions (HRESULT {hr:#010x})");
    }
}

// ── Knowing when it is not in effect ──────────────────────────────────────────

/// How many consecutive frames without the exclusion pass before the user is
/// told.
///
/// Two seconds at 60 frames a second, and never longer than that on an idle
/// window: while the count runs, `App::sync_capture_protection` asks for the
/// next frame itself (`BUG-36`). The delay is not politeness — it is the
/// whole of the anti-flicker rule. [`set_screenshot_protection`] is called
/// before the native window exists, and on the frames between the first egui
/// pass and the first `HWND` it correctly reports failure: there is no window
/// to set the affinity on yet. A warning on the first failed frame would fire on
/// every single launch, and an indicator driven by the raw result would blink
/// off the moment the window appeared. Nothing is said until the failure has
/// lasted longer than any start-up can.
pub const FRAMES_BEFORE_WARNING: u32 = 120;

/// What the user is told, once, when the exclusion has not taken.
///
/// It says what is not protected rather than what failed: a display driver
/// refusing `WDA_EXCLUDEFROMCAPTURE` is not something the reader can act on,
/// and "this window can be captured" is.
///
/// One line of the status bar (UI pass 3, D10).
pub const CAPTURE_WARNING: &str =
    "Screen capture is not blocked: this window can be captured or shared. Vault still open.";

/// Counts the consecutive frames on which the screen-capture exclusion was not
/// in effect, and decides when to say so.
///
/// **Why a counter and not the raw result.** The retry runs once a frame
/// forever, and the raw result is `false` on the first frames of every launch —
/// see [`FRAMES_BEFORE_WARNING`]. Driving a message or an indicator from it
/// directly would produce a warning on every start-up and an indicator that
/// blinks. This type is the hysteresis, and it is where `M-04`'s "the retry
/// must not produce flicker" is actually enforced.
///
/// **Fail-open is not this type's business and must not become it.** Nothing
/// here can refuse anything: it observes and reports. The vault opens whatever
/// it says, which is the rule §6.9 states for the single-instance guard and the
/// reason option C of `M-04` was rejected — a display driver refusing an
/// attribute must never become an inability to open your own notes.
#[derive(Debug, Default)]
pub struct ExclusionWatch {
    /// Consecutive frames on which the exclusion was not in effect. Saturating,
    /// because a session that never gets it is a session that runs for hours.
    consecutive_failures: u32,
    /// Whether the one-shot warning has already been shown this session.
    warned: bool,
}

impl ExclusionWatch {
    /// Records one frame's result and returns `true` on the single frame the
    /// user must be told.
    ///
    /// `in_effect` is what [`set_screenshot_protection`] reported — or, once
    /// it has succeeded, the remembered `true` the caller holds, since the
    /// retry stops there.
    ///
    /// Answers `true` **at most once per session**, which is `M-04` option A's
    /// "one-shot" half: the condition is permanent in practice (a display that
    /// refuses the affinity goes on refusing it), so repeating the sentence
    /// every two seconds would be the flicker the finding is about, written out
    /// in words. What stays visible for as long as the condition lasts is the
    /// indicator — [`Self::not_in_effect`] — and that is the division of labour
    /// between the two halves of option B.
    pub fn observe(&mut self, in_effect: bool) -> bool {
        if in_effect {
            self.consecutive_failures = 0;
            return false;
        }
        self.consecutive_failures = self.consecutive_failures.saturating_add(1);
        if self.consecutive_failures < FRAMES_BEFORE_WARNING || self.warned {
            return false;
        }
        self.warned = true;
        true
    }

    /// Whether the exclusion has been missing long enough to be shown.
    ///
    /// The indicator's predicate. It is the same threshold the warning uses, so
    /// the sentence and the indicator appear on the same frame and neither can
    /// be on screen without the other being justified. It goes false the moment
    /// a frame reports the exclusion in effect — the condition has ended, and an
    /// indicator that outlived its condition would be the mirror of the bug
    /// being fixed.
    #[must_use]
    pub fn not_in_effect(&self) -> bool {
        self.consecutive_failures >= FRAMES_BEFORE_WARNING
    }
}

// Kept here, beside the tests, because the status-line audits read each
// file only up to its first top-level `#[cfg(test)]`.
#[cfg(test)]
#[cfg(not(target_os = "windows"))]
thread_local! {
    /// Tests only, off Windows: makes [`set_screenshot_protection`] answer as a
    /// display that refuses the affinity does — remote desktop, some virtual
    /// machines and drivers — so the `REL-04` rule "warn only when protection
    /// is on and refused" can be driven through the production wiring. Per
    /// thread, so it cannot reach a test running beside it.
    pub(crate) static REFUSE_FOR_TEST: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_screenshot_protection_does_not_panic() {
        // Failures are non-fatal; the function must never panic regardless of
        // the desktop environment (including headless CI), in either direction.
        let _ = set_screenshot_protection(true);
        let _ = set_screenshot_protection(false);
    }

    #[test]
    fn repeated_application_is_safe() {
        // The App retries on later frames until it succeeds, so the call has to
        // be idempotent.
        for _ in 0..3 {
            let _ = set_screenshot_protection(true);
            let _ = set_screenshot_protection(false);
        }
    }

    /// `BUG-34`: the answer is the application's own window's. Another window
    /// of the process accepting the exclusion says nothing about the one with
    /// the notes in it.
    ///
    /// What a display accepts differs — remote desktop and some virtual
    /// machines refuse — so what is asserted is that the answer is the one
    /// Windows gives for that window, and that it is "no" when the window is not
    /// there, whatever the other one said.
    #[cfg(target_os = "windows")]
    #[test]
    #[allow(unsafe_code)]
    fn another_window_of_the_process_cannot_answer_for_the_vault() {
        use std::num::NonZeroIsize;

        use winapi::shared::windef::HWND;
        use winapi::um::winuser::{
            CreateWindowExW, DestroyWindow, GetWindowDisplayAffinity, SetWindowDisplayAffinity,
            WS_POPUP, WS_VISIBLE,
        };

        let window = || {
            let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
            // SAFETY: a system class, no parent, no menu and no instance; the
            // window belongs to this thread and is destroyed below.
            let hwnd = unsafe {
                CreateWindowExW(
                    0,
                    class.as_ptr(),
                    std::ptr::null(),
                    WS_POPUP | WS_VISIBLE,
                    0,
                    0,
                    40,
                    40,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                )
            };
            NonZeroIsize::new(hwnd as isize).expect("no window")
        };
        let affinity_of = |window: NonZeroIsize| {
            let mut affinity = WDA_NONE;
            // SAFETY: a live window of this process and a live out-parameter.
            unsafe { GetWindowDisplayAffinity(window.get() as HWND, &raw mut affinity) };
            affinity
        };

        let (own, other) = (window(), window());
        for affinity in [WDA_EXCLUDEFROMCAPTURE, WDA_NONE, WDA_EXCLUDEFROMCAPTURE] {
            // SAFETY: a live window of this process.
            let accepts = unsafe { SetWindowDisplayAffinity(own.get() as HWND, affinity) } != 0;
            assert_eq!(
                apply_to_this_process(affinity, Some(own)),
                accepts,
                "asked for {affinity:#x}"
            );
            if accepts {
                assert_eq!(affinity_of(own), affinity, "accepted and not in effect");
            }
        }

        // SAFETY: the windows this test created, on their own thread.
        unsafe { DestroyWindow(own.get() as HWND) };
        assert!(
            !apply_to_this_process(WDA_EXCLUDEFROMCAPTURE, Some(own)),
            "a window that shows nothing answered for one that is gone"
        );
        assert!(
            !apply_to_this_process(WDA_EXCLUDEFROMCAPTURE, None),
            "a window that shows nothing answered before there was a vault window"
        );
        // SAFETY: as above.
        unsafe { DestroyWindow(other.get() as HWND) };
    }

    // ── `M-04`: the counter, and the one-shot ────────────────────────────────

    /// The warning waits out a start-up's worth of failed frames, and is then
    /// said exactly once however long the failure lasts.
    ///
    /// Both halves of `M-04` option A in one test, because they are one rule:
    /// the threshold is what stops the sentence appearing on every launch
    /// (the first frames legitimately fail, before the native window exists),
    /// and the one-shot is what stops it reappearing every two seconds for the
    /// rest of a session whose display is never going to accept the affinity.
    /// A counter without the one-shot, or a one-shot without the counter, is
    /// the flicker the finding is about.
    #[test]
    fn the_warning_waits_out_the_startup_frames_and_is_then_said_once() {
        let mut watch = ExclusionWatch::default();

        // Every frame below the threshold is silent.
        for frame in 1..FRAMES_BEFORE_WARNING {
            assert!(
                !watch.observe(false),
                "frame {frame} spoke before the threshold at {FRAMES_BEFORE_WARNING}"
            );
            assert!(
                !watch.not_in_effect(),
                "frame {frame} raised the indicator before the threshold"
            );
        }

        // The threshold frame is the one that speaks.
        assert!(
            watch.observe(false),
            "the {FRAMES_BEFORE_WARNING}th consecutive failure said nothing"
        );
        assert!(watch.not_in_effect(), "the indicator must be up with it");

        // …and nothing after it does, for as long as the failure lasts.
        for frame in 0..FRAMES_BEFORE_WARNING * 10 {
            assert!(
                !watch.observe(false),
                "the warning was repeated {frame} frames later"
            );
            assert!(
                watch.not_in_effect(),
                "the indicator went out while the exclusion was still missing"
            );
        }
    }

    /// Two seconds, read as frames, is what the threshold is for.
    ///
    /// Written as the arithmetic rather than as the literal: the finding asks
    /// for "on the order of two seconds", and a threshold moved to 4 or to 10
    /// should fail here rather than pass because the number was edited in two
    /// places.
    #[test]
    fn the_threshold_is_about_two_seconds_of_frames() {
        const FPS: u32 = 60;
        assert_eq!(FRAMES_BEFORE_WARNING / FPS, 2);
    }

    /// A frame on which the exclusion *is* in effect resets the count, so a
    /// failure that resolves takes the indicator with it.
    ///
    /// This is the half that makes the indicator a statement about *now*. The
    /// one-shot warning is not reset with it, deliberately: the user has been
    /// told once, and the condition recurring is not new information.
    #[test]
    fn a_frame_that_succeeds_puts_the_indicator_out() {
        let mut watch = ExclusionWatch::default();
        for _ in 0..FRAMES_BEFORE_WARNING {
            watch.observe(false);
        }
        assert!(watch.not_in_effect());

        assert!(!watch.observe(true), "a success must not warn");
        assert!(
            !watch.not_in_effect(),
            "the indicator outlived the condition it reports"
        );

        // And the warning is still spent: a condition that comes back is not
        // news.
        for _ in 0..FRAMES_BEFORE_WARNING {
            assert!(!watch.observe(false), "the warning was said a second time");
        }
        assert!(
            watch.not_in_effect(),
            "the indicator must come back, though"
        );
    }

    /// The counter cannot wrap a session that never gets the exclusion.
    ///
    /// `u32` at 60 frames a second is 2.3 years, so this is not a reachable
    /// bug — it is a statement that the saturation is deliberate, because a
    /// wrap would put the indicator out and re-arm nothing.
    #[test]
    fn the_counter_saturates_rather_than_wrapping() {
        let mut watch = ExclusionWatch {
            consecutive_failures: u32::MAX,
            warned: true,
        };
        assert!(!watch.observe(false));
        assert!(watch.not_in_effect());
    }
}
