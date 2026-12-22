//! S3 of stress run 02 — the lock state machine, from inside the main window.
//!
//! A child module of `ui::main_window` (declared `#[cfg(test)]` at the foot of
//! that file), so it reaches the private functions the menus and dialogs call:
//! `apply_topbar_action` — what a click on a top-bar item runs — the `cmd_*`
//! doors Settings' rows run, and the dialog handlers behind both.
//! Everything here drives those functions and then renders real frames through
//! `App::show_current_screen`.

use super::*;
use crate::stress::recovery::{click_open_vault, lock_frame, pass_str};
use crate::stress::{fixtures, PASS};
use crate::vault::storage::{decode_for_stress, VAULT_FILE};

const OTHER: &str = "Other-Stress-Passw0rd!";

/// A backup password that passes every check the backup dialog makes, so that
/// what refuses a submission is never the password.
const BACKUP_PW: &str = "Backup-Passw0rd!x";

/// Strings that are the vault's and only the vault's: its name, the fixture
/// note's title, and its body.
const FROM_THE_VAULT: [&str; 3] = ["StressA", "Fixture A", "stress fixture"];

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

fn painted(ctx: &egui::Context, app: &mut crate::app::App) -> String {
    lock_frame(ctx, app, Vec::new())
        .into_iter()
        .map(|(t, _)| t)
        .collect::<Vec<_>>()
        .join(" | ")
}

fn assert_nothing_from_the_vault(what: &str, frame: &str) {
    for secret in FROM_THE_VAULT {
        assert!(
            !frame.contains(secret),
            "{what}: {secret:?} is on screen after Lock: {frame}"
        );
    }
}

/// A payload with fixture A's contents, built the way the fixture's was.
fn fixture_a_payload() -> crate::notes::model::VaultPayload {
    let mut p = crate::notes::model::VaultPayload::new(1_700_000_000);
    p.add_note([0xA1; 16], "Fixture A", "stress fixture", 1_700_000_000)
        .unwrap();
    p
}

/// Every dialog state a vault can be open in, as `ActiveDialog` values.
fn every_dialog() -> Vec<ActiveDialog> {
    vec![
        ActiveDialog::None,
        ActiveDialog::NewNote,
        ActiveDialog::DeleteConfirm,
        ActiveDialog::WipeConfirm,
        ActiveDialog::WipeFinalConfirm,
        ActiveDialog::RestorePassword,
        ActiveDialog::RestoreNewPassword,
        ActiveDialog::BackupPassword,
        ActiveDialog::BackupRecoveryCode,
        ActiveDialog::Help,
        ActiveDialog::NameMigration,
        ActiveDialog::Settings,
        ActiveDialog::ChangePassword,
        ActiveDialog::EnableTpm,
        ActiveDialog::DisableTpm,
        // REL-04: the two capture dialogs, Settings sub-dialogs like TPM's.
        ActiveDialog::EnableCapture,
        ActiveDialog::DisableCapture,
        ActiveDialog::SectionNames,
        ActiveDialog::IdentityDialog,
        ActiveDialog::SecureSend,
        ActiveDialog::SaveFailedLockConfirm,
        ActiveDialog::SecureImportPreview,
        ActiveDialog::RestoreSafetyCopy,
        ActiveDialog::UnsavedChangesConfirm {
            pending_note_id: [0u8; 16],
        },
    ]
}

