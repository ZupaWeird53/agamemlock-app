//! AgamemLock — Secure Offline Encrypted Personal Vault
//!
//! Entry point: initialises the eframe application and hands off to the
//! main App loop.

// B3: suppress the black console window on Windows — in the application, not
// in its test harness. A GUI-subsystem test binary started from a console has
// no console to write to, and Rust drops what it prints there without an
// error: `cargo test` in PowerShell showed nothing but `Running unittests` and
// a result, a failing test's message and every `--nocapture` measurement
// included (found on a real laptop, 2026-12-19). CI pipes its output and
// never saw it.
#![cfg_attr(all(target_os = "windows", not(test)), windows_subsystem = "windows")]
#![deny(unsafe_code)]
#![warn(clippy::all, clippy::pedantic)]
#![allow(clippy::module_name_repetitions)]
// Justified: `doc_markdown` wants backticks around every occurrence of the
// product name and of type names used as prose ("AgamemLock", "OsRng",
// "VirtualLock"). The doc comments here are explanatory prose aimed at a human
// reader, and code-formatting a product name mid-sentence makes them harder to
// read, not easier. Every genuine code reference already uses backticks.
#![allow(clippy::doc_markdown)]

mod app;
mod backup;
mod crypto;
// Test-only, like `release` below. `docs` holds the invariants of the documents
// a release ships with — that the root's reference is still one document, that
// every subject it is responsible for is still in it, and that its exit-code
// table still matches the decryptor. Documentation fails silently; these are
// what make part of it fail loudly.
#[cfg(test)]
mod docs;
mod i18n;
mod jobs;
mod notes;
// The third-party notices the About page's Licences button pages through, and
// the test-only generator that writes them (`LIC-01`, `LIC-02`).
mod notices;
mod platform;
// Test-only. `release` holds the invariants of the packaging and release
// pipeline — one source of truth for the version, no signing secret in CI, the
// emergency decryptor present in every channel — which are as load-bearing as
// anything in the other modules and which nothing else would notice breaking
// until a release was already wrong. It compiles no production code, so it is
// not declared outside `cfg(test)`.
#[cfg(test)]
mod release;
mod security;
mod ui;
mod vault;

/// Decodes the embedded window icon.
///
/// The PNG is compiled into the binary, so a decode failure means the build
/// itself is broken rather than anything a user did — but a missing icon is
/// still no reason to refuse to start a password vault, so failure downgrades
/// to a blank icon instead of a panic.
fn load_icon() -> Option<egui::IconData> {
    let png_bytes = include_bytes!("../assets/icons/agamemlock_128.png");
    let image = image::load_from_memory(png_bytes).ok()?.to_rgba8();
    let (width, height) = image.dimensions();
    Some(egui::IconData {
        rgba: image.into_raw(),
        width,
        height,
    })
}

