//! `BUG-26`: the window outlives its graphics device. Test-only.
//!
//! A display driver that is updated or reset takes every Direct3D 12 device made
//! with it, and so does a graphics card that goes away. The next frame then made
//! `egui-wgpu` panic, and a panic ends the release build on the spot, together
//! with whatever had been typed and not saved. The vendored copy is patched to
//! make a new device in the same window (`.cargo/config.toml`, "LOCAL PATCHES").
//!
//! This runs the patch for real: a window on the desktop, the renderer the
//! application ships with ([`crate::wgpu_options`]), a device removed by the call
//! Direct3D 12 has for that, and a look at the pixels before and after.
//!
//! One test, because one process can have one event loop. It needs a desktop and
//! Direct3D 12, which the Windows runner has (its adapter is WARP). On Linux it is
//! for running by hand, under `xvfb-run` with a Vulkan driver installed.
//!
//! Being the only test with a window, it also asks the two questions about the
//! vendored `winit` that need a window: whether a click counts when the pointer has
//! left and come back to the same place (`BUG-46`), and what size a window has after the
//! scale of its screen has changed, also when it was empty meanwhile (`BUG-53`) or had
//! been given a wrong one (`BUG-57`). And being the only one with a device, it uses the
//! device's few bindings up more than once (`BUG-49`).

use eframe::egui_wgpu::{RenderState, WgpuSetup};
use eframe::wgpu;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Frames between two steps: more than the frames in flight.
const SETTLE: u32 = 5;

/// The client area of the window, in points. Odd, so that at most scales it comes to
/// parts of a pixel.
const INSIDE: [u16; 2] = [321, 201];

/// What the window shows. The second line is glyphs the atlas does not hold yet,
/// so that the first frame after the loss changes part of a texture the new device
/// has never seen.
const LINES: [&str; 2] = ["The quick brown fox", "jumps OVER 13 lazy dogs"];

/// One run of a window whose device is lost once.
#[derive(Default)]
struct Record {
    pictures: Vec<Arc<egui::ColorImage>>,
    frames_after_the_loss: u32,
    scalings: Vec<Scaling>,
    /// Where egui was told that a mouse button went down.
    clicks: Vec<egui::Pos2>,
}

/// One change of the scale, as if the window had come to another screen.
#[derive(Debug, PartialEq)]
struct Scaling {
    dpi: u32,
    /// The client area the window said it would have.
    announced: [i32; 2],
    /// The one it has.
    inside: [i32; 2],
}

struct Probe {
    record: Arc<Mutex<Record>>,
    /// How often a device was asked for, and how often there was none.
    asked: Arc<AtomicUsize>,
    refusals: usize,
    state: Option<RenderState>,
    texture: egui::TextureHandle,
    frame: u32,
    /// The changes of the scale, until they are over; the rest begins at `ready_at`.
    scalings: Option<JoinHandle<Vec<Scaling>>>,
    ready_at: Option<u32>,
    asked_at: Option<Instant>,
    lost_at: Option<u32>,
    /// The size the window gets back once it has another device.
    size: Option<[i32; 2]>,
    deadline: Instant,
}

impl Probe {
    fn new(
        cc: &eframe::CreationContext<'_>,
        record: Arc<Mutex<Record>>,
        asked: Arc<AtomicUsize>,
        refusals: usize,
    ) -> Self {
        let checks: Vec<u8> = (0..32 * 32)
            .map(|i| u8::from((i + i / 32) % 2 == 0) * 200)
            .collect();
        Self {
            record,
            asked,
            refusals,
            state: cc.wgpu_render_state.clone(),
            texture: cc.egui_ctx.load_texture(
                "checks",
                egui::ColorImage::from_gray([32, 32], &checks),
                egui::TextureOptions::NEAREST,
            ),
            frame: 0,
            scalings: None,
            ready_at: None,
            asked_at: None,
            lost_at: None,
            size: None,
            deadline: Instant::now() + Duration::from_secs(90),
        }
    }

