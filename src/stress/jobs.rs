//! S2 — the job lifecycle: abandoned workers, overlapping writers.
//!
//! # Invariants
//!
//! * An in-flight outcome nobody is waiting for never reaches the application
//!   (`App::lock` drops `Pending`). Since F-01 was fixed
//!   only the panic wipe, which exits, reaches `App::lock` with a job out: the
//!   Lock button goes through `App::request_lock`, which waits for the job.
//! * A password the user changed stays changed — and a save never writes over
//!   a vault the session did not open (`storage::save_vault`).
//!
//! # What is under the attacker's (or the user's) control
//!
//! Only the order of UI events: the **padlock** in the status bar is live
//! whenever a vault is open, regardless of a job in flight;
//! `lock_screen::attempt_unlock` reads the vault bytes **when the password is
//! submitted**. Every state below is reached by calling the production
//! functions those paths call, in an order those paths allow — no hook.

use std::time::{Duration, Instant};

use zeroize::Zeroizing;

use super::{fixtures, PASS};
use crate::jobs::{self, Job, Outcome};
use crate::vault::storage::{self, decode_for_stress, VAULT_FILE};

const NEW: &str = "A-Brand-New-Passw0rd!";

fn pass() -> Zeroizing<String> {
    Zeroizing::new(std::str::from_utf8(PASS).unwrap().to_string())
}