/// One entry of [`SELF_TEST_PRIMITIVES`]: what the primitive is called in the
/// failure message, and the Known-Answer Test that checks it. Named only
/// because `clippy::type_complexity` asks for the pair not to be written
/// inline; the pair itself is the shape, and the shape is what `P-08` pins.
type SelfTest = (&'static str, fn() -> bool);

/// The name of the one self-test that needs something from the machine — 256 MiB
/// — and so the one that can fail without the build being wrong. See [`judge`].
const ARGON2ID: &str = "Argon2id key derivation (crypto::kdf)";

/// The six primitives the startup gate checks, in the order it reports them,
/// each paired with the Known-Answer Test that checks it.
///
/// `P-08` — **a `const` so that the composition of the set can be pinned as a
/// value.** This was an array built inside [`verify_crypto_or_exit`]'s own
/// body, and that left the gate half-pinned in the worse half: every one of the
/// six vectors underneath it has its own Known-Answer Test in its own module,
/// and the *set* had none, so deleting the Ed25519 row left the whole suite
/// green. That is `M-05` — a gate covering two of the six — available again
/// with nothing able to see it, which is why the half that was pinned was not
/// the half the finding was about. `tests::the_startup_gate_still_checks_all_six_primitives`
/// reads this constant and holds its contents against the six names, so a row
/// deleted here fails a test rather than quietly narrowing the gate.
///
/// The rejected alternative was a scanner counting array entries in this file's
/// source text: it pins the text rather than the value, and the next thing to
/// re-wrap these lines would have broken it. Moving the set out of the function
/// body costs one production item and gives the pin a value to read.
///
/// A slice rather than `[_; 6]`, deliberately. With the length in the type a
/// deleted row is a compile error in the test file, which goes red saying
/// nothing about *which* primitive left; as a slice the length is data, and the
/// pin's own message names what went.
///
/// Each function is the module's `selftest`, taken as a function pointer rather
/// than called here — the calls are in [`verify_crypto_or_exit`], which is the
/// only caller and the only place the gate's timing is decided (`R-06`).
const SELF_TEST_PRIMITIVES: &[SelfTest] = &[
    (ARGON2ID, crypto::kdf::selftest),
    (
        "XChaCha20-Poly1305 encryption (crypto::cipher)",
        crypto::cipher::selftest,
    ),
    (
        "HMAC-SHA256, RFC 4231 (crypto::kdf)",
        crypto::kdf::hmac_selftest,
    ),
    (
        "HKDF-SHA256, RFC 5869 (crypto::kdf)",
        crypto::kdf::hkdf_selftest,
    ),
    ("X25519, RFC 7748 (crypto::ecdh)", crypto::ecdh::selftest),
    (
        "Ed25519, RFC 8032 (crypto::identity)",
        crypto::identity::selftest,
    ),
];

/// Verifies that this binary's cryptography still produces the bytes the vault
/// format was built on, and aborts the process if it does not.
///
/// AgamemLock builds every secret it holds out of six primitives from
/// third-party crates. A dependency update that changed any of their outputs
/// would not be caught by any round-trip test — the new build would encrypt,
/// decrypt, sign and verify its own data perfectly while being unable to open a
/// single vault written by the old one. The Known-Answer Tests in `crypto::kdf`,
/// `crypto::cipher`, `crypto::ecdh` and `crypto::identity` compare against
/// fixed vectors and catch exactly that.
///
/// `M-05` — **all six are covered, and four of the vectors are published
/// ones.** The gate used to run two: Argon2id and XChaCha20-Poly1305. The four
/// it did not run were the four on the paths that matter most for a file
/// written elsewhere or long ago — HMAC-SHA256 is the header MAC key,
/// HKDF-SHA256 is the mixing step for both second secrets, and X25519 and
/// Ed25519 are the whole of the `.agasec` exchange. Those four come from
/// RFC 4231, RFC 5869, RFC 7748 and RFC 8032 respectively, so they pin the
/// *specification* rather than this project's reading of it. The two Argon2id
/// vectors stay project-generated of necessity: no published suite carries a
/// vector at a 256 MiB memory cost.
///
/// The four additions cost microseconds — four HMACs, two HKDF derivations, six
/// curve operations and two signatures — so `R-06`, which is about the full
/// Argon2id derivation on this path, is unaffected by them. They do mean the
/// lock screen's notice must not name Argon2id alone: six primitives are being
/// checked, and a sentence naming one of them would be describing a gate this
/// product stopped having at `M-05`.
///
/// # Where this runs, and what it still gates (`R-06`)
///
/// It is called from `App::logic`, on the first pass after a frame carrying the
/// lock screen's verifying notice has been laid out — **not** from `main`, where
/// it used to be. The reason is in `app::Startup`: a full Argon2id derivation at
/// production cost is ~0.6 s on a desk machine and several seconds on the
/// weakest ARM64 tablet the Store reaches, and every one of those seconds used
/// to be spent before `eframe::run_native` had a window on the screen.
///
/// **Nothing about the test itself changed.** Same six primitives, same vectors,
/// same `exit(1)`, and still before any vault is opened: the two startup steps
/// that read the vault file are in `App::finish_startup`, which this function's
/// caller runs immediately after it and never before. `App::finish_startup`
/// carries the enumeration of every path to vault content and which of them had
/// to move for that to be true — it does **not** hold structurally, which is
/// what `R-06`'s own option text got wrong.
///
/// A broken build therefore still cannot open a vault or write one. What it can
/// now do that it could not before is put a window on the screen for the length
/// of the test and then vanish; the diagnosis is on stderr either way, and the
/// non-zero exit status is the signal that always survives.
///
/// Every self-test runs even when an earlier one has failed, so the message
/// names every broken primitive rather than only the first one.
///
/// `BUG-29` — a machine with no memory to spare ends here too, with a different
/// message: see [`judge`].
pub(crate) fn verify_crypto_or_exit() {
    // The set itself is [`SELF_TEST_PRIMITIVES`], which is what `P-08` pins.
    // Every self-test still runs even when an earlier one has failed, so the
    // message below names every broken primitive rather than only the first —
    // the loop has no `break` and no `?`, and nothing is short-circuited.
    //
    // `Vec::new` allocates nothing until something is pushed, so a sound build
    // reaches the `return` below having allocated no more than the array in
    // this body did.
    let mut failed: Vec<&str> = Vec::new();
    for &(name, selftest) in SELF_TEST_PRIMITIVES {
        if !selftest() {
            failed.push(name);
        }
    }

    match judge(&failed, crypto::kdf::known_answers) {
        Gate::Sound => return,
        Gate::NotEnoughMemory(message) => {
            eprintln!("AgamemLock: {message}");
            #[cfg(target_os = "windows")]
            security::single_instance::show_error_box(&i18n::core_message(&message));
            std::process::exit(1);
        }
        Gate::Broken => {}
    }

    // stderr, not a dialog: this path has to work before any windowing system
    // is initialised, and on Windows the GUI subsystem gives this binary no
    // console at all — the message is for whoever runs it from a terminal or
    // captures its output. The non-zero exit status is the signal that always
    // survives.
    eprintln!("AgamemLock: CRYPTOGRAPHIC SELF-TEST FAILED");
    eprintln!();
    eprintln!("This binary does not reproduce the known-answer test vectors for:");
    for name in &failed {
        eprintln!("  - {name}");
    }
    eprintln!();
    eprintln!("This build's cryptography does not match the cryptography that");
    eprintln!("encrypted existing vaults. It could neither open them nor write a");
    eprintln!("vault that a correct build could open, so it refuses to start.");
    eprintln!();
    eprintln!("DO NOT USE THIS BINARY. Your vault file has not been touched.");
    eprintln!("Uninstalling the Store app deletes the vault: copy vault.agamemlock to");
    eprintln!("another place before you reinstall. A build of your own: rebuild from a");
    eprintln!("clean checkout with the toolchain pinned in rust-toolchain.toml.");

    // The GUI has no console (`windows_subsystem = "windows"`), so stderr
    // reaches nobody there: without this box the window simply vanished. The
    // box blocks until it is dismissed; the exit below is unconditional.
    #[cfg(target_os = "windows")]
    security::single_instance::show_error_box(i18n::t().selftest_failed);
    std::process::exit(1);
}

/// What the self-tests add up to.
#[derive(Debug, PartialEq, Eq)]
enum Gate {
    /// Every primitive reproduced its vectors.
    Sound,
    /// The key derivation could not get the memory it needs, so it has not been
    /// checked and nothing may be opened. Carries the sentence that says so.
    NotEnoughMemory(String),
    /// At least one primitive does not reproduce its vectors.
    Broken,
}

/// Decides what `failed`, the names of the self-tests that did not pass, means.
///
/// `BUG-29`. Argon2id cannot be checked without the 256 MiB an unlock needs, and
/// a start on a machine that had none left was answered with "this copy failed
/// its cryptographic self-test, reinstall it from the Store". The copy was
/// sound; and uninstalling a Store application deletes its data folder, with the
/// vault in it. So when Argon2id is the only name on the list it is asked once
/// more, through the form of the test that can say "there was no memory"
/// (`crypto::kdf::known_answers`), and that answer is the verdict:
///
/// * it still could not get the memory — say that, and still refuse to go on;
/// * it got the memory and matched — the shortage has passed and the build is
///   sound;
/// * it got the memory and did not match — the build is broken, as before.
///
/// Any other name on the list is a primitive that needs nothing from the
/// machine, so it is the build's fault whatever Argon2id says.
fn judge(failed: &[&str], argon2id: impl FnOnce() -> crypto::kdf::KnownAnswers) -> Gate {
    use crypto::kdf::KnownAnswers;

    match failed {
        [] => Gate::Sound,
        [only] if *only == ARGON2ID => match argon2id() {
            KnownAnswers::Matched => Gate::Sound,
            KnownAnswers::NotEnoughMemory(message) => Gate::NotEnoughMemory(message),
            KnownAnswers::Mismatched => Gate::Broken,
        },
        _ => Gate::Broken,
    }
}

/// The renderer, pinned: Direct3D 12 through a DXGI flip-model swap chain on
/// the adapter Windows drives the display with, three buffers, vsync.
///
/// WHY IT IS PINNED (pre-release pass A, FLK-01 / FLK-02). `WgpuConfiguration::default()` does not choose Direct3D
/// 12. Its setup (`egui_wgpu::WgpuSetupCreateNew::without_display_handle`)
/// asks for `Backends::PRIMARY | GL` and `PowerPreference::HighPerformance`.
/// wgpu-core's `Instance::request_adapter` lists every backend's adapters in
/// the order Vulkan, Metal, Dx12, Gl, then stable-sorts them discrete GPU
/// first and takes the head, so wherever the GPU driver provides Vulkan — the
/// current NVIDIA, AMD and Intel drivers do — the window was presented by the
/// GPU vendor's Vulkan driver, not by the DXGI swap chain this documentation
/// described, and on the discrete GPU where there is one. On a laptop whose display hangs off the integrated GPU
/// that means: every present is rendered on the discrete GPU, copied across
/// adapters, and handed to DWM through the vendor's own Vulkan presentation
/// layer, and the discrete GPU powers down between bursts of input and has to
/// wake for the next click. None of that is the application's to control,
/// and every one of the reported symptoms — a frame that blinks when the
/// window's composition changes, a stall when a note is clicked after a pause
/// — is what it looks like. The defaults also read `WGPU_BACKEND`,
/// `WGPU_POWER_PREF`, `WGPU_DX12_*` and the validation variables from the
/// environment, so the renderer was not even fixed per machine.
///
/// WHAT IS PINNED, field by field — nothing is read from the environment:
///
/// * `Backends::DX12` only. DXGI is Windows' own presentation path, the one
///   DWM, the capture-exclusion affinity (`WDA_EXCLUDEFROMCAPTURE`) and the
///   window transitions are built around. Every supported Windows (10/11,
///   x86-64 and ARM64) has it, and it always has an adapter: when no GPU
///   driver offers feature level 11_0, DXGI enumerates WARP, the software
///   rasteriser, which wgpu keeps (`auxil::dxgi::factory::enumerate_adapters`).
/// * `PowerPreference::None`: wgpu-core keeps the backend's enumeration
///   order, and DXGI's `EnumAdapters1` lists first the adapter driving the
///   primary display, honouring the per-application GPU choice in Windows
///   Settings. So the frames are drawn where they are shown, with no
///   cross-adapter copy and no discrete GPU to wake.
/// * `Dx12SwapchainKind::DxgiFromHwnd`: a flip-model swap chain made from the
///   window handle itself, not a DirectComposition visual layered over it.
/// * `Dx12UseFrameLatencyWaitableObject::Wait`: the swap chain's latency
///   waitable object paces acquisition, so the CPU never queues frames DWM
///   has not taken.
/// * `Dx12Compiler::Fxc`: built into Windows, so no `dxcompiler.dll` ships.
/// * Instance flags: the shipped build's own value
///   (`InstanceFlags::from_build_config()` without debug assertions). Debug
///   builds add wgpu's validation, except the frame-trace build, whose CPU
///   figures have to describe the renderer that ships.
///
/// THE SURFACE. `PresentMode::Fifo` — vsync, the one mode every surface
/// supports, named rather than left to `AutoVsync` to resolve — and
/// `desired_maximum_frame_latency: Some(2)`, three buffers. eframe's native
/// default is `Some(1)`, which is not single-buffering: `wgpu-hal` turns a
/// latency of N into N+1 buffers (DX12: `swap_chain_buffer =
/// maximum_frame_latency + 1` and `IDXGISwapChain2::SetMaximumFrameLatency`).
/// With two buffers, wgpu's own warning on the field applies: "the CPU and
/// GPU cannot run in parallel", because a single refresh must cover both
/// while DWM holds the other buffer. A 599x414 window of flat rectangles and
/// text has no GPU work worth trading a frame of latency for.
///
/// THE DEVICE: what [`small_device`] makes of egui-wgpu's own.
///
/// `eframe` re-exports `egui_wgpu` and `wgpu`, so naming these costs no new
/// dependency and no change to `vendor/`: the `dx12` feature is already on
/// through eframe's defaults.
fn wgpu_options() -> eframe::WgpuConfiguration {
    use eframe::egui_wgpu::{WgpuSetup, WgpuSetupCreateNew};
    use eframe::wgpu;

    let stock = WgpuSetupCreateNew::without_display_handle();
    let stock_device = std::sync::Arc::clone(&stock.device_descriptor);
    let options = eframe::WgpuConfiguration {
        surface: SURFACE,
        wgpu_setup: WgpuSetup::CreateNew(WgpuSetupCreateNew {
            instance_descriptor: wgpu::InstanceDescriptor {
                backends: wgpu::Backends::DX12,
                flags: instance_flags(),
                backend_options: wgpu::BackendOptions {
                    dx12: wgpu::Dx12BackendOptions {
                        shader_compiler: wgpu::Dx12Compiler::Fxc,
                        presentation_system: wgpu::Dx12SwapchainKind::DxgiFromHwnd,
                        latency_waitable_object: wgpu::Dx12UseFrameLatencyWaitableObject::Wait,
                        force_shader_model: wgpu::ForceShaderModelToken::default(),
                        agility_sdk: None,
                    },
                    ..wgpu::BackendOptions::default()
                },
                memory_budget_thresholds: wgpu::MemoryBudgetThresholds::default(),
                display: None,
            },
            power_preference: wgpu::PowerPreference::None,
            device_descriptor: std::sync::Arc::new(move |adapter| {
                small_device(stock_device(adapter))
            }),
            // eframe supplies the display handle.
            ..stock
        }),
        ..eframe::WgpuConfiguration::default()
    };
    // Development builds only: every non-success surface status is recorded
    // before the default action is taken — see `ui::frame_trace`.
    #[cfg(feature = "frame-trace")]
    let options = ui::frame_trace::observe_surface(options);
    options
}

/// See [`wgpu_options`], "THE SURFACE".
const SURFACE: eframe::SurfaceConfig = eframe::SurfaceConfig {
    present_mode: eframe::wgpu::PresentMode::Fifo,
    desired_maximum_frame_latency: Some(2),
};

/// How many places the table of bindings has. egui takes one for its uniform
/// buffer and two for each texture, and there are two textures: the font atlas
/// and the logo.
pub(crate) const BINDINGS: u32 = 1024;

/// egui-wgpu's own device (default limits, 8192 px textures), without what `wgpu`
/// sets aside for a scene and this window never touches (`BUG-49`).
///
/// * A table of 1,000,000 bindings, made with the device. `wgpu` warns about it
///   itself (`Limits::max_non_sampler_bindings`): with an integrated GPU it is
///   system memory.
/// * Memory in blocks of 128 MB for the GPU and 64 MB for uploads
///   (`MemoryHints::Performance`), of which the first of each is taken for a
///   single buffer. `MemoryHints::MemoryUsage` starts at 8 and 4 MB, and
///   something larger than a block, a font atlas full of Japanese, still gets one
///   of its own.
fn small_device(
    stock: eframe::wgpu::DeviceDescriptor<'static>,
) -> eframe::wgpu::DeviceDescriptor<'static> {
    use eframe::wgpu;

    wgpu::DeviceDescriptor {
        required_limits: wgpu::Limits {
            max_non_sampler_bindings: BINDINGS,
            ..stock.required_limits
        },
        memory_hints: wgpu::MemoryHints::MemoryUsage,
        ..stock
    }
}

