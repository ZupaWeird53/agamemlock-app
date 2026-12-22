//! Files that 4.0.0 and 4.0.1 wrote still open, and hold what was put into them.
//!
//! AgamemLock is meant to be left alone for years, so the vault somebody opens
//! with a later build is an old one. Every other test reads what the code beside
//! it wrote a moment earlier, and a change made to both halves of a format — a
//! derivation label, a field's place, a padding rule — passes all of them while
//! no existing vault opens any more.
//!
//! The first three files in `testdata/` were written on 2026-12-22 by the source of the
//! tag `v4.0.0`, through the functions the application itself calls:
//!
//! * `vault-4.0.0.bin` — a vault with every kind of content a payload has, and
//!   two failed attempts in its trailer;
//! * `backup-4.0.0.bin` — a full backup of it, which takes two secrets. Its test
//!   is in `backup::restore`, one of the few files that may ask for both;
//! * `note-4.0.0.bin` — an `.agasec` file sent to that vault's identity. Its test
//!   is in `backup::secure_exchange`, next to the replay window it has to pass.
//!
//! Two more were written on the same day by the source of 4.0.1, through the same
//! functions, for what the first three do not hold:
//!
//! * `vault-tpm-4.0.1.bin` — a vault bound to a TPM, sealed under a supplement the
//!   test knows, since no test has the chip. Its test is in `vault::storage`;
//! * `note-4.0.1.bin` — an `.agasec` file, which since 4.0.1 names both halves of
//!   the sender's key. Its test is in `backup::secure_exchange`.
//!
//! **They are never regenerated.** A failure here is a build that cannot open the
//! files people have, whatever else is true of it. A new format gets new files
//! beside these. Their extension is `.bin` because `.gitignore` keeps vaults out of
//! the repository; the passwords below protect nothing else.

use crate::notes::model::{Contact, IdentityKeypair, Section, VaultPayload};
use crate::security::attempts::{read_state, TrailerKey};
use crate::vault::format::serialize_payload;
use crate::vault::storage::{decode_for_stress, UnlockResult};

const VAULT: &[u8] = include_bytes!("testdata/vault-4.0.0.bin");

/// When the vault in the files was created: 2026-12-01.
const BORN: i64 = 1_796_083_200;
const UUID: [u8; 16] = [0x40; 16];

/// The keypair made of these two secrets.
fn identity(sign: u8, agree: u8) -> IdentityKeypair {
    let signing = ed25519_dalek::SigningKey::from_bytes(&[sign; 32]);
    let secret = x25519_dalek::StaticSecret::from([agree; 32]);
    IdentityKeypair {
        ed25519_secret: signing.to_bytes(),
        ed25519_public: signing.verifying_key().to_bytes(),
        x25519_secret: secret.to_bytes(),
        x25519_public: x25519_dalek::PublicKey::from(&secret).to_bytes(),
    }
}

fn contact(id: u8, name: &str, who: &IdentityKeypair, verified: bool) -> Contact {
    Contact {
        id: [id; 16],
        name: name.to_owned(),
        ed25519_public: who.ed25519_public,
        x25519_public: who.x25519_public,
        fingerprint_verified: verified,
        added_at: BORN + i64::from(id),
    }
}

/// What was put into the vault.
pub(crate) fn what_4_0_0_wrote() -> VaultPayload {
    let long = "0123456789 абвгд ".repeat(400);
    let notes: [(&str, &str, Option<Section>); 8] = [
        ("Passphrase", "correct horse battery staple", None),
        (
            "Паролі \u{2014} робота",
            "Сервер: «кактус»\nПошта: їжак\n",
            Some(Section::Red),
        ),
        (
            "日本語のメモ",
            "一行目\n二行目\n\n四行目",
            Some(Section::Orange),
        ),
        ("Größe & Maß", "ß ẞ ü Ü é ñ ç", Some(Section::Yellow)),
        ("עברית", "שלום עולם", Some(Section::Green)),
        (
            "Emoji \u{1F510}",
            "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467} e\u{301}",
            Some(Section::Blue),
        ),
        ("Empty", "", Some(Section::Indigo)),
        ("Long", &long, Some(Section::Violet)),
    ];
    let mut payload = VaultPayload::new(BORN);
    for (id, (title, content, section)) in (1u8..).zip(notes) {
        let at = BORN + 60 * i64::from(id);
        payload.add_note([id; 16], title, content, at).unwrap();
        if section.is_some() {
            payload
                .set_note_section(&[id; 16], section, at + 30)
                .unwrap();
        }
    }
    payload.autolock_minutes = 480;
    payload.identity = Some(identity(7, 9));
    payload.contacts = vec![
        contact(1, "Olena \u{2014} Олена", &identity(11, 13), true),
        contact(2, "Müller", &identity(17, 19), false),
    ];
    payload.record_imported_message_id([0xA1; 16], BORN + 1000);
    payload.record_imported_message_id([0xA2; 16], BORN + 2000);
    let mut names = Section::ALL.map(|s| s.default_name().to_owned());
    names[0] = "Робота".to_owned();
    names[6] = "Archiv".to_owned();
    payload.section_names.rename(&names).unwrap();
    payload.screen_capture_protection = false;
    payload
}

/// Every field, compared as the bytes a save would write.
pub(crate) fn assert_the_same(read: &VaultPayload, written: &VaultPayload) {
    assert_eq!(read.notes, written.notes);
    assert_eq!(
        serialize_payload(read).unwrap(),
        serialize_payload(written).unwrap(),
        "the notes came back whole and something else did not"
    );
}

/// The vault opens with its password and holds everything it was given.
#[test]
fn a_vault_written_by_4_0_0_opens() {
    let opened = decode_for_stress(b"Golden-Vault-4.0.0!", VAULT);
    let Ok(UnlockResult::Real { payload, .. }) = opened else {
        panic!("this build cannot open a vault written by 4.0.0");
    };
    assert_the_same(&payload, &what_4_0_0_wrote());
}

/// The failed attempts recorded in it are still counted, so an update does not
/// hand anyone fresh guesses.
#[test]
fn the_attempts_4_0_0_recorded_still_count() {
    let dir = super::scratch("old_files_attempts");
    let path = dir.join("vault.agamemlock");
    std::fs::write(&path, VAULT).unwrap();
    let key = TrailerKey {
        vault_uuid: &UUID,
        tpm_supplement: None,
    };
    let state = read_state(&path, &key).unwrap();
    assert_eq!((state.count, state.last_fail_at), (2, 1_797_904_568));
    let _ = std::fs::remove_dir_all(&dir);
}