/// F-01 (UI) — **fixed**. A password change abandoned by a hand-made **Lock**
/// could be undone by the very next save, silently.
///
/// Lock was the Security menu's own row when this was found and is the status
/// bar's padlock now. Both run `cmd_lock_with_save`, so the sequence below is
/// the same one; only the control the user presses in step 2 has moved.
///
/// The sequence, each step the production function the UI calls:
///
/// 1. Change Password is submitted; the job starts (`apply_password_change`).
/// 2. The user presses **Lock** while "Changing…" shows. `App::lock`
///    drops the job; the worker keeps deriving.
/// 3. On the lock screen the user types the **old** password — out of habit, or
///    because they believe the change did not finish. `attempt_unlock` reads the
///    vault file now: the worker has not written yet.
/// 4. The abandoned worker writes the vault under the new password.
/// 5. The unlock job finishes on the bytes read in step 3 and succeeds: the
///    session holds the old password's key.
/// 6. Any save — an edit, a new note, auto-lock's own save — goes through
///    `persist_vault` → `save_vault` with that key, and re-encrypts the vault
///    under the **old** password. Nothing tells the user.
///
/// Steps 3 and 4 need the lock-and-unlock to beat two Argon2id derivations
/// (about a second on a four-core desktop, several on ARM64 and low-end
/// machines, which is why they run on a worker thread at all).
///
/// What it guarantees now, on the same sequence driven the same way: step 6 —
/// the save from a session that opened the vault before it was rewritten — is
/// **refused** and writes nothing, so
/// the vault still opens with the new password and not with the old one. That
/// is the save-side half of the fix (`storage::save_vault` compares the file's
/// salt with the session key's). The other half — the Lock button waiting for
/// the job, so steps 2–5 cannot happen through the UI — is pinned in
/// `app::tests`, for a password change and for a restore.
#[test]
fn finding_f01_an_abandoned_password_change_is_undone_by_the_next_save() {
    let dir = crate::platform::redirect_vault_dir("stress_jobs_f01");
    std::fs::write(dir.join(VAULT_FILE), &fixtures().a).unwrap();

    // Step 3 happens before step 4 writes: the unlock's bytes, read on submit.
    let read_at_submit = storage::read_vault_bytes().unwrap();

    // Steps 1, 2 and 4: the abandoned change runs to completion. Its outcome is
    // dropped unread, which is what a failed `send` to a dropped receiver does.
    let outcome = jobs::run(Job::ChangePassword {
        current: pass(),
        new: Zeroizing::new(NEW.to_string()),
        vault_bytes: storage::read_vault_bytes().unwrap(),
    });
    assert!(
        matches!(outcome, Outcome::ChangePassword(Ok(_))),
        "the change itself succeeds"
    );
    drop(outcome);
    let changed = storage::read_vault_bytes().unwrap();
    assert!(
        decode_for_stress(NEW.as_bytes(), &changed).is_ok(),
        "the change reached disk"
    );

    // Step 5: the unlock, on the bytes it read before the write.
    let Outcome::Unlock(Ok(opened)) = jobs::run(Job::Unlock {
        password: pass(),
        vault_bytes: read_at_submit,
        interrupted_save: None,
    }) else {
        panic!("the old password must open the bytes read before the change landed");
    };

    // Step 6: the next save, exactly as `persist_vault` makes it.
    let saved = storage::save_vault(
        &opened.key,
        opened.vault_uuid.expect("a real vault has a UUID"),
        opened.vault_name.as_deref(),
        &opened.payload,
    );

    let after = storage::read_vault_bytes().unwrap();
    // Asserted on the outcome rather than on the message constant, so the pin
    // compiles — and fails — against the code it pins.
    assert!(
        saved.is_err(),
        "F-01: a session that opened the vault before it was rewritten saved over it"
    );
    assert_eq!(after, changed, "the refused save wrote nothing");
    assert!(
        decode_for_stress(PASS, &after).is_err(),
        "F-01: the old password opens the vault again after one save"
    );
    assert!(
        decode_for_stress(NEW.as_bytes(), &after).is_ok(),
        "F-01: the password the user changed to no longer opens it"
    );
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// The half that holds: a job abandoned by `App::lock` — here an unlock that is
/// going to **succeed** — never lands in the application, even when a second
/// job is started and collected while it is still running. Real workers, real
/// derivations, the application's own poll.
#[test]
fn an_abandoned_job_that_succeeds_never_lands_in_the_locked_app() {
    let dir = crate::platform::redirect_vault_dir("stress_jobs_abandoned");
    std::fs::write(dir.join(VAULT_FILE), &fixtures().a).unwrap();
    let ctx = crate::app::test_context();
    let mut app = crate::app::App::with_context(&ctx, None);

    app.pending = Some(jobs::spawn(
        &ctx,
        Job::Unlock {
            password: pass(),
            vault_bytes: fixtures().a.clone(),
            interrupted_save: None,
        },
        None,
    ));
    app.lock();
    assert!(app.pending.is_none());

    // The job the application *is* waiting for: a wrong password.
    app.pending = Some(jobs::spawn(
        &ctx,
        Job::Unlock {
            password: Zeroizing::new("not the password".to_string()),
            vault_bytes: fixtures().a.clone(),
            interrupted_save: None,
        },
        None,
    ));
    let deadline = Instant::now() + Duration::from_mins(5);
    while app.pending.is_some() {
        assert!(Instant::now() < deadline, "the second job never finished");
        app.poll_pending_job(&ctx);
        std::thread::sleep(Duration::from_millis(20));
    }
    // Keep polling for a while longer, well past the abandoned derivation.
    let settle = Instant::now() + Duration::from_secs(3);
    while Instant::now() < settle {
        app.poll_pending_job(&ctx);
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(app.vault.is_none(), "an abandoned unlock opened the vault");
    assert!(app.session_key.is_none());
    assert_eq!(app.screen, crate::app::AppScreen::Lock);
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

// ── F-01, the UI half: Lock waits for the job, with the vault off the screen ──

/// Every string a frame painted, joined.
fn frame(ctx: &egui::Context, app: &mut crate::app::App, events: Vec<egui::Event>) -> String {
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::Vec2::new(599.0, 414.0),
        )),
        events,
        ..Default::default()
    };
    let out = crate::app::settled(ctx.run_ui(input, |ui| app.show_current_screen(ui)));
    out.shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::epaint::Shape::Text(t) => Some(t.galley.text().to_owned()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join(" | ")
}

/// A key press as the platform delivers it: logical and physical key the same.
fn press(key: egui::Key, modifiers: egui::Modifiers) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: Some(key),
        pressed: true,
        repeat: false,
        modifiers,
    }
}

/// An application unlocked on fixture A, in `dir`, through the real unlock job.
fn unlocked_app(ctx: &egui::Context) -> crate::app::App {
    let mut app = crate::app::App::with_context(ctx, None);
    app.pending = Some(jobs::spawn(
        ctx,
        Job::Unlock {
            password: pass(),
            vault_bytes: storage::read_vault_bytes().unwrap(),
            interrupted_save: None,
        },
        None,
    ));
    app.settle_pending_job(ctx);
    assert_eq!(
        app.screen,
        crate::app::AppScreen::Main,
        "{}",
        app.lock_error
    );
    assert!(app.vault.is_some());
    app
}

