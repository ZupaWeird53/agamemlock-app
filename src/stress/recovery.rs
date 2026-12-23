//! S2 — interrupted-save recovery, every on-disk permutation.
//!
//! # Invariant
//!
//! The rule is stated in full in the `vault::recovery` module docs, and it is
//! stated **again, independently**, in [`expected`] below — the matrix checks
//! the code against that second statement, never against itself.
//!
//! In short: at startup, with no password, `recover_interrupted_save_in`
//! promotes a **complete** `vault.agamemlock.tmp` over a live file that is
//! absent or whose header will not parse, copying the live file aside first,
//! and does nothing at all otherwise. When the live header parses and a
//! complete temp file of the same vault sits beside it, the choice is
//! **deferred to the first unlock**, where the password decides: whichever
//! file the password opens wins; when both open, the newer by the payload's own
//! `modified_at` wins, a tie going to the temp file; the loser is copied aside
//! to `vault-safety-<ts>.agamemlock`; and no temp file is left behind a
//! successful unlock. One attempt is one charge.
//!
//! One thing was added to that rule after this module was written, and the
//! statement above is the statement *with* it: when the temp file wins and the
//! password does **not** open the live file, the promotion would replace a vault
//! this unlock has proved nothing about, so it is **confirmed** before any file
//! moves. Confirmed, everything below happens exactly as it always did; declined,
//! nothing moves at all. Every cell here whose live file is `BodyDamaged` is one
//! of those, and [`Confirmation`] is how they are answered — through the real
//! screen, by clicking the real button.
//!
//! # What the attacker (or the crash) controls
//!
//! Which files exist in the vault directory and what bytes they hold. Every
//! state below is built directly on disk — no hook, no injection point — which
//! is exactly the set of states a power cut, a torn write or a local user can
//! leave behind.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use super::{fixtures, scratch, snapshot, PASS};
use crate::vault::format::{self, HEADER_LEN};
use crate::vault::recovery::{recover_interrupted_save_in, UNREADABLE_PREFIX, UNREADABLE_SUFFIX};
use crate::vault::storage::{
    decode_for_stress, encode_vault, EncodeOptions, UnlockResult, VAULT_FILE, VAULT_TMP,
};

