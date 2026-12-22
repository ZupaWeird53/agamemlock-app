//! S3 of stress run 02 — the lock state machine under real threads, and a
//! second real process.
//!
//! The first run's F-01 tests drive the job system with a test channel on one
//! thread. These use real workers doing real derivations, and say for each
//! interleaving whether it was **forced** — the order proven to have happened —
//! or only **attempted**.

use std::path::Path;
use std::time::{Duration, Instant};

use super::recovery::{click_open_vault, lock_frame, pass_str};
use super::{fixtures, scratch, snapshot, PASS};
use crate::jobs::{Job, Kind, Outcome, Pending};
use crate::vault::recovery::recover_interrupted_save_in;
use crate::vault::storage::{decode_for_stress, read_vault_bytes, VAULT_FILE, VAULT_TMP};

const OTHER: &str = "Other-Stress-Passw0rd!";

fn unlocked(label: &str) -> (egui::Context, crate::app::App, std::path::PathBuf) {
    let dir = crate::platform::redirect_vault_dir(label);
    std::fs::write(dir.join(VAULT_FILE), &fixtures().a).unwrap();
    let ctx = crate::app::test_context();
    let mut app = crate::app::App::with_context(&ctx, None);
    click_open_vault(&ctx, &mut app, pass_str());
    assert_eq!(
        app.screen,
        crate::app::AppScreen::Main,
        "{}",
        app.lock_error
    );
    (ctx, app, dir)
}

fn ctrl_l() -> egui::Event {
    egui::Event::Key {
        key: egui::Key::L,
        physical_key: Some(egui::Key::L),
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::CTRL,
    }
}

fn painted(ctx: &egui::Context, app: &mut crate::app::App, events: Vec<egui::Event>) -> String {
    lock_frame(ctx, app, events)
        .into_iter()
        .map(|(t, _)| t)
        .collect::<Vec<_>>()
        .join(" | ")
}

/// Spawns the real password change the dialog spawns: the file lock released
/// first, as `apply_password_change` does, then the job.
fn spawn_real_change(ctx: &egui::Context, app: &mut crate::app::App) {
    let _ = app.take_vault_file_lock();
    app.pending = Some(crate::jobs::spawn(
        ctx,
        Job::ChangePassword {
            current: zeroize::Zeroizing::new(pass_str().to_string()),
            new: zeroize::Zeroizing::new(OTHER.to_string()),
            vault_bytes: read_vault_bytes().unwrap(),
        },
        None,
    ));
}