/// What a frame must not contain once Lock has been pressed: anything from the
/// vault — its name, the note's title, the note's content.
fn assert_shows_nothing_from_the_vault(painted: &str) {
    for secret in ["StressA", "Fixture A", "stress fixture"] {
        assert!(
            !painted.contains(secret),
            "{secret:?} is on screen after Lock: {painted}"
        );
    }
    assert!(
        painted.contains(crate::ui::lock_screen::locking_title()),
        "the screen does not say it is locking: {painted}"
    );
}

/// Presses Ctrl+L through the real UI while `kind` is out, and checks the first
/// frame after it: no vault content, the locking notice, the vault still open
/// underneath and the job still held.
fn press_lock_with_a_job_out(
    ctx: &egui::Context,
    app: &mut crate::app::App,
    kind: jobs::Kind,
) -> std::sync::mpsc::Sender<Outcome> {
    // Before the press the vault is on screen — the check below means something.
    let before = frame(ctx, app, Vec::new());
    assert!(before.contains("Fixture A"), "{before}");

    // What every rewrite's spawn site does first: let go of the vault file lock,
    // or the job's own write is refused on Windows.
    let _ = app.take_vault_file_lock();
    let (tx, rx) = std::sync::mpsc::channel::<Outcome>();
    app.pending = Some(jobs::Pending::for_test(kind, rx));

    // The frame that handles the press stops drawing at the press: the note
    // list and the editor are not painted in it either.
    let pressed = frame(ctx, app, vec![press(egui::Key::L, egui::Modifiers::CTRL)]);
    assert_eq!(app.screen, crate::app::AppScreen::Locking);
    for secret in ["Fixture A", "stress fixture"] {
        assert!(
            !pressed.contains(secret),
            "{secret:?} drawn in the press frame: {pressed}"
        );
    }
    let after = frame(ctx, app, Vec::new());
    assert_shows_nothing_from_the_vault(&after);
    assert!(app.pending.is_some(), "the job must not be let go");
    assert!(
        app.vault.is_some(),
        "the vault is not torn down while the job runs"
    );
    assert!(app.session_key.is_some());
    tx
}