/// The save an interrupted `atomic_write` was writing: fixture A, one note
/// later, under the same password **and the same salt** — an ordinary save
/// encrypts under the session key, which carries the salt of the file it
/// opened. Its `modified_at` is later than fixture A's.
pub(crate) fn newer_save_of_a() -> &'static Vec<u8> {
    static SAVE: OnceLock<Vec<u8>> = OnceLock::new();
    SAVE.get_or_init(|| {
        let Ok(UnlockResult::Real { mut payload, key }) = decode_for_stress(PASS, &fixtures().a)
        else {
            panic!("fixture A opens");
        };
        payload
            .add_note(
                [0xA2; 16],
                "Later save",
                "the interrupted save",
                1_700_000_100,
            )
            .expect("a second note");
        encode_vault(
            &key,
            &payload,
            &EncodeOptions::plain(fixtures().uuid_a, Some("StressA")),
        )
        .expect("the later save encodes")
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Live {
    Absent,
    Empty,
    HeaderTruncated,
    MagicZeroed,
    AllZeros,
    BodyDamaged,
    Valid,
    ValidWithTrailer,
    Legacy,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tmp {
    Absent,
    Empty,
    TruncatedByOne,
    Complete,
    CompleteWithTrailer,
    Garbage,
}

#[derive(Clone, Copy, Debug)]
struct Extras {
    safety: bool,
    bak: bool,
}

const LIVES: [Live; 9] = [
    Live::Absent,
    Live::Empty,
    Live::HeaderTruncated,
    Live::MagicZeroed,
    Live::AllZeros,
    Live::BodyDamaged,
    Live::Valid,
    Live::ValidWithTrailer,
    Live::Legacy,
];

const TMPS: [Tmp; 6] = [
    Tmp::Absent,
    Tmp::Empty,
    Tmp::TruncatedByOne,
    Tmp::Complete,
    Tmp::CompleteWithTrailer,
    Tmp::Garbage,
];

fn live_bytes(state: Live) -> Option<Vec<u8>> {
    let a = &fixtures().a;
    match state {
        Live::Absent => None,
        Live::Empty => Some(Vec::new()),
        Live::HeaderTruncated => Some(a[..300].to_vec()),
        Live::MagicZeroed => {
            let mut v = a.clone();
            v[0..8].fill(0);
            Some(v)
        }
        Live::AllZeros => Some(vec![0u8; a.len()]),
        Live::BodyDamaged => {
            // What a torn write of `overwrite_with_zeros` leaves when the sector
            // holding the header did not reach the disk and a later one did.
            let mut v = a.clone();
            v[HEADER_LEN..].fill(0);
            Some(v)
        }
        Live::Valid => Some(a.clone()),
        Live::ValidWithTrailer => {
            let mut v = a.clone();
            v.extend_from_slice(&[0x5A; format::COUNTER_TRAILER_LEN]);
            Some(v)
        }
        Live::Legacy => {
            let mut v = a.clone();
            v[format::off::VERSION] = format::LAST_LEGACY_FORMAT_VERSION;
            Some(v)
        }
    }
}

/// The temp file is a save **of the live vault** — the only thing an
/// interrupted `atomic_write` can leave. (It used to be fixture B, a different
/// vault, which startup cannot tell apart from this; at unlock the UUID
/// matters, and a different vault's temp file has its own test below.)
fn tmp_bytes(state: Tmp) -> Option<Vec<u8>> {
    let b = newer_save_of_a();
    match state {
        Tmp::Absent => None,
        Tmp::Empty => Some(Vec::new()),
        Tmp::TruncatedByOne => Some(b[..b.len() - 1].to_vec()),
        Tmp::Complete => Some(b.clone()),
        Tmp::CompleteWithTrailer => {
            let mut v = b.clone();
            v.extend_from_slice(&[0x5A; format::COUNTER_TRAILER_LEN]);
            Some(v)
        }
        Tmp::Garbage => Some((0..1500u32).map(|i| (i * 7 % 251) as u8).collect()),
    }
}

/// What the rule says happens to one directory — stated here from the
/// description of each state, independently of the code under test.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Expected {
    /// Startup promotes the temp file over the live path.
    PromotedAtStartup,
    /// Nothing is decided and nothing changes, at startup or at unlock: there
    /// is no complete temp file, so an unlock is an ordinary one.
    Unchanged,
    /// Startup leaves the directory alone, and the first unlock with the
    /// password decides. Every such cell here has a temp file that is the newer
    /// save of the live vault, so the rule's answer at unlock is: the temp file
    /// opens and is put in place, and the live file is kept aside as a safety
    /// copy.
    ///
    /// This is the form of it for the cells where the password opens the **live
    /// file too**: the rule chooses between two files it has both opened, and
    /// nothing is asked.
    DeferredToUnlockTempWins,
    /// The same answer, reached the same way, for the cells where the password
    /// opens **only the temp file**: the live vault's body is torn, so the
    /// promotion would replace a vault this unlock has proved nothing about, and
    /// the rule confirms before any file moves. Confirmed, everything
    /// [`Expected::DeferredToUnlockTempWins`] asserts holds unchanged.
    DeferredToUnlockTempWinsOnConfirming,
}

fn expected(live: Live, tmp: Tmp) -> Expected {
    // Only a temp file of exactly the length its header describes is one a
    // finished `atomic_write` produced.
    let temp_complete = tmp == Tmp::Complete;
    // Which live states have a header this build reads: the three built from a
    // current-format vault with its first `HEADER_LEN` bytes intact.
    let live_header_parses = matches!(
        live,
        Live::Valid | Live::ValidWithTrailer | Live::BodyDamaged
    );
    // Which of those three the fixtures' password actually opens: the two whose
    // body is intact. `BodyDamaged` keeps a header that parses — which is what
    // makes it a candidate startup must defer — over a body that decrypts to
    // nothing.
    let live_opens = matches!(live, Live::Valid | Live::ValidWithTrailer);
    match (temp_complete, live_header_parses) {
        (false, _) => Expected::Unchanged,
        (true, false) => Expected::PromotedAtStartup,
        // Valid and ValidWithTrailer: both open, the temp file is newer, and the
        // rule may choose freely between two files it has opened.
        (true, true) if live_opens => Expected::DeferredToUnlockTempWins,
        // BodyDamaged: only the temp file opens, so the promotion is confirmed
        // first and the answer after confirming is the same.
        (true, true) => Expected::DeferredToUnlockTempWinsOnConfirming,
    }
}

fn build(dir: &Path, live: Live, tmp: Tmp, extras: Extras) {
    if let Some(bytes) = live_bytes(live) {
        std::fs::write(dir.join(VAULT_FILE), bytes).unwrap();
    }
    if let Some(bytes) = tmp_bytes(tmp) {
        std::fs::write(dir.join(VAULT_TMP), bytes).unwrap();
    }
    if extras.safety {
        std::fs::write(
            dir.join("vault-safety-2026-01-01-000000.agamemlock"),
            &fixtures().a,
        )
        .unwrap();
    }
    if extras.bak {
        std::fs::write(
            dir.join(format!(
                "{UNREADABLE_PREFIX}2026-01-01-000000{UNREADABLE_SUFFIX}"
            )),
            b"an older unreadable fragment",
        )
        .unwrap();
    }
}

// ── Driving the real unlock ──────────────────────────────────────────────────

/// One frame of the application at the lock-screen window size, with `events`
/// delivered in it. Returns every text run painted and where it landed.
pub(crate) fn lock_frame(
    ctx: &egui::Context,
    app: &mut crate::app::App,
    events: Vec<egui::Event>,
) -> Vec<(String, egui::Rect)> {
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
            egui::epaint::Shape::Text(t) if !t.galley.is_empty() => Some((
                t.galley.text().to_owned(),
                t.galley.rect.translate(t.pos.to_vec2()),
            )),
            _ => None,
        })
        .collect()
}

/// Types `password` and clicks **Open vault** on the real lock screen, then
/// waits for the unlock job and applies its outcome — the whole path a user
/// takes: `attempt_unlock` charges and spawns, the worker decodes,
/// `finish_unlock` refunds or does not and moves what it moves.
pub(crate) fn click_open_vault(ctx: &egui::Context, app: &mut crate::app::App, password: &str) {
    // Two frames to let the layout settle before its geometry is read.
    let _ = lock_frame(ctx, app, Vec::new());
    let painted = lock_frame(ctx, app, Vec::new());
    let button = painted
        .iter()
        .find(|(t, _)| t == "Open vault")
        .unwrap_or_else(|| panic!("no Open vault button: {painted:?}"))
        .1
        .center();
    password.clone_into(&mut app.password_input);
    click_at(ctx, app, button);
    app.settle_pending_job(ctx);
}

/// A pointer press and release at `at`, delivered to whatever the current screen
/// has drawn there — two frames, as egui needs the release in its own.
fn click_at(ctx: &egui::Context, app: &mut crate::app::App, at: egui::Pos2) {
    let press = |pressed| egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    let _ = lock_frame(ctx, app, vec![egui::Event::PointerMoved(at), press(true)]);
    let _ = lock_frame(ctx, app, vec![press(false)]);
}

