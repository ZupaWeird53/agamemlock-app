//! The diagnostic frame trace — a **development build only** tool for finding
//! out what the window does frame by frame on a real Windows machine.
//!
//! # What it is for
//!
//! Some flicker cannot be reproduced headlessly: what the compositor, the DX12
//! swap chain and `SetWindowDisplayAffinity` do between two presents happens on
//! a Windows desktop and nowhere else. This trace records, for every egui
//! pass, enough to tell a frame the application drew differently from a frame
//! the platform presented differently:
//!
//! * the time since the trace started, the frame and pass number, and whether
//!   the pass was **presented** or discarded (`ui::frame`) and why;
//! * the CPU time of every pass, and eframe's own figure for the whole frame
//!   (the UI passes, tessellation and the GPU submission, without the time
//!   spent waiting for vsync);
//! * what asked for the frame (egui's repaint causes, file and line) and when
//!   the next one was asked for;
//! * the *kinds* of input events, and the viewport's state — size, scale,
//!   focus, minimised, occluded — with every change marked (a size or scale
//!   change is a surface reconfiguration in `egui-wgpu`);
//! * whether the shapes differ from the previously presented frame, the
//!   rectangle the difference covers and the share of the window it touches;
//! * the *kinds* of viewport commands sent;
//! * every surface status other than success `egui-wgpu` reports (Timeout,
//!   Outdated, Lost, Occluded, Validation), with the action taken, the
//!   adapter, backend and surface configuration at start-up, and — on Windows
//!   — the display affinity of the application's own window as Windows reads
//!   it back, so the trace itself shows whether the capture exclusion holds.
//!
//! # The scripted run (`AGAMEMLOCK_FRAME_SCRIPT`)
//!
//! So the evidence does not depend on someone sitting at a Windows machine,
//! the trace can also **drive** the application: [`SCRIPT_PATH_VAR`] names a
//! plain-text script of steps (`click`, `key`, `type`, `wait`, `minimize`,
//! `restore`, …; [`parse_script`] is the grammar). Input is injected into the
//! frame exactly where egui-winit would have put it, a click is found by the
//! text a control paints (so the script does not hard-code coordinates), and
//! minimise and restore are real `ShowWindowAsync` calls on the native window.
//! Every frame the script provokes is traced like any other, and at the end a
//! summary per step — frames, passes, CPU, the largest change, surface events,
//! and every frame no input or request explains — is written to
//! [`SUMMARY_PATH_VAR`] ([`Summary::render`]). It is run by hand on Windows,
//! with the scenario in `src/ui/testdata/frame_scenario.txt`.
//!
//! # What it never records
//!
//! No note content, title, password, contact, vault name or any other vault
//! data, and nothing a keystroke could be read back from. Events are recorded
//! by **kind only** (`Key`, `Text`, `Paste` — never which key or what text);
//! viewport commands by kind only (`Title` — never the title, which carries the
//! vault name); shapes only as rectangles (never their text). The comparison
//! with the previous frame, and a script's search for a control's label, are
//! made in memory, and only rectangles and the script's own step names are
//! written. `the_trace_never_names_a_key_or_writes_text` holds it.
//!
//! # Where it exists
//!
//! Only with the non-default cargo feature `frame-trace`, and only in a build
//! with debug assertions — a `--release` build with the feature refuses to
//! compile (below), and `release::the_frame_trace_is_absent_from_every_release_artefact`
//! checks that no release or MSIX workflow enables it. It writes to
//! exactly two places: the local files named by `AGAMEMLOCK_FRAME_TRACE` and
//! `AGAMEMLOCK_FRAME_SUMMARY`. Unset, it does nothing. There is no network code
//! here or anywhere else in the application.

#[cfg(not(debug_assertions))]
compile_error!(
    "the `frame-trace` feature is a development diagnostic and must never be built into a \
     release binary: build it with `cargo build --frozen --features frame-trace` (debug profile)"
);

use std::collections::VecDeque;
use std::io::Write;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use eframe::egui;

/// The environment variable that names the trace file.
pub(crate) const TRACE_PATH_VAR: &str = "AGAMEMLOCK_FRAME_TRACE";

/// The environment variable that names a script for the trace to drive.
pub(crate) const SCRIPT_PATH_VAR: &str = "AGAMEMLOCK_FRAME_SCRIPT";

/// The environment variable that names the file the per-step summary is
/// written to when a script ends.
pub(crate) const SUMMARY_PATH_VAR: &str = "AGAMEMLOCK_FRAME_SUMMARY";

/// One frame at 60 Hz: the CPU budget a frame must stay inside.
pub(crate) const FRAME_BUDGET_MS: f64 = 1000.0 / 60.0;

/// The share of the window a presented change has to cover to count as a
/// whole-window change.
pub(crate) const WHOLE_WINDOW_SHARE: f32 = 0.9;

/// The side of the grid cells a change's coverage is counted in, in points.
const CELL: f32 = 8.0;

/// How long a click's button is held: the release is a separate frame, as it
/// is under a real mouse.
const CLICK_HOLD: Duration = Duration::from_millis(60);

/// How long a `wait-for` waits before the script is abandoned.
const WAIT_FOR_LIMIT: Duration = Duration::from_mins(1);

/// Surface statuses `egui-wgpu` reported, and platform calls the application
/// made, since the last pass was traced.
fn surface_events() -> &'static Mutex<Vec<String>> {
    static EVENTS: OnceLock<Mutex<Vec<String>>> = OnceLock::new();
    EVENTS.get_or_init(|| Mutex::new(Vec::new()))
}

/// eframe's CPU figure for the previous frame, as `App::ui` last read it.
fn frame_cpu_slot() -> &'static Mutex<Option<f32>> {
    static CPU: OnceLock<Mutex<Option<f32>>> = OnceLock::new();
    CPU.get_or_init(|| Mutex::new(None))
}

/// Records eframe's `IntegrationInfo::cpu_usage` — the seconds the previous
/// frame took on the CPU, the UI passes, tessellation and GPU submission
/// included and the vsync wait excluded. Called by `App::ui` every pass.
pub(crate) fn frame_cpu(seconds: Option<f32>) {
    if let Ok(mut slot) = frame_cpu_slot().lock() {
        *slot = seconds;
    }
}

/// Records a platform call the application made this frame — the capture
/// exclusion or the session hook being (re)applied to the native window — so
/// the trace shows whether one coincides with a flicker. `what` is a fixed
/// description, never data.
pub(crate) fn note(what: &'static str) {
    if let Ok(mut events) = surface_events().lock() {
        events.push(what.to_owned());
    }
}

