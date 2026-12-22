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
//! Being the only test with a window, it also asks the one question about the
//! mouse that needs a window: whether a click counts when the pointer has left and
//! come back to the same place (`BUG-46`, the patch in the vendored `winit`). And
//! being the only one with a device, it uses the device's few bindings up more than
//! once (`BUG-49`).

use eframe::egui_wgpu::{RenderState, WgpuSetup};
use eframe::wgpu;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Frames between two steps: more than the frames in flight.
const SETTLE: u32 = 5;

/// What the window shows. The second line is glyphs the atlas does not hold yet,
/// so that the first frame after the loss changes part of a texture the new device
/// has never seen.
const LINES: [&str; 2] = ["The quick brown fox", "jumps OVER 13 lazy dogs"];

/// One run of a window whose device is lost once.
#[derive(Default)]
struct Record {
    pictures: Vec<Arc<egui::ColorImage>>,
    frames_after_the_loss: u32,
    /// Where egui was told that a mouse button went down.
    clicks: Vec<egui::Pos2>,
}

struct Probe {
    record: Arc<Mutex<Record>>,
    state: Option<RenderState>,
    texture: egui::TextureHandle,
    frame: u32,
    asked_at: Option<Instant>,
    lost_at: Option<u32>,
    deadline: Instant,
}

impl Probe {
    fn new(cc: &eframe::CreationContext<'_>, record: Arc<Mutex<Record>>) -> Self {
        let checks: Vec<u8> = (0..32 * 32)
            .map(|i| u8::from((i + i / 32) % 2 == 0) * 200)
            .collect();
        Self {
            record,
            state: cc.wgpu_render_state.clone(),
            texture: cc.egui_ctx.load_texture(
                "checks",
                egui::ColorImage::from_gray([32, 32], &checks),
                egui::TextureOptions::NEAREST,
            ),
            frame: 0,
            asked_at: None,
            lost_at: None,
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
                lose(&state.device);
                self.lost_at = Some(self.frame);
            } else {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
        if let Some(lost_at) = self.lost_at {
            self.record.lock().unwrap().frames_after_the_loss = self.frame - lost_at;
        }

        let since_the_loss = self.lost_at.map(|at| self.frame - at);
        let new_glyphs = since_the_loss.is_some_and(|frames| frames < SETTLE);
        ui.heading(LINES[usize::from(new_glyphs)]);
        ui.image(&self.texture);

        self.picture_after(ui.ctx(), self.lost_at.map_or(0, |at| at + SETTLE));
        if Instant::now() > self.deadline {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
        }
        ui.ctx().request_repaint();
    }
}

/// What Windows sends a window when the pointer rests on it, something covers the
/// window for a moment, and the user then clicks without having moved the mouse.
#[cfg(target_os = "windows")]
#[allow(unsafe_code)]
fn leave_come_back_and_click(frame: &eframe::Frame) {
    use eframe::wgpu::rwh::{HasWindowHandle as _, RawWindowHandle};
    use winapi::um::winuser::{
        PostMessageW, MK_LBUTTON, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSELEAVE, WM_MOUSEMOVE,
    };

    let handle = frame.window_handle().expect("the window has a handle");
    let RawWindowHandle::Win32(window) = handle.as_raw() else {
        panic!("not a Win32 window: {handle:?}");
    };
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
        let posted = unsafe { PostMessageW(window.hwnd.get() as _, message, buttons, place) };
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
    let mut wgpu_options = crate::wgpu_options();
    if let WgpuSetup::CreateNew(setup) = &mut wgpu_options.wgpu_setup {
        if !cfg!(target_os = "windows") {
            setup.instance_descriptor.backends = wgpu::Backends::VULKAN;
        }
        let asked = AtomicUsize::new(0);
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
                .with_inner_size([320.0, 200.0])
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
            move |cc| Ok(Box::new(Probe::new(cc, record)))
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