/// Clicks the button painted with exactly `label` on whatever the current screen
/// is, having let its layout settle first.
pub(crate) fn click_button(ctx: &egui::Context, app: &mut crate::app::App, label: &str) {
    let _ = lock_frame(ctx, app, Vec::new());
    let painted = lock_frame(ctx, app, Vec::new());
    let at = painted
        .iter()
        .find(|(t, _)| t == label)
        .unwrap_or_else(|| panic!("no {label:?} button: {painted:?}"))
        .1
        .center();
    click_at(ctx, app, at);
}

/// What a test does about the promotion confirmation an unlock may raise, and
/// what it asserts about whether it was raised at all.
///
/// Every unlock driven from this harness declares one, so a confirmation that
/// appeared where the rule says none should — or failed to appear where it
/// should — fails the test that drove it rather than passing unnoticed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Confirmation {
    /// No confirmation may appear: the password opened the live file too, or
    /// there was nothing to promote.
    NotExpected,
    /// One must appear, and the real button is clicked.
    Confirm,
    /// One must appear, and Cancel is clicked.
    Decline,
}

/// Asserts whether the unlock asked to confirm a promotion, and answers it
/// through the real screen.
///
/// The click goes to the button the dialog actually painted, found by its label,
/// in a frame the lock screen drew — so what is exercised is the whole path a
/// user takes, not a direct call to the handler.
pub(crate) fn answer_the_confirmation(
    ctx: &egui::Context,
    app: &mut crate::app::App,
    answer: Confirmation,
    label: &str,
) {
    use crate::app::ActiveDialog;
    // One frame so the dialog is on screen before anything is asserted about it.
    let _ = lock_frame(ctx, app, Vec::new());
    let asked = app.active_dialog == ActiveDialog::PromoteInterruptedSave;
    let button = match answer {
        Confirmation::NotExpected => {
            assert!(
                !asked,
                "{label}: the unlock asked to confirm a promotion where the rule says it does not"
            );
            return;
        }
        Confirmation::Confirm => {
            assert!(
                asked,
                "{label}: a promotion over a vault this password does not open went \
                 unconfirmed ({:?})",
                app.lock_error
            );
            crate::i18n::t().promote_save_confirm
        }
        Confirmation::Decline => {
            assert!(
                asked,
                "{label}: nothing was asked, so there was nothing to decline ({:?})",
                app.lock_error
            );
            crate::i18n::t().promote_save_cancel
        }
    };
    click_button(ctx, app, button);
    assert_eq!(
        app.active_dialog,
        ActiveDialog::None,
        "{label}: the confirmation is still on screen after it was answered"
    );
}

/// A vault directory holding exactly `files`, an application started on it —
/// so startup recovery has run, as it does for a user — and an unlock with
/// `password` through the lock screen. Returns the application and the
/// directory.
pub(crate) fn unlock_through_the_lock_screen(
    label: &str,
    files: &BTreeMap<String, Vec<u8>>,
    password: &str,
) -> (crate::app::App, PathBuf) {
    unlock_answering(label, files, password, Confirmation::NotExpected)
}

/// [`unlock_through_the_lock_screen`], for the states where the unlock asks
/// before it replaces a vault this password does not open.
///
/// `answer` is checked against what actually happened, so
/// [`Confirmation::NotExpected`] — which every other caller gets — is an
/// assertion that no confirmation appeared, not merely a default.
pub(crate) fn unlock_answering(
    label: &str,
    files: &BTreeMap<String, Vec<u8>>,
    password: &str,
    answer: Confirmation,
) -> (crate::app::App, PathBuf) {
    let dir = crate::platform::redirect_vault_dir(label);
    for (name, bytes) in files {
        std::fs::write(dir.join(name), bytes).unwrap();
    }
    let ctx = crate::app::test_context();
    let mut app = crate::app::App::with_context(&ctx, None);
    click_open_vault(&ctx, &mut app, password);
    answer_the_confirmation(&ctx, &mut app, answer, label);
    (app, dir)
}

pub(crate) fn pass_str() -> &'static str {
    std::str::from_utf8(PASS).expect("the fixture password is ASCII")
}

/// The vault-safety copies in `after` that were not in `before`.
pub(crate) fn new_safety_copies(
    before: &BTreeMap<String, Vec<u8>>,
    after: &BTreeMap<String, Vec<u8>>,
) -> Vec<String> {
    after
        .keys()
        .filter(|name| {
            !before.contains_key(*name)
                && name.starts_with("vault-safety-")
                && name.ends_with(".agamemlock")
        })
        .cloned()
        .collect()
}

/// The container part of a vault file: the header and the body its header
/// describes, without any counter trailer.
pub(crate) fn container(bytes: &[u8]) -> &[u8] {
    let header = format::parse_header(bytes).expect("a container");
    &bytes[..HEADER_LEN + header.body_len()]
}

/// The failure count the trailer of the vault file in `dir` holds.
pub(crate) fn count_on_disk(dir: &Path) -> u32 {
    let bytes = std::fs::read(dir.join(VAULT_FILE)).unwrap();
    let header = format::parse_header(&bytes).unwrap();
    crate::security::attempts::read_state(
        &dir.join(VAULT_FILE),
        &crate::security::attempts::TrailerKey {
            vault_uuid: &header.vault_uuid,
            tpm_supplement: None,
        },
    )
    .unwrap()
    .count
}