/// See [`wgpu_options`], "Instance flags".
fn instance_flags() -> eframe::wgpu::InstanceFlags {
    use eframe::wgpu::InstanceFlags;
    if cfg!(debug_assertions) && !cfg!(feature = "frame-trace") {
        InstanceFlags::debugging()
    } else {
        // `InstanceFlags::from_build_config()` without debug assertions.
        InstanceFlags::VALIDATION_INDIRECT_CALL
    }
}

/// Whether the window has opened: [`the_window_has_opened`] has been called.
static WINDOW_OPENED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Called by `App` on the first pass after a painted frame, before the self-test
/// and so before any vault is opened.
pub(crate) fn the_window_has_opened() {
    WINDOW_OPENED.store(true, std::sync::atomic::Ordering::Release);
}

/// `BUG-43`: a panic before the window has opened is shown to the user.
///
/// The application has no console, so such a panic looked like a double-click
/// that did nothing, on every attempt, with nothing to tell anyone about it. A
/// damaged system font used to cause one (`BUG-25`). It gets the box of a window
/// that could not be opened (`BUG-21`), with the panic's own words as the reason.
///
/// Only until the window has opened. Nothing in the process is secret before that;
/// afterwards the vault may be open, and a panic ends the process at once
/// (`security::crash_guard`, whose hook this one runs first).
///
/// The box has a thread to itself. A message box hands messages to every window
/// of the thread that shows it, and here that could be a window its own code has
/// left half-made and locked: a process that waits for itself, unseen, with the
/// single-instance mutex in its hands. If the thread cannot start, there is no
/// box.
#[cfg(target_os = "windows")]
fn show_a_panic_before_the_window() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        previous(panic);
        if WINDOW_OPENED.load(std::sync::atomic::Ordering::Acquire) {
            return;
        }
        let place = panic.location().map(|at| (at.file(), at.line()));
        let text = i18n::fill(
            i18n::t().window_failed,
            &[("error", &panic_reason(panic.payload_as_str(), place))],
        );
        let shown = std::thread::Builder::new()
            .spawn(move || security::single_instance::show_error_box(&text));
        if let Ok(shown) = shown {
            let _ = shown.join();
        }
    }));
}

