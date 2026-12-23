//! S2 — a hostile filesystem under the storage layer.
//!
//! # Invariant
//!
//! Every storage operation facing an unusable filesystem returns an error —
//! never a panic — and never loses the data it was asked to keep: a save that
//! cannot complete leaves a complete copy of the new bytes on disk (the temp
//! file) and the old vault either intact or recoverable.
//!
//! # Coverage, stated honestly
//!
//! Built from real filesystem states: a vault directory that is a regular file,
//! a live path that is a directory, and paths at and past the Windows
//! `MAX_PATH` boundary and the 255-unit component limit. On Windows only: a
//! live vault held open without delete sharing, the application's own vault
//! file lock, and the single-instance mutex.
//!
//! **A full disk and a read-only vault directory are covered, and not from
//! here.** Neither is reachable in this file, and the reason for the second one
//! is **not** privilege — that was written here once and was wrong twice over.
//! A vault directory this test process **owns** cannot be made to refuse
//! `vault::storage::atomic_write`, because that function calls
//! `set_permissions(dir, 0o700)` before it writes and an owner may always chmod
//! its own directory: the mode bits are undone by the code under test, for root
//! and non-root alike. Root only ever changed *which* way the old attempt
//! failed, and the Linux jobs this suite runs in are GitHub-hosted runners with
//! no container and no root at all. A full disk, separately, needs a
//! size-limited filesystem, built by hand on Windows.
//! Both are run by hand on Windows, never on the
//! pull-request gate; the weekly workflow that ran them was removed on
//! 2026-12-14, when the project's CI was cut to the gate, the release and the
//! Store package. The hand run makes a
//! size-limited volume with `diskpart` and denies write on a vault directory
//! with `icacls` — two scenarios rather than one, because on Windows a
//! read-only directory is an ACL and not a permission bit — points `TMP` and
//! `TEMP` at them, so that every directory this harness and the storage tests
//! build out of `std::env::temp_dir()` lands there, and runs tests already in
//! this binary against them. It adds none, and it opens no door: a
//! `#[cfg(test)]` write hook in `vault::storage::atomic_write` was the other
//! way to reach a full disk, and it is refused by decision rather than left
//! unchosen.

use super::{fixtures, scratch};
use crate::security::attempts::{self, Charge, TrailerKey};
use crate::security::tpm::KeepSet;
use crate::vault::format;
use crate::vault::recovery::recover_interrupted_save_in;
use crate::vault::storage::{self, atomic_write, VAULT_FILE, VAULT_TMP};

fn key() -> TrailerKey<'static> {
    TrailerKey {
        vault_uuid: &fixtures().uuid_a,
        tpm_supplement: None,
    }
}

/// A complete vault is at `path`: its header parses and it is exactly as long
/// as the header says, trailer aside.
fn complete(path: &std::path::Path) -> bool {
    std::fs::read(path).is_ok_and(|b| {
        format::parse_header(&b).is_ok_and(|h| b.len() == format::HEADER_LEN + h.body_len())
    })
}