/// Wraps the surface-status handler of `config` so every non-success status is
/// recorded before the default action is taken. The action itself is
/// unchanged: this observes, it does not decide.
pub(crate) fn observe_surface(mut config: eframe::WgpuConfiguration) -> eframe::WgpuConfiguration {
    let inner = Arc::clone(&config.on_surface_status);
    config.on_surface_status = Arc::new(move |status| {
        let action = inner(status);
        let line = format!(
            "surface status {} -> {}",
            surface_status_name(status),
            match action {
                eframe::egui_wgpu::SurfaceErrorAction::SkipFrame => "skip frame",
                eframe::egui_wgpu::SurfaceErrorAction::Reconfigure => "reconfigure surface",
                eframe::egui_wgpu::SurfaceErrorAction::RecreateSurface => "recreate surface",
            }
        );
        if let Ok(mut events) = surface_events().lock() {
            events.push(line);
        }
        action
    });
    config
}

fn surface_status_name(status: &eframe::wgpu::CurrentSurfaceTexture) -> &'static str {
    use eframe::wgpu::CurrentSurfaceTexture as S;
    match status {
        S::Success(_) => "Success",
        S::Suboptimal(_) => "Suboptimal",
        S::Timeout => "Timeout",
        S::Occluded => "Occluded",
        S::Outdated => "Outdated",
        S::Lost => "Lost",
        S::Validation => "Validation",
    }
}

/// The name of an input event's kind — never its payload.
fn event_kind(event: &egui::Event) -> String {
    use egui::Event as E;
    match event {
        E::Copy => "Copy".into(),
        E::Cut => "Cut".into(),
        E::Paste(_) => "Paste".into(),
        E::Text(_) => "Text".into(),
        E::Key { .. } => "Key".into(),
        E::PointerMoved(_) => "PointerMoved".into(),
        E::MouseMoved(_) => "MouseMoved".into(),
        E::PointerButton { pressed, .. } => {
            format!("PointerButton({})", if *pressed { "down" } else { "up" })
        }
        E::PointerGone => "PointerGone".into(),
        E::Zoom(_) => "Zoom".into(),
        E::Rotate(_) => "Rotate".into(),
        E::Ime(_) => "Ime".into(),
        E::Touch { .. } => "Touch".into(),
        E::MouseWheel { .. } => "MouseWheel".into(),
        E::WindowFocused(focused) => format!("WindowFocused({focused})"),
        E::Screenshot { .. } => "Screenshot".into(),
        _ => "Other".into(),
    }
}

/// The name of a viewport command's kind — never its payload.
fn command_kind(command: &egui::ViewportCommand) -> String {
    let debug = format!("{command:?}");
    // The variant name is the leading identifier; the payload (a title, which
    // names the vault) is cut off before it is ever written.
    debug
        .split(|c: char| !c.is_ascii_alphanumeric())
        .next()
        .unwrap_or("Unknown")
        .to_owned()
}

/// The viewport's state, as far as a flicker is concerned.
#[derive(Debug, Clone, PartialEq)]
struct ViewportSnapshot {
    inner: Option<egui::Rect>,
    outer: Option<egui::Rect>,
    pixels_per_point: Option<f32>,
    focused: Option<bool>,
    minimized: Option<bool>,
    occluded: Option<bool>,
}

// ── The script ──────────────────────────────────────────────────────────────

/// Which of several controls painting the same label a click means.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Pick {
    /// The first one painted.
    First,
    /// The last one painted (the topmost: a popup is painted after the panels).
    Last,
    /// The first one in the note list (left of the note area).
    Left,
    /// The first one in the note area.
    Right,
}

/// One line of a script.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Item {
    /// Starts a named step: everything until the next one is summarised under
    /// this name. A step whose name starts with `setup` is not held to the
    /// acceptance criteria (start-up and unlocking are not a scenario).
    Step(String),
    /// Waits this long after the previous item.
    Wait(Duration),
    /// Waits until a presented frame paints this exact text.
    WaitFor(String),
    /// Moves the pointer onto the control painting this exact text and presses
    /// the primary button; the release follows [`CLICK_HOLD`] later.
    Click(Pick, String),
    /// Presses and releases a key, with modifiers.
    Key(egui::Key, egui::Modifiers),
    /// Types text into whatever has the keyboard focus.
    Type(String),
    /// Minimises the native window (`ShowWindowAsync(SW_MINIMIZE)`).
    Minimize,
    /// Restores the native window (`ShowWindowAsync(SW_RESTORE)`).
    Restore,
    /// Writes the summary and closes the application.
    End,
    /// The release half of a click (internal, never written in a script).
    Release(egui::Pos2),
}

impl Item {
    /// Whether this item is carried out inside an egui frame (injected input)
    /// rather than by the script's own thread.
    fn needs_frame(&self) -> bool {
        matches!(
            self,
            Self::Click(..) | Self::Key(..) | Self::Type(_) | Self::Release(_) | Self::End
        )
    }
}

/// Parses a script: one item a line, `#` starts a comment.
///
/// ```text
/// step <name>            start a step of the summary
/// wait <ms>              wait, from the previous item
/// wait-for <text>        until a presented frame paints <text>
/// click [@first|@last|@left|@right] <text>
/// key [ctrl+][shift+]<Key>   egui key names: Escape, Enter, P, ArrowDown …
/// type <text>
/// minimize | restore
/// end
/// ```
///
/// # Errors
/// The line number and what is wrong with it.
pub(crate) fn parse_script(text: &str) -> Result<Vec<Item>, String> {
    let mut items = Vec::new();
    for (n, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
        let rest = rest.trim();
        let bad = |what: &str| Err(format!("script line {}: {what}", n + 1));
        let item = match word {
            "step" if !rest.is_empty() => Item::Step(rest.to_owned()),
            "wait" => match rest.parse::<u64>() {
                Ok(ms) => Item::Wait(Duration::from_millis(ms)),
                Err(_) => return bad("`wait` takes milliseconds"),
            },
            "wait-for" if !rest.is_empty() => Item::WaitFor(rest.to_owned()),
            "click" => {
                let (pick, label) = match rest.split_once(' ') {
                    Some(("@first", l)) => (Pick::First, l),
                    Some(("@last", l)) => (Pick::Last, l),
                    Some(("@left", l)) => (Pick::Left, l),
                    Some(("@right", l)) => (Pick::Right, l),
                    _ => (Pick::First, rest),
                };
                if label.trim().is_empty() {
                    return bad("`click` needs the text the control paints");
                }
                Item::Click(pick, label.trim().to_owned())
            }
            "key" => {
                let mut modifiers = egui::Modifiers::NONE;
                let mut name = rest;
                loop {
                    if let Some(r) = name.strip_prefix("ctrl+") {
                        modifiers.ctrl = true;
                        modifiers.command = true;
                        name = r;
                    } else if let Some(r) = name.strip_prefix("shift+") {
                        modifiers.shift = true;
                        name = r;
                    } else {
                        break;
                    }
                }
                match egui::Key::from_name(name) {
                    Some(key) => Item::Key(key, modifiers),
                    None => return bad("unknown key name"),
                }
            }
            "type" if !rest.is_empty() => Item::Type(rest.to_owned()),
            "minimize" => Item::Minimize,
            "restore" => Item::Restore,
            "end" => Item::End,
            _ => return bad("unknown or incomplete item"),
        };
        items.push(item);
    }
    if items.last() != Some(&Item::End) {
        return Err("the script must finish with `end`".to_owned());
    }
    Ok(items)
}