    /// Asks for a picture of the window once the frames since `since` have
    /// settled, and again a second later: a frame that could not be drawn takes
    /// the request with it.
    fn picture_after(&mut self, ctx: &egui::Context, since: u32) {
        let asked = self
            .asked_at
            .is_some_and(|at| at.elapsed() < Duration::from_secs(1));
        if !asked && self.frame >= since + SETTLE {
            self.asked_at = Some(Instant::now());
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
        }
    }
}

impl eframe::App for Probe {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        // As `App::logic` does, and for the same reason.
        frame.wgpu_render_state = None;
        self.frame += 1;
        if self.frame == 1 {
            self.scalings = Some(change_the_scale(frame));
        }
        // Not joined before it is over: it waits for this thread to answer messages.
        if let Some(scalings) = self.scalings.take_if(|scalings| scalings.is_finished()) {
            self.record.lock().unwrap().scalings = scalings.join().expect("no window to scale");
            self.ready_at = Some(self.frame);
            #[cfg(target_os = "windows")]
            leave_come_back_and_click(frame);
            use_every_binding_twice(self.state.as_ref().expect("a device"));
        }

        let pressed = ui.input(|i| {
            i.events
                .iter()
                .filter_map(|event| match event {
                    egui::Event::PointerButton {
                        pos, pressed: true, ..
                    } => Some(*pos),
                    _ => None,
                })
                .collect::<Vec<_>>()
        });
        self.record.lock().unwrap().clicks.extend(pressed);

        let arrived: Vec<_> = ui.input(|i| {
            i.events
                .iter()
                .filter_map(|event| match event {
                    egui::Event::Screenshot { image, .. } => Some(Arc::clone(image)),
                    _ => None,
                })
                .collect()
        });
        if !arrived.is_empty() {
            self.asked_at = None;
            self.record.lock().unwrap().pictures.extend(arrived);
            if let Some(state) = self.state.take() {
                // The second time by a window without a client area, so that it gets
                // the new device before it has anything to draw on.
                if self.refusals > 0 {
                    self.size = Some(Window::of(frame).resize([0, 0]));
                }
                lose(&state.device);
                self.lost_at = Some(self.frame);
            } else {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
        if let Some(lost_at) = self.lost_at {
            self.record.lock().unwrap().frames_after_the_loss = self.frame - lost_at;
        }
        // The first device, the refusals, and now the second device.
        if self.asked.load(Ordering::Relaxed) == self.refusals + 2 {
            if let Some(size) = self.size.take() {
                let window = Window::of(frame);
                assert!(window.inside().contains(&0), "{:?}", window.inside());
                window.resize(size);
                self.lost_at = Some(self.frame);
            }
        }

        let since_the_loss = self.lost_at.map(|at| self.frame - at);
        let new_glyphs = since_the_loss.is_some_and(|frames| frames < SETTLE);
        ui.heading(LINES[usize::from(new_glyphs)]);
        ui.image(&self.texture);

        if let Some(ready_at) = self.ready_at {
            self.picture_after(ui.ctx(), self.lost_at.map_or(ready_at, |at| at + SETTLE));
        }
        if Instant::now() > self.deadline {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
        }
        ui.ctx().request_repaint();
    }
}

/// Elsewhere than on Windows the window of this test keeps its size.
#[cfg(not(target_os = "windows"))]
#[derive(Clone, Copy)]
struct Window([i32; 2]);

#[cfg(not(target_os = "windows"))]
impl Window {
    fn of(_: &eframe::Frame) -> Self {
        Self([0, 0])
    }

    fn inside(self) -> [i32; 2] {
        self.0
    }

    fn resize(self, _: [i32; 2]) -> [i32; 2] {
        self.0
    }
}

/// The window of this test, as a number: a thread may be handed it.
#[cfg(target_os = "windows")]
#[derive(Clone, Copy)]
struct Window(isize);

#[cfg(target_os = "windows")]
#[allow(unsafe_code)]
impl Window {
    fn of(frame: &eframe::Frame) -> Self {
        use eframe::wgpu::rwh::{HasWindowHandle as _, RawWindowHandle};

        let handle = frame.window_handle().expect("the window has a handle");
        let RawWindowHandle::Win32(window) = handle.as_raw() else {
            panic!("not a Win32 window: {handle:?}");
        };
        Self(window.hwnd.get())
    }