#[test]
fn a_vault_directory_that_is_a_regular_file() {
    let base = scratch("hostile_dir_is_file");
    let not_a_dir = base.join("AgamemLock");
    std::fs::write(&not_a_dir, b"i am a file").unwrap();
    crate::platform::adopt_vault_dir_override(Some(not_a_dir.clone()));

    assert!(storage::read_vault_bytes().is_err());
    assert!(storage::write_vault_bytes(&fixtures().a).is_err());
    assert!(recover_interrupted_save_in(&not_a_dir).is_none());
    assert!(matches!(storage::tpm_keys_in_use(), KeepSet::Incomplete(_)));
    assert!(matches!(
        attempts::charge(&not_a_dir.join(VAULT_FILE), &key()),
        Charge::NoVaultFile
    ));
    assert_eq!(std::fs::read(&not_a_dir).unwrap(), b"i am a file");

    crate::platform::adopt_vault_dir_override(None);
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn a_live_path_that_is_a_directory() {
    let dir = scratch("hostile_live_is_dir");
    std::fs::create_dir(dir.join(VAULT_FILE)).unwrap();
    std::fs::write(dir.join(VAULT_FILE).join("inside"), b"x").unwrap();

    assert!(atomic_write(&dir, &fixtures().a).is_err());
    assert!(
        complete(&dir.join(VAULT_TMP)),
        "the new save must survive in the temp file"
    );
    assert!(storage::read_vault_bytes_at(&dir.join(VAULT_FILE)).is_err());

    // Recovery sees an unreadable live path and a complete temp file, tries to
    // preserve the former, cannot copy a directory, and gives up — leaving
    // everything where it was.
    assert!(recover_interrupted_save_in(&dir).is_none());
    assert!(dir.join(VAULT_FILE).join("inside").exists());
    assert!(complete(&dir.join(VAULT_TMP)));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Every total length of `…\vault.agamemlock.tmp` from 250 to 270 characters —
/// the Windows `MAX_PATH` of 260 in the middle — and well past it. A save either
/// round-trips exactly or fails; it never reports success over bytes it did not
/// keep.
#[test]
fn paths_at_and_past_the_max_path_boundary() {
    let base = scratch("hostile_long_paths");
    let tmp_name_len = VAULT_TMP.len() + 1; // the separator
    let base_len = base.as_os_str().len();
    let mut targets: Vec<usize> = (250..=270).collect();
    targets.push(400);
    targets.push(1_000);

    for target in targets {
        let pad = target.saturating_sub(base_len + tmp_name_len + 1);
        if pad == 0 {
            continue;
        }
        // Components of at most 200 characters, so only the total length is
        // under test here.
        let mut dir = base.join(format!("t{target}"));
        let mut remaining = pad.saturating_sub(format!("t{target}").len());
        while remaining > 0 {
            let n = remaining.min(200);
            dir = dir.join("p".repeat(n.max(1)));
            remaining = remaining.saturating_sub(n + 1);
        }
        match atomic_write(&dir, &fixtures().a) {
            Ok(()) => assert_eq!(
                storage::read_vault_bytes_at(&dir.join(VAULT_FILE)).unwrap(),
                fixtures().a,
                "total length {target}: a save reported success over different bytes"
            ),
            Err(_) => assert!(!dir.join(VAULT_FILE).exists(), "total length {target}"),
        }
    }
    let _ = std::fs::remove_dir_all(&base);
}

/// The component limit: 255 is the most either platform allows in one path
/// component; 256 must fail cleanly.
#[test]
fn a_path_component_at_and_past_255() {
    let base = scratch("hostile_component");
    let ok = base.join("c".repeat(255));
    match atomic_write(&ok, &fixtures().a) {
        Ok(()) => assert_eq!(std::fs::read(ok.join(VAULT_FILE)).unwrap(), fixtures().a),
        // On Windows this path is also past MAX_PATH in total; failing cleanly
        // is within the invariant, reporting success over other bytes is not.
        Err(e) => {
            eprintln!("[stress] a 255-unit component was refused: {e}");
            assert!(!ok.join(VAULT_FILE).exists());
        }
    }
    let over = base.join("c".repeat(256));
    assert!(atomic_write(&over, &fixtures().a).is_err());
    let _ = std::fs::remove_dir_all(&base);
}

/// Makes every save into `dir` fail, **establishes that it does**, and says
/// which way it managed it and what the refusal was.
///
/// The scenario `R-01` is written against is **a vault directory that cannot be
/// written** — a full disk or a denied ACL. On `windows-latest` under the
/// hand-run `icacls` check that is already true of
/// every directory built out of `std::env::temp_dir()`, this one included, and
/// nothing here has to arrange it.
///
/// **Unix permission bits cannot arrange it here, and not merely unreliably.**
/// [`atomic_write`] calls `set_permissions(dir, 0o700)` before it writes, and a
/// process may always chmod a directory it owns — so a mode of `0o500` set on
/// this directory is undone by the very code under test before it reaches the
/// temp file, whether or not the caller is root. The route is **gone** rather
/// than kept as a first attempt, because it can never be the route that holds:
/// keeping it would be an arrangement that always falls through, and leaving it
/// in is what hid a real defect for five weeks.
///
/// **What it did was worse than not arranging anything**, and it is written down
/// so it is not reintroduced. The probe that followed the chmod asked whether
/// *this* process could write, not whether the production path could. Off root
/// the answer was no — correctly, for that instant — so the helper returned
/// "the vault directory refuses writes" and never reached the route that works;
/// `atomic_write` then chmodded the directory back and the save succeeded,
/// against a test asserting it could not. As root the probe succeeded, mode
/// bits being advisory, the fallback ran, and the test passed. So one
/// combination — Linux **and** non-root — failed, and the only job that was
/// ever both was a weekly `ubuntu-latest` stress leg, which was not a
/// pull-request check. The previous doc comment already said `atomic_write`
/// chmods back; the early return defeated the knowledge, and the claim that
/// "the container is root" was wrong for where this actually runs, a
/// GitHub-hosted runner with no container.
///
/// **The route that holds everywhere** is a non-empty **directory** at the temp
/// path: `vault.agamemlock.tmp` cannot be created over one, for root or anybody
/// else, and no production chmod changes that. It is the same route
/// [`a_failed_backup_write_leaves_the_previous_backup_intact`] uses, which is
/// why that pin never had this bug.
///
/// **And then it is verified, through the production write path itself.**
/// [`storage::write_vault_bytes`] is the function the save under test reaches —
/// recovery branch included, so a refusal that recovery would have turned back
/// into a success is caught here too. The bytes offered are the ones already at
/// the live path, so that a write which unexpectedly landed would still leave
/// that file exactly as it was. This verification is the only thing that lets
/// the assertions in the caller mean anything: an arrangement that silently
/// stopped being hostile must fail **here**, loudly, as "the arrangement did
/// not hold" — never later and quietly as "the save succeeded, so there is
/// nothing unsaved". That distinction is the whole of the defect this helper
/// used to carry.
///
/// The route taken and the refusal observed are both returned, and the caller
/// prints them, the way the rest of this module prints what it observed.
fn refuse_every_save_in(dir: &std::path::Path) -> (&'static str, String) {
    // The one route. `create_dir_all` rather than `create_dir`, so an earlier
    // run's leftovers are not a failure here.
    std::fs::create_dir_all(dir.join(VAULT_TMP)).expect("the temp path becomes a directory");
    std::fs::write(dir.join(VAULT_TMP).join("inside"), b"x").expect("and a non-empty one");
    let route = "the temp path is a directory";

    // The probe goes through `write_vault_bytes`, which finds its directory
    // from `vault_dir()` rather than from the argument here. If those two ever
    // came apart, the probe would be verifying a directory the save under test
    // does not use — which is the same class of mistake as trusting the
    // arrangement, so it is checked rather than assumed.
    assert_eq!(
        storage::vault_dir().as_deref().ok(),
        Some(dir),
        "the probe below would verify a different directory from the one the \
         save under test writes to"
    );
    let live = std::fs::read(dir.join(VAULT_FILE)).expect("a live vault to offer back");
    let refusal = storage::write_vault_bytes(&live).expect_err(
        "the arrangement did not hold: a save into this directory succeeded, so \
         nothing the caller asserts below would be about a save that failed",
    );
    assert_eq!(
        std::fs::read(dir.join(VAULT_FILE)).expect("the live vault"),
        live,
        "the probe changed the live vault it was supposed to leave alone"
    );
    (route, refusal)
}

/// `R-01` — a save that reached no disk leaves the session dirty, and the
/// auto-lock that follows says so instead of swallowing the work.
///
/// This is the pin for the finding, and it now pins **both halves of it**.
///
/// **What option A was about.** `apply_and_persist` wrote the editor buffer into
/// the in-memory payload and only then attempted the file, so after a failed
/// write the buffer and the note agreed down to the byte. `has_unsaved_changes`
/// was nothing but that comparison, so it answered "nothing unsaved" about work
/// that existed in no file anywhere — and the six guards built on it, the
/// auto-lock among them, then did what they do when there is nothing to lose.
/// `App::unsaved_on_disk` is what told the predicate otherwise.
///
/// **What option B changed, and what this test had to be rewritten to say.**
/// The third assertion used to be that the two in-memory buffers *agree* — the
/// trap option A's flag covered for. Option B removes the trap instead of
/// covering for it: the editor save path is write-then-commit, so a write that
/// reached no disk is rolled back and the note holds exactly what the file
/// holds. The buffers therefore **disagree** now, and that is the whole point:
/// the comparison alone sees the user's work, with no flag needed to tell it.
/// The assertion is inverted rather than deleted, because the state it names is
/// the one the finding was about and a regression to the old ordering would
/// restore it exactly.
///
/// Both are asserted, because both are the shipped behaviour and the flag was
/// kept deliberately — see `App::unsaved_on_disk` for which save paths still
/// depend on it.
///
/// **Established first, and this is what it used to assume.** The hostile
/// filesystem is arranged and then *shown* to refuse a production save, before
/// anything about the session is asserted — see `refuse_every_save_in`. It used
/// to arrange and trust, and the arrangement it trusted did not hold off root:
/// the save under test succeeded, and the only reason this read as a failing
/// test rather than as a passing one is that the next assertion happened to be
/// the one about the save's return value. Had the order been different, a
/// directory that silently stopped being hostile would have reported "the save
/// succeeded, so there is nothing unsaved" — the exact state `R-01` is about,
/// passing as proof against itself. The order is now the other way round by
/// construction: no arrangement, no assertions.
///
/// Asserted here: the live file is byte-identical to what it was before the
/// save; the in-memory note is back as the file has it, so the buffer
/// comparison alone is already true (option B); the flag is set as well (option
/// A, kept); the predicate is true; and the auto-lock reaches the lock screen
/// with the failure named rather than silently.
#[test]
fn a_failed_save_leaves_the_session_dirty() {
    use crate::security::autolock::AutoLockTimer;
    use crate::stress::recovery::{opened_with_note, pass_str, unlock_through_the_lock_screen};
    use std::collections::BTreeMap;

    let files: BTreeMap<String, Vec<u8>> =
        std::iter::once((VAULT_FILE.to_owned(), fixtures().a.clone())).collect();
    let (mut app, dir) =
        unlock_through_the_lock_screen("hostile_failed_save_dirty", &files, pass_str());
    assert!(
        opened_with_note(&app, "Fixture A"),
        "the fixture vault did not open, so nothing below is about a save"
    );

    // An edit in the editor, exactly as [Save] or the auto-lock would find it.
    let id = app.vault.as_ref().expect("an open vault").notes[0].id;
    app.selected_note_id = Some(id);
    crate::ui::main_window::cmd_edit(&mut app);
    app.edit_buffer
        .push_str(" and a line that must not evaporate");
    assert!(
        app.has_unsaved_changes(),
        "the edit itself is not seen as unsaved"
    );

    let live_before = std::fs::read(dir.join(VAULT_FILE)).expect("the live vault");

    // The arrangement, and — before a single assertion about the session — the
    // evidence that it holds. `refuse_every_save_in` establishes the refusal by
    // making a production save and requiring it to fail, so an arrangement that
    // quietly stopped being hostile fails there as "the arrangement did not
    // hold" rather than passing here as "the save succeeded, so there is
    // nothing unsaved". Both the route and the refusal observed are printed.
    let (how, refusal) = refuse_every_save_in(&dir);
    eprintln!("[stress] a_failed_save_leaves_the_session_dirty: {how}; a save into it is refused: {refusal}");
    assert_eq!(
        std::fs::read(dir.join(VAULT_FILE)).expect("the live vault"),
        live_before,
        "arranging the refusal changed the live vault before the save under test"
    );

    assert!(
        !crate::ui::main_window::apply_and_persist(&mut app),
        "the save reported success against a filesystem that refuses it"
    );
    assert_eq!(
        std::fs::read(dir.join(VAULT_FILE)).expect("the live vault"),
        live_before,
        "nothing was supposed to reach the live file"
    );

    // `R-01` option B: the staged mutation was rolled back, so the note holds
    // what the file holds and the buffer comparison is the question it claims
    // to answer. The old trap — the two agreeing while the disk had neither —
    // is structurally gone, and this is the assertion that would catch a
    // regression to it.
    assert_ne!(
        app.edit_buffer,
        app.selected_note_content(),
        "R-01 option B: the in-memory note still holds a mutation the disk never \
         took, so the buffer comparison is back to agreeing with itself about \
         work that exists nowhere"
    );
    assert_eq!(
        app.selected_note_content(),
        "stress fixture",
        "R-01 option B: the rollback did not put the note back as the file has it"
    );
    // …and option A's flag is set too, deliberately kept for the save paths the
    // rollback does not reach. See `App::unsaved_on_disk`.
    assert!(
        app.unsaved_on_disk,
        "R-01 option A: the flag the other save paths depend on was not set"
    );
    assert!(
        app.has_unsaved_changes(),
        "R-01: a save that reached no disk left the session reporting no unsaved changes"
    );

    // And the guard that the finding's own scenario runs into: the countdown
    // fires, the retry fails again, and the lock screen is told — rather than
    // the work going with the teardown and nothing being said.
    app.autolock = AutoLockTimer::new_with_minutes(0);
    assert!(
        app.lock_if_countdown_elapsed(),
        "the countdown should have locked the vault"
    );
    assert!(
        app.lock_error.contains("could not be saved"),
        "R-01: the auto-lock discarded the edits without a word: {:?}",
        app.lock_error
    );
    // A locked session holds no work, so the flag does not outlive it: the
    // lock screen must still be able to close the window.
    assert!(
        !app.has_unsaved_changes(),
        "the flag outlived the session whose work it was about"
    );

    // Nothing to put back: the arrangement is a directory at the temp path, and
    // `remove_dir_all` takes that apart like any other. The chmod this used to
    // undo is gone with the route that needed it.
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

// ── B-04, R-04 — the atomic write of a backup, and the rename under both ─────

/// A vault payload and the secrets a backup of it takes, for the two tests
/// below. One note, so the two backups this writes differ in their plaintext
/// and not only in their salt.
fn a_payload_with(note: &str) -> crate::notes::model::VaultPayload {
    let mut payload = crate::notes::model::VaultPayload::new(1_700_000_000);
    payload
        .add_note([0x11; 16], note, "content", 1_700_000_000)
        .unwrap();
    payload
}

/// Writes a backup to `dest` through the one function that writes them.
fn write_a_backup_to(dest: &std::path::Path, note: &str) -> Result<(), String> {
    crate::backup::restore::backup_vault(
        dest,
        &a_payload_with(note),
        fixtures().uuid_a,
        Some("Backup"),
        b"Backup-Passw0rd!x",
        &crate::crypto::recovery_code::RecoveryCode::generate().unwrap(),
    )
}

/// A complete vault carrying fixture A's UUID under a **fresh** salt: the shape
/// of a temp file this session did not write.
///
/// `encode_vault_with_password` draws a new salt from `OsRng` every call, which
/// is the whole of what makes this file foreign to a session holding fixture
/// A's key — exactly as a save interrupted after a password change, a TPM toggle
/// or a restore is, and exactly as a container planted by whoever can write the
/// vault folder is. Nothing in either file tells those two apart, which is why
/// the save's answer to both is the salt check and not a judgement.
fn fixture_under_another_salt() -> Vec<u8> {
    let mut payload = crate::notes::model::VaultPayload::new(1_700_000_000);
    payload
        .add_note([0x31; 16], "Not ours", "content", 1_700_000_000)
        .unwrap();
    crate::vault::storage::encode_vault_with_password(
        crate::stress::PASS,
        &payload,
        &crate::vault::storage::EncodeOptions::plain(fixtures().uuid_a, Some("StressA")),
    )
    .expect("a vault under a fresh salt")
}

/// Whether the file at `path` is a container this build can read the header of.
///
/// Not [`complete`], and the difference matters here: a backup carries its own
/// 44-byte failed-attempt trailer (`backup_vault` appends one), so its length is
/// deliberately *more* than `HEADER_LEN + body_len()` and the exact-length
/// question `complete` asks of a temp file is the wrong question for it.
fn a_parsable_container(path: &std::path::Path) -> bool {
    std::fs::read(path).is_ok_and(|b| format::parse_header(&b).is_ok())
}

/// SHA-256 of a file, as the byte-for-byte identity of what is at a path.
///
/// A hash and not a comparison with remembered bytes, because that is what the
/// finding asks to be shown: the **previous** backup, the one the user is told
/// to keep, is the same file afterwards as it was before — not merely a file of
/// the same length, and not merely one that still parses.
fn file_hash(path: &std::path::Path) -> [u8; 32] {
    use sha2::{Digest, Sha256};
    let bytes = std::fs::read(path).expect("the file to hash");
    Sha256::digest(bytes).into()
}

/// The temp path `vault::storage::write_bytes_to` stages a file through.
fn backup_tmp_of(dest: &std::path::Path) -> std::path::PathBuf {
    let mut name = dest.file_name().expect("a file name").to_os_string();
    name.push(storage::TMP_SUFFIX);
    dest.with_file_name(name)
}

/// `B-04` — a backup write that fails leaves the previous backup at that path
/// byte for byte as it was.
///
/// This is the pin for the finding. Before it, `write_bytes_to` opened the
/// destination itself with `truncate(true)`: the first byte of the new write
/// destroyed the old backup, so a write interrupted half-way — the USB stick
/// pulled, the disk filling — left a truncated old backup and an incomplete new
/// one, and the design document asks the user to keep exactly that file.
///
/// The failure is arranged the way `refuse_every_save_in` arranges one for the
/// live vault, and the **mechanism** has always been the right one — a
/// **non-empty directory** at the temp path cannot be opened as a file by
/// anybody, so the write fails at its first step, which is the step this
/// finding is about. The *reason* given for choosing it was wrong, and is
/// corrected rather than the code: it was not that "the gate's container runs
/// as root, so permission bits are advisory". Privilege is beside the point.
/// Permission bits cannot arrange this failure at any privilege level, because
/// the process owns the directory and the write path chmods it back before
/// writing — see `refuse_every_save_in`, where exactly that assumption was load
/// bearing and wrong. This test never depended on it, which is why it holds for
/// root and non-root alike and needed no change.
///
/// Asserted: the write reported failure, the previous backup's **hash** is
/// unchanged, it still decodes under its own secrets, and no `.tmp` file was
/// left in the user's folder.
#[test]
fn a_failed_backup_write_leaves_the_previous_backup_intact() {
    let dir = scratch("hostile_backup_intact");
    let dest = dir.join("agamemlock-backup-2026-11-01.agamemlock");

    write_a_backup_to(&dest, "Must survive").expect("the first backup");
    let before = file_hash(&dest);
    let before_len = std::fs::metadata(&dest).expect("the first backup").len();

    // The temp path cannot be created as a file.
    let tmp = backup_tmp_of(&dest);
    std::fs::create_dir_all(&tmp).expect("the temp path becomes a directory");
    std::fs::write(tmp.join("inside"), b"x").expect("and a non-empty one");

    let failed = write_a_backup_to(&dest, "Never lands");
    assert!(
        failed.is_err(),
        "the second backup reported success against a filesystem that refuses it"
    );
    assert_eq!(
        file_hash(&dest),
        before,
        "B-04: a failed backup write changed the previous backup at that path"
    );
    assert_eq!(
        std::fs::metadata(&dest).expect("the first backup").len(),
        before_len,
        "B-04: the previous backup was truncated"
    );
    assert!(
        a_parsable_container(&dest),
        "the previous backup is no longer a parsable container"
    );

    // And the temp file is not left lying in the user's own folder. Here it is
    // the directory the test put there, which is what blocked the write; what
    // matters is that nothing *new* was left beside the backup.
    std::fs::remove_dir_all(&tmp).expect("the blocking directory");
    assert!(
        !backup_tmp_of(&dest).exists(),
        "B-04: a temp file was left beside the user's backup"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

/// `B-04` + `R-04` — a destination that cannot be renamed onto. The previous
/// file at that path survives, and the temp file is cleaned up.
///
/// Two legs, because the state the finding names is a **locked destination
/// file** and that is a Windows notion:
///
/// * **Everywhere, including the gate.** A non-empty *directory* at the
///   destination path. `rename` onto it fails on both platforms, so the branch
///   under test — the one that cleans up the temp file and reports without
///   having touched the destination — is exercised by the pull-request gate and
///   not only by the weekly Windows run.
/// * **Windows only.** The destination is a real file held open by another
///   handle with read and write sharing but **not** delete sharing, which is
///   what an antivirus scanner, a search indexer or a cloud-sync client does to
///   a file it has just seen appear. This is the state `R-04`'s retry exists
///   for; whether the rename then succeeds depends on the rename semantics of
///   the runner's Windows build, so both outcomes are accepted and the one
///   observed is printed — the same way this module already reports what it saw
///   for the held-open live vault. What is **not** optional either way: the
///   destination holds one complete backup, old or new, never a truncated one.
#[test]
fn a_locked_destination_file_during_a_backup_rename() {
    let dir = scratch("hostile_backup_locked_dest");

    // Leg 1 — a directory at the destination. The staging write succeeds and
    // the rename cannot.
    let blocked = dir.join("blocked.agamemlock");
    std::fs::create_dir_all(&blocked).expect("a directory at the destination");
    std::fs::write(blocked.join("inside"), b"x").expect("and a non-empty one");

    let failed = write_a_backup_to(&blocked, "Never renamed");
    assert!(
        failed.is_err(),
        "a rename onto a non-empty directory reported success"
    );
    assert!(
        blocked.join("inside").exists(),
        "the destination was replaced by the rename that was supposed to fail"
    );
    assert!(
        !backup_tmp_of(&blocked).exists(),
        "B-04: the temp file was left behind after a failed rename"
    );

    // Leg 2 — Windows: a real file, held open without delete sharing.
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_SHARE_READ: u32 = 0x1;
        const FILE_SHARE_WRITE: u32 = 0x2;

        let dest = dir.join("held.agamemlock");
        write_a_backup_to(&dest, "Must survive").expect("the first backup");
        let before = file_hash(&dest);
        let holder = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
            .open(&dest)
            .expect("a handle on the destination");

        let result = write_a_backup_to(&dest, "The replacement");
        match result {
            Ok(()) => {
                eprintln!("[stress] held-open backup destination: the rename succeeded");
                assert_ne!(
                    file_hash(&dest),
                    before,
                    "the write reported success over the previous bytes"
                );
            }
            Err(e) => {
                eprintln!("[stress] held-open backup destination: the rename failed ({e})");
                assert_eq!(
                    file_hash(&dest),
                    before,
                    "B-04: a failed rename changed the previous backup"
                );
            }
        }
        assert!(
            a_parsable_container(&dest),
            "the destination holds something that is not a parsable container"
        );
        assert!(
            !backup_tmp_of(&dest).exists(),
            "B-04: the temp file was left beside the user's backup"
        );
        drop(holder);
    }

    let _ = std::fs::remove_dir_all(&dir);
}

// ── P-07: the `.agasec` export, at a path the user chose ─────────────────────

/// Bytes standing in for an exported `.agasec`.
///
/// `secure_export` needs an identity and a verified contact, and what these
/// three tests are about is the **write**, not the envelope: the property under
/// test is that a file at the chosen path survives, and it holds whatever the
/// export hands over. A real `.agasec` is exercised by
/// `ui::identity_dialog`'s own replay tests.
fn exported_bytes(marker: &str) -> Vec<u8> {
    let mut bytes = b"AGASEC\x00\x01".to_vec();
    bytes.extend_from_slice(marker.as_bytes());
    bytes.extend_from_slice(&[0x5A; 512]);
    bytes
}

/// What the export's call site returns for a save that failed.
fn export_to(dest: &std::path::Path, marker: &str) -> String {
    crate::ui::identity_dialog::save_exchange_file(dest, &exported_bytes(marker), "Alice")
}

/// `P-07` — an `.agasec` export that fails leaves the file already at that path
/// byte for byte as it was.
///
/// Modelled on [`a_failed_backup_write_leaves_the_previous_backup_intact`],
/// which pins the same property for `B-04`, and arranged the same way: a
/// **non-empty directory** at the temp path cannot be opened as a file by
/// anybody, at any privilege level, so the write fails at its first step.
///
/// **What the destination is here is the whole point, and it is not a backup.**
/// It is an ordinary file of the user's, at a path they picked in a save
/// dialog — the tax return the export was about to be written over. The export
/// used to be `std::fs::write`, which opens with `truncate(true)`: that file
/// was destroyed by the first byte of the new write and there was nothing left
/// to put back. An `.agasec` can be exported again from the note; this file
/// cannot be recovered from anything.
///
/// **How this goes red if the fix is reverted.** Put `std::fs::write` back and
/// the directory at the temp path obstructs nothing — the export *succeeds*,
/// over the top of the user's file — so the first assertion below fails on the
/// unexpected success and the hash assertion fails on the bytes. Either way
/// what the test reports is the destruction: the file that was there is not the
/// file that is there now.
///
/// Asserted: the write reported failure, the previous file's **hash** and
/// length are unchanged, the status line says so in as many words, and no
/// `.tmp` was left in the user's folder.
#[test]
fn a_failed_agasec_export_leaves_the_previous_file_intact() {
    let dir = scratch("hostile_export_intact");
    let dest = dir.join("tax-return-2026.pdf");

    // Not a vault, not a backup: a file of the user's own that this application
    // did not write and cannot reproduce.
    let theirs: Vec<u8> = (0..4096u32).map(|i| (i % 251) as u8).collect();
    std::fs::write(&dest, &theirs).expect("the user's own file");
    let before = file_hash(&dest);
    let before_len = theirs.len() as u64;

    // The temp path cannot be created as a file.
    let tmp = backup_tmp_of(&dest);
    std::fs::create_dir_all(&tmp).expect("the temp path becomes a directory");
    std::fs::write(tmp.join("inside"), b"x").expect("and a non-empty one");

    let said = export_to(&dest, "never lands");
    assert!(
        said.starts_with("Failed to save:"),
        "P-07: the export reported success against a filesystem that refuses \
         it, and the user's file is gone: {said:?}"
    );
    assert_eq!(
        file_hash(&dest),
        before,
        "P-07: a failed `.agasec` export changed the user's file at that path"
    );
    assert_eq!(
        std::fs::metadata(&dest).expect("the user's file").len(),
        before_len,
        "P-07: the user's file was truncated by a failed export"
    );
    assert_eq!(
        std::fs::read(&dest).expect("the user's file"),
        theirs,
        "P-07: the user's file holds something other than what they put in it"
    );
    // Requirement on the message, not on the mechanism: a user who sees only a
    // filesystem error cannot tell whether their file survived, and that is the
    // one fact this write path now guarantees and they cannot check.
    assert!(
        said.contains("unchanged"),
        "P-07: the failure line does not tell the user their previous file is \
         intact, which is the only thing that distinguishes this failure from \
         the one the finding was about: {said:?}"
    );

    std::fs::remove_dir_all(&tmp).expect("the blocking directory");
    assert!(
        !backup_tmp_of(&dest).exists(),
        "P-07: a temp file was left beside the user's file"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

/// `P-07` — the export leaves no temp file behind, on success or on failure.
///
/// Three legs, because they are three different code paths:
///
/// 1. **Success** — the temp file is renamed away, so there is nothing left to
///    remove.
/// 2. **Failure before the temp file exists** — the temp path itself is
///    blocked. Nothing *new* is left beside the user's file.
/// 3. **Failure after it exists** — a non-empty directory at the destination,
///    which no rename can replace. The staging write succeeds, so there is a
///    real temp file holding a complete copy of the exported note, and the
///    error path has to remove it. This is the leg that exercises the cleanup
///    rather than merely observing its absence, and it is arranged exactly as
///    [`a_locked_destination_file_during_a_backup_rename`] arranges the same
///    state for `B-04`.
///
/// The folder is the user's own — a Documents folder, a USB stick — so `….tmp`
/// left beside their export is a visible mess, and it is a complete copy of the
/// exported note under another name.
///
/// **How this goes red if the fix is reverted.** Legs 2 and 3 are arranged by
/// obstructions that only a write staging through a temp file and a rename can
/// run into. With `std::fs::write` back in place leg 2 succeeds and leg 3 fails
/// at the open instead, and the assertions that name what happened go red.
#[test]
fn an_agasec_export_leaves_no_temp_file_behind() {
    let dir = scratch("hostile_export_no_tmp");

    // Leg 1 — success.
    let ok = dir.join("agamemlock-exchange.agasec");
    let said = export_to(&ok, "lands");
    assert!(said.starts_with("Sent to "), "the export failed: {said:?}");
    assert_eq!(
        std::fs::read(&ok).expect("the exported file"),
        exported_bytes("lands"),
        "the export did not land at the path it was given"
    );
    assert!(
        !backup_tmp_of(&ok).exists(),
        "P-07: the temp file must be renamed away, not left on disk"
    );

    // Leg 2 — failure, with the temp path blocked.
    let blocked = dir.join("blocked.agasec");
    let tmp = backup_tmp_of(&blocked);
    std::fs::create_dir_all(&tmp).expect("the temp path becomes a directory");
    std::fs::write(tmp.join("inside"), b"x").expect("and a non-empty one");

    let said = export_to(&blocked, "never lands");
    assert!(
        said.starts_with("Failed to save:"),
        "the export reported success against a blocked temp path: {said:?}"
    );
    assert!(
        !blocked.exists(),
        "P-07: a failed export created the destination anyway"
    );
    std::fs::remove_dir_all(&tmp).expect("the blocking directory");
    assert!(
        !backup_tmp_of(&blocked).exists(),
        "P-07: a temp file was left behind by a failed export"
    );

    // Leg 3 — the staging write succeeds and the rename cannot: a non-empty
    // directory at the destination. This is the leg with a real temp file in it.
    let undeliverable = dir.join("undeliverable.agasec");
    std::fs::create_dir_all(&undeliverable).expect("a directory at the destination");
    std::fs::write(undeliverable.join("inside"), b"x").expect("and a non-empty one");

    let said = export_to(&undeliverable, "never renamed");
    assert!(
        said.starts_with("Failed to save:"),
        "the export reported success over a destination no rename can \
         replace: {said:?}"
    );
    assert!(
        undeliverable.join("inside").exists(),
        "the destination was replaced by the rename that was supposed to fail"
    );
    assert!(
        !backup_tmp_of(&undeliverable).exists(),
        "P-07: the temp file was left behind after a failed rename, in a folder \
         of the user's own, holding a complete copy of the exported note under \
         another name"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

/// `P-07` — the export writes the user's chosen file name, through the shared
/// temp suffix, and never the vault's own.
///
/// This is the half that fails for the **wrong** fix rather than for the old
/// bug. Option A of the plan said "route the export through
/// `vault::storage::atomic_write`", and that function takes a **directory** and
/// writes `vault.agamemlock` into it. Routed that way, an export would land at
/// the vault's name in the folder the user picked, through
/// `vault.agamemlock.tmp`, leaving the file they named absent and — if that
/// folder is the vault directory — the live vault zero-overwritten and replaced
/// by a note. Nothing about the old finding would go red.
///
/// So what is asserted is what only the arbitrary-path writer can produce: the
/// bytes are at the chosen name, and neither `vault.agamemlock` nor
/// `vault.agamemlock.tmp` exists in that folder afterwards. The source half —
/// that the export's module does not name `atomic_write` at all — is
/// `release::the_agasec_export_does_not_reach_the_vaults_own_atomic_write`.
#[test]
fn an_agasec_export_writes_the_chosen_name_and_never_the_vaults_own() {
    let dir = scratch("hostile_export_chosen_name");
    let dest = dir.join("for-alice.agasec");

    let said = export_to(&dest, "chosen");
    assert!(said.starts_with("Sent to "), "the export failed: {said:?}");

    assert_eq!(
        std::fs::read(&dest).expect("the exported file"),
        exported_bytes("chosen"),
        "the export did not write the name the user chose"
    );
    for wrong in [VAULT_FILE, VAULT_TMP] {
        assert!(
            !dir.join(wrong).exists(),
            "P-07: the export produced {wrong:?} in the folder the user picked, \
             which is what routing it through `vault::storage::atomic_write` \
             does. That function takes a directory and writes the vault's own \
             fixed name into it; an export goes to an arbitrary path."
        );
    }
    let entries: Vec<String> = std::fs::read_dir(&dir)
        .expect("the folder")
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        entries,
        vec!["for-alice.agasec".to_string()],
        "the export left more than the one file it was asked for"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

/// The source half of [`the_promote_branch_defers_to_vault_recovery`].
///
/// Split out of the test only because it is long; it is the half that cannot be
/// driven. What a behavioural assertion cannot show is that the branch *defers*
/// rather than reaching the same outcome by a rule of its own, and that is
/// exactly the mandatory condition `R-04` option A was accepted under — so it is
/// read off the source, which is where a second rule would appear.
fn the_source_half_of_the_promote_branch() {
    // Half two, the source: both branches call the table, and `vault::storage`
    // owns no rename of its own outside the one shared helper.
    let production = production_half(include_str!("../vault/storage.rs"));
    let calls = production
        .iter()
        .filter(|l| {
            !l.trim_start().starts_with("//") && l.contains("recover_interrupted_save_in(&dir)")
        })
        .count();
    assert_eq!(
        calls, 2,
        "R-04: the save path has {calls} call(s) to `vault::recovery`'s decision \
         table; there are two branches — one in front of the read, one after a \
         failed rename — and both must go through it"
    );
    // The other half of `R-04`'s acceptance criterion: when the session cannot
    // be recovered, the refusal it is left with does not go away. The refusal
    // above is the permanent one — no later save in this session can succeed —
    // and a sentence that vanishes after five seconds is how a user ends up
    // editing for an hour into a vault that cannot take it.
    //
    // Read off the source rather than driven: the behaviour belongs to
    // `persist_vault`, which needs a whole `App` and a session in exactly the
    // state produced three assertions above, and what can go wrong here is the
    // mapping rather than the rendering. Both halves are pinned — the branch is
    // keyed on the exported constant (not on a reworded copy of it), and the
    // duration it chooses is not finite, which is what `clear_status_if_expired`
    // never clears and what `App::status_expires_in` returns `None` for.
    let window = production_half(include_str!("../ui/main_window.rs"));
    let keyed = window.iter().position(|l| {
        !l.trim_start().starts_with("//") && l.contains("ERR_VAULT_REWRITTEN_SINCE_OPENED")
    });
    let keyed = keyed.expect(
        "R-04: `persist_vault` no longer tells the permanent save refusal apart \
         from a write that failed on the filesystem, so the one no retry can \
         answer is shown for five seconds like the one a retry can",
    );
    assert!(
        window[keyed..keyed + 4]
            .iter()
            .any(|l| l.contains("f32::INFINITY")),
        "R-04: the permanent save refusal is not given a non-expiring duration: {:?}",
        &window[keyed..keyed + 4]
    );

    // `rename_into_place` is the one function allowed to call `fs::rename`: it
    // is the retry, it decides nothing, and both write paths share it. A
    // `fs::rename` anywhere else in this module would be a promotion rule of
    // its own — which is the condition `R-04` option A was accepted under.
    let helper = production
        .iter()
        .position(|l| l.starts_with("pub fn rename_into_place("))
        .expect("`rename_into_place` must exist");
    let helper_len = production[helper..]
        .iter()
        .position(|l| *l == "}")
        .expect("`rename_into_place` must end");
    for (i, line) in production.iter().enumerate() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("//") || (helper..=helper + helper_len).contains(&i) {
            continue;
        }
        assert!(
            !trimmed.contains("fs::rename("),
            "R-04: `vault::storage` renames a file outside `rename_into_place`. \
             Every rename goes through that helper, and every decision about \
             *which* file becomes the vault belongs to `vault::recovery`: {trimmed}"
        );
    }
}

/// `R-04` — the promote branch in the save path **defers to `vault::recovery`**
/// and does not invent a second rule about which file is valid.
///
/// This is the pin for the mandatory condition on `R-04` option A. Two halves,
/// and both are needed: the first shows the branch works, the second shows it
/// works *through* the decision table rather than beside it.
///
/// **The state.** Exactly what a rename that failed after the scrub leaves: the
/// live vault zeroed and a complete temp file beside it holding the save that
/// was on its way. Before this branch existed, every later save in the session
/// failed — the live file no longer parsed, so `save_vault` could not even read
/// what it had to compare against — until the process was restarted.
///
/// **Half one, behavioural.** A `save_vault` made in that state succeeds, where
/// before it could not: the refusal was not in the write but in front of it —
/// `save_vault` reads the live file to lift its protections and to check its
/// salt, and an unparseable live file stopped it there, for every save, for the
/// rest of the session.
///
/// **Half two, the deferral.** `vault::recovery` does not merely promote: it
/// copies the file it replaces aside as `vault-unreadable-<ts>.bak`, because it
/// destroys nothing. A branch that had implemented its own promotion — a
/// `rename` of the temp file over the live path — would produce the same live
/// file and **no copy**. So the copy is the fingerprint of the table having
/// made the decision, and it is asserted. Alongside it, the source of
/// `vault::storage` is scanned: both recovery branches must name
/// `recover_interrupted_save_in`, and no line outside `rename_into_place` may
/// call `fs::rename` at all.
///
/// **And what it refuses to do.** The second half of the state is checked too:
/// a temp file that is a complete vault but carries a **different salt** — the
/// shape of a file this session did not write — is promoted by the table and
/// then refused by the save's own salt check, rather than being written over on
/// this session's authority. That is the backstop that makes the deferral safe:
/// the decision about which file is valid is the table's, and the decision about
/// whether this session may write to it is the salt's.
#[test]
fn the_promote_branch_defers_to_vault_recovery() {
    use crate::stress::PASS;

    let dir = crate::platform::redirect_vault_dir("hostile_promote_defers");
    std::fs::write(dir.join(VAULT_FILE), &fixtures().a).unwrap();

    // The session: the key fixture A is encrypted under, which is what an
    // unlock of it leaves `App::session_key` holding.
    let key = storage::adopt_rewritten(PASS, &fixtures().a).expect("the fixture's session key");
    let mut payload = crate::notes::model::VaultPayload::new(1_700_000_000);
    payload
        .add_note([0x21; 16], "Work to keep", "content", 1_700_000_000)
        .unwrap();

    // One ordinary save, so the file on disk is this session's own write.
    storage::save_vault(&key, fixtures().uuid_a, Some("StressA"), &payload)
        .expect("the ordinary save");
    let saved = std::fs::read(dir.join(VAULT_FILE)).unwrap();

    // Now exactly what a rename that failed after the scrub leaves behind: the
    // complete save in the temp file, and zeros at the live path.
    std::fs::write(dir.join(VAULT_TMP), &saved).unwrap();
    std::fs::write(dir.join(VAULT_FILE), vec![0u8; saved.len()]).unwrap();
    assert!(
        format::parse_header(&std::fs::read(dir.join(VAULT_FILE)).unwrap()).is_err(),
        "the live file must be unparseable, or this is not R-04's state"
    );

    // Half one: the session can save again.
    storage::save_vault(&key, fixtures().uuid_a, Some("StressA"), &payload)
        .expect("R-04: a save after a failed rename is refused for the rest of the session");
    let live = std::fs::read(dir.join(VAULT_FILE)).unwrap();
    assert!(
        complete(&dir.join(VAULT_FILE)),
        "R-04: the live file is not a complete container"
    );
    assert_eq!(
        format::parse_header(&live).unwrap().real_salt,
        *key.salt(),
        "R-04: the save wrote under a salt this session does not hold"
    );

    // Half two, the fingerprint: the table copies what it replaces aside. A
    // second rule of our own would have left no copy.
    let kept = |dir: &std::path::Path| -> Vec<String> {
        std::fs::read_dir(dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|name| {
                name.starts_with(crate::vault::recovery::UNREADABLE_PREFIX)
                    && name.ends_with(crate::vault::recovery::UNREADABLE_SUFFIX)
            })
            .collect()
    };
    let after_promotion = kept(&dir);
    assert_eq!(
        after_promotion.len(),
        1,
        "R-04: no `{}` copy was made, so the promotion did not come from \
         `vault::recovery`'s table: {after_promotion:?}",
        crate::vault::recovery::UNREADABLE_PREFIX
    );

    // And the refusal: the same state, but the temp file is a vault this
    // session did not write. The table still promotes it — it is a complete
    // container with the live file's UUID — and the salt check then stops the
    // save, instead of this branch deciding for itself that the file is ours.
    let foreign = fixture_under_another_salt();
    std::fs::write(dir.join(VAULT_TMP), &foreign).unwrap();
    std::fs::write(dir.join(VAULT_FILE), vec![0u8; foreign.len()]).unwrap();
    let refused = storage::save_vault(&key, fixtures().uuid_a, Some("StressA"), &payload);
    assert_eq!(
        refused.err().as_deref(),
        Some(storage::ERR_VAULT_REWRITTEN_SINCE_OPENED),
        "R-04: a promoted vault this session did not write was saved over anyway"
    );
    assert_eq!(
        std::fs::read(dir.join(VAULT_FILE)).unwrap(),
        foreign,
        "R-04: the refused save changed the file it refused to write"
    );

    the_source_half_of_the_promote_branch();

    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// Everything in `source` before the first `#[cfg(test)]` at column 0.
///
/// The scanner `vault::recovery`'s own tests use, for the reason recorded
/// there: `.gitattributes` exempts only `vendor/**` from end-of-line
/// translation, so a Windows checkout hands `include_str!` a string whose line
/// endings are `\r\n`, and a scanner that falls back to the whole file goes on
/// to find its own needles in its own test module.
///
/// The panic is the point. A scanner that cannot find its boundary must fail
/// loudly rather than quietly search everything and pass.
fn production_half(source: &str) -> Vec<&str> {
    let mut code = Vec::new();
    for line in source.lines() {
        if line == "#[cfg(test)]" {
            return code;
        }
        code.push(line);
    }
    panic!("no `#[cfg(test)]` at column 0: this scanner would have searched its own tests")
}

/// Windows: another process holds the live vault open with read and write
/// sharing but **not** delete sharing — what a backup tool or an indexer
/// commonly does. `atomic_write` overwrites the old vault with zeros *before*
/// the rename, so the order of those two operations is what this probes.
///
/// Asserted: no silent loss either way. The new bytes are complete somewhere,
/// and a live file left zeroed is put back by recovery once the handle goes.
/// Which branch runs is printed, because it depends on the rename semantics of
/// the Windows build the runner has; the report records the observation.
#[cfg(target_os = "windows")]
#[test]
fn a_live_vault_held_open_without_delete_sharing() {
    use std::os::windows::fs::OpenOptionsExt;
    const FILE_SHARE_READ: u32 = 0x1;
    const FILE_SHARE_WRITE: u32 = 0x2;

    let dir = scratch("hostile_held_open");
    std::fs::write(dir.join(VAULT_FILE), &fixtures().a).unwrap();
    let holder = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
        .open(dir.join(VAULT_FILE))
        .unwrap();

    let result = atomic_write(&dir, &fixtures().b);
    let live = std::fs::read(dir.join(VAULT_FILE)).unwrap();
    match result {
        Ok(()) => {
            eprintln!("[stress] held-open live vault: rename succeeded");
            assert_eq!(live, fixtures().b);
        }
        Err(e) => {
            let zeroed = live.iter().all(|&b| b == 0);
            eprintln!("[stress] held-open live vault: save failed ({e}); live zeroed: {zeroed}");
            assert!(
                complete(&dir.join(VAULT_TMP)),
                "the new save must survive in the temp file"
            );
            assert!(
                live == fixtures().a || zeroed,
                "the live file is neither intact nor zeroed"
            );
            drop(holder);
            if zeroed {
                assert!(recover_interrupted_save_in(&dir).is_some());
                assert_eq!(std::fs::read(dir.join(VAULT_FILE)).unwrap(), fixtures().b);
            }
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Windows: the application's own vault file lock — the handle held while the
/// main window is open — refuses a counter charge and a save alike, which is
/// why every write site releases it first; and it can be taken again once
/// dropped, which is what "acquisition after an abandoned lock" means.
#[cfg(target_os = "windows")]
#[test]
fn while_the_vault_file_lock_is_held() {
    let dir = crate::platform::redirect_vault_dir("stress_lock_held");
    std::fs::write(dir.join(VAULT_FILE), &fixtures().a).unwrap();

    let lock = storage::acquire_vault_file_lock().expect("the lock is available");
    assert!(matches!(
        attempts::charge(&dir.join(VAULT_FILE), &key()),
        Charge::Unwritable(_)
    ));
    assert!(storage::write_vault_bytes(&fixtures().b).is_err());
    assert_eq!(std::fs::read(dir.join(VAULT_FILE)).unwrap(), fixtures().a);
    assert!(complete(&dir.join(VAULT_TMP)));
    drop(lock);

    let again = storage::acquire_vault_file_lock();
    assert!(again.is_some(), "a dropped lock must be acquirable again");
    drop(again);
    assert!(storage::write_vault_bytes(&fixtures().b).is_ok());
    assert_eq!(std::fs::read(dir.join(VAULT_FILE)).unwrap(), fixtures().b);
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// Windows: recovery running while another instance holds the vault file lock
/// on a damaged live file. The rename cannot happen; nothing may be lost.
#[cfg(target_os = "windows")]
#[test]
fn recovery_while_another_instance_holds_the_lock() {
    let dir = crate::platform::redirect_vault_dir("stress_recovery_locked");
    let mut damaged = fixtures().a.clone();
    damaged[0..8].fill(0);
    std::fs::write(dir.join(VAULT_FILE), &damaged).unwrap();
    std::fs::write(dir.join(VAULT_TMP), &fixtures().b).unwrap();

    let lock = storage::acquire_vault_file_lock().expect("lock on the damaged live file");
    let outcome = recover_interrupted_save_in(&dir);
    let live = std::fs::read(dir.join(VAULT_FILE)).unwrap();
    eprintln!(
        "[stress] recovery under a held lock: recovered = {}",
        outcome.is_some()
    );
    if outcome.is_some() {
        assert_eq!(live, fixtures().b);
    } else {
        assert_eq!(live, damaged);
        assert_eq!(std::fs::read(dir.join(VAULT_TMP)).unwrap(), fixtures().b);
    }
    drop(lock);
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// Windows: the single-instance guard. While one guard is held, a second
/// acquisition by the same user is refused; once it is dropped, the next
/// succeeds.
///
/// Since D-07 the name is derived from the user's SID and lives in `Global\`,
/// so "by the same user" is the whole of the scope: it no longer matters which
/// logon session either acquisition is made from, and two sessions of one user
/// can no longer each hold their own.
///
/// The refusal is asserted as `AlreadyRunning` specifically, not merely as the
/// absence of a guard. `Unavailable` is also an absence and means the opposite
/// — no barrier was created at all — so a test that accepted either would
/// pass on a machine where this guarantee had quietly stopped existing.
#[cfg(target_os = "windows")]
#[test]
fn a_second_instance_is_refused_while_the_first_holds_the_mutex() {
    use crate::security::single_instance::Acquisition;

    let first = crate::security::single_instance::acquire()
        .into_guard()
        .expect("no other AgamemLock may be running on the test machine");
    assert!(matches!(
        crate::security::single_instance::acquire(),
        Acquisition::AlreadyRunning
    ));
    drop(first);
    let again = crate::security::single_instance::acquire();
    assert!(matches!(again, Acquisition::FirstInstance(_)));
}
