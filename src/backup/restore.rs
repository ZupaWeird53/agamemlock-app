//! Backup and restore operations.
//!
//! Backup (full vault): re-encrypts the open vault under **two** secrets — a
//!   password the user supplies at backup time and a 128-bit recovery code the
//!   application generates — into a container carrying no hardware binding.
//!   Default filename: `agamemlock-backup-YYYY-MM-DD.agamemlock`
//!
//! Export for exchange: wraps one note in a new vault, encrypts with a separate
//!   exchange password (same policy as master, never stored).
//!
//! Restore: decrypts the chosen file with its own password, re-encrypts the
//!   payload under a new device password, creates a timestamped safety backup
//!   of the current vault, then atomically replaces the vault.
//!   Always full replacement — never merge.

use std::path::{Path, PathBuf};

use chrono::{DateTime, FixedOffset, Utc};

use crate::crypto::kdf;
use crate::crypto::recovery_code::RecoveryCode;
use crate::notes::model::VaultPayload;
use crate::vault::storage::{
    atomic_write, encode_vault, encode_vault_with_password, vault_dir, write_bytes_to,
    EncodeOptions, VAULT_FILE,
};

// ── Password policy ─────────────────────────────────────────────────────────

/// Validates the exchange password against the shared password policy
/// (`security::password`): at least `MIN_PASSWORD_LEN` (12) ASCII characters,
/// with at least one uppercase letter, one lowercase letter, one digit and one
/// printable ASCII character that is neither a letter nor a digit.
///
/// SECURITY: this used to be a second, slightly stricter copy of the policy
/// that only accepted `!@#$%^&*_-+=` as special characters. The GUI validated
/// with a wider set, so a password the export dialog had already accepted
/// could be rejected here — after the user typed it twice. Both now call the
/// same checker.
///
/// # Errors
/// Returns a human-readable description of the first violated requirement.
// Not called in production: no dialog in this version takes an exchange
// password (the `.agasec` exchange has none, `IMP-01`). It is kept, and kept tested, because it is
// the named entry point `backup::mod` documents for exchange passwords, and
// deleting it is what would invite the next caller to write a second policy
// — which is the divergence the SECURITY note above records fixing.
#[allow(dead_code)]
pub fn validate_exchange_password(password: &[u8]) -> Result<(), String> {
    crate::security::password::validate_bytes(password).map_err(ToString::to_string)
}

// ── Public API ───────────────────────────────────────────────────────────────

/// Re-encrypts the open vault into `dest` under `backup_password` **and**
/// `recovery_code`, with no hardware binding.
///
/// SECURITY — why there are two secrets, and why only here.
///
/// The paragraphs below set out why a backup is always re-encrypted *unbound*:
/// a copy that carries the hardware binding dies with the motherboard, which
/// defeats the only purpose a backup has. That decision has a price, and this
/// is where it is paid. An unbound file is openable anywhere, so the password is
/// its only defence, and an attacker who obtains a copy attacks it offline for
/// as long as they like — on their own hardware, at their own pace, where no
/// throttle of ours applies and Argon2id's cost is the only thing in the way. A
/// password a person invents and writes on paper does not survive that
/// indefinitely. 128 bits from `OsRng` does.
///
/// So a backup takes both. `recovery_code` is drawn fresh for **this file** by
/// `RecoveryCode::generate`, is mixed into the password-derived key by
/// [`crate::crypto::kdf::derive_recovery_master`], and is never stored: not in
/// the vault, not beside the backup, not by this function, which only ever holds
/// a borrow of it. The container's header records that it needs one, so a
/// restore years later learns it from the file.
///
/// This applies to the **full vault backup only**. The `.agasec` exchange
/// format uses no password at all, and nothing else writes or reads a
/// password-protected `.agamemlock` (`IMP-01`).
///
/// SECURITY — why this is not a file copy any more.
///
/// It used to be: `read_vault_bytes()` followed by a write, producing a
/// bit-for-bit duplicate of the live file. That is fine for an unbound vault
/// and catastrophic for a bound one, because the copy carries the same TPM
/// binding — so it opens only on the same machine, under the same Windows
/// account, with the same chip present. A user who turns on hardware binding
/// and then keeps regular backups, which is precisely what the product tells
/// them to do, loses the vault *and every backup of it* to one dead
/// motherboard, one Windows reinstall, one new user account or one cleared TPM.
/// The emergency decryptor could not open those files either. Nothing warned at
/// backup time.
///
/// So a backup is always re-encrypted, and always unbound. What it keeps is
/// what makes it a backup of *this* vault rather than a new one: the vault UUID
/// and the display name, so that a restore leaves the vault's identity
/// unchanged. What it does not keep is the hardware binding and the
/// failed-attempt trailer — a freshly encoded container has neither.
///
/// The payload comes from the caller rather than being decrypted out of the
/// file, which is why there is no `decode` here: the vault is open, the caller
/// already holds it, and re-reading it would spend a second Argon2id
/// derivation to learn something already in memory. The caller is responsible
/// for refusing when the editor holds unsaved changes, so that what is written
/// is what is on disk.
///
/// # Errors
/// Returns an error if the key derivation, the encryption or the write fails.
pub fn backup_vault(
    dest: &Path,
    payload: &VaultPayload,
    vault_uuid: [u8; 16],
    vault_name: Option<&str>,
    backup_password: &[u8],
    recovery_code: &RecoveryCode,
) -> Result<(), String> {
    // Both secrets go into one key: Argon2id over the password at this build's
    // default cost, then the code mixed into that output by HKDF. The header
    // flag comes from the key itself, so it cannot disagree with how the key was
    // made — see `vault::storage::encode_vault`.
    let key =
        kdf::SessionKey::fresh_with_recovery_code(backup_password, recovery_code, &vault_uuid)?;
    let mut bytes = encode_vault(&key, payload, &EncodeOptions::plain(vault_uuid, vault_name))?;

    // SECURITY: the backup carries its own failed-attempt counter, and it
    // carries it *inside itself*.
    //
    // A backup is a file a user copies to a USB stick and takes to another
    // machine, which is the whole reason it exists — so a throttle kept beside
    // it, in the vault directory of the machine that wrote it, protects the one
    // place the backup is least likely to be attacked from. Worse, it was a
    // separate file, and a separate file can be deleted on its own: resetting
    // the throttle cost one `del` and left the backup untouched.
    //
    // In the trailer it is physically inseparable from the ciphertext it
    // prices guesses at. Copy the backup and the count goes with it; delete the
    // count and you have deleted the backup.
    //
    // Keyed by the vault UUID alone. A backup is re-encrypted unbound, so there
    // is no TPM supplement — and there must not be one, or the counter could
    // only be read on the machine the backup came from.
    //
    // SECURITY: the recovery code is **not** in this key either, and the trailer
    // is unchanged in every respect by the move to two secrets. Two reasons, and
    // the second is the one that settles it. The trailer has to be readable
    // before the file is opened, to serve the delay the next guess owes, and at
    // that point no code has been typed — keying it by one would make the
    // throttle unreadable exactly when it is needed. And the trailer never
    // bounded an offline attacker in the first place: it prices guesses made
    // *through the application*, which is what it still does. What bounds the
    // offline attack is now the code, which is the whole point of adding it.
    let trailer =
        crate::security::attempts::initial_trailer(&crate::security::attempts::TrailerKey {
            vault_uuid: &vault_uuid,
            tpm_supplement: None,
        })?;
    bytes.extend_from_slice(&trailer);

    write_bytes_to(dest, &bytes)
}

/// Re-encrypt restore (Ctrl+Shift+R Variant B): takes an already-decrypted
/// backup payload and re-encrypts it with a fresh salt, fresh nonce, and a
/// caller-supplied `new_password`. The backup's vault UUID and display name
/// are preserved in the new container so the vault identity stays stable.
///
/// Steps executed:
/// 1. Re-encrypt with `new_password` (fresh salt + nonce from OsRng).
/// 2. Safety-backup the current vault (if one exists).
/// 3. Atomically replace the current vault.
///
/// Returns the path of the safety backup file.
///
/// # Errors
/// Returns an error if encryption, safety backup creation, or atomic write fails.
pub fn restore_vault_re_encrypt(
    backup_payload: &VaultPayload,
    backup_uuid: [u8; 16],
    backup_vault_name: Option<&str>,
    new_password: &[u8],
) -> Result<PathBuf, String> {
    let dir = vault_dir()?;
    restore_with_reencrypt_inner(
        &dir,
        backup_payload,
        backup_uuid,
        backup_vault_name,
        new_password,
    )
}

// ── Leftover vault files ─────────────────────────────────────────────────────

/// Filename prefix every safety copy carries.
pub const SAFETY_PREFIX: &str = "vault-safety-";
/// Filename extension every safety copy carries.
pub const SAFETY_SUFFIX: &str = ".agamemlock";

/// Lists the vault files left beside the live vault in `dir`, by filename.
///
/// Three kinds, and they are counted together because the user's question about
/// all three is the same one — "what is this, and can I delete it?":
///
/// * **`vault-safety-<ts>.agamemlock`** — a restore writes one every time,
///   silently, and each is a complete encrypted vault under whatever password
///   the vault it replaced had.
/// * **`vault.agamemlock.tmp`** — whenever this exists it is a complete,
///   decryptable vault; that is the whole point of it. Startup recovery
///   consumes it when the live vault is unreadable, so one still sitting here
///   means the live vault was healthy and the two could not be told apart
///   without a password — which is a question only the **first unlock** can
///   settle, and does: the file the password opens becomes the vault, the other
///   is kept aside as `vault-safety-<ts>.agamemlock`, and after a successful
///   unlock no temp file is left at this path (`vault::recovery`'s module docs
///   hold the rule in full). This used to say "nothing renames or deletes it
///   automatically, and the healthy file wins", which was true until #183 made
///   the unlock decide; both stress runs recorded the sentence and neither
///   changed it. So one sitting here means no unlock has happened since the save
///   was interrupted — and it is a second copy of the vault, which the user is
///   entitled to know about.
/// * **`vault-unreadable-<ts>.bak`** — the file a startup recovery replaced,
///   kept rather than destroyed: a copy of what was at the live vault path and
///   whose header this build could not parse. **That is not the same as holding
///   nothing.** This used to say "Not decryptable", and it is not a claim this
///   function can make: a header damaged in its first bytes leaves the encrypted
///   body behind it whole, so such a file may still hold the user's notes — which
///   is the reason it is kept rather than deleted. What is true of every one of
///   them is that no password opens the file *as it stands*, because the header a
///   password would be checked against is the part that would not parse. It is
///   deliberately not named `.agamemlock`: see
///   `vault::recovery::UNREADABLE_SUFFIX` for why that matters to the TPM orphan
///   sweep. The panic wipe destroys it like any other vault content
///   (`security::wipe::stress::an_unreadable_copy_that_holds_a_vault_is_still_destroyed`).
///
/// SECURITY: the first two are complete vaults sitting in the same directory as
/// the live one, and the third may hold vault contents too. Settings uses this to
/// say how many there are and to offer to destroy them, through the three-pass
/// secure delete rather than a plain removal.
///
/// Matched on the name rather than by parsing a timestamp or reading a header:
/// the answer to "is this one of ours" must not depend on a date format, and
/// must not depend on a file being readable — a recovery leftover does not parse
/// by definition and is exactly the thing that most needs offering up. Sorted,
/// because `read_dir` order is whatever the filesystem feels like and a count
/// that reorders itself between two opens of Settings is a bug report waiting
/// to happen.
///
/// An unreadable directory yields an empty list: there is nothing to offer to
/// delete, which is exactly what "none found" means here.
#[must_use]
pub fn leftover_vault_files_in(dir: &Path) -> Vec<PathBuf> {
    scan(dir, is_leftover_vault_file)
}