/// What a panic said and where it was raised: the file as this repository names
/// it, without the folders of the computer it was built on.
#[cfg(any(target_os = "windows", test))]
fn panic_reason(message: Option<&str>, place: Option<(&str, u32)>) -> String {
    let message = message.unwrap_or("panic");
    let Some((file, line)) = place else {
        return message.to_owned();
    };
    let file = file.replace('\\', "/");
    let file = file
        .rsplit_once("/vendor/")
        .map_or(file.as_str(), |(_, inside)| inside);
    format!("{message} ({file}:{line})")
}

/// `argument`, the first on the command line, as the path of an `.agasec` file:
/// what Windows starts the application with when one is double-clicked. `None`
/// for anything else.
///
/// `BUG-39`: in any case, because that is how Windows matches an extension to
/// the application it belongs to. `NOTE.AGASEC`, as some mail and archive programs
/// write a name, used to open AgamemLock and then nothing.
fn exchange_file(argument: std::ffi::OsString) -> Option<std::path::PathBuf> {
    let path = std::path::PathBuf::from(argument);
    path.extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("agasec"))
        .then_some(path)
}

fn main() -> eframe::Result<()> {
    // `PRIV-01`: before anything that could hold a secret or crash. Asks
    // Windows Error Reporting to collect no heap for this process and, where a
    // panic aborts (release), installs the hook that wipes secrets first and
    // then hands the panic to the standard hook unchanged
    // (`security::crash_guard`).
    security::crash_guard::install();
    #[cfg(target_os = "windows")]
    show_a_panic_before_the_window();

    let pending_file = std::env::args_os().nth(1).and_then(exchange_file);
    #[cfg_attr(not(target_os = "windows"), allow(unused_variables))]
    let has_file = pending_file.is_some();

    // B11 / `P-03` / `R-06`: the single-instance check is the first action this
    // process takes that costs anything or touches anything outside itself.
    // A second launch shows an error box and exits.
    //
    // **The comment that used to be here said this "MUST be the very first
    // action — before UI, before anything else", and the code disagreed with
    // it**: `verify_crypto_or_exit()` ran above, so a double-click left two
    // processes each allocating 256 MiB for an Argon2id derivation before one of
    // them found out it was second. That was `P-03` — a reader fixing `R-06` had
    // two contradictory statements in one file about what must come first — and
    // `R-06` option A is what resolved it, by making the code true rather than
    // the comment weaker. The self-test now runs from `App::logic`, behind the
    // first painted frame, so there is nothing above this but the argument
    // parse, which is needed to word the error box below.
    //
    // What is still *not* claimed: that this is the first action full stop.
    // Reading `argv` precedes it, and on the failure path
    // `show_already_running_error` needs that answer. What matters for `R-06` is
    // that nothing expensive and nothing shared is reached before the mutex, and
    // an `args_os().nth(1)` is neither.
    //
    // D-07: the name is derived from this user's SID and lives in `Global\`, so
    // one user is one instance across every session they are signed into. Three
    // answers, not two, and the third is the reason this is a `match` rather
    // than an `if let`: a mutex that could NOT be created says nothing about
    // whether this process is alone. The application starts anyway — the guard
    // is an interface courtesy and the vault file lock is what protects the data
    // — but it starts without the guarantee, and it must never record that
    // state as if it had been the first instance. `acquire` has already said so
    // on stderr by the time this runs.
    #[cfg(target_os = "windows")]
    let _guard: Option<security::single_instance::SingleInstanceGuard> = {
        use security::single_instance::Acquisition;
        match security::single_instance::acquire() {
            Acquisition::FirstInstance(g) => Some(g),
            Acquisition::AlreadyRunning => {
                // The saved language is read here, on the way out, and not
                // before the mutex: R-06 above.
                i18n::set(i18n::pref::load());
                security::single_instance::show_already_running_error(has_file);
                std::process::exit(1);
            }
            Acquisition::Unavailable => None,
        }
    };

    // The interface language, before anything is painted: the first frame —
    // the unlock screen — is already in the saved language. A file read of a
    // few bytes; a missing or unusable file is English, silently
    // (`i18n::pref`).
    i18n::set(i18n::pref::load());

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("AgamemLock")
        .with_inner_size([599.0_f32, 414.0_f32])
        // Fixed window: no resize, no maximise, and (with `resizable(false)`)
        // no fullscreen toggle — every screen is laid out for exactly 599×414.
        .with_resizable(false)
        .with_maximize_button(false);
    if let Some(icon) = load_icon() {
        viewport = viewport.with_icon(icon);
    }

    let native_options = eframe::NativeOptions {
        viewport,
        // Open centred on the primary monitor rather than wherever the window
        // manager happens to drop a 599x414 window — which on Windows is the
        // top-left cascade position, and on a large display puts a small fixed
        // window in the corner of the screen.
        //
        // This is the `ViewportBuilder` position API: the monitor's size is not
        // known until the event loop exists, so eframe resolves the flag by
        // calling `ViewportBuilder::with_position` with the centred coordinates
        // once it has one. Setting a position here instead would have to guess
        // the screen size.
        centered: true,
        wgpu_options: wgpu_options(),
        ..Default::default()
    };

    let outcome = eframe::run_native(
        "AgamemLock",
        native_options,
        // eframe 0.30 made the app creator fallible: it returns
        // `Result<Box<dyn App>, _>` so an integration can report a set-up
        // failure instead of panicking inside the event loop. `App::new` cannot
        // fail — everything that can is already decided before this point, and
        // the cryptographic self-test, which is the one thing here that exits
        // the process outright, now runs from `App::logic` on the pass after the
        // first frame (`R-06`, `app::Startup`) — so the constructor is simply
        // wrapped in `Ok`.
        //
        // `PRIV-01`: the `App` is registered with the crash guard once it is in
        // the `Box` eframe keeps for the life of the window, so the address the
        // panic wipe reaches is the one it will keep. Converting `Box<App>` to
        // `Box<dyn App>` moves no bytes.
        Box::new(move |cc| {
            let mut app = Box::new(app::App::new(cc, pending_file));
            security::crash_guard::register_owner(&mut *app);
            Ok(app)
        }),
    );

    // `BUG-21`: without a window there is nothing on screen to say why, and the
    // GUI has no console for the error `main` returns: a machine whose graphics
    // driver refuses Direct3D 12 saw a double-click do nothing at all.
    #[cfg(target_os = "windows")]
    if let Err(e) = &outcome {
        security::single_instance::show_error_box(&i18n::fill(
            i18n::t().window_failed,
            &[("error", e)],
        ));
    }
    outcome
}