/// Where a click on the control painting `label` lands: the centre of the
/// text, in the presented frame `shapes`. Only the text's rectangle is used.
pub(crate) fn find_label(
    shapes: &[egui::epaint::ClippedShape],
    label: &str,
    pick: Pick,
    note_area_left: f32,
) -> Option<egui::Pos2> {
    let mut hits = shapes.iter().filter_map(|c| match &c.shape {
        egui::Shape::Text(t) if t.galley.text().trim() == label => {
            let rect = t.galley.rect.translate(t.pos.to_vec2());
            rect.intersects(c.clip_rect).then(|| rect.center())
        }
        _ => None,
    });
    match pick {
        Pick::First => hits.next(),
        Pick::Last => hits.next_back(),
        Pick::Left => hits.find(|p| p.x < note_area_left),
        Pick::Right => hits.find(|p| p.x >= note_area_left),
    }
}

/// A script in progress, shared by the frames (which inject its input) and its
/// own thread (which wakes the application when the next item is due and
/// carries out the window-level items).
struct Engine {
    queue: VecDeque<Item>,
    /// When the item before the front one finished.
    cursor: Instant,
    /// When a `wait-for` at the front started waiting.
    waiting_since: Option<Instant>,
    /// Set once a repaint has been asked for the front item, so it is asked
    /// for once.
    poked: bool,
    /// When a `wait-for` last asked for a frame.
    last_poke: Option<Instant>,
    /// Step names, in order, for the trace thread to report.
    started_steps: Vec<String>,
    /// Why the script stopped early, if it did.
    failure: Option<String>,
    /// Set when `end` has been carried out.
    finished: bool,
}

impl Engine {
    fn new(items: Vec<Item>) -> Self {
        Self {
            queue: items.into(),
            cursor: Instant::now(),
            waiting_since: None,
            poked: false,
            last_poke: None,
            started_steps: Vec::new(),
            failure: None,
            finished: false,
        }
    }

    /// Consumes the waits and the steps at the front that are due, and returns
    /// the front item if it is due and needs doing.
    fn due(&mut self, now: Instant) -> Option<&Item> {
        loop {
            match self.queue.front() {
                Some(Item::Wait(d)) => {
                    let at = self.cursor + *d;
                    if now < at {
                        return None;
                    }
                    self.cursor = at;
                    self.queue.pop_front();
                }
                Some(Item::Step(name)) => {
                    self.started_steps.push(name.clone());
                    self.queue.pop_front();
                }
                Some(_) => return self.queue.front(),
                None => return None,
            }
        }
    }

    fn advance(&mut self, now: Instant) {
        self.queue.pop_front();
        self.cursor = now;
        self.poked = false;
        self.last_poke = None;
        self.waiting_since = None;
    }

    fn fail(&mut self, why: String) {
        self.failure = Some(why);
        self.queue.clear();
        self.queue.push_back(Item::End);
    }
}

/// The script's own thread: every few milliseconds, carries out a due
/// window-level item, or asks for one frame for a due input item.
fn run_waker(ctx: &egui::Context, engine: &Mutex<Engine>) {
    loop {
        std::thread::sleep(Duration::from_millis(4));
        let Ok(mut e) = engine.lock() else { return };
        if e.finished {
            return;
        }
        let now = Instant::now();
        match e.due(now).cloned() {
            Some(Item::Minimize) => {
                show_window(false);
                e.advance(now);
                ctx.request_repaint();
            }
            Some(Item::Restore) => {
                show_window(true);
                e.advance(now);
                ctx.request_repaint();
            }
            Some(Item::WaitFor(_)) => {
                let since = *e.waiting_since.get_or_insert(now);
                if now.duration_since(since) > WAIT_FOR_LIMIT {
                    e.fail("a wait-for was never satisfied".to_owned());
                }
                // A frame now and then, so the label is looked for even on an
                // application with nothing to repaint.
                if e.last_poke
                    .is_none_or(|t| now.duration_since(t) >= Duration::from_millis(250))
                {
                    e.last_poke = Some(now);
                    ctx.request_repaint();
                }
            }
            Some(item) if item.needs_frame() && !e.poked => {
                e.poked = true;
                ctx.request_repaint();
            }
            _ => {}
        }
    }
}

/// Minimises or restores this process's main window, as a click on its taskbar
/// button would. Asynchronous, so the script's thread never waits on the UI
/// thread.
#[cfg(target_os = "windows")]
#[allow(unsafe_code)]
fn show_window(restore: bool) {
    use winapi::um::winuser::{ShowWindowAsync, SW_MINIMIZE, SW_RESTORE};
    if let Some(hwnd) = own_main_window() {
        // SAFETY: a window this process owns; `ShowWindowAsync` posts and
        // returns, touching no memory of ours.
        unsafe {
            ShowWindowAsync(hwnd, if restore { SW_RESTORE } else { SW_MINIMIZE });
        }
    }
}

#[cfg(not(target_os = "windows"))]
fn show_window(_restore: bool) {}

/// The largest visible top-level window this process owns: the application's
/// window, not an IME helper.
#[cfg(target_os = "windows")]
#[allow(unsafe_code)]
fn own_main_window() -> Option<winapi::shared::windef::HWND> {
    use winapi::shared::minwindef::{BOOL, LPARAM, TRUE};
    use winapi::shared::windef::{HWND, RECT};
    use winapi::um::processthreadsapi::GetCurrentProcessId;
    use winapi::um::winuser::{
        EnumWindows, GetWindowRect, GetWindowThreadProcessId, IsWindowVisible,
    };

    struct Best {
        pid: u32,
        hwnd: HWND,
        area: i64,
    }
    unsafe extern "system" fn callback(hwnd: HWND, lparam: LPARAM) -> BOOL {
        // SAFETY: `lparam` is the address of the live `Best` below, for the
        // duration of the synchronous `EnumWindows` call.
        let best = unsafe { &mut *(lparam as *mut Best) };
        let mut pid = 0u32;
        let mut r = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        // SAFETY: `hwnd` is valid for the callback; the out-parameters are
        // live locals.
        unsafe {
            GetWindowThreadProcessId(hwnd, &raw mut pid);
            if pid == best.pid && IsWindowVisible(hwnd) != 0 && GetWindowRect(hwnd, &raw mut r) != 0
            {
                let area = i64::from(r.right - r.left) * i64::from(r.bottom - r.top);
                if area > best.area {
                    best.area = area;
                    best.hwnd = hwnd;
                }
            }
        }
        TRUE
    }
    let mut best = Best {
        // SAFETY: no preconditions.
        pid: unsafe { GetCurrentProcessId() },
        hwnd: std::ptr::null_mut(),
        area: 0,
    };
    // SAFETY: `callback` matches WNDENUMPROC; the LPARAM is `best`'s address,
    // alive until `EnumWindows` returns.
    unsafe {
        EnumWindows(Some(callback), (&raw mut best) as LPARAM);
    }
    (!best.hwnd.is_null()).then_some(best.hwnd)
}