/// **Forced.** Lock pressed (a real Ctrl+L through the real frame) while a real
/// password change is mid-derivation on a real worker. What proves the order:
/// at the moment of the press the vault file on disk is still the unchanged
/// fixture, byte for byte — the worker writes only after its derivations — and
/// the job slot is still occupied.
#[test]
fn lock_pressed_mid_derivation_on_a_real_worker() {
    let (ctx, mut app, dir) = unlocked("s3_real_change");
    spawn_real_change(&ctx, &mut app);

    let _ = painted(&ctx, &mut app, vec![ctrl_l()]);
    let at_press = std::fs::read(dir.join(VAULT_FILE)).unwrap();
    assert_eq!(
        at_press,
        fixtures().a,
        "the worker had already written: not forced"
    );
    assert!(app.pending.is_some());
    assert_eq!(app.screen, crate::app::AppScreen::Locking);
    let frame = painted(&ctx, &mut app, Vec::new());
    assert!(!frame.contains("Fixture A"), "{frame}");

    app.settle_pending_job(&ctx);
    assert_eq!(app.screen, crate::app::AppScreen::Lock);
    assert!(app.vault.is_none() && app.session_key.is_none());
    assert_eq!(app.lock_notice, "Password changed.");
    let on_disk = std::fs::read(dir.join(VAULT_FILE)).unwrap();
    assert!(decode_for_stress(OTHER.as_bytes(), &on_disk).is_ok());
    assert!(decode_for_stress(PASS, &on_disk).is_err());
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// **Forced.** A real worker thread that panics while holding the job's sender
/// — a real panic, unwinding a real thread, not a dropped sender on the test's
/// own thread. `jobs::run` itself cannot be made to panic without a hook, so
/// the thread is the test's; what the UI sees is the same disconnect.
#[test]
fn a_worker_that_panics_mid_job_still_reaches_the_teardown() {
    let (ctx, mut app, dir) = unlocked("s3_worker_panic");
    let (tx, rx) = std::sync::mpsc::channel::<Outcome>();
    let (go, wait) = std::sync::mpsc::channel::<()>();
    let worker = std::thread::spawn(move || {
        let _sender = tx;
        wait.recv().unwrap();
        panic!("the worker died mid-job");
    });
    app.pending = Some(Pending::for_test(Kind::ChangePassword, rx));
    let _ = painted(&ctx, &mut app, vec![ctrl_l()]);
    assert_eq!(app.screen, crate::app::AppScreen::Locking);
    go.send(()).unwrap();
    assert!(
        worker.join().is_err(),
        "the worker must really have panicked"
    );
    app.settle_pending_job(&ctx);
    assert_eq!(app.screen, crate::app::AppScreen::Lock);
    assert!(app.vault.is_none());
    assert!(
        app.lock_error.contains(crate::i18n::t().job_lost),
        "{}",
        app.lock_error
    );
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// **Forced, on one thread.** The auto-lock countdown expiring in the same frame
/// as a Lock press, with a job out: the countdown defers (a job is out), the
/// press takes the vault off the screen, and when the job lands exactly one
/// teardown runs.
#[test]
fn auto_lock_and_a_press_in_the_same_frame_tear_down_once() {
    let (ctx, mut app, dir) = unlocked("s3_autolock_and_press");
    let (tx, rx) = std::sync::mpsc::channel::<Outcome>();
    app.pending = Some(Pending::for_test(Kind::Backup, rx));
    app.autolock = crate::security::autolock::AutoLockTimer::expired_for_test();
    let _ = painted(&ctx, &mut app, vec![ctrl_l()]);
    assert!(
        !app.lock_if_countdown_elapsed(),
        "the countdown must defer to the job"
    );
    assert_eq!(app.screen, crate::app::AppScreen::Locking);
    tx.send(Outcome::Backup(Ok(()))).unwrap();
    let _ = painted(&ctx, &mut app, Vec::new());
    assert_eq!(app.screen, crate::app::AppScreen::Lock);
    assert!(app.lock_error.is_empty(), "{}", app.lock_error);
    // `logic` asks the countdown only on the main screen with a vault open, so
    // no second teardown can follow.
    assert!(app.vault.is_none());
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// **Held.** A second Lock during a deferred one: while the Locking screen is up
/// the main window is not run, so neither Ctrl+L nor any other shortcut reaches
/// `request_lock` a second time.
#[test]
fn nothing_reaches_a_second_lock_request_during_a_deferred_one() {
    let (ctx, mut app, dir) = unlocked("s3_second_request");
    let (tx, rx) = std::sync::mpsc::channel::<Outcome>();
    app.pending = Some(Pending::for_test(Kind::Backup, rx));
    let _ = painted(&ctx, &mut app, vec![ctrl_l()]);
    assert!(app.lock_saves_edits);
    for _ in 0..3 {
        let _ = painted(&ctx, &mut app, vec![ctrl_l()]);
        assert_eq!(app.screen, crate::app::AppScreen::Locking);
        assert!(app.lock_saves_edits, "a later request changed the first");
    }
    drop(tx);
    app.settle_pending_job(&ctx);
    assert_eq!(app.screen, crate::app::AppScreen::Lock);
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

// ── Who calls which lock ─────────────────────────────────────────────────────

fn production_lines(source: &str) -> Vec<&str> {
    // Up to the first test **module**: a `#[cfg(test)]` at column 0 followed,
    // past any further attributes, by `mod`. A `#[cfg(test)]` on a single item
    // above production code — `wipe.rs` has one — must not end the scan there.
    let lines: Vec<&str> = source.lines().collect();
    for (i, line) in lines.iter().enumerate() {
        if *line != "#[cfg(test)]" {
            continue;
        }
        let next = lines[i + 1..].iter().find(|l| !l.starts_with("#["));
        if next.is_some_and(|l| l.starts_with("mod ")) {
            return lines[..i].to_vec();
        }
    }
    panic!("no #[cfg(test)] module at column 0")
}

fn enclosing_fn(lines: &[&str], at: usize) -> String {
    for line in lines[..=at].iter().rev() {
        let t = line.trim_start();
        let t = t
            .strip_prefix("pub(crate) ")
            .or_else(|| t.strip_prefix("pub "))
            .unwrap_or(t);
        if let Some(rest) = t.strip_prefix("fn ") {
            return rest.split(['(', '<']).next().unwrap_or("").to_string();
        }
    }
    String::new()
}

/// Every production call of `App::lock` — the immediate teardown — and of
/// `App::request_lock` — the Lock a person asks for, which waits for a job.
fn lock_call_sites() -> (Vec<String>, Vec<String>) {
    let mut lock = Vec::new();
    let mut request = Vec::new();
    for (name, source) in [
        ("app.rs", include_str!("../app.rs")),
        ("ui/main_window.rs", include_str!("../ui/main_window.rs")),
        ("ui/lock_screen.rs", include_str!("../ui/lock_screen.rs")),
        (
            "ui/identity_dialog.rs",
            include_str!("../ui/identity_dialog.rs"),
        ),
        ("ui/dialogs.rs", include_str!("../ui/dialogs.rs")),
        ("security/wipe.rs", include_str!("../security/wipe.rs")),
    ] {
        let lines = production_lines(source);
        for (i, line) in lines.iter().enumerate() {
            let code = line.split("//").next().unwrap_or("");
            let site = || format!("{name}::{}", enclosing_fn(&lines, i));
            if code.contains("app.lock()") || code.contains("self.lock()") {
                lock.push(site());
            }
            if code.contains(".request_lock(") {
                request.push(site());
            }
        }
    }
    lock.sort();
    request.sort();
    (lock, request)
}

/// Each lock entry point is called only where it belongs, and a new caller of
/// either fails this test until someone decides which one it should use.
///
/// * `App::lock` tears down **now**. It is right where no job can be out
///   (`request_lock`'s own no-job branch, the deferred completion, the auto-lock
///   after its own job check, `cmd_lock_with_save` after its), and where the job
///   has already been collected (`finish_restore_vault`, an outcome handler).
/// * **Two callers can tear down with a job still running, and both are
///   deliberate.** The second is `M-10`'s bound, and it is the narrow one: the
///   auto-lock abandons a job whose `jobs::Kind::writes` is `false` once the
///   countdown is `MAX_LOCK_DEFERRAL` past its deadline. Two of the ten kinds
///   answer `false`, the gate is asserted below, and a job that writes defers
///   the lock for as long as it takes — which is the rule, not a gap.
/// * **The panic wipe is the other, and the older.** This list used to justify
///   it as "the panic wipe, which exits". That was not a reason and it was not true
///   enough: exiting does not stop a write that lands *before* the exit, and a
///   password change or a restore still deriving on its worker wrote a complete
///   vault into the window between the files being destroyed and `exit(0)` —
///   a vault that opened under the password the user had just chosen (G-01 in
///   `STRESS_REPORT_02.md`, removed in #222). The entry point was never the
///   error. Waiting is:
///   the wipe is the duress feature, and `request_lock` would hold it behind an
///   Argon2id derivation before it destroyed anything, which is worse than what
///   it would fix. So the wipe keeps the immediate teardown and the *write*
///   gives way instead — `storage::begin_vault_destruction`, armed before
///   anything is destroyed, refuses every path that could create vault content
///   in that directory and makes one already inside a filesystem call undo
///   itself, and the wipe sweeps the directory once more after the key
///   deletions. See `security::wipe::execute_vault_wipe`.
/// * `App::request_lock` is the Lock a person asks for: the Lock item and
///   Ctrl+L through `cmd_lock_with_save`, "Lock anyway" after a failed save, and
///   — since `M-16` — a Windows session lock, which is the one trigger that
///   uses **both** entry points. With no job out it tears down immediately like
///   the countdown; with one out it goes through `request_lock`, because
///   somebody has pressed `Win+L` and walked away and the vault must leave the
///   screen at once rather than waiting with it on display. Its own
///   `pending.is_some()` check is what chooses, and it is checked below with
///   the others.
/// * `App::close_if_session_ending` (`BUG-27`) uses both as well, one after the
///   other: Windows is waiting for an answer, so with a job out it asks for the
///   deferred lock and waits for the job itself. It tears down only once none is
///   left, and leaves a job that outlasts the wait alone.
///
/// And, read off each body: every caller that could run with a job out checks
/// for one before tearing down.
#[test]
fn every_lock_call_site_uses_the_right_entry_point() {
    let (lock, request) = lock_call_sites();
    assert_eq!(
        lock,
        [
            "app.rs::close_if_session_ending",
            "app.rs::complete_deferred_lock",
            "app.rs::lock_if_countdown_elapsed",
            "app.rs::lock_if_session_locked",
            "app.rs::request_lock",
            "security/wipe.rs::execute_vault_wipe",
            "ui/main_window.rs::cmd_lock_with_save",
            "ui/main_window.rs::finish_restore_vault",
        ],
        "a new caller of the immediate teardown"
    );
    assert_eq!(
        request,
        [
            "app.rs::close_if_session_ending",
            "app.rs::lock_if_session_locked",
            "ui/main_window.rs::cmd_lock_with_save",
            "ui/main_window.rs::render_dialogs",
        ],
        "a new caller of the deferred lock"
    );

    let body_of = |source: &'static str, func: &str| -> String {
        let lines = production_lines(source);
        let start = lines
            .iter()
            .position(|l| l.contains(&format!("fn {func}(")))
            .unwrap_or_else(|| panic!("{func} not found"));
        let indent = lines[start].len() - lines[start].trim_start().len();
        let close = format!("{}}}", " ".repeat(indent));
        let len = lines[start + 1..].iter().position(|l| *l == close).unwrap();
        lines[start..=start + 1 + len].join("\n")
    };
    let app = include_str!("../app.rs");
    let main = include_str!("../ui/main_window.rs");
    for (source, func, check, teardown) in [
        (app, "request_lock", "pending.is_none()", "self.lock()"),
        (
            app,
            "complete_deferred_lock",
            "pending.is_some()",
            "self.lock()",
        ),
        // `M-10`: the countdown's check is `self.busy()` rather than
        // `pending.is_some()`, because it needs the *kind* as well as the
        // presence — see the `writes()` assertions below.
        (
            app,
            "lock_if_countdown_elapsed",
            "self.busy()",
            "self.lock()",
        ),
        (
            app,
            "lock_if_session_locked",
            "pending.is_some()",
            "self.lock()",
        ),
        // The check that counts is the one after the wait, not the one that asks
        // for the deferred lock before it.
        (
            app,
            "close_if_session_ending",
            "if self.pending.is_some() {\n            return true;",
            "self.lock()",
        ),
        (
            main,
            "cmd_lock_with_save",
            "pending.is_some()",
            "app.lock()",
        ),
    ] {
        let body = body_of(source, func);
        let c = body
            .find(check)
            .unwrap_or_else(|| panic!("{func}: no {check}"));
        let t = body
            .find(teardown)
            .unwrap_or_else(|| panic!("{func}: no {teardown}"));
        assert!(c < t, "{func} tears down before it checks for a job");
    }
    // `finish_restore_vault` runs only as the RestoreVault outcome handler, by
    // which time `poll_pending_job` has taken the job out of the slot.
    let callers: Vec<_> = production_lines(app)
        .into_iter()
        .chain(production_lines(main))
        .filter(|l| l.contains("finish_restore_vault(") && !l.contains("fn finish_restore_vault"))
        .map(str::trim)
        .collect();
    assert_eq!(callers.len(), 1, "{callers:?}");
    assert!(body_of(app, "poll_pending_job").contains("self.pending.take()"));
}

/// `M-10` — the auto-lock may abandon a live job, and this is what gates it.
///
/// Its own test rather than another paragraph of
/// [`every_lock_call_site_uses_the_right_entry_point`], because it asks a
/// different question: that one is "which entry point does each caller use",
/// this one is "what must be true before the countdown is allowed to tear down
/// over a job at all".
///
/// Read off the body in order: the job's kind is consulted, `jobs::Kind::writes`
/// decides, the bound is the named constant, and only then is there a teardown.
/// A bound applied without the classification, or applied to a job that writes,
/// is the corruption §6.7 and §7.3 forbid — and it would compile and pass every
/// other test in this file.
#[test]
fn the_bounded_deferral_is_gated_on_the_write_classification() {
    let app = include_str!("../app.rs");
    let body_of = |source: &'static str, func: &str| -> String {
        let lines = production_lines(source);
        let start = lines
            .iter()
            .position(|l| l.contains(&format!("fn {func}(")))
            .unwrap_or_else(|| panic!("{func} not found"));
        let indent = lines[start].len() - lines[start].trim_start().len();
        let close = format!("{}}}", " ".repeat(indent));
        let len = lines[start + 1..].iter().position(|l| *l == close).unwrap();
        lines[start..=start + 1 + len].join("\n")
    };

    // Comments stripped first: this function's prose names the constant and the
    // classification several lines before the code does, and a scanner that read
    // the prose would be asserting the order of an explanation.
    let countdown: String = body_of(app, "lock_if_countdown_elapsed")
        .lines()
        .map(|line| line.split("//").next().unwrap_or(""))
        .collect::<Vec<_>>()
        .join("\n");

    let writes = countdown
        .find("kind.writes()")
        .expect("the auto-lock's bound is no longer gated on jobs::Kind::writes");
    let bound = countdown
        .find("MAX_LOCK_DEFERRAL")
        .expect("the auto-lock's deferral bound is no longer the named constant");
    let teardown = countdown.find("self.lock()").expect("no teardown");
    assert!(
        writes < bound,
        "the deferral bound is applied before the write classification is \
         consulted, so a writing job could be interrupted"
    );
    assert!(
        bound < teardown,
        "the auto-lock tears down before it has measured the deferral"
    );

    // …and the classification itself is still an exhaustive,
    // one-answer-per-variant match rather than anything that could answer for a
    // variant nobody has looked at.
    // `jobs::tests::the_write_classification_cannot_answer_for_a_variant_nobody_looked_at`
    // is the full pin; this is the half that belongs beside the lock machine.
    assert!(
        include_str!("../jobs.rs").contains("pub fn writes(self) -> bool {"),
        "jobs::Kind::writes is gone, and with it the only thing that keeps a \
         bounded deferral away from an operation that writes"
    );

    // The lock a person asks for is deliberately **not** bounded: the vault
    // leaves the screen on the frame they press it, so what waits is a teardown
    // nobody is looking at. Nothing in `request_lock` may consult either.
    let requested = body_of(app, "request_lock");
    for needle in ["writes()", "MAX_LOCK_DEFERRAL", "overdue_by"] {
        assert!(
            !requested.contains(needle),
            "`request_lock` consults {needle}: the bound belongs to the \
             auto-lock, which is the deferral `M-10` is about"
        );
    }
}

// ── A second real process ────────────────────────────────────────────────────

/// Environment variables a child process of this test binary reads.
const CHILD_ACTION: &str = "AGAMEMLOCK_STRESS_CHILD";
const CHILD_DIR: &str = "AGAMEMLOCK_STRESS_CHILD_DIR";
const CHILD_TEST: &str = "stress::lock_machine::second_process_child";

/// The entry point a second process runs. In an ordinary test run the variable
/// is unset and this returns at once; the parent tests below start this binary
/// again with it set, so the second process is a real, separate process with
/// its own address space, handles and mutexes.
#[test]
fn second_process_child() {
    let Ok(action) = std::env::var(CHILD_ACTION) else {
        return;
    };
    let dir = std::path::PathBuf::from(std::env::var(CHILD_DIR).unwrap());
    match action.as_str() {
        // Recover, as a second instance starting at the same moment would.
        "recover" => {
            let _ = recover_interrupted_save_in(&dir);
        }
        // Read the live path in a tight loop until told to stop, and fail if it
        // is ever missing.
        "watch" => {
            std::fs::write(dir.join("child.ready"), b"watching").unwrap();
            // Bounded like "hold": a parent that failed before saying stop must
            // not leave this spinning on the machine for good.
            let deadline = Instant::now() + Duration::from_mins(2);
            while !dir.join("child.stop").exists() && Instant::now() < deadline {
                assert!(
                    dir.join(VAULT_FILE).exists(),
                    "the live path was empty while another process wrote it"
                );
            }
        }
        // Take this process's own vault file lock and single-instance mutex,
        // and hold them until told to stop.
        "hold" => {
            crate::platform::adopt_vault_dir_override(Some(dir.clone()));
            let lock = crate::vault::storage::acquire_vault_file_lock();
            #[cfg(target_os = "windows")]
            let mutex = if std::env::var("AGAMEMLOCK_STRESS_CHILD_MUTEX").is_ok() {
                // `into_guard` discards *why* there is no guard, which is right
                // here and wrong in `main()`: this child reports one bit, and
                // `child.ready` saying `mutex=false` is read by the parent as
                // "the child does not hold it" either way.
                crate::security::single_instance::acquire().into_guard()
            } else {
                None
            };
            // The single-instance mutex exists on Windows only.
            #[cfg(not(target_os = "windows"))]
            let mutex: Option<()> = None;
            std::fs::write(
                dir.join("child.ready"),
                format!("lock={} mutex={}", lock.is_some(), mutex.is_some()),
            )
            .unwrap();
            let deadline = Instant::now() + Duration::from_mins(2);
            while !dir.join("child.stop").exists() && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(10));
            }
            drop(lock);
            #[cfg(target_os = "windows")]
            drop(mutex);
        }
        other => panic!("unknown child action {other}"),
    }
}