#[cfg(test)]
mod tests {
    /// A failed self-test says so on screen before the process exits.
    ///
    /// The GUI is built for the Windows GUI subsystem, so the lines the gate
    /// writes to stderr reach no one: before this, a failed known-answer test
    /// made the window vanish without a word. The exit stays unconditional
    /// (fail closed); what is pinned is that the box comes first, on Windows,
    /// with the catalogue's text, and that every language has that text and
    /// names where to reinstall from.
    #[test]
    fn a_failed_self_test_is_shown_before_the_exit() {
        let source = include_str!("main.rs").replace("\r\n", "\n");
        let body = source
            .split_once("pub(crate) fn verify_crypto_or_exit() {")
            .and_then(|(_, rest)| rest.split_once("\n}\n"))
            .map(|(body, _)| body)
            .expect("verify_crypto_or_exit is here");
        let shown = body
            .find("show_error_box(i18n::t().selftest_failed)")
            .expect("the self-test failure shows no message box");
        let gated = body[..shown]
            .trim_end()
            .ends_with("#[cfg(target_os = \"windows\")]\n    security::single_instance::");
        assert!(
            gated,
            "the box is not the Windows-only statement before the exit"
        );
        let exit = body.rfind("std::process::exit(1)").expect("the gate exits");
        assert!(shown < exit, "the box comes after the exit");
        for lang in crate::i18n::Lang::ALL {
            let text = lang.catalogue().selftest_failed;
            assert!(
                text.contains("AgamemLock") && text.contains("Microsoft Store"),
                "{}: {text:?}",
                lang.code()
            );
            // Uninstalling a Store application deletes the vault with it, so the
            // box names the file to copy out first (`BUG-68`).
            assert!(
                text.contains("vault.agamemlock"),
                "{}: {text:?}",
                lang.code()
            );
        }
    }