/// The display affinity of the application's window as Windows reports it:
/// `0x11` is `WDA_EXCLUDEFROMCAPTURE`. `None` off Windows, or before the window
/// exists.
#[cfg(target_os = "windows")]
#[allow(unsafe_code)]
pub(crate) fn window_affinity() -> Option<u32> {
    use winapi::um::winuser::GetWindowDisplayAffinity;
    let hwnd = own_main_window()?;
    let mut affinity = 0u32;
    // SAFETY: a window this process owns; the out-parameter is a live local.
    let ok = unsafe { GetWindowDisplayAffinity(hwnd, &raw mut affinity) } != 0;
    ok.then_some(affinity)
}

#[cfg(not(target_os = "windows"))]
pub(crate) fn window_affinity() -> Option<u32> {
    None
}

/// `WDA_EXCLUDEFROMCAPTURE`, per the Win32 headers.
const WDA_EXCLUDEFROMCAPTURE: u32 = 0x11;

fn affinity_text(a: Option<u32>) -> String {
    match a {
        Some(WDA_EXCLUDEFROMCAPTURE) => "0x11 (WDA_EXCLUDEFROMCAPTURE)".to_owned(),
        Some(v) => format!("{v:#x} (NOT excluded from capture)"),
        None => "unavailable".to_owned(),
    }
}

// ── The comparison with the previous frame ──────────────────────────────────

/// The shapes that are in one frame and not the other — compared as a
/// multiset, so one shape added at the start does not make every later one
/// count as changed — as rectangles clipped to their clip rectangles.
pub(crate) fn changed_rects(
    old: &[egui::epaint::ClippedShape],
    new: &[egui::epaint::ClippedShape],
) -> Vec<egui::Rect> {
    let mut remaining: Vec<Option<&egui::epaint::ClippedShape>> = old.iter().map(Some).collect();
    let mut changed = Vec::new();
    let rect_of = |c: &egui::epaint::ClippedShape| {
        let r = c.shape.visual_bounding_rect();
        r.is_finite().then(|| r.intersect(c.clip_rect))
    };
    for shape in new {
        if let Some(slot) = remaining.iter_mut().find(|s| s.is_some_and(|o| o == shape)) {
            *slot = None;
        } else if let Some(r) = rect_of(shape) {
            changed.push(r);
        }
    }
    changed.extend(remaining.into_iter().flatten().filter_map(rect_of));
    changed.retain(egui::Rect::is_positive);
    changed
}

/// The share of `window` the rectangles touch, counted on an 8-point grid.
pub(crate) fn coverage(rects: &[egui::Rect], window: egui::Rect) -> f32 {
    if !window.is_positive() {
        return 0.0;
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let (cols, rows) = (
        (window.width() / CELL).ceil() as usize,
        (window.height() / CELL).ceil() as usize,
    );
    let mut cells = vec![false; cols * rows];
    for r in rects {
        let r = r.intersect(window);
        if !r.is_positive() {
            continue;
        }
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let span = |lo: f32, hi: f32, origin: f32, n: usize| {
            let a = (((lo - origin) / CELL).floor().max(0.0) as usize).min(n);
            let b = (((hi - origin) / CELL).ceil().max(0.0) as usize).min(n);
            a..b
        };
        for y in span(r.top(), r.bottom(), window.top(), rows) {
            for x in span(r.left(), r.right(), window.left(), cols) {
                cells[y * cols + x] = true;
            }
        }
    }
    #[allow(clippy::cast_precision_loss)]
    let share = cells.iter().filter(|c| **c).count() as f32 / cells.len() as f32;
    share
}

// ── The summary ─────────────────────────────────────────────────────────────

/// What one step of a scripted run did.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct StepStats {
    pub name: String,
    pub frames: u32,
    pub passes: u32,
    pub discarded: u32,
    /// Presented passes that still asked for a discard (egui ran out of
    /// passes): a frame drawn from a state that had not settled.
    pub unsettled: u32,
    pub max_ui_ms: f64,
    pub max_frame_ms: f64,
    pub over_budget: u32,
    pub max_share: f32,
    pub whole_window: u32,
    /// Presented frames that differ from the one before with no input, no
    /// repaint request and no viewport change to explain them.
    pub unexplained: u32,
    pub surface: Vec<String>,
    pub resizes: u32,
}

/// The whole run.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Summary {
    pub adapter: String,
    pub surface_config: String,
    pub steps: Vec<StepStats>,
    pub affinity: Vec<(String, Option<u32>)>,
    pub failure: Option<String>,
}

impl Summary {
    /// The steps the acceptance criteria apply to: every step but start-up.
    fn scenario(&self) -> impl Iterator<Item = &StepStats> {
        self.steps.iter().filter(|s| !s.name.starts_with("setup"))
    }

    /// Each acceptance criterion with whether it held.
    pub(crate) fn verdicts(&self) -> Vec<(&'static str, bool)> {
        let all = |f: &dyn Fn(&StepStats) -> bool| self.scenario().all(f);
        vec![
            ("the script ran to the end", self.failure.is_none()),
            (
                "no presented frame differs without a cause",
                all(&|s| s.unexplained == 0),
            ),
            (
                "no presented frame was drawn from an unsettled state",
                all(&|s| s.unsettled == 0),
            ),
            (
                "no surface status other than success, no surface rebuild",
                all(&|s| s.surface.iter().all(|e| !e.starts_with("surface")) && s.resizes == 0),
            ),
            (
                "no frame over one 60 Hz budget of CPU",
                all(&|s| s.over_budget == 0),
            ),
            (
                "the window read back as excluded from capture at every check",
                !self.affinity.is_empty()
                    && self
                        .affinity
                        .iter()
                        .all(|(_, a)| *a == Some(WDA_EXCLUDEFROMCAPTURE)),
            ),
        ]
    }

