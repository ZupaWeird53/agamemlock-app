//! S5 of stress run 02 — the replay record under a failed save.
//!
//! A child module of `ui::identity_dialog` (declared `#[cfg(test)]` at the foot
//! of that file), so it reaches `cmd_import_agasec_note`, the function the
//! import preview's Import button runs.
//!
//! The save failure every test here uses is constructed the portable way: a
//! directory where `atomic_write` must create its temp file. On Windows the same
//! failure follows from another process holding the vault file.

use super::*;
use crate::backup::secure_exchange::{message_id_of, secure_export};
use crate::notes::model::{Note, MAX_IMPORTED_MESSAGE_IDS};
use crate::stress::fixtures;
use crate::stress::recovery::{click_open_vault, pass_str};
use crate::vault::storage::{decode_for_stress, UnlockResult, VAULT_FILE, VAULT_TMP};

/// An unlocked session over fixture vault A, whose identity is the recipient of
/// every `.agasec` file the tests below build.
///
/// Returns the vault directory, the egui context, the app, and the recipient
/// identity — the caller needs it to export files *to* this vault.
fn unlocked_recipient(label: &str) -> (std::path::PathBuf, egui::Context, App, IdentityKeypair) {
    let dir = crate::platform::redirect_vault_dir(label);
    std::fs::write(dir.join(VAULT_FILE), &fixtures().a).unwrap();
    let ctx = crate::app::test_context();
    let mut app = crate::app::App::with_context(&ctx, None);
    click_open_vault(&ctx, &mut app, pass_str());
    assert_eq!(app.screen, crate::app::AppScreen::Main);

    // The vault needs an identity before `cmd_import_agasec` will decode
    // anything for it. Set in memory only: what reaches disk is what the tests
    // are measuring, so nothing here saves.
    let recipient = IdentityKeypair::generate();
    app.vault.as_mut().unwrap().identity = Some(recipient.clone());
    (dir, ctx, app, recipient)
}

/// A real `.agasec` file carrying `title`, addressed to `recipient`.
fn agasec_to(recipient: &IdentityKeypair, title: &str) -> Vec<u8> {
    let sender = IdentityKeypair::generate();
    let entry = Contact {
        id: [0xBB; 16],
        name: "Recipient".to_owned(),
        ed25519_public: recipient.ed25519_public,
        x25519_public: recipient.x25519_public,
        fingerprint_verified: true,
        added_at: 0,
    };
    let note = Note::new([0x55; 16], title, "from a contact", 1_700_000_000).unwrap();
    secure_export(&sender, &entry, &note).expect("the exchange file encodes")
}

/// Offers `bytes` the way Exchange → Get and a double-clicked `.agasec` do, then
/// presses **Import**.
fn offer_and_import(app: &mut App, bytes: &[u8]) {
    crate::ui::main_window::cmd_import_agasec(app, bytes);
    assert!(
        app.secure_import_note.is_some() || app.status_message == crate::i18n::t().already_imported,
        "the offer must reach the preview: {}",
        app.status_message
    );
    cmd_import_agasec_note(app);
}

/// Whether the open payload holds a note titled `title`.
fn has_note(app: &App, title: &str) -> bool {
    app.vault
        .as_ref()
        .is_some_and(|v| v.notes.iter().any(|n| n.title == title))
}

/// The payload the vault file on disk decodes to.
fn on_disk(dir: &std::path::Path) -> crate::notes::model::VaultPayload {
    let bytes = std::fs::read(dir.join(VAULT_FILE)).unwrap();
    let Ok(UnlockResult::Real { payload, .. }) = decode_for_stress(pass_str().as_bytes(), &bytes)
    else {
        panic!("the saved vault opens");
    };
    payload
}

/// Asserts the G-04 invariant over one payload: the imported note and its
/// message-id record are **both** present or **both** absent.
fn paired(payload: &crate::notes::model::VaultPayload, title: &str, mid: &[u8; 16], where_: &str) {
    let note = payload.notes.iter().any(|n| n.title == title);
    let record = payload.has_imported_message_id(mid);
    assert_eq!(
        note, record,
        "{where_}: note present = {note}, record present = {record}"
    );
}