    /// `BUG-43`: a panic before the window has opened reaches the user, after the
    /// crash guard has done its part and from a thread that owns no window, and
    /// one after it does not hold the process up. Read off the source: a panic
    /// hook belongs to the whole process, the test harness included.
    #[test]
    fn a_panic_before_the_window_is_shown() {
        let source = include_str!("main.rs").replace("\r\n", "\n");
        let body = |from: &str| {
            let Some((body, _)) = source
                .split_once(from)
                .and_then(|(_, rest)| rest.split_once("\n}\n"))
            else {
                panic!("main.rs has no {from:?}");
            };
            body
        };
        let in_order = |body: &str, parts: &[&str]| {
            let mut from = 0;
            for part in parts {
                let at = body[from..]
                    .find(part)
                    .unwrap_or_else(|| panic!("{part:?} is missing or out of its place"));
                from += at + part.len();
            }
        };
        in_order(
            body("\nfn show_a_panic_before_the_window() {"),
            &[
                "previous(panic);",
                "if WINDOW_OPENED.load(",
                "return;",
                ".spawn(move || security::single_instance::show_error_box(&text))",
                "shown.join()",
            ],
        );
        in_order(
            body("\nfn main() -> eframe::Result<()> {"),
            &[
                "security::crash_guard::install();",
                "show_a_panic_before_the_window();",
                "exchange_file",
            ],
        );
        let app = include_str!("app.rs").replace("\r\n", "\n");
        let gate = app
            .split_once("fn run_self_test_if_armed(&mut self) {")
            .and_then(|(_, rest)| rest.split_once("\n    }\n"))
            .map(|(body, _)| body)
            .expect("the self-test's gate is in app.rs");
        in_order(
            gate,
            &[
                "if self.startup != Startup::Painted {",
                "crate::the_window_has_opened();",
                "crate::verify_crypto_or_exit();",
                "self.finish_startup();",
            ],
        );
    }

    /// The reason names the file without the building computer's folders, and
    /// says something whatever the panic carried.
    #[test]
    fn the_reason_of_a_panic_is_what_it_said_and_where() {
        use super::panic_reason;
        assert_eq!(
            panic_reason(
                Some("a font no parser accepts"),
                Some((r"D:\a\app\vendor\epaint-0.36.2\src\text\fonts.rs", 7)),
            ),
            "a font no parser accepts (epaint-0.36.2/src/text/fonts.rs:7)"
        );
        assert_eq!(
            panic_reason(Some("no"), Some((r"src\app.rs", 12))),
            "no (src/app.rs:12)"
        );
        assert_eq!(
            panic_reason(None, Some(("src/app.rs", 12))),
            "panic (src/app.rs:12)"
        );
        assert_eq!(panic_reason(Some("no"), None), "no");
    }

    /// `BUG-39`: the file Windows starts the application with is taken by its
    /// extension the way Windows chose the application by it: whatever the case.
    #[test]
    fn a_double_clicked_exchange_file_is_taken_in_any_case() {
        for path in ["note.agasec", r"C:\Mail\NOTE.AGASEC", "Note.AgaSec"] {
            assert_eq!(super::exchange_file(path.into()), Some(path.into()));
        }
        for other in [
            "",
            "agasec",
            "note.agasec.txt",
            "vault.agamemlock",
            "--help",
        ] {
            assert_eq!(super::exchange_file(other.into()), None, "{other:?}");
        }
    }