fn is_bak(name: &str) -> bool {
    Path::new(name)
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("bak"))
}

fn spawn_child(action: &str, dir: &Path, mutex: bool) -> std::process::Child {
    let mut cmd = std::process::Command::new(std::env::current_exe().unwrap());
    cmd.args([CHILD_TEST, "--exact", "--nocapture", "--test-threads=1"])
        .env(CHILD_ACTION, action)
        .env(CHILD_DIR, dir)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    if mutex {
        cmd.env("AGAMEMLOCK_STRESS_CHILD_MUTEX", "1");
    }
    cmd.spawn().expect("the test binary can start itself")
}

/// What the child wrote to `path`, once it has. A file is there before its text
/// is, so an empty one is still being written.
fn wait_for(path: &Path) -> String {
    let deadline = Instant::now() + Duration::from_mins(1);
    loop {
        if let Some(s) = std::fs::read_to_string(path).ok().filter(|s| !s.is_empty()) {
            return s;
        }
        assert!(Instant::now() < deadline, "the child never became ready");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// **Attempted, not forced.** Two processes recovering the same interrupted
/// save at the same moment — this one and a real second process, started
/// together. Repeated; the scheduler decides the interleaving each time, and
/// which one ran first is not controlled.
///
/// What must hold whatever the order, and is asserted: the complete copy ends
/// at the live path, no temp file is left, the damaged file is kept at least
/// once, and every `vault-unreadable-*.bak` holds either the damaged file or
/// the recovered vault — nothing is lost.
///
/// **And, since G-09 was fixed, the invariant that pins it here too: no
/// `vault-unreadable-*.bak` opens with the password.** Whatever the
/// interleaving, what a recovery keeps aside is the file it diagnosed as
/// unreadable, so a vault this password opens cannot end up under that name.
/// The count below is what the report recorded (0/12 on its final runs) and it
/// stays a count, because the order is not forced here and a count of zero
/// proves nothing on its own; the assertion in the loop is what proves it, and
/// `a_recovery_copies_the_file_that_replaced_the_one_it_diagnosed` is where the
/// order is forced.
#[test]
fn two_processes_recovering_one_interrupted_save() {
    const ROUNDS: usize = 12;
    let mut recovered_vault_kept_as_unreadable = 0;
    for round in 0..ROUNDS {
        let dir = scratch(&format!("s3_two_process_recovery_{round}"));
        let zeros = vec![0u8; fixtures().a.len()];
        std::fs::write(dir.join(VAULT_FILE), &zeros).unwrap();
        std::fs::write(dir.join(VAULT_TMP), &fixtures().b).unwrap();

        let mut child = spawn_child("recover", &dir, false);
        let _ = recover_interrupted_save_in(&dir);
        assert!(
            child.wait().unwrap().success(),
            "round {round}: the child failed"
        );

        let after = snapshot(&dir);
        assert_eq!(after.get(VAULT_FILE), Some(&fixtures().b), "round {round}");
        assert!(!after.contains_key(VAULT_TMP), "round {round}");
        let baks: Vec<_> = after.keys().filter(|k| is_bak(k)).collect();
        assert!(
            baks.iter().any(|b| after[*b] == zeros),
            "round {round}: the damaged file was not kept"
        );
        for bak in &baks {
            assert!(
                after[*bak] == zeros || after[*bak] == fixtures().b,
                "round {round}: {bak} holds something else"
            );
            // G-09: the file a recovery keeps aside is the one it found
            // unreadable. A copy under this name never opens with the password,
            // however the two processes were ordered.
            assert!(
                decode_for_stress(PASS, &after[*bak]).is_err(),
                "round {round}: {bak} holds a vault that opens with the password"
            );
            if after[*bak] == fixtures().b {
                recovered_vault_kept_as_unreadable += 1;
            }
        }
        assert_eq!(
            after.len(),
            1 + baks.len(),
            "round {round}: {:?}",
            after.keys()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
    eprintln!(
        "[stress] two-process recovery: the recovered vault was kept as an \
         'unreadable' copy in {recovered_vault_kept_as_unreadable}/{ROUNDS} rounds"
    );
}

/// G-09 (LOCAL) — **fixed**. **Forced** (Unix). The interleaving the test above
/// can only hope for, made deterministic without a hook: the live path is a named
/// pipe, so a recovery that reads it blocks mid-diagnosis until the pipe is
/// written.
///
/// 1. A second recovery (a real thread, running the real function) confirms the
///    temp file is complete and blocks reading the live path.
/// 2. Meanwhile the other instance promotes: the temp file is renamed over the
///    live path.
/// 3. The pipe is released with zeros: the blocked recovery reads "unreadable"
///    and copies **the file it diagnosed** — those zeros — to
///    `vault-unreadable-*.bak`, and then fails its own rename, because the temp
///    file it meant to move is the one the other instance already moved.
///
/// What it guarantees now: the copy holds the diagnosed file and never the vault
/// that replaced it, so the name `vault-unreadable-*.bak` does not come to hold a
/// complete, decryptable vault. Recovery opens the live path once and copies from
/// that handle; it used to read the path, then open it again for the copy, with
/// nothing read in between.
///
/// **The directory afterwards**, asserted in full: the promotion stands at the
/// live path, exactly one `vault-unreadable-*.bak` is there and it holds the
/// zeros, no temp file is left, and nothing else was created. The blocked
/// recovery reports nothing recovered — its own rename could not succeed — and
/// what it did do is keep the file it was looking at. Fixture and name kept from
/// the pin this replaces.
#[cfg(unix)]
#[test]
fn a_recovery_copies_the_file_that_replaced_the_one_it_diagnosed() {
    let dir = scratch("s3_recovery_toctou");
    let live = dir.join(VAULT_FILE);
    std::fs::write(dir.join(VAULT_TMP), &fixtures().b).unwrap();
    let made = std::process::Command::new("mkfifo").arg(&live).status();
    assert!(
        made.is_ok_and(|s| s.success()),
        "mkfifo is needed for this test"
    );
    // Held open read-write so the reader's open does not block and its read
    // ends only when this handle is dropped.
    let mut writer = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(&live)
        .unwrap();

    let dir2 = dir.clone();
    let second = std::thread::spawn(move || recover_interrupted_save_in(&dir2));

    // Wait until the second recovery has the pipe open: two descriptors in this
    // process now point at it.
    let fifo_fds = || {
        std::fs::read_dir("/proc/self/fd").map_or(0, |fds| {
            fds.flatten()
                .filter(|fd| std::fs::read_link(fd.path()).is_ok_and(|t| t == live))
                .count()
        })
    };
    let deadline = Instant::now() + Duration::from_secs(30);
    while fifo_fds() < 2 {
        assert!(
            Instant::now() < deadline,
            "the second recovery never opened the live path"
        );
        std::thread::sleep(Duration::from_millis(2));
    }

    // The other instance promotes.
    std::fs::rename(dir.join(VAULT_TMP), &live).unwrap();
    // The blocked read now completes, with a live file of zeros.
    std::io::Write::write_all(&mut writer, &vec![0u8; fixtures().a.len()]).unwrap();
    drop(writer);

    let outcome = second.join().unwrap();
    assert!(outcome.is_none(), "its own rename cannot have succeeded");
    let after = snapshot(&dir);
    assert_eq!(
        after.get(VAULT_FILE),
        Some(&fixtures().b),
        "the promotion stands"
    );
    let baks: Vec<_> = after.keys().filter(|k| is_bak(k)).collect();
    assert_eq!(baks.len(), 1, "{:?}", after.keys());
    assert_eq!(
        after[baks[0]],
        vec![0u8; fixtures().a.len()],
        "G-09: the 'unreadable' copy must hold the file that was diagnosed"
    );
    assert!(
        decode_for_stress(PASS, &after[baks[0]]).is_err(),
        "the copy named unreadable opens with the password"
    );
    // And nothing else: the promoted vault, the one copy, no temp file.
    assert!(!after.contains_key(VAULT_TMP), "{:?}", after.keys());
    assert_eq!(after.len(), 2, "{:?}", after.keys());
    let _ = std::fs::remove_dir_all(&dir);
}

/// **Attempted, not forced.** A second process reads the live path in a tight
/// loop while this one promotes an interrupted save at unlock: the rename is
/// atomic, so the live path is never missing from the other process's view.
#[test]
fn another_process_never_sees_the_live_path_empty_during_a_promotion() {
    let dir = crate::platform::redirect_vault_dir("s3_watch_promotion");
    std::fs::write(dir.join(VAULT_FILE), &fixtures().a).unwrap();
    std::fs::write(dir.join(VAULT_TMP), super::recovery::newer_save_of_a()).unwrap();
    let mut child = spawn_child("watch", &dir, false);
    let _ = wait_for(&dir.join("child.ready"));

    let ctx = crate::app::test_context();
    let mut app = crate::app::App::with_context(&ctx, None);
    click_open_vault(&ctx, &mut app, pass_str());
    assert!(super::recovery::opened_with_note(&app, "Later save"));

    std::fs::write(dir.join("child.stop"), b"").unwrap();
    assert!(
        child.wait().unwrap().success(),
        "the other process saw no live file"
    );
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// Windows: a second real process holding the vault file lock the way a
/// running AgamemLock does. An unlock here is refused before any derivation —
/// its charge cannot be written — and nothing moves.
#[cfg(target_os = "windows")]
#[test]
fn an_unlock_while_another_process_holds_the_vault_file_lock() {
    let dir = crate::platform::redirect_vault_dir("s3_second_process_lock");
    std::fs::write(dir.join(VAULT_FILE), &fixtures().a).unwrap();
    std::fs::write(dir.join(VAULT_TMP), super::recovery::newer_save_of_a()).unwrap();
    let mut child = spawn_child("hold", &dir, false);
    let state = wait_for(&dir.join("child.ready"));
    eprintln!("[stress] second process: {state}");
    assert!(state.contains("lock=true"), "{state}");
    let before = snapshot(&dir);

    let ctx = crate::app::test_context();
    let mut app = crate::app::App::with_context(&ctx, None);
    click_open_vault(&ctx, &mut app, pass_str());
    assert_eq!(app.screen, crate::app::AppScreen::Lock);
    assert_eq!(app.lock_error, crate::security::attempts::ERR_UNCHARGEABLE);
    std::fs::write(dir.join("child.stop"), b"").unwrap();
    assert!(child.wait().unwrap().success());
    let mut after = snapshot(&dir);
    after.remove("child.ready");
    after.remove("child.stop");
    let mut before = before;
    before.remove("child.ready");
    assert_eq!(after, before, "a refused unlock wrote something");
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// Windows, heavy tier because it takes this user's single-instance mutex and
/// must not run beside the gate test that asserts it can take it: a second
/// **process** holding the mutex refuses this one.
///
/// Since D-07 the name is derived from the user's SID in `Global\`, so the
/// collision this test provokes no longer depends on the two processes sharing a
/// logon session — only on their running as the same user, which a child of
/// this process does.
#[cfg(target_os = "windows")]
#[test]
#[ignore = "heavy tier: takes this user's single-instance mutex; run alone by hand with --ignored heavy_"]
fn heavy_a_second_process_holding_the_mutex_refuses_this_one() {
    use crate::security::single_instance::Acquisition;

    let dir = scratch("s3_second_process_mutex");
    let mut child = spawn_child("hold", &dir, true);
    let state = wait_for(&dir.join("child.ready"));
    assert!(state.contains("mutex=true"), "{state}");
    assert!(matches!(
        crate::security::single_instance::acquire(),
        Acquisition::AlreadyRunning
    ));
    std::fs::write(dir.join("child.stop"), b"").unwrap();
    assert!(child.wait().unwrap().success());
    assert!(matches!(
        crate::security::single_instance::acquire(),
        Acquisition::FirstInstance(_)
    ));
    let _ = std::fs::remove_dir_all(&dir);
}