/// Whether the application is unlocked on a vault holding the note titled
/// `title`.
pub(crate) fn opened_with_note(app: &crate::app::App, title: &str) -> bool {
    app.screen == crate::app::AppScreen::Main
        && app
            .vault
            .as_ref()
            .is_some_and(|v| v.notes.iter().any(|n| n.title == title))
}

/// The whole matrix: 9 live states × 6 temp states × 4 sets of bystander files
/// = 216 directories, each checked against the rule stated in [`expected`] and
/// against a byte-level snapshot of everything else in it.
///
/// Every cell has a stated expectation. The twelve the rule defers to the
/// first unlock are not dropped: startup is checked to leave them exactly as
/// they were, and each is then unlocked through the real lock screen and
/// checked against the unlock half of the rule.
#[test]
fn every_on_disk_permutation_recovers_by_the_rule() {
    let mut checked = 0usize;
    let mut deferred = 0usize;
    for live in LIVES {
        for tmp in TMPS {
            for (safety, bak) in [(false, false), (true, false), (false, true), (true, true)] {
                let extras = Extras { safety, bak };
                let label = format!("recovery_{live:?}_{tmp:?}_{safety}_{bak}");
                let dir = scratch(&label);
                build(&dir, live, tmp, extras);
                let before = snapshot(&dir);

                let outcome = recover_interrupted_save_in(&dir);
                let after = snapshot(&dir);

                match expected(live, tmp) {
                    Expected::PromotedAtStartup => {
                        let recovered = outcome.unwrap_or_else(|| panic!("{label}: no recovery"));
                        assert_eq!(
                            after.get(VAULT_FILE),
                            before.get(VAULT_TMP),
                            "{label}: the temp file is not what the live path now holds"
                        );
                        assert!(
                            !after.contains_key(VAULT_TMP),
                            "{label}: temp file left behind"
                        );
                        match (before.get(VAULT_FILE), &recovered.preserved) {
                            (Some(old), Some(path)) => assert_eq!(
                                Some(old),
                                after
                                    .get(&path.file_name().unwrap().to_string_lossy().into_owned()),
                                "{label}: the preserved copy is not the old live file"
                            ),
                            (None, None) => {}
                            (old, kept) => panic!(
                                "{label}: live existed: {}, preserved: {kept:?}",
                                old.is_some()
                            ),
                        }
                        // Nothing else moved: every bystander is byte-identical.
                        for (name, bytes) in &before {
                            if name != VAULT_FILE && name != VAULT_TMP {
                                assert_eq!(after.get(name), Some(bytes), "{label}: {name} changed");
                            }
                        }
                        let extra = usize::from(recovered.preserved.is_some());
                        assert_eq!(
                            after.len(),
                            before.len() - usize::from(before.contains_key(VAULT_FILE)) + extra,
                            "{label}: unexpected files: {:?}",
                            after.keys().collect::<Vec<_>>()
                        );
                    }
                    Expected::Unchanged => {
                        assert!(outcome.is_none(), "{label}: recovered when it should not");
                        assert_eq!(
                            before, after,
                            "{label}: a declined recovery changed the directory"
                        );
                    }
                    Expected::DeferredToUnlockTempWins
                    | Expected::DeferredToUnlockTempWinsOnConfirming => {
                        assert!(
                            outcome.is_none(),
                            "{label}: startup decided a deferred cell"
                        );
                        assert_eq!(before, after, "{label}: startup changed a deferred cell");
                        let answer = if expected(live, tmp)
                            == Expected::DeferredToUnlockTempWinsOnConfirming
                        {
                            Confirmation::Confirm
                        } else {
                            Confirmation::NotExpected
                        };
                        deferred_cell_resolves_at_unlock(&label, &before, answer);
                        deferred += 1;
                    }
                }
                let _ = std::fs::remove_dir_all(&dir);
                checked += 1;
            }
        }
    }
    assert_eq!(checked, 216);
    // Three live states whose header parses × one complete temp file × four
    // sets of bystanders — every one of them unlocked for real.
    assert_eq!(deferred, 12);
}

