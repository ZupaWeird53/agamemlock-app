//! S1 / S2 of stress run 02 — unlock is now a writing operation.
//!
//! Before #183 an unlock read the vault and either opened it or did not. Now,
//! when a parsable live file sits beside a complete same-vault temp file, the
//! first unlock decides between them, puts one in place and writes a
//! `vault-safety-<ts>.agamemlock` copy of the other: file creation on the
//! authentication path, driven by which password was typed. This module
//! attacks it as a writing path.
//!
//! # The rule, stated here independently of the code
//!
//! [`expected`] below is written from the `vault::recovery` module documentation
//! and the file facts in [`facts`], never from what the code returns:
//!
//! * A temp file is a **candidate** when it is complete (its length is exactly
//!   what its header says) and carries the live file's vault UUID, and the live
//!   file's header parses.
//! * With a candidate, the one password is tried against both. If both open,
//!   the newer by payload `modified_at` wins and a tie goes to the temp file;
//!   if one opens, it wins; if neither, the unlock fails and nothing moves.
//! * **A file at the live path that does not open is two different facts, and
//!   its header tells them apart.** The header's HMAC is keyed by Argon2id over
//!   the typed password and the salt in that same header, so a header that
//!   verifies proves the password; a body that then fails its AEAD tag is a
//!   damaged body, not a rejected password. That unlock is refused, the vault
//!   stays locked, the message says the password was right and the file is
//!   damaged, and **the attempt is not charged**: the charge taken before the
//!   derivation is put back exactly as it stood, so the directory ends
//!   byte-identical to what startup left it. A header that does not verify is an
//!   ordinary failed attempt, charged once (G-08).
//! * **When the winner is the temp file and the password does not open the live
//!   file, the unlock asks before any file moves.** That promotion would replace
//!   a vault this unlock has proved nothing whatever about — the state a crash
//!   during a password change leaves, and equally the state anyone who can write
//!   the folder can build, with nothing in either file to tell the two apart.
//!   Confirmed, the promotion is carried out exactly as this module always
//!   asserted. Declined, not one byte of the directory changes, the vault stays
//!   locked and the attempt is not charged. Where the password opens the live file
//!   **as well**, nothing is asked: that is the case G-05's run settled.
//! * A winning temp file is renamed over the live path after the live file is
//!   copied aside, byte for byte, trailer and all; a winning live file keeps its
//!   place and the temp file is copied aside and removed.
//! * One attempt is one charge, taken before any derivation; a successful
//!   unlock leaves the vault with no trailer. The charge comes back off for an
//!   unlock the password was proved for — and only then.
//! * A live file that is absent or will not parse is startup's business: a
//!   complete temp file is promoted before the lock screen is shown.
//!
//! Every cell is driven through the real lock screen — `App::with_context`
//! (which runs startup recovery), a click on **Open vault**, the unlock job on a
//! worker thread, `finish_unlock` — and checked against a byte-level snapshot
//! of the whole directory.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::OnceLock;

use super::recovery::{
    answer_the_confirmation, click_open_vault, container, count_on_disk, new_safety_copies,
    newer_save_of_a, opened_with_note, pass_str, unlock_answering, unlock_through_the_lock_screen,
    Confirmation,
};
use super::{fixtures, scratch, snapshot, PASS};
use crate::crypto::kdf::SessionKey;
use crate::notes::model::VaultPayload;
use crate::vault::format::{self, COUNTER_TRAILER_LEN, HEADER_LEN};
use crate::vault::storage::{
    decode_for_stress, encode_vault, encode_vault_with_password, EncodeOptions, UnlockResult,
    VAULT_FILE, VAULT_TMP,
};

/// The second password in play: the one a password change moved the vault to,
/// or the one a vault planted by someone else is under.
const OTHER: &str = "Other-Stress-Passw0rd!";
/// A password that opens nothing here.
const WRONG: &str = "not the password";

// ── Fixtures ─────────────────────────────────────────────────────────────────

struct Extra {
    /// Vault A under [`OTHER`], a fresh salt, `modified_at` +50 — the live file
    /// after a password change.
    other_old: Vec<u8>,
    /// Vault A under [`OTHER`], another fresh salt, `modified_at` +60.
    other_new: Vec<u8>,
    /// Vault A under [`OTHER`] **with A's own salt**, `modified_at` +70: a file
    /// that shares the live vault's salt and not its password.
    same_salt_other: Vec<u8>,
}

fn payload(modified: i64, title: &str) -> VaultPayload {
    let mut p = VaultPayload::new(1_700_000_000);
    p.add_note([0xC3; 16], title, "stress run 02", modified)
        .expect("a note");
    p
}

fn extra() -> &'static Extra {
    static E: OnceLock<Extra> = OnceLock::new();
    E.get_or_init(|| {
        let opts = EncodeOptions::plain(fixtures().uuid_a, Some("StressA"));
        let salt_a = format::parse_header(&fixtures().a).unwrap().real_salt;
        let same_salt_key = SessionKey::for_salt(
            OTHER.as_bytes(),
            salt_a,
            &crate::crypto::kdf::KdfParams::DEFAULT,
        )
        .unwrap();
        Extra {
            other_old: encode_vault_with_password(
                OTHER.as_bytes(),
                &payload(1_700_000_050, "Other old"),
                &opts,
            )
            .unwrap(),
            other_new: encode_vault_with_password(
                OTHER.as_bytes(),
                &payload(1_700_000_060, "Other new"),
                &opts,
            )
            .unwrap(),
            same_salt_other: encode_vault(
                &same_salt_key,
                &payload(1_700_000_070, "Same salt other"),
                &opts,
            )
            .unwrap(),
        }
    })
}

fn torn(bytes: &[u8]) -> Vec<u8> {
    let mut v = bytes.to_vec();
    v[HEADER_LEN..].fill(0);
    v
}

// ── The states ───────────────────────────────────────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Live {
    /// Fixture A: opens with PASS.
    A,
    /// A later save of A: opens with PASS, newer than A.
    ALater,
    /// A under OTHER: what the live file is after a password change.
    Other,
    /// A with its body zeroed and its header intact: a torn write.
    Torn,
    /// Fixture B, a different vault.
    B,
    /// No live file.
    Absent,
    /// A live file of zeros: its header does not parse.
    Zeroed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tmp {
    Absent,
    /// A later save of A — what an interrupted ordinary save leaves.
    ALater,
    /// Fixture A itself: older than [`Live::ALater`].
    A,
    /// A under OTHER, fresh salt — an interrupted password change.
    Other,
    /// The later save of A with its body zeroed, complete length.
    Torn,
    /// The later save of A one byte short: not complete.
    Short,
    /// Fixture B: a different vault.
    B,
    /// A under OTHER with A's own salt.
    SameSaltOther,
}

pub(crate) const LIVES: [Live; 7] = [
    Live::A,
    Live::ALater,
    Live::Other,
    Live::Torn,
    Live::B,
    Live::Absent,
    Live::Zeroed,
];
pub(crate) const TMPS: [Tmp; 8] = [
    Tmp::Absent,
    Tmp::ALater,
    Tmp::A,
    Tmp::Other,
    Tmp::Torn,
    Tmp::Short,
    Tmp::B,
    Tmp::SameSaltOther,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Pw {
    Pass,
    Wrong,
    Other,
}

impl Pw {
    fn text(self) -> &'static str {
        match self {
            Self::Pass => pass_str(),
            Self::Wrong => WRONG,
            Self::Other => OTHER,
        }
    }
}

fn live_bytes(l: Live) -> Option<Vec<u8>> {
    match l {
        Live::A => Some(fixtures().a.clone()),
        Live::ALater => Some(newer_save_of_a().clone()),
        Live::Other => Some(extra().other_old.clone()),
        Live::Torn => Some(torn(&fixtures().a)),
        Live::B => Some(fixtures().b.clone()),
        Live::Absent => None,
        Live::Zeroed => Some(vec![0u8; fixtures().a.len()]),
    }
}

fn tmp_bytes(t: Tmp) -> Option<Vec<u8>> {
    match t {
        Tmp::Absent => None,
        Tmp::ALater => Some(newer_save_of_a().clone()),
        Tmp::A => Some(fixtures().a.clone()),
        Tmp::Other => Some(extra().other_new.clone()),
        Tmp::Torn => Some(torn(newer_save_of_a())),
        Tmp::Short => {
            let v = newer_save_of_a();
            Some(v[..v.len() - 1].to_vec())
        }
        Tmp::B => Some(fixtures().b.clone()),
        Tmp::SameSaltOther => Some(extra().same_salt_other.clone()),
    }
}

// ── What each file is, stated from how it was built ─────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Salt {
    A,
    OtherOld,
    OtherNew,
    B,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Uuid {
    A,
    B,
}

#[derive(Clone, Copy, Debug)]
struct Facts {
    uuid: Uuid,
    salt: Salt,
    /// Which password opens the file — header and body both.
    opens_with: Option<Pw>,
    /// Which password the file's **header** authenticates under, whatever its
    /// body then does.
    ///
    /// The same password that opens it for every fixture here but the two torn
    /// ones: a header is written under the key the file was encrypted with, so a
    /// file that opens has a header that verifies. A torn file is a real header
    /// over a zeroed body ([`torn`]), so its header verifies under the password
    /// that wrote it and its body cannot — which is the whole of G-08's state.
    header_verifies_with: Option<Pw>,
    modified: i64,
    note: &'static str,
}

/// A torn file's facts: the live vault's own header over a zeroed body.
///
/// The same for both torn fixtures — `torn(&fixtures().a)` and
/// `torn(newer_save_of_a())` — because both are vault A's salt and password with
/// the body filled with zeros, and `modified_at` and the note are facts about a
/// body neither of them has.
fn torn_facts() -> Facts {
    Facts {
        uuid: Uuid::A,
        salt: Salt::A,
        opens_with: None,
        header_verifies_with: Some(Pw::Pass),
        modified: 0,
        note: "",
    }
}

fn live_facts(l: Live) -> Option<Facts> {
    let f = |uuid, salt, opens_with, modified, note| {
        Some(Facts {
            uuid,
            salt,
            opens_with,
            header_verifies_with: opens_with,
            modified,
            note,
        })
    };
    match l {
        Live::A => f(Uuid::A, Salt::A, Some(Pw::Pass), 1_700_000_000, "Fixture A"),
        Live::ALater => f(
            Uuid::A,
            Salt::A,
            Some(Pw::Pass),
            1_700_000_100,
            "Later save",
        ),
        Live::Other => f(
            Uuid::A,
            Salt::OtherOld,
            Some(Pw::Other),
            1_700_000_050,
            "Other old",
        ),
        Live::Torn => Some(torn_facts()),
        Live::B => f(Uuid::B, Salt::B, Some(Pw::Pass), 1_700_000_000, "Fixture B"),
        Live::Absent | Live::Zeroed => None,
    }
}

/// `None` for a temp file that is absent or not complete.
fn tmp_facts(t: Tmp) -> Option<Facts> {
    let f = |uuid, salt, opens_with, modified, note| {
        Some(Facts {
            uuid,
            salt,
            opens_with,
            header_verifies_with: opens_with,
            modified,
            note,
        })
    };
    match t {
        Tmp::Absent | Tmp::Short => None,
        Tmp::ALater => f(
            Uuid::A,
            Salt::A,
            Some(Pw::Pass),
            1_700_000_100,
            "Later save",
        ),
        Tmp::A => f(Uuid::A, Salt::A, Some(Pw::Pass), 1_700_000_000, "Fixture A"),
        Tmp::Other => f(
            Uuid::A,
            Salt::OtherNew,
            Some(Pw::Other),
            1_700_000_060,
            "Other new",
        ),
        Tmp::Torn => Some(torn_facts()),
        Tmp::B => f(Uuid::B, Salt::B, Some(Pw::Pass), 1_700_000_000, "Fixture B"),
        Tmp::SameSaltOther => f(
            Uuid::A,
            Salt::A,
            Some(Pw::Other),
            1_700_000_070,
            "Same salt other",
        ),
    }
}