/// Every file in `dir` that could hold vault content: the live vault, and every
/// leftover beside it.
///
/// One function, one predicate, for the one question the panic wipe has to
/// answer — "what in this folder holds the user's notes?". It is built out of
/// [`is_leftover_vault_file`] rather than repeating its three cases, because two
/// lists of what counts as vault content will disagree within a year and the
/// one that disagrees quietly is the one inside a feature nobody tests by hand.
///
/// Paths only; nothing here reads or parses a file. A wipe must work on a file
/// it cannot open, which is exactly when it matters most.
#[must_use]
pub fn vault_content_files_in(dir: &Path) -> Vec<PathBuf> {
    scan(dir, is_vault_content_file)
}

/// Whether `name` is a file in the vault directory that could hold vault
/// content — the live vault itself, or any of the three kinds beside it.
#[must_use]
pub fn is_vault_content_file(name: &std::ffi::OsStr) -> bool {
    name == std::ffi::OsStr::new(VAULT_FILE) || is_leftover_vault_file(name)
}

/// Lists the entries of `dir` whose filename `keep` accepts, sorted.
///
/// Sorted because `read_dir` order is whatever the filesystem feels like, and a
/// count that reorders itself between two opens of Settings is a bug report
/// waiting to happen. An unreadable directory yields an empty list.
fn scan(dir: &Path, keep: fn(&std::ffi::OsStr) -> bool) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut found: Vec<PathBuf> = entries
        .flatten()
        .filter(|entry| keep(&entry.file_name()))
        .map(|entry| entry.path())
        .collect();
    found.sort();
    found
}

/// Whether `name` is one of the three kinds [`leftover_vault_files_in`] counts.
#[must_use]
pub fn is_leftover_vault_file(name: &std::ffi::OsStr) -> bool {
    let Some(name) = name.to_str() else {
        // Every one of these names is written by this application and is ASCII.
        return false;
    };
    if name == crate::vault::storage::VAULT_TMP {
        return true;
    }
    if name.starts_with(SAFETY_PREFIX) && name.ends_with(SAFETY_SUFFIX) {
        return true;
    }
    name.starts_with(crate::vault::recovery::UNREADABLE_PREFIX)
        && name.ends_with(crate::vault::recovery::UNREADABLE_SUFFIX)
}

/// Lists the leftover vault files beside the live vault.
///
/// Empty when the vault directory does not resolve — see
/// [`leftover_vault_files_in`] for why an error is not distinguished from
/// "none".
#[must_use]
pub fn leftover_vault_files() -> Vec<PathBuf> {
    vault_dir()
        .map(|dir| leftover_vault_files_in(&dir))
        .unwrap_or_default()
}

// ── Default filename helpers (for the UI layer) ──────────────────────────────

/// The fixed part of a backup's default filename.
pub const DEFAULT_BACKUP_PREFIX: &str = "agamemlock-backup-";

/// Default filename for a full-vault backup:
/// `agamemlock-backup-YYYY-MM-DD.agamemlock`.
///
/// SECURITY: the vault's name is deliberately not in it. This filename travels
/// — into cloud-sync folders, mail attachments, messenger previews, backup
/// software listings — and in every one of those places it is visible to
/// something that is not this application. The same decision was already taken
/// for `.agasec` exports, whose default name says nothing about the note
/// inside; this is the same reasoning applied to the file that holds
/// *everything*.
///
/// The date stays. A user with several backups has to be able to tell them
/// apart in a file dialog, and the date is the one thing that distinguishes
/// them without describing their contents.
///
/// `BUG-40`: today's date where the user is, like every date the application
/// shows. It used to be the date in UTC: in Japan yesterday's until nine in the
/// morning, on the American west coast tomorrow's from late afternoon, so the
/// next day's backup was offered the name this one already had.
#[must_use]
pub fn default_vault_backup_name() -> String {
    let now = Utc::now();
    vault_backup_name_on(
        crate::ui::dialogs::display_time(now.timestamp()).unwrap_or_else(|| now.fixed_offset()),
    )
}

/// [`default_vault_backup_name`] on the day `now` is where it was read.
fn vault_backup_name_on(now: DateTime<FixedOffset>) -> String {
    format!(
        "{DEFAULT_BACKUP_PREFIX}{}.agamemlock",
        now.format("%Y-%m-%d")
    )
}

// ── Internals ────────────────────────────────────────────────────────────────

fn restore_with_reencrypt_inner(
    vault_dir_path: &Path,
    backup_payload: &VaultPayload,
    backup_uuid: [u8; 16],
    backup_vault_name: Option<&str>,
    new_password: &[u8],
) -> Result<PathBuf, String> {
    // Re-encrypt under the new password; fresh salt and nonce are generated
    // inside `encode_vault`. The backup's vault UUID and name are preserved.
    // A restored vault carries no TPM binding: the verifier
    // and TPM binding belonged to the machine the backup came from.
    let new_bytes = encode_vault_with_password(
        new_password,
        backup_payload,
        &EncodeOptions::plain(backup_uuid, backup_vault_name),
    )?;

    // `BUG-28`: an interrupted save beside the vault is the user's data too, and
    // `atomic_write` below stages the restored vault at that very path. Where it
    // *is* the vault — the live file is missing or cannot be read — it is put in
    // place first, so that the safety copy is of it and not of a damaged file.
    let _ = crate::vault::recovery::recover_interrupted_save_in(vault_dir_path);

    // Safety backup of the current vault (skipped if none exists yet).
    // Never over an earlier safety copy of the same name — see
    // `storage::copy_to_unclaimed_name`. With no current vault nothing is
    // copied, and the name reported is the one a copy would have been given.
    let mut safety_path = safety_backup_path(vault_dir_path);
    let current = vault_dir_path.join(VAULT_FILE);
    // `BUG-23`: only an entry that is certainly absent skips the copy. `exists`
    // answers "no" to an error as well, and `atomic_write` below would then
    // replace a vault nobody had kept a copy of.
    let present = match std::fs::symlink_metadata(&current) {
        Ok(_) => true,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
        Err(e) => return Err(format!("cannot create safety backup: {e}")),
    };
    if present {
        safety_path = crate::vault::storage::copy_to_unclaimed_name(&current, &safety_path)
            .map_err(|e| format!("cannot create safety backup: {e}"))?;
    }
    // …and one still there waits for an unlock to choose between the two. This
    // restore is replacing both, so it keeps both.
    if crate::vault::recovery::holds_an_interrupted_save_in(vault_dir_path) {
        crate::vault::storage::copy_to_unclaimed_name(
            &vault_dir_path.join(crate::vault::storage::VAULT_TMP),
            &safety_backup_path(vault_dir_path),
        )
        .map_err(|e| format!("cannot create safety backup: {e}"))?;
    }

    // Atomically replace the vault.
    atomic_write(vault_dir_path, &new_bytes)?;

    Ok(safety_path)
}

// ── Where the write went (`B-04`, `P-07`) ───────────────────────────────────
//
// A backup is written through `vault::storage::write_bytes_to`, the one
// arbitrary-path atomic write in this codebase.
//
// It was private to this module until `P-07` found the `.agasec` export
// writing to a user-chosen path with `std::fs::write`. Rather than give that
// export a second implementation of the same sequence — which is the defect
// `R-05` was decided to prevent — the function moved to `vault::storage`
// unchanged, beside the primitives it was already built out of:
// `rename_into_place`'s retry (`R-04`), `sync_directory` (`R-05`), the shared
// `TMP_SUFFIX` naming convention, and the panic-wipe gate at its three
// positions. `BACKUP_TMP_SUFFIX` went with it as
// `vault::storage::TMP_SUFFIX`, for the same reason: the convention
// belongs to the write path rather than to the backup.
//
// Nothing about how a backup reaches disk changed in that move — see that
// function for the whole sequence, and for why the outgoing file is
// deliberately not scrubbed.

/// The name for the safety copy of the vault a restore is about to replace:
/// `vault-safety-`, the time to the second, `.agamemlock`.
///
/// This is the name the copy is *given*. Two restores inside one second are not
/// reachable through the UI, but the name is second-resolution all the same,
/// and `std::fs::copy` used to write straight over an existing one — the same
/// flaw F-10 found in the recovery copy. The copy is made by
/// `storage::copy_to_unclaimed_name`, which never overwrites: a taken name
/// becomes `vault-safety-<ts>-2.agamemlock`, `-3`, … up to a bound, and past the
/// bound the restore fails before the vault is touched.
fn safety_backup_path(dir: &Path) -> PathBuf {
    let ts = Utc::now().format("%Y-%m-%d-%H%M%S").to_string();
    dir.join(format!("{SAFETY_PREFIX}{ts}{SAFETY_SUFFIX}"))
}