    /// `BUG-29`: a start with no memory left says so, and never that the copy is
    /// broken and has to be reinstalled — which, for a Store application, is how
    /// a vault is deleted. Everything else is what it was: a build that gives a
    /// wrong answer is refused, whatever else is on the list.
    #[test]
    fn a_shortage_of_memory_is_not_reported_as_broken_cryptography() {
        use super::{judge, Gate, ARGON2ID};
        use crate::crypto::kdf::{KdfParams, KnownAnswers};

        fn never() -> KnownAnswers {
            panic!("asked again with nothing left to learn")
        }

        assert_eq!(judge(&[], never), Gate::Sound);
        assert_eq!(judge(&[ARGON2ID, "Ed25519"], never), Gate::Broken);
        assert_eq!(judge(&["Ed25519"], never), Gate::Broken);
        assert_eq!(
            judge(&[ARGON2ID], || KnownAnswers::Mismatched),
            Gate::Broken
        );
        assert_eq!(judge(&[ARGON2ID], || KnownAnswers::Matched), Gate::Sound);

        let mib = KdfParams::DEFAULT.memory_mib();
        let sentence = format!(
            "Not enough memory to unlock. AgamemLock needs about {mib} MiB free to derive the \
             vault key. Close some applications and try again."
        );
        assert_eq!(
            judge(&[ARGON2ID], || KnownAnswers::NotEnoughMemory(
                sentence.clone()
            )),
            Gate::NotEnoughMemory(sentence.clone())
        );
        // The row it is told apart by is the row that runs the derivation.
        assert_eq!(super::SELF_TEST_PRIMITIVES[0].0, ARGON2ID);

        // The box is in the interface language, and none of the six sends the
        // reader to the Store.
        for lang in crate::i18n::Lang::ALL {
            crate::i18n::set(lang);
            let shown = crate::i18n::core_message(&sentence);
            assert!(
                shown.contains("AgamemLock") && shown.contains(&mib.to_string()),
                "{}: {shown:?}",
                lang.code()
            );
            assert!(!shown.contains("Microsoft Store"), "{}", lang.code());
            assert_eq!(
                shown == sentence,
                lang == crate::i18n::Lang::En,
                "{}: the sentence is not translated",
                lang.code()
            );
        }
        crate::i18n::set(crate::i18n::Lang::En);
    }

    /// `BUG-21`: a window that cannot be created is reported in a message box
    /// before `main` returns the error, with the reason in it.
    #[test]
    fn a_window_that_cannot_open_is_reported() {
        let source = include_str!("main.rs").replace("\r\n", "\n");
        let after = source
            .split_once("let outcome = eframe::run_native(")
            .map(|(_, rest)| rest)
            .expect("main keeps what run_native returns");
        let shown = after
            .find("i18n::t().window_failed")
            .expect("a failed window shows no message box");
        let returned = after.find("\n    outcome\n}").expect("main returns it");
        assert!(shown < returned);
        for lang in crate::i18n::Lang::ALL {
            let text = lang.catalogue().window_failed;
            assert!(text.contains("AgamemLock") && text.contains("{error}"));
        }
    }

    /// `P-08` — **the composition of the startup gate, held as a value.**
    ///
    /// Each of the six primitives has its own Known-Answer Test against its own
    /// fixed vector, in its own module: `crypto::kdf` holds Argon2id, HMAC-SHA256
    /// and HKDF-SHA256, `crypto::cipher` XChaCha20-Poly1305, `crypto::ecdh`
    /// X25519 and `crypto::identity` Ed25519. Those pin that each primitive still
    /// produces the bytes the vault format was built on. **None of them pins that
    /// the gate still runs all six**, and that is the gap this test closes: with
    /// the set written out inside [`super::verify_crypto_or_exit`]'s body,
    /// deleting its Ed25519 row left every one of those vectors green and the
    /// gate covering five — which is `M-05`, a gate covering two of six, with no
    /// test able to see it.
    ///
    /// It reads [`super::SELF_TEST_PRIMITIVES`] as a **value**, which is the
    /// whole point: a scanner over this file's source text would pin the
    /// formatting of an array literal, and the first edit to re-wrap it would
    /// either break the scan or pass while the set shrank.
    ///
    /// **The order is part of the assertion.** Not because the gate's result
    /// depends on it — every self-test runs, and the set is checked as a whole —
    /// but because the order is what the failure message prints, and `assert_eq!`
    /// on the whole list names the row that moved or went for free.
    ///
    /// What this does **not** check is that each name sits beside the function it
    /// names; nothing here can read a pairing. What it checks is that six named
    /// primitives are in the gate, which is exactly what deleting one takes away.
    #[test]
    fn the_startup_gate_still_checks_all_six_primitives() {
        let names: Vec<&str> = super::SELF_TEST_PRIMITIVES
            .iter()
            .map(|(name, _)| *name)
            .collect();

        assert_eq!(
            names,
            [
                "Argon2id key derivation (crypto::kdf)",
                "XChaCha20-Poly1305 encryption (crypto::cipher)",
                "HMAC-SHA256, RFC 4231 (crypto::kdf)",
                "HKDF-SHA256, RFC 5869 (crypto::kdf)",
                "X25519, RFC 7748 (crypto::ecdh)",
                "Ed25519, RFC 8032 (crypto::identity)",
            ],
            "the startup cryptographic gate no longer checks the six primitives \
             a vault's secrets are built out of. A primitive removed from \
             `SELF_TEST_PRIMITIVES` is one a dependency update can silently \
             change the output of: the new build would encrypt, decrypt, sign \
             and verify its own data perfectly while being unable to open a \
             single vault written by the old one, and every Known-Answer Test \
             in `crypto::` would still be green, because each of those checks \
             one primitive and none of them checks the set. If a primitive is \
             genuinely no longer used, it comes out of `crypto::` and out of \
             this list in the same commit, with the reason."
        );
    }