/// G-04, fixed: an import whose save fails leaves the note **and** its replay
/// record in the open payload, so the next unrelated save writes the pair and
/// the same `.agasec` file is refused on a second offer.
///
/// This pinned the defect before #192. `cmd_import_agasec_note` called
/// `forget_imported_message_id` on a failed save, saying the note was
/// "likewise left unsaved" — it was not: `add_note` had already put it in the
/// open payload. The record went and the note stayed, so any later save carried
/// the note into the vault without its record and the file could be imported all
/// over again, which is exactly the single-use guarantee #180 hardened.
///
/// Nothing is undone on the failure path now. The note and the record are fields
/// of one payload written by one `save_vault` call, so the pairing is structural:
/// this test asserts it in the open payload, on disk after a later save, and
/// through a second offer of the same file.
///
/// The name is the one the pin carried, kept deliberately: `STRESS_REPORT_02.md`
/// was the record of what run 02 observed — removed in #222 and recoverable from
/// this repository's history — so the test it names has to go on existing, which
/// is what carries the finding now that the document does not. What the name
/// describes is now what the test refuses to let happen.
#[test]
fn a_failed_import_save_lets_the_next_save_persist_the_note_without_its_record() {
    let (dir, _ctx, mut app, recipient) = unlocked_recipient("s5_import_save_fails");
    let bytes = agasec_to(&recipient, "Imported");
    let message = message_id_of(&bytes).unwrap();

    // The save fails: the temp file's path is a directory.
    std::fs::create_dir(dir.join(VAULT_TMP)).unwrap();
    offer_and_import(&mut app, &bytes);
    let vault = app.vault.as_ref().unwrap();
    assert!(
        vault.notes.iter().any(|n| n.title == "Imported"),
        "the note stays in the open vault"
    );
    assert!(
        vault.has_imported_message_id(&message),
        "the record stays with it"
    );
    paired(vault, "Imported", &message, "the open payload");
    // And the user is told what is actually true: the note is here, unsaved.
    assert!(
        app.status_message.contains("this session only")
            && app.status_message.contains("not saved"),
        "{}",
        app.status_message
    );

    // Something unrelated is saved later.
    std::fs::remove_dir(dir.join(VAULT_TMP)).unwrap();
    assert!(crate::ui::main_window::persist_vault(&mut app));

    let payload = on_disk(&dir);
    paired(&payload, "Imported", &message, "the saved vault");
    assert!(
        payload.notes.iter().any(|n| n.title == "Imported"),
        "the note is saved"
    );
    assert!(
        payload.has_imported_message_id(&message),
        "the record is saved with the note"
    );
    // So the same file is refused.
    assert!(!accept_message_id(
        app.vault.as_mut().unwrap(),
        &message,
        chrono::Utc::now().timestamp()
    ));
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// The same `.agasec` file, offered again after a failed save and a later
/// successful one, is refused — through the real offer path, not by asking
/// `accept_message_id`.
#[test]
fn the_same_file_offered_again_after_a_failed_save_is_refused() {
    let (dir, _ctx, mut app, recipient) = unlocked_recipient("s5_import_second_offer");
    let bytes = agasec_to(&recipient, "Imported");
    let message = message_id_of(&bytes).unwrap();

    std::fs::create_dir(dir.join(VAULT_TMP)).unwrap();
    offer_and_import(&mut app, &bytes);
    std::fs::remove_dir(dir.join(VAULT_TMP)).unwrap();
    assert!(crate::ui::main_window::persist_vault(&mut app));
    let notes_before = app.vault.as_ref().unwrap().notes.len();

    offer_and_import(&mut app, &bytes);
    assert_eq!(app.status_message, crate::i18n::t().already_imported);
    assert_eq!(
        app.vault.as_ref().unwrap().notes.len(),
        notes_before,
        "the replay must add no second note"
    );
    // And no duplicate record either.
    assert_eq!(
        app.vault
            .as_ref()
            .unwrap()
            .imported_message_ids
            .iter()
            .filter(|(id, _)| id == &message)
            .count(),
        1
    );
    paired(&on_disk(&dir), "Imported", &message, "the saved vault");
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// A failed import save followed by a lock and an unlock: the vault on disk holds
/// neither the note nor its record, and the file is in exactly the status it was
/// in before the failed import — offerable, and it imports.
///
/// The lock goes through `App::lock`, which is where every lock path ends up;
/// nothing is in edit mode here, so Ctrl+L reaches it without saving anything
/// (`cmd_lock_with_save` saves only unsaved edits).
#[test]
fn a_failed_import_save_then_a_lock_leaves_nothing_of_the_import_behind() {
    let (dir, ctx, mut app, recipient) = unlocked_recipient("s5_import_then_lock");
    let bytes = agasec_to(&recipient, "Imported");
    let message = message_id_of(&bytes).unwrap();

    std::fs::create_dir(dir.join(VAULT_TMP)).unwrap();
    offer_and_import(&mut app, &bytes);
    assert!(has_note(&app, "Imported"));
    std::fs::remove_dir(dir.join(VAULT_TMP)).unwrap();

    app.lock();
    assert_eq!(app.screen, crate::app::AppScreen::Lock);
    assert!(app.vault.is_none());

    let payload = on_disk(&dir);
    paired(&payload, "Imported", &message, "the vault after the lock");
    assert!(
        !payload.notes.iter().any(|n| n.title == "Imported"),
        "the unsaved note is gone with the session"
    );
    assert!(
        !payload.has_imported_message_id(&message),
        "and so is its record"
    );

    // The same file, offered to the re-opened vault, is in the status it was in
    // before the failed import: accepted, and imported.
    click_open_vault(&ctx, &mut app, pass_str());
    assert_eq!(app.screen, crate::app::AppScreen::Main);
    app.vault.as_mut().unwrap().identity = Some(recipient.clone());
    offer_and_import(&mut app, &bytes);
    assert_eq!(app.status_message, "Note \"Imported\" imported.");
    let payload = on_disk(&dir);
    paired(&payload, "Imported", &message, "the re-imported vault");
    assert!(payload.has_imported_message_id(&message));
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// A second, different import that succeeds after a failed one: its note and
/// record land, and the first import's pair — which is still in the open payload
/// — goes to disk with them. Both files are then refused.
#[test]
fn a_second_import_that_succeeds_carries_the_first_pair_with_it() {
    let (dir, _ctx, mut app, recipient) = unlocked_recipient("s5_import_second_file");
    let first = agasec_to(&recipient, "First");
    let second = agasec_to(&recipient, "Second");
    let mid_first = message_id_of(&first).unwrap();
    let mid_second = message_id_of(&second).unwrap();
    assert_ne!(mid_first, mid_second, "every send gets a fresh message id");

    std::fs::create_dir(dir.join(VAULT_TMP)).unwrap();
    offer_and_import(&mut app, &first);
    std::fs::remove_dir(dir.join(VAULT_TMP)).unwrap();

    offer_and_import(&mut app, &second);
    assert_eq!(app.status_message, "Note \"Second\" imported.");

    let payload = on_disk(&dir);
    paired(&payload, "Second", &mid_second, "the saved vault");
    assert!(payload.has_imported_message_id(&mid_second));
    // The rule this fix chose — leave both — applied to the first import too:
    // its note and its record were in the payload the successful save wrote.
    paired(&payload, "First", &mid_first, "the saved vault");
    assert!(payload.has_imported_message_id(&mid_first));

    // Neither file can be imported a second time.
    for bytes in [&first, &second] {
        let before = app.vault.as_ref().unwrap().notes.len();
        offer_and_import(&mut app, bytes);
        assert_eq!(app.status_message, crate::i18n::t().already_imported);
        assert_eq!(app.vault.as_ref().unwrap().notes.len(), before);
    }
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// A failed import save with the log already at #180's count bound: the pair
/// still holds, and the only entry the vault loses is the one the cap evicts to
/// make room — not a second one on top of it.
///
/// This is what the old failure path cost beyond the replay hole. Recording the
/// id evicted the oldest entry; forgetting the id again did not put it back, so
/// the log came out one entry short of the imports the vault actually held, and
/// the next save persisted that hole — a file whose entry was evicted for
/// nothing became importable again.
#[test]
fn a_failed_import_save_at_the_count_bound_loses_only_the_evicted_entry() {
    let (dir, _ctx, mut app, recipient) = unlocked_recipient("s5_import_at_the_bound");
    let bytes = agasec_to(&recipient, "Imported");
    let message = message_id_of(&bytes).unwrap();

    // Fill the log to the cap with entries this vault is holding for earlier
    // imports. `nth` is distinct from the message id above by its last byte.
    let nth = |i: usize| {
        let mut id = [0xA5u8; 16];
        id[..8].copy_from_slice(&(i as u64).to_le_bytes());
        id
    };
    {
        let vault = app.vault.as_mut().unwrap();
        for i in 0..MAX_IMPORTED_MESSAGE_IDS {
            vault.record_imported_message_id(nth(i), 1_700_000_000);
        }
        assert_eq!(vault.imported_message_ids.len(), MAX_IMPORTED_MESSAGE_IDS);
    }

    std::fs::create_dir(dir.join(VAULT_TMP)).unwrap();
    offer_and_import(&mut app, &bytes);
    std::fs::remove_dir(dir.join(VAULT_TMP)).unwrap();

    let vault = app.vault.as_ref().unwrap();
    paired(vault, "Imported", &message, "the open payload");
    assert_eq!(
        vault.imported_message_ids.len(),
        MAX_IMPORTED_MESSAGE_IDS,
        "the log is at the cap, not one under it"
    );
    assert!(
        !vault.has_imported_message_id(&nth(0)),
        "the first entry recorded is the one the cap evicts"
    );
    for i in 1..MAX_IMPORTED_MESSAGE_IDS {
        assert!(
            vault.has_imported_message_id(&nth(i)),
            "entry {i} was lost on top of the eviction"
        );
    }

    // And the same holds of the bytes a later save writes.
    assert!(crate::ui::main_window::persist_vault(&mut app));
    let payload = on_disk(&dir);
    paired(&payload, "Imported", &message, "the saved vault");
    assert_eq!(payload.imported_message_ids.len(), MAX_IMPORTED_MESSAGE_IDS);
    assert!(!payload.has_imported_message_id(&nth(0)));
    assert!(payload.has_imported_message_id(&nth(MAX_IMPORTED_MESSAGE_IDS - 1)));
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// The unchanged case, for contrast: an import whose save succeeds writes the
/// note and its record in the one save, selects the note, says so, and refuses
/// the file afterwards.
#[test]
fn an_import_that_saves_writes_the_note_and_its_record_together() {
    let (dir, _ctx, mut app, recipient) = unlocked_recipient("s5_import_succeeds");
    let bytes = agasec_to(&recipient, "Imported");
    let message = message_id_of(&bytes).unwrap();

    offer_and_import(&mut app, &bytes);
    assert_eq!(app.status_message, "Note \"Imported\" imported.");
    assert!(has_note(&app, "Imported"));
    assert_eq!(
        app.selected_note_title(),
        "Imported",
        "the imported note is selected"
    );

    let payload = on_disk(&dir);
    paired(&payload, "Imported", &message, "the saved vault");
    assert!(payload.has_imported_message_id(&message));
    assert!(!accept_message_id(
        app.vault.as_mut().unwrap(),
        &message,
        chrono::Utc::now().timestamp()
    ));
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}