/// The unlock half of a deferred cell: through the real lock screen, with the
/// fixtures' password, the rule says the temp file opens and is put in place,
/// the live file is kept aside byte for byte as it stood (its charge included),
/// no temp file is left, the vault that opened carries no charge, and every
/// bystander is untouched.
///
/// `answer` is the confirmation the cell's own state calls for — `Confirm` where
/// the password opens only the temp file, `NotExpected` where it opens both — and
/// is asserted against what the screen actually did. Everything below is the same
/// either way: confirming changes nothing about the promotion, only who asked for
/// it.
fn deferred_cell_resolves_at_unlock(
    label: &str,
    before: &BTreeMap<String, Vec<u8>>,
    answer: Confirmation,
) {
    let (app, dir) = unlock_answering(&format!("{label}_unlock"), before, pass_str(), answer);
    let after = snapshot(&dir);

    assert!(
        opened_with_note(&app, "Later save"),
        "{label}: the interrupted save is not what opened ({:?})",
        app.lock_error
    );
    assert_eq!(
        after.get(VAULT_FILE),
        before.get(VAULT_TMP),
        "{label}: the interrupted save is not the vault now"
    );
    assert!(
        !after.contains_key(VAULT_TMP),
        "{label}: temp file left behind"
    );
    assert_eq!(
        app.failed_attempts, 0,
        "{label}: a correct password was charged"
    );
    assert_eq!(
        count_on_disk(&dir),
        0,
        "{label}: the vault carries a charge"
    );

    let kept = new_safety_copies(before, &after);
    assert_eq!(
        kept.len(),
        1,
        "{label}: expected one copy aside, got {kept:?}"
    );
    let copy = &after[&kept[0]];
    let old = &before[VAULT_FILE];
    assert_eq!(
        container(copy),
        container(old),
        "{label}: the copy aside is not the old live file"
    );
    assert_eq!(
        copy.len(),
        container(old).len() + format::COUNTER_TRAILER_LEN,
        "{label}: the old file was kept without the trailer it stood with"
    );
    for (name, bytes) in before {
        if name != VAULT_FILE && name != VAULT_TMP {
            assert_eq!(after.get(name), Some(bytes), "{label}: {name} changed");
        }
    }
    assert_eq!(after.len(), before.len(), "{label}: {:?}", after.keys());
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// Recovery is idempotent: a second pass over the directory the first one left
/// finds nothing to do and changes nothing.
#[test]
fn a_second_recovery_pass_is_a_no_op() {
    let dir = scratch("recovery_idempotent");
    build(
        &dir,
        Live::MagicZeroed,
        Tmp::Complete,
        Extras {
            safety: true,
            bak: true,
        },
    );
    assert!(recover_interrupted_save_in(&dir).is_some());
    let once = snapshot(&dir);
    assert!(recover_interrupted_save_in(&dir).is_none());
    assert_eq!(once, snapshot(&dir));
}

/// A promoted temp file is a vault that opens: the file recovery puts in place
/// is the one the interrupted save was writing, under that save's password.
#[test]
fn a_promoted_temp_file_opens_with_its_password() {
    let dir = scratch("recovery_promoted_opens");
    build(
        &dir,
        Live::AllZeros,
        Tmp::Complete,
        Extras {
            safety: false,
            bak: false,
        },
    );
    assert!(recover_interrupted_save_in(&dir).is_some());
    let live = std::fs::read(dir.join(VAULT_FILE)).unwrap();
    assert!(decode_for_stress(PASS, &live).is_ok());
}

/// F-07 (LOCAL — a crash-produced state) — **fixed**. A complete temp file was
/// never promoted over a live file whose header parses, because at startup
/// there is no password and nothing can tell the two apart. Two states reach
/// this and they cost different things:
///
/// 1. **Live intact, temp newer.** Power is lost after the temp file's fsync
///    and before the old vault is overwritten. The live file is the *previous*
///    save; the temp file is the one being written. Recovery kept the old one,
///    the next save overwrote the temp file, and the interrupted save was gone —
///    silently.
/// 2. **Live header intact, body torn.** A torn write of the zero-overwrite
///    that reached a later sector but not the first. Recovery kept the damaged
///    file; the correct password then failed Poly1305, which the lock screen
///    reported — and charged — as a wrong password.
///
/// What it guarantees now: the choice is made at the first unlock, where the
/// password exists to make it (see the `vault::recovery` module docs). In
/// state 1 the interrupted save is what opens and the previous vault is kept
/// aside; in state 2 the correct password opens the vault and costs nothing,
/// and the torn file is kept aside.
///
/// Because the decision moved from recovery to unlock, this pin now drives the
/// real lock screen — startup recovery included, since `App` runs it — rather
/// than `recover_interrupted_save_in` alone. Name and both fixtures kept; the
/// temp file in both is the same vault's later save (see [`tmp_bytes`]).
#[test]
fn finding_f07_a_complete_temp_file_is_not_promoted_over_a_parsable_live_file() {
    // State 1.
    let dir = scratch("recovery_f05_newer_temp");
    build(
        &dir,
        Live::Valid,
        Tmp::Complete,
        Extras {
            safety: false,
            bak: false,
        },
    );
    let files = snapshot(&dir);
    let (app, dir) = unlock_through_the_lock_screen("f07_state_1", &files, pass_str());
    assert!(
        opened_with_note(&app, "Later save"),
        "F-07: the interrupted save was lost — the previous vault opened instead ({:?})",
        app.lock_error
    );
    assert_eq!(
        std::fs::read(dir.join(VAULT_FILE)).unwrap(),
        *newer_save_of_a()
    );
    assert!(!dir.join(VAULT_TMP).exists());
    let after = snapshot(&dir);
    let kept = new_safety_copies(&files, &after);
    assert_eq!(kept.len(), 1, "the previous vault was not kept: {kept:?}");
    assert_eq!(container(&after[&kept[0]]), fixtures().a.as_slice());

    // State 2.
    let dir = scratch("recovery_f05_torn_body");
    build(
        &dir,
        Live::BodyDamaged,
        Tmp::Complete,
        Extras {
            safety: false,
            bak: false,
        },
    );
    let files = snapshot(&dir);
    let torn = files[VAULT_FILE].clone();
    // The torn live file does not open with this password, so the promotion over
    // it is confirmed first — see the module docs.
    let (app, dir) = unlock_answering("f07_state_2", &files, pass_str(), Confirmation::Confirm);
    assert!(
        opened_with_note(&app, "Later save"),
        "F-07: the correct password did not open the vault ({:?})",
        app.lock_error
    );
    assert_eq!(
        app.failed_attempts, 0,
        "F-07: the correct password against the torn live file was charged as a guess"
    );
    assert_eq!(count_on_disk(&dir), 0, "F-07: the vault carries a charge");
    let after = snapshot(&dir);
    let kept = new_safety_copies(&files, &after);
    assert_eq!(kept.len(), 1, "the torn file was not kept: {kept:?}");
    assert_eq!(container(&after[&kept[0]]), container(&torn));
}

// ── The unlock half of the rule, end to end ──────────────────────────────────

/// State 1, end to end: the interrupted save is what opens, the user is told a
/// save was recovered and where the previous vault went, and that previous
/// vault is kept whole — it still opens with its password.
#[test]
fn state_1_the_interrupted_save_opens_and_the_previous_vault_is_kept() {
    let mut files = BTreeMap::new();
    files.insert(VAULT_FILE.to_string(), fixtures().a.clone());
    files.insert(VAULT_TMP.to_string(), newer_save_of_a().clone());
    let (app, dir) = unlock_through_the_lock_screen("recovery_state_1", &files, pass_str());

    assert!(opened_with_note(&app, "Later save"), "{}", app.lock_error);
    let after = snapshot(&dir);
    assert_eq!(after[VAULT_FILE], *newer_save_of_a());
    assert!(!after.contains_key(VAULT_TMP));
    let kept = new_safety_copies(&files, &after);
    assert_eq!(kept.len(), 1, "{kept:?}");
    assert!(
        decode_for_stress(PASS, &after[&kept[0]]).is_ok(),
        "the previous vault was not kept whole"
    );
    assert!(
        app.status_message.contains("recovered") && app.status_message.contains(&kept[0]),
        "the user was not told: {:?}",
        app.status_message
    );
    // Its count stays with it: this attempt's charge, on the file it was taken
    // against, and none on the vault that opened.
    assert_eq!(count_on_disk(&dir), 0);
}

/// State 2, end to end: the correct password opens the vault and costs
/// nothing, and the torn file is kept rather than destroyed.
#[test]
fn state_2_the_correct_password_opens_and_costs_nothing() {
    let mut torn = fixtures().a.clone();
    torn[HEADER_LEN..].fill(0);
    let mut files = BTreeMap::new();
    files.insert(VAULT_FILE.to_string(), torn.clone());
    files.insert(VAULT_TMP.to_string(), newer_save_of_a().clone());
    // Only the temp file opens here, so the promotion is confirmed first.
    let (app, dir) = unlock_answering(
        "recovery_state_2",
        &files,
        pass_str(),
        Confirmation::Confirm,
    );

    assert!(opened_with_note(&app, "Later save"), "{}", app.lock_error);
    assert_eq!(app.failed_attempts, 0);
    assert!(
        app.delay_until.is_none(),
        "a correct password earned a delay"
    );
    assert_eq!(count_on_disk(&dir), 0);
    let after = snapshot(&dir);
    let kept = new_safety_copies(&files, &after);
    assert_eq!(kept.len(), 1, "{kept:?}");
    assert_eq!(container(&after[&kept[0]]), torn.as_slice());
    assert!(
        app.status_message.contains("recovered"),
        "{}",
        app.status_message
    );
}

/// Both files open and the temp file is **older** — contrived by swapping the
/// fixtures, since a real crash cannot produce it. The newer, the live file,
/// opens; the temp file is kept aside, not deleted, and not left where the next
/// save would write over it.
#[test]
fn when_both_open_the_newer_wins_even_when_it_is_the_live_file() {
    let mut files = BTreeMap::new();
    files.insert(VAULT_FILE.to_string(), newer_save_of_a().clone());
    files.insert(VAULT_TMP.to_string(), fixtures().a.clone());
    let (app, dir) = unlock_through_the_lock_screen("recovery_temp_older", &files, pass_str());

    assert!(opened_with_note(&app, "Later save"), "{}", app.lock_error);
    assert_eq!(
        std::fs::read(dir.join(VAULT_FILE)).unwrap(),
        *newer_save_of_a()
    );
    assert!(
        !dir.join(VAULT_TMP).exists(),
        "the older save was left for the next save to destroy"
    );
    let after = snapshot(&dir);
    let kept = new_safety_copies(&files, &after);
    assert_eq!(kept.len(), 1, "{kept:?}");
    assert_eq!(
        after[&kept[0]],
        fixtures().a,
        "the older save was not kept byte for byte"
    );
    assert!(
        app.status_message.contains("older"),
        "{}",
        app.status_message
    );
}

/// A wrong password against both candidates is one attempt: one charge, the
/// same message as a wrong password against the vault alone, and nothing
/// promoted, set aside or renamed.
#[test]
fn a_wrong_password_against_both_candidates_is_one_charge_and_moves_nothing() {
    let mut files = BTreeMap::new();
    files.insert(VAULT_FILE.to_string(), fixtures().a.clone());
    files.insert(VAULT_TMP.to_string(), newer_save_of_a().clone());
    let (app, dir) =
        unlock_through_the_lock_screen("recovery_wrong_both", &files, "not the password");

    assert_eq!(app.screen, crate::app::AppScreen::Lock);
    assert_eq!(
        app.failed_attempts, 1,
        "two candidates cost more than one charge"
    );
    assert_eq!(count_on_disk(&dir), 1);
    assert_eq!(
        app.lock_error,
        crate::vault::error::UnlockFailure::Auth.prompt_message(),
        "not the message a wrong password gets"
    );
    let after = snapshot(&dir);
    assert_eq!(after.len(), 2, "something was moved: {:?}", after.keys());
    assert_eq!(after[VAULT_TMP], *newer_save_of_a());
    assert_eq!(container(&after[VAULT_FILE]), fixtures().a.as_slice());

    // And the same wrong password against the vault alone costs the same.
    let mut alone = BTreeMap::new();
    alone.insert(VAULT_FILE.to_string(), fixtures().a.clone());
    let (single, dir_alone) =
        unlock_through_the_lock_screen("recovery_wrong_alone", &alone, "not the password");
    assert_eq!(single.failed_attempts, app.failed_attempts);
    assert_eq!(single.lock_error, app.lock_error);
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    let _ = std::fs::remove_dir_all(dir_alone.parent().unwrap());
}

/// A complete temp file that belongs to a **different vault** is not a
/// candidate: the live vault opens, and the other vault's file is not
/// promoted, not set aside, not touched.
#[test]
fn a_complete_temp_file_of_another_vault_is_never_promoted() {
    let mut files = BTreeMap::new();
    files.insert(VAULT_FILE.to_string(), fixtures().a.clone());
    files.insert(VAULT_TMP.to_string(), fixtures().b.clone());
    let (app, dir) = unlock_through_the_lock_screen("recovery_other_vault", &files, pass_str());

    assert!(opened_with_note(&app, "Fixture A"), "{}", app.lock_error);
    let after = snapshot(&dir);
    assert_eq!(after[VAULT_FILE], fixtures().a);
    assert_eq!(
        after[VAULT_TMP],
        fixtures().b,
        "another vault's file was touched"
    );
    assert_eq!(after.len(), 2, "{:?}", after.keys());
    assert!(
        crate::vault::recovery::interrupted_save_candidate_in(&dir, &fixtures().a).is_none(),
        "a different UUID must not be offered as a candidate"
    );
}

/// An ordinary unlock — no temp file — derives exactly once. So does an unlock
/// whose interrupted save shares the vault's salt (an ordinary save). Only a
/// save under a fresh salt — a password change, a TPM toggle, a restore — costs
/// a second derivation.
///
/// Driven on this thread through the same two calls the lock screen makes —
/// the candidate lookup, then the unlock job — because the derivation counter
/// is per thread and the lock screen's job runs on a worker.
#[test]
fn an_unlock_with_no_temp_file_derives_exactly_once() {
    use crate::crypto::kdf::derivations_on_this_thread;
    use crate::jobs::{run, Job, Outcome};

    let unlock = |dir: &Path| {
        let live = std::fs::read(dir.join(VAULT_FILE)).unwrap();
        let interrupted_save = crate::vault::recovery::interrupted_save_candidate_in(dir, &live);
        let before = derivations_on_this_thread();
        let Outcome::Unlock(result) = run(Job::Unlock {
            password: zeroize::Zeroizing::new(pass_str().to_string()),
            vault_bytes: live,
            interrupted_save,
        }) else {
            panic!("an unlock job answers with an unlock outcome");
        };
        assert!(result.is_ok());
        derivations_on_this_thread() - before
    };

    let dir = scratch("recovery_one_derivation");
    std::fs::write(dir.join(VAULT_FILE), &fixtures().a).unwrap();
    assert_eq!(unlock(&dir), 1, "an ordinary unlock must derive once");

    std::fs::write(dir.join(VAULT_TMP), newer_save_of_a()).unwrap();
    assert_eq!(
        unlock(&dir),
        1,
        "an ordinary save shares the salt: one derivation"
    );

    let fresh_salt = crate::vault::storage::encode_vault_with_password(
        PASS,
        &crate::notes::model::VaultPayload::new(1_700_000_200),
        &EncodeOptions::plain(fixtures().uuid_a, Some("StressA")),
    )
    .unwrap();
    std::fs::write(dir.join(VAULT_TMP), &fresh_salt).unwrap();
    assert_eq!(
        unlock(&dir),
        2,
        "a fresh salt is the one case that costs two"
    );
}

/// After an unlock has promoted an interrupted save, unlocking again changes
/// nothing: there is no temp file left to decide about, and the second unlock
/// is an ordinary one.
#[test]
fn unlocking_again_after_a_promotion_changes_nothing() {
    let mut files = BTreeMap::new();
    files.insert(VAULT_FILE.to_string(), fixtures().a.clone());
    files.insert(VAULT_TMP.to_string(), newer_save_of_a().clone());
    let (_, dir) = unlock_through_the_lock_screen("recovery_twice", &files, pass_str());
    let once = snapshot(&dir);

    // A second session on the directory the first one left: startup, then an
    // unlock, exactly as a relaunch would.
    let ctx = crate::app::test_context();
    let mut again = crate::app::App::with_context(&ctx, None);
    click_open_vault(&ctx, &mut again, pass_str());
    assert!(
        opened_with_note(&again, "Later save"),
        "{}",
        again.lock_error
    );
    assert!(again.status_message.is_empty(), "{}", again.status_message);
    assert_eq!(snapshot(&dir), once, "a second unlock moved something");
}

/// What an unlock sets aside is named so that Settings counts it and the panic
/// wipe destroys it — the same predicate both use.
#[test]
fn what_an_unlock_sets_aside_is_counted_and_wiped() {
    let mut files = BTreeMap::new();
    files.insert(VAULT_FILE.to_string(), fixtures().a.clone());
    files.insert(VAULT_TMP.to_string(), newer_save_of_a().clone());
    let (_, dir) = unlock_through_the_lock_screen("recovery_set_aside_name", &files, pass_str());
    let kept = new_safety_copies(&files, &snapshot(&dir));
    assert_eq!(kept.len(), 1);
    let name = std::ffi::OsString::from(&kept[0]);
    assert!(crate::backup::restore::is_leftover_vault_file(&name));
    assert!(crate::backup::restore::is_vault_content_file(&name));
}

/// F-10 (NONE in practice) — **fixed**. The preserved copy is named to the
/// second, and `std::fs::copy` overwrote: a second recovery in the same second
/// replaced the first one's preserved fragment.
///
/// What it guarantees now: the copy is claimed with `create_new` under the
/// first unused name (`storage::copy_to_unclaimed_name`), so the fragments
/// already sitting at this second's and the next second's names survive
/// untouched, and the new copy — the live file recovery replaced — lands
/// beside them. Fixture unchanged; the final assertion is inverted.
#[test]
fn finding_f10_a_preserved_fragment_can_be_overwritten_within_one_second() {
    let dir = scratch("recovery_f12_same_second");
    build(
        &dir,
        Live::MagicZeroed,
        Tmp::Complete,
        Extras {
            safety: false,
            bak: false,
        },
    );
    let live_before = std::fs::read(dir.join(VAULT_FILE)).unwrap();
    // The name recovery will choose, for this second and the next — whichever
    // it lands in, a fragment is already sitting there.
    let now = chrono::Utc::now();
    let mut earlier = Vec::new();
    for ts in [now, now + chrono::Duration::seconds(1)] {
        let name = format!(
            "{UNREADABLE_PREFIX}{}{UNREADABLE_SUFFIX}",
            ts.format("%Y-%m-%d-%H%M%S")
        );
        std::fs::write(dir.join(&name), b"an earlier fragment").unwrap();
        earlier.push(dir.join(name));
    }
    let recovered = recover_interrupted_save_in(&dir).expect("recovery runs");
    let preserved = recovered.preserved.expect("the live file was preserved");
    for path in &earlier {
        assert_eq!(
            std::fs::read(path).unwrap(),
            b"an earlier fragment",
            "F-10: the earlier fragment of the same name was overwritten"
        );
        assert_ne!(&preserved, path);
    }
    assert_eq!(
        std::fs::read(&preserved).unwrap(),
        live_before,
        "the new copy holds the file recovery replaced"
    );
    let name = preserved
        .file_name()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    assert!(name.starts_with(UNREADABLE_PREFIX) && name.ends_with(UNREADABLE_SUFFIX));
}

/// Two recoveries inside one second keep two fragments, each holding what that
/// recovery replaced.
#[test]
fn two_recoveries_inside_one_second_keep_both_fragments() {
    let dir = scratch("recovery_two_in_one_second");
    build(
        &dir,
        Live::MagicZeroed,
        Tmp::Complete,
        Extras {
            safety: false,
            bak: false,
        },
    );
    let tmp = std::fs::read(dir.join(VAULT_TMP)).unwrap();
    let first_live = std::fs::read(dir.join(VAULT_FILE)).unwrap();
    let first = recover_interrupted_save_in(&dir)
        .and_then(|r| r.preserved)
        .expect("the first recovery preserves the live file");

    // The same crash again, with a different damaged live file, at once.
    let mut second_live = first_live.clone();
    second_live[20] ^= 0xFF;
    std::fs::write(dir.join(VAULT_FILE), &second_live).unwrap();
    std::fs::write(dir.join(VAULT_TMP), &tmp).unwrap();
    let second = recover_interrupted_save_in(&dir)
        .and_then(|r| r.preserved)
        .expect("the second recovery preserves the live file");

    assert_ne!(first, second, "the two copies must not share a name");
    assert_eq!(std::fs::read(&first).unwrap(), first_live);
    assert_eq!(std::fs::read(&second).unwrap(), second_live);
    for path in [&first, &second] {
        let name = path.file_name().unwrap();
        assert!(
            crate::backup::restore::is_leftover_vault_file(name),
            "{name:?} must still be counted and offered by Settings"
        );
    }
}

/// A directory in which every name a copy made this second (or the next) could
/// take is already taken: recovery ends — it does not loop — and declines to
/// run, touching nothing.
#[test]
fn recovery_with_every_copy_name_taken_ends_and_touches_nothing() {
    use crate::vault::storage::MAX_COPY_NAME_ATTEMPTS;
    let dir = scratch("recovery_every_name_taken");
    build(
        &dir,
        Live::MagicZeroed,
        Tmp::Complete,
        Extras {
            safety: false,
            bak: false,
        },
    );
    let now = chrono::Utc::now();
    for ts in [now, now + chrono::Duration::seconds(1)] {
        let stamp = ts.format("%Y-%m-%d-%H%M%S");
        for n in 1..=MAX_COPY_NAME_ATTEMPTS {
            let name = if n == 1 {
                format!("{UNREADABLE_PREFIX}{stamp}{UNREADABLE_SUFFIX}")
            } else {
                format!("{UNREADABLE_PREFIX}{stamp}-{n}{UNREADABLE_SUFFIX}")
            };
            std::fs::write(dir.join(name), b"taken").unwrap();
        }
    }
    let before = snapshot(&dir);

    assert!(
        recover_interrupted_save_in(&dir).is_none(),
        "with nowhere to keep the live file, recovery must not run"
    );
    assert_eq!(snapshot(&dir), before, "nothing may have changed");
}

/// The file moves an unlock makes act only on the bytes the password opened. A
/// temp file that changed between the read and the move — swapped, truncated,
/// rewritten — is neither promoted nor set aside, and nothing in the directory
/// changes.
#[test]
fn an_unlock_moves_only_the_temp_file_the_password_opened() {
    use crate::vault::recovery::{promote_interrupted_save_in, set_aside_interrupted_save_in};

    let dir = scratch("recovery_changed_under_unlock");
    std::fs::write(dir.join(VAULT_FILE), &fixtures().a).unwrap();
    std::fs::write(dir.join(VAULT_TMP), &fixtures().b).unwrap();
    let before = snapshot(&dir);

    // What the unlock read, and opened, was the later save of A.
    assert!(promote_interrupted_save_in(&dir, newer_save_of_a()).is_err());
    assert!(set_aside_interrupted_save_in(&dir, newer_save_of_a()).is_err());
    assert_eq!(
        snapshot(&dir),
        before,
        "a file the password never opened was moved"
    );
}