    /// The size of its client area.
    fn inside(self) -> [i32; 2] {
        let mut area = NOWHERE;
        // SAFETY: the window exists, and so does `area`.
        let asked = unsafe { winapi::um::winuser::GetClientRect(self.0 as _, &raw mut area) };
        assert_ne!(asked, 0, "no client area");
        [area.right, area.bottom]
    }

    /// How much its title bar and its borders take of it at a scale.
    fn frame_at(self, dpi: u32) -> [i32; 2] {
        use winapi::um::winuser::{
            AdjustWindowRectExForDpi, GetWindowLongW, GWL_EXSTYLE, GWL_STYLE,
        };

        let mut frame = NOWHERE;
        // SAFETY: the window exists, and so does `frame`.
        let done = unsafe {
            let style = |which| GetWindowLongW(self.0 as _, which).cast_unsigned();
            AdjustWindowRectExForDpi(&raw mut frame, style(GWL_STYLE), 0, style(GWL_EXSTYLE), dpi)
        };
        assert_ne!(done, 0, "no frame at {dpi} dpi");
        [frame.right - frame.left, frame.bottom - frame.top]
    }

    /// Gives it another size, borders included, and returns the one it had. It never
    /// gets smaller than its title bar, and then has no client area.
    fn resize(self, [width, height]: [i32; 2]) -> [i32; 2] {
        use winapi::um::winuser::{
            GetWindowRect, SetWindowPos, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOZORDER,
        };

        let mut place = NOWHERE;
        let keep = SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE;
        // SAFETY: the window exists, and so does `place`.
        let done = unsafe {
            GetWindowRect(self.0 as _, &raw mut place) != 0
                && SetWindowPos(self.0 as _, std::ptr::null_mut(), 0, 0, width, height, keep) != 0
        };
        assert!(done, "the window has no size, or keeps the one it has");
        [place.right - place.left, place.bottom - place.top]
    }
}

#[cfg(target_os = "windows")]
const NOWHERE: winapi::shared::windef::RECT = winapi::shared::windef::RECT {
    left: 0,
    top: 0,
    right: 0,
    bottom: 0,
};

/// What Windows sends a window whose scale changes: how large will it be, and then the
/// new scale with a place for this size. The last scale is the one the window had, so
/// that the rest of the test has it too.
///
/// Windows 11 does not leave the window alone in between. One that comes back after it
/// was minimized has no client area yet when the new scale arrives (`BUG-53`), and one
/// that was dragged to another screen and pushed back got the size it had divided by the
/// scale, and again with every turn (`BUG-57`).
///
/// In a thread of its own, because that is how these messages arrive: between two
/// frames and not inside one.
#[cfg(target_os = "windows")]
#[allow(unsafe_code)]
fn change_the_scale(frame: &eframe::Frame) -> JoinHandle<Vec<Scaling>> {
    use winapi::shared::windef::{RECT, SIZE};
    use winapi::um::winuser::{GetDpiForWindow, SendMessageW, WM_DPICHANGED, WM_GETDPISCALEDSIZE};

    let window = Window::of(frame);
    std::thread::spawn(move || {
        // SAFETY: the window exists until this thread is over.
        let own = unsafe { GetDpiForWindow(window.0 as _) };
        let empty = [0, 0];
        let wrong = [250, 150];
        let changes = [
            (own * 3 / 2, empty),
            (own, empty),
            (own * 5 / 4, wrong),
            (own * 7 / 4, wrong),
            (own * 3 / 2, wrong),
            (own, wrong),
        ];
        changes
            .map(|(dpi, meanwhile)| {
                let mut whole = SIZE { cx: 0, cy: 0 };
                let mut place = RECT {
                    left: 100,
                    top: 100,
                    ..NOWHERE
                };
                // SAFETY: as above, and `whole` and `place` outlive the messages that
                // point to them: `SendMessageW` returns when a message has been answered.
                unsafe {
                    SendMessageW(
                        window.0 as _,
                        WM_GETDPISCALEDSIZE,
                        dpi as usize,
                        &raw mut whole as isize,
                    );
                    window.resize(meanwhile);
                    assert_eq!(window.inside().contains(&0), meanwhile == empty);
                    place.right = place.left + whole.cx;
                    place.bottom = place.top + whole.cy;
                    SendMessageW(
                        window.0 as _,
                        WM_DPICHANGED,
                        dpi as usize * 0x1_0001,
                        &raw const place as isize,
                    );
                }
                let [across, down] = window.frame_at(dpi);
                Scaling {
                    dpi,
                    announced: [whole.cx - across, whole.cy - down],
                    inside: window.inside(),
                }
            })
            .into()
    })
}

/// Only Windows has the question.
#[cfg(not(target_os = "windows"))]
fn change_the_scale(_: &eframe::Frame) -> JoinHandle<Vec<Scaling>> {
    std::thread::spawn(Vec::new)
}

/// What Windows sends a window when the pointer rests on it, something covers the
/// window for a moment, and the user then clicks without having moved the mouse.
#[cfg(target_os = "windows")]
#[allow(unsafe_code)]
fn leave_come_back_and_click(frame: &eframe::Frame) {
    use winapi::um::winuser::{
        PostMessageW, MK_LBUTTON, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSELEAVE, WM_MOUSEMOVE,
    };

    let window = Window::of(frame);
    // The lower right corner, where nothing is drawn: 300 and 190 pixels in.
    let place = 190 * 0x1_0000 + 300;
    for (message, buttons) in [
        (WM_MOUSEMOVE, 0),
        (WM_MOUSELEAVE, 0),
        (WM_MOUSEMOVE, 0),
        (WM_LBUTTONDOWN, MK_LBUTTON),
        (WM_LBUTTONUP, 0),
    ] {
        // SAFETY: the window is this thread's own and exists; the messages carry
        // numbers only.
        let posted = unsafe { PostMessageW(window.0 as _, message, buttons, place) };
        assert_ne!(posted, 0, "message {message:#x} was refused");
    }
}

/// `BUG-49`: the device has the number of bindings the application asks for, and
/// each comes back when its texture goes. A texture takes two; a font atlas is
/// replaced when it is full and when the window moves to a screen with another
/// scaling.
fn use_every_binding_twice(state: &RenderState) {
    assert_eq!(
        state.device.limits().max_non_sampler_bindings,
        crate::BINDINGS
    );
    let dot = egui::epaint::ImageDelta::full(
        egui::ColorImage::filled([1, 1], egui::Color32::WHITE),
        egui::TextureOptions::LINEAR,
    );
    let mut renderer = state.renderer.write();
    for n in 0..crate::BINDINGS {
        let texture = egui::TextureId::User(u64::from(n));
        renderer.update_texture(&state.device, &state.queue, texture, &dot);
        renderer.free_texture(&texture);
    }
    assert_eq!(state.failure.get(), None);
}

/// Removes the device, the way the operating system does when its driver goes.
///
/// Between frames, not during one. A graphics card stops drawing when it is lost.
/// WARP, the software adapter of the Windows runner, draws in threads of this
/// process, and they go on after `RemoveDevice` although every fence then says
/// that they are done. The renderer frees what they are still reading, and the
/// process ends with an access violation inside `d3d10warp.dll`: 4 runs of 30
/// beside other tests that keep the processor busy, none of 30 that waited.
#[cfg(target_os = "windows")]
#[allow(unsafe_code)]
fn lose(device: &wgpu::Device) {
    use direct3d::core::Interface as _;
    use direct3d::Win32::Graphics::Direct3D12::ID3D12Device5;

    device
        .poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: None,
        })
        .expect("the frames in flight are never finished");

    // SAFETY: the device is used for the two calls below and is not destroyed
    // through this handle.
    let hal = unsafe { device.as_hal::<wgpu::hal::api::Dx12>() }.expect("a Direct3D 12 device");
    let raw: ID3D12Device5 = hal.raw_device().cast().expect("Windows 10 1809 or later");
    // SAFETY: neither call has a precondition.
    unsafe {
        raw.RemoveDevice();
        assert!(
            raw.GetDeviceRemovedReason().is_err(),
            "the device is still there"
        );
    }
}

