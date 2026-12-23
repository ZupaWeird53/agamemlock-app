//! The crash drill: a **development build only** tool that crashes the
//! application on purpose so the crash-report protection (`PRIV-01`,
//! [`super::crash_guard`]) can be checked against a real Windows Error
//! Reporting dump.
//!
//! # How it is used
//!
//! The procedure, in short: build with
//! `cargo build --frozen --profile frame-evidence --features crash-drill`, set
//! [`MODE_VAR`] to one of the [`Mode`] names, open a vault that holds a note
//! titled [`TRIGGER_TITLE`] whose body is a known marker string, and wait. Three
//! seconds after the note is first seen in the open vault the drill crashes the
//! process once, the way the mode names; the tester then searches the dump WER
//! wrote for the marker. No input is needed: the drill asks for the frame it
//! crashes in, because a window left alone paints none.
//!
//! # What it does not do
//!
//! It reads note **titles** only, to find [`TRIGGER_TITLE`], and writes
//! nothing anywhere: no file, no log, no network. It has no effect unless
//! [`MODE_VAR`] names a mode.
//!
//! # Where it exists
//!
//! Only with the non-default cargo feature `crash-drill`, and only in a build
//! with debug assertions: a `--release` build with the feature refuses to
//! compile (below). `release::the_crash_drill_is_absent_from_every_release_artefact`
//! checks that no workflow or packaging script names it and that the module is
//! declared only behind the feature.

#[cfg(not(debug_assertions))]
compile_error!(
    "the `crash-drill` feature crashes the application on purpose and must never be built into \
     a release binary: build it with \
     `cargo build --frozen --profile frame-evidence --features crash-drill`"
);

use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::notes::model::VaultPayload;

/// The environment variable that names the [`Mode`]. Unset or unknown: the
/// drill does nothing.
pub(crate) const MODE_VAR: &str = "AGAMEMLOCK_CRASH_DRILL";

/// The title of the note whose presence in the open vault arms the drill.
pub(crate) const TRIGGER_TITLE: &str = "crash-drill";

/// How long after the note is first seen the crash happens, so the note can be
/// opened in the editor first and its text is on screen when the process dies.
const DELAY: Duration = Duration::from_secs(3);

/// How the process is made to die. Each one reaches Windows Error Reporting by
/// a different road, so the check takes a dump from each.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mode {
    /// A Rust panic on the UI thread: the panic hook wipes on its own thread,
    /// then the process aborts (`panic = "abort"`), as a real bug would.
    Panic,
    /// A Rust panic on another thread while the UI thread is running: the hook
    /// has to wait for the UI thread's turn before it wipes.
    WorkerPanic,
    /// `std::process::abort` with no panic: no hook runs, so only the report
    /// flags and the excluded memory blocks protect anything.
    Abort,
    /// An access violation: the structured-exception road a fault in native
    /// code takes. No hook runs either.
    Fault,
}

impl Mode {
    /// The mode [`MODE_VAR`] names, if it names one.
    pub(crate) fn parse(value: &str) -> Option<Self> {
        match value.trim() {
            "panic" => Some(Self::Panic),
            "worker-panic" => Some(Self::WorkerPanic),
            "abort" => Some(Self::Abort),
            "fault" => Some(Self::Fault),
            _ => None,
        }
    }
}

/// Where the drill is in its single run.
enum State {
    /// The note has not been seen yet.
    Waiting,
    /// The note was first seen at this instant.
    Armed(Instant),
    /// The crash has been started; nothing more happens.
    Fired,
}

static STATE: Mutex<State> = Mutex::new(State::Waiting);

/// Called once per frame by `App::logic`. Crashes the process [`DELAY`] after
/// a note titled [`TRIGGER_TITLE`] is first seen in the open vault, once.
pub(crate) fn tick(ctx: &egui::Context, vault: Option<&VaultPayload>) {
    static MODE: OnceLock<Option<Mode>> = OnceLock::new();
    let Some(mode) = *MODE.get_or_init(|| {
        std::env::var(MODE_VAR)
            .ok()
            .as_deref()
            .and_then(Mode::parse)
    }) else {
        return;
    };
    let present = vault.is_some_and(|v| v.notes.iter().any(|n| n.title == TRIGGER_TITLE));
    let now = Instant::now();
    let left = {
        let mut state = STATE
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        match *state {
            State::Waiting if present => {
                *state = State::Armed(now);
                DELAY
            }
            State::Armed(seen) => {
                let left = DELAY.saturating_sub(now.duration_since(seen));
                if left.is_zero() {
                    *state = State::Fired;
                }
                left
            }
            State::Waiting | State::Fired => return,
        }
    };
    if left.is_zero() {
        crash(mode);
    } else {
        // An idle window paints nothing, and the crash happens in a frame.
        ctx.request_repaint_after(left);
    }
}

/// Ends the process the way `mode` names.
fn crash(mode: Mode) {
    match mode {
        Mode::Panic => panic!("crash drill: deliberate panic on the UI thread"),
        Mode::WorkerPanic => {
            let _ = std::thread::Builder::new()
                .name("crash-drill".into())
                .spawn(|| panic!("crash drill: deliberate panic on a worker thread"));
            // The UI thread goes back to its frame, holding and releasing the
            // owner's turn as usual, while the worker's panic hook waits for it.
        }
        Mode::Abort => std::process::abort(),
        Mode::Fault => {
            // SAFETY: none — this is the point. A volatile write through a null
            // pointer raises an access violation, which is the fault this mode
            // exists to produce. The module is compiled only into development
            // builds (above) and the line runs only when the tester asks for it.
            #[allow(unsafe_code)]
            unsafe {
                std::ptr::null_mut::<u8>().write_volatile(1);
            }
        }
    }
}