    /// The summary as Markdown, for the workflow's job summary.
    pub(crate) fn render(&self) -> String {
        use std::fmt::Write as _;
        let mut out = String::new();
        out.push_str("### Frame trace summary\n\n");
        let _ = writeln!(out, "* Adapter: `{}`", self.adapter);
        let _ = writeln!(out, "* Surface: `{}`", self.surface_config);
        if let Some(why) = &self.failure {
            let _ = writeln!(out, "* **Script stopped early:** {why}");
        }
        out.push_str(
            "\n| Step | Frames | Passes (discarded) | Unsettled | Max UI CPU ms | Max frame CPU ms \
             | Over 16.7 ms | Largest change | Whole-window | Unexplained | Surface / platform \
             | Resizes |\n|---|---|---|---|---|---|---|---|---|---|---|---|\n",
        );
        for s in &self.steps {
            let _ = writeln!(
                out,
                "| {} | {} | {} ({}) | {} | {:.2} | {:.2} | {} | {:.0} % | {} | {} | {} | {} |",
                s.name,
                s.frames,
                s.passes,
                s.discarded,
                s.unsettled,
                s.max_ui_ms,
                s.max_frame_ms,
                s.over_budget,
                s.max_share * 100.0,
                s.whole_window,
                s.unexplained,
                if s.surface.is_empty() {
                    "—".to_owned()
                } else {
                    s.surface.join("; ")
                },
                s.resizes
            );
        }
        out.push_str("\nCapture affinity, as read back from Windows:\n\n");
        for (when, a) in &self.affinity {
            let _ = writeln!(out, "* {when}: {}", affinity_text(*a));
        }
        out.push_str("\nAcceptance (steps after `setup`):\n\n");
        for (what, ok) in self.verdicts() {
            let _ = writeln!(out, "* {} {what}", if ok { "PASS" } else { "FAIL" });
        }
        out
    }
}

// ── The trace itself ────────────────────────────────────────────────────────

/// The trace: an egui plugin that writes one line per pass.
pub(crate) struct FrameTrace {
    out: std::io::BufWriter<std::fs::File>,
    started: Instant,
    frame: u64,
    viewport: Option<ViewportSnapshot>,
    viewport_changed: bool,
    events: Vec<String>,
    presented: Vec<egui::epaint::ClippedShape>,
    screen: egui::Rect,
    /// The next input hook starts a new frame (the last pass was presented).
    new_frame: bool,
    pass_started: Instant,
    frame_ui_ms: f64,
    script: Option<Arc<Mutex<Engine>>>,
    pending_commands: Vec<egui::ViewportCommand>,
    summary: Summary,
    summary_path: Option<std::path::PathBuf>,
}

impl FrameTrace {
    /// Installs the trace on `ctx` when [`TRACE_PATH_VAR`] names a file, and
    /// writes the start-up facts. `adapter` is the wgpu adapter's description.
    pub(crate) fn install(ctx: &egui::Context, adapter: Option<&str>, surface: &str) {
        let Some(path) = std::env::var_os(TRACE_PATH_VAR) else {
            return;
        };
        let file = match std::fs::File::create(&path) {
            Ok(file) => file,
            Err(e) => {
                eprintln!("AgamemLock frame trace: cannot create the trace file: {e}");
                return;
            }
        };
        let script = std::env::var_os(SCRIPT_PATH_VAR).map(|script_path| {
            std::fs::read_to_string(&script_path)
                .map_err(|e| e.to_string())
                .and_then(|t| parse_script(&t))
        });
        Self::install_with(
            ctx,
            file,
            adapter,
            surface,
            script,
            std::env::var_os(SUMMARY_PATH_VAR).map(Into::into),
        );
    }

    /// [`Self::install`], with the files and the script handed in rather than
    /// named by the environment.
    pub(crate) fn install_with(
        ctx: &egui::Context,
        file: std::fs::File,
        adapter: Option<&str>,
        surface: &str,
        script: Option<Result<Vec<Item>, String>>,
        summary_path: Option<std::path::PathBuf>,
    ) {
        let mut trace = Self {
            out: std::io::BufWriter::new(file),
            started: Instant::now(),
            frame: 0,
            viewport: None,
            viewport_changed: false,
            events: Vec::new(),
            presented: Vec::new(),
            screen: egui::Rect::NOTHING,
            new_frame: true,
            pass_started: Instant::now(),
            frame_ui_ms: 0.0,
            script: None,
            pending_commands: Vec::new(),
            summary: Summary {
                adapter: adapter.unwrap_or("unknown").to_owned(),
                surface_config: surface.to_owned(),
                steps: vec![StepStats {
                    name: "setup (before the script's first step)".to_owned(),
                    ..StepStats::default()
                }],
                ..Summary::default()
            },
            summary_path,
        };
        trace.line(&format!(
            "start | adapter {} | surface {surface} | max passes {}",
            adapter.unwrap_or("unknown"),
            ctx.options(|o| o.max_passes.get())
        ));
        match script {
            Some(Ok(items)) => {
                trace.line(&format!("script | {} items", items.len()));
                let engine = Arc::new(Mutex::new(Engine::new(items)));
                let for_thread = Arc::clone(&engine);
                let ctx2 = ctx.clone();
                std::thread::spawn(move || run_waker(&ctx2, &for_thread));
                trace.script = Some(engine);
            }
            Some(Err(e)) => trace.line(&format!("script | not run: {e}")),
            None => {}
        }
        ctx.add_plugin(trace);
    }

    fn line(&mut self, text: &str) {
        let ms = self.started.elapsed().as_secs_f64() * 1000.0;
        // Flushed per line: the trace is read after the owner closes or kills
        // the application, and a buffered tail would be lost.
        let _ = writeln!(self.out, "{ms:>11.3} ms | {text}");
        let _ = self.out.flush();
    }

    fn step(&mut self) -> &mut StepStats {
        self.summary
            .steps
            .last_mut()
            .expect("the summary always has a step")
    }

    fn check_affinity(&mut self, when: &str) {
        let a = window_affinity();
        self.line(&format!("capture affinity ({when}) {}", affinity_text(a)));
        if cfg!(target_os = "windows") {
            self.summary.affinity.push((when.to_owned(), a));
        }
    }

    /// Starts every step the script has reached since the last frame.
    fn start_steps(&mut self) {
        let Some(engine) = &self.script else { return };
        let names: Vec<String> = engine
            .lock()
            .map(|mut e| std::mem::take(&mut e.started_steps))
            .unwrap_or_default();
        for name in names {
            self.line(&format!("step {name}"));
            self.summary.steps.push(StepStats {
                name: name.clone(),
                ..StepStats::default()
            });
            self.check_affinity(&format!("start of step {name}"));
        }
    }