/// The nearest thing elsewhere: from here on every call on the device fails.
#[cfg(not(target_os = "windows"))]
fn lose(device: &wgpu::Device) {
    device.destroy();
}

/// Opens the window and runs it to its end. `refusals` is how many times no device
/// can be made once the first has been.
fn run(refusals: usize) -> (eframe::Result<()>, Record) {
    let asked = Arc::new(AtomicUsize::new(0));
    let mut wgpu_options = crate::wgpu_options();
    if let WgpuSetup::CreateNew(setup) = &mut wgpu_options.wgpu_setup {
        if !cfg!(target_os = "windows") {
            setup.instance_descriptor.backends = wgpu::Backends::VULKAN;
        }
        let asked = Arc::clone(&asked);
        setup.native_adapter_selector = Some(Arc::new(move |adapters, surface| {
            let asked = asked.fetch_add(1, Ordering::Relaxed);
            if (1..=refusals).contains(&asked) {
                return Err("the driver is being replaced".to_owned());
            }
            adapters
                .iter()
                .find(|a| surface.is_none_or(|surface| a.is_surface_supported(surface)))
                .cloned()
                .ok_or_else(|| "no adapter".to_owned())
        }));
    }
    let record = Arc::new(Mutex::new(Record::default()));
    let outcome = eframe::run_native(
        "AgamemLock test window",
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default()
                .with_inner_size(INSIDE.map(f32::from))
                .with_resizable(false),
            wgpu_options,
            event_loop_builder: Some(Box::new(|builder| {
                #[cfg(target_os = "windows")]
                use winit::platform::windows::EventLoopBuilderExtWindows as _;
                #[cfg(not(target_os = "windows"))]
                use winit::platform::x11::EventLoopBuilderExtX11 as _;
                builder.with_any_thread(true);
            })),
            ..Default::default()
        },
        Box::new({
            let record = Arc::clone(&record);
            move |cc| Ok(Box::new(Probe::new(cc, record, asked, refusals)))
        }),
    );
    let record = std::mem::take(&mut *record.lock().unwrap());
    (outcome, record)
}