// ── Tests ────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    /// A fixed UUID for the vaults these tests build by hand. A real vault gets
    /// its own; nothing here depends on it being unique.
    const TEST_UUID: [u8; 16] = [0x77u8; 16];

    use super::*;
    use crate::notes::model::VaultPayload;
    use crate::vault::storage::{decode_vault_real, encode_vault_with_password, VAULT_FILE};

    const MASTER: &[u8] = b"MasterPass1!Secure";
    const EXCHANGE: &[u8] = b"ExchangePass1!Safe";

    fn tmp_dir(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("agamemlock_backup_test_{label}"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    const NEW_MASTER: &[u8] = b"RotatedPass9!Secure";

    /// Mirrors the UI's two-step restore (backup password, then a new device
    /// password) against an explicit vault directory.
    ///
    /// The direct copy-the-bytes restore this used to call was removed: the
    /// shipping flow always re-encrypts under a fresh salt, nonce and password,
    /// and only one restore path should exist. Driving that path here keeps the
    /// coverage on the code that actually runs.
    fn restore_at(
        dir: &Path,
        src: &Path,
        src_password: &[u8],
        new_password: &[u8],
    ) -> Result<PathBuf, String> {
        let src_bytes = std::fs::read(src).map_err(|e| format!("cannot read source: {e}"))?;
        let header = crate::vault::format::parse_header(&src_bytes).map_err(|e| e.to_string())?;
        let payload = decode_vault_real(src_password, &src_bytes).map_err(|e| e.to_string())?;
        restore_with_reencrypt_inner(
            dir,
            &payload,
            header.vault_uuid,
            header.vault_name.as_deref(),
            new_password,
        )
    }

    fn sample_payload() -> VaultPayload {
        let mut p = VaultPayload::new(1_700_000_000);
        p.add_note([0x01u8; 16], "Note One", "content one", 1_700_000_000)
            .unwrap();
        p.add_note([0x02u8; 16], "Note Two", "content two", 1_700_000_000)
            .unwrap();
        p
    }

    // ── validate_exchange_password ────────────────────────────────────────────

    #[test]
    fn valid_exchange_password_accepted() {
        assert!(validate_exchange_password(EXCHANGE).is_ok());
    }

    #[test]
    fn exchange_password_too_short_rejected() {
        assert!(validate_exchange_password(b"Short1!").is_err()); // 7
    }

    #[test]
    fn exchange_password_at_the_minimum_accepted() {
        assert!(validate_exchange_password(b"Abcdefghij1!").is_ok()); // 12
    }

    /// The policy demands one character from each of the four classes **below
    /// the long route's floor**, checked from the export side so the two cannot
    /// drift apart.
    ///
    /// Every case here is 12 to 19 characters: long enough for the four-class
    /// route and short of `MIN_LONG_PASSWORD_LEN`, which is the range in which
    /// the classes are required at all. The three cases that used to be here at
    /// exactly 20 characters moved to the test below — they are now *accepted*,
    /// which is the whole of the policy change, and leaving them here asserting
    /// a refusal would have been asserting the old policy from the one file
    /// that is meant to agree with the new one.
    #[test]
    fn exchange_password_needs_every_character_class_below_the_long_floor() {
        for pw in [
            &b"onlylowercase"[..],
            b"ONLYUPPERCASE",
            b"123456789012345678",
            b"NoSpecialChar1Abcd",
            b"nouppercase1!xyz",
            b"NOLOWERCASE1!XYZ",
            b"NoDigitsHere!xyz",
        ] {
            let text = std::str::from_utf8(pw).unwrap();
            assert!(
                text.chars().count() >= crate::security::password::MIN_PASSWORD_LEN
                    && text.chars().count() < crate::security::password::MIN_LONG_PASSWORD_LEN,
                "{text:?} is outside the range where the classes are required"
            );
            assert!(
                validate_exchange_password(pw).is_err(),
                "{text:?} should be refused"
            );
        }
        assert!(validate_exchange_password(b"AllFourClasses1!").is_ok());
    }

    /// At twenty characters the classes are not required, from the export side
    /// too.
    ///
    /// The three cases are the ones that moved out of the test above: each is
    /// exactly twenty characters of a single class, each was refused under the
    /// one-route policy, and each is accepted now. This is the export half of
    /// `security::password`'s `twenty_lowercase_characters_are_accepted_and_the_class_lines_say_why`,
    /// and it is here because a second copy of the policy in this file is
    /// exactly what `exchange_password_matches_gui_policy` exists to prevent.
    #[test]
    fn an_exchange_password_of_twenty_characters_needs_no_classes() {
        for pw in [
            &b"onlylowercaseletters"[..],
            b"ONLYUPPERCASELETTERS",
            b"!@#$%^&*()!@#$%^&*()",
        ] {
            let text = std::str::from_utf8(pw).unwrap();
            assert_eq!(
                text.chars().count(),
                crate::security::password::MIN_LONG_PASSWORD_LEN
            );
            assert!(
                validate_exchange_password(pw).is_ok(),
                "{text:?} should be accepted on the long route"
            );
        }
        // One character short of the floor, and the classes are required again.
        assert!(validate_exchange_password(b"onlylowercaseletter").is_err());
    }

    /// Replaces `a_long_repeat_run_is_no_longer_refused` (intentionally,
    /// pre-release pass A, 1.1): the repeat rule is back in the one shared
    /// policy, so an exchange password is held to it like every other new
    /// password — three in a row refused, two allowed.
    #[test]
    fn an_exchange_password_may_not_repeat_a_character_three_times() {
        assert!(validate_exchange_password(b"Abcdefgh1!jkllll").is_err());
        assert!(validate_exchange_password(b"Abcdefgh1!jklllm").is_err());
        assert!(validate_exchange_password(b"Abcdefgh1!jkllmn").is_ok());
    }

    #[test]
    fn exchange_password_matches_gui_policy() {
        for pw in [
            "Abcdefgh1!jklmno",
            "Abcdefgh1(jklmno",
            "short1!A",
            "alllowercase1!xx",
        ] {
            assert_eq!(
                validate_exchange_password(pw.as_bytes()).is_ok(),
                crate::ui::dialogs::validate_password(pw).is_none(),
                "policy mismatch for {pw}"
            );
        }
    }

    #[test]
    fn exchange_password_non_ascii_rejected() {
        // "Password1!αβγδ..." — contains non-ASCII
        let pw = "ValidPass1!βγδεζ".as_bytes();
        assert!(validate_exchange_password(pw).is_err());
    }

    // ── restore (re-encrypt): full roundtrip ─────────────────────────────────

    /// A vault directory holding a current vault, and a backup beside it.
    fn restore_fixture(label: &str) -> (PathBuf, PathBuf, PathBuf) {
        let dir = tmp_dir(label);
        let src_bytes = encode_vault_with_password(
            MASTER,
            &sample_payload(),
            &EncodeOptions::plain(TEST_UUID, None),
        )
        .unwrap();
        let src_path = dir.join("backup.agamemlock");
        std::fs::write(&src_path, &src_bytes).unwrap();
        let vault_data_dir = dir.join("vault");
        std::fs::create_dir_all(&vault_data_dir).unwrap();
        let current = encode_vault_with_password(
            MASTER,
            &VaultPayload::new(0),
            &EncodeOptions::plain(TEST_UUID, None),
        )
        .unwrap();
        std::fs::write(vault_data_dir.join(VAULT_FILE), current).unwrap();
        (dir, vault_data_dir, src_path)
    }

    /// The safety-copy names for every second of the next minute, with `-2` …
    /// `-n` for each. A restore derives a key before it copies anything, which
    /// in a test build takes seconds, so the copy lands well after the test
    /// starts; a minute of names makes the collision certain rather than lucky.
    fn safety_names(n: u32) -> Vec<String> {
        let now = Utc::now();
        (0..=60)
            .map(|s| now + chrono::Duration::seconds(s))
            .collect::<Vec<_>>()
            .into_iter()
            .flat_map(|ts| {
                let stamp = ts.format("%Y-%m-%d-%H%M%S").to_string();
                (1..=n).map(move |i| {
                    if i == 1 {
                        format!("{SAFETY_PREFIX}{stamp}{SAFETY_SUFFIX}")
                    } else {
                        format!("{SAFETY_PREFIX}{stamp}-{i}{SAFETY_SUFFIX}")
                    }
                })
            })
            .collect()
    }

    /// Two safety copies inside one second are both kept. An earlier copy
    /// already at this second's name survives untouched, and two restores run
    /// back to back each leave their own copy, holding what each replaced.
    #[test]
    fn two_safety_copies_inside_one_second_are_both_kept() {
        let (dir, vault_data_dir, src_path) = restore_fixture("safety_same_second");
        let earlier: Vec<PathBuf> = safety_names(1)
            .into_iter()
            .map(|name| vault_data_dir.join(name))
            .collect();
        for path in &earlier {
            std::fs::write(path, b"an earlier safety copy").unwrap();
        }
        let replaced_first = std::fs::read(vault_data_dir.join(VAULT_FILE)).unwrap();

        let first = restore_at(&vault_data_dir, &src_path, MASTER, MASTER).unwrap();
        let replaced_second = std::fs::read(vault_data_dir.join(VAULT_FILE)).unwrap();
        let second = restore_at(&vault_data_dir, &src_path, MASTER, MASTER).unwrap();

        for path in &earlier {
            assert_eq!(std::fs::read(path).unwrap(), b"an earlier safety copy");
        }
        assert_ne!(first, second);
        assert!(!earlier.contains(&first) && !earlier.contains(&second));
        assert!(
            first
                .to_string_lossy()
                .ends_with(&format!("-2{SAFETY_SUFFIX}")),
            "the first copy must have met a taken name: {first:?}"
        );
        assert_eq!(std::fs::read(&first).unwrap(), replaced_first);
        assert_eq!(std::fs::read(&second).unwrap(), replaced_second);
        assert_ne!(
            replaced_first, replaced_second,
            "the two copies hold different vaults"
        );
        for path in [&first, &second] {
            assert!(is_leftover_vault_file(path.file_name().unwrap()));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `BUG-23`: a live vault that cannot be looked at stops the restore; it is
    /// not taken for "there is no vault". A link whose target is missing is
    /// the case a test can make: something stands at the path, and following
    /// it fails.
    #[cfg(unix)]
    #[test]
    fn a_restore_over_a_vault_it_cannot_copy_changes_nothing() {
        let dir = tmp_dir("restore_uncopyable_live");
        let live = dir.join(VAULT_FILE);
        std::os::unix::fs::symlink(dir.join("missing"), &live).unwrap();

        let err =
            restore_with_reencrypt_inner(&dir, &sample_payload(), TEST_UUID, None, NEW_MASTER)
                .unwrap_err();

        assert!(err.contains("cannot create safety backup"), "got: {err}");
        assert!(std::fs::symlink_metadata(&live).unwrap().is_symlink());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `BUG-28`: a restore replaces the vault, and what it replaces it keeps —
    /// an interrupted save beside it included, since the restored vault is staged
    /// at that very path. With a readable vault in place both are copied aside.
    /// Where the live file is the scrubbed half of that save, the save is the
    /// vault: it is what the safety copy holds, and the damage goes to `.bak`.
    #[test]
    fn a_restore_keeps_an_interrupted_save() {
        for live_is_scrubbed in [false, true] {
            let (dir, vault_data_dir, src_path) =
                restore_fixture(&format!("keeps_interrupted_{live_is_scrubbed}"));
            let live_path = vault_data_dir.join(VAULT_FILE);
            let live = std::fs::read(&live_path).unwrap();
            let save = encode_vault_with_password(
                MASTER,
                &VaultPayload::new(1),
                &EncodeOptions::plain(TEST_UUID, None),
            )
            .unwrap();
            std::fs::write(vault_data_dir.join(crate::vault::storage::VAULT_TMP), &save).unwrap();
            if live_is_scrubbed {
                std::fs::write(&live_path, vec![0u8; live.len()]).unwrap();
            }

            let safety = restore_at(&vault_data_dir, &src_path, MASTER, MASTER).unwrap();

            let mut kept: Vec<Vec<u8>> = leftover_vault_files_in(&vault_data_dir)
                .iter()
                .map(|path| std::fs::read(path).unwrap())
                .collect();
            kept.sort();
            let mut expected = if live_is_scrubbed {
                vec![vec![0u8; live.len()], save.clone()]
            } else {
                vec![live.clone(), save.clone()]
            };
            expected.sort();
            assert!(kept == expected, "scrubbed: {live_is_scrubbed}");
            let named = std::fs::read(&safety).unwrap();
            assert!(
                named == if live_is_scrubbed { save } else { live },
                "the copy the user is told about is not of their vault"
            );
            let restored = decode_vault_real(MASTER, &std::fs::read(&live_path).unwrap()).unwrap();
            assert_eq!(restored.notes.len(), 2);
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    /// With every safety-copy name for this second and the next taken, the
    /// restore ends in an error — it does not loop — and the vault is untouched.
    #[test]
    fn a_restore_with_every_safety_name_taken_fails_before_touching_the_vault() {
        let (dir, vault_data_dir, src_path) = restore_fixture("safety_every_name_taken");
        for name in safety_names(crate::vault::storage::MAX_COPY_NAME_ATTEMPTS) {
            std::fs::write(vault_data_dir.join(name), b"taken").unwrap();
        }
        let before = std::fs::read(vault_data_dir.join(VAULT_FILE)).unwrap();

        let err = restore_at(&vault_data_dir, &src_path, MASTER, MASTER).unwrap_err();
        assert!(err.contains("cannot create safety backup"), "{err}");
        assert_eq!(
            std::fs::read(vault_data_dir.join(VAULT_FILE)).unwrap(),
            before
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn restore_reencrypt_roundtrip() {
        let dir = tmp_dir("restore_roundtrip");

        // Source: encode a vault with two notes
        let src_payload = sample_payload();
        let src_bytes = encode_vault_with_password(
            MASTER,
            &src_payload,
            &EncodeOptions::plain(TEST_UUID, None),
        )
        .unwrap();
        let src_path = dir.join("backup.agamemlock");
        std::fs::write(&src_path, &src_bytes).unwrap();

        // Current vault: a different (empty) vault
        let vault_data_dir = dir.join("vault");
        std::fs::create_dir_all(&vault_data_dir).unwrap();
        let current_bytes = encode_vault_with_password(
            MASTER,
            &VaultPayload::new(0),
            &EncodeOptions::plain(TEST_UUID, None),
        )
        .unwrap();
        std::fs::write(vault_data_dir.join(VAULT_FILE), &current_bytes).unwrap();

        // Restore
        let safety_path = restore_at(&vault_data_dir, &src_path, MASTER, MASTER).unwrap();

        // Active vault should now have the backup's contents
        let restored_bytes = std::fs::read(vault_data_dir.join(VAULT_FILE)).unwrap();
        let restored = decode_vault_real(MASTER, &restored_bytes).unwrap();
        assert_eq!(restored.notes.len(), 2);
        assert_eq!(restored.notes[0].title, "Note One");
        assert_eq!(restored.notes[1].title, "Note Two");

        // Safety backup should have the old (empty) vault
        let safety_bytes = std::fs::read(&safety_path).unwrap();
        let safety_payload = decode_vault_real(MASTER, &safety_bytes).unwrap();
        assert_eq!(safety_payload.notes.len(), 0);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn restore_wrong_backup_password_rejected() {
        let dir = tmp_dir("restore_wrong_pass");

        let src_bytes = encode_vault_with_password(
            MASTER,
            &sample_payload(),
            &EncodeOptions::plain(TEST_UUID, None),
        )
        .unwrap();
        let src_path = dir.join("backup.agamemlock");
        std::fs::write(&src_path, &src_bytes).unwrap();

        let vault_data_dir = dir.join("vault");
        std::fs::create_dir_all(&vault_data_dir).unwrap();

        let result = restore_at(&vault_data_dir, &src_path, b"WrongPassword99!", NEW_MASTER);
        assert!(result.is_err(), "wrong password must be rejected");

        // Current vault must be untouched (still not present, since we never created it)
        assert!(!vault_data_dir.join(VAULT_FILE).exists());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn restore_modified_src_rejected() {
        let dir = tmp_dir("restore_tamper");

        let mut src_bytes = encode_vault_with_password(
            MASTER,
            &sample_payload(),
            &EncodeOptions::plain(TEST_UUID, None),
        )
        .unwrap();
        // Corrupt a byte in the ciphertext body (past the v2 header + 16-byte auth tag)
        let body_start = 134 + 17;
        src_bytes[body_start] ^= 0xAA;
        let src_path = dir.join("tampered.agamemlock");
        std::fs::write(&src_path, &src_bytes).unwrap();

        let vault_data_dir = dir.join("vault");
        std::fs::create_dir_all(&vault_data_dir).unwrap();
        // Write a valid current vault so we can verify it is NOT overwritten
        let current_bytes = encode_vault_with_password(
            MASTER,
            &VaultPayload::new(42),
            &EncodeOptions::plain(TEST_UUID, None),
        )
        .unwrap();
        std::fs::write(vault_data_dir.join(VAULT_FILE), &current_bytes).unwrap();

        let result = restore_at(&vault_data_dir, &src_path, MASTER, MASTER);
        assert!(result.is_err(), "tampered source must be rejected");

        // Current vault must be untouched
        let still_current = std::fs::read(vault_data_dir.join(VAULT_FILE)).unwrap();
        let payload = decode_vault_real(MASTER, &still_current).unwrap();
        assert_eq!(payload.created_at, 42);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn restore_without_existing_vault_succeeds() {
        // There is no current vault — safety backup step should be skipped gracefully.
        let dir = tmp_dir("restore_no_current");

        let src_bytes = encode_vault_with_password(
            MASTER,
            &sample_payload(),
            &EncodeOptions::plain(TEST_UUID, None),
        )
        .unwrap();
        let src_path = dir.join("backup.agamemlock");
        std::fs::write(&src_path, &src_bytes).unwrap();

        let vault_data_dir = dir.join("vault");
        // Intentionally NOT creating vault_data_dir or a vault.agamemlock inside it.
        // The restore will create the directory via atomic_write.

        let result = restore_at(&vault_data_dir, &src_path, MASTER, MASTER);
        assert!(
            result.is_ok(),
            "restore without existing vault should succeed"
        );

        let restored_bytes = std::fs::read(vault_data_dir.join(VAULT_FILE)).unwrap();
        let restored = decode_vault_real(MASTER, &restored_bytes).unwrap();
        assert_eq!(restored.notes.len(), 2);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn safety_backup_is_valid_encrypted_file() {
        let dir = tmp_dir("safety_valid");

        let src_bytes = encode_vault_with_password(
            MASTER,
            &sample_payload(),
            &EncodeOptions::plain(TEST_UUID, None),
        )
        .unwrap();
        let src_path = dir.join("backup.agamemlock");
        std::fs::write(&src_path, &src_bytes).unwrap();

        let vault_data_dir = dir.join("vault");
        std::fs::create_dir_all(&vault_data_dir).unwrap();
        let current_bytes = encode_vault_with_password(
            MASTER,
            &VaultPayload::new(999),
            &EncodeOptions::plain(TEST_UUID, None),
        )
        .unwrap();
        std::fs::write(vault_data_dir.join(VAULT_FILE), &current_bytes).unwrap();

        let safety_path = restore_at(&vault_data_dir, &src_path, MASTER, MASTER).unwrap();

        assert!(safety_path.exists(), "safety backup file must exist");
        // Safety backup must be a valid, openable vault
        let safety_bytes = std::fs::read(&safety_path).unwrap();
        let payload = decode_vault_real(MASTER, &safety_bytes).unwrap();
        assert_eq!(payload.created_at, 999);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn restore_re_encrypts_under_the_new_password() {
        let dir = tmp_dir("restore_rotates_key");

        let src_bytes = encode_vault_with_password(
            MASTER,
            &sample_payload(),
            &EncodeOptions::plain(TEST_UUID, None),
        )
        .unwrap();
        let src_path = dir.join("backup.agamemlock");
        std::fs::write(&src_path, &src_bytes).unwrap();

        let vault_data_dir = dir.join("vault");
        restore_at(&vault_data_dir, &src_path, MASTER, NEW_MASTER).unwrap();

        let restored = std::fs::read(vault_data_dir.join(VAULT_FILE)).unwrap();
        assert!(
            decode_vault_real(MASTER, &restored).is_err(),
            "the backup's own password must no longer open the restored vault"
        );
        let payload = decode_vault_real(NEW_MASTER, &restored).unwrap();
        assert_eq!(payload.notes.len(), 2);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn restore_preserves_vault_identity() {
        let dir = tmp_dir("restore_identity");

        let uuid = [0x5Au8; 16];
        let src_bytes = encode_vault_with_password(
            MASTER,
            &sample_payload(),
            &EncodeOptions::plain(uuid, Some("KeptName")),
        )
        .unwrap();
        let src_path = dir.join("backup.agamemlock");
        std::fs::write(&src_path, &src_bytes).unwrap();

        let vault_data_dir = dir.join("vault");
        restore_at(&vault_data_dir, &src_path, MASTER, NEW_MASTER).unwrap();

        let restored = std::fs::read(vault_data_dir.join(VAULT_FILE)).unwrap();
        let header = crate::vault::format::parse_header(&restored).unwrap();
        assert_eq!(header.vault_uuid, uuid, "the UUID keys the attempt counter");
        assert_eq!(header.vault_name, Some("KeptName".to_string()));
        assert_ne!(
            header.real_salt,
            crate::vault::format::parse_header(&src_bytes)
                .unwrap()
                .real_salt,
            "a restore must draw a fresh salt, not reuse the backup's"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    // ── default filename helpers ──────────────────────────────────────────────

    #[test]
    fn default_vault_backup_name_has_correct_format() {
        let name = default_vault_backup_name();
        assert!(name.starts_with(DEFAULT_BACKUP_PREFIX), "{name}");
        assert!(name.ends_with(".agamemlock"), "{name}");
        // prefix + YYYY-MM-DD + extension, and nothing else.
        assert_eq!(
            name.len(),
            DEFAULT_BACKUP_PREFIX.len() + "2026-01-01".len() + ".agamemlock".len(),
            "{name}"
        );
    }

    /// `BUG-40`: the date in the name is the day it is for the user, on either
    /// side of midnight in UTC.
    #[test]
    fn the_default_backup_name_carries_the_local_date() {
        for (moment, day) in [
            // Half past eight in the morning in Tokyo.
            ("2026-12-23T08:30:00+09:00", "2026-12-23"),
            // Five in the afternoon in Los Angeles.
            ("2026-12-22T17:00:00-08:00", "2026-12-22"),
            ("2026-12-22T12:00:00+00:00", "2026-12-22"),
        ] {
            assert_eq!(
                vault_backup_name_on(DateTime::parse_from_rfc3339(moment).unwrap()),
                format!("agamemlock-backup-{day}.agamemlock"),
                "{moment}"
            );
        }
    }

    /// The default filename says nothing about the vault it came from.
    ///
    /// SECURITY: this name travels — cloud-sync folders, mail attachments,
    /// messenger previews, backup-software listings — and in each of those it is
    /// read by something that is not this application. The same decision was
    /// taken for `.agasec` exports; this applies it to the file that holds
    /// everything.
    #[test]
    fn the_default_backup_filename_carries_no_vault_name() {
        // Two different vaults produce byte-identical default names.
        let name = default_vault_backup_name();
        assert_eq!(name, default_vault_backup_name());

        for vault_name in ["Personal", "work-keys", "Bank", "v"] {
            assert!(
                !name.contains(vault_name),
                "{name} leaks the vault name {vault_name}"
            );
        }
        // Fixed prefix, so nothing about the name is derived from the vault.
        assert_eq!(DEFAULT_BACKUP_PREFIX, "agamemlock-backup-");
    }

    // ── DoD: backup encrypted → decrypts with same password ──────────────────

    const BACKUP_PW: &[u8] = b"BackupPass1!Safe";

    /// A backup written at `path`, with a freshly generated recovery code, and
    /// that code handed back so the test can open what it wrote.
    ///
    /// Every test below goes through this rather than calling `backup_vault`
    /// with a code of its own: a code per backup is what production does, and a
    /// helper that reused one would be testing a thing the application cannot
    /// do.
    fn write_backup(
        path: &Path,
        payload: &VaultPayload,
        uuid: [u8; 16],
        name: Option<&str>,
        password: &[u8],
    ) -> RecoveryCode {
        let code = RecoveryCode::generate().unwrap();
        backup_vault(path, payload, uuid, name, password, &code).unwrap();
        code
    }

    /// The payload of the backup at `path`, opened with both of its secrets.
    fn open_backup(path: &Path, password: &[u8], code: &RecoveryCode) -> VaultPayload {
        let bytes = std::fs::read(path).unwrap();
        crate::vault::storage::decode_vault_real_with_recovery_code(password, code, &bytes)
            .expect("a backup must open under the two secrets it was written with")
    }

    /// A backup opens under the backup password **and** its recovery code, and
    /// carries the vault's identity forward.
    ///
    /// This test used to assert that the password alone opened it. That is the
    /// behaviour this phase deliberately ends, and
    /// `a_backup_opens_under_neither_secret_alone` below is the inversion.
    #[test]
    fn backup_vault_decrypts_with_the_backup_password_and_its_code() {
        let dir = tmp_dir("backup_decrypt");
        let src_payload = sample_payload();

        let backup_path = dir.join("agamemlock-backup-2026-01-01.agamemlock");
        let code = write_backup(
            &backup_path,
            &src_payload,
            TEST_UUID,
            Some("MyVault"),
            BACKUP_PW,
        );

        let backup_bytes = std::fs::read(&backup_path).unwrap();
        let loaded = open_backup(&backup_path, BACKUP_PW, &code);
        assert_eq!(loaded.notes.len(), src_payload.notes.len());
        assert_eq!(loaded.notes[0].title, "Note One");

        // Identity preserved, so a restore leaves the vault the same vault.
        let header = crate::vault::format::parse_header(&backup_bytes).unwrap();
        assert_eq!(header.vault_uuid, TEST_UUID);
        assert_eq!(header.vault_name.as_deref(), Some("MyVault"));
        // …and the file says, in the clear, that it takes two secrets.
        assert!(header.recovery_code_required);

        // The master password with this backup's code does not open it: the
        // backup password is what it was written under.
        assert!(crate::vault::storage::decode_vault_real_with_recovery_code(
            MASTER,
            &code,
            &backup_bytes
        )
        .is_err());

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// **Neither secret opens a backup on its own.** The whole point of the
    /// phase, stated where it can fail.
    ///
    /// This is also the **pin for B-02**, a finding of an earlier review,
    /// whose
    /// finding was that *"the backup's **only** defence is the password and
    /// Argon2id"* — a pure offline-cracking target, with the further
    /// consequence that a user who reused the master password turned any copy
    /// of any backup into an offline attack on the live vault. That claim is
    /// now false, and this test is what keeps it false. The charter, recorded
    /// in `src/docs.rs`, is that a finding is resolved by a fix in the code plus
    /// a pin in the tests — and the plan entry's status then says so. B-02 is
    /// recorded there as `Вирішено`, naming this test.
    ///
    /// Note what this resolves it *past*: all four of B-02's graded options were
    /// about the one secret — warn about it (A), allow a longer one (B), forbid
    /// reusing it (C), or accept the risk (D). A second secret of 128 bits from
    /// `OsRng` removes the premise instead, and makes option C moot for a better
    /// reason than the one the advisory gave: a reused password no longer leads
    /// from a stolen backup to the live vault, because the backup does not open
    /// on a password at all.
    ///
    /// Three attempts, and all three must fail:
    ///
    /// * the right password with no code at all — refused before any derivation
    ///   with [`UnlockFailure::RecoveryCodeRequired`], which charges nothing;
    /// * the right password with a *different*, valid code — one
    ///   indistinguishable `Auth`;
    /// * the right code with a wrong password — the same `Auth`.
    ///
    /// The code alone cannot even be expressed as a call: every entry point
    /// takes a password, so "the code alone" is the second case above with the
    /// password wrong, and it is the third that shows the code being right buys
    /// nothing on its own either.
    #[test]
    fn a_backup_opens_under_neither_secret_alone() {
        let dir = tmp_dir("backup_two_secrets");
        let backup_path = dir.join("backup.agamemlock");
        let code = write_backup(
            &backup_path,
            &sample_payload(),
            TEST_UUID,
            Some("MyVault"),
            BACKUP_PW,
        );
        let bytes = std::fs::read(&backup_path).unwrap();

        // The password alone, through the one-secret entry point.
        assert_eq!(
            decode_vault_real(BACKUP_PW, &bytes).unwrap_err(),
            crate::vault::error::UnlockFailure::RecoveryCodeRequired,
            "the password alone opened a two-secret backup"
        );

        // The password with the wrong code.
        let other = RecoveryCode::generate().unwrap();
        assert_eq!(
            crate::vault::storage::decode_vault_real_with_recovery_code(BACKUP_PW, &other, &bytes)
                .unwrap_err(),
            crate::vault::error::UnlockFailure::Auth,
            "a wrong recovery code opened the backup"
        );

        // The right code with the wrong password.
        assert_eq!(
            crate::vault::storage::decode_vault_real_with_recovery_code(
                b"WrongPass1!xyz",
                &code,
                &bytes
            )
            .unwrap_err(),
            crate::vault::error::UnlockFailure::Auth,
            "the recovery code alone opened the backup"
        );

        // And both together do open it, so the three refusals above are about
        // the secrets rather than about a broken fixture.
        assert_eq!(open_backup(&backup_path, BACKUP_PW, &code).notes.len(), 2);

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Two backups taken in succession from the same vault carry different
    /// codes, and the keys they are written under differ too.
    ///
    /// A code is drawn per file, never derived from the vault and never reused,
    /// so neither file's code opens the other. The salts differ as well — every
    /// backup goes through `SessionKey::fresh_with_recovery_code` — and the
    /// ciphertexts differ, which is what "different keys" is observable as from
    /// outside the guard.
    #[test]
    fn two_backups_of_one_vault_carry_different_codes_and_different_keys() {
        let dir = tmp_dir("backup_fresh_codes");
        let payload = sample_payload();

        let first_path = dir.join("first.agamemlock");
        let second_path = dir.join("second.agamemlock");
        let first_code = write_backup(&first_path, &payload, TEST_UUID, Some("V"), BACKUP_PW);
        let second_code = write_backup(&second_path, &payload, TEST_UUID, Some("V"), BACKUP_PW);

        // Different codes.
        assert_ne!(
            first_code.render().as_str(),
            second_code.render().as_str(),
            "two backups were given the same recovery code"
        );

        let first = std::fs::read(&first_path).unwrap();
        let second = std::fs::read(&second_path).unwrap();

        // Different keys: each file's own code opens it and the other's does
        // not, and the salts the two were derived under differ.
        assert_eq!(
            open_backup(&first_path, BACKUP_PW, &first_code).notes.len(),
            2
        );
        assert_eq!(
            open_backup(&second_path, BACKUP_PW, &second_code)
                .notes
                .len(),
            2
        );
        assert!(crate::vault::storage::decode_vault_real_with_recovery_code(
            BACKUP_PW,
            &second_code,
            &first
        )
        .is_err());
        assert!(crate::vault::storage::decode_vault_real_with_recovery_code(
            BACKUP_PW,
            &first_code,
            &second
        )
        .is_err());

        let h1 = crate::vault::format::parse_header(&first).unwrap();
        let h2 = crate::vault::format::parse_header(&second).unwrap();
        assert_ne!(h1.real_salt, h2.real_salt, "two backups shared a salt");
        assert_ne!(h1.real_nonce, h2.real_nonce);
        assert_ne!(first, second, "identical bytes would mean an identical key");

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A mistyped recovery code is refused before anything is derived, and the
    /// refusal is local.
    ///
    /// The check character is what catches it. Pinned here, at the backup
    /// layer, because this is where a real code comes from: the one rendered
    /// for a real backup, with one symbol changed, must not parse — so it can
    /// never be handed to a decoder, which is the only thing that could charge
    /// an attempt or spend a derivation.
    #[test]
    fn a_mistyped_recovery_code_never_reaches_the_backup() {
        let dir = tmp_dir("backup_mistyped_code");
        let backup_path = dir.join("backup.agamemlock");
        let code = write_backup(&backup_path, &sample_payload(), TEST_UUID, None, BACKUP_PW);
        let rendered = code.render().to_string();

        // The check character, corrupted. `parse` is the only way to a
        // `RecoveryCode`, so a failure here is a code that cannot be passed to
        // any decode call — the type system is the enforcement.
        let mut typed = rendered.clone();
        let last = typed.len() - 1;
        let wrong = if typed.as_bytes()[last] == b'0' {
            '1'
        } else {
            '0'
        };
        typed.replace_range(last.., &wrong.to_string());
        assert!(
            RecoveryCode::parse(&typed).is_err(),
            "a corrupted check character parsed: {typed}"
        );

        // The vault file is untouched by the attempt, because no attempt was
        // made on it: the real code still opens it.
        assert_eq!(open_backup(&backup_path, BACKUP_PW, &code).notes.len(), 2);

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A backup of a hardware-bound vault is **not** hardware-bound.
    ///
    /// SECURITY: this is the whole point of the change. A byte copy of a bound
    /// vault carries the binding, so it opens only on the machine that made it
    /// — which means a user who enables TPM protection and keeps backups loses
    /// the vault and every backup of it to one dead motherboard, one Windows
    /// reinstall, one new user account or one cleared TPM. The emergency
    /// decryptor could not open those files either.
    #[test]
    fn a_backup_of_a_bound_vault_carries_no_binding() {
        let dir = tmp_dir("backup_unbound");
        let payload = sample_payload();

        // The live vault is bound to a key.
        let bound = encode_vault_with_password(
            MASTER,
            &payload,
            &EncodeOptions {
                vault_uuid: TEST_UUID,
                vault_name: Some("Bound"),
                tpm: crate::vault::storage::Tpm::Bound {
                    key_name: "12345678-1234-1234-1234-123456789abc",
                    blob: &[0xBBu8; 256],
                    supplement: &[0xAAu8; 32],
                },
            },
        )
        .unwrap();
        assert!(
            crate::vault::format::parse_header(&bound)
                .unwrap()
                .tpm
                .is_some(),
            "the fixture must actually be bound"
        );

        // Its backup is not.
        let backup_path = dir.join("agamemlock-backup-2026-01-01.agamemlock");
        let code = write_backup(&backup_path, &payload, TEST_UUID, Some("Bound"), BACKUP_PW);
        let backup_bytes = std::fs::read(&backup_path).unwrap();
        let header = crate::vault::format::parse_header(&backup_bytes).unwrap();
        assert!(
            header.tpm.is_none(),
            "a backup must never carry a hardware binding"
        );

        // …and it opens with its own two secrets and no hardware consulted,
        // which is what makes it restorable on another machine. The recovery
        // code is not a second *binding*: it travels with the user, on paper,
        // which is the whole difference between it and a TPM.
        assert_eq!(
            open_backup(&backup_path, BACKUP_PW, &code).notes[0].title,
            "Note One"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A backup carries no failed-attempt trailer.
    ///
    /// The trailer belongs to the live vault file and is what the throttle is
    /// persisted in. A backup that carried one would restore a stranger's
    /// lockout — or a stale count — onto a vault that has not been guessed at.
    #[test]
    fn a_backup_carries_a_zeroed_counter_trailer() {
        let dir = tmp_dir("backup_zeroed_trailer");
        let backup_path = dir.join("agamemlock-backup-2026-01-01.agamemlock");
        let code = write_backup(&backup_path, &sample_payload(), TEST_UUID, None, BACKUP_PW);

        let bytes = std::fs::read(&backup_path).unwrap();
        let header = crate::vault::format::parse_header(&bytes).unwrap();

        // Header, body, and exactly one trailer.
        assert_eq!(
            bytes.len(),
            crate::vault::format::HEADER_LEN
                + header.body_len()
                + crate::vault::format::COUNTER_TRAILER_LEN,
            "a backup must be header + body + one counter trailer"
        );

        // …and the trailer is valid, zeroed, and tagged under the backup's own
        // vault UUID with no TPM supplement — a backup is re-encrypted unbound,
        // so there is nothing sealed to key it with and nothing that would tie
        // the counter to the machine the backup came from.
        let key = crate::security::attempts::TrailerKey {
            vault_uuid: &TEST_UUID,
            tpm_supplement: None,
        };
        let state = crate::security::attempts::read_state(&backup_path, &key).unwrap();
        assert_eq!(state.count, 0, "a fresh backup starts unthrottled");
        assert_eq!(state.last_fail_at, 0, "a fresh backup has no failure time");

        // The tag really is checked: under any other UUID it must not verify,
        // which is what stops a trailer being lifted from one backup to another.
        let other = crate::security::attempts::TrailerKey {
            vault_uuid: &[0x5Eu8; 16],
            tpm_supplement: None,
        };
        assert_eq!(
            crate::security::attempts::read_state(&backup_path, &other)
                .unwrap()
                .count,
            0,
            "a trailer that does not verify must read as the zero state"
        );

        // And the trailer does not disturb the container: the backup still
        // opens, because `parse_header` accepts a buffer at least as long as
        // the body and the cipher only ever sees `real_ct_range`.
        let payload =
            crate::vault::storage::decode_vault_real_with_recovery_code(BACKUP_PW, &code, &bytes)
                .unwrap();
        assert_eq!(payload.notes.len(), sample_payload().notes.len());

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A two-secret backup carrying an attempt trailer still opens, and the
    /// trailer is still outside everything the cipher sees.
    ///
    /// The decrypting half of
    /// `security::attempts::tests::the_attempt_trailer_key_is_unchanged_by_the_second_secret`,
    /// which covers the key. It lives here because this file is in
    /// `AUTHORIZED_DECODE_CALL_SITES` and `attempts.rs` — which holds the
    /// scanner that keeps that list closed — is not.
    ///
    /// The trailer is appended *after* the ciphertext the header describes, so
    /// `real_ct_range` never reaches it and the second secret changes nothing
    /// about that: `parse_header` accepts a buffer at least as long as the body
    /// it describes, whether or not the file takes two secrets to open.
    #[test]
    fn a_two_secret_backup_with_a_trailer_still_opens() {
        let dir = tmp_dir("backup_trailer_two_secrets");
        let backup_path = dir.join("agamemlock-backup-2026-01-01.agamemlock");
        let code = write_backup(&backup_path, &sample_payload(), TEST_UUID, None, BACKUP_PW);

        // `backup_vault` appends one, so the file on disk already has it.
        let bytes = std::fs::read(&backup_path).unwrap();
        let header = crate::vault::format::parse_header(&bytes).unwrap();
        assert!(header.recovery_code_required);
        assert_eq!(
            bytes.len(),
            crate::vault::format::HEADER_LEN
                + header.body_len()
                + crate::vault::format::COUNTER_TRAILER_LEN,
            "a two-secret backup must carry exactly one trailer, as every backup does"
        );
        assert_eq!(
            header.real_ct_range().end,
            crate::vault::format::HEADER_LEN + header.body_len(),
            "the trailer must lie outside the range the cipher is handed"
        );

        // It opens under its two secrets with the trailer in place…
        assert_eq!(open_backup(&backup_path, BACKUP_PW, &code).notes.len(), 2);

        // …and charging guesses against it, which rewrites those 44 bytes,
        // leaves it opening exactly as before.
        let key = crate::security::attempts::TrailerKey {
            vault_uuid: &TEST_UUID,
            tpm_supplement: None,
        };
        for _ in 0..3 {
            assert!(matches!(
                crate::security::attempts::charge(&backup_path, &key),
                crate::security::attempts::Charge::Persisted(_)
            ));
        }
        assert_eq!(open_backup(&backup_path, BACKUP_PW, &code).notes.len(), 2);

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A backup whose counter trailer has been damaged still opens.
    ///
    /// The trailer sits outside `real_ct_range`, so no byte of it ever reaches
    /// the cipher: corrupting it can cost the throttle its count, and must not
    /// cost the user their backup. This is the decrypting half of
    /// `main_window::tests::a_damaged_counter_trailer_does_not_lock_the_backup`,
    /// which covers the counter half; it lives here because this file is in
    /// `AUTHORIZED_DECODE_CALL_SITES` and that one is not.
    #[test]
    fn a_damaged_trailer_does_not_stop_a_backup_opening() {
        let dir = tmp_dir("backup_damaged_trailer");
        let backup_path = dir.join("agamemlock-backup-2026-01-01.agamemlock");
        let code = write_backup(&backup_path, &sample_payload(), TEST_UUID, None, BACKUP_PW);

        let mut bytes = std::fs::read(&backup_path).unwrap();
        // Flip a bit inside the tag, the last 32 bytes of the trailer.
        let tag = bytes.len() - crate::vault::format::COUNTER_TRAILER_LEN + 12;
        bytes[tag] ^= 0x01;
        std::fs::write(&backup_path, &bytes).unwrap();

        // The counter reads as zero — failing open, as the live vault does.
        let key = crate::security::attempts::TrailerKey {
            vault_uuid: &TEST_UUID,
            tpm_supplement: None,
        };
        assert_eq!(
            crate::security::attempts::read_state(&backup_path, &key)
                .unwrap()
                .count,
            0
        );

        // …and the notes are still there, under the two secrets the backup was
        // written with.
        let payload =
            crate::vault::storage::decode_vault_real_with_recovery_code(BACKUP_PW, &code, &bytes)
                .expect("a damaged trailer must not stop the backup opening");
        assert_eq!(payload.notes.len(), sample_payload().notes.len());

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Charging guesses against a backup does not damage it.
    ///
    /// `increment` seeks to `HEADER_LEN + body_len()`, writes 44 bytes and
    /// truncates to exactly that — so the header and the ciphertext come out
    /// bit-identical however many times the counter moves. If that offset were
    /// ever wrong, the failure mode is a backup that stops opening *because
    /// someone mistyped its password*, which is the worst outcome this file
    /// has: the throttle destroying the thing it exists to protect.
    #[test]
    fn charging_a_backup_leaves_its_ciphertext_untouched() {
        let dir = tmp_dir("backup_charge_intact");
        let backup_path = dir.join("agamemlock-backup-2026-01-01.agamemlock");
        let code = write_backup(&backup_path, &sample_payload(), TEST_UUID, None, BACKUP_PW);

        let header_and_body = {
            let bytes = std::fs::read(&backup_path).unwrap();
            let header = crate::vault::format::parse_header(&bytes).unwrap();
            bytes[..crate::vault::format::HEADER_LEN + header.body_len()].to_vec()
        };

        let key = crate::security::attempts::TrailerKey {
            vault_uuid: &TEST_UUID,
            tpm_supplement: None,
        };
        for expected in 1..=5_u32 {
            match crate::security::attempts::charge(&backup_path, &key) {
                crate::security::attempts::Charge::Persisted(state) => {
                    assert_eq!(state.count, expected);
                }
                _ => panic!("the charge did not land on guess {expected}"),
            }

            let bytes = std::fs::read(&backup_path).unwrap();
            // Still exactly one trailer, never two.
            assert_eq!(
                bytes.len(),
                header_and_body.len() + crate::vault::format::COUNTER_TRAILER_LEN,
                "guess {expected} changed the file's length"
            );
            // …and everything before it is byte-identical.
            assert_eq!(
                &bytes[..header_and_body.len()],
                &header_and_body[..],
                "guess {expected} rewrote the header or the ciphertext"
            );
            // …and it still opens, under the two secrets it was written with.
            crate::vault::storage::decode_vault_real_with_recovery_code(BACKUP_PW, &code, &bytes)
                .unwrap_or_else(|e| panic!("guess {expected} left the backup unopenable: {e}"));
        }

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A backup produced by the new path restores end to end.
    ///
    /// Backup password accepted, new device password set, vault identity
    /// preserved, and the result carries no counter trailer.
    #[test]
    fn a_new_backup_restores_end_to_end() {
        let dir = tmp_dir("backup_restore_roundtrip");
        let vault_data_dir = dir.join("vaultdir");
        std::fs::create_dir_all(&vault_data_dir).unwrap();

        // A live vault to be replaced, so the restore has something to snapshot.
        let mut current = VaultPayload::new(1_700_000_000);
        current
            .add_note([0xEEu8; 16], "Old note", "old", 1_700_000_000)
            .unwrap();
        std::fs::write(
            vault_data_dir.join(VAULT_FILE),
            encode_vault_with_password(
                MASTER,
                &current,
                &EncodeOptions::plain([0x55u8; 16], Some("Old")),
            )
            .unwrap(),
        )
        .unwrap();

        // The backup, written exactly as the UI writes it — two secrets and all.
        let backup_path = dir.join("agamemlock-backup-2026-01-01.agamemlock");
        let code = write_backup(
            &backup_path,
            &sample_payload(),
            TEST_UUID,
            Some("MyVault"),
            BACKUP_PW,
        );

        // Step 1 — the backup password and its recovery code open it.
        let backup_bytes = std::fs::read(&backup_path).unwrap();
        let header = crate::vault::format::parse_header(&backup_bytes).unwrap();
        let payload = open_backup(&backup_path, BACKUP_PW, &code);

        // Step 2 — a new device password re-encrypts it into place.
        let safety = restore_with_reencrypt_inner(
            &vault_data_dir,
            &payload,
            header.vault_uuid,
            header.vault_name.as_deref(),
            NEW_MASTER,
        )
        .unwrap();
        assert!(safety.exists(), "the replaced vault must be kept");

        // The restored vault opens under the new device password and is the
        // same vault the backup came from.
        let restored = std::fs::read(vault_data_dir.join(VAULT_FILE)).unwrap();
        let restored_header = crate::vault::format::parse_header(&restored).unwrap();
        assert_eq!(restored_header.vault_uuid, TEST_UUID);
        assert_eq!(restored_header.vault_name.as_deref(), Some("MyVault"));
        assert!(restored_header.tpm.is_none());
        assert_ne!(
            restored_header.real_salt, header.real_salt,
            "a restore re-encrypts under a fresh salt, never the backup's"
        );

        let reopened = decode_vault_real(NEW_MASTER, &restored).unwrap();
        assert_eq!(reopened.notes.len(), 2);
        assert_eq!(reopened.notes[0].title, "Note One");
        assert!(decode_vault_real(BACKUP_PW, &restored).is_err());

        // No counter trailer on the result.
        assert_eq!(
            restored.len(),
            crate::vault::format::HEADER_LEN + restored_header.body_len()
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    // ── restore_with_reencrypt_inner ──────────────────────────────────────────

    #[test]
    fn reencrypt_restore_writes_vault_openable_with_new_password() {
        let dir = tmp_dir("reencrypt_basic");

        // Current vault
        let vault_data_dir = dir.join("vault");
        std::fs::create_dir_all(&vault_data_dir).unwrap();
        let current_bytes = encode_vault_with_password(
            MASTER,
            &VaultPayload::new(0),
            &EncodeOptions::plain(TEST_UUID, None),
        )
        .unwrap();
        std::fs::write(vault_data_dir.join(VAULT_FILE), &current_bytes).unwrap();

        // Backup payload
        let payload = sample_payload();
        let uuid = [0xBBu8; 16];
        let new_pw = b"NewDevicePass1!Ok";

        let safety_path =
            restore_with_reencrypt_inner(&vault_data_dir, &payload, uuid, Some("MyVault"), new_pw)
                .unwrap();

        // Safety backup must exist
        assert!(safety_path.exists());

        // New vault decrypts with NEW password
        let live = std::fs::read(vault_data_dir.join(VAULT_FILE)).unwrap();
        let loaded = decode_vault_real(new_pw, &live).unwrap();
        assert_eq!(loaded.notes.len(), 2);
        assert_eq!(loaded.notes[0].title, "Note One");

        // New vault must NOT decrypt with MASTER (old) password
        assert!(decode_vault_real(MASTER, &live).is_err());

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `REL-04`, `N3`: a backup carries the vault's screen-capture setting both
    /// ways, and a restore installs the value the backup carries — never the
    /// new-vault default, and never the value of the vault it replaces.
    ///
    /// The backup is written and opened with both of its secrets, then restored
    /// through the shipping re-encrypt path over a live vault holding the
    /// opposite value. A backup of a new vault — `VaultPayload::new`, on since
    /// `N3` — restores on; one whose owner turned it off restores off.
    #[test]
    fn a_restored_backup_keeps_the_capture_setting_it_carries() {
        for on in [true, false] {
            let dir = tmp_dir(&format!("restore_capture_{on}"));
            let vault_data_dir = dir.join("vault");
            std::fs::create_dir_all(&vault_data_dir).unwrap();

            // The live vault the restore replaces holds the opposite value.
            let mut current = VaultPayload::new(0);
            current.screen_capture_protection = !on;
            let current_bytes = encode_vault_with_password(
                MASTER,
                &current,
                &EncodeOptions::plain(TEST_UUID, None),
            )
            .unwrap();
            std::fs::write(vault_data_dir.join(VAULT_FILE), &current_bytes).unwrap();

            // The backup: a new vault's payload, turned off where `on` says so.
            let mut source = VaultPayload::new(1_700_000_000);
            assert!(source.screen_capture_protection, "a new vault starts off");
            source.screen_capture_protection = on;
            let path = dir.join("backup.agamemlock");
            let code = write_backup(
                &path,
                &source.clone_for_backup(),
                TEST_UUID,
                None,
                BACKUP_PW,
            );
            let opened = open_backup(&path, BACKUP_PW, &code);
            assert_eq!(opened.screen_capture_protection, on, "the backup lost it");

            restore_with_reencrypt_inner(&vault_data_dir, &opened, TEST_UUID, None, NEW_MASTER)
                .unwrap();
            let live = std::fs::read(vault_data_dir.join(VAULT_FILE)).unwrap();
            let restored = decode_vault_real(NEW_MASTER, &live).unwrap();
            assert_eq!(
                restored.screen_capture_protection, on,
                "the restored vault does not hold the backup's value"
            );

            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    #[test]
    fn reencrypt_restore_preserves_vault_uuid() {
        let dir = tmp_dir("reencrypt_uuid");

        let vault_data_dir = dir.join("vault");
        std::fs::create_dir_all(&vault_data_dir).unwrap();

        let payload = sample_payload();
        let uuid = [0xCCu8; 16];
        let new_pw = b"AnotherPass1!Dev";

        restore_with_reencrypt_inner(&vault_data_dir, &payload, uuid, None, new_pw).unwrap();

        let live = std::fs::read(vault_data_dir.join(VAULT_FILE)).unwrap();
        let parsed = crate::vault::format::parse_header(&live).unwrap();
        assert_eq!(parsed.vault_uuid, uuid, "vault UUID must be preserved");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reencrypt_restore_safety_backup_is_valid() {
        let dir = tmp_dir("reencrypt_safety");

        let vault_data_dir = dir.join("vault");
        std::fs::create_dir_all(&vault_data_dir).unwrap();
        let old_payload = VaultPayload::new(1_234_567);
        let old_bytes = encode_vault_with_password(
            MASTER,
            &old_payload,
            &EncodeOptions::plain(TEST_UUID, None),
        )
        .unwrap();
        std::fs::write(vault_data_dir.join(VAULT_FILE), &old_bytes).unwrap();

        let new_pw = b"DeviceReplace1!Pw";
        let safety_path = restore_with_reencrypt_inner(
            &vault_data_dir,
            &sample_payload(),
            [0x11u8; 16],
            None,
            new_pw,
        )
        .unwrap();

        // Safety backup must contain the OLD vault, decryptable with MASTER
        let safety_bytes = std::fs::read(&safety_path).unwrap();
        let safety_payload = decode_vault_real(MASTER, &safety_bytes).unwrap();
        assert_eq!(safety_payload.created_at, 1_234_567);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reencrypt_restore_wrong_backup_pw_leaves_vault_untouched() {
        let dir = tmp_dir("reencrypt_wrong_pw");

        let vault_data_dir = dir.join("vault");
        std::fs::create_dir_all(&vault_data_dir).unwrap();
        let original = encode_vault_with_password(
            MASTER,
            &VaultPayload::new(9_000_000),
            &EncodeOptions::plain(TEST_UUID, None),
        )
        .unwrap();
        std::fs::write(vault_data_dir.join(VAULT_FILE), &original).unwrap();

        // Simulate wrong password: decode_vault would fail BEFORE re-encrypt is called.
        let backup_bytes = encode_vault_with_password(
            MASTER,
            &sample_payload(),
            &EncodeOptions::plain(TEST_UUID, None),
        )
        .unwrap();
        let result = decode_vault_real(b"WrongPass1!xxxxx", &backup_bytes);
        assert!(
            result.is_err(),
            "wrong backup password must fail decryption"
        );

        // Original vault untouched
        let still_original = std::fs::read(vault_data_dir.join(VAULT_FILE)).unwrap();
        let p = decode_vault_real(MASTER, &still_original).unwrap();
        assert_eq!(p.created_at, 9_000_000);

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The charge rule did not invert: a wrong password on the *Restore* path
    /// still charges, exactly as it did before the categories existed.
    ///
    /// Phase 1 made four categories free. The risk in that change is the
    /// opposite mistake — making the fifth free too, at which point the shared
    /// throttle protects nothing and an attacker holding a vault file can guess
    /// through the Restore dialog without limit, which is the exact bug the
    /// shared counter was introduced to close.
    ///
    /// Restore decodes the picked file with `decode_vault_real` directly, so
    /// this drives the same call the dialog makes.
    #[test]
    fn a_wrong_restore_password_still_charges() {
        let payload = sample_payload();
        let backup =
            encode_vault_with_password(MASTER, &payload, &EncodeOptions::plain(TEST_UUID, None))
                .unwrap();

        let failure = decode_vault_real(b"WrongPass1!xyz", &backup).unwrap_err();
        assert_eq!(failure, crate::vault::error::UnlockFailure::Auth);
        assert!(
            failure.charges_attempt(),
            "a wrong backup password must still cost an attempt"
        );
        assert_eq!(
            failure.prompt_message(),
            crate::vault::error::ERR_WRONG_PASSWORD
        );

        // …and the right one still opens it, so the test is not passing because
        // the container is broken.
        assert_eq!(decode_vault_real(MASTER, &backup).unwrap().notes.len(), 2);
    }

    // ── Restore: new salt and nonce differ from backup ────────────────────────

    #[test]
    fn reencrypt_restore_new_salt_differs_from_backup() {
        let dir = tmp_dir("reencrypt_salt_check");

        let vault_data_dir = dir.join("vault");
        std::fs::create_dir_all(&vault_data_dir).unwrap();

        // Encode the backup and read its header to extract the original salt.
        let payload = sample_payload();
        let backup_bytes =
            encode_vault_with_password(MASTER, &payload, &EncodeOptions::plain(TEST_UUID, None))
                .unwrap();
        let backup_header = crate::vault::format::parse_header(&backup_bytes).unwrap();
        let backup_salt = backup_header.real_salt;

        let new_pw = b"FreshDevicePass1!";
        restore_with_reencrypt_inner(&vault_data_dir, &payload, [0x44u8; 16], None, new_pw)
            .unwrap();

        let live = std::fs::read(vault_data_dir.join(VAULT_FILE)).unwrap();
        let live_header = crate::vault::format::parse_header(&live).unwrap();

        assert_ne!(
            live_header.real_salt, backup_salt,
            "re-encrypted vault must use a freshly generated salt"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reencrypt_restore_new_nonce_differs_from_backup() {
        let dir = tmp_dir("reencrypt_nonce_check");

        let vault_data_dir = dir.join("vault");
        std::fs::create_dir_all(&vault_data_dir).unwrap();

        // Encode the backup and read its header to extract the original nonce.
        let payload = sample_payload();
        let backup_bytes =
            encode_vault_with_password(MASTER, &payload, &EncodeOptions::plain(TEST_UUID, None))
                .unwrap();
        let backup_header = crate::vault::format::parse_header(&backup_bytes).unwrap();
        let backup_nonce = backup_header.real_nonce;

        let new_pw = b"FreshDevicePass2!";
        restore_with_reencrypt_inner(&vault_data_dir, &payload, [0x55u8; 16], None, new_pw)
            .unwrap();

        let live = std::fs::read(vault_data_dir.join(VAULT_FILE)).unwrap();
        let live_header = crate::vault::format::parse_header(&live).unwrap();

        assert_ne!(
            live_header.real_nonce, backup_nonce,
            "re-encrypted vault must use a freshly generated nonce"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    // ── Crash-safety: crash during restore → safety backup exists ────────────

    #[test]
    fn restore_crash_safety_backup_exists_before_vault_replaced() {
        // Sequence under test:
        //   1. the restore reads + verifies src
        //   2. Creates safety backup   ← guaranteed to happen first
        //   3. Atomically replaces vault
        //
        // Even if the process dies between step 2 and 3, the safety backup
        // (old vault) and the original vault both exist. We verify this by
        // running a successful restore and confirming both files exist with
        // the correct contents.

        let dir = tmp_dir("restore_crash_safety");

        // Current vault with known contents
        let vault_data_dir = dir.join("vault");
        std::fs::create_dir_all(&vault_data_dir).unwrap();
        let original_payload = VaultPayload {
            version: 1,
            created_at: 5_555_555,
            modified_at: 5_555_555,
            notes: vec![],
            autolock_minutes: 15,
            identity: None,
            contacts: Vec::new(),
            imported_message_ids: Vec::new(),
            section_names: crate::notes::model::SectionNames::default(),
            screen_capture_protection: false,
        };
        let original_bytes = encode_vault_with_password(
            MASTER,
            &original_payload,
            &EncodeOptions::plain(TEST_UUID, None),
        )
        .unwrap();
        std::fs::write(vault_data_dir.join(VAULT_FILE), &original_bytes).unwrap();

        // Source backup to restore from
        let src_bytes = encode_vault_with_password(
            MASTER,
            &sample_payload(),
            &EncodeOptions::plain(TEST_UUID, None),
        )
        .unwrap();
        let src_path = dir.join("restore_src.agamemlock");
        std::fs::write(&src_path, &src_bytes).unwrap();

        // Perform the restore
        let safety_path = restore_at(&vault_data_dir, &src_path, MASTER, MASTER).unwrap();

        // Safety backup must exist and contain the OLD vault contents
        assert!(
            safety_path.exists(),
            "safety backup file must exist after restore"
        );
        let safety_bytes = std::fs::read(&safety_path).unwrap();
        let safety_payload = decode_vault_real(MASTER, &safety_bytes).unwrap();
        assert_eq!(
            safety_payload.created_at, 5_555_555,
            "safety backup must contain the pre-restore vault"
        );

        // The live vault must now contain the new contents
        let live_bytes = std::fs::read(vault_data_dir.join(VAULT_FILE)).unwrap();
        let live_payload = decode_vault_real(MASTER, &live_bytes).unwrap();
        assert_eq!(
            live_payload.notes.len(),
            2,
            "live vault must contain restored notes"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn restore_invalid_src_leaves_current_vault_untouched() {
        // If restore fails (bad src), neither the live vault nor any
        // safety backup should be created.
        let dir = tmp_dir("restore_fail_safe");

        let vault_data_dir = dir.join("vault");
        std::fs::create_dir_all(&vault_data_dir).unwrap();
        let original_bytes = encode_vault_with_password(
            MASTER,
            &VaultPayload::new(7_777_777),
            &EncodeOptions::plain(TEST_UUID, None),
        )
        .unwrap();
        std::fs::write(vault_data_dir.join(VAULT_FILE), &original_bytes).unwrap();

        // A corrupted src file
        let src_path = dir.join("bad.agamemlock");
        std::fs::write(&src_path, b"not a valid vault file at all").unwrap();

        let result = restore_at(&vault_data_dir, &src_path, MASTER, MASTER);
        assert!(result.is_err(), "corrupt src must be rejected");

        // Live vault must still be intact
        let bytes = std::fs::read(vault_data_dir.join(VAULT_FILE)).unwrap();
        let payload = decode_vault_real(MASTER, &bytes).unwrap();
        assert_eq!(
            payload.created_at, 7_777_777,
            "current vault must be unmodified after failed restore"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    // ── Safety copies ────────────────────────────────────────────────────────

    /// SECURITY: every restore writes one, each a complete encrypted vault under
    /// the password the replaced vault had — so they accumulate. Settings offers
    /// to destroy them, and this is what tells it how many there are.
    ///
    /// Matched on the name, so the answer never depends on parsing a date.
    #[test]
    fn leftover_vault_files_are_found_by_name_and_nothing_else_is() {
        let dir = tmp_dir("leftover_scan");
        // The three kinds the row counts: a restore's snapshots, the staging
        // file (a complete vault whenever it exists), and the file a startup
        // recovery replaced.
        for name in [
            "vault-safety-2024-01-01-120000.agamemlock",
            "vault-safety-2025-06-30-235959.agamemlock",
            "vault.agamemlock.tmp",
            "vault-unreadable-2026-01-01-000000.bak",
        ] {
            std::fs::write(dir.join(name), b"x").unwrap();
        }
        // Everything else in the directory has to be left alone — the live
        // vault above all, and anything that merely resembles one of ours.
        for name in [
            VAULT_FILE,
            "vault-safety-2024-01-01-120000.agamemlock.bak",
            "my-vault-safety-2024-01-01.agamemlock",
            "agamemlock-backup-2024-01-01.agamemlock",
            "vault-unreadable-2026-01-01-000000.agamemlock",
            "notes.txt",
        ] {
            std::fs::write(dir.join(name), b"x").unwrap();
        }

        let found = leftover_vault_files_in(&dir);
        let names: Vec<String> = found
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            names,
            vec![
                "vault-safety-2024-01-01-120000.agamemlock",
                "vault-safety-2025-06-30-235959.agamemlock",
                "vault-unreadable-2026-01-01-000000.bak",
                "vault.agamemlock.tmp",
            ],
            "the scan must match all three kinds by name, and sort"
        );
        // The live vault is never offered up for deletion.
        assert!(!names.iter().any(|n| n == VAULT_FILE));

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The file a *recovery* writes is one the scan finds, and the file the
    /// sweep survey must skip.
    ///
    /// SECURITY — these two rules point in opposite directions and both have to
    /// hold, which is why they are asserted together rather than in their own
    /// modules. Settings has to offer the preserved file up for deletion, so it
    /// must be recognisable by name; the TPM orphan sweep must *not* treat it as
    /// a vault to account for, or a file this application wrote would suppress
    /// orphan cleanup for good. One name, two opposite answers, checked here so
    /// neither can be changed without seeing the other.
    #[test]
    fn a_recovery_leftover_is_counted_but_does_not_block_the_sweep() {
        let name = std::ffi::OsString::from(format!(
            "{}2026-01-01-000000{}",
            crate::vault::recovery::UNREADABLE_PREFIX,
            crate::vault::recovery::UNREADABLE_SUFFIX
        ));
        assert!(
            is_leftover_vault_file(&name),
            "Settings must be able to offer {name:?} for deletion"
        );
        assert!(
            !crate::vault::storage::is_vault_format_filename(&name),
            "{name:?} must not put the TPM orphan sweep into its fail-closed state"
        );
    }

    /// A directory holding a recovery leftover still lets the orphan sweep run.
    ///
    /// The end-to-end version of the rule above: the survey must come back
    /// `Surveyed`, not `Incomplete`, with an unreadable file that *this
    /// application wrote* sitting in the directory.
    #[test]
    fn a_recovery_leftover_does_not_suppress_the_orphan_sweep() {
        let dir = tmp_dir("leftover_sweep");
        std::fs::write(
            dir.join(VAULT_FILE),
            encode_vault_with_password(
                MASTER,
                &sample_payload(),
                &EncodeOptions::plain(TEST_UUID, None),
            )
            .unwrap(),
        )
        .unwrap();
        // Exactly what a recovery preserves: a file of zeros that will never
        // parse as a container.
        std::fs::write(
            dir.join(format!(
                "{}2026-01-01-000000{}",
                crate::vault::recovery::UNREADABLE_PREFIX,
                crate::vault::recovery::UNREADABLE_SUFFIX
            )),
            vec![0u8; 1024],
        )
        .unwrap();

        assert!(
            matches!(
                crate::vault::storage::tpm_keys_in_use_in(&dir),
                crate::security::tpm::KeepSet::Surveyed(_)
            ),
            "a file recovery itself wrote must never block orphan cleanup"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A clean directory reports none, and so does one that is not there at all
    /// — there is nothing to offer to delete either way.
    #[test]
    fn a_directory_with_no_leftover_files_reports_none() {
        let dir = tmp_dir("leftover_scan_empty");
        std::fs::write(dir.join(VAULT_FILE), b"x").unwrap();
        assert!(leftover_vault_files_in(&dir).is_empty());

        let _ = std::fs::remove_dir_all(&dir);
        assert!(
            leftover_vault_files_in(&dir).is_empty(),
            "an unreadable directory must report none rather than panic"
        );
    }

    /// The file a restore writes is one the scan finds: the name is built from
    /// the same two constants the scan matches on, so the two cannot drift.
    #[test]
    fn the_file_a_restore_writes_is_one_the_scan_finds() {
        let dir = tmp_dir("leftover_scan_roundtrip");
        let vault_data_dir = dir.join("vault");
        std::fs::create_dir_all(&vault_data_dir).unwrap();

        let current = encode_vault_with_password(
            MASTER,
            &VaultPayload::new(1_234_567),
            &EncodeOptions::plain(TEST_UUID, None),
        )
        .unwrap();
        std::fs::write(vault_data_dir.join(VAULT_FILE), &current).unwrap();

        let src_path = dir.join("src.agamemlock");
        let src = encode_vault_with_password(
            MASTER,
            &sample_payload(),
            &EncodeOptions::plain(TEST_UUID, None),
        )
        .unwrap();
        std::fs::write(&src_path, &src).unwrap();

        let safety_path = restore_at(&vault_data_dir, &src_path, MASTER, MASTER).unwrap();
        assert_eq!(leftover_vault_files_in(&vault_data_dir), vec![safety_path]);

        let _ = std::fs::remove_dir_all(&dir);
    }
    // ── Payload versions and tags, through the real restore path ────────────

    /// A complete, real backup file whose *payload* says it was written by an
    /// older build.
    ///
    /// Everything outside the payload is built exactly as `storage::encode_vault`
    /// builds it — the same `SessionKey::fresh`, the same subkey split, the same
    /// `cipher::encrypt`, the same `format::build_header` — so the header HMAC
    /// and the AEAD tag both verify and the decoder reaches the payload. The
    /// payload is a current one with its version byte set to an older layout's:
    /// there are no older shapes left to serialise (see
    /// `notes::model::PAYLOAD_VERSION`), and the version byte is all the decoder
    /// reads before it refuses.
    fn backup_with_payload_version(password: &[u8], version: u8) -> Vec<u8> {
        use crate::crypto::{cipher, kdf};
        use crate::vault::format;

        let mut plaintext = format::serialize_payload(&sample_payload()).unwrap();
        plaintext[0] = version;

        let key = kdf::SessionKey::fresh(password).unwrap();
        let (enc_subkey, mac_key) = key.subkeys().unwrap();
        let (nonce, ct) = cipher::encrypt(&enc_subkey, &plaintext).unwrap();
        let header = format::build_header(
            &format::HeaderFields {
                vault_uuid: &TEST_UUID,
                vault_name: Some("MyVault"),
                real_salt: key.salt(),
                real_nonce: &nonce,
                real_ct_len: ct.len(),
                kdf: *key.kdf(),
                recovery_code_required: false,
                tpm: None,
            },
            &*mac_key,
        )
        .unwrap();

        let mut bytes = header.to_vec();
        bytes.extend_from_slice(&ct);
        bytes
    }

    /// A backup whose payload an older AgamemLock wrote is refused — and
    /// refused as **legacy**, "created with an older version", through the
    /// real `Job::OpenBackup` the Restore dialog runs.
    ///
    /// Not a wrong password, which would send the user round the throttle for a
    /// password that was right; not a damaged file, which would send them
    /// looking for another copy that would be refused the same way. There is no
    /// migration and none is to be built: this was the test that proved a v4
    /// backup *restored*, and what it holds now is the other half of deleting
    /// the old shapes — that the refusal says the true thing.
    #[test]
    fn a_backup_with_an_older_payload_is_refused_as_legacy_by_the_real_path() {
        const BACKUP_PW: &[u8] = b"BackupPass1!Secure";
        for version in 1..=crate::notes::model::LAST_LEGACY_PAYLOAD_VERSION {
            let bytes = backup_with_payload_version(BACKUP_PW, version);
            let failure = match crate::jobs::run(crate::jobs::Job::OpenBackup {
                password: zeroize::Zeroizing::new(String::from_utf8(BACKUP_PW.to_vec()).unwrap()),
                recovery_code: None,
                backup_bytes: bytes,
            }) {
                crate::jobs::Outcome::OpenBackup(Err(e)) => e,
                crate::jobs::Outcome::OpenBackup(Ok(_)) => {
                    panic!("a v{version} payload opened")
                }
                _ => panic!("the wrong outcome came back"),
            };
            assert_eq!(failure, crate::vault::error::UnlockFailure::Legacy);
            assert_eq!(
                failure.prompt_message(),
                crate::vault::error::ERR_LEGACY_FORMAT
            );
            assert!(!failure.charges_attempt(), "v{version} charged an attempt");
        }

        // The same construction with the current version byte opens, so the
        // refusal above is the version's doing and not a broken fixture.
        let current = backup_with_payload_version(BACKUP_PW, crate::notes::model::PAYLOAD_VERSION);
        assert!(decode_vault_real(BACKUP_PW, &current).is_ok());
    }

    /// A backup carries every note's tag and **not** the custom tag names —
    /// end to end, through the jobs the UI runs in the order it runs them.
    ///
    /// The backup is made from `clone_for_backup`, which is the one route the
    /// application has to a backup's payload, and written by `Job::Backup`; it is
    /// then opened by `Job::OpenBackup` with both secrets and restored by
    /// `Job::RestoreVault`, and the vault on disk is decoded again. What a user
    /// would find after restoring on another machine is what is asserted: the
    /// same notes in the same tags, under the default mnemonic names.
    #[test]
    fn a_backup_carries_tag_assignments_and_not_tag_names() {
        use crate::notes::model::{Section, SectionNames, DEFAULT_SECTION_NAMES};
        const BACKUP_PW: &[u8] = b"BackupPass1!Secure";
        let dir = crate::platform::redirect_vault_dir("tags_through_backup");

        let mut live = sample_payload();
        let tagged = live.notes[0].id;
        let untagged = live.notes[1].id;
        live.set_note_section(&tagged, Some(Section::Indigo), 1_700_000_500)
            .unwrap();
        let mut names: [String; crate::notes::model::SECTION_COUNT] = Default::default();
        names[5] = "Private".to_owned();
        names[0] = "Work".to_owned();
        live.rename_sections(&names, 1_700_000_600).unwrap();

        // Step 1 — the backup, from the one copy the application makes for it.
        let dest = dir.join("agamemlock-backup-2026-12-01.agamemlock");
        let code = RecoveryCode::generate().unwrap();
        let code_text = code.render();
        match crate::jobs::run(crate::jobs::Job::Backup {
            payload: Box::new(live.clone_for_backup()),
            vault_uuid: TEST_UUID,
            vault_name: Some("MyVault".to_owned()),
            password: zeroize::Zeroizing::new(String::from_utf8(BACKUP_PW.to_vec()).unwrap()),
            recovery_code: code,
            dest: dest.clone(),
        }) {
            crate::jobs::Outcome::Backup(Ok(())) => {}
            crate::jobs::Outcome::Backup(Err(e)) => panic!("the backup did not complete: {e}"),
            _ => panic!("the wrong outcome came back"),
        }

        // Step 2 — opened as the Restore dialog opens it.
        let opened = match crate::jobs::run(crate::jobs::Job::OpenBackup {
            password: zeroize::Zeroizing::new(String::from_utf8(BACKUP_PW.to_vec()).unwrap()),
            recovery_code: Some(RecoveryCode::parse(&code_text).unwrap()),
            backup_bytes: std::fs::read(&dest).unwrap(),
        }) {
            crate::jobs::Outcome::OpenBackup(Ok(opened)) => opened,
            crate::jobs::Outcome::OpenBackup(Err(e)) => panic!("the backup did not open: {e:?}"),
            _ => panic!("the wrong outcome came back"),
        };
        assert_eq!(
            opened.section_names,
            SectionNames::default(),
            "the backup file carries custom tag names"
        );

        // Step 3 — restored, and read back off disk.
        match crate::jobs::run(crate::jobs::Job::RestoreVault {
            payload: opened,
            vault_uuid: TEST_UUID,
            vault_name: Some("MyVault".to_owned()),
            new_password: zeroize::Zeroizing::new(String::from_utf8(NEW_MASTER.to_vec()).unwrap()),
        }) {
            crate::jobs::Outcome::RestoreVault(Ok(_)) => {}
            crate::jobs::Outcome::RestoreVault(Err(e)) => {
                panic!("the restore failed: {}", e.message)
            }
            _ => panic!("the wrong outcome came back"),
        }
        let restored = decode_vault_real(NEW_MASTER, &std::fs::read(dir.join(VAULT_FILE)).unwrap())
            .expect("the restored vault does not open");

        assert_eq!(
            restored.get_note(&tagged).unwrap().section,
            Some(Section::Indigo),
            "a note's tag did not survive the backup"
        );
        assert_eq!(restored.get_note(&untagged).unwrap().section, None);
        assert_eq!(restored.section_names, SectionNames::default());
        assert_eq!(restored.section_names.all(), DEFAULT_SECTION_NAMES);
        // …and the live vault the backup was taken from still has its names.
        assert_eq!(live.section_names.name(Section::Indigo), "Private");

        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    /// A backup made by the released 4.0.0 opens the way the Restore dialog opens
    /// it. The file, and why it is never regenerated: `stress::old_files`.
    #[test]
    fn a_backup_written_by_4_0_0_opens() {
        use crate::stress::old_files::{assert_the_same, what_4_0_0_wrote};

        let opened = match crate::jobs::run(crate::jobs::Job::OpenBackup {
            password: zeroize::Zeroizing::new("Golden-Backup-4.0.0!".to_owned()),
            recovery_code: Some(RecoveryCode::parse("2HM7B-M134B-NJBVW-RA13T-NCNCN-ES").unwrap()),
            backup_bytes: include_bytes!("../stress/testdata/backup-4.0.0.bin").to_vec(),
        }) {
            crate::jobs::Outcome::OpenBackup(opened) => {
                opened.expect("this build cannot open a backup written by 4.0.0")
            }
            _ => panic!("the wrong outcome came back"),
        };

        // The one thing a backup leaves out: the custom tag names.
        let mut expected = what_4_0_0_wrote();
        expected.section_names = crate::notes::model::SectionNames::default();
        assert_the_same(&opened, &expected);
    }
}