// ── The rule ─────────────────────────────────────────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Moved {
    Nothing,
    /// The temp file was put in place at unlock; the live file is kept aside.
    Promoted,
    /// The live file won; the temp file is kept aside and removed.
    SetAside,
    /// Startup promoted the temp file before the lock screen was shown.
    PromotedAtStartup,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Expected {
    /// No vault at all: not an unlock. Not run.
    NoVault,
    /// The live file is not a container: the unlock reports it as such, which
    /// is not a guess and costs no attempt, and nothing is written.
    Refused,
    /// The password opens nothing and no header verifies under it: one charge,
    /// nothing moves.
    Fails,
    /// The file at the live path did not open, and its **header** verified under
    /// the password anyway: the password is proved and the body is damaged.
    ///
    /// The vault stays locked and the attempt is **not** charged — the charge
    /// taken before the derivation is put back exactly as it stood, so the
    /// directory is byte-identical to what startup left, trailer and all. The
    /// message says the password was right and where the vault may still be; it
    /// is not the wrong-password wording. G-08.
    Damaged,
    Opens {
        note: &'static str,
        moved: Moved,
    },
    /// The password opens the interrupted save and **not** the live file, so the
    /// promotion is offered and the answer decides.
    ///
    /// Declined: nothing moves, the vault stays locked, the attempt is not
    /// charged and the directory is byte-identical to what startup left.
    /// Confirmed: exactly `Opens { note, Moved::Promoted }` — the cell this was
    /// before the confirmation existed, asserted unchanged.
    Confirms {
        note: &'static str,
    },
}

pub(crate) fn candidate(l: Live, t: Tmp) -> bool {
    match (live_facts(l), tmp_facts(t)) {
        (Some(live), Some(tmp)) => live.uuid == tmp.uuid,
        _ => false,
    }
}

/// What the rule says when the file at the live path did not open.
///
/// Two outcomes, and the header decides between them. The header's HMAC is
/// keyed by Argon2id over the typed password and the salt in that same header
/// and nothing else, so a header that verifies could only have been written by
/// someone holding the password: verifying it **proves the password**, and what
/// follows is a fact about the file rather than about the password. A body that
/// then fails its AEAD tag is [`Expected::Damaged`] — not a guess, not charged.
/// A header that does not verify is an ordinary failed attempt, whether the
/// password was wrong or the header was edited.
fn refused(live: Facts, pw: Pw) -> Expected {
    if live.header_verifies_with == Some(pw) {
        Expected::Damaged
    } else {
        Expected::Fails
    }
}

fn expected(l: Live, t: Tmp, pw: Pw) -> Expected {
    let Some(live) = live_facts(l) else {
        // Absent or unparsable: startup promotes a complete temp file.
        return match (tmp_facts(t), l) {
            (Some(tmp), _) if tmp.opens_with == Some(pw) => Expected::Opens {
                note: tmp.note,
                moved: Moved::PromotedAtStartup,
            },
            // Startup put the temp file at the live path, so the temp file *is*
            // the live vault this unlock meets and its header decides, exactly as
            // any live file's does.
            (Some(tmp), _) => refused(tmp, pw),
            (None, Live::Absent) => Expected::NoVault,
            (None, _) => Expected::Refused,
        };
    };
    let live_opens = live.opens_with == Some(pw);
    if !candidate(l, t) {
        return if live_opens {
            Expected::Opens {
                note: live.note,
                moved: Moved::Nothing,
            }
        } else {
            refused(live, pw)
        };
    }
    let tmp = tmp_facts(t).expect("a candidate is complete");
    let tmp_opens = tmp.opens_with == Some(pw);
    match (live_opens, tmp_opens) {
        (true, true) if tmp.modified >= live.modified => Expected::Opens {
            note: tmp.note,
            moved: Moved::Promoted,
        },
        (true, _) => Expected::Opens {
            note: live.note,
            moved: Moved::SetAside,
        },
        // The one cell shape the confirmation changed: a promotion over a live
        // file this password does not open. A temp file that opens wins whatever
        // the live file's header did — the vault is recoverable, which is a
        // better answer than a message about damage — so this arm comes before
        // the damaged-body one below, and the confirmation is asked exactly where
        // it always was.
        (false, true) => Expected::Confirms { note: tmp.note },
        (false, false) => refused(live, pw),
    }
}

/// How many Argon2id derivations the rule implies for one unlock: one for the
/// live file, and one more only for a candidate under a different salt.
fn expected_derivations(l: Live, t: Tmp) -> usize {
    let Some(live) = live_facts(l) else {
        return 1;
    };
    match tmp_facts(t) {
        Some(tmp) if candidate(l, t) && tmp.salt != live.salt => 2,
        _ => 1,
    }
}

// ── Driving one cell ─────────────────────────────────────────────────────────

fn files_for(l: Live, t: Tmp) -> BTreeMap<String, Vec<u8>> {
    let mut files = BTreeMap::new();
    if let Some(b) = live_bytes(l) {
        files.insert(VAULT_FILE.to_string(), b);
    }
    if let Some(b) = tmp_bytes(t) {
        files.insert(VAULT_TMP.to_string(), b);
    }
    files
}

/// Files in `after` that were not in `before`, the live path aside.
fn new_files<'a>(
    before: &'a BTreeMap<String, Vec<u8>>,
    after: &'a BTreeMap<String, Vec<u8>>,
) -> Vec<&'a String> {
    after
        .keys()
        .filter(|k| !before.contains_key(*k) && k.as_str() != VAULT_FILE)
        .collect()
}

/// The directory as the lock screen finds it: what startup recovery leaves.
/// For a live file that is absent or will not parse beside a complete temp
/// file, that is the temp file at the live path and — when there was a live
/// file — one `vault-unreadable-*.bak` beside it.
fn after_startup(
    l: Live,
    t: Tmp,
    files: &BTreeMap<String, Vec<u8>>,
) -> (BTreeMap<String, Vec<u8>>, usize) {
    if live_facts(l).is_some() || tmp_facts(t).is_none() {
        return (files.clone(), 0);
    }
    let mut after = files.clone();
    let tmp = after.remove(VAULT_TMP).expect("a complete temp file");
    let bak = usize::from(after.insert(VAULT_FILE.to_string(), tmp).is_some());
    (after, bak)
}