/// See the module documentation.
#[test]
#[cfg_attr(
    not(target_os = "windows"),
    ignore = "needs a display and a Vulkan driver"
)]
fn a_lost_graphics_device_is_replaced_in_the_same_window() {
    // Once with a new device to be had at once, once after a few tries: a driver
    // update leaves seconds in which there is none.
    for refusals in [0, 3] {
        let (outcome, record) = run(refusals);
        outcome.expect("the window closed with an error");
        if cfg!(target_os = "windows") {
            assert_eq!(record.scalings.len(), 6);
            for scaling in &record.scalings {
                let dpi = scaling.dpi.cast_signed();
                // Rounded to whole pixels, half of one up.
                let expected = INSIDE.map(|side| (i32::from(side) * dpi * 2 + 96) / 192);
                assert_eq!(
                    (scaling.announced, scaling.inside),
                    (expected, expected),
                    "a window has another size once its scale has changed: {:?}",
                    record.scalings
                );
            }
            assert_eq!(
                record.clicks.len(),
                1,
                "a click without a move after the pointer came back was lost"
            );
        }
        let [before, after] = &record.pictures[..] else {
            panic!(
                "refusals {refusals}: {} pictures, {} frames after the loss",
                record.pictures.len(),
                record.frames_after_the_loss
            );
        };
        let shades: std::collections::HashSet<_> = before.pixels.iter().collect();
        assert!(shades.len() > 2, "nothing was drawn: {shades:?}");
        assert_eq!(before.size, after.size);
        let changed = before
            .pixels
            .iter()
            .zip(&after.pixels)
            .filter(|(a, b)| a != b)
            .count();
        assert_eq!(changed, 0, "refusals {refusals}: the picture changed");
    }
}