/// The chrome is drawn beside every dialog — the dialogs are plain
/// `egui::Window`s, not modal — and **the status bar's padlock** is live
/// whenever a vault is open. So a Lock can be requested from every dialog
/// state, with a job out or not. From each of them, the frame after the request
/// and every frame after the teardown show nothing from the vault.
///
/// Driven through `cmd_lock_with_save`, which is the one function the padlock,
/// `Ctrl+L` and the `SaveFailedLockConfirm` arm all run. It used to be reached
/// through `apply_topbar_action(TopbarAction::Lock)`, which was the Security
/// menu's row; the row is gone and the function it ran is not, so what this
/// drives is unchanged.
#[test]
fn a_lock_from_every_dialog_state_takes_the_vault_off_the_screen() {
    // One real unlock, as the control; every other iteration starts from an
    // opened state built directly — what `finish_unlock` installs, less the
    // session key, which nothing here saves with, and with a payload built the
    // way fixture A's was rather than copied: the one plaintext copy of a vault
    // stays where `notes::model`'s scanner says it is. A derivation per dialog
    // would buy nothing a rendering test can see.
    let (_, opened, dir) = unlocked("s3_dialogs");
    for with_job in [true, false] {
        for dialog in every_dialog() {
            let what = format!("{dialog:?}, job out: {with_job}");
            let ctx = crate::app::test_context();
            let mut app = crate::app::App::with_context(&ctx, None);
            app.vault = Some(fixture_a_payload());
            app.vault_uuid = opened.vault_uuid;
            app.vault_name.clone_from(&opened.vault_name);
            app.screen = crate::app::AppScreen::Main;
            let control = painted(&ctx, &mut app);
            assert!(control.contains("Fixture A"), "{what}: {control}");

            app.active_dialog = dialog;
            let _ = painted(&ctx, &mut app);
            let tx = with_job.then(|| {
                let (tx, rx) = std::sync::mpsc::channel();
                app.pending = Some(crate::jobs::Pending::for_test(
                    crate::jobs::Kind::ChangePassword,
                    rx,
                ));
                tx
            });

            cmd_lock_with_save(&mut app);
            for _ in 0..2 {
                let frame = painted(&ctx, &mut app);
                assert_nothing_from_the_vault(&what, &frame);
            }
            if with_job {
                assert_eq!(app.screen, crate::app::AppScreen::Locking, "{what}");
                assert!(app.vault.is_some(), "{what}: torn down with a job out");
                drop(tx);
                app.settle_pending_job(&ctx);
            }
            assert_eq!(app.screen, crate::app::AppScreen::Lock, "{what}");
            assert!(app.vault.is_none() && app.session_key.is_none(), "{what}");
            for _ in 0..2 {
                let frame = painted(&ctx, &mut app);
                assert_nothing_from_the_vault(&what, &frame);
            }
        }
    }
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// G-02 (UI; was a regression from #182): the lock screen reports the job it
/// waited for, and a password change that completed is reported as completed —
/// whatever an abandoned dialog left in its error field.
///
/// `App::deferred_lock_failure` used to take the first non-empty of seven dialog
/// error fields. Those fields are cleared when their own dialog is cancelled,
/// but a top-bar item replaces the open dialog without cancelling it, and so
/// left its error behind. Sequence, every step a real function:
///
/// 1. the backup flow (now Settings → Backup vault, then a Security-menu
///    item); mismatched passwords → `backup_pw_error` is
///    "Passwords do not match.";
/// 2. Settings → Master Password (which replaces the backup dialog);
/// 3. submit a password change — the real job, three derivations;
/// 4. a Lock — the status bar's padlock — while it runs.
///
/// What was observed and is now inverted: the change completed on disk and the
/// lock screen said it did not, without "Password changed." — so the user typed
/// the old password and was charged for it. Now the change is reported as
/// completed, its notice is shown, the old password is nowhere on the screen,
/// and the user who follows what they are told opens the vault with the new
/// password at no charge.
///
/// Step 2 is also the replacement half of the fix: by the time the change is
/// submitted, `backup_pw_error` has already been cleared by `App::open_dialog`.
/// The report is asserted not to depend on that — `app.rs`'s
/// `a_deferred_lock_over_a_job_that_succeeded_reports_the_success` puts every
/// one of the seven fields back and still expects the success.
#[test]
fn a_completed_password_change_is_reported_as_completed_by_a_deferred_lock() {
    let (ctx, mut app, dir) = unlocked("s3_stale_error");

    cmd_backup(&mut app);
    assert_eq!(app.active_dialog, ActiveDialog::BackupPassword);
    apply_backup_password(
        &mut app,
        Ok(("Abcdefgh1!xyzQ".to_string(), "Different1!xyzQ".to_string())),
    );
    assert_eq!(app.backup_pw_error, "Passwords do not match.");

    // The door Settings' [Master Password] row runs. It was a
    // top-bar item too until the Security menu became a single trigger that
    // opens the panel; the door itself, and everything this test is about, is
    // unchanged.
    cmd_change_password(&mut app);
    assert_eq!(app.active_dialog, ActiveDialog::ChangePassword);
    pass_str().clone_into(&mut app.change_pwd_current);
    OTHER.clone_into(&mut app.change_pwd_new);
    OTHER.clone_into(&mut app.change_pwd_confirm);
    apply_password_change(&ctx, &mut app).expect("the change is submitted");
    assert!(app.pending.is_some(), "the real job is out");

    cmd_lock_with_save(&mut app);
    assert_eq!(app.screen, crate::app::AppScreen::Locking);
    app.settle_pending_job(&ctx);

    // The change is on disk…
    let on_disk = std::fs::read(dir.join(VAULT_FILE)).unwrap();
    assert!(decode_for_stress(OTHER.as_bytes(), &on_disk).is_ok());
    assert!(decode_for_stress(PASS, &on_disk).is_err());
    // …and the lock screen says so, in the words the main window would have
    // used, with nothing about an operation that did not complete.
    assert_eq!(app.screen, crate::app::AppScreen::Lock);
    assert!(
        app.lock_error.is_empty(),
        "G-02: a completed change is reported as a failure: {:?}",
        app.lock_error
    );
    assert_eq!(
        app.lock_notice, "Password changed.",
        "G-02: the change's own notice is not shown"
    );
    let frame = painted(&ctx, &mut app);
    assert!(
        frame.contains("Password changed."),
        "G-02: the notice is not on the screen: {frame}"
    );
    for stale in ["did not complete", "Passwords do not match."] {
        assert!(
            !frame.contains(stale),
            "G-02: {stale:?} is on the lock screen: {frame}"
        );
    }

    // So the old password is never tried, and the charge the reproducer took
    // never happens: the user types the new one and the vault opens.
    click_open_vault(&ctx, &mut app, OTHER);
    assert_eq!(
        app.screen,
        crate::app::AppScreen::Main,
        "{}",
        app.lock_error
    );
    assert_eq!(
        app.failed_attempts, 0,
        "G-02: an attempt was charged after all"
    );
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// One control that can replace an open dialog: its name for the failure
/// message, the door it runs, and the dialog that is open when it is used.
///
/// A named type because the triple is wide enough that clippy calls it complex,
/// and the name is the better half of the trade anyway.
type ReplacingControl = (&'static str, fn(&mut crate::app::App), ActiveDialog);

/// The replacement half of G-02, for **all seven** dialog error fields and every
/// control that opens a dialog over an open one: a dialog swapped out that way
/// leaves no error behind in any of them.
///
/// The dialogs are not modal, so the top bar is live behind an open one and
/// picking an item replaces it without its Cancel ever running. Nothing here
/// depends on which fields the deferred lock happens to traverse: every field is
/// filled before every action, and every field is expected empty after it.
///
/// Backup and Restore are no longer top-bar items at all — they are Security
/// panel rows and keyboard shortcuts — so neither is in the table. The backup
/// flow is still checked, after the loop, through the function both of its
/// routes call; the restore flow opens its dialog only once a file has been
/// chosen, in `begin_restore_from`, which goes through the same
/// `App::open_dialog`.
///
/// Four of the eight used to be Security *menu* items and are now rows of the
/// Settings, which the trigger opens directly. They are driven here
/// through the `cmd_*` doors those rows run, which is the same code the menu
/// items ran — the routes into them changed, the doors did not.
#[test]
fn a_top_bar_item_that_replaces_a_dialog_leaves_no_error_behind() {
    let (_, opened, dir) = unlocked("s3_replaced_dialog");
    // A door per row, because `TopbarAction` is a production type that does not
    // derive `Debug` for a test's benefit and half of these are not top-bar
    // items any more. The third column is the dialog that is open when the
    // control is used: the backup-password dialog, as in the reproducer.
    // Eight since REL-04 — updated on purpose: Block Screen Capture, a
    // Settings sub-dialog door like Enable TPM.
    let actions: [ReplacingControl; 8] = [
        (
            "Identity",
            |app| {
                apply_topbar_action(
                    app,
                    TopbarAction::Identity(crate::app::IdentityTab::MyIdentity),
                );
            },
            ActiveDialog::BackupPassword,
        ),
        (
            "Add Contact",
            |app| apply_topbar_action(app, TopbarAction::AddContact),
            ActiveDialog::BackupPassword,
        ),
        (
            "Master Password",
            cmd_change_password,
            ActiveDialog::BackupPassword,
        ),
        (
            "Enable TPM",
            |app| cmd_tpm_protection(app, true),
            ActiveDialog::BackupPassword,
        ),
        (
            "Block Screen Capture",
            |app| cmd_capture_protection(app, true),
            ActiveDialog::BackupPassword,
        ),
        // From Identity & Contacts, not from the backup-password dialog: that
        // one is the Settings trigger's own flow, and the trigger of the
        // window already open closes it rather than replacing it (decision 30)
        // — `the_trigger_of_the_open_window_closes_it` covers that half.
        (
            "Settings",
            |app| apply_topbar_action(app, TopbarAction::Settings),
            ActiveDialog::IdentityDialog,
        ),
        ("Wipe", cmd_wipe_prompt, ActiveDialog::BackupPassword),
        (
            "Send",
            |app| apply_topbar_action(app, TopbarAction::Send),
            ActiveDialog::BackupPassword,
        ),
    ];
    for (what, open, from) in actions {
        let ctx = crate::app::test_context();
        let mut app = crate::app::App::with_context(&ctx, None);
        app.vault = Some(fixture_a_payload());
        app.vault_uuid = opened.vault_uuid;
        app.vault_name.clone_from(&opened.vault_name);
        app.screen = crate::app::AppScreen::Main;
        app.selected_note_id = Some([0xA1; 16]);
        // An earlier dialog was abandoned in every one of the seven states at
        // once — which no single sequence reaches, and which is the point: not
        // one of them survives the replacement.
        fill_every_dialog_error(&mut app);
        app.active_dialog = from;

        open(&mut app);

        assert_ne!(
            app.active_dialog,
            ActiveDialog::None,
            "{what}: no dialog is open, so the test proves nothing"
        );
        for (field, value) in every_dialog_error(&app) {
            assert!(
                value.is_empty(),
                "{what}: {field} still holds {value:?} after the dialog it \
                 belongs to was replaced"
            );
        }
    }

    // The backup flow, on the same terms, through the function its two
    // remaining routes call — Settings → [Backup vault] and
    // Ctrl+Shift+B. It is not in the table above because it is not a top-bar
    // item any more, and the dialog it replaces is a different one for the same
    // reason the table's entry used to be: replacing the backup-password dialog
    // with the backup-password dialog would prove nothing.
    {
        let ctx = crate::app::test_context();
        let mut app = crate::app::App::with_context(&ctx, None);
        app.vault = Some(fixture_a_payload());
        app.vault_uuid = opened.vault_uuid;
        app.vault_name.clone_from(&opened.vault_name);
        app.screen = crate::app::AppScreen::Main;
        app.selected_note_id = Some([0xA1; 16]);
        fill_every_dialog_error(&mut app);
        app.active_dialog = ActiveDialog::ChangePassword;

        cmd_backup(&mut app);

        assert_eq!(
            app.active_dialog,
            ActiveDialog::BackupPassword,
            "the backup flow did not replace the dialog that was open"
        );
        for (field, value) in every_dialog_error(&app) {
            assert!(
                value.is_empty(),
                "Backup: {field} still holds {value:?} after the dialog it \
                 belongs to was replaced"
            );
        }
    }
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// Puts a distinct error in each of the seven dialog error fields.
///
/// The list is `App::clear_dialog_errors`'s, spelled out again here so that a
/// field added to one and not the other is a test that fails rather than a field
/// nobody clears — see `every_dialog_error`.
fn fill_every_dialog_error(app: &mut crate::app::App) {
    "Title must not be empty".clone_into(&mut app.dialog_error);
    "Wrong backup password.".clone_into(&mut app.restore_password_error);
    "Passwords do not match.".clone_into(&mut app.restore_new_pw_error);
    "Passwords do not match.".clone_into(&mut app.backup_pw_error);
    app.change_pwd_error = Some("Wrong current password.".to_owned());
    "This vault is not bound to this machine.".clone_into(&mut app.tpm_dialog_error);
    "Wrong master password.".clone_into(&mut app.capture_dialog_error);
}

/// The seven dialog error fields, by name, as they currently stand.
pub(crate) fn every_dialog_error(app: &crate::app::App) -> Vec<(&'static str, String)> {
    vec![
        ("dialog_error", app.dialog_error.clone()),
        ("restore_password_error", app.restore_password_error.clone()),
        ("restore_new_pw_error", app.restore_new_pw_error.clone()),
        ("backup_pw_error", app.backup_pw_error.clone()),
        (
            "change_pwd_error",
            app.change_pwd_error.clone().unwrap_or_default(),
        ),
        ("tpm_dialog_error", app.tpm_dialog_error.clone()),
        ("capture_dialog_error", app.capture_dialog_error.clone()),
    ]
}

/// The production half of a source file: everything before its first
/// `#[cfg(test)]` at column 0. Panics when there is none, so a scanner can never
/// fall back to searching its own tests.
pub(crate) fn production_lines(source: &str) -> Vec<&str> {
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

/// The name of the function whose body contains line `at`: the last `fn`
/// declaration before it.
pub(crate) fn enclosing_fn(lines: &[&str], at: usize) -> String {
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

/// G-03 (UI; was always there): **every** job spawn site checks for a job
/// already out, `start_backup` now included.
///
/// `App::pending` holds one job. Every spawn site in the two screens checked it
/// before writing the slot — except `start_backup`, which the backup-password
/// dialog calls, and the backup dialog is reachable through the top bar while
/// another job's dialog is open (the dialogs are not modal, and
/// **Backup Vault**, then a Security-menu item, used to be gated only on a vault
/// being open). A
/// backup started while a password change, a TPM toggle, a restore or an import
/// was running replaced that job's `Pending`, and its outcome was dropped when
/// it landed.
///
/// Read off the source: the spawn sites and whether each one's function checks
/// `pending` first. The set of unguarded sites is now empty, and a new spawn
/// site that does not check fails this test — which is the whole of its job now
/// that the count it used to pin is zero.
#[test]
fn every_spawn_site_checks_for_a_job_out() {
    let mut unguarded = Vec::new();
    let mut sites = 0;
    for (name, source) in [
        ("main_window.rs", include_str!("main_window.rs")),
        ("lock_screen.rs", include_str!("lock_screen.rs")),
    ] {
        let lines = production_lines(source);
        for (i, line) in lines.iter().enumerate() {
            if !line.contains("pending = Some(") {
                continue;
            }
            sites += 1;
            let func = enclosing_fn(&lines, i);
            let start = lines[..i]
                .iter()
                .rposition(|l| l.contains(&format!("fn {func}")))
                .unwrap_or(0);
            let guarded = lines[start..i]
                .iter()
                .any(|l| l.contains("pending.is_some()") || l.contains("pending.is_none()"));
            if !guarded {
                unguarded.push(format!("{name}::{func}"));
            }
        }
    }
    assert!(sites >= 8, "the scan found {sites} spawn sites");
    assert!(
        unguarded.is_empty(),
        "G-03: {unguarded:?} write the job slot without checking whether one is \
         already out. One job at a time is the rule every other site follows."
    );
}

/// G-03: a backup attempted while a real password change is running is refused,
/// and the change keeps its outcome.
///
/// Refused **before** Windows is asked for a file: behind that window, the guard
/// would refuse a backup only after the user had chosen a destination for it.
///
/// Both ways in are checked: `cmd_backup`, which both routes that reach the flow
/// run — Settings → [Backup vault] and Ctrl+Shift+B — and which turns the
/// flow away before the dialog opens; and the dialog itself, which a click can
/// still reach in the same frame a job starts.
///
/// What was observed and is now inverted: the change's `Pending` was replaced,
/// its outcome was dropped with the receiver, the session kept the key for the
/// old password, and every save afterwards was refused by the #182 salt check.
/// Now the change's outcome is applied — the new key adopted, "Password
/// changed." reported — and a save goes through.
#[test]
fn a_backup_over_a_running_job_is_refused_and_that_job_keeps_its_outcome() {
    let (ctx, mut app, dir) = unlocked("s3_backup_over_job");
    pass_str().clone_into(&mut app.change_pwd_current);
    OTHER.clone_into(&mut app.change_pwd_new);
    OTHER.clone_into(&mut app.change_pwd_confirm);
    apply_password_change(&ctx, &mut app).expect("the change is submitted");
    let old_salt = *app.session_key.as_ref().unwrap().salt();

    // The menu route: refused before the dialog opens, and said out loud.
    cmd_backup(&mut app);
    assert_eq!(
        app.active_dialog,
        ActiveDialog::None,
        "G-03: the backup dialog opened over a running job"
    );
    assert_eq!(
        app.status_message,
        crate::i18n::t().err_backup_job_out_status
    );

    // The dialog route — Settings' own [Backup] row reaches it, and a click can
    // land in the frame a job starts. The real `apply_backup_password`, with a
    // password that passes every check it makes, so the only thing left to stop
    // it is the guard inside `start_backup`.
    app.active_dialog = ActiveDialog::BackupPassword;
    apply_backup_password(&mut app, Ok((BACKUP_PW.to_string(), BACKUP_PW.to_string())));
    assert_eq!(
        app.backup_pw_error,
        crate::i18n::fill(
            crate::i18n::t().backup_error,
            &[("error", &crate::i18n::t().err_backup_job_out)]
        ),
        "G-03: the refusal is not in the dialog the user is looking at"
    );
    assert!(
        crate::ui::file_window::asked_for(&app).is_none(),
        "G-03: a refused backup still costs the user a destination"
    );
    assert_eq!(
        app.busy(),
        Some(crate::jobs::Kind::ChangePassword),
        "G-03: the change's job was replaced"
    );

    // The change's outcome lands, because its receiver is still there…
    app.settle_pending_job(&ctx);
    assert_ne!(
        *app.session_key.as_ref().unwrap().salt(),
        old_salt,
        "G-03: the change's outcome was dropped after all"
    );
    assert_eq!(app.status_message, "Password changed.");
    // …so the session holds the key the vault on disk is encrypted under, and a
    // save goes through instead of being refused by #182's salt check.
    assert!(persist_vault(&mut app), "{}", app.status_message);
    let on_disk = std::fs::read(dir.join(VAULT_FILE)).unwrap();
    assert!(decode_for_stress(OTHER.as_bytes(), &on_disk).is_ok());
    // And nothing was backed up: the refusal happened before the picker, so
    // there was never a destination.
    assert!(
        std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(Result::ok)
            .all(|e| e.file_name() != "backup.agamemlock"),
        "G-03: a backup file was written"
    );
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// G-03: a backup attempted over **each** kind of job that can be out is
/// refused, visibly, and that job's outcome still lands.
///
/// Every kind the main window can have out. `Unlock` and `CreateVault` are
/// not among them: both run on the lock screen, with no vault open, no top bar
/// and no backup dialog to reach.
///
/// Each job is a `Pending::for_test`, and what is sent back is that kind's own
/// **failure** — which costs no derivation and proves the same thing an outcome
/// that succeeded would: the receiver the running job's `Pending` holds was not
/// replaced, so its handler ran and reported. A real outcome that *succeeded*,
/// carried through a real worker, is what
/// `a_backup_over_a_running_job_is_refused_and_that_job_keeps_its_outcome`
/// checks.
/// One kind of job that can be out while the main window runs, with the outcome
/// it sends back and where that outcome's report lands — the table
/// `a_backup_over_any_running_job_is_refused_and_that_job_still_reports` walks.
struct RunningJob {
    what: &'static str,
    kind: crate::jobs::Kind,
    outcome: crate::jobs::Outcome,
    reported: fn(&crate::app::App) -> String,
    expected: String,
}

#[test]
#[allow(clippy::too_many_lines)] // one table of jobs, then one loop over it
fn a_backup_over_any_running_job_is_refused_and_that_job_still_reports() {
    use crate::jobs::{Kind, Outcome};
    use crate::vault::error::UnlockFailure;

    let dir = crate::platform::redirect_vault_dir("s3_backup_over_each_kind");
    let ctx = crate::app::test_context();
    let auth = UnlockFailure::Auth.prompt_message();

    let cases = vec![
        RunningJob {
            what: "OpenBackup",
            kind: Kind::OpenBackup,
            outcome: Outcome::OpenBackup(Err(UnlockFailure::Auth)),
            reported: |app| app.restore_password_error.clone(),
            expected: auth.clone(),
        },
        RunningJob {
            what: "RestoreVault",
            kind: Kind::RestoreVault,
            outcome: Outcome::RestoreVault(Err(crate::jobs::RestoreFailed {
                message: "the disk was full".to_owned(),
                payload: Box::new(fixture_a_payload()),
            })),
            reported: |app| app.restore_new_pw_error.clone(),
            expected: "Restore error: the disk was full".to_owned(),
        },
        RunningJob {
            what: "Backup",
            kind: Kind::Backup,
            outcome: Outcome::Backup(Err("the disk was full".to_owned())),
            reported: |app| app.backup_pw_error.clone(),
            expected: "Backup error: the disk was full".to_owned(),
        },
        RunningJob {
            what: "ChangePassword",
            kind: Kind::ChangePassword,
            outcome: Outcome::ChangePassword(Err(UnlockFailure::Auth)),
            reported: |app| app.change_pwd_error.clone().unwrap_or_default(),
            expected: format!(
                "Wrong current password. {}",
                crate::i18n::t().cleared_on_failure
            ),
        },
        RunningJob {
            what: "EnableTpm",
            kind: Kind::EnableTpm,
            outcome: Outcome::EnableTpm(Err(UnlockFailure::Auth)),
            reported: |app| app.tpm_dialog_error.clone(),
            expected: auth.clone(),
        },
        RunningJob {
            what: "DisableTpm",
            kind: Kind::DisableTpm,
            outcome: Outcome::DisableTpm(Err(UnlockFailure::Auth)),
            reported: |app| app.tpm_dialog_error.clone(),
            expected: auth.clone(),
        },
        // REL-04: a wrong password in the capture dialogs reads exactly as it
        // does in the TPM dialogs.
        RunningJob {
            what: "EnableCapture",
            kind: Kind::EnableCapture,
            outcome: Outcome::EnableCapture(Err(UnlockFailure::Auth)),
            reported: |app| app.capture_dialog_error.clone(),
            expected: auth.clone(),
        },
        RunningJob {
            what: "DisableCapture",
            kind: Kind::DisableCapture,
            outcome: Outcome::DisableCapture(Err(UnlockFailure::Auth)),
            reported: |app| app.capture_dialog_error.clone(),
            expected: auth.clone(),
        },
    ];
    for RunningJob {
        what,
        kind,
        outcome,
        reported,
        expected,
    } in cases
    {
        let mut app = crate::app::App::with_context(&ctx, None);
        app.vault = Some(fixture_a_payload());
        app.vault_uuid = Some([0xE5; 16]);
        app.screen = crate::app::AppScreen::Main;
        let (tx, rx) = std::sync::mpsc::channel::<Outcome>();
        app.pending = Some(crate::jobs::Pending::for_test(kind, rx));

        // The menu route says so in the status bar and opens nothing…
        cmd_backup(&mut app);
        assert_eq!(app.active_dialog, ActiveDialog::None, "{what}");
        assert_eq!(
            app.status_message,
            crate::i18n::t().err_backup_job_out_status,
            "{what}"
        );
        // …and the dialog route says so in the dialog.
        app.active_dialog = ActiveDialog::BackupPassword;
        apply_backup_password(&mut app, Ok((BACKUP_PW.to_string(), BACKUP_PW.to_string())));
        assert_eq!(
            app.backup_pw_error,
            crate::i18n::fill(
                crate::i18n::t().backup_error,
                &[("error", &crate::i18n::t().err_backup_job_out)]
            ),
            "{what}: the refusal is not visible in the dialog"
        );
        assert_eq!(app.busy(), Some(kind), "{what}: the job was replaced");

        // The job's own outcome still reaches its own handler.
        tx.send(outcome).unwrap();
        app.settle_pending_job(&ctx);
        assert!(app.pending.is_none(), "{what}");
        assert_eq!(
            reported(&app),
            expected,
            "{what}: the running job's outcome was not applied"
        );
    }
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// G-03: with no job out, the backup flow is exactly what it was.
///
/// The guard is the only thing added to it, so what this checks is that the
/// guard does not fire: the backup flow opens the dialog with no status-bar
/// refusal, and the dialog's own checks — mismatched passwords, then the
/// password policy — are what refuse, in their own words, with no mention of
/// another operation.
///
/// A password that passes both asks where the backup goes. Closing that window
/// leaves the dialog as it was; a file chosen in it stages the backup for that
/// file and shows its recovery code.
#[test]
fn a_backup_with_no_job_out_is_refused_by_nothing_but_its_own_checks() {
    use crate::ui::file_window::{answer_for_test, asked_for};

    let dir = crate::platform::redirect_vault_dir("s3_backup_no_job");
    let ctx = crate::app::test_context();
    let mut app = crate::app::App::with_context(&ctx, None);
    app.vault = Some(fixture_a_payload());
    app.vault_uuid = Some([0xE5; 16]);
    app.screen = crate::app::AppScreen::Main;

    cmd_backup(&mut app);
    assert_eq!(app.active_dialog, ActiveDialog::BackupPassword);
    assert!(app.status_message.is_empty(), "{}", app.status_message);

    apply_backup_password(
        &mut app,
        Ok((BACKUP_PW.to_string(), "Different1!xyzQ".to_string())),
    );
    assert_eq!(app.backup_pw_error, "Passwords do not match.");

    apply_backup_password(&mut app, Ok(("short".to_string(), "short".to_string())));
    assert!(
        !app.backup_pw_error.is_empty() && !app.backup_pw_error.contains("another operation"),
        "{:?}",
        app.backup_pw_error
    );
    assert!(app.pending.is_none(), "a job was started");
    assert!(asked_for(&app).is_none(), "a refused password asks nothing");

    app.backup_pw_error.clear();
    let submit = |app: &mut crate::app::App| {
        apply_backup_password(app, Ok((BACKUP_PW.to_string(), BACKUP_PW.to_string())));
        assert!(matches!(asked_for(app), Some(Purpose::Backup { .. })));
        assert_eq!(app.active_dialog, ActiveDialog::BackupPassword);
    };
    submit(&mut app);
    answer_for_test(&mut app, None);
    assert_eq!(app.active_dialog, ActiveDialog::BackupPassword);
    assert_eq!(app.backup_pw_error, "");
    assert!(app.backup_staged.is_none());

    submit(&mut app);
    let dest = dir.join("elsewhere.agamemlock");
    answer_for_test(&mut app, Some(&dest));
    assert_eq!(app.active_dialog, ActiveDialog::BackupRecoveryCode);
    assert!(app.backup_recovery_code.is_some() && !app.backup_code_saved);
    let staged = app.backup_staged.as_ref().expect("nothing was staged");
    assert_eq!(staged.dest, dest);
    assert_eq!(staged.password.as_str(), BACKUP_PW);
    assert!(!dest.exists(), "a backup nobody has seen the code of");
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// One door into a Settings sub-dialog: what to call, what the status bar owes
/// the user when it refuses, and the dialog it opens — the rows
/// `the_sub_dialog_doors_are_refused_over_any_running_job` and
/// `the_sub_dialog_doors_open_as_before_with_no_job_out` walk.
struct SubDialogDoor {
    door: &'static str,
    open: fn(&mut crate::app::App),
    refusal: &'static str,
    dialog: ActiveDialog,
    /// The password buffer this door's own flow types into, and which it is
    /// therefore responsible for scrubbing whether it opens or refuses. The
    /// two TPM doors share one; Master Password has its own.
    secret: fn(&crate::app::App) -> &str,
}

/// The three of them, in the order Settings lists them.
fn sub_dialog_doors() -> [SubDialogDoor; 5] {
    [
        SubDialogDoor {
            door: "Master Password",
            open: cmd_change_password,
            refusal: crate::i18n::t().err_change_password_job_out_status,
            dialog: ActiveDialog::ChangePassword,
            secret: |app| &app.change_pwd_current,
        },
        SubDialogDoor {
            door: "Enable TPM",
            open: |app| cmd_tpm_protection(app, true),
            refusal: crate::i18n::t().err_enable_tpm_job_out_status,
            dialog: ActiveDialog::EnableTpm,
            secret: |app| &app.tpm_dialog_password,
        },
        SubDialogDoor {
            door: "Disable TPM",
            open: |app| cmd_tpm_protection(app, false),
            refusal: crate::i18n::t().err_disable_tpm_job_out_status,
            dialog: ActiveDialog::DisableTpm,
            secret: |app| &app.tpm_dialog_password,
        },
        // REL-04: the capture dialogs' doors, refused exactly as TPM's are.
        SubDialogDoor {
            door: "Block Screen Capture",
            open: |app| cmd_capture_protection(app, true),
            refusal: crate::i18n::t().err_enable_capture_job_out_status,
            dialog: ActiveDialog::EnableCapture,
            secret: |app| &app.capture_dialog_password,
        },
        SubDialogDoor {
            door: "Allow Screen Capture",
            open: |app| cmd_capture_protection(app, false),
            refusal: crate::i18n::t().err_disable_capture_job_out_status,
            dialog: ActiveDialog::DisableCapture,
            secret: |app| &app.capture_dialog_password,
        },
    ]
}

/// D-18: every door into the three Settings sub-dialogs refuses while a job is
/// out, over **each** kind of job that can be out.
///
/// Five doors since REL-04: Block and Allow Screen Capture refuse exactly as
/// the TPM doors do, each with its own status line.
///
/// What was there before: the Master Password, Enable TPM and Disable TPM
/// dialogs opened regardless of what was running, took a password, and then
/// did nothing at all when it was submitted. `apply_password_change` and
/// `start_tpm_job` both return without a word while `pending` is occupied, and
/// each dialog's submit button is disabled only for its **own** job kind — so
/// over a *different* kind the button was live, the user pressed it, and the
/// application neither acted nor explained. `cmd_backup` had had the refusal
/// at the door since G-03; these three had it nowhere the user could see.
///
/// Inverted here: the dialog does not open, the status bar carries the reason,
/// the running job keeps its `Pending`, and its outcome still reaches its own
/// handler. The submit-side checks are untouched and stay as the backstop for
/// a click that lands in the same frame a job starts.
#[test]
fn the_sub_dialog_doors_are_refused_over_any_running_job() {
    use crate::jobs::{Kind, Outcome};
    use crate::vault::error::UnlockFailure;

    let dir = crate::platform::redirect_vault_dir("s3_sub_dialog_doors");
    let ctx = crate::app::test_context();

    // The same kinds the backup table walks, for the same reason:
    // `Unlock` and `CreateVault` run on the lock screen, where none of these
    // three doors exists.
    for (what, kind) in [
        ("OpenBackup", Kind::OpenBackup),
        ("RestoreVault", Kind::RestoreVault),
        ("Backup", Kind::Backup),
        ("ChangePassword", Kind::ChangePassword),
        ("EnableTpm", Kind::EnableTpm),
        ("DisableTpm", Kind::DisableTpm),
        // REL-04.
        ("EnableCapture", Kind::EnableCapture),
        ("DisableCapture", Kind::DisableCapture),
    ] {
        for SubDialogDoor {
            door,
            open,
            refusal,
            dialog: never,
            secret,
        } in sub_dialog_doors()
        {
            let mut app = crate::app::App::with_context(&ctx, None);
            app.vault = Some(fixture_a_payload());
            app.vault_uuid = Some([0xE5; 16]);
            app.screen = crate::app::AppScreen::Main;
            let (tx, rx) = std::sync::mpsc::channel::<Outcome>();
            app.pending = Some(crate::jobs::Pending::for_test(kind, rx));
            // A password abandoned in an earlier attempt, in both buffers a
            // refused door is responsible for.
            "left-behind".clone_into(&mut app.change_pwd_current);
            "left-behind".clone_into(&mut app.tpm_dialog_password);

            open(&mut app);

            assert_ne!(
                app.active_dialog, never,
                "{what}/{door}: the dialog opened over a running job"
            );
            assert_eq!(
                app.active_dialog,
                ActiveDialog::None,
                "{what}/{door}: something opened"
            );
            assert_eq!(app.status_message, refusal, "{what}/{door}");
            // SECURITY: the refusal still scrubs its own buffer. A door that
            // turns the user away is no reason to leave an abandoned password
            // sitting there until the next door that opens.
            assert!(
                secret(&app).is_empty(),
                "{what}/{door}: a password survived the refusal"
            );
            assert_eq!(
                app.busy(),
                Some(kind),
                "{what}/{door}: the job was replaced"
            );

            // And the job that was running still reports, to its own handler.
            tx.send(Outcome::ChangePassword(Err(UnlockFailure::Auth)))
                .unwrap();
            app.settle_pending_job(&ctx);
            assert!(app.pending.is_none(), "{what}/{door}");
        }
    }
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// D-18: the top bar's one Security route is the panel, and the doors behind it
/// still refuse.
///
/// **Master Password** and **TPM Protection** used to be top-bar items as well
/// as Settings rows, and the dialogs are not modal, so that menu was live behind
/// an open one — which is how a second job came to be started over a first in
/// the first place (G-03). A guard on one of two routes is not a guard, so both
/// routes ran the same command, and this test drove the menu's half of it.
///
/// **That second route is gone**: the Security trigger opens the panel in one
/// click and the panel's rows are the only way into the three sub-dialogs. What
/// is checked here is that removing it took nothing with it:
///
/// * the trigger itself opens the panel over a running job and leaves the job
///   alone — reading the auto-lock timeout is not an operation, and the panel is
///   where the user then sees the refusal;
/// * each door the panel offers, reached the way the panel reaches it (the panel
///   closes itself first — see the `SettingsAction` arms), still refuses in the
///   status bar with the running job untouched.
#[test]
fn the_security_trigger_opens_the_panel_and_its_doors_still_refuse() {
    use crate::jobs::{Kind, Outcome};

    let dir = crate::platform::redirect_vault_dir("s3_sub_dialog_doors_topbar");
    let ctx = crate::app::test_context();

    for SubDialogDoor {
        door,
        open,
        refusal,
        dialog: never,
        ..
    } in sub_dialog_doors()
    {
        let mut app = crate::app::App::with_context(&ctx, None);
        app.vault = Some(fixture_a_payload());
        app.vault_uuid = Some([0xE5; 16]);
        app.screen = crate::app::AppScreen::Main;
        let (_tx, rx) = std::sync::mpsc::channel::<Outcome>();
        app.pending = Some(crate::jobs::Pending::for_test(Kind::Backup, rx));

        // The trigger: one click, the whole panel, over a job that is out.
        apply_topbar_action(&mut app, TopbarAction::Settings);
        assert_eq!(
            app.active_dialog,
            ActiveDialog::Settings,
            "{door}: the Security trigger did not open the panel"
        );
        assert!(
            app.status_message.is_empty(),
            "{door}: opening the panel refused something: {}",
            app.status_message
        );
        assert_eq!(
            app.busy(),
            Some(Kind::Backup),
            "{door}: opening the panel touched the running job"
        );

        // …and the row the user reaches from it. The panel closes before the
        // door runs, exactly as its own match arm does, so the refusal lands in
        // the status bar the panel was covering.
        app.active_dialog = ActiveDialog::None;
        open(&mut app);

        assert_ne!(
            app.active_dialog, never,
            "{door}: the dialog opened over a running job"
        );
        assert_eq!(
            app.active_dialog,
            ActiveDialog::None,
            "{door}: something opened"
        );
        assert_eq!(app.status_message, refusal, "{door}");
        assert_eq!(
            app.busy(),
            Some(Kind::Backup),
            "{door}: the job was replaced"
        );
    }
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// D-18: with no job out, the doors are exactly what they were (five since
/// REL-04, the two capture doors among them).
///
/// The guard is the only thing added to them, so what this checks is that it
/// does not fire: each dialog opens, with no status-bar refusal and with the
/// password buffer its own flow starts from empty. The top bar's Security
/// trigger is driven with them, because it is the route to the panel those
/// doors are rows of.
#[test]
fn the_sub_dialog_doors_open_as_before_with_no_job_out() {
    let dir = crate::platform::redirect_vault_dir("s3_sub_dialog_doors_free");
    let ctx = crate::app::test_context();

    let fresh = |tpm_enabled: bool| {
        let mut app = crate::app::App::with_context(&ctx, None);
        app.vault = Some(fixture_a_payload());
        app.vault_uuid = Some([0xE5; 16]);
        app.screen = crate::app::AppScreen::Main;
        app.tpm_enabled = tpm_enabled;
        app
    };

    for SubDialogDoor {
        door, open, dialog, ..
    } in sub_dialog_doors()
    {
        let mut app = fresh(false);
        open(&mut app);
        assert_eq!(app.active_dialog, dialog, "Settings/{door}");
        assert!(
            app.status_message.is_empty(),
            "Settings/{door}: {}",
            app.status_message
        );
        assert!(app.pending.is_none(), "Settings/{door}: a job was started");
    }
    // The top bar's own route, which is now the panel rather than three items
    // of its own: it opens, it refuses nothing, and it starts nothing.
    let mut app = fresh(false);
    apply_topbar_action(&mut app, TopbarAction::Settings);
    assert_eq!(
        app.active_dialog,
        ActiveDialog::Settings,
        "top bar/Security"
    );
    assert!(
        app.status_message.is_empty(),
        "top bar/Security: {}",
        app.status_message
    );
    assert!(app.pending.is_none(), "top bar/Security: a job was started");
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

// ── Run 03: a Restore charge that did not land ───────────────────────────────

/// A backup written the way the application writes one: the live vault's own
/// UUID carried through, so restoring it leaves the vault's identity unchanged.
///
/// `ui::main_window::tests::write_backup` gives its backup a UUID of its own,
/// which is what a fixture may do and what `Job::Backup` does not — it is
/// handed `app.vault_uuid`. Run 03 keys its fixtures the way production keys
/// them; see `stress::machine_counter::finding_h01_*`.
fn a_real_backup(dest: &std::path::Path, vault_uuid: [u8; 16]) {
    const BACKUP_PW: &[u8] = b"Backup-Passw0rd!x";
    let mut payload = crate::notes::model::VaultPayload::new(1_700_000_000);
    payload
        .add_note([0x09; 16], "A note", "content", 1_700_000_000)
        .unwrap();
    crate::backup::restore::backup_vault(
        dest,
        &payload,
        vault_uuid,
        Some("Backup"),
        BACKUP_PW,
        &crate::crypto::recovery_code::RecoveryCode::generate().unwrap(),
    )
    .unwrap();
}

/// An app sitting in the Restore flow with `path` picked, as the picker leaves
/// it: the bytes read, the UUID taken from the header, the counter seeded.
fn app_restoring(ctx: &egui::Context, path: &std::path::Path) -> crate::app::App {
    let bytes = std::fs::read(path).unwrap();
    let header = crate::vault::format::parse_header(&bytes).unwrap();
    let mut app = crate::app::App::with_context(ctx, None);
    app.restore_bytes = bytes;
    app.restore_backup_uuid = header.vault_uuid;
    app.restore_backup_path = path.to_string_lossy().into_owned();
    app.restore_vault_name = "Backup".to_owned();
    app.active_dialog = ActiveDialog::RestorePassword;
    seed_restore_counter(&mut app);
    app
}

/// **Forced.** `H-03` — the ceiling a charge that did not land imposes lives
/// only in memory, so a relaunch reprices the same guess from whatever the
/// surviving persisted half knows.
///
/// Pinned as **observed**, not as desired.
///
/// `charge_failed_restore` prices an attempt it could not account for at
/// `MAX_DELAY_TIER` — "an attempt that could not be recorded **in full** is not
/// a cheap one" — and that is the right rule. What it writes it into is
/// `App::restore_failed_attempts`, which is memory; `seed_restore_counter`
/// rebuilds the count on the next launch from the two **persisted** halves
/// alone. So the ceiling is exactly as durable as the process.
///
/// That makes the design document's sentence about the throttle — "Both the
/// count *and*
/// the wall-clock time of the last failure are persisted and HMAC-protected, so
/// neither the schedule nor the wait it imposes is cleared by relaunching" —
/// true of a charge that landed and **false of one that did not**, which is the
/// case the ceiling exists for. It is the same shape as the bug the ceiling
/// replaced: that one was an in-memory `+1`, this one is an in-memory `7`.
///
/// Three states are measured, in the order an attacker would reach them:
///
/// 1. The trailer half cannot be written — a backup on read-only media, a
///    damaged container, a share that went away. The session is correctly at
///    the eight-hour tier.
/// 2. Relaunched, the same backup is priced at **tier one, three seconds**, out
///    of the machine-local half that did land. The machine-local half is what
///    saves it, and that is worth saying plainly: it is the half an attacker
///    cannot duplicate, and here it is also the only half left.
/// 3. With that half deleted as well — `HKCU` is the user's own, and the design document
///    concedes a delete is a reset — the relaunch finds **nothing**, and the
///    next guess is free. Each half of this is separately conceded; the
///    combination leaves no persisted record at all and is not written down
///    anywhere.
///
/// What this is **not**: a way past Argon2id. The design document is explicit that the throttle
/// prices guessing *through the application* and that the control against an
/// offline attacker is the derivation. The cost of each free guess here is a
/// process restart.
#[test]
fn finding_h03_a_restore_charge_that_did_not_land_is_repriced_by_a_relaunch() {
    use crate::security::attempts::{delay_secs, MAX_DELAY_TIER};

    const LIVE_UUID: [u8; 16] = [0xA7; 16];

    let dir = crate::platform::redirect_vault_dir("s5_h03_relaunch");
    std::fs::write(dir.join(VAULT_FILE), &fixtures().a).unwrap();
    let ctx = crate::app::test_context();

    // The backup, somewhere else entirely, as a backup is.
    let elsewhere = dir.parent().unwrap().join("stick");
    std::fs::create_dir_all(&elsewhere).unwrap();
    let backup = elsewhere.join("agamemlock-backup-2026-01-01.agamemlock");
    a_real_backup(&backup, LIVE_UUID);

    let mut app = app_restoring(&ctx, &backup);
    assert_eq!(
        app.restore_failed_attempts, 0,
        "a fresh backup owes nothing"
    );

    // Make the trailer half unwritable the bluntest way there is: the path is
    // no longer a readable container, so `attempts::charge` cannot find a
    // trailer position and reports `Unwritable` rather than a count. A
    // read-only USB stick is the same answer by a different route, and that
    // route needs media this test cannot make.
    std::fs::remove_file(&backup).unwrap();
    std::fs::create_dir(&backup).unwrap();

    // State 1: the session is priced at the ceiling, which is correct.
    charge_failed_restore(&mut app);
    assert_eq!(
        app.restore_failed_attempts, MAX_DELAY_TIER,
        "a charge that did not land in full must not be priced as a cheap guess"
    );
    assert_eq!(delay_secs(app.restore_failed_attempts), 28_800);
    assert!(app.restore_delay_until.is_some(), "no wait was imposed");

    // The machine-local half did land, and is the only thing persisted.
    match crate::security::attempts::read_machine_state(&LIVE_UUID) {
        crate::security::attempts::MachineState::Counted(state) => {
            assert_eq!(state.count, 1, "the machine-local half is the only record");
        }
        other => panic!("the machine-local half did not record the guess: {other:?}"),
    }

    // State 2: relaunched. Put a readable container back at the path, because
    // the picker would not have opened the dialog for a directory — the point
    // is the *count*, not the picker.
    std::fs::remove_dir(&backup).unwrap();
    a_real_backup(&backup, LIVE_UUID);
    let relaunched = app_restoring(&ctx, &backup);
    assert_eq!(
        relaunched.restore_failed_attempts, 1,
        "H-03: the eight-hour ceiling became tier one across a relaunch"
    );
    assert_eq!(
        delay_secs(relaunched.restore_failed_attempts),
        2,
        "H-03: the next guess after a relaunch costs the first tier's two seconds, not eight hours"
    );

    // State 3: and with the machine-local half deleted too — the design document's conceded
    // reset — the relaunch finds nothing at all.
    crate::security::attempts::reset_machine(&LIVE_UUID).unwrap();
    let relaunched_again = app_restoring(&ctx, &backup);
    assert_eq!(
        relaunched_again.restore_failed_attempts, 0,
        "H-03: with neither half persisted, the relaunch owes nothing"
    );
    assert!(
        relaunched_again.restore_delay_until.is_none(),
        "H-03: the guess after that relaunch is free"
    );

    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// **Forced.** A Restore charge that could not be written says nothing to the
/// user, where the same failure on the lock screen says what happened and what
/// to do.
///
/// Pinned as **observed**. `charge_failed_attempt` sets
/// `attempts::ERR_UNCHARGEABLE` or `ERR_NOT_A_CONTAINER` in the status bar —
/// "a user whose vault file has genuinely lost write access needs to be told
/// that is what happened rather than being shown 'Wrong password' for a
/// password that was right". `charge_failed_restore` prices the attempt the
/// same way and tells the user nothing: both halves' failures go to `eprintln!`
/// on a build whose `windows_subsystem = "windows"` means there is no console
/// to read them on.
///
/// So the user meets an eight-hour wait on their first wrong backup password
/// with nothing on screen to say why. This is a product question rather than a
/// security defect — the pricing is right, and it is the explanation that is
/// missing — and it is Part D of the report.
#[test]
fn a_restore_charge_that_did_not_land_tells_the_user_nothing() {
    const LIVE_UUID: [u8; 16] = [0xA8; 16];

    let dir = crate::platform::redirect_vault_dir("s5_h03_silence");
    std::fs::write(dir.join(VAULT_FILE), &fixtures().a).unwrap();
    let ctx = crate::app::test_context();

    let elsewhere = dir.parent().unwrap().join("stick");
    std::fs::create_dir_all(&elsewhere).unwrap();
    let backup = elsewhere.join("agamemlock-backup-2026-01-01.agamemlock");
    a_real_backup(&backup, LIVE_UUID);
    let mut app = app_restoring(&ctx, &backup);

    std::fs::remove_file(&backup).unwrap();
    std::fs::create_dir(&backup).unwrap();
    charge_failed_restore(&mut app);

    assert_eq!(
        app.restore_failed_attempts,
        crate::security::attempts::MAX_DELAY_TIER,
        "the attempt must still be priced at the ceiling"
    );
    assert!(
        app.status_message.is_empty(),
        "the status bar now says something about an uncharged Restore attempt, \
         so this pin is fixed and must be inverted: {}",
        app.status_message
    );
    assert!(
        app.restore_password_error.is_empty(),
        "the dialog now says something about an uncharged Restore attempt, so \
         this pin is fixed and must be inverted: {}",
        app.restore_password_error
    );

    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

// ── Tags: staged in the edit session, committed by Save ──────────────────────

/// The section of the note fixture A holds, as the file on disk has it.
fn section_on_disk(dir: &std::path::Path) -> Option<crate::notes::model::Section> {
    let bytes = std::fs::read(dir.join(VAULT_FILE)).unwrap();
    let Ok(crate::vault::storage::UnlockResult::Real { payload, .. }) =
        decode_for_stress(PASS, &bytes)
    else {
        panic!("the vault on disk did not open")
    };
    payload.notes[0].section
}

/// A tag picked in the editor is staged, not written; Save commits it; and a
/// Save whose write reaches no disk puts the note's tag back as the file has
/// it — through the same `note_snapshot` / `restore_note` bracket the title
/// and body use, not a mechanism of its own.
///
/// The defect this guards is the one `R-01` exists for: a save that mutated
/// memory and then failed to write would leave the note in a section the file
/// does not have, and the unsaved-work predicate — which compares the staged
/// tag with the note — would then say there was nothing to save.
#[test]
fn a_staged_tag_is_committed_by_save_and_rolled_back_when_the_write_fails() {
    use crate::notes::model::Section;
    let (_ctx, mut app, dir) = unlocked("tags_through_cmd_save");
    let id = app.vault.as_ref().unwrap().notes[0].id;
    select_note_now(&mut app, id);
    cmd_edit(&mut app);
    assert_eq!(app.edit_section, None);
    assert!(!app.has_unsaved_changes());

    // Picked: staged in the edit session, nowhere else.
    app.edit_section = Some(Section::Green);
    assert_eq!(app.selected_note_section(), None, "picking wrote the note");
    assert!(
        app.has_unsaved_changes(),
        "a picked tag is not unsaved work"
    );

    // A Save that reaches no disk: the live file is gone, so `save_vault`
    // fails reading it. The session's own file lock goes first — on Windows it
    // is an exclusive share mode, and the file cannot be removed under it;
    // `persist_vault` drops it the same way before every write.
    let live = std::fs::read(dir.join(VAULT_FILE)).unwrap();
    drop(app.take_vault_file_lock());
    std::fs::remove_file(dir.join(VAULT_FILE)).unwrap();
    cmd_save(&mut app);
    assert_eq!(
        app.selected_note_section(),
        None,
        "the note in memory carries a tag the file does not"
    );
    assert!(app.edit_mode, "a failed save left the editor");
    assert_eq!(app.edit_section, Some(Section::Green), "the pick was lost");
    assert!(app.has_unsaved_changes());

    // The file back, and Save again: committed, in memory and on disk.
    std::fs::write(dir.join(VAULT_FILE), &live).unwrap();
    cmd_save(&mut app);
    assert!(!app.edit_mode, "{}", app.status_message);
    assert_eq!(app.selected_note_section(), Some(Section::Green));
    assert_eq!(section_on_disk(&dir), Some(Section::Green));
    assert!(!app.has_unsaved_changes());

    // Removing it is the same path, and as easy as adding it was.
    cmd_edit(&mut app);
    assert_eq!(app.edit_section, Some(Section::Green));
    app.edit_section = None;
    assert!(app.has_unsaved_changes());
    cmd_save(&mut app);
    assert_eq!(app.selected_note_section(), None);
    assert_eq!(section_on_disk(&dir), None);

    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// `apply_and_persist` — the save the unsaved-changes dialog, lock-with-save
/// and the auto-lock run on the user's behalf — commits a staged tag too, and
/// rolls it back on the same terms.
#[test]
fn every_save_on_the_users_behalf_carries_the_staged_tag() {
    use crate::notes::model::Section;
    let (_ctx, mut app, dir) = unlocked("tags_through_apply_and_persist");
    let id = app.vault.as_ref().unwrap().notes[0].id;
    select_note_now(&mut app, id);
    cmd_edit(&mut app);
    app.edit_section = Some(Section::Violet);

    let live = std::fs::read(dir.join(VAULT_FILE)).unwrap();
    // The session's file lock first: see the test above.
    drop(app.take_vault_file_lock());
    std::fs::remove_file(dir.join(VAULT_FILE)).unwrap();
    assert!(!apply_and_persist(&mut app));
    assert_eq!(app.selected_note_section(), None);
    assert!(app.has_unsaved_changes());

    std::fs::write(dir.join(VAULT_FILE), &live).unwrap();
    assert!(apply_and_persist(&mut app), "{}", app.status_message);
    assert_eq!(app.selected_note_section(), Some(Section::Violet));
    assert_eq!(section_on_disk(&dir), Some(Section::Violet));

    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// Leaving a note discards a tag that was picked and not saved — through the
/// Unsaved Changes dialog's Discard, which `select_note_now` completes — and
/// the next note's edit session starts from *its* tag.
#[test]
fn switching_notes_does_not_carry_a_staged_tag_across() {
    use crate::notes::model::Section;
    let (_ctx, mut app, dir) = unlocked("tags_do_not_cross_notes");
    let first = app.vault.as_ref().unwrap().notes[0].id;
    let second = [0xB2; 16];
    app.vault
        .as_mut()
        .unwrap()
        .add_note(second, "Second", "x", 1)
        .unwrap();
    app.vault
        .as_mut()
        .unwrap()
        .set_note_section(&second, Some(Section::Red), 2)
        .unwrap();

    select_note_now(&mut app, first);
    cmd_edit(&mut app);
    app.edit_section = Some(Section::Blue);
    // The guard asks first: the staged tag is unsaved work.
    assert!(!switch_to_note(&mut app, second));
    assert!(matches!(
        app.active_dialog,
        ActiveDialog::UnsavedChangesConfirm { .. }
    ));
    // Discard.
    app.edit_mode = false;
    select_note_now(&mut app, second);
    assert_eq!(app.edit_section, Some(Section::Red));
    cmd_edit(&mut app);
    assert_eq!(app.edit_section, Some(Section::Red));
    assert!(!app.has_unsaved_changes());
    assert_eq!(
        app.vault
            .as_ref()
            .unwrap()
            .get_note(&first)
            .unwrap()
            .section,
        None,
        "the discarded pick reached the first note"
    );

    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// The Tag Names dialog commits all seven names or none, and what it commits
/// reaches the file.
#[test]
fn the_tag_names_dialog_commits_all_seven_or_none() {
    let (_ctx, mut app, dir) = unlocked("tags_rename_dialog");
    cmd_section_names(&mut app);
    assert_eq!(app.active_dialog, ActiveDialog::SectionNames);
    assert_eq!(
        app.section_names_buf.each_ref().map(String::as_str),
        crate::notes::model::DEFAULT_SECTION_NAMES
    );

    // A duplicate: refused, nothing changed, the dialog stays with the reason.
    app.section_names_buf[1] = "york".to_owned();
    apply_section_names(&mut app);
    assert_eq!(app.active_dialog, ActiveDialog::SectionNames);
    assert!(!app.dialog_error.is_empty());
    assert_eq!(
        app.vault.as_ref().unwrap().section_names.all(),
        crate::notes::model::DEFAULT_SECTION_NAMES
    );

    // Fixed: committed and saved, and the boxes are wiped on the way out.
    app.section_names_buf[1] = "Work".to_owned();
    apply_section_names(&mut app);
    assert_eq!(app.active_dialog, ActiveDialog::None);
    assert!(app.section_names_buf.iter().all(String::is_empty));
    let bytes = std::fs::read(dir.join(VAULT_FILE)).unwrap();
    let Ok(crate::vault::storage::UnlockResult::Real { payload, .. }) =
        decode_for_stress(PASS, &bytes)
    else {
        panic!("the vault on disk did not open")
    };
    assert_eq!(
        payload
            .section_names
            .name(crate::notes::model::Section::Orange),
        "Work"
    );

    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

// ── REL-04: the screen-capture setting, end to end ───────────────────────────

/// The capture setting as the file on disk has it.
fn capture_on_disk(dir: &std::path::Path) -> bool {
    let bytes = std::fs::read(dir.join(VAULT_FILE)).unwrap();
    let Ok(crate::vault::storage::UnlockResult::Real { payload, .. }) =
        decode_for_stress(PASS, &bytes)
    else {
        panic!("the vault on disk did not open")
    };
    payload.screen_capture_protection
}

/// `REL-04`, `N3`: the setting starts **on** — the fixture vault is built by
/// `VaultPayload::new`, as Create new vault builds one — Allow Screen Capture
/// turns it off through the real dialog, job and save, a wrong password changes
/// nothing — not the setting, not a byte of the file, so nothing was charged —
/// and Block Screen Capture turns it on again. Each submit wipes the typed
/// password.
///
/// Changed intentionally for `N3` (2026-12-15): until then the vault started
/// off and the test went on, wrong password, off. The same three steps now run
/// from the new default: off, wrong password, on.
#[test]
fn the_capture_setting_turns_on_and_off_through_the_password_dialog() {
    let (ctx, mut app, dir) = unlocked("s3_capture_toggle");
    assert!(
        app.capture_protection_wanted(),
        "a new vault starts with protection off"
    );
    assert!(capture_on_disk(&dir));

    // Off.
    cmd_capture_protection(&mut app, false);
    assert_eq!(app.active_dialog, ActiveDialog::DisableCapture);
    pass_str().clone_into(&mut app.capture_dialog_password);
    start_capture_job(&ctx, &mut app, false);
    assert!(
        app.capture_dialog_password.is_empty(),
        "the password outlived its submit"
    );
    app.settle_pending_job(&ctx);
    assert!(!app.capture_protection_wanted());
    assert!(
        !capture_on_disk(&dir),
        "the setting was not saved into the vault"
    );
    assert_eq!(
        app.active_dialog,
        ActiveDialog::None,
        "the dialog stayed open"
    );
    assert_eq!(app.status_message, crate::i18n::t().capture_state_off);

    // A wrong password: the dialog comes back with the TPM dialogs' sentence,
    // and the file — counter trailer included — is untouched.
    let before = std::fs::read(dir.join(VAULT_FILE)).unwrap();
    cmd_capture_protection(&mut app, true);
    assert_eq!(app.active_dialog, ActiveDialog::EnableCapture);
    "Wrong-Passw0rd!xyz".clone_into(&mut app.capture_dialog_password);
    start_capture_job(&ctx, &mut app, true);
    assert!(app.capture_dialog_password.is_empty());
    app.settle_pending_job(&ctx);
    assert_eq!(app.active_dialog, ActiveDialog::EnableCapture);
    assert_eq!(
        app.capture_dialog_error,
        crate::i18n::core_message(&crate::vault::error::UnlockFailure::Auth.prompt_message()),
        "a wrong password reads differently from the TPM dialogs"
    );
    assert!(
        !app.capture_protection_wanted(),
        "a wrong password changed the setting"
    );
    assert_eq!(
        std::fs::read(dir.join(VAULT_FILE)).unwrap(),
        before,
        "a wrong password wrote to the vault file"
    );

    // On again.
    pass_str().clone_into(&mut app.capture_dialog_password);
    start_capture_job(&ctx, &mut app, true);
    app.settle_pending_job(&ctx);
    assert!(app.capture_protection_wanted());
    assert!(capture_on_disk(&dir));
    assert_eq!(app.active_dialog, ActiveDialog::None);
    assert!(app.capture_dialog_error.is_empty());
    assert_eq!(app.status_message, crate::i18n::t().capture_state_on);

    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// Turns the open vault's setting to `on` through the real Settings door,
/// dialog, job and save, and checks it landed.
fn set_capture_through_settings(ctx: &egui::Context, app: &mut crate::app::App, on: bool) {
    cmd_capture_protection(app, on);
    pass_str().clone_into(&mut app.capture_dialog_password);
    start_capture_job(ctx, app, on);
    app.settle_pending_job(ctx);
    assert_eq!(app.capture_protection_wanted(), on);
    assert_eq!(app.active_dialog, ActiveDialog::None);
}

/// `N3`: turning protection off in Settings is the vault's, not the session's —
/// after a lock, a `Win+L` and a restart the vault opens with it off; and the
/// same holds for turning it back on.
///
/// Each reopening goes through the lock screen's Open vault button and decodes
/// the file on disk, so what is checked is what the vault holds, never a value
/// left in memory. "A restart" is a new `App` — nothing of the old one survives
/// it but the vault directory.
#[test]
fn the_capture_setting_persists_across_lock_win_l_and_restart() {
    let (ctx, mut app, dir) = unlocked("s3_capture_persists");
    assert!(
        app.capture_protection_wanted(),
        "a new vault starts with it off"
    );

    for on in [false, true] {
        set_capture_through_settings(&ctx, &mut app, on);
        assert_eq!(capture_on_disk(&dir), on);

        // Lock (Ctrl+L, the top bar's Lock): the vault leaves memory entirely.
        app.lock();
        assert!(app.vault.is_none());
        assert!(
            !app.capture_protection_wanted(),
            "nothing open, nothing wanted"
        );
        click_open_vault(&ctx, &mut app, pass_str());
        assert_eq!(
            app.screen,
            crate::app::AppScreen::Main,
            "{}",
            app.lock_error
        );
        assert_eq!(app.capture_protection_wanted(), on, "after a lock");

        // Win+L: the session-lock signal, routed as production routes it.
        crate::security::session_lock::signal_session_lock_for_test();
        assert!(app.lock_if_session_locked(), "Win+L did not lock the vault");
        assert!(app.vault.is_none());
        click_open_vault(&ctx, &mut app, pass_str());
        assert_eq!(
            app.screen,
            crate::app::AppScreen::Main,
            "{}",
            app.lock_error
        );
        assert_eq!(app.capture_protection_wanted(), on, "after Win+L");

        // Restart: a new process's App, the same vault directory.
        app.lock();
        drop(app);
        app = crate::app::App::with_context(&ctx, None);
        click_open_vault(&ctx, &mut app, pass_str());
        assert_eq!(
            app.screen,
            crate::app::AppScreen::Main,
            "{}",
            app.lock_error
        );
        assert_eq!(app.capture_protection_wanted(), on, "after a restart");
    }

    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// `REL-04`: a save that does not land leaves the setting as it was — in the
/// open payload and in the "not on disk" flag — and says so in the dialog,
/// which stays open.
///
/// Changed intentionally for `N3` (2026-12-15): the vault now starts with
/// protection on, so the change that fails to save is turning it **off** — the
/// direction in which a lost save would matter most, since the window would be
/// left capturable for a setting the file does not hold.
#[test]
fn a_capture_setting_that_cannot_be_saved_is_left_unchanged() {
    let (ctx, mut app, dir) = unlocked("s3_capture_unsaved");
    assert!(app.capture_protection_wanted());
    let unsaved_before = app.unsaved_on_disk;
    cmd_capture_protection(&mut app, false);
    pass_str().clone_into(&mut app.capture_dialog_password);
    start_capture_job(&ctx, &mut app, false);
    // The job has its copy of the bytes; the save after it finds no file. The
    // session's file lock goes first — on Windows it is an exclusive share
    // mode and the file cannot be removed under it (the first CI run of this
    // test failed there with "being used by another process"); `persist_vault`
    // drops it the same way before every write. As the two tag tests above.
    drop(app.take_vault_file_lock());
    std::fs::remove_file(dir.join(VAULT_FILE)).unwrap();
    app.settle_pending_job(&ctx);

    assert!(
        app.capture_protection_wanted(),
        "a setting that reached no disk is in effect"
    );
    assert_eq!(app.unsaved_on_disk, unsaved_before);
    assert_eq!(app.active_dialog, ActiveDialog::DisableCapture);
    assert_eq!(app.capture_dialog_error, crate::i18n::t().capture_not_saved);

    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

// ── `BUG-27`, `BUG-35`: the saves made with nobody there ─────────────────────

/// One pass of `App::logic` as eframe runs it, and what it asked of the window.
///
/// `logic` is the half of a frame that also runs on a minimised window, and the
/// half the hook on the window procedure runs when Windows reports something
/// about the session.
fn logic_pass(ctx: &egui::Context, app: &mut crate::app::App) -> Vec<egui::ViewportCommand> {
    let mut frame = eframe::Frame::_new_kittest();
    let output = crate::app::settled(ctx.run_ui(egui::RawInput::default(), |ui| {
        eframe::App::logic(app, ui.ctx(), &mut frame);
    }));
    output
        .viewport_output
        .get(&egui::ViewportId::ROOT)
        .map(|v| v.commands.clone())
        .unwrap_or_default()
}

/// The title and the text of the first note in the vault on disk, read under
/// `password`.
fn note_on_disk(dir: &std::path::Path, password: &[u8]) -> (String, String) {
    let bytes = std::fs::read(dir.join(VAULT_FILE)).unwrap();
    let Ok(crate::vault::storage::UnlockResult::Real { payload, .. }) =
        decode_for_stress(password, &bytes)
    else {
        panic!("the vault on disk did not open")
    };
    (
        payload.notes[0].title.clone(),
        payload.notes[0].content.clone(),
    )
}

/// Opens the first note in the editor and types `text` over its content.
fn edit_the_first_note(app: &mut crate::app::App, text: &str) {
    let id = app.vault.as_ref().unwrap().notes[0].id;
    select_note_now(app, id);
    cmd_edit(app);
    text.clone_into(&mut app.edit_buffer);
    assert!(app.has_unsaved_changes());
}

/// `BUG-27`: a shutdown, a restart or a sign-out with an edit in the editor
/// writes the edit, seals the vault and closes the window — in the one frame
/// Windows is waiting for.
#[test]
fn the_end_of_the_windows_session_saves_the_edit_and_closes() {
    let (ctx, mut app, dir) = unlocked("session_end_saves");
    edit_the_first_note(&mut app, "typed and not saved");
    assert!(
        logic_pass(&ctx, &mut app).is_empty() && app.vault.is_some(),
        "the session ended with nobody saying so"
    );

    crate::security::session_lock::signal_session_end_for_test();
    let commands = logic_pass(&ctx, &mut app);
    assert_eq!(note_on_disk(&dir, PASS).1, "typed and not saved");
    assert!(app.vault.is_none(), "the vault was left open");
    assert_eq!(app.screen, crate::app::AppScreen::Lock);
    assert!(
        commands.contains(&egui::ViewportCommand::Close),
        "the window was not closed: {commands:?}"
    );

    // Once: a session that did not end after all goes on being usable.
    assert!(!logic_pass(&ctx, &mut app).contains(&egui::ViewportCommand::Close));

    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// …with nothing open there is nothing to save, and the window still closes:
/// Windows asks an application it is updating to go away.
#[test]
fn the_end_of_the_windows_session_closes_a_locked_window() {
    let _dir = crate::platform::redirect_vault_dir("session_end_locked");
    let ctx = crate::app::test_context();
    let mut app = crate::app::App::with_context(&ctx, None);
    crate::security::session_lock::signal_session_end_for_test();
    assert!(logic_pass(&ctx, &mut app).contains(&egui::ViewportCommand::Close));
}

/// …with a password change on the worker, the change lands first and the edit is
/// written after it, under the new password: the job holds the vault until it
/// reports, and no later frame is coming to hear it.
#[test]
fn the_end_of_the_windows_session_waits_for_the_job_and_then_saves() {
    let (ctx, mut app, dir) = unlocked("session_end_with_a_job");
    edit_the_first_note(&mut app, "typed during the change");
    pass_str().clone_into(&mut app.change_pwd_current);
    OTHER.clone_into(&mut app.change_pwd_new);
    OTHER.clone_into(&mut app.change_pwd_confirm);
    apply_password_change(&ctx, &mut app).expect("the change is submitted");
    assert!(app.pending.is_some(), "the real job is out");

    crate::security::session_lock::signal_session_end_for_test();
    let commands = logic_pass(&ctx, &mut app);
    if app.pending.is_some() {
        // A machine slow enough to outlast the bounded wait: the lock is still
        // asked for, and completes when the job reports. Nothing was closed over
        // a write in flight.
        assert_eq!(app.screen, crate::app::AppScreen::Locking);
        assert!(!commands.contains(&egui::ViewportCommand::Close));
        app.settle_pending_job(&ctx);
    } else {
        assert!(commands.contains(&egui::ViewportCommand::Close));
    }
    assert!(app.vault.is_none());
    assert_eq!(
        note_on_disk(&dir, OTHER.as_bytes()).1,
        "typed during the change"
    );

    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// …and when the edit cannot be written, nothing is torn down and nothing is
/// closed: the same message closes one application for an update, with the user
/// still there to be told.
#[test]
fn the_end_of_the_windows_session_keeps_an_edit_it_cannot_write() {
    let (ctx, mut app, dir) = unlocked("session_end_unwritable");
    edit_the_first_note(&mut app, "nowhere to go");
    // The session's file lock first, as in the tests above.
    drop(app.take_vault_file_lock());
    std::fs::remove_file(dir.join(VAULT_FILE)).unwrap();

    crate::security::session_lock::signal_session_end_for_test();
    let commands = logic_pass(&ctx, &mut app);
    assert!(
        !commands.contains(&egui::ViewportCommand::Close),
        "the window was closed over an edit that is nowhere else"
    );
    assert!(app.vault.is_some());
    assert_eq!(app.edit_buffer, "nowhere to go");
    assert!(
        !app.status_message.is_empty(),
        "and nothing said why it is still open"
    );

    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// `BUG-26`: a window that ends without anybody closing it — eframe gives it up
/// when no graphics device can be had — leaves the edit in the vault.
#[test]
fn a_window_that_ends_on_its_own_saves_the_edit() {
    let (_ctx, mut app, dir) = unlocked("window_gone");
    edit_the_first_note(&mut app, "typed when the display went");
    eframe::App::on_exit(&mut app);
    assert_eq!(note_on_disk(&dir, PASS).1, "typed when the display went");

    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// …and one the user has left on purpose, told about the edit and pressing
/// Ctrl+Q again, does not write what they chose to leave behind.
#[test]
fn a_confirmed_quit_does_not_save_the_edit() {
    let (ctx, mut app, dir) = unlocked("quit_confirmed");
    let before = note_on_disk(&dir, PASS);
    edit_the_first_note(&mut app, "thrown away on purpose");
    cmd_quit(&ctx, &mut app);
    assert!(!app.quit_confirmed, "one press is only the question");
    // Read, and answered.
    app.quit_question.as_mut().unwrap().shown =
        std::time::Instant::now().checked_sub(QUIT_QUESTION_READ);
    cmd_quit(&ctx, &mut app);
    assert!(app.quit_confirmed);
    eframe::App::on_exit(&mut app);
    assert_eq!(note_on_disk(&dir, PASS), before);

    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// `BUG-35`: a title the vault refuses — an empty box, or the name of another
/// note — does not take the text with it when the vault locks itself. The note
/// keeps the title it had, and the lock screen says so.
#[test]
fn a_title_that_cannot_be_used_does_not_cost_the_text_at_a_lock() {
    for (what, title, why) in [
        (
            "an empty title",
            "   ",
            crate::notes::model::NoteError::TitleEmpty,
        ),
        (
            "another note's title",
            "second",
            crate::notes::model::NoteError::DuplicateTitle,
        ),
    ] {
        let (ctx, mut app, dir) = unlocked("lock_with_a_refused_title");
        app.vault
            .as_mut()
            .unwrap()
            .add_note([0xB2; 16], "Second", "x", 1)
            .unwrap();
        edit_the_first_note(&mut app, "an hour of typing");
        title.clone_into(&mut app.edit_title_buffer);

        // [Save] still stops: the user is there to correct the title.
        cmd_save(&mut app);
        assert!(app.edit_mode, "{what}: [Save] went through");
        assert_eq!(app.edit_title_buffer, title, "{what}: [Save] changed it");

        crate::security::session_lock::signal_session_lock_for_test();
        let _ = logic_pass(&ctx, &mut app);
        assert!(app.vault.is_none(), "{what}: the vault did not lock");
        assert_eq!(
            note_on_disk(&dir, PASS),
            ("Fixture A".to_owned(), "an hour of typing".to_owned()),
            "{what}: the text went with the title"
        );
        assert_eq!(
            app.lock_error,
            crate::i18n::fill(crate::i18n::t().lock_title_not_saved, &[("reason", &why)]),
            "{what}: nothing said what became of the title"
        );

        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }
}

// ── `BUG-47`: typing, and what acts on it, in one frame ──────────────────────

/// Hands `events` to the application at once, as a frame that took too long
/// finds them, and draws for as long as it asks for another frame straight away.
/// Returns what it asked of the window.
///
/// On Windows an open vault asks for the frames after which it says that its
/// window is not protected from capture (`BUG-36`): a test has no window.
fn all_at_once(
    ctx: &egui::Context,
    app: &mut crate::app::App,
    events: Vec<egui::Event>,
) -> Vec<egui::ViewportCommand> {
    let mut events = Some(events);
    let mut commands = Vec::new();
    for _ in 0..crate::security::screenshot::FRAMES_BEFORE_WARNING + 20 {
        let mut input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::Vec2::new(599.0, 414.0),
            )),
            focused: true,
            events: events.take().unwrap_or_default(),
            ..Default::default()
        };
        eframe::App::raw_input_hook(app, ctx, &mut input);
        let mut frame = eframe::Frame::_new_kittest();
        let output = crate::app::settled(ctx.run_ui(input, |ui| {
            eframe::App::logic(app, ui.ctx(), &mut frame);
            eframe::App::ui(app, ui, &mut frame);
        }));
        let window = &output.viewport_output[&egui::ViewportId::ROOT];
        commands.extend(window.commands.iter().cloned());
        if !window.repaint_delay.is_zero() {
            return commands;
        }
    }
    panic!("the window never came to rest")
}

fn text(text: &str) -> egui::Event {
    egui::Event::Text(text.to_owned())
}

fn press(key: egui::Key, modifiers: egui::Modifiers) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: Some(key),
        pressed: true,
        repeat: false,
        modifiers,
    }
}

fn click(at: (f32, f32)) -> [egui::Event; 3] {
    let pos = egui::Pos2::from(at);
    let button = |pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    [egui::Event::PointerMoved(pos), button(true), button(false)]
}

/// In the text of the note, below its last line.
const IN_THE_TEXT: (f32, f32) = (400.0, 250.0);

/// The first note open in the editor, with the cursor behind its last character
/// and nothing to save.
fn at_the_end_of_the_note(label: &str) -> (egui::Context, crate::app::App, std::path::PathBuf) {
    let (ctx, mut app, dir) = unlocked(label);
    let id = app.vault.as_ref().unwrap().notes[0].id;
    select_note_now(&mut app, id);
    cmd_edit(&mut app);
    all_at_once(&ctx, &mut app, Vec::new());
    all_at_once(&ctx, &mut app, click(IN_THE_TEXT).into());
    assert!(app.edit_mode && !app.has_unsaved_changes());
    (ctx, app, dir)
}

/// `BUG-47`: the last letters before a save are in what is saved. Found on a
/// real Windows whose frames took longer than typing "0" and pressing Ctrl+S:
/// the note was written without the "0", and the status bar said "Saved".
#[test]
fn what_was_typed_just_before_a_save_is_saved() {
    let ctrl = egui::Modifiers::CTRL;
    let save_button: Vec<egui::Event> = click((102.0, 41.0)).into();
    for (what, then) in [
        ("Ctrl+S", vec![press(egui::Key::S, ctrl)]),
        ("[Save]", save_button),
        ("Ctrl+L", vec![press(egui::Key::L, ctrl)]),
    ] {
        let (ctx, mut app, dir) = at_the_end_of_the_note("typed_just_before_a_save");
        let mut events = vec![text(" and"), text(" more")];
        events.extend(then);
        all_at_once(&ctx, &mut app, events);
        assert_eq!(
            note_on_disk(&dir, PASS).1,
            "stress fixture and more",
            "{what} saved the note without the letters typed before it"
        );
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }
}

/// …and the ways to leave a note ask about them.
#[test]
fn what_was_typed_just_before_leaving_is_asked_about() {
    let ctrl = egui::Modifiers::CTRL;

    let (ctx, mut app, dir) = at_the_end_of_the_note("typed_just_before_leaving");
    let commands = all_at_once(&ctx, &mut app, vec![text("!"), press(egui::Key::Q, ctrl)]);
    assert!(
        !commands.contains(&egui::ViewportCommand::Close),
        "Ctrl+Q closed the window over a letter typed just before it"
    );
    assert!(app.quit_question.is_some());

    // Escape takes the focus from the text, and nothing else.
    all_at_once(
        &ctx,
        &mut app,
        vec![text("?"), press(egui::Key::Escape, egui::Modifiers::NONE)],
    );
    assert_eq!(app.edit_buffer, "stress fixture!?");
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());

    // Another note, picked in the list.
    let (ctx, mut app, dir) = at_the_end_of_the_note("typed_just_before_another_note");
    app.vault
        .as_mut()
        .unwrap()
        .add_note([0xB2; 16], "Second", "x", 1)
        .unwrap();
    all_at_once(&ctx, &mut app, Vec::new());
    let mut events = vec![text("!")];
    events.extend(click((41.0, 95.0)));
    all_at_once(&ctx, &mut app, events);
    assert!(
        matches!(
            app.active_dialog,
            ActiveDialog::UnsavedChangesConfirm { .. }
        ),
        "another note took the place of a letter typed just before it: {:?}",
        app.active_dialog
    );
    assert_eq!(app.edit_buffer, "stress fixture!");
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// `BUG-55`: …and so does the `✕`, which is looked at before anything is drawn. A
/// letter that came in the same frame is asked about, also when the window was
/// minimised before a frame had drawn it.
#[test]
fn what_was_typed_right_before_the_close_button_is_asked_about() {
    use egui::ViewportCommand::{CancelClose, Close, Minimized};

    // The frames of eframe: a close that no frame takes back ends the program, and
    // one the program asks for comes in the frame after. A minimised window draws
    // nothing, and what it was given comes again in front of the next frame's.
    fn close(
        ctx: &egui::Context,
        app: &mut crate::app::App,
        mut events: Vec<egui::Event>,
        mut minimized: bool,
    ) -> bool {
        let mut closing = true;
        while closing {
            let viewport = egui::ViewportInfo {
                events: vec![egui::ViewportEvent::Close],
                minimized: Some(minimized),
                ..Default::default()
            };
            let mut input = egui::RawInput {
                viewports: std::iter::once((egui::ViewportId::ROOT, viewport)).collect(),
                events: std::mem::take(&mut events),
                ..Default::default()
            };
            eframe::App::raw_input_hook(app, ctx, &mut input);
            let mut frame = eframe::Frame::_new_kittest();
            let commands = if minimized {
                events.clone_from(&input.events);
                ctx.run_logic(&input, |ctx| eframe::App::logic(app, ctx, &mut frame))
                    .viewport_commands
                    .remove(&egui::ViewportId::ROOT)
                    .unwrap_or_default()
            } else {
                let output = crate::app::settled(ctx.run_ui(input, |ui| {
                    eframe::App::logic(app, ui.ctx(), &mut frame);
                    eframe::App::ui(app, ui, &mut frame);
                }));
                output.viewport_output[&egui::ViewportId::ROOT]
                    .commands
                    .clone()
            };
            if !commands.contains(&CancelClose) {
                return true;
            }
            minimized &= !commands.contains(&Minimized(false));
            closing = commands.contains(&Close);
        }
        assert!(!minimized, "the question is in a window nobody can see");
        false
    }

    for minimized in [false, true] {
        let (ctx, mut app, dir) = at_the_end_of_the_note("typed_right_before_the_close_button");
        assert!(
            !close(&ctx, &mut app, vec![text("!")], minimized),
            "the window closed over a letter typed just before it"
        );
        assert_eq!(app.edit_buffer, "stress fixture!");
        assert!(app.quit_question.is_some());
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());

        // Input that changes nothing leaves nothing to ask about.
        let (ctx, mut app, dir) = at_the_end_of_the_note("moved_right_before_the_close_button");
        let left = press(egui::Key::ArrowLeft, egui::Modifiers::NONE);
        assert!(close(&ctx, &mut app, vec![left], minimized));
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }
}

/// The other way round: what is typed right after a shortcut or Tab is for the
/// field that got the focus from it.
#[test]
fn what_is_typed_right_after_goes_to_the_next_field() {
    let (ctx, mut app, dir) = at_the_end_of_the_note("typed_right_after");
    all_at_once(
        &ctx,
        &mut app,
        vec![press(egui::Key::N, egui::Modifiers::CTRL), text("Shopping")],
    );
    assert_eq!(app.active_dialog, ActiveDialog::NewNote);
    assert_eq!(app.new_note_title, "Shopping");
    assert_eq!(app.edit_buffer, "stress fixture");
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());

    // The screen a first start shows: a name, a password.
    let dir = crate::platform::redirect_vault_dir("typed_right_after_tab");
    let ctx = crate::app::test_context();
    let mut app = crate::app::App::with_context(&ctx, None);
    all_at_once(&ctx, &mut app, Vec::new());
    all_at_once(&ctx, &mut app, click((280.0, 100.0)).into());
    all_at_once(
        &ctx,
        &mut app,
        vec![
            text("Home"),
            press(egui::Key::Tab, egui::Modifiers::NONE),
            text("Correct-Horse-9!"),
        ],
    );
    assert_eq!(app.vault_name_input, "Home");
    assert_eq!(app.password_input, "Correct-Horse-9!");
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// `BUG-48`: a caret stands still, on the screen, five seconds after the last key
/// or click, and the window asks for nothing more. Another key, and it blinks.
#[test]
fn a_caret_nobody_types_at_comes_to_rest() {
    /// Draws the frames the application asks for from `from` on, on a screen of
    /// 60 Hz, until it wants none for a minute's countdown or longer. Returns how
    /// many there were and when the last one was.
    fn until_rest(
        ctx: &egui::Context,
        app: &mut crate::app::App,
        from: f64,
        events: Vec<egui::Event>,
    ) -> (u32, f64) {
        let mut events = Some(events);
        let mut now = from;
        for drawn in 1..1000 {
            let mut input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::Vec2::new(599.0, 414.0),
                )),
                focused: true,
                time: Some(now),
                events: events.take().unwrap_or_default(),
                ..Default::default()
            };
            eframe::App::raw_input_hook(app, ctx, &mut input);
            let mut frame = eframe::Frame::_new_kittest();
            let output = crate::app::settled(ctx.run_ui(input, |ui| {
                eframe::App::logic(app, ui.ctx(), &mut frame);
                eframe::App::ui(app, ui, &mut frame);
            }));
            let delay = output.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
            if delay.as_secs_f64() > 1.0 {
                return (drawn, now);
            }
            now += delay.as_secs_f64().max(1.0 / 60.0);
        }
        panic!("the window never came to rest");
    }
    let blinks = |ctx: &egui::Context| ctx.global_style().visuals.text_cursor.blink;
    let rests = crate::ui::theme::CARET_BLINKS_FOR;

    // The text of a note.
    let (ctx, mut app, dir) = at_the_end_of_the_note("caret_comes_to_rest");
    for start in [100.0, 200.0] {
        let (frames, last) = until_rest(&ctx, &mut app, start, vec![text("a")]);
        assert!(!blinks(&ctx), "it rests in the half second it is not drawn");
        assert!(
            (start + rests..start + rests + 0.6).contains(&last),
            "the caret came to rest after {} seconds",
            last - start
        );
        assert!(
            (10..60).contains(&frames),
            "{frames} frames in five seconds of blinking"
        );
    }
    // Moving the pointer is not using the field.
    let moved = vec![egui::Event::PointerMoved(egui::Pos2::from(IN_THE_TEXT))];
    let (frames, _) = until_rest(&ctx, &mut app, 300.0, moved);
    assert!(frames < 5 && !blinks(&ctx), "{frames} frames for one move");
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());

    // Any other field: the name of a vault, on the screen a first start shows.
    let dir = crate::platform::redirect_vault_dir("caret_in_another_field");
    let ctx = crate::app::test_context();
    let mut app = crate::app::App::with_context(&ctx, None);
    all_at_once(&ctx, &mut app, Vec::new());
    let (_, last) = until_rest(&ctx, &mut app, 100.0, click((280.0, 100.0)).into());
    assert!(!blinks(&ctx) && last >= 100.0 + rests);
    until_rest(&ctx, &mut app, 200.0, vec![text("Home")]);
    assert_eq!(app.vault_name_input, "Home");
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

// ── `BUG-54`: a click, and what comes before its frame is drawn ──────────────

/// Two notes, the first one's editor open with `typed` in it.
fn typing_in_the_first_of_two_notes(
    label: &str,
    typed: &str,
) -> (egui::Context, crate::app::App, std::path::PathBuf) {
    let (ctx, mut app, dir) = at_the_end_of_the_note(label);
    app.vault
        .as_mut()
        .unwrap()
        .add_note([0xB2; 16], "Second", "second body", 1)
        .unwrap();
    all_at_once(&ctx, &mut app, Vec::new());
    if !typed.is_empty() {
        all_at_once(&ctx, &mut app, vec![text(typed)]);
    }
    (ctx, app, dir)
}

const FIRST_ROW: (f32, f32) = (41.0, 71.0);
const SECOND_ROW: (f32, f32) = (41.0, 95.0);

fn moved(to: (f32, f32)) -> egui::Event {
    egui::Event::PointerMoved(to.into())
}

/// `BUG-54`: egui answers for a whole frame from where the pointer is at its end. A
/// click and the way to somewhere else, come in one frame, acted on what lay there: a
/// click on a note opened the settings.
#[test]
fn a_click_acts_where_it_was_made() {
    for (what, then) in [
        ("the settings", (104.0, 14.0)),
        ("[Delete]", (170.0, 41.0)),
        ("the other note", FIRST_ROW),
        ("the text", IN_THE_TEXT),
    ] {
        let (ctx, mut app, dir) = typing_in_the_first_of_two_notes("a_click_and_on", "");
        let mut events: Vec<egui::Event> = click(SECOND_ROW).into();
        events.push(moved(then));
        all_at_once(&ctx, &mut app, events);
        assert_eq!(
            app.selected_note().map(|n| n.title.as_str()),
            Some("Second"),
            "a click on a note and on to {what}"
        );
        assert_eq!(app.active_dialog, ActiveDialog::None, "and on to {what}");
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    // Two clicks: the first one counts too.
    let (ctx, mut app, dir) = typing_in_the_first_of_two_notes("two_clicks", " and more");
    let mut events: Vec<egui::Event> = click((102.0, 41.0)).into();
    events.extend(click(SECOND_ROW));
    all_at_once(&ctx, &mut app, events);
    assert_eq!(note_on_disk(&dir, PASS).1, "stress fixture and more");
    assert_eq!(
        app.selected_note().map(|n| n.title.as_str()),
        Some("Second")
    );
    assert_eq!(app.active_dialog, ActiveDialog::None);
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// …and text drawn over with the mouse, or picked with Shift and a click, is selected:
/// what is typed next takes its place.
#[test]
fn text_is_selected_however_few_frames_it_took() {
    let button = |pos: (f32, f32), pressed, modifiers| egui::Event::PointerButton {
        pos: pos.into(),
        button: egui::PointerButton::Primary,
        pressed,
        modifiers,
    };
    let (from, to) = ((205.0, 66.0), (400.0, 66.0));
    let none = egui::Modifiers::NONE;
    let shift = egui::Modifiers::SHIFT;
    let drag = vec![
        moved(from),
        button(from, true, none),
        moved((230.0, 66.0)),
        moved(to),
        button(to, false, none),
    ];
    let mut with_shift: Vec<egui::Event> = click(from).into();
    with_shift.extend([
        egui::Event::ModifiersChanged(shift),
        moved(to),
        button(to, true, shift),
        button(to, false, shift),
        egui::Event::ModifiersChanged(none),
    ]);
    for (what, mut events) in [("a drag", drag), ("Shift and a click", with_shift)] {
        let (ctx, mut app, dir) = at_the_end_of_the_note("a_selection_in_one_frame");
        events.push(text("X"));
        all_at_once(&ctx, &mut app, events);
        assert_eq!(app.edit_buffer, "stress fX", "{what}");
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }
}

/// One frame of a window that was started `now` seconds ago.
///
/// Not the whole of `App::ui`: its last step writes a copy to the clipboard, on
/// Windows by itself, and then it is gone from the output (`M-03`).
fn frame_at_time(
    ctx: &egui::Context,
    app: &mut crate::app::App,
    now: f64,
    events: Vec<egui::Event>,
) -> egui::FullOutput {
    let mut input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::Vec2::new(599.0, 414.0),
        )),
        focused: true,
        time: Some(now),
        events,
        ..Default::default()
    };
    eframe::App::raw_input_hook(app, ctx, &mut input);
    let mut frame = eframe::Frame::_new_kittest();
    crate::app::settled(ctx.run_ui(input, |ui| {
        eframe::App::logic(app, ui.ctx(), &mut frame);
        app.waiting_input.drawn(ui.ctx());
        app.show_current_screen(ui);
    }))
}

/// `BUG-54`: egui takes a press of more than 0.8 seconds for no click at all, and one
/// long frame makes one of any. Seen on Windows 11 with a busy processor: a click on a
/// note did nothing.
#[test]
fn a_click_counts_however_long_it_took() {
    for took in [0.05, 0.9, 5.0, 60.0] {
        let (ctx, mut app, dir) = typing_in_the_first_of_two_notes("a_long_click", "");
        let [over, down, up] = click(SECOND_ROW);
        let _ = frame_at_time(&ctx, &mut app, 1000.0, vec![over, down]);
        // Frames in between change nothing.
        let _ = frame_at_time(&ctx, &mut app, 1000.0 + took / 2.0, Vec::new());
        let _ = frame_at_time(&ctx, &mut app, 1000.0 + took, vec![up]);
        assert_eq!(
            app.selected_note().map(|n| n.title.as_str()),
            Some("Second"),
            "a click of {took} seconds"
        );
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }
}

/// A finger on a touch screen, as `egui-winit` tells egui about it.
fn finger(phase: egui::TouchPhase, at: (f32, f32)) -> Vec<egui::Event> {
    let pos = egui::Pos2::from(at);
    let touch = egui::Event::Touch {
        device_id: egui::TouchDeviceId(0),
        id: egui::TouchId(0),
        phase,
        pos,
        force: None,
    };
    let [over, down, up] = click(at);
    match phase {
        egui::TouchPhase::Start => vec![touch, over, down],
        egui::TouchPhase::Move => vec![touch, over],
        egui::TouchPhase::End => vec![touch, up, egui::Event::PointerGone],
        egui::TouchPhase::Cancel => vec![touch, egui::Event::PointerGone],
    }
}

/// Where `label` is written in what `output` paints.
fn where_it_says(output: &egui::FullOutput, label: &str) -> Option<(f32, f32)> {
    output
        .shapes
        .iter()
        .find_map(|clipped| match &clipped.shape {
            egui::Shape::Text(shape) if shape.galley.text() == label => {
                Some(shape.visual_bounding_rect().center().into())
            }
            _ => None,
        })
}

/// A finger held down on the text at `at` opens its menu, lifting it leaves the menu
/// open, and a tap on [Copy], drawn late as it is, copies. Returns what.
fn copied_with_a_finger(
    ctx: &egui::Context,
    app: &mut crate::app::App,
    from: f64,
    at: (f32, f32),
) -> String {
    use egui::TouchPhase::{End, Start};

    let label = crate::i18n::t().menu_copy;
    let _ = frame_at_time(ctx, app, from, finger(Start, at));
    let output = frame_at_time(ctx, app, from + 0.5, Vec::new());
    assert!(where_it_says(&output, label).is_none(), "open too early");
    let mut copy = None;
    for later in [0.9, 1.0, 3.0] {
        let output = frame_at_time(ctx, app, from + later, Vec::new());
        copy = where_it_says(&output, label);
    }
    let copy = copy.expect("a finger held down opened no menu");
    let _ = frame_at_time(ctx, app, from + 3.1, finger(End, at));
    let output = frame_at_time(ctx, app, from + 3.2, Vec::new());
    assert_eq!(where_it_says(&output, label), Some(copy), "it closed again");

    let _ = frame_at_time(ctx, app, from + 5.0, finger(Start, copy));
    let output = frame_at_time(ctx, app, from + 6.5, finger(End, copy));
    let copied = crate::app::copied_text_of(&output.platform_output);
    let output = frame_at_time(ctx, app, from + 6.6, Vec::new());
    assert!(
        where_it_says(&output, label).is_none(),
        "the menu stayed open"
    );
    copied
}

/// `BUG-56`: on a touch screen the menu of the text opens from a finger held down, and
/// [Copy] in it copied nothing. It copies what is selected, or the whole note, whether
/// the note is being edited or read.
#[test]
fn a_finger_held_down_copies_from_the_menu_of_the_text() {
    let (ctx, mut app, dir) = at_the_end_of_the_note("a_long_touch");
    assert_eq!(
        copied_with_a_finger(&ctx, &mut app, 100.0, IN_THE_TEXT),
        "stress fixture"
    );
    // What is selected: a tap into the text, and the finger drawn over it. A second
    // time it is the whole note, since the finger of the first took the selection away.
    let mut now = 200.0;
    for (phase, at) in [
        (egui::TouchPhase::Start, IN_THE_TEXT),
        (egui::TouchPhase::End, IN_THE_TEXT),
        (egui::TouchPhase::Start, (205.0, 66.0)),
        (egui::TouchPhase::Move, (400.0, 66.0)),
        (egui::TouchPhase::End, (400.0, 66.0)),
    ] {
        let _ = frame_at_time(&ctx, &mut app, now, finger(phase, at));
        // The frame egui asks for after every event.
        let _ = frame_at_time(&ctx, &mut app, now + 0.05, Vec::new());
        now += 0.1;
    }
    assert_eq!(
        copied_with_a_finger(&ctx, &mut app, 210.0, (215.0, 66.0)),
        "ixture"
    );
    assert_eq!(
        copied_with_a_finger(&ctx, &mut app, 220.0, (215.0, 66.0)),
        "stress fixture"
    );

    cmd_save(&mut app);
    assert!(!app.edit_mode);
    assert_eq!(
        copied_with_a_finger(&ctx, &mut app, 300.0, IN_THE_TEXT),
        "stress fixture"
    );
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

// ── The last check before the release: leaving, and locks with a job out ─────

/// One frame as eframe runs it, with the `✕` pressed in it or not: a window on the
/// screen runs both halves of the application, a minimised one `App::logic` alone.
/// Returns what it asked of the window.
fn window_frame(
    ctx: &egui::Context,
    app: &mut crate::app::App,
    close: bool,
    minimized: bool,
) -> Vec<egui::ViewportCommand> {
    let viewport = egui::ViewportInfo {
        events: close
            .then_some(egui::ViewportEvent::Close)
            .into_iter()
            .collect(),
        minimized: Some(minimized),
        ..Default::default()
    };
    let mut input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::Vec2::new(599.0, 414.0),
        )),
        viewports: std::iter::once((egui::ViewportId::ROOT, viewport)).collect(),
        focused: !minimized,
        ..Default::default()
    };
    eframe::App::raw_input_hook(app, ctx, &mut input);
    let mut frame = eframe::Frame::_new_kittest();
    if minimized {
        return ctx
            .run_logic(&input, |ctx| eframe::App::logic(app, ctx, &mut frame))
            .viewport_commands
            .remove(&egui::ViewportId::ROOT)
            .unwrap_or_default();
    }
    let output = crate::app::settled(ctx.run_ui(input, |ui| {
        eframe::App::logic(app, ui.ctx(), &mut frame);
        eframe::App::ui(app, ui, &mut frame);
    }));
    output.viewport_output[&egui::ViewportId::ROOT]
        .commands
        .clone()
}

/// Whether an operation is still out. Not for ever: an outcome that nobody takes in has
/// to fail the test, not hang it.
fn still_out(app: &crate::app::App, since: std::time::Instant) -> bool {
    assert!(
        since.elapsed() < std::time::Duration::from_mins(1),
        "nobody took in what the operation had found"
    );
    std::thread::sleep(std::time::Duration::from_millis(5));
    app.pending.is_some()
}

/// Lets `secs` seconds pass over the question that is on the screen.
fn the_question_is_read_for(app: &mut crate::app::App, secs: f32) {
    let shown = app
        .quit_question
        .as_mut()
        .and_then(|question| question.shown.as_mut())
        .expect("no question is on the screen");
    *shown = shown
        .checked_sub(std::time::Duration::from_secs_f32(secs))
        .expect("this machine has been up for longer than that");
}

/// Windows refuses the capture protection of a process without a window. The one
/// warning about that would take the question's place in the status bar, in whichever
/// frame it falls due.
fn only_the_question_speaks(app: &mut crate::app::App) {
    app.vault.as_mut().unwrap().screen_capture_protection = false;
}

/// `BUG-60`: Ctrl+S is what the question names first, and it can fail. The reason
/// takes the question's place in the status bar, and the next Ctrl+Q still counted as
/// the answer to a question that was gone: it closed the window over the edits.
#[test]
fn a_save_that_failed_ends_the_question_about_leaving() {
    use egui::ViewportCommand::Close;

    let ctrl = egui::Modifiers::CTRL;
    for in_one_frame in [false, true] {
        let (ctx, mut app, dir) = unlocked("quit_after_a_failed_save");
        edit_the_first_note(&mut app, "nowhere to go");
        only_the_question_speaks(&mut app);
        // The session's file lock first, as in the tests above.
        drop(app.take_vault_file_lock());
        std::fs::remove_file(dir.join(VAULT_FILE)).unwrap();

        let save = press(egui::Key::S, ctrl);
        let quit = press(egui::Key::Q, ctrl);
        assert!(!all_at_once(&ctx, &mut app, vec![quit.clone()]).contains(&Close));
        assert_eq!(app.status_message, t().status_unsaved_quit);
        the_question_is_read_for(&mut app, 2.0);
        let commands = if in_one_frame {
            all_at_once(&ctx, &mut app, vec![save, quit])
        } else {
            all_at_once(&ctx, &mut app, vec![save]);
            assert_ne!(app.status_message, t().status_unsaved_quit);
            all_at_once(&ctx, &mut app, vec![quit])
        };
        assert!(
            !commands.contains(&Close),
            "the window closed over a save that had just failed"
        );
        assert!(app.has_unsaved_changes() && !app.quit_confirmed);
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }
}

/// …and so does anything else that leaves nobody able to read it: another message in
/// the status bar, and a window minimised since. Its text goes with it, and the next
/// press asks again.
#[test]
fn a_question_that_cannot_be_read_any_more_is_asked_again() {
    use egui::ViewportCommand::CancelClose;

    for minimised in [false, true] {
        let (ctx, mut app, dir) = unlocked("question_out_of_sight");
        edit_the_first_note(&mut app, "still unsaved");
        only_the_question_speaks(&mut app);
        assert!(window_frame(&ctx, &mut app, true, false).contains(&CancelClose));
        assert_eq!(app.status_message, t().status_unsaved_quit);
        window_frame(&ctx, &mut app, false, false);
        the_question_is_read_for(&mut app, 2.0);

        if minimised {
            window_frame(&ctx, &mut app, false, true);
            assert!(app.status_message.is_empty(), "{}", app.status_message);
        } else {
            app.set_status_for(t().status_unsaved_before_backup, 5.0);
            window_frame(&ctx, &mut app, false, false);
            assert_eq!(app.status_message, t().status_unsaved_before_backup);
        }
        assert!(
            window_frame(&ctx, &mut app, true, false).contains(&CancelClose),
            "minimised: {minimised}: the answer to a question nobody could see"
        );
        assert_eq!(app.status_message, t().status_unsaved_quit);
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }
}

/// A backup of the vault that is open, on its way to `dest`.
fn a_backup_job(app: &crate::app::App, dest: &std::path::Path) -> crate::jobs::Job {
    crate::jobs::Job::Backup {
        payload: Box::new(fixture_a_payload()),
        vault_uuid: app.vault_uuid.unwrap(),
        vault_name: app.vault_name.clone(),
        password: zeroize::Zeroizing::new(BACKUP_PW.to_owned()),
        recovery_code: crate::crypto::recovery_code::RecoveryCode::generate().unwrap(),
        dest: dest.to_owned(),
    }
}

/// `BUG-61`: the `✕` pressed over an operation on the vault waits for it, as a lock
/// does, and then closes the window. It used to end the program at once: the backup
/// somebody had just made was nowhere, and nothing had said so.
#[test]
fn the_close_button_waits_for_the_operation_on_the_vault() {
    use egui::ViewportCommand::{CancelClose, Close};

    for minimized in [false, true] {
        let (ctx, mut app, dir) = unlocked("close_over_a_backup");
        let dest = dir.parent().unwrap().join("made.agamemlock");
        let job = a_backup_job(&app, &dest);
        app.pending = Some(crate::jobs::spawn(&ctx, job, None));

        let commands = window_frame(&ctx, &mut app, true, minimized);
        assert!(
            commands.contains(&CancelClose),
            "minimised: {minimized}: the window closed over the backup"
        );
        assert_eq!(app.screen, crate::app::AppScreen::Locking);

        let mut commands = Vec::new();
        let since = std::time::Instant::now();
        while still_out(&app, since) {
            assert!(!commands.contains(&Close), "closed before the backup ended");
            commands = window_frame(&ctx, &mut app, false, minimized);
        }
        assert!(
            commands.contains(&Close),
            "minimised: {minimized}: the window stayed: {}",
            app.lock_error
        );
        assert!(dest.exists(), "there is no backup");
        assert!(app.vault.is_none(), "the vault was left open");
        assert!(!window_frame(&ctx, &mut app, true, minimized).contains(&CancelClose));
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }
}

/// …if it went well. Otherwise the window stays, in front, with what went wrong.
#[test]
fn a_window_that_was_to_close_says_what_went_wrong() {
    use egui::ViewportCommand::{CancelClose, Close, Focus, Minimized};

    for minimized in [false, true] {
        let (ctx, mut app, dir) = unlocked("close_over_a_failure");
        let (tx, rx) = std::sync::mpsc::channel();
        app.pending = Some(crate::jobs::Pending::for_test(
            crate::jobs::Kind::Backup,
            rx,
        ));
        assert!(window_frame(&ctx, &mut app, true, minimized).contains(&CancelClose));
        tx.send(crate::jobs::Outcome::Backup(Err("the disk is full".into())))
            .unwrap();
        let commands = window_frame(&ctx, &mut app, false, minimized);
        assert!(!commands.contains(&Close), "closed over a failure");
        assert!(commands.contains(&Focus));
        assert_eq!(commands.contains(&Minimized(false)), minimized);
        assert_eq!(app.screen, crate::app::AppScreen::Lock);
        assert!(
            app.lock_error.contains("the disk is full"),
            "{}",
            app.lock_error
        );
        // Told, the user leaves with one press.
        assert!(!window_frame(&ctx, &mut app, true, false).contains(&CancelClose));
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }
}

/// …and it need not be waited for: a press after the screen that says so could be read
/// closes the window at once, a double click does not (`BUG-55`).
#[test]
fn a_second_press_does_not_wait_for_the_operation() {
    use egui::ViewportCommand::CancelClose;

    let (ctx, mut app, dir) = unlocked("close_at_once");
    let (_tx, rx) = std::sync::mpsc::channel();
    app.pending = Some(crate::jobs::Pending::for_test(
        crate::jobs::Kind::Backup,
        rx,
    ));
    let refused =
        |app: &mut crate::app::App| window_frame(&ctx, app, true, false).contains(&CancelClose);
    assert!(refused(&mut app));
    assert!(refused(&mut app), "the second click of a double click");
    window_frame(&ctx, &mut app, false, false);
    the_question_is_read_for(&mut app, 0.6);
    assert!(refused(&mut app), "after 0.6 seconds");
    window_frame(&ctx, &mut app, false, false);
    the_question_is_read_for(&mut app, 30.0);
    assert!(!refused(&mut app), "it can be left whenever that is wanted");
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// …unless a text would go with it. A lock over an operation saves the edits after
/// it: the `✕` waits for that as well, however often it is pressed. The question about
/// them used to be asked on a screen that did not show it.
#[test]
fn the_close_button_waits_for_the_edits_a_lock_is_to_save() {
    use egui::ViewportCommand::{CancelClose, Close};

    let (ctx, mut app, dir) = unlocked("close_over_a_lock");
    edit_the_first_note(&mut app, "typed before the lock");
    let (tx, rx) = std::sync::mpsc::channel();
    app.pending = Some(crate::jobs::Pending::for_test(
        crate::jobs::Kind::Backup,
        rx,
    ));
    cmd_lock_with_save(&mut app);
    for _ in 0..3 {
        assert!(window_frame(&ctx, &mut app, true, false).contains(&CancelClose));
        window_frame(&ctx, &mut app, false, false);
        the_question_is_read_for(&mut app, 2.0);
    }
    assert!(app.has_unsaved_changes() && !app.quit_confirmed);

    tx.send(crate::jobs::Outcome::Backup(Ok(()))).unwrap();
    assert!(window_frame(&ctx, &mut app, false, false).contains(&Close));
    assert_eq!(note_on_disk(&dir, PASS).1, "typed before the lock");
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// …but not for an operation that hangs: nothing can be saved while it is out, and a
/// window has to close some time.
#[test]
fn an_operation_that_hangs_does_not_keep_the_window_for_ever() {
    use egui::ViewportCommand::CancelClose;

    let (ctx, mut app, dir) = unlocked("close_over_a_hang");
    edit_the_first_note(&mut app, "cannot be saved");
    let (_tx, rx) = std::sync::mpsc::channel();
    app.pending = Some(crate::jobs::Pending::for_test(
        crate::jobs::Kind::EnableTpm,
        rx,
    ));
    app.request_lock(true);
    assert!(window_frame(&ctx, &mut app, true, false).contains(&CancelClose));
    window_frame(&ctx, &mut app, false, false);
    the_question_is_read_for(&mut app, 25.0);
    assert!(window_frame(&ctx, &mut app, true, false).contains(&CancelClose));
    window_frame(&ctx, &mut app, false, false);
    the_question_is_read_for(&mut app, 31.0);
    assert!(!window_frame(&ctx, &mut app, true, false).contains(&CancelClose));
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// `BUG-26`: a window that eframe has given up saves the edits on its way out, and it
/// waits for an operation that is out before it does (F-01). A password change that
/// ended after that save found the vault written once more under the old password.
#[test]
fn the_way_out_waits_for_the_operation_before_it_saves() {
    let (_ctx, mut app, dir) = unlocked("exit_over_an_operation");
    edit_the_first_note(&mut app, "typed before the window went");
    let (tx, rx) = std::sync::mpsc::channel();
    app.pending = Some(crate::jobs::Pending::for_test(
        crate::jobs::Kind::Backup,
        rx,
    ));
    let before = note_on_disk(&dir, PASS);
    let disk = dir.clone();
    let worker = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(200));
        let saved_meanwhile = note_on_disk(&disk, PASS) != before;
        tx.send(crate::jobs::Outcome::Backup(Ok(()))).unwrap();
        saved_meanwhile
    });
    eframe::App::on_exit(&mut app);
    assert!(!worker.join().unwrap(), "saved with the operation out");
    assert_eq!(note_on_disk(&dir, PASS).1, "typed before the window went");
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// …and text the user has chosen to leave behind is left behind.
#[test]
fn edits_given_up_are_not_saved_by_the_wait_for_an_operation() {
    use egui::ViewportCommand::{CancelClose, Close};

    let (ctx, mut app, dir) = unlocked("close_over_a_job_and_edits");
    let before = note_on_disk(&dir, PASS);
    edit_the_first_note(&mut app, "thrown away on purpose");
    let (tx, rx) = std::sync::mpsc::channel();
    app.pending = Some(crate::jobs::Pending::for_test(
        crate::jobs::Kind::Backup,
        rx,
    ));
    assert!(window_frame(&ctx, &mut app, true, false).contains(&CancelClose));
    assert_eq!(
        app.screen,
        crate::app::AppScreen::Main,
        "the question first"
    );
    window_frame(&ctx, &mut app, false, false);
    the_question_is_read_for(&mut app, 2.0);
    assert!(window_frame(&ctx, &mut app, true, false).contains(&CancelClose));
    assert_eq!(app.screen, crate::app::AppScreen::Locking);

    tx.send(crate::jobs::Outcome::Backup(Ok(()))).unwrap();
    assert!(window_frame(&ctx, &mut app, false, false).contains(&Close));
    assert_eq!(note_on_disk(&dir, PASS), before);
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// `BUG-62`: Exchange → Send with unsaved edits is refused, as a backup is. The file
/// holds the note as it was saved last: the sender read one text and the recipient
/// got another, and nothing said so.
#[test]
fn a_note_with_unsaved_edits_is_not_sent() {
    let (_ctx, mut app, dir) = unlocked("send_over_edits");
    edit_the_first_note(&mut app, "the text on the screen");
    apply_topbar_action(&mut app, TopbarAction::Send);
    assert_eq!(app.active_dialog, ActiveDialog::None);
    assert_eq!(app.status_message, t().status_unsaved_before_send);

    cmd_save(&mut app);
    apply_topbar_action(&mut app, TopbarAction::Send);
    assert_eq!(app.active_dialog, ActiveDialog::SecureSend);
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// `SEC-07`: `Win+L` while the password is still being checked. There was no vault to
/// seal yet, so the event was spent, and the vault opened a second later in a session
/// that was locked: it stood open until the auto-lock.
#[test]
fn win_l_reaches_a_vault_that_is_still_opening() {
    for minimized in [false, true] {
        let dir = crate::platform::redirect_vault_dir("win_l_while_opening");
        std::fs::write(dir.join(VAULT_FILE), &fixtures().a).unwrap();
        let ctx = crate::app::test_context();
        let mut app = crate::app::App::with_context(&ctx, None);
        let _ = painted(&ctx, &mut app);
        pass_str().clone_into(&mut app.password_input);
        crate::stress::recovery::click_button(&ctx, &mut app, "Open vault");
        assert!(app.busy_with(crate::jobs::Kind::Unlock));

        crate::security::session_lock::signal_session_lock_for_test();
        let since = std::time::Instant::now();
        while still_out(&app, since) {
            window_frame(&ctx, &mut app, false, minimized);
            assert_ne!(app.screen, crate::app::AppScreen::Main, "it was on screen");
        }
        assert_eq!(app.screen, crate::app::AppScreen::Lock);
        assert!(
            app.vault.is_none(),
            "minimised: {minimized}: a vault is open in a locked session"
        );
        assert!(app.lock_error.is_empty(), "{}", app.lock_error);
        assert_eq!(app.failed_attempts, 0);

        // The event is spent now: the next unlock is one.
        click_open_vault(&ctx, &mut app, pass_str());
        window_frame(&ctx, &mut app, false, minimized);
        assert_eq!(app.screen, crate::app::AppScreen::Main);
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }
}

/// `SEC-07`: a minimised window runs `App::logic` alone, and what a job had found was
/// taken in by `App::ui`. A job that ended there stayed out for the locks: they waited
/// for it until somebody opened the window, however long after the auto-lock was due.
#[test]
fn a_job_that_ended_unseen_does_not_hold_up_the_locks() {
    for win_l in [false, true] {
        let (ctx, mut app, dir) = unlocked("job_ended_unseen");
        edit_the_first_note(&mut app, "typed, and the window minimised");
        window_frame(&ctx, &mut app, false, false);
        assert!(app.edit_mode);
        let (tx, rx) = std::sync::mpsc::channel();
        app.pending = Some(crate::jobs::Pending::for_test(
            crate::jobs::Kind::Backup,
            rx,
        ));
        tx.send(crate::jobs::Outcome::Backup(Ok(()))).unwrap();
        window_frame(&ctx, &mut app, false, true);
        assert!(app.vault.is_some(), "locked before it was time");

        if win_l {
            crate::security::session_lock::signal_session_lock_for_test();
        } else {
            app.autolock = crate::security::autolock::AutoLockTimer::expired_for_test();
        }
        window_frame(&ctx, &mut app, false, true);
        assert!(
            app.vault.is_none(),
            "Win+L: {win_l}: the vault is still open"
        );
        assert_eq!(app.screen, crate::app::AppScreen::Lock);
        assert_eq!(
            note_on_disk(&dir, PASS).1,
            "typed, and the window minimised"
        );
        // …and egui's copies of the text went in the same frame, not whenever the
        // window is shown again (`SEC-01`).
        assert!(
            !app.forget_text_edit_state,
            "the undo history is still there"
        );
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }
}

/// `BUG-63`: an operation that is out when the auto-lock is due reports on the lock
/// screen, as it does for the padlock and for `Win+L`. The countdown waited for it with
/// the vault on the screen and then locked without a word: a backup that had failed
/// looked like one that had not.
#[test]
fn the_auto_lock_says_what_became_of_the_operation() {
    for outcome in [Ok(()), Err("the disk is full".to_owned())] {
        let (ctx, mut app, dir) = unlocked("auto_lock_over_a_backup");
        let (tx, rx) = std::sync::mpsc::channel();
        app.pending = Some(crate::jobs::Pending::for_test(
            crate::jobs::Kind::Backup,
            rx,
        ));
        app.autolock = crate::security::autolock::AutoLockTimer::expired_for_test();
        window_frame(&ctx, &mut app, false, false);
        assert_eq!(app.screen, crate::app::AppScreen::Locking);
        assert!(app.vault.is_some(), "torn down with a job out");
        assert_nothing_from_the_vault("due", &painted(&ctx, &mut app));

        let failed = outcome.is_err();
        tx.send(crate::jobs::Outcome::Backup(outcome)).unwrap();
        window_frame(&ctx, &mut app, false, false);
        assert_eq!(app.screen, crate::app::AppScreen::Lock);
        assert!(app.vault.is_none());
        if failed {
            assert!(
                app.lock_error.contains("the disk is full"),
                "{}",
                app.lock_error
            );
        } else {
            assert_eq!(app.lock_notice, t().backup_created_notice);
            assert!(app.lock_error.is_empty(), "{}", app.lock_error);
        }
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }
}

/// `SEC-08`: a backup that has been opened on the lock screen waits there for a new
/// password, decrypted, and nothing ended the wait: neither `Win+L` nor any time.
/// Whoever came to the computer could give the vault in it a password of their own.
#[test]
fn an_opened_backup_does_not_wait_on_the_lock_screen_for_ever() {
    for win_l in [false, true] {
        let dir = crate::platform::redirect_vault_dir("opened_backup_waits");
        let ctx = crate::app::test_context();
        let mut app = crate::app::App::with_context(&ctx, None);
        // The countdown of the last session, long over.
        app.autolock = crate::security::autolock::AutoLockTimer::expired_for_test();
        finish_open_backup(&mut app, Ok(Box::new(fixture_a_payload())));
        window_frame(&ctx, &mut app, false, true);
        assert!(app.restore_payload.is_some(), "it has to wait for a while");
        assert_eq!(app.active_dialog, ActiveDialog::RestoreNewPassword);

        if win_l {
            crate::security::session_lock::signal_session_lock_for_test();
        } else {
            app.autolock = crate::security::autolock::AutoLockTimer::expired_for_test();
        }
        window_frame(&ctx, &mut app, false, true);
        assert!(
            app.restore_payload.is_none(),
            "Win+L: {win_l}: it still waits"
        );
        assert_eq!(app.active_dialog, ActiveDialog::None);
        assert_eq!(app.screen, crate::app::AppScreen::Lock);
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }
}

/// `SEC-07`: another program can be holding the clipboard at the moment of a lock. The
/// next try used to wait for the end of the copy's thirty seconds, because the lock came
/// after the check that plans it; and in a minimised window nothing else came sooner.
#[test]
fn a_clipboard_that_could_not_be_cleared_at_the_lock_is_tried_again_at_once() {
    let (ctx, mut app, dir) = unlocked("clear_after_the_lock");
    window_frame(&ctx, &mut app, false, false);
    // Never written, so a clipboard that can be read holds something else and is left
    // alone. Where the tests run there is mostly none to read, and that is the case
    // under test.
    app.clipboard_clear = Some(crate::security::clipboard::PendingClear::for_text(
        "a copy out of the vault",
    ));
    let soonest = std::sync::Arc::new(std::sync::Mutex::new(None::<std::time::Duration>));
    let seen = std::sync::Arc::clone(&soonest);
    ctx.set_request_repaint_callback(move |info| {
        let mut soonest = seen.lock().unwrap();
        *soonest = Some(soonest.map_or(info.delay, |delay| delay.min(info.delay)));
    });
    app.autolock = crate::security::autolock::AutoLockTimer::expired_for_test();
    window_frame(&ctx, &mut app, false, true);
    assert_eq!(app.screen, crate::app::AppScreen::Lock);
    if app.clipboard_clear.is_some() {
        let soonest = soonest.lock().unwrap().expect("no frame is coming");
        assert!(soonest <= std::time::Duration::from_secs(1), "{soonest:?}");
    }
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}