/// A cell whose promotion is confirmed, **declined**: nothing moves, the vault
/// stays locked, the attempt is not charged, and the directory is byte-for-byte
/// what startup left it — trailer included, because the charge is refunded.
///
/// Run in a directory of its own, before the confirmed run, so that neither
/// answer can be reading the other's leftovers.
fn check_a_declined_promotion(label: &str, files: &BTreeMap<String, Vec<u8>>, pw: Pw) {
    let (app, dir) = unlock_answering(label, files, pw.text(), Confirmation::Decline);
    let after = snapshot(&dir);
    assert_eq!(
        app.screen,
        crate::app::AppScreen::Lock,
        "{label}: a declined promotion opened a vault"
    );
    assert!(app.vault.is_none(), "{label}: a vault is open");
    assert!(app.session_key.is_none(), "{label}: a key was kept");
    assert_eq!(
        app.lock_error,
        crate::vault::recovery::NOTICE_PROMOTION_DECLINED,
        "{label}: the screen does not say what was not done"
    );
    assert_eq!(
        app.failed_attempts, 0,
        "{label}: declining was charged as a guess"
    );
    assert!(
        app.delay_until.is_none(),
        "{label}: declining earned a wait"
    );
    assert_eq!(
        after,
        *files,
        "{label}: declining changed the directory: {:?}",
        after.keys()
    );
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// Runs one cell through the real lock screen and checks it against the rule.
#[allow(clippy::too_many_lines)] // one arm per outcome the rule allows
fn check_cell(l: Live, t: Tmp, pw: Pw) {
    let want = expected(l, t, pw);
    let label = format!("s2u_{l:?}_{t:?}_{pw:?}");
    if want == Expected::NoVault {
        return;
    }
    let files = files_for(l, t);
    // A cell the rule now confirms is two runs: declining, which must change
    // nothing, and then confirming, which must do what this cell always did.
    // `Confirms` carries no `Moved` of its own for exactly that reason — the
    // confirmed outcome is the old cell, stated once.
    let (want, answer) = match want {
        Expected::Confirms { note } => {
            check_a_declined_promotion(&format!("{label}_declined"), &files, pw);
            (
                Expected::Opens {
                    note,
                    moved: Moved::Promoted,
                },
                Confirmation::Confirm,
            )
        }
        other => (other, Confirmation::NotExpected),
    };
    let (mut app, dir) = unlock_answering(&label, &files, pw.text(), answer);
    let after = snapshot(&dir);
    // What the unlock itself is judged against: the folder after startup.
    let (before, startup_baks) = after_startup(l, t, &files);
    let auth = crate::vault::error::UnlockFailure::Auth.prompt_message();
    let damaged = crate::vault::error::UnlockFailure::DamagedBody.prompt_message();

    match want {
        // Both are rewritten above: `NoVault` returns, `Confirms` becomes the
        // `Opens` arm once the answer is in.
        Expected::NoVault | Expected::Confirms { .. } => unreachable!(),
        Expected::Refused => {
            assert_eq!(app.screen, crate::app::AppScreen::Lock, "{label}");
            // Not a container: `Malformed`, decided before any password is
            // used, and so never charged (`UnlockFailure::charges_attempt`).
            assert_eq!(
                app.lock_error,
                crate::vault::error::UnlockFailure::Malformed.prompt_message(),
                "{label}"
            );
            assert_eq!(app.failed_attempts, 0, "{label}: a refused attempt charged");
            assert_eq!(after, before, "{label}: a refused attempt wrote something");
        }
        // G-08: the live file's header proves the password and its body is
        // damaged. Not a guess, so not charged — and the give-back puts the
        // trailer back as it stood rather than removing it, which for a fixture
        // that carries none is the same bytes either way.
        Expected::Damaged => {
            assert_eq!(app.screen, crate::app::AppScreen::Lock, "{label}");
            assert!(app.vault.is_none(), "{label}: a damaged vault opened");
            assert!(app.session_key.is_none(), "{label}: a key was kept");
            assert_eq!(app.lock_error, damaged, "{label}");
            assert_ne!(app.lock_error, auth, "{label}");
            assert_eq!(
                app.failed_attempts, 0,
                "{label}: a password the live header proved was charged"
            );
            assert!(
                app.delay_until.is_none(),
                "{label}: a password the live header proved earned a wait"
            );
            assert_eq!(
                count_on_disk(&dir),
                0,
                "{label}: the charge was not given back"
            );
            // Nothing survives the attempt: no new file, and every file that was
            // there byte for byte, the live one included — its trailer put back
            // as it stood.
            assert_eq!(
                new_files(&before, &after).len(),
                startup_baks,
                "{label}: {:?}",
                after.keys()
            );
            for (name, bytes) in &before {
                assert_eq!(after.get(name), Some(bytes), "{label}: {name} changed");
            }
        }
        Expected::Fails => {
            assert_eq!(app.screen, crate::app::AppScreen::Lock, "{label}");
            assert_eq!(app.lock_error, auth, "{label}");
            assert_eq!(app.failed_attempts, 1, "{label}: one attempt, one charge");
            assert_eq!(count_on_disk(&dir), 1, "{label}: the charge is not on disk");
            // What a failed attempt may write: the charge, appended to the live
            // file, and nothing else anywhere.
            assert_eq!(
                new_files(&before, &after).len(),
                startup_baks,
                "{label}: {:?}",
                after.keys()
            );
            for (name, bytes) in &before {
                if name == VAULT_FILE {
                    assert_eq!(
                        container(&after[name]),
                        container(bytes),
                        "{label}: a failed unlock changed the vault itself"
                    );
                    assert_eq!(
                        after[name].len(),
                        container(bytes).len() + COUNTER_TRAILER_LEN
                    );
                } else {
                    assert_eq!(after.get(name), Some(bytes), "{label}: {name} changed");
                }
            }
        }
        Expected::Opens { note, moved } => {
            assert!(
                opened_with_note(&app, note),
                "{label}: expected {note:?} to open ({:?})",
                app.lock_error
            );
            assert_eq!(app.failed_attempts, 0, "{label}");
            assert!(app.delay_until.is_none(), "{label}");
            assert_eq!(
                count_on_disk(&dir),
                0,
                "{label}: the vault that opened is charged"
            );
            let live_after = &after[VAULT_FILE];
            // The key the session holds is for the file now at the live path.
            let salt = format::parse_header(live_after).unwrap().real_salt;
            assert_eq!(
                app.session_key.as_ref().map(|k| *k.salt()),
                Some(salt),
                "{label}: the session key is for another file"
            );
            let created = new_files(&before, &after);
            match moved {
                Moved::Nothing => {
                    assert!(created.is_empty(), "{label}: {created:?}");
                    assert_eq!(container(live_after), container(&before[VAULT_FILE]));
                    assert_eq!(after.get(VAULT_TMP), before.get(VAULT_TMP), "{label}");
                }
                Moved::Promoted => {
                    assert_eq!(Some(live_after), before.get(VAULT_TMP), "{label}");
                    assert!(!after.contains_key(VAULT_TMP), "{label}");
                    let kept = new_safety_copies(&before, &after);
                    assert_eq!(kept.len(), 1, "{label}: {created:?}");
                    assert_eq!(created.len(), 1, "{label}: {created:?}");
                    let copy = &after[&kept[0]];
                    assert_eq!(container(copy), container(&before[VAULT_FILE]), "{label}");
                    assert_eq!(
                        copy.len(),
                        container(&before[VAULT_FILE]).len() + COUNTER_TRAILER_LEN,
                        "{label}: the live file was not kept as it stood, with its charge"
                    );
                }
                Moved::SetAside => {
                    assert_eq!(container(live_after), container(&before[VAULT_FILE]));
                    assert!(!after.contains_key(VAULT_TMP), "{label}");
                    let kept = new_safety_copies(&before, &after);
                    assert_eq!(kept.len(), 1, "{label}: {created:?}");
                    assert_eq!(created.len(), 1, "{label}: {created:?}");
                    assert_eq!(Some(&after[&kept[0]]), before.get(VAULT_TMP), "{label}");
                }
                Moved::PromotedAtStartup => {
                    assert_eq!(Some(live_after), files.get(VAULT_TMP), "{label}");
                    assert!(!after.contains_key(VAULT_TMP), "{label}");
                    assert_eq!(created.len(), startup_baks, "{label}: {created:?}");
                }
            }
            // A save from the session that opened succeeds — the #182 salt check
            // does not refuse a legitimate one — and what it wrote opens with the
            // same password and holds the same note.
            assert!(
                crate::ui::main_window::persist_vault(&mut app),
                "{label}: a legitimate save was refused: {}",
                app.status_message
            );
            let saved = std::fs::read(dir.join(VAULT_FILE)).unwrap();
            let Ok(UnlockResult::Real { payload, .. }) =
                decode_for_stress(pw.text().as_bytes(), &saved)
            else {
                panic!("{label}: the saved vault does not open with the same password");
            };
            assert!(payload.notes.iter().any(|n| n.title == note), "{label}");
        }
    }
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

fn check_row(l: Live, pws: &[Pw]) -> usize {
    let mut n = 0;
    for t in TMPS {
        for &pw in pws {
            if expected(l, t, pw) != Expected::NoVault {
                check_cell(l, t, pw);
                n += 1;
            }
        }
    }
    n
}

// Gate: the right password and a wrong one, every live state, every temp state.
// Split by live state so the rows run in parallel.

#[test]
fn unlock_matrix_live_a() {
    assert_eq!(check_row(Live::A, &[Pw::Pass, Pw::Wrong]), 16);
}
#[test]
fn unlock_matrix_live_a_later() {
    assert_eq!(check_row(Live::ALater, &[Pw::Pass, Pw::Wrong]), 16);
}
#[test]
fn unlock_matrix_live_under_another_password() {
    assert_eq!(check_row(Live::Other, &[Pw::Pass, Pw::Wrong]), 16);
}
#[test]
fn unlock_matrix_live_torn() {
    assert_eq!(check_row(Live::Torn, &[Pw::Pass, Pw::Wrong]), 16);
}
#[test]
fn unlock_matrix_live_another_vault() {
    assert_eq!(check_row(Live::B, &[Pw::Pass, Pw::Wrong]), 16);
}
#[test]
fn unlock_matrix_live_absent_or_unparsable() {
    let n = check_row(Live::Absent, &[Pw::Pass]) + check_row(Live::Zeroed, &[Pw::Pass]);
    // Absent × {absent, short} is no vault at all, and is not an unlock.
    assert_eq!(n, 14);
}

/// Heavy: the whole matrix under all three passwords, the second password
/// included — 7 × 8 × 3 cells less the two with no vault.
#[test]
#[ignore = "heavy tier: 162 real unlocks through the lock screen, a few minutes; run by hand with --ignored heavy_"]
fn heavy_the_whole_unlock_matrix_under_every_password() {
    let mut n = 0;
    for l in LIVES {
        n += check_row(l, &[Pw::Pass, Pw::Wrong, Pw::Other]);
    }
    assert_eq!(n, 7 * 8 * 3 - 2 * 3);
}

/// G-08 (LOCAL; always there) — **fixed**. A live vault whose header survived a
/// torn write and whose body did not, with **no** temp file beside it, charged
/// the correct password as a wrong one: the header MAC verified under the
/// password — which proves it — the body then failed its tag, and the decoder
/// reported `Auth`, so the lock screen said "Wrong password.", charged the
/// attempt, and sent the owner looking for another password while the file was
/// the problem. F-07's state 2 was this torn file *with* a temp file beside it,
/// and #183 fixed that case only; the first report's Part E does not mention the
/// case without one.
///
/// What it guarantees now: the decoder reports the two facts it actually has —
/// the password is right, the contents are damaged (`UnlockFailure::DamagedBody`)
/// — and the lock screen prices that as what it is. **The attempt is not
/// charged**, and not charged means the trailer goes back exactly as it stood, so
/// the file is byte-identical afterwards. The vault still does not open, because
/// its contents are gone; what changed is that the owner is told so and is not
/// walked up the schedule for it. The message names where the vault may still be.
///
/// The unlock matrix states the same thing as the rule's own outcome for that
/// cell (`s2u_Torn_Absent_Pass`, and every other torn-live cell the password's
/// header verifies for); this pins it by itself. Name and fixture kept.
#[test]
fn a_torn_vault_with_no_temp_file_charges_the_correct_password() {
    let mut files = BTreeMap::new();
    files.insert(VAULT_FILE.to_string(), torn(&fixtures().a));
    let before = files[VAULT_FILE].clone();
    let (app, dir) = unlock_through_the_lock_screen("s1_g08_torn", &files, pass_str());
    assert_eq!(app.screen, crate::app::AppScreen::Lock);
    assert!(app.vault.is_none(), "G-08: a damaged vault opened");
    assert_eq!(
        app.failed_attempts, 0,
        "G-08: the correct password is charged"
    );
    assert!(
        app.delay_until.is_none(),
        "G-08: the correct password earned a wait"
    );
    assert_eq!(
        app.lock_error,
        crate::vault::error::UnlockFailure::DamagedBody.prompt_message(),
        "G-08: the screen does not say the password was right"
    );
    assert_ne!(
        app.lock_error,
        crate::vault::error::UnlockFailure::Auth.prompt_message(),
        "G-08: the screen still says the password was wrong"
    );
    assert_eq!(count_on_disk(&dir), 0, "G-08: the charge is on disk");
    // Not charged, to the byte: the charge taken before the derivation is put
    // back, and nothing else in the folder is written either.
    assert_eq!(
        std::fs::read(dir.join(VAULT_FILE)).unwrap(),
        before,
        "G-08: the attempt left something behind in the vault file"
    );
    assert_eq!(snapshot(&dir), files, "G-08: the attempt wrote a file");
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// The other half of G-08's state, and the half that must not have moved: the
/// **wrong** password against the same torn vault.
///
/// The header does not verify under it, so nothing about the body is looked at
/// and nothing about it is said. One charge, "Wrong password.", exactly as before
/// the fix — damaging a body must not make a guess cheaper or more informative.
#[test]
fn a_torn_vault_charges_a_wrong_password_exactly_as_it_always_did() {
    let mut files = BTreeMap::new();
    files.insert(VAULT_FILE.to_string(), torn(&fixtures().a));
    let (app, dir) = unlock_through_the_lock_screen("s1_g08_torn_wrong", &files, WRONG);
    assert_eq!(app.screen, crate::app::AppScreen::Lock);
    assert_eq!(
        app.lock_error,
        crate::vault::error::UnlockFailure::Auth.prompt_message(),
        "a wrong password against a damaged body learns something about it"
    );
    assert_eq!(app.failed_attempts, 1, "a guess went uncharged");
    assert_eq!(count_on_disk(&dir), 1, "the charge is not on disk");
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// A damaged **header** rather than a damaged body: still `Auth`, still charged.
///
/// The distinction the fix rests on is the header *verifying*, not damage in
/// general. This file's body is untouched and would open; one flipped bit in the
/// header's HMAC is enough that no key derived from any password verifies it, so
/// the attempt is indistinguishable from a wrong password and is priced as one.
#[test]
fn a_vault_with_a_damaged_header_still_charges_the_correct_password() {
    let mut damaged = fixtures().a.clone();
    damaged[HEADER_LEN - 1] ^= 0x01;
    // Structurally a container still: `parse_header` reads plaintext lengths and
    // never the HMAC, so this reaches the password check rather than `Malformed`.
    assert!(format::parse_header(&damaged).is_ok());
    let mut files = BTreeMap::new();
    files.insert(VAULT_FILE.to_string(), damaged);
    let (app, dir) = unlock_through_the_lock_screen("s1_g08_torn_header", &files, pass_str());
    assert_eq!(app.screen, crate::app::AppScreen::Lock);
    assert_eq!(
        app.lock_error,
        crate::vault::error::UnlockFailure::Auth.prompt_message(),
        "a header that does not verify said something about the password"
    );
    assert_eq!(
        app.failed_attempts, 1,
        "an attempt no header verified for went uncharged"
    );
    assert_eq!(count_on_disk(&dir), 1, "the charge is not on disk");
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// Repeated correct passwords against a torn body: the count never climbs and the
/// throttle never engages.
///
/// The owner of a damaged vault will try more than once — that is what people do
/// when a file will not open. Before the fix each try cost an attempt and the
/// fourth walked them into the ten-minute tier, for a password that was right
/// every time. Five rounds here, in one session on one folder, and the file is
/// byte-identical after each.
#[test]
fn repeated_correct_passwords_against_a_torn_body_cost_nothing() {
    let dir = crate::platform::redirect_vault_dir("s1_g08_repeated");
    let torn_bytes = torn(&fixtures().a);
    std::fs::write(dir.join(VAULT_FILE), &torn_bytes).unwrap();
    let before = snapshot(&dir);

    let ctx = crate::app::test_context();
    let mut app = crate::app::App::with_context(&ctx, None);
    for round in 1..=5 {
        click_open_vault(&ctx, &mut app, pass_str());
        assert_eq!(
            app.screen,
            crate::app::AppScreen::Lock,
            "round {round}: a damaged vault opened"
        );
        assert_eq!(
            app.lock_error,
            crate::vault::error::UnlockFailure::DamagedBody.prompt_message(),
            "round {round}: the screen does not say the password was right"
        );
        assert_eq!(app.failed_attempts, 0, "round {round}: the count climbed");
        assert!(
            app.delay_until.is_none(),
            "round {round}: the throttle engaged"
        );
        assert_eq!(count_on_disk(&dir), 0, "round {round}: a charge is on disk");
        assert_eq!(
            snapshot(&dir),
            before,
            "round {round}: the attempt changed the folder"
        );
    }
    drop(app);
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// A damaged body does not clear a count that was already standing, and the wait
/// that count owes is still owed.
///
/// Not charging is not the same as refunding. The password is proved against the
/// live vault's header, which says nothing whatever about the attempts counted
/// before it: seven wrong guesses are still seven wrong guesses, the ceiling tier
/// they earned still applies, and the trailer ends byte for byte as it was —
/// count *and* timestamp, so a relaunch finds the same wait outstanding rather
/// than a fresh eight hours or none at all.
///
/// The genuine guess at the end is the other half of the same rule: `Auth` is
/// charged as it always was, from the tier the damaged-body attempt left
/// standing.
/// `DEC-3`: an internal failure — here the memory pre-flight's "not enough
/// memory", which whoever sits at the machine can provoke — proves nothing about
/// the password and so clears nothing. The attempt it was charged for is given
/// back; the count already standing stays, count and timestamp.
#[test]
fn an_internal_failure_does_not_clear_a_count_already_standing() {
    use crate::security::attempts::{increment, read_state, ChargedAttempt, TrailerKey};

    let dir = crate::platform::redirect_vault_dir("dec3_internal_keeps_count");
    let path = dir.join(VAULT_FILE);
    std::fs::write(&path, &fixtures().a).unwrap();
    let uuid = fixtures().uuid_a;
    let key = TrailerKey {
        vault_uuid: &uuid,
        tpm_supplement: None,
    };
    for _ in 0..10 {
        increment(&path, &key).expect("the counter is writable");
    }
    let seeded = read_state(&path, &key).unwrap();
    let before = std::fs::read(&path).unwrap();

    // The charge `attempt_unlock` takes before the derivation, then the
    // outcome the pre-flight produces.
    let state = increment(&path, &key).expect("the charge lands");
    let charged = ChargedAttempt::new(state, &before);
    let ctx = crate::app::test_context();
    let mut app = crate::app::App::with_context(&ctx, None);
    crate::ui::lock_screen::finish_unlock(
        &mut app,
        Err(crate::vault::error::UnlockFailure::Internal(
            "Not enough memory to unlock.".to_owned(),
        )),
        Some(charged),
    );

    assert_eq!(
        read_state(&path, &key).unwrap(),
        seeded,
        "an internal failure cleared, or kept, a charge it should have given back"
    );
    assert_eq!(
        std::fs::read(&path).unwrap(),
        before,
        "the file is not as it was"
    );
}

#[test]
fn a_damaged_body_does_not_clear_a_count_already_standing() {
    use crate::security::attempts::{
        delay_secs, increment, read_state, TrailerKey, MAX_DELAY_TIER,
    };

    let dir = crate::platform::redirect_vault_dir("s1_g08_high_tier");
    let path = dir.join(VAULT_FILE);
    std::fs::write(&path, torn(&fixtures().a)).unwrap();
    let uuid = fixtures().uuid_a;
    let key = TrailerKey {
        vault_uuid: &uuid,
        tpm_supplement: None,
    };

    // The ceiling tier, written the way seven wrong guesses write it.
    for _ in 0..MAX_DELAY_TIER {
        increment(&path, &key).expect("the counter is writable");
    }
    let seeded = read_state(&path, &key).unwrap();
    assert_eq!(seeded.count, MAX_DELAY_TIER);
    assert_eq!(delay_secs(seeded.count), 28_800, "not the ceiling tier");
    let file_before = std::fs::read(&path).unwrap();

    let ctx = crate::app::test_context();
    let mut app = crate::app::App::with_context(&ctx, None);
    assert_eq!(
        app.failed_attempts, MAX_DELAY_TIER,
        "the seeded count did not survive startup"
    );
    assert!(app.delay_until.is_some(), "the seeded tier owes no wait");
    // Serving the wait is what clears the in-memory countdown, and it is the only
    // way to reach the button; the persisted wait is what this test is about and
    // nothing here touches it.
    app.delay_until = None;

    click_open_vault(&ctx, &mut app, pass_str());

    assert_eq!(app.screen, crate::app::AppScreen::Lock);
    assert_eq!(
        app.lock_error,
        crate::vault::error::UnlockFailure::DamagedBody.prompt_message()
    );
    // Not charged…
    assert_eq!(
        app.failed_attempts, MAX_DELAY_TIER,
        "a password the live header proved was charged"
    );
    assert_eq!(
        read_state(&path, &key).unwrap().count,
        MAX_DELAY_TIER,
        "the count climbed"
    );
    // …and not refunded either: the same 44 bytes, so the same wait outstanding.
    assert_eq!(
        std::fs::read(&path).unwrap(),
        file_before,
        "the trailer is not the one that was there"
    );
    assert_eq!(
        read_state(&path, &key).unwrap(),
        seeded,
        "the count or its timestamp moved"
    );
    assert!(
        !seeded
            .remaining_delay(chrono::Utc::now().timestamp())
            .is_zero(),
        "the wait the count owes was written off"
    );
    // A relaunch still owes it.
    drop(app);
    let ctx = crate::app::test_context();
    let mut app = crate::app::App::with_context(&ctx, None);
    assert_eq!(
        app.failed_attempts, MAX_DELAY_TIER,
        "the count did not survive the relaunch"
    );
    assert!(
        app.delay_until.is_some(),
        "the relaunch owes no wait for the count that is still there"
    );

    // The genuine guess: charged, and from the tier that was left standing.
    app.delay_until = None;
    click_open_vault(&ctx, &mut app, WRONG);
    assert_eq!(
        app.failed_attempts,
        MAX_DELAY_TIER + 1,
        "a wrong password against a damaged body went uncharged"
    );
    assert!(app.delay_until.is_some(), "the guess earned no wait");
    assert_eq!(
        read_state(&path, &key).unwrap().count,
        MAX_DELAY_TIER + 1,
        "the guess is not on disk"
    );
    drop(app);
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

// ── Derivations ──────────────────────────────────────────────────────────────

/// The number of derivations one unlock job performs for `(l, t, pw)`, run on
/// this thread through the two calls the lock screen makes: the candidate
/// lookup, then the unlock job.
fn derivations(l: Live, t: Tmp, pw: Pw) -> usize {
    use crate::crypto::kdf::derivations_on_this_thread;
    use crate::jobs::{run, Job, Outcome};

    let dir = scratch(&format!("s2d_{l:?}_{t:?}_{pw:?}"));
    for (name, bytes) in files_for(l, t) {
        std::fs::write(dir.join(name), bytes).unwrap();
    }
    let live = std::fs::read(dir.join(VAULT_FILE)).unwrap();
    let interrupted_save = crate::vault::recovery::interrupted_save_candidate_in(&dir, &live);
    assert_eq!(
        interrupted_save.is_some(),
        candidate(l, t),
        "{l:?}/{t:?}: the candidate rule"
    );
    let before = derivations_on_this_thread();
    let Outcome::Unlock(_) = run(Job::Unlock {
        password: zeroize::Zeroizing::new(pw.text().to_string()),
        vault_bytes: live,
        interrupted_save,
    }) else {
        panic!("an unlock job answers with an unlock outcome");
    };
    let n = derivations_on_this_thread() - before;
    let _ = std::fs::remove_dir_all(&dir);
    n
}

/// One derivation for every ordinary unlock, whatever the password; one for a
/// candidate that shares the live salt; two only for a candidate under another
/// salt. Never more.
#[test]
fn an_unlock_derives_once_unless_a_candidate_has_another_salt() {
    for (l, t) in [
        (Live::A, Tmp::Absent),
        (Live::A, Tmp::Short),
        (Live::A, Tmp::B),
        (Live::A, Tmp::ALater),
        (Live::A, Tmp::SameSaltOther),
        (Live::A, Tmp::Other),
        (Live::Other, Tmp::ALater),
        (Live::Torn, Tmp::Torn),
    ] {
        for pw in [Pw::Pass, Pw::Wrong] {
            let n = derivations(l, t, pw);
            assert_eq!(n, expected_derivations(l, t), "{l:?}/{t:?}/{pw:?}");
            assert!(n <= 2, "{l:?}/{t:?}/{pw:?}: {n} derivations");
        }
    }
}

/// Heavy: every parsable live state, every temp state, every password. No
/// input the rule allows derives more than twice.
#[test]
#[ignore = "heavy tier: 120 unlock jobs, up to two derivations each; run by hand with --ignored heavy_"]
fn heavy_no_unlock_derives_more_than_twice() {
    for l in [Live::A, Live::ALater, Live::Other, Live::Torn, Live::B] {
        for t in TMPS {
            for pw in [Pw::Pass, Pw::Wrong, Pw::Other] {
                let n = derivations(l, t, pw);
                assert_eq!(n, expected_derivations(l, t), "{l:?}/{t:?}/{pw:?}");
                assert!(n <= 2);
            }
        }
    }
}

// ── The decode split ─────────────────────────────────────────────────────────

/// #183 split the decoder's derivation from its decryption so two files that
/// share a salt cost one derivation. The split must have changed nothing: the
/// key an unlock hands the session is the key `SessionKey::for_salt` derives
/// for that password and **that file's** salt, whichever file opened, and is
/// the same through the old entry point and the new one.
#[test]
fn the_decode_split_hands_back_the_key_for_the_file_that_opened() {
    use crate::vault::storage::{decode_live_or_interrupted_save, Candidate, Decoded};

    let subkeys = |k: &SessionKey| {
        let (e, m) = k.subkeys().unwrap();
        (*e, *m)
    };
    let for_file = |pw: &str, bytes: &[u8]| {
        let salt = format::parse_header(bytes).unwrap().real_salt;
        SessionKey::for_salt(pw.as_bytes(), salt, &crate::crypto::kdf::KdfParams::DEFAULT).unwrap()
    };

    // No candidate: the new entry point is the old one.
    let Ok(UnlockResult::Real { key: old, .. }) = decode_for_stress(PASS, &fixtures().a) else {
        panic!("A opens");
    };
    let Ok(Decoded {
        opened: UnlockResult::Real { key: new, .. },
        chosen: Candidate::LiveOnly,
        live_also_opened: None,
    }) = decode_live_or_interrupted_save(PASS, &fixtures().a, None)
    else {
        panic!("A opens alone");
    };
    assert_eq!(subkeys(&old), subkeys(&new));
    assert_eq!(subkeys(&new), subkeys(&for_file(pass_str(), &fixtures().a)));

    // Every candidate combination that opens: the key is for the winner's salt.
    for (live, tmp, pw, winner_is_tmp) in [
        (&fixtures().a, newer_save_of_a(), pass_str(), true),
        (&fixtures().a, &extra().other_new, OTHER, true),
        (&fixtures().a, &extra().same_salt_other, OTHER, true),
        (&extra().other_old, newer_save_of_a(), pass_str(), true),
        (&extra().other_old, &extra().other_new, OTHER, true),
        (newer_save_of_a(), &fixtures().a, pass_str(), false),
        (&fixtures().a, &extra().other_new, pass_str(), false),
    ] {
        let Ok(Decoded {
            opened: UnlockResult::Real { key, .. },
            chosen,
            ..
        }) = decode_live_or_interrupted_save(pw.as_bytes(), live, Some(tmp))
        else {
            panic!("the combination opens");
        };
        let winner = if winner_is_tmp { tmp } else { live };
        assert_eq!(chosen == Candidate::InterruptedSave, winner_is_tmp);
        assert_eq!(
            *key.salt(),
            format::parse_header(winner).unwrap().real_salt,
            "a key for one file's salt was handed back for another"
        );
        assert_eq!(subkeys(&key), subkeys(&for_file(pw, winner)));
    }
}

// ── Legitimate saves after the salt legitimately changed ─────────────────────

/// The #182 session-salt check refuses a save over a vault rewritten since the
/// session opened it. It must not refuse the saves that follow the rewrites
/// the session itself makes or adopts: a password change, a TPM toggle (a
/// fresh-salt rewrite adopted the same way — the TPM itself cannot run here),
/// and the session opened after a restore.
#[test]
fn the_salt_check_lets_every_legitimate_save_through() {
    use crate::jobs::{run, Job, Outcome};
    use crate::vault::storage::{adopt_rewritten, read_vault_bytes, save_vault, write_vault_bytes};

    let dir = crate::platform::redirect_vault_dir("s2_salt_legit");
    std::fs::write(dir.join(VAULT_FILE), &fixtures().a).unwrap();
    let uuid = fixtures().uuid_a;
    let body = payload(1_700_000_200, "After");

    // Password change, through the real job.
    let Outcome::ChangePassword(Ok(rewritten)) = run(Job::ChangePassword {
        current: zeroize::Zeroizing::new(pass_str().to_string()),
        new: zeroize::Zeroizing::new(OTHER.to_string()),
        vault_bytes: read_vault_bytes().unwrap(),
    }) else {
        panic!("the password change runs");
    };
    save_vault(&rewritten.key, uuid, Some("StressA"), &body)
        .expect("a save after a password change");

    // A fresh-salt rewrite adopted as the TPM toggles adopt theirs.
    let rebound = encode_vault_with_password(
        OTHER.as_bytes(),
        &body,
        &EncodeOptions::plain(uuid, Some("StressA")),
    )
    .unwrap();
    write_vault_bytes(&rebound).unwrap();
    let adopted = adopt_rewritten(OTHER.as_bytes(), &rebound).unwrap();
    save_vault(&adopted, uuid, Some("StressA"), &body).expect("a save after a fresh-salt rewrite");

    // A restore ends on the lock screen; the next session opens what it wrote.
    let restored = crate::backup::restore::restore_vault_re_encrypt(
        &body,
        uuid,
        Some("StressA"),
        pass_str().as_bytes(),
    );
    assert!(restored.is_ok(), "{restored:?}");
    let Ok(UnlockResult::Real { key, .. }) = decode_for_stress(PASS, &read_vault_bytes().unwrap())
    else {
        panic!("the restored vault opens");
    };
    save_vault(&key, uuid, Some("StressA"), &body).expect("a save after a restore");
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

// ── A crash at every step of a decided unlock ────────────────────────────────

/// A labelled directory: file names and contents.
type CrashState<'a> = (&'a str, Vec<(&'a str, Vec<u8>)>);

/// Every intermediate state a crash can leave while an unlock is moving files,
/// constructed on disk, then relaunched and unlocked again. No state may lose
/// either file's contents, and the unlock that follows must still open the
/// file the rule chose.
#[test]
fn a_crash_at_any_step_of_a_decided_unlock_loses_neither_file() {
    let a = fixtures().a.clone();
    let later = newer_save_of_a().clone();
    let mut charged_a = a.clone();
    charged_a.extend_from_slice(&[0x5A; COUNTER_TRAILER_LEN]);
    let copy = "vault-safety-2026-01-01-000000.agamemlock";

    let states: [CrashState; 4] = [
        // Promotion: the live file copied aside, the rename not yet done.
        (
            "promote_after_copy",
            vec![
                (VAULT_FILE, charged_a.clone()),
                (VAULT_TMP, later.clone()),
                (copy, charged_a.clone()),
            ],
        ),
        // Promotion: the rename done, the process gone before the trailer reset.
        (
            "promote_after_rename",
            vec![(VAULT_FILE, later.clone()), (copy, charged_a.clone())],
        ),
        // Set-aside: the temp file copied aside, not yet removed.
        (
            "set_aside_after_copy",
            vec![
                (VAULT_FILE, later.clone()),
                (VAULT_TMP, a.clone()),
                (copy, a.clone()),
            ],
        ),
        // Set-aside: removed, the process gone before the trailer reset.
        (
            "set_aside_after_remove",
            vec![(VAULT_FILE, charged_later(&later)), (copy, a.clone())],
        ),
    ];
    for (label, files) in states {
        let files: BTreeMap<String, Vec<u8>> =
            files.into_iter().map(|(n, b)| (n.to_string(), b)).collect();
        let (app, dir) =
            unlock_through_the_lock_screen(&format!("s1_crash_{label}"), &files, pass_str());
        let after = snapshot(&dir);
        assert!(
            opened_with_note(&app, "Later save"),
            "{label}: {}",
            app.lock_error
        );
        // Both contents still exist somewhere in the folder.
        for (what, bytes) in [("the live vault", &a), ("the interrupted save", &later)] {
            assert!(
                after
                    .values()
                    .any(|f| f.len() >= bytes.len() && container(f) == bytes.as_slice()),
                "{label}: {what} is gone"
            );
        }
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }
}

fn charged_later(later: &[u8]) -> Vec<u8> {
    let mut v = later.to_vec();
    v.extend_from_slice(&[0x5A; COUNTER_TRAILER_LEN]);
    v
}

// ── Growth ───────────────────────────────────────────────────────────────────

/// A decided unlock adds one copy to the folder and leaves no temp file, so the
/// next unlock is an ordinary one. Unlocking again and again adds nothing: the
/// growth is one file per interrupted save, not per unlock.
#[test]
fn repeated_unlocks_after_a_decided_one_add_nothing() {
    let files = files_for(Live::A, Tmp::ALater);
    let (_, dir) = unlock_through_the_lock_screen("s1_growth", &files, pass_str());
    let once = snapshot(&dir);
    assert_eq!(new_safety_copies(&files, &once).len(), 1);
    for _ in 0..4 {
        let ctx = crate::app::test_context();
        let mut app = crate::app::App::with_context(&ctx, None);
        click_open_vault(&ctx, &mut app, pass_str());
        assert!(opened_with_note(&app, "Later save"));
    }
    assert_eq!(
        snapshot(&dir),
        once,
        "unlocks after the decided one changed the folder"
    );
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

// ── The name bound, on the unlock path ───────────────────────────────────────

/// Fills every name `copy_to_unclaimed_name` would try for a `vault-safety`
/// copy made in the next `seconds` seconds.
fn claim_every_safety_name(dir: &Path, seconds: i64) -> usize {
    use crate::vault::storage::MAX_COPY_NAME_ATTEMPTS;
    let now = chrono::Utc::now();
    let mut n = 0;
    for s in -1..=seconds {
        let stamp = (now + chrono::Duration::seconds(s)).format("%Y-%m-%d-%H%M%S");
        for i in 1..=MAX_COPY_NAME_ATTEMPTS {
            let name = if i == 1 {
                format!("vault-safety-{stamp}.agamemlock")
            } else {
                format!("vault-safety-{stamp}-{i}.agamemlock")
            };
            std::fs::write(dir.join(name), b"taken").unwrap();
            n += 1;
        }
    }
    n
}

/// A fresh application on the vault directory this test has redirected, and one
/// unlock through the real lock screen: the next launch, as a user makes it.
///
/// The caller must have dropped any previous `App` first — on Windows an
/// unlocked one holds the vault file without delete sharing.
fn unlock_at_the_next_launch(password: &str) -> crate::app::App {
    unlock_at_the_next_launch_answering(password, Confirmation::NotExpected)
}

/// [`unlock_at_the_next_launch`] for a state where the unlock asks before it
/// replaces a vault this password does not open.
fn unlock_at_the_next_launch_answering(password: &str, answer: Confirmation) -> crate::app::App {
    let ctx = crate::app::test_context();
    let mut app = crate::app::App::with_context(&ctx, None);
    click_open_vault(&ctx, &mut app, password);
    answer_the_confirmation(&ctx, &mut app, answer, "the next launch");
    app
}

/// G-05 (LOCAL; was a regression from #183): with every `vault-safety` name the
/// next seconds could take already claimed, the promotion an unlock decided on
/// cannot keep the live file aside — and the **live vault opens anyway**, because
/// this password was verified against that file too.
///
/// Guaranteed: the unlock succeeds on the live vault, **no** attempt is charged
/// (in memory or on disk), nothing in the folder is created or moved, and the
/// interrupted save is still at its path with the next unlock to try again. Three
/// launches under the same obstruction do the same thing: the charge does not
/// climb and the folder does not grow.
#[test]
fn at_the_name_bound_a_correct_password_opens_the_live_vault_and_is_not_charged() {
    let dir = crate::platform::redirect_vault_dir("s1_name_bound");
    std::fs::write(dir.join(VAULT_FILE), &fixtures().a).unwrap();
    std::fs::write(dir.join(VAULT_TMP), newer_save_of_a()).unwrap();
    claim_every_safety_name(&dir, 30);
    let before = snapshot(&dir);

    for launch in 1..=3u32 {
        let app = unlock_at_the_next_launch(pass_str());
        assert!(
            opened_with_note(&app, "Fixture A"),
            "G-05, launch {launch}: the live vault did not open: {}",
            app.lock_error
        );
        assert_eq!(
            app.failed_attempts, 0,
            "G-05, launch {launch}: a password the live vault accepted was charged"
        );
        assert!(app.delay_until.is_none(), "G-05, launch {launch}");
        assert_eq!(
            count_on_disk(&dir),
            0,
            "G-05, launch {launch}: the charge stayed on disk"
        );
        assert_eq!(
            app.status_message,
            crate::vault::recovery::NOTICE_INTERRUPTED_SAVE_NOT_PROMOTED,
            "G-05, launch {launch}: the user is not told the save was left"
        );
        let after = snapshot(&dir);
        assert_eq!(
            after.len(),
            before.len(),
            "G-05, launch {launch}: a file was created: {:?}",
            new_files(&before, &after)
        );
        assert_eq!(
            after[VAULT_TMP], before[VAULT_TMP],
            "G-05, launch {launch}: the interrupted save was touched"
        );
        assert_eq!(
            container(&after[VAULT_FILE]),
            container(&before[VAULT_FILE]),
            "G-05, launch {launch}: the live vault itself changed"
        );
        drop(app);
    }
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// The session the fallback leaves behind is an ordinary one, and the notice it
/// shows is true. A save from it goes through — the #182 salt check does not
/// refuse it, because the key the session holds is the key of the file at the live
/// path — what it wrote opens with the same password, and it is what replaces the
/// interrupted save, exactly as the notice says it will. This is what made opening
/// the *save* where it lay unacceptable, and it is why the live file is what the
/// unlock falls back to.
#[test]
fn a_save_from_the_fallback_session_goes_through_and_replaces_the_waiting_save() {
    let dir = crate::platform::redirect_vault_dir("s1_name_bound_save_after");
    std::fs::write(dir.join(VAULT_FILE), &fixtures().a).unwrap();
    std::fs::write(dir.join(VAULT_TMP), newer_save_of_a()).unwrap();
    claim_every_safety_name(&dir, 30);

    let mut app = unlock_at_the_next_launch(pass_str());
    assert!(
        opened_with_note(&app, "Fixture A"),
        "the live vault did not open: {}",
        app.lock_error
    );
    assert_eq!(
        app.status_message,
        crate::vault::recovery::NOTICE_INTERRUPTED_SAVE_NOT_PROMOTED
    );
    assert!(
        crate::ui::main_window::persist_vault(&mut app),
        "a save from the fallback session was refused: {}",
        app.status_message
    );
    let saved = std::fs::read(dir.join(VAULT_FILE)).unwrap();
    let Ok(UnlockResult::Real { payload, .. }) = decode_for_stress(PASS, &saved) else {
        panic!("what the fallback session saved does not open with the same password");
    };
    assert!(payload.notes.iter().any(|n| n.title == "Fixture A"));
    // And the temp path is what `atomic_write` stages every save at, so the save
    // is what replaced the file that was waiting — which is what the notice told
    // the user would happen.
    assert!(
        std::fs::read(dir.join(VAULT_TMP)).map_or(true, |b| b != *newer_save_of_a()),
        "the notice says a save replaces the interrupted save, and it did not"
    );
    drop(app);
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// The case the fix must **not** change: the password opens only the interrupted
/// save, and putting it in place fails. The live vault is not proven by anything
/// here — a temp file is a file anyone who can write the directory can plant — so
/// the unlock is still refused, the attempt is still charged, and the message is
/// still `ERR_INTERRUPTED_SAVE_NOT_MOVED`. The charge still climbs with each
/// attempt, which is what a throttle is.
#[test]
fn at_the_name_bound_a_password_that_opens_only_the_save_is_still_refused_and_charged() {
    let dir = crate::platform::redirect_vault_dir("s1_name_bound_save_only");
    // Live: vault A under the *other* password. Temp: the later save of A under
    // this one. So `PASS` opens the temp file and not the live file.
    std::fs::write(dir.join(VAULT_FILE), &extra().other_old).unwrap();
    std::fs::write(dir.join(VAULT_TMP), newer_save_of_a()).unwrap();
    claim_every_safety_name(&dir, 30);
    let before = snapshot(&dir);

    let ctx = crate::app::test_context();
    let mut app = crate::app::App::with_context(&ctx, None);
    for attempt in 1..=2u32 {
        click_open_vault(&ctx, &mut app, pass_str());
        // The promotion over a live file this password does not open is asked
        // about first, and confirmed: what this test pins is what happens to a
        // promotion the user *did* ask for and the filesystem then refused.
        // Declining is its own test, below.
        answer_the_confirmation(
            &ctx,
            &mut app,
            Confirmation::Confirm,
            &format!("attempt {attempt}"),
        );
        assert_eq!(app.screen, crate::app::AppScreen::Lock);
        assert_eq!(
            app.lock_error,
            crate::vault::recovery::ERR_INTERRUPTED_SAVE_NOT_MOVED,
            "the one refusal this outcome has its own words for"
        );
        assert_eq!(
            app.failed_attempts, attempt,
            "a password proven against nothing but the temp file must stay charged"
        );
        assert_eq!(count_on_disk(&dir), attempt);
        // The wait a charge imposes, waited out.
        app.delay_until = None;
    }
    let after = snapshot(&dir);
    assert_eq!(
        after.len(),
        before.len(),
        "a file was created: {:?}",
        new_files(&before, &after)
    );
    assert_eq!(after[VAULT_TMP], before[VAULT_TMP]);
    assert_eq!(
        container(&after[VAULT_FILE]),
        container(&before[VAULT_FILE])
    );
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// A wrong password, in both of the states above: one attempt, one charge, the
/// ordinary wrong-password message. A move that cannot be made does not change
/// what a guess costs, and the new outcome must not become a way to guess for
/// free.
#[test]
fn at_the_name_bound_a_wrong_password_is_charged_once_and_says_so() {
    for (label, live) in [
        ("live_opens_too", &fixtures().a),
        ("save_only", &extra().other_old),
    ] {
        let dir = crate::platform::redirect_vault_dir(&format!("s1_name_bound_wrong_{label}"));
        std::fs::write(dir.join(VAULT_FILE), live).unwrap();
        std::fs::write(dir.join(VAULT_TMP), newer_save_of_a()).unwrap();
        claim_every_safety_name(&dir, 30);
        let before = snapshot(&dir);

        let app = unlock_at_the_next_launch(WRONG);
        assert_eq!(app.screen, crate::app::AppScreen::Lock, "{label}");
        assert_eq!(
            app.lock_error,
            crate::vault::error::UnlockFailure::Auth.prompt_message(),
            "{label}"
        );
        assert_eq!(app.failed_attempts, 1, "{label}: one attempt, one charge");
        assert_eq!(count_on_disk(&dir), 1, "{label}");
        drop(app);

        let after = snapshot(&dir);
        assert_eq!(
            after.len(),
            before.len(),
            "{label}: a file was created: {:?}",
            new_files(&before, &after)
        );
        assert_eq!(after[VAULT_TMP], before[VAULT_TMP], "{label}");
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }
}

/// The decision is **postponed, not cancelled**. With the obstruction gone — the
/// claimed names deleted — the very next unlock promotes the interrupted save
/// exactly as it always would have, keeps the live file aside, and charges
/// nothing.
#[test]
fn once_the_obstruction_goes_the_next_unlock_promotes_as_it_always_would() {
    let dir = crate::platform::redirect_vault_dir("s1_name_bound_cleared");
    std::fs::write(dir.join(VAULT_FILE), &fixtures().a).unwrap();
    std::fs::write(dir.join(VAULT_TMP), newer_save_of_a()).unwrap();
    claim_every_safety_name(&dir, 30);

    let app = unlock_at_the_next_launch(pass_str());
    assert!(
        opened_with_note(&app, "Fixture A"),
        "the live vault opens while the names are taken: {}",
        app.lock_error
    );
    drop(app);

    // The sync client lets go: every name this unlock could want is free again.
    for name in snapshot(&dir).keys() {
        if name.starts_with("vault-safety-") {
            std::fs::remove_file(dir.join(name)).unwrap();
        }
    }
    let before = snapshot(&dir);
    assert_eq!(before.len(), 2, "{:?}", before.keys());

    let app = unlock_at_the_next_launch(pass_str());
    assert!(
        opened_with_note(&app, "Later save"),
        "the deferred promotion did not happen once it could: {}",
        app.lock_error
    );
    assert_eq!(app.failed_attempts, 0);
    let after = snapshot(&dir);
    assert_eq!(
        after[VAULT_FILE], before[VAULT_TMP],
        "the save is now the vault"
    );
    assert!(!after.contains_key(VAULT_TMP));
    let kept = new_safety_copies(&before, &after);
    assert_eq!(kept.len(), 1, "{:?}", after.keys());
    assert_eq!(
        container(&after[kept[0].as_str()]),
        container(&before[VAULT_FILE])
    );
    drop(app);
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// One case, stated from how its two files were built.
struct Case {
    live: &'static Vec<u8>,
    tmp: &'static Vec<u8>,
    pw: &'static str,
    /// What the rule chooses between the two.
    chosen: crate::vault::storage::Candidate,
    /// Whether the password opens the **live** file.
    live_opened: bool,
    /// Whether the live file's key is a second key: only when the two files
    /// carry different salts.
    own_key: bool,
}
/// The cases, with the two `bool`s said once each rather than at five call
/// sites.
fn decode_cases() -> [Case; 5] {
    use crate::vault::storage::Candidate;

    let case = |live, tmp, pw, chosen, live_opened, own_key| Case {
        live,
        tmp,
        pw,
        chosen,
        live_opened,
        own_key,
    };
    [
        // Both open, same salt, the save is newer: the fallback is the live
        // vault under the one key that opened both.
        case(
            &fixtures().a,
            newer_save_of_a(),
            pass_str(),
            Candidate::InterruptedSave,
            true,
            false,
        ),
        // Both open under a salt each — an interrupted password change, opened
        // with the new password: the fallback carries the live file's own key.
        case(
            &extra().other_old,
            &extra().other_new,
            OTHER,
            Candidate::InterruptedSave,
            true,
            true,
        ),
        // The temp file alone: the live file is under another password.
        case(
            &extra().other_old,
            newer_save_of_a(),
            pass_str(),
            Candidate::InterruptedSave,
            false,
            false,
        ),
        // The temp file alone, and it is the planted case: the attacker's
        // password, the victim's UUID, the victim's salt. Still no fallback.
        case(
            &fixtures().a,
            &extra().same_salt_other,
            OTHER,
            Candidate::InterruptedSave,
            false,
            false,
        ),
        // The live file alone: nothing to fall back to, because it is what
        // opened.
        case(
            &fixtures().a,
            &extra().same_salt_other,
            pass_str(),
            Candidate::LiveOverUnopenedSave,
            false,
            false,
        ),
    ]
}

/// The one fact the charge turns on, read off the decoder rather than off the
/// screen: `Decoded::live_also_opened` is `Some` **exactly** when the live file's
/// own header MAC verified under the typed password and the rule still chose the
/// interrupted save. It is the difference between "this password opens the live
/// vault" and "this password opens some candidate", and a temp file cannot
/// manufacture it — the two cases where only the temp file opens are `None` here,
/// whatever the temp file carries.
#[test]
fn the_decode_says_whether_the_live_vault_itself_opened() {
    use crate::vault::storage::{decode_live_or_interrupted_save, Decoded};

    let salt_of = |bytes: &[u8]| format::parse_header(bytes).unwrap().real_salt;

    for Case {
        live,
        tmp,
        pw,
        chosen,
        live_opened,
        own_key,
    } in decode_cases()
    {
        let label = format!("{chosen:?}/live_opened={live_opened}");
        let Ok(Decoded {
            opened,
            chosen: got,
            live_also_opened,
        }) = decode_live_or_interrupted_save(pw.as_bytes(), live, Some(tmp))
        else {
            panic!("{label}: the combination opens");
        };
        assert_eq!(got, chosen, "{label}");
        assert_eq!(
            live_also_opened.is_some(),
            live_opened,
            "{label}: the decoder disagrees about whether the live file opened"
        );
        let UnlockResult::Real { key, .. } = opened;
        let Some(fallback) = live_also_opened else {
            continue;
        };
        // What the fallback holds is the live file, and the key it would be
        // opened under is a key for the live file's salt — never for the other
        // file's.
        let note = format::parse_header(live).unwrap();
        assert_eq!(note.vault_uuid, fixtures().uuid_a, "{label}");
        assert_eq!(fallback.key.is_some(), own_key, "{label}");
        let live_key_salt = fallback
            .key
            .as_ref()
            .map_or_else(|| *key.salt(), |k| *k.salt());
        assert_eq!(
            live_key_salt,
            salt_of(live),
            "{label}: a key for another salt"
        );
    }
}

/// The name bound reached during a **set-aside** rather than a promotion: the
/// unlock succeeds on the live vault, the temp file cannot be set aside, the user
/// is told the next save will replace it, and — over three launches under the same
/// bound — nothing is charged and not one file is created, so the folder does not
/// grow while the obstruction lasts.
#[test]
fn at_the_name_bound_a_set_aside_leaves_the_older_save_to_the_next_one() {
    let dir = crate::platform::redirect_vault_dir("s1_name_bound_aside");
    std::fs::write(dir.join(VAULT_FILE), newer_save_of_a()).unwrap();
    std::fs::write(dir.join(VAULT_TMP), &fixtures().a).unwrap();
    claim_every_safety_name(&dir, 30);
    let before = snapshot(&dir);

    for launch in 1..=3u32 {
        let app = unlock_at_the_next_launch(pass_str());
        assert!(
            opened_with_note(&app, "Later save"),
            "launch {launch}: {}",
            app.lock_error
        );
        assert_eq!(
            app.status_message,
            crate::vault::recovery::NOTICE_INTERRUPTED_SAVE_LEFT,
            "launch {launch}"
        );
        assert_eq!(app.failed_attempts, 0, "launch {launch}");
        assert_eq!(count_on_disk(&dir), 0, "launch {launch}");
        drop(app);

        let after = snapshot(&dir);
        assert_eq!(
            std::fs::read(dir.join(VAULT_TMP)).unwrap(),
            fixtures().a,
            "launch {launch}: the interrupted save was touched"
        );
        assert_eq!(
            new_files(&before, &after),
            Vec::<&String>::new(),
            "launch {launch}: {:?}",
            after.keys()
        );
    }
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

// ── The counter across a promotion ───────────────────────────────────────────

/// A live vault with failures already on record, promoted over at unlock: the
/// count is neither resurrected on the vault that opened nor lost from the file
/// it belonged to — the copy aside carries it, this attempt's charge included.
#[test]
fn a_promotion_neither_resurrects_nor_discards_a_count() {
    use crate::security::attempts::{charge, read_state, Charge, TrailerKey};

    let dir = crate::platform::redirect_vault_dir("s2_count_promotion");
    std::fs::write(dir.join(VAULT_FILE), &fixtures().a).unwrap();
    let key = TrailerKey {
        vault_uuid: &fixtures().uuid_a,
        tpm_supplement: None,
    };
    for _ in 0..3 {
        assert!(matches!(
            charge(&dir.join(VAULT_FILE), &key),
            Charge::Persisted(_)
        ));
    }
    std::fs::write(dir.join(VAULT_TMP), newer_save_of_a()).unwrap();
    let before = snapshot(&dir);

    let ctx = crate::app::test_context();
    let mut app = crate::app::App::with_context(&ctx, None);
    assert_eq!(
        app.failed_attempts, 3,
        "the seed reads the live file's count"
    );
    // Three failures earn a three-second wait; waited out.
    app.delay_until = None;
    click_open_vault(&ctx, &mut app, pass_str());
    assert!(opened_with_note(&app, "Later save"), "{}", app.lock_error);
    assert_eq!(app.failed_attempts, 0);
    assert_eq!(
        count_on_disk(&dir),
        0,
        "a count was resurrected on the promoted vault"
    );

    let after = snapshot(&dir);
    let kept = new_safety_copies(&before, &after);
    assert_eq!(kept.len(), 1);
    assert_eq!(
        read_state(&dir.join(&kept[0]), &key).unwrap().count,
        4,
        "the copy aside lost the count it stood with"
    );
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

// ── Windows: a second process holding the temp file ──────────────────────────

/// G-05, Windows: a temp file another process holds open for reading, without
/// delete sharing — an indexer, an antivirus scan, a sync client. The unlock can
/// read it and copy it, and cannot rename it.
///
/// Guaranteed, on all three launches: the rename is still refused (a handle
/// without `FILE_SHARE_DELETE` blocks it), and the unlock **opens the live vault**
/// instead of refusing — with no charge, and with the folder byte-for-byte as it
/// was, because the copy the failed rename had already made is undone. Before the
/// fix each of these was a refusal that charged the correct password and left one
/// more complete vault copy behind.
///
/// The `-pre-fix` behaviour was confirmed on Windows CI 2026-09-24, runs
/// 35995389352 (`162b6110`) and 35994928748 (`10d2a0b8`).
#[cfg(target_os = "windows")]
#[test]
fn a_temp_file_held_open_by_another_process_opens_the_live_vault_instead() {
    use std::os::windows::fs::OpenOptionsExt;
    const FILE_SHARE_READ: u32 = 0x1;

    let dir = crate::platform::redirect_vault_dir("s1_held_tmp");
    std::fs::write(dir.join(VAULT_FILE), &fixtures().a).unwrap();
    std::fs::write(dir.join(VAULT_TMP), newer_save_of_a()).unwrap();
    let holder = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .open(dir.join(VAULT_TMP))
        .unwrap();
    let before = snapshot(&dir);

    for launch in 1..=3u32 {
        let app = unlock_at_the_next_launch(pass_str());
        let after = snapshot(&dir);
        let copies = new_safety_copies(&before, &after);
        eprintln!(
            "[stress] held temp, launch {launch}: screen {:?}, charged {}, copies {}",
            app.screen,
            app.failed_attempts,
            copies.len()
        );
        // The holder still refuses the rename, so the promotion still cannot be
        // made — and the live vault, which this password also opens, is what the
        // unlock opens.
        assert!(
            opened_with_note(&app, "Fixture A"),
            "G-05, launch {launch}: the live vault did not open: {}",
            app.lock_error
        );
        assert_eq!(
            app.failed_attempts, 0,
            "G-05, launch {launch}: a password the live vault accepted was charged"
        );
        assert_eq!(
            count_on_disk(&dir),
            0,
            "G-05, launch {launch}: the charge stayed on disk"
        );
        assert_eq!(
            app.status_message,
            crate::vault::recovery::NOTICE_INTERRUPTED_SAVE_NOT_PROMOTED,
            "G-05, launch {launch}"
        );
        assert!(
            copies.is_empty(),
            "G-05, launch {launch}: the copy the failed rename made was left behind: {copies:?}"
        );
        // Nothing is lost, and nothing is added: both contents are still in the
        // folder, under the names they started with.
        assert_eq!(after[VAULT_TMP], before[VAULT_TMP]);
        assert_eq!(
            container(&after[VAULT_FILE]),
            container(&before[VAULT_FILE])
        );
        assert_eq!(
            new_files(&before, &after),
            Vec::<&String>::new(),
            "G-05, launch {launch}: {:?}",
            after.keys()
        );
        drop(app);
    }
    drop(holder);
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// G-07 (LOCAL; was a regression from #183), Windows: the same holder when the
/// live file wins. The unlock opens the live vault and the temp file cannot be
/// removed — and the copy that removal was for is **undone**, so the folder does
/// not grow.
///
/// Guaranteed over three unlocks under one persistent holder: no more copies than
/// one (in fact none), the live vault opens every time, the interrupted save is
/// still at its own path whole, and the user is told once per unlock that it
/// could not be set aside. Before the fix this left one more complete vault copy
/// on every unlock, without bound.
///
/// The pre-fix behaviour was confirmed on Windows CI 2026-09-24, runs
/// 35995389352 (`162b6110`) and 35994928748 (`10d2a0b8`).
#[cfg(target_os = "windows")]
#[test]
fn a_held_temp_file_that_loses_is_not_copied_again_on_every_unlock() {
    use std::os::windows::fs::OpenOptionsExt;
    const FILE_SHARE_READ: u32 = 0x1;

    let dir = crate::platform::redirect_vault_dir("s1_held_tmp_aside");
    std::fs::write(dir.join(VAULT_FILE), newer_save_of_a()).unwrap();
    std::fs::write(dir.join(VAULT_TMP), &fixtures().a).unwrap();
    let holder = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .open(dir.join(VAULT_TMP))
        .unwrap();
    let before = snapshot(&dir);
    for unlock in 1..=3usize {
        let app = unlock_at_the_next_launch(pass_str());
        let after = snapshot(&dir);
        let copies = new_safety_copies(&before, &after);
        eprintln!(
            "[stress] held losing temp, unlock {unlock}: copies {}, temp present {}",
            copies.len(),
            dir.join(VAULT_TMP).exists()
        );
        assert!(
            opened_with_note(&app, "Later save"),
            "G-07, unlock {unlock}: {}",
            app.lock_error
        );
        // The holder still refuses the removal, so the temp file is still there
        // for the next unlock — and that is the whole of what is left behind.
        assert!(
            dir.join(VAULT_TMP).exists(),
            "G-07, unlock {unlock}: the held temp file was removed"
        );
        assert_eq!(
            after[VAULT_TMP], before[VAULT_TMP],
            "G-07, unlock {unlock}: the interrupted save changed"
        );
        assert!(
            copies.len() <= 1,
            "G-07, unlock {unlock}: the folder grew by a vault copy: {copies:?}"
        );
        assert!(
            copies.is_empty(),
            "G-07, unlock {unlock}: the copy the failed removal made was left behind: {copies:?}"
        );
        assert_eq!(
            after, before,
            "G-07, unlock {unlock}: the folder is not as it was"
        );
        assert_eq!(
            app.status_message,
            crate::vault::recovery::NOTICE_INTERRUPTED_SAVE_LEFT,
            "G-07, unlock {unlock}"
        );
        drop(app);
    }
    drop(holder);
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

// ── The promotion confirmation ───────────────────────────────────────────────
//
// The owner's decision on Part D question 2: a promotion that would replace a
// live vault the typed password does not open is confirmed, and the confirmation
// says plainly what will happen. The matrix above already runs every such cell
// twice — declined and confirmed — and `expected` states the rule. What follows
// pins the parts of it a matrix cell cannot express.

/// A vault folder in the one state this section is about: the live vault under
/// [`OTHER`], and an interrupted save under the fixtures' password beside it.
///
/// So `PASS` opens the temp file and **not** the live file — the state a crash
/// during a password change leaves, and the state someone who can write the
/// folder can build. `OTHER` opens the live vault.
fn only_the_save_opens_with_pass(label: &str) -> std::path::PathBuf {
    let dir = crate::platform::redirect_vault_dir(label);
    std::fs::write(dir.join(VAULT_FILE), &extra().other_old).unwrap();
    std::fs::write(dir.join(VAULT_TMP), newer_save_of_a()).unwrap();
    dir
}

/// The cells the confirmation changed, derived from the stated rule rather than
/// listed by hand — and there are exactly ten of them, across all three
/// passwords.
///
/// Each one is a candidate whose temp file the password opens and whose live file
/// it does not. Nothing else in the matrix moved, which is what makes this
/// assertion worth making: it fails if the confirmation ever reaches a cell where
/// the password opened the live vault too.
#[test]
fn exactly_the_cells_where_only_the_save_opens_are_confirmed() {
    let mut confirming = Vec::new();
    for l in LIVES {
        for t in TMPS {
            for pw in [Pw::Pass, Pw::Wrong, Pw::Other] {
                if matches!(expected(l, t, pw), Expected::Confirms { .. }) {
                    confirming.push((l, t, pw));
                }
            }
        }
    }
    for (l, t, pw) in &confirming {
        assert!(
            candidate(*l, *t),
            "{l:?}/{t:?}/{pw:?}: not even a candidate"
        );
        assert_ne!(
            live_facts(*l)
                .expect("a candidate has a live file")
                .opens_with,
            Some(*pw),
            "{l:?}/{t:?}/{pw:?}: the live file opens, so nothing may be asked"
        );
        assert_eq!(
            tmp_facts(*t).expect("a candidate is complete").opens_with,
            Some(*pw),
            "{l:?}/{t:?}/{pw:?}: the temp file does not open either"
        );
    }
    eprintln!("[stress] the cells that confirm: {confirming:?}");
    // Four under the gate's two passwords: the live file under another password
    // and the torn live file, each against the two temp files `PASS` opens.
    let under_the_gate: Vec<_> = confirming
        .iter()
        .filter(|(_, _, pw)| *pw != Pw::Other)
        .collect();
    assert_eq!(
        under_the_gate.len(),
        4,
        "the gate's confirming cells moved: {under_the_gate:?}"
    );
    assert_eq!(confirming.len(), 10, "{confirming:?}");
}

/// The case G-05's run settled, and this change must not touch: the password
/// opens the live vault **as well**, the rule still chooses the interrupted save,
/// and **nothing is asked**. The promotion happens as it always did.
#[test]
fn a_promotion_the_password_proved_both_files_for_asks_nothing() {
    let dir = crate::platform::redirect_vault_dir("s2_confirm_not_asked");
    std::fs::write(dir.join(VAULT_FILE), &fixtures().a).unwrap();
    std::fs::write(dir.join(VAULT_TMP), newer_save_of_a()).unwrap();
    let before = snapshot(&dir);

    let ctx = crate::app::test_context();
    let mut app = crate::app::App::with_context(&ctx, None);
    click_open_vault(&ctx, &mut app, pass_str());
    assert_eq!(
        app.active_dialog,
        crate::app::ActiveDialog::None,
        "a promotion the password proved the live vault for was put to the user"
    );
    assert!(app.held_unlock.is_none(), "an unlock was parked");
    assert!(opened_with_note(&app, "Later save"), "{}", app.lock_error);
    let after = snapshot(&dir);
    assert_eq!(after[VAULT_FILE], before[VAULT_TMP]);
    assert_eq!(new_safety_copies(&before, &after).len(), 1);
    drop(app);
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// Declining, and then the password the live vault does open: an ordinary
/// unlock of the live vault, and the interrupted save still at its own path,
/// whole, for that unlock to decide about — which it does, by setting it aside.
///
/// This is the path the legitimate owner of an interrupted password change takes
/// when they are not sure: say no, type the other password, look at what opens.
#[test]
fn a_decline_then_the_live_vaults_own_password_opens_normally() {
    let dir = only_the_save_opens_with_pass("s2_confirm_then_other_pw");
    let saved = std::fs::read(dir.join(VAULT_TMP)).unwrap();

    let ctx = crate::app::test_context();
    let mut app = crate::app::App::with_context(&ctx, None);
    click_open_vault(&ctx, &mut app, pass_str());
    answer_the_confirmation(&ctx, &mut app, Confirmation::Decline, "the decline");
    assert_eq!(app.screen, crate::app::AppScreen::Lock);
    assert_eq!(
        std::fs::read(dir.join(VAULT_TMP)).unwrap(),
        saved,
        "declining touched the interrupted save"
    );

    // The live vault's own password, in the same session.
    click_open_vault(&ctx, &mut app, OTHER);
    assert!(
        opened_with_note(&app, "Other old"),
        "the live vault did not open: {}",
        app.lock_error
    );
    assert_eq!(app.failed_attempts, 0, "the decline cost the next unlock");
    // That unlock is the `LiveOverUnopenedSave` cell: the save it does not open
    // is set aside, whole, exactly as the matrix asserts for it.
    let after = snapshot(&dir);
    let kept = new_safety_copies(
        &[(VAULT_FILE.to_string(), Vec::new())]
            .into_iter()
            .collect::<BTreeMap<_, _>>(),
        &after,
    );
    assert_eq!(kept.len(), 1, "{:?}", after.keys());
    assert_eq!(after[&kept[0]], saved, "the save was not kept whole");
    assert!(!after.contains_key(VAULT_TMP));
    drop(app);
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// A decline is not a guess and is not charged; a wrong password in the very same
/// directory still is. So declining is not a way to guess for free, and the
/// throttle is still a throttle.
#[test]
fn a_decline_takes_no_charge_and_a_wrong_password_still_does() {
    let dir = only_the_save_opens_with_pass("s2_confirm_charge");
    let ctx = crate::app::test_context();
    let mut app = crate::app::App::with_context(&ctx, None);

    click_open_vault(&ctx, &mut app, pass_str());
    answer_the_confirmation(&ctx, &mut app, Confirmation::Decline, "the decline");
    assert_eq!(app.failed_attempts, 0, "a decline was charged");
    assert_eq!(
        count_on_disk(&dir),
        0,
        "a decline left its charge on the disk"
    );
    assert!(app.delay_until.is_none(), "a decline earned a wait");

    // The same state, a password that opens nothing at all.
    click_open_vault(&ctx, &mut app, WRONG);
    assert_eq!(
        app.lock_error,
        crate::vault::error::UnlockFailure::Auth.prompt_message(),
        "a wrong password is not reported as one"
    );
    assert_eq!(app.failed_attempts, 1, "a guess went uncharged");
    assert_eq!(count_on_disk(&dir), 1, "the guess is not on disk");
    drop(app);
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// Declining again and again changes nothing and costs nothing: the folder is
/// byte-identical after each one and the counter stays at zero, so a user who is
/// not sure can say no as often as they like.
#[test]
fn repeated_declines_change_nothing_and_cost_nothing() {
    let dir = only_the_save_opens_with_pass("s2_confirm_repeated");
    let before = snapshot(&dir);
    let ctx = crate::app::test_context();
    let mut app = crate::app::App::with_context(&ctx, None);

    for round in 1..=3u32 {
        click_open_vault(&ctx, &mut app, pass_str());
        answer_the_confirmation(
            &ctx,
            &mut app,
            Confirmation::Decline,
            &format!("round {round}"),
        );
        assert_eq!(app.screen, crate::app::AppScreen::Lock, "round {round}");
        assert_eq!(
            app.lock_error,
            crate::vault::recovery::NOTICE_PROMOTION_DECLINED,
            "round {round}"
        );
        assert_eq!(
            app.failed_attempts, 0,
            "round {round}: a decline was charged"
        );
        assert_eq!(count_on_disk(&dir), 0, "round {round}");
        assert!(app.delay_until.is_none(), "round {round}");
        assert_eq!(
            snapshot(&dir),
            before,
            "round {round}: the folder is not as it was"
        );
    }
    drop(app);
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// `SEC-08`: a confirmation nobody answers ends with `Win+L`, or with the auto-lock's
/// default time, as Cancel ends it. The unlock behind it holds a
/// decrypted vault, and one click on [Confirm] is all it takes to be in.
#[test]
fn a_confirmation_nobody_answers_ends_as_declined() {
    use crate::security::autolock::AutoLockTimer;

    for win_l in [false, true] {
        let dir = only_the_save_opens_with_pass("s2_confirm_unanswered");
        let before = snapshot(&dir);
        let ctx = crate::app::test_context();
        let mut app = crate::app::App::with_context(&ctx, None);
        // The countdown of the last session, long over.
        app.autolock = AutoLockTimer::expired_for_test();
        click_open_vault(&ctx, &mut app, pass_str());
        let minimised_pass = |app: &mut crate::app::App| {
            let mut frame = eframe::Frame::_new_kittest();
            let input = egui::RawInput::default();
            let _ = ctx.run_logic(&input, |ctx| eframe::App::logic(app, ctx, &mut frame));
        };
        minimised_pass(&mut app);
        assert!(app.held_unlock.is_some(), "it has to wait for a while");
        assert_ne!(snapshot(&dir), before, "the attempt was charged");

        if win_l {
            crate::security::session_lock::signal_session_lock_for_test();
        } else {
            app.autolock = AutoLockTimer::expired_for_test();
        }
        minimised_pass(&mut app);
        assert!(app.held_unlock.is_none(), "Win+L: {win_l}: it still waits");
        assert_eq!(app.active_dialog, crate::app::ActiveDialog::None);
        assert_eq!(app.screen, crate::app::AppScreen::Lock);
        assert_eq!(
            app.lock_error,
            crate::vault::recovery::NOTICE_PROMOTION_DECLINED
        );
        // Not a guess, so not charged, and nothing moved.
        assert_eq!(app.failed_attempts, 0);
        assert_eq!(snapshot(&dir), before, "the folder is not as it was");
        drop(app);
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }
}

/// Nothing from either vault is on screen while the confirmation is open.
///
/// The unlock has decrypted a payload by this point — that is what makes the
/// question answerable — and the confirmation is on the **locked** side of the
/// boundary: the screen is the lock screen, no vault is installed on the
/// application, no key is held where a save could use it, and not one string the
/// fixtures put inside either file is painted.
#[test]
fn nothing_from_the_vault_is_on_screen_while_the_confirmation_is_open() {
    use crate::stress::recovery::lock_frame;

    let dir = only_the_save_opens_with_pass("s2_confirm_boundary");
    let ctx = crate::app::test_context();
    let mut app = crate::app::App::with_context(&ctx, None);
    click_open_vault(&ctx, &mut app, pass_str());
    assert_eq!(
        app.active_dialog,
        crate::app::ActiveDialog::PromoteInterruptedSave
    );

    assert_eq!(app.screen, crate::app::AppScreen::Lock, "the screen moved");
    assert!(app.vault.is_none(), "a vault is installed");
    assert!(app.session_key.is_none(), "a key is held");
    assert!(app.vault_name.is_none(), "the vault named itself");
    assert!(app.vault_uuid.is_none(), "the vault's UUID was adopted");

    // Four frames, as `dialogs::tests::dialog_frame` uses and for the same
    // reason: an `egui::Window` is auto-sized from the pass before, so the first
    // one does not yet paint at its settled size. Every frame is collected, so a
    // string from the vault appearing on any of them fails this.
    let mut painted = String::new();
    for _ in 0..4 {
        for (text, _) in lock_frame(&ctx, &mut app, Vec::new()) {
            painted.push('\u{1}');
            painted.push_str(&text);
        }
    }
    // The note titles and bodies of both files, and the vault name both carry.
    for from_the_vault in [
        "Later save",
        "the interrupted save",
        "Other old",
        "stress run 02",
        "StressA",
    ] {
        assert!(
            !painted.contains(from_the_vault),
            "{from_the_vault:?} is on the locked screen: {painted:?}"
        );
    }
    // …and the window that is up is the one that should be.
    assert!(
        painted.contains(crate::i18n::t().promote_save_title),
        "the confirmation is not on screen: {painted:?}"
    );
    drop(app);
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// `BUG-65`: the lock screen said "Vault not found" of every vault it could not read. One
/// that another program holds, or that this account may not open, is still there.
#[test]
fn a_vault_that_cannot_be_read_is_not_called_missing() {
    let dir = crate::platform::redirect_vault_dir("unlock_unreadable");
    let path = dir.join(VAULT_FILE);
    let ctx = crate::app::test_context();
    let mut app = crate::app::App::with_context(&ctx, None);
    let missing = |app: &crate::app::App| {
        app.lock_error.starts_with(
            crate::i18n::t()
                .lock_vault_not_found
                .split('{')
                .next()
                .unwrap(),
        )
    };

    // A folder in its place is a thing no account can read as a file, on any system.
    std::fs::create_dir(&path).unwrap();
    click_open_vault(&ctx, &mut app, pass_str());
    assert!(
        !app.lock_error.is_empty() && !missing(&app),
        "{}",
        app.lock_error
    );

    std::fs::remove_dir(&path).unwrap();
    click_open_vault(&ctx, &mut app, pass_str());
    assert!(missing(&app), "{}", app.lock_error);
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}