    /// Carries out the script items due at the start of this frame.
    fn run_script(&mut self, input: &mut egui::RawInput) {
        let Some(engine) = self.script.clone() else {
            return;
        };
        let Ok(mut e) = engine.lock() else { return };
        let now = Instant::now();
        let note_left = crate::ui::main_window::LEFT_PANEL_W;
        while let Some(item) = e.due(now).cloned() {
            match item {
                Item::Click(pick, label) => {
                    let Some(pos) = find_label(&self.presented, &label, pick, note_left) else {
                        e.fail("a click's target was not painted".to_owned());
                        continue;
                    };
                    input.events.push(egui::Event::PointerMoved(pos));
                    input.events.push(egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: egui::Modifiers::NONE,
                    });
                    e.advance(now);
                    // The release is its own frame, as under a real mouse.
                    e.queue.push_front(Item::Release(pos));
                    e.queue.push_front(Item::Wait(CLICK_HOLD));
                    break;
                }
                Item::Release(pos) => {
                    input.events.push(egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed: false,
                        modifiers: egui::Modifiers::NONE,
                    });
                    e.advance(now);
                    break;
                }
                Item::Key(key, modifiers) => {
                    for pressed in [true, false] {
                        input.events.push(egui::Event::Key {
                            key,
                            physical_key: Some(key),
                            pressed,
                            repeat: false,
                            modifiers,
                        });
                    }
                    e.advance(now);
                    break;
                }
                Item::Type(text) => {
                    input.events.push(egui::Event::Text(text));
                    e.advance(now);
                    break;
                }
                Item::End => {
                    e.finished = true;
                    e.queue.clear();
                    self.summary.failure.clone_from(&e.failure);
                    drop(e);
                    self.finish();
                    return;
                }
                // Window-level items and waits for a label are the thread's
                // and the output hook's.
                Item::Minimize
                | Item::Restore
                | Item::WaitFor(_)
                | Item::Wait(_)
                | Item::Step(_) => break,
            }
        }
    }

    fn finish(&mut self) {
        self.check_affinity("end of the script");
        let text = self.summary.render();
        self.line("script | end");
        if let Some(path) = &self.summary_path {
            // A new file the developer named, like the trace itself.
            if let Err(e) =
                std::fs::File::create(path).and_then(|mut f| f.write_all(text.as_bytes()))
            {
                eprintln!("AgamemLock frame trace: cannot write the summary: {e}");
            }
        }
        self.pending_commands.push(egui::ViewportCommand::Close);
    }

    /// After a presented frame: is a `wait-for` at the front satisfied?
    fn check_wait_for(&mut self) {
        let Some(engine) = self.script.clone() else {
            return;
        };
        let Ok(mut e) = engine.lock() else { return };
        let now = Instant::now();
        if let Some(Item::WaitFor(label)) = e.due(now).cloned() {
            if find_label(&self.presented, &label, Pick::First, 0.0).is_some() {
                e.advance(now);
                // The front item may now be an input item: wake for it.
                drop(e);
            }
        }
    }
}