    /// The surface this window is presented through is the three-buffer,
    /// vsynced one — not the two-buffer chain `eframe::NativeOptions::default()`
    /// asks for. See [`wgpu_options`].
    ///
    /// Updated intentionally in pre-release pass A: the present mode is now
    /// named (`Fifo`) instead of `SurfaceConfig::HIGH_THROUGHPUT`'s
    /// `AutoVsync`, which wgpu resolves to `Fifo` anyway — the renderer is
    /// pinned field by field, so nothing about it is left to resolve.
    #[test]
    fn the_surface_is_configured_for_throughput_not_minimum_latency() {
        let options = super::wgpu_options();

        assert_eq!(options.surface.desired_maximum_frame_latency, Some(2));
        // Still vsynced: the point is the length of the chain, not tearing.
        assert_eq!(
            options.surface.present_mode,
            eframe::wgpu::PresentMode::Fifo
        );
        assert_eq!(
            options.surface.desired_maximum_frame_latency,
            eframe::SurfaceConfig::HIGH_THROUGHPUT.desired_maximum_frame_latency
        );
    }

    /// …and the override is load-bearing: eframe's own default is the shorter
    /// chain. If an upgrade ever changes that, this fails and the surface half
    /// of [`wgpu_options`] can be reconsidered.
    #[test]
    fn the_eframe_default_is_the_two_buffer_chain_this_replaces() {
        let stock = eframe::NativeOptions::default();

        assert_eq!(
            stock.wgpu_options.surface,
            eframe::SurfaceConfig::LOW_LATENCY
        );
        assert_eq!(
            stock.wgpu_options.surface.desired_maximum_frame_latency,
            Some(1)
        );
    }

    /// The renderer is Direct3D 12 and nothing else, on the adapter Windows
    /// drives the display with, configured without reading the environment.
    /// See [`wgpu_options`], "WHY IT IS PINNED".
    #[test]
    fn the_renderer_is_pinned_to_direct3d_12_on_the_display_adapter() {
        use eframe::egui_wgpu::WgpuSetup;
        use eframe::wgpu;

        let WgpuSetup::CreateNew(setup) = super::wgpu_options().wgpu_setup else {
            panic!("the renderer creates its own instance");
        };
        let desc = &setup.instance_descriptor;
        assert_eq!(desc.backends, wgpu::Backends::DX12, "no Vulkan, no GL");
        assert_eq!(setup.power_preference, wgpu::PowerPreference::None);
        assert!(setup.native_adapter_selector.is_none());

        let dx12 = &desc.backend_options.dx12;
        assert!(matches!(dx12.shader_compiler, wgpu::Dx12Compiler::Fxc));
        assert_eq!(
            dx12.presentation_system,
            wgpu::Dx12SwapchainKind::DxgiFromHwnd
        );
        assert!(matches!(
            dx12.latency_waitable_object,
            wgpu::Dx12UseFrameLatencyWaitableObject::Wait
        ));
        assert!(dx12.agility_sdk.is_none());
        assert!(dx12.force_shader_model.get().is_none());

        // The shipped flags carry no validation layer.
        assert!(
            !super::instance_flags().contains(wgpu::InstanceFlags::VALIDATION)
                || (cfg!(debug_assertions) && !cfg!(feature = "frame-trace"))
        );
    }

    /// The device does without what `wgpu` sets aside for a scene, and is the one
    /// egui-wgpu asks for in everything else. See [`super::small_device`].
    #[test]
    fn the_device_is_made_for_a_window_not_for_a_scene() {
        use eframe::wgpu::{DeviceDescriptor, Limits, MemoryHints};

        let stock = DeviceDescriptor {
            label: Some("egui wgpu device"),
            required_limits: Limits {
                max_texture_dimension_2d: 8192,
                ..Limits::default()
            },
            ..DeviceDescriptor::default()
        };
        // If an upgrade ever lowers either default, this fails and the override can
        // be reconsidered.
        assert_eq!(stock.required_limits.max_non_sampler_bindings, 1_000_000);
        assert!(matches!(stock.memory_hints, MemoryHints::Performance));

        let small = super::small_device(stock.clone());
        assert!(matches!(small.memory_hints, MemoryHints::MemoryUsage));
        assert_eq!(small.label, stock.label);
        assert_eq!(small.required_features, stock.required_features);
        assert_eq!(
            small.required_limits,
            Limits {
                max_non_sampler_bindings: super::BINDINGS,
                ..stock.required_limits
            }
        );
    }

    /// …and it is pinned because eframe's default is not it: Vulkan comes
    /// first among the backends it asks for and the discrete GPU first among
    /// adapters. If an upgrade ever makes the default Direct3D 12 on the
    /// display adapter, this fails and the pin can be reconsidered.
    #[test]
    fn the_eframe_default_would_pick_vulkan_on_the_discrete_gpu() {
        use eframe::egui_wgpu::{WgpuSetup, WgpuSetupCreateNew};
        use eframe::wgpu;

        // `without_display_handle` is what `WgpuConfiguration::default()` uses;
        // compare its fixed parts only (both read the environment).
        let WgpuSetup::CreateNew(stock) = eframe::WgpuConfiguration::default().wgpu_setup else {
            panic!("eframe's default creates its own instance");
        };
        let fresh = WgpuSetupCreateNew::without_display_handle();
        assert_eq!(
            stock.instance_descriptor.backends,
            fresh.instance_descriptor.backends
        );
        if std::env::var_os("WGPU_BACKEND").is_none() {
            assert!(stock
                .instance_descriptor
                .backends
                .contains(wgpu::Backends::VULKAN | wgpu::Backends::DX12));
        }
        if std::env::var_os("WGPU_POWER_PREF").is_none() {
            assert_eq!(
                stock.power_preference,
                wgpu::PowerPreference::HighPerformance
            );
        }
    }
}

// Test-only. The adversarial stress harness — crash consistency, job races,
// hostile filesystems, counter damage and the allocation probe the decoder
// properties measure with. Each surface's own module documentation says what it
// covers. Like `docs` and `release`, it compiles no production code.
//
// Declared last, after every production item, on purpose: nothing above moves
// by a line, so the panic locations compiled into a release binary are
// unchanged and the release build can be compared byte for byte with the one
// before this harness existed.
#[cfg(test)]
mod stress;
