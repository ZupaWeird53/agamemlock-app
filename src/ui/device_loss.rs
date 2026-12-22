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
            #[cfg(target_os = "windows")]
            trace::say(&format!("a picture at frame {}", self.frame));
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

/// Removes the device, the way the operating system does when its driver goes.
#[cfg(target_os = "windows")]
#[allow(unsafe_code)]
fn lose(device: &wgpu::Device) {
    use direct3d::core::Interface as _;
    use direct3d::Win32::Graphics::Direct3D12::ID3D12Device5;

    trace::say("losing the device");
    if std::env::var_os("AGAM_IDLE").is_some() {
        let polled = device.poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: None,
        });
        trace::say(&format!("waited for the device: {polled:?}"));
    }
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
    trace::say("lost the device");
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
            #[cfg(target_os = "windows")]
            trace::say(&format!(
                "adapter asked for, time {asked}: {:?}",
                adapters.iter().map(wgpu::Adapter::get_info).collect::<Vec<_>>()
            ));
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
    #[cfg(target_os = "windows")]
    trace::say("the window is closed");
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
    #[cfg(target_os = "windows")]
    trace::install();
    for refusals in [0, 3] {
        #[cfg(target_os = "windows")]
        trace::say(&format!("refusals {refusals}"));
        let (outcome, record) = run(refusals);
        outcome.expect("the window closed with an error");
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

/// Scratch, for one run in CI: says where an access violation happened.
#[cfg(target_os = "windows")]
#[allow(unsafe_code)]
mod trace {
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::OnceLock;
    use std::time::Instant;

    #[repr(C)]
    struct ExceptionRecord {
        code: u32,
        flags: u32,
        inner: *mut c_void,
        address: *mut c_void,
        parameters: u32,
        information: [usize; 15],
    }
    #[repr(C)]
    struct Pointers {
        record: *const ExceptionRecord,
        context: *mut c_void,
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn AddVectoredExceptionHandler(
            first: u32,
            handler: unsafe extern "system" fn(*mut Pointers) -> i32,
        ) -> *mut c_void;
        fn GetModuleHandleExW(flags: u32, name: *const u16, module: *mut *mut c_void) -> i32;
        fn GetModuleFileNameW(module: *mut c_void, name: *mut u16, size: u32) -> u32;
        fn GetCurrentThreadId() -> u32;
        fn RtlCaptureStackBackTrace(
            skip: u32,
            count: u32,
            frames: *mut *mut c_void,
            hash: *mut u32,
        ) -> u16;
    }

    static START: OnceLock<Instant> = OnceLock::new();
    static SEEN: AtomicU32 = AtomicU32::new(0);

    pub fn say(what: &str) {
        let at = START.get_or_init(Instant::now).elapsed().as_millis();
        // SAFETY: no precondition.
        let thread = unsafe { GetCurrentThreadId() };
        eprintln!("[{at:>6} ms, thread {thread}] {what}");
    }

    fn place(address: *mut c_void) -> String {
        let mut module = std::ptr::null_mut();
        let mut name = [0u16; 512];
        // SAFETY: the address is only looked up; the buffer has the size given.
        let len = unsafe {
            // FROM_ADDRESS | UNCHANGED_REFCOUNT
            if GetModuleHandleExW(6, address.cast(), &raw mut module) == 0 {
                return format!("{address:p} in no module");
            }
            GetModuleFileNameW(module, name.as_mut_ptr(), 512)
        };
        let name = String::from_utf16_lossy(&name[..len as usize]);
        let name = name.rsplit('\\').next().unwrap_or_default().to_owned();
        format!("{name}+{:#x}", address as usize - module as usize)
    }

    unsafe extern "system" fn handler(pointers: *mut Pointers) -> i32 {
        // SAFETY: the system passes a valid record.
        let record = unsafe { &*(*pointers).record };
        if record.code == 0xC000_0005 && SEEN.fetch_add(1, Ordering::SeqCst) < 3 {
            say(&format!(
                "ACCESS VIOLATION: {} of {:#x} at {}",
                match record.information[0] {
                    0 => "read",
                    1 => "write",
                    _ => "execution",
                },
                record.information[1],
                place(record.address)
            ));
            let mut frames = [std::ptr::null_mut(); 62];
            // SAFETY: the buffer has the size given.
            let count = unsafe {
                RtlCaptureStackBackTrace(0, 62, frames.as_mut_ptr(), std::ptr::null_mut())
            };
            for frame in &frames[..usize::from(count)] {
                eprintln!("    {}", place(*frame));
            }
            eprintln!("{}", std::backtrace::Backtrace::force_capture());
        }
        0
    }

    pub fn install() {
        say("the handler is in place");
        // SAFETY: the handler has the signature asked for and lives for ever.
        unsafe { AddVectoredExceptionHandler(1, handler) };
    }
}