impl egui::Plugin for FrameTrace {
    fn debug_name(&self) -> &'static str {
        "AgamemLock frame trace"
    }

    fn input_hook(&mut self, _ctx: &egui::Context, input: &mut egui::RawInput) {
        self.pass_started = Instant::now();
        if self.new_frame {
            self.frame_ui_ms = 0.0;
            self.viewport_changed = false;
            self.start_steps();
            self.run_script(input);
            self.events = input.events.iter().map(event_kind).collect();
        } else {
            self.events.clear();
        }
        if let Some(r) = input.screen_rect {
            self.screen = r;
        }
        let info = input.viewports.get(&input.viewport_id);
        let snapshot = info.map(|v| ViewportSnapshot {
            inner: v.inner_rect,
            outer: v.outer_rect,
            pixels_per_point: v.native_pixels_per_point,
            focused: v.focused,
            minimized: v.minimized,
            occluded: v.occluded,
        });
        if snapshot != self.viewport {
            let before = self.viewport.clone();
            let resized = before
                .as_ref()
                .map(|b| (b.inner.map(|r| r.size()), b.pixels_per_point))
                != snapshot
                    .as_ref()
                    .map(|s| (s.inner.map(|r| r.size()), s.pixels_per_point));
            let minimised = snapshot.as_ref().and_then(|s| s.minimized) == Some(true)
                || before.as_ref().and_then(|b| b.minimized) == Some(true);
            self.line(&format!(
                "viewport {snapshot:?}{}",
                if resized && before.is_some() && !minimised {
                    " | size or scale changed: egui-wgpu reconfigures the surface"
                } else {
                    ""
                }
            ));
            if resized && before.is_some() && !minimised {
                self.step().resizes += 1;
            }
            self.viewport = snapshot;
            self.viewport_changed = true;
        }
    }

    #[allow(clippy::too_many_lines)]
    fn output_hook(&mut self, ctx: &egui::Context, output: &mut egui::FullOutput) {
        let pass_ms = self.pass_started.elapsed().as_secs_f64() * 1000.0;
        self.frame_ui_ms += pass_ms;
        let pass = output.platform_output.num_completed_passes;
        let max_passes = ctx.options(|o| o.max_passes.get());
        let asked_discard = output.platform_output.requested_discard();
        let discarded = asked_discard && pass < max_passes;
        if self.new_frame {
            self.frame += 1;
        }
        let causes: Vec<String> = ctx
            .repaint_causes()
            .iter()
            .map(|c| format!("{}:{} {}", c.file, c.line, c.reason))
            .collect();
        let discard_reasons: Vec<String> = output
            .platform_output
            .request_discard_reasons
            .iter()
            .map(|c| format!("{}:{} {}", c.file, c.line, c.reason))
            .collect();
        if let Some(root) = output.viewport_output.get_mut(&egui::ViewportId::ROOT) {
            root.commands.append(&mut self.pending_commands);
        }
        let root = output.viewport_output.get(&egui::ViewportId::ROOT);
        let commands: Vec<String> = root
            .map(|v| v.commands.iter().map(command_kind).collect())
            .unwrap_or_default();
        let next = root.map(|v| v.repaint_delay);
        let surface: Vec<String> = surface_events()
            .lock()
            .map(|mut e| std::mem::take(&mut *e))
            .unwrap_or_default();
        let frame_cpu_ms = frame_cpu_slot()
            .lock()
            .ok()
            .and_then(|s| *s)
            .map(|s| f64::from(s) * 1000.0);

        let events = std::mem::take(&mut self.events);
        let had_input = !events.is_empty();
        let mut share = 0.0;
        let diff = if discarded {
            "not presented".to_owned()
        } else {
            let rects = changed_rects(&self.presented, &output.shapes);
            share = coverage(&rects, self.screen);
            self.presented.clone_from(&output.shapes);
            if rects.is_empty() {
                "identical to the previous frame".to_owned()
            } else {
                let r = rects.iter().fold(egui::Rect::NOTHING, |a, b| a.union(*b));
                format!(
                    "differs in [{:.0},{:.0} - {:.0},{:.0}], {:.0} % of the window",
                    r.min.x,
                    r.min.y,
                    r.max.x,
                    r.max.y,
                    share * 100.0
                )
            }
        };

        // The statistics of the current step.
        let viewport_changed = self.viewport_changed;
        let frame_ui_ms = self.frame_ui_ms;
        let first_frame = self.frame <= 1;
        {
            let step = self.step();
            step.passes += 1;
            if discarded {
                step.discarded += 1;
            } else {
                step.frames += 1;
                if asked_discard {
                    step.unsettled += 1;
                }
                step.max_ui_ms = step.max_ui_ms.max(frame_ui_ms);
                if let Some(cpu) = frame_cpu_ms {
                    step.max_frame_ms = step.max_frame_ms.max(cpu);
                    if cpu > FRAME_BUDGET_MS {
                        step.over_budget += 1;
                    }
                }
                if frame_ui_ms > FRAME_BUDGET_MS {
                    step.over_budget += 1;
                }
                step.max_share = step.max_share.max(share);
                if share >= WHOLE_WINDOW_SHARE {
                    step.whole_window += 1;
                }
                if share > 0.0
                    && !had_input
                    && causes.is_empty()
                    && !viewport_changed
                    && !first_frame
                {
                    step.unexplained += 1;
                }
            }
            step.surface.extend(surface.iter().cloned());
        }

        self.line(&format!(
            "frame {} pass {pass} | {} | ui cpu {pass_ms:.2} ms (frame {frame_ui_ms:.2} ms) | \
             eframe cpu of the previous frame {} | shapes {} | {diff} | repaint causes {causes:?} \
             | discard {discard_reasons:?} | events {events:?} | commands {commands:?} | next \
             repaint {next:?}{}",
            self.frame,
            if discarded {
                "DISCARDED"
            } else if asked_discard {
                "presented UNSETTLED"
            } else {
                "presented"
            },
            frame_cpu_ms.map_or_else(|| "unknown".to_owned(), |c| format!("{c:.2} ms")),
            output.shapes.len(),
            if surface.is_empty() {
                String::new()
            } else {
                format!(" | {surface:?}")
            }
        ));
        if first_frame && !discarded {
            self.check_affinity("first presented frame");
        }
        self.new_frame = !discarded;
        if !discarded {
            self.check_wait_for();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Not one key name, character or title can reach the file.
    #[test]
    fn the_trace_never_names_a_key_or_writes_text() {
        let secret = "hunter2-correct-horse";
        for event in [
            egui::Event::Text(secret.into()),
            egui::Event::Paste(secret.into()),
            egui::Event::Key {
                key: egui::Key::H,
                physical_key: Some(egui::Key::H),
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            },
            egui::Event::Ime(egui::ImeEvent::Commit(secret.into())),
        ] {
            let kind = event_kind(&event);
            assert!(!kind.contains(secret) && !kind.contains('H'), "{kind}");
        }
        let kind = command_kind(&egui::ViewportCommand::Title(format!(
            "AgamemLock — {secret}"
        )));
        assert_eq!(kind, "Title");
    }

    fn rect_shape(x: f32) -> egui::epaint::ClippedShape {
        egui::epaint::ClippedShape {
            clip_rect: egui::Rect::EVERYTHING,
            shape: egui::Shape::rect_filled(
                egui::Rect::from_min_size(egui::pos2(x, 10.0), egui::vec2(5.0, 5.0)),
                0.0,
                egui::Color32::RED,
            ),
        }
    }

    #[test]
    fn identical_frames_have_no_difference_and_a_change_is_located() {
        let a = vec![rect_shape(10.0)];
        assert!(changed_rects(&a, &a).is_empty());
        let b = vec![rect_shape(20.0)];
        let rects = changed_rects(&a, &b);
        let r = rects.iter().fold(egui::Rect::NOTHING, |a, b| a.union(*b));
        assert!((r.min.x - 10.0).abs() < 0.01 && (r.max.x - 25.0).abs() < 0.01);
    }

    /// One shape inserted at the front is one change, not a change to every
    /// shape after it — the reason the comparison is a multiset.
    #[test]
    fn an_inserted_shape_is_one_change() {
        let a: Vec<_> = (0u8..10)
            .map(|i| rect_shape(100.0 + 10.0 * f32::from(i)))
            .collect();
        let mut b = a.clone();
        b.insert(0, rect_shape(0.0));
        let rects = changed_rects(&a, &b);
        assert_eq!(rects.len(), 1);
        let window = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(599.0, 414.0));
        assert!(coverage(&rects, window) < 0.01);
        assert!(coverage(&[window], window) > 0.999);
    }

    #[test]
    fn a_script_parses_and_must_end() {
        let items = parse_script(
            "# comment\nstep switch notes\nwait 250\nclick @left Note 1\nkey ctrl+P\n\
             key Escape\ntype abc\nwait-for Open vault\nminimize\nrestore\nend\n",
        )
        .unwrap();
        assert_eq!(items[0], Item::Step("switch notes".into()));
        assert_eq!(items[1], Item::Wait(Duration::from_millis(250)));
        assert_eq!(items[2], Item::Click(Pick::Left, "Note 1".into()));
        assert!(matches!(items[3], Item::Key(egui::Key::P, m) if m.ctrl && m.command));
        assert_eq!(items.last(), Some(&Item::End));
        assert!(parse_script("step a\n").is_err());
        assert!(parse_script("key NoSuchKey\nend\n").is_err());
        assert!(parse_script("wait soon\nend\n").is_err());
    }

    /// The script the evidence workflow runs parses.
    #[test]
    fn the_evidence_script_parses() {
        let text = std::fs::read_to_string("src/ui/testdata/frame_scenario.txt").unwrap();
        let items = parse_script(&text).unwrap();
        assert!(items
            .iter()
            .any(|i| matches!(i, Item::Step(s) if !s.starts_with("setup"))));
    }

    #[test]
    fn a_label_is_found_by_its_text_and_the_pick() {
        let ctx = crate::app::test_context();
        let mut shapes = Vec::new();
        let _ = crate::app::settled(ctx.run_ui(egui::RawInput::default(), |ui| {
            let p = ui.painter();
            for (x, t) in [(20.0, "Same"), (300.0, "Same"), (400.0, "Other")] {
                p.text(
                    egui::pos2(x, 50.0),
                    egui::Align2::LEFT_TOP,
                    t,
                    egui::FontId::proportional(12.0),
                    egui::Color32::BLACK,
                );
            }
        }));
        let out = crate::app::settled(ctx.run_ui(egui::RawInput::default(), |ui| {
            let p = ui.painter();
            for (x, t) in [(20.0, "Same"), (300.0, "Same"), (400.0, "Other")] {
                p.text(
                    egui::pos2(x, 50.0),
                    egui::Align2::LEFT_TOP,
                    t,
                    egui::FontId::proportional(12.0),
                    egui::Color32::BLACK,
                );
            }
        }));
        shapes.extend(out.shapes);
        let first = find_label(&shapes, "Same", Pick::First, 150.0).unwrap();
        let right = find_label(&shapes, "Same", Pick::Right, 150.0).unwrap();
        assert!(first.x < 150.0 && right.x > 150.0);
        assert_eq!(find_label(&shapes, "Same", Pick::Last, 150.0), Some(right));
        assert!(find_label(&shapes, "Missing", Pick::First, 150.0).is_none());
    }

    #[test]
    fn the_summary_holds_the_run_to_every_criterion() {
        let mut s = Summary {
            adapter: "test".into(),
            surface_config: "test".into(),
            steps: vec![
                StepStats {
                    name: "setup".into(),
                    over_budget: 3,
                    ..StepStats::default()
                },
                StepStats {
                    name: "switch".into(),
                    frames: 4,
                    ..StepStats::default()
                },
            ],
            affinity: vec![("start".into(), Some(WDA_EXCLUDEFROMCAPTURE))],
            failure: None,
        };
        assert!(s.verdicts().iter().all(|(_, ok)| *ok), "{}", s.render());
        s.steps[1].unexplained = 1;
        assert!(!s.verdicts().iter().all(|(_, ok)| *ok));
        s.steps[1].unexplained = 0;
        s.affinity.push(("end".into(), Some(0)));
        assert!(s.render().contains("FAIL the window read back"));
    }

    /// The vault the evidence workflow's scenario opens: tagged and untagged
    /// notes at the content limit, and unverified contacts, under `password`
    /// in `dir`.
    fn write_evidence_vault(dir: &std::path::Path, password: &str) {
        use crate::notes::model::{Contact, IdentityKeypair, Section, VaultPayload};
        let mut vault = VaultPayload::new(1_767_225_600);
        let sections = [
            Some(Section::ALL[0]),
            None,
            Some(Section::ALL[1]),
            None,
            Some(Section::ALL[2]),
            None,
        ];
        for (i, section) in sections.into_iter().enumerate() {
            let line = format!("Evidence note {i} line. ");
            let body: String = line
                .repeat(crate::notes::model::MAX_CONTENT_LEN / line.len())
                .chars()
                .take(crate::notes::model::MAX_CONTENT_LEN)
                .collect();
            #[allow(clippy::cast_possible_truncation)]
            let id = [i as u8 + 1; 16];
            #[allow(clippy::cast_possible_wrap)]
            vault
                .add_note(id, &format!("Note {i}"), &body, 1_767_225_600 + i as i64)
                .unwrap();
            vault.notes.last_mut().unwrap().section = section;
        }
        for i in 0..2_u8 {
            let kp = IdentityKeypair::generate();
            vault.contacts.push(Contact {
                id: [i + 40; 16],
                name: format!("Contact {i}"),
                ed25519_public: kp.ed25519_public,
                x25519_public: kp.x25519_public,
                fingerprint_verified: false,
                added_at: 0,
            });
        }
        vault.identity = Some(IdentityKeypair::generate());
        let bytes = crate::vault::storage::encode_vault_with_password(
            password.as_bytes(),
            &vault,
            &crate::vault::storage::EncodeOptions::plain([7u8; 16], Some("Evidence")),
        )
        .unwrap();
        crate::vault::storage::atomic_write(dir, &bytes).unwrap();
    }

    /// Writes the evidence workflow's fixture vault. Run by the workflow only:
    /// `AGAMEMLOCK_FRAME_FIXTURE_DIR` names the vault folder.
    #[test]
    #[ignore = "writes the evidence run's fixture vault; run by hand"]
    fn write_the_evidence_vault() {
        let dir = std::env::var_os("AGAMEMLOCK_FRAME_FIXTURE_DIR")
            .expect("AGAMEMLOCK_FRAME_FIXTURE_DIR names the vault folder");
        write_evidence_vault(std::path::Path::new(&dir), FIXTURE_PASSWORD);
    }

    /// The fixture's password — the one the scenario types. Not a secret.
    const FIXTURE_PASSWORD: &str = "Evidence-Run-2026!";

    /// The evidence scenario runs to its end against the real application —
    /// unlock, note switches, every help page, the windows, the Verify popup —
    /// driven exactly as the Windows run drives it, with its long waits cut
    /// short. What the workflow then measures is the platform, not whether the
    /// script still finds its controls.
    #[test]
    fn the_evidence_scenario_runs_to_its_end_headlessly() {
        use eframe::App as _;
        let text = std::fs::read_to_string("src/ui/testdata/frame_scenario.txt").unwrap();
        assert!(text.contains(&format!("type {FIXTURE_PASSWORD}")));
        let items: Vec<Item> = parse_script(&text)
            .unwrap()
            .into_iter()
            .map(|i| match i {
                Item::Wait(d) if d > Duration::from_millis(1500) => {
                    Item::Wait(Duration::from_millis(150))
                }
                other => other,
            })
            .collect();
        let dir = std::env::temp_dir().join("agamemlock_frame_evidence_headless");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let vault_dir = dir.join("vault");
        write_evidence_vault(&vault_dir, FIXTURE_PASSWORD);
        crate::platform::adopt_vault_dir_override(Some(vault_dir));

        let ctx = crate::app::test_context();
        let mut app = crate::app::App::verifying(&ctx, None);
        let summary = dir.join("summary.md");
        FrameTrace::install_with(
            &ctx,
            std::fs::File::create(dir.join("trace.txt")).unwrap(),
            Some("headless"),
            "headless",
            Some(Ok(items)),
            Some(summary.clone()),
        );
        let mut frame = eframe::Frame::_new_kittest();
        let started = Instant::now();
        let mut closed = false;
        while started.elapsed() < Duration::from_mins(2) {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(599.0, 414.0),
                )),
                time: Some(started.elapsed().as_secs_f64()),
                ..Default::default()
            };
            let out = crate::app::settled(ctx.run_ui(input, |ui| {
                app.logic(ui.ctx(), &mut frame);
                app.ui(ui, &mut frame);
            }));
            if out.viewport_output[&egui::ViewportId::ROOT]
                .commands
                .contains(&egui::ViewportCommand::Close)
            {
                closed = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(8));
        }
        crate::platform::adopt_vault_dir_override(None);
        let trace = std::fs::read_to_string(dir.join("trace.txt")).unwrap();
        let summary = std::fs::read_to_string(&summary).unwrap_or_default();
        assert!(closed, "the script never ended:\n{summary}");
        assert!(
            summary.contains("PASS the script ran to the end"),
            "{summary}\n{}",
            trace.lines().rev().take(30).collect::<Vec<_>>().join("\n")
        );
        for step in text.lines().filter_map(|l| l.strip_prefix("step ")) {
            assert!(
                trace.contains(&format!("step {step}")),
                "{step} never started"
            );
        }
        // Nothing the scenario typed or any note holds reached the trace.
        assert!(!trace.contains(FIXTURE_PASSWORD) && !trace.contains("Evidence note"));
        assert!(!trace.contains("Note 0"));
        if std::env::var_os("AGAMEMLOCK_KEEP_HEADLESS_TRACE").is_none() {
            let _ = std::fs::remove_dir_all(&dir);
        }
    }
}