/// A Lock pressed while a password change is rewriting the vault waits for it:
/// the vault leaves the screen at once, stays open underneath, and is torn down
/// when the change lands — completed, and reported on the lock screen. After
/// that, the old password no longer opens the vault and the new one does.
#[test]
fn lock_during_a_password_change_waits_for_it_with_the_vault_off_screen() {
    let dir = crate::platform::redirect_vault_dir("stress_jobs_lock_change");
    std::fs::write(dir.join(VAULT_FILE), &fixtures().a).unwrap();
    let ctx = crate::app::test_context();
    let mut app = unlocked_app(&ctx);

    let tx = press_lock_with_a_job_out(&ctx, &mut app, jobs::Kind::ChangePassword);

    // The worker's real work, on this thread, while the press is waiting.
    let outcome = jobs::run(Job::ChangePassword {
        current: pass(),
        new: Zeroizing::new(NEW.to_string()),
        vault_bytes: storage::read_vault_bytes().unwrap(),
    });
    assert!(matches!(outcome, Outcome::ChangePassword(Ok(_))));
    tx.send(outcome).unwrap();
    let painted = frame(&ctx, &mut app, Vec::new());

    assert_eq!(app.screen, crate::app::AppScreen::Lock);
    assert!(app.vault.is_none() && app.session_key.is_none());
    assert!(app.pending.is_none());
    assert_eq!(app.lock_notice, "Password changed.");
    assert!(!painted.contains("Fixture A"));

    let on_disk = storage::read_vault_bytes().unwrap();
    assert!(
        decode_for_stress(PASS, &on_disk).is_err(),
        "the old password still opens it"
    );
    assert!(
        decode_for_stress(NEW.as_bytes(), &on_disk).is_ok(),
        "the new one does not"
    );
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// The same for a restore — the variant stress run 01 could only argue from
/// the code. The restore's own completion locks and shows its next step, and
/// the deferred lock leaves that report alone.
#[test]
fn lock_during_a_restore_waits_for_it_with_the_vault_off_screen() {
    let dir = crate::platform::redirect_vault_dir("stress_jobs_lock_restore");
    std::fs::write(dir.join(VAULT_FILE), &fixtures().a).unwrap();
    let ctx = crate::app::test_context();
    let mut app = unlocked_app(&ctx);

    let tx = press_lock_with_a_job_out(&ctx, &mut app, jobs::Kind::RestoreVault);

    let mut restored = crate::notes::model::VaultPayload::new(1_700_000_000);
    restored
        .add_note([0xB2; 16], "Restored", "from the backup", 1_700_000_000)
        .unwrap();
    let outcome = jobs::run(Job::RestoreVault {
        payload: Box::new(restored),
        vault_uuid: fixtures().uuid_b,
        vault_name: Some("StressB".to_string()),
        new_password: Zeroizing::new(NEW.to_string()),
    });
    assert!(matches!(outcome, Outcome::RestoreVault(Ok(_))));
    tx.send(outcome).unwrap();
    let _ = frame(&ctx, &mut app, Vec::new());

    assert_eq!(app.screen, crate::app::AppScreen::Lock);
    assert!(app.vault.is_none() && app.session_key.is_none());
    assert_eq!(app.lock_error, "Vault restored. Enter your new password.");
    assert_eq!(
        app.active_dialog,
        crate::app::ActiveDialog::RestoreSafetyCopy
    );

    let on_disk = storage::read_vault_bytes().unwrap();
    assert!(
        decode_for_stress(PASS, &on_disk).is_err(),
        "the old password still opens it"
    );
    assert!(decode_for_stress(NEW.as_bytes(), &on_disk).is_ok());
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// A job that fails still ends in the lock, with its failure on the lock screen.
#[test]
fn lock_during_a_job_that_fails_still_locks() {
    let dir = crate::platform::redirect_vault_dir("stress_jobs_lock_fail");
    std::fs::write(dir.join(VAULT_FILE), &fixtures().a).unwrap();
    let ctx = crate::app::test_context();
    let mut app = unlocked_app(&ctx);

    let tx = press_lock_with_a_job_out(&ctx, &mut app, jobs::Kind::ChangePassword);
    tx.send(Outcome::ChangePassword(Err(
        crate::vault::error::UnlockFailure::Auth,
    )))
    .unwrap();
    let _ = frame(&ctx, &mut app, Vec::new());

    assert_eq!(app.screen, crate::app::AppScreen::Lock);
    assert!(app.vault.is_none() && app.session_key.is_none());
    assert!(
        app.lock_error.contains("did not complete")
            && app.lock_error.contains("Wrong current password."),
        "{}",
        app.lock_error
    );
    assert!(!app.lock_error.contains(crate::i18n::t().cleared_on_failure));
    // Nothing was written: the old password still opens the vault.
    assert!(decode_for_stress(PASS, &storage::read_vault_bytes().unwrap()).is_ok());
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// A worker that goes away without answering still lets the lock complete.
#[test]
fn lock_during_a_job_whose_worker_dies_still_locks() {
    let dir = crate::platform::redirect_vault_dir("stress_jobs_lock_lost");
    std::fs::write(dir.join(VAULT_FILE), &fixtures().a).unwrap();
    let ctx = crate::app::test_context();
    let mut app = unlocked_app(&ctx);

    let tx = press_lock_with_a_job_out(&ctx, &mut app, jobs::Kind::Backup);
    drop(tx);
    let _ = frame(&ctx, &mut app, Vec::new());

    assert_eq!(app.screen, crate::app::AppScreen::Lock);
    assert!(app.vault.is_none() && app.session_key.is_none());
    assert!(
        app.lock_error.contains(crate::i18n::t().job_lost),
        "{}",
        app.lock_error
    );
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// Between the press and the teardown nothing can be started: every shortcut
/// the main window binds, driven through the real frame, does nothing — no
/// dialog, no note, no save, no second job, no status.
#[test]
fn nothing_can_be_started_between_lock_and_the_teardown() {
    let dir = crate::platform::redirect_vault_dir("stress_jobs_lock_inert");
    std::fs::write(dir.join(VAULT_FILE), &fixtures().a).unwrap();
    let ctx = crate::app::test_context();
    let mut app = unlocked_app(&ctx);
    let on_disk = storage::read_vault_bytes().unwrap();

    // Control: on the main screen these shortcuts do reach the application,
    // so their doing nothing below is the lock, not the harness.
    let _ = frame(
        &ctx,
        &mut app,
        vec![press(egui::Key::N, egui::Modifiers::CTRL)],
    );
    assert_eq!(app.active_dialog, crate::app::ActiveDialog::NewNote);
    app.active_dialog = crate::app::ActiveDialog::None;

    let tx = press_lock_with_a_job_out(&ctx, &mut app, jobs::Kind::Backup);
    let notes = app.vault.as_ref().unwrap().notes.len();
    let ctrl = egui::Modifiers::CTRL;
    let ctrl_shift = egui::Modifiers::CTRL | egui::Modifiers::SHIFT;
    for event in [
        press(egui::Key::N, ctrl),
        press(egui::Key::E, ctrl),
        press(egui::Key::S, ctrl),
        press(egui::Key::D, ctrl),
        press(egui::Key::I, ctrl),
        press(egui::Key::P, ctrl),
        press(egui::Key::L, ctrl),
        press(egui::Key::B, ctrl_shift),
        press(egui::Key::R, ctrl_shift),
    ] {
        let painted = frame(&ctx, &mut app, vec![event]);
        assert_shows_nothing_from_the_vault(&painted);
        assert_eq!(app.screen, crate::app::AppScreen::Locking);
        assert_eq!(app.active_dialog, crate::app::ActiveDialog::None);
        assert!(!app.edit_mode);
        assert!(app.status_message.is_empty(), "{}", app.status_message);
        assert_eq!(app.vault.as_ref().unwrap().notes.len(), notes);
        assert_eq!(
            app.pending.as_ref().map(|p| p.kind),
            Some(jobs::Kind::Backup)
        );
    }
    assert_eq!(
        storage::read_vault_bytes().unwrap(),
        on_disk,
        "something was saved"
    );

    tx.send(Outcome::Backup(Ok(()))).unwrap();
    let _ = frame(&ctx, &mut app, Vec::new());
    assert_eq!(app.screen, crate::app::AppScreen::Lock);
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// The save-side half on its own: a session whose vault file was rewritten out
/// from under it cannot save over it. The save is refused with an error and the
/// file is unchanged, byte for byte; a session on the rewritten file saves as
/// normal.
#[test]
fn a_save_against_a_vault_rewritten_since_it_was_opened_is_refused() {
    let dir = crate::platform::redirect_vault_dir("stress_jobs_save_refused");
    std::fs::write(dir.join(VAULT_FILE), &fixtures().a).unwrap();
    let Outcome::Unlock(Ok(stale)) = jobs::run(Job::Unlock {
        password: pass(),
        vault_bytes: storage::read_vault_bytes().unwrap(),
        interrupted_save: None,
    }) else {
        panic!("the vault opens");
    };

    let Outcome::ChangePassword(Ok(rewritten)) = jobs::run(Job::ChangePassword {
        current: pass(),
        new: Zeroizing::new(NEW.to_string()),
        vault_bytes: storage::read_vault_bytes().unwrap(),
    }) else {
        panic!("the change succeeds");
    };
    let before = storage::read_vault_bytes().unwrap();

    let refused = storage::save_vault(
        &stale.key,
        stale.vault_uuid.unwrap(),
        stale.vault_name.as_deref(),
        &stale.payload,
    );
    assert_eq!(
        refused,
        Err(storage::ERR_VAULT_REWRITTEN_SINCE_OPENED.to_string())
    );
    assert_eq!(
        storage::read_vault_bytes().unwrap(),
        before,
        "a refused save wrote"
    );

    // The session that did the rewrite holds the new key, and saves.
    storage::save_vault(
        &rewritten.key,
        stale.vault_uuid.unwrap(),
        stale.vault_name.as_deref(),
        &stale.payload,
    )
    .expect("a session on the file it opened saves");
    assert!(decode_for_stress(NEW.as_bytes(), &storage::read_vault_bytes().unwrap()).is_ok());
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// `OPT-01` — a password change derives each key once.
///
/// Two keys are needed: the current password's, to open the vault, and the new
/// password's, to encode it. Before `OPT-01` the change derived the new key a
/// second time from the header it had just written, so the session could adopt
/// it — a full 256 MiB Argon2id run that produced the bytes it already had. The
/// count is read off `crypto::kdf`'s per-thread derivation counter, with the job
/// run on this thread, so nothing else can add to it.
///
/// The key handed back is then proved to be the right one, which is the half a
/// count alone cannot show: a save under it lands, and the file it writes opens
/// with the new password and not with the old.
#[test]
fn opt_01_a_password_change_derives_each_key_once() {
    use crate::crypto::kdf::derivations_on_this_thread;

    let dir = crate::platform::redirect_vault_dir("stress_jobs_opt_01");
    std::fs::write(dir.join(VAULT_FILE), &fixtures().a).unwrap();
    let vault_bytes = storage::read_vault_bytes().unwrap();

    let before = derivations_on_this_thread();
    let outcome = jobs::run(Job::ChangePassword {
        current: pass(),
        new: Zeroizing::new(NEW.to_string()),
        vault_bytes,
    });
    let derived = derivations_on_this_thread() - before;
    let Outcome::ChangePassword(Ok(rewritten)) = outcome else {
        panic!("the change must succeed");
    };
    assert_eq!(
        derived, 2,
        "OPT-01: a password change derived {derived} keys; it needs two — the \
         current password's and the new one's — and a third is the new key \
         derived again from the header it was just written under"
    );

    let Outcome::Unlock(Ok(opened)) = jobs::run(Job::Unlock {
        password: Zeroizing::new(NEW.to_string()),
        vault_bytes: storage::read_vault_bytes().unwrap(),
        interrupted_save: None,
    }) else {
        panic!("the new password must open the changed vault");
    };
    storage::save_vault(
        &rewritten.key,
        opened.vault_uuid.expect("a real vault has a UUID"),
        opened.vault_name.as_deref(),
        &opened.payload,
    )
    .expect("OPT-01: a save under the key the change handed back was refused");
    let after = storage::read_vault_bytes().unwrap();
    assert!(decode_for_stress(NEW.as_bytes(), &after).is_ok());
    assert!(decode_for_stress(PASS, &after).is_err());
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// `BUG-02` — a restore that fails can be retried from the dialog it reopens.
///
/// Driven through the real dialog, the real job and the real outcome handler.
/// The new-password dialog is submitted with Enter; the first restore fails
/// because the vault directory refuses the temp file (a non-empty directory
/// sits at its name, which refuses root as well); the dialog reopens with the
/// error. The cause is then removed and Enter is pressed again — which before
/// the fix did nothing, because the job had consumed the only decrypted copy of
/// the backup and the failure did not return it. Now the second press restores,
/// and the vault opens under the new password.
#[test]
fn bug_02_a_failed_restore_can_be_retried_from_its_dialog() {
    use crate::app::ActiveDialog;

    let dir = crate::platform::redirect_vault_dir("stress_jobs_bug_02");
    std::fs::write(dir.join(VAULT_FILE), &fixtures().a).unwrap();
    let ctx = crate::app::test_context();
    let mut app = crate::app::App::with_context(&ctx, None);

    let storage::UnlockResult::Real {
        payload: backup, ..
    } = decode_for_stress(PASS, &fixtures().a).unwrap();
    let notes_before = backup.notes.len();
    app.restore_payload = Some(backup);
    app.restore_backup_uuid = [0x5A; 16];
    app.restore_vault_name = "Restored".to_owned();
    app.open_dialog(ActiveDialog::RestoreNewPassword);

    let blocker = dir.join(storage::VAULT_TMP);
    std::fs::create_dir_all(&blocker).unwrap();
    std::fs::write(blocker.join("inside"), b"x").unwrap();

    let submit = |app: &mut crate::app::App| {
        app.restore_new_pw_buf = NEW.to_owned();
        app.restore_new_pw_confirm = NEW.to_owned();
        // The acknowledgement box (`L4`) gates the submit.
        app.restore_new_pw_confirmed = true;
        // One screen (D9): the fields and the button are all on it.
        let _ = frame(&ctx, app, Vec::new());
        let _ = frame(
            &ctx,
            app,
            vec![press(egui::Key::Enter, egui::Modifiers::NONE)],
        );
        assert!(
            app.busy_with(jobs::Kind::RestoreVault),
            "Enter in the new-password dialog did not start a restore ({:?})",
            app.restore_new_pw_error
        );
        app.settle_pending_job(&ctx);
    };

    submit(&mut app);
    assert_eq!(app.active_dialog, ActiveDialog::RestoreNewPassword);
    assert!(
        app.restore_new_pw_error.starts_with("Restore error:"),
        "the arrangement did not hold: the first restore did not fail ({:?})",
        app.restore_new_pw_error
    );
    assert_eq!(
        app.restore_payload.as_ref().map(|p| p.notes.len()),
        Some(notes_before),
        "BUG-02: the failed restore did not hand the backup back"
    );

    std::fs::remove_dir_all(&blocker).unwrap();
    submit(&mut app);
    assert_eq!(
        app.active_dialog,
        ActiveDialog::RestoreSafetyCopy,
        "BUG-02: the retry did not restore ({:?})",
        app.restore_new_pw_error
    );
    assert!(
        app.restore_payload.is_none(),
        "the restored backup was kept"
    );
    let restored = storage::read_vault_bytes().unwrap();
    assert!(decode_for_stress(NEW.as_bytes(), &restored).is_ok());
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}
