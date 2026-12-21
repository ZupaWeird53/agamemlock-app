//! Why a vault file would not open, as a type rather than as prose.
//!
//! ## Why this module exists
//!
//! Every one of these failures used to be a `String`, and every caller that
//! needed to tell them apart did it by searching that string for a substring.
//! Three separate defects came out of that, and they are the reason this file
//! is here rather than a comment somewhere saying "be careful":
//!
//! 1. The lock screen refunded the failed-attempt charge for a TPM failure by
//!    matching `msg.contains("hardware-bound")`. Rewording that message — a
//!    copy-edit, in a different file, with no test on it — would have silently
//!    started charging users an eight-hour lockout for a *correct* password.
//! 2. The Restore and Import dialogs did not classify at all. They threw the
//!    error away and printed "Wrong password." for every failure, then charged
//!    the throttle for it. A hardware-bound backup carried to a new machine, or
//!    a truncated backup file, walked the user up the schedule to an eight-hour
//!    lockout of their *working* vault for a password that was right.
//! 3. `src/bin/decrypt.rs` carried a second, independent copy of the same
//!    substring idea, including a hand-copied duplicate of a private error
//!    constant, so the two binaries could disagree about what a message meant.
//!
//! With the categories typed, the compiler forces every caller to decide what
//! to do about each one, and the wording lives in exactly one place.
//!
//! ## Why this is not a password oracle
//!
//! [`UnlockFailure`] tells a caller — and so, potentially, an attacker watching
//! the screen — which *kind* of failure occurred. That is safe, and it is worth
//! writing down why rather than leaving the next reader to re-derive it:
//!
//! * [`UnlockFailure::Legacy`] and [`UnlockFailure::Malformed`] are, in the
//!   first place, decided by [`crate::vault::format::parse_header`], which reads
//!   the magic, the version byte and a handful of plaintext lengths. **No
//!   password is involved in reaching either.** Anyone holding the file can
//!   compute both answers with `xxd`. Saying so out loud reveals nothing they do
//!   not already have, and refusing to say it is what sent users round the retry
//!   loop — into the throttle — for a file no password will ever open.
//!
//!   Both are also reachable from the **other** side of the password: a
//!   payload whose AEAD tag verified and which then will not decode is
//!   `Malformed`, and one whose payload version byte names a layout an older
//!   build wrote is `Legacy` (see [`PayloadError`]). Neither is an oracle there
//!   either: only a correct password reaches the payload at all, so a guesser
//!   is told `Auth` whatever the payload holds.
//! * [`UnlockFailure::Hardware`] is only reachable *after* the header HMAC has
//!   verified, which proves the password was correct. It can therefore never be
//!   the answer to a wrong guess, and it tells an attacker who has already
//!   succeeded nothing further.
//! * [`UnlockFailure::Internal`] reports a failure of this process's own
//!   cryptographic primitives (bad Argon2 parameters, an HKDF expansion that
//!   will not fit). It is independent of the password and of the file.
//! * [`UnlockFailure::DamagedBody`] is reachable only *after* the header HMAC
//!   has verified, exactly as `Hardware` is, so it too proves the password was
//!   right and can never be the answer to a wrong guess. It says one thing more
//!   than `Hardware` does — that the body then failed its AEAD tag — and that
//!   is a fact about the file, addressed to the one person who has just proved
//!   they may read it.
//! * [`UnlockFailure::Auth`] is the one category that a guess can produce, and
//!   it is deliberately as uninformative as the single string it replaced: a
//!   wrong password and a header that will not verify are one outcome with one
//!   message.
//!
//! The rule that follows from this is [`UnlockFailure::charge_effect`]: only
//! `Auth` is a guess, so only `Auth` costs the user an attempt — and of the
//! categories that cost nothing, only `DamagedBody` leaves what was counted
//! before it standing, because it is the only one that says nothing about
//! whether earlier attempts were guesses.

use std::fmt;

use crate::security::tpm::TpmError;

/// What the user is told when a file fails to authenticate.
///
/// Shared by [`UnlockFailure::Auth`] and by the emergency decryptor, which used
/// to keep a hand-copied duplicate of this string in order to compare against
/// it. Nothing compares against it any more — the category is the comparison —
/// but it is still the one place the wording lives.
pub const ERR_AUTH: &str = "Vault integrity verification failed.";

/// What the user is told when a file is not a container this build can read.
///
/// Deliberately distinct from [`ERR_AUTH`]. "Integrity verification failed"
/// reads as "wrong password" and sends the user back to the password box; this
/// file will not open under any password, and the sooner they are told that the
/// sooner they reach for a backup instead.
pub const ERR_MALFORMED: &str = "This file is not a readable AgamemLock vault. It may be \
                                 damaged, incomplete, or not an AgamemLock file at all.";

/// What the user is told when a container needs its recovery code and only a
/// password was supplied.
///
/// Deliberately distinct from [`ERR_AUTH`] and from [`ERR_WRONG_PASSWORD`],
/// because it is not a verdict on either secret: it is decided from the
/// container's own plaintext header flag before any key is derived, and it says
/// only that this file takes two secrets. Nothing a password could fix, and so
/// nothing that costs an attempt.
///
/// It says nothing about whether the password supplied was right, because
/// nothing checked it.
pub const ERR_RECOVERY_CODE_REQUIRED: &str =
    "This backup needs its recovery code as well as the password.";

/// What the user is told when they open a vault an older AgamemLock wrote.
///
/// A distinct message on purpose. The generic integrity error reads as "wrong
/// password" and sends the user round the retry loop — and into the
/// failed-attempt throttle — for a file no password will ever open. The version
/// byte is plaintext and unauthenticated, so saying which case this is leaks
/// nothing an attacker could not read off the file themselves.
pub const ERR_LEGACY_FORMAT: &str = "This vault was created with an older version of \
                                     AgamemLock and cannot be opened. Please create a new vault.";

/// What a *reader of a file* is told when the password verified and the contents
/// did not.
///
/// The sentence for [`UnlockFailure::DamagedBody`]'s [`fmt::Display`], and so
/// the one `agamemlock-decrypt` prints: it says the two facts and stops, because
/// what to do about them differs between a vault in the application's own folder
/// and a file an operator named on a command line. The screen's version is
/// [`ERR_VAULT_DAMAGED`], exactly as [`ERR_AUTH`] and [`ERR_WRONG_PASSWORD`] are
/// two sentences for one category.
///
/// It never says "password" and "wrong" in the same breath. The whole of G-08's
/// harm was a user sent hunting for a password that was already correct.
pub const ERR_DAMAGED_BODY: &str = "The password is correct; this vault's contents are damaged.";

/// What a password prompt shows for [`UnlockFailure::DamagedBody`].
///
/// Says three things, in this order, because the order is what stops the reader
/// doing the wrong thing first: the password was right, so there is no other
/// password to look for; the file is damaged, which is what actually went wrong;
/// and where the vault may still be, so the sentence ends somewhere to go rather
/// than at a dead end.
///
/// The copies it names are the ones the application itself writes and documents:
/// the interrupted save an unlock decides about (`vault.agamemlock.tmp`, §3.4),
/// the `vault-safety-<ts>.agamemlock` copies a restore and an unlock leave
/// (§3.7) and a backup (§4.7). It does not name `agamemlock-decrypt`: that tool
/// is the owner's emergency tool, built by CI and never distributed to users
/// (`REL-01`, 2026-12-06), so no user-facing text may send anyone to it.
pub const ERR_VAULT_DAMAGED: &str = "The password is correct; this vault file's contents are \
                                     damaged. Recover from an interrupted save or vault-safety \
                                     copy in the vault folder, or from a backup.";

/// What a password prompt shows for [`UnlockFailure::Auth`].
///
/// The lock screen and the Restore dialog both show this and nothing else for
/// a rejected password, so that neither can drift into saying more than the
/// other about a guess.
///
/// For a container that takes **two** secrets the Restore dialog shows
/// [`ERR_WRONG_PASSWORD_OR_CODE`] instead — not because the two failures differ,
/// but because this sentence would name only one of the two things that could
/// be wrong.
pub const ERR_WRONG_PASSWORD: &str = "Wrong password.";

/// What a prompt shows for [`UnlockFailure::Auth`] on a container that needs a
/// recovery code as well as a password.
///
/// SECURITY — this is the wording half of the indistinguishability the
/// cryptography already guarantees, and it has to say exactly this much and no
/// more.
///
/// One key is derived from both secrets and one HMAC verification decides it,
/// so a wrong password, a wrong code and two wrong secrets are the *same*
/// `Auth` — see [`crate::crypto::kdf::derive_recovery_master`]. Nothing in this
/// process knows which of the two was wrong. [`ERR_WRONG_PASSWORD`] would
/// therefore be a false statement on such a file: it names the password, which
/// invites the reader to go and check the password, and for half the failures
/// that reach it the password is correct.
///
/// "Or" is the whole of it. The sentence must never grow a clause that would
/// let a reader narrow it down, because the code cannot narrow it down and a
/// message that appeared to would be a guess dressed as a finding.
pub const ERR_WRONG_PASSWORD_OR_CODE: &str = "The password or the recovery code is wrong.";

// ── Header parsing ───────────────────────────────────────────────────────────

/// Why [`crate::vault::format::parse_header`] refused a buffer.
///
/// Two outcomes, both decidable from plaintext bytes without a password, which
/// is what makes it safe to report the difference — see the module docs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeaderError {
    /// An AgamemLock container from a format version this build has dropped.
    Legacy,
    /// Not a structurally sound container of the current format: wrong magic,
    /// an unknown version, a short buffer, a field outside its stated bounds,
    /// or a length that does not describe the body actually present.
    Malformed,
}

impl HeaderError {
    /// The line to show the user.
    #[must_use]
    pub fn message(self) -> &'static str {
        match self {
            Self::Legacy => ERR_LEGACY_FORMAT,
            Self::Malformed => ERR_MALFORMED,
        }
    }
}

impl fmt::Display for HeaderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.message())
    }
}

// ── Payload decoding ─────────────────────────────────────────────────────────

/// Why [`crate::vault::format::deserialize_payload`] refused a decrypted
/// payload.
///
/// Reached only after the header HMAC and the AEAD tag have both verified, so
/// neither answer says anything about a password: the one that opened the file
/// was right. Typed rather than a `String` for the reason this module exists —
/// the caller has to tell the two apart, and the difference is what the user is
/// told.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PayloadError {
    /// The payload's version byte names a layout an older AgamemLock wrote and
    /// this build no longer reads — see
    /// [`crate::notes::model::LAST_LEGACY_PAYLOAD_VERSION`]. Reported as
    /// [`UnlockFailure::Legacy`], "created with an older version", and never as
    /// a wrong password or a damaged file, because it is neither.
    Legacy,
    /// Anything else that will not decode as the current layout: an unknown
    /// version byte, a short or oversized buffer, trailing bytes, an
    /// out-of-range enum value such as a section index past the seventh.
    Malformed,
}

impl PayloadError {
    /// The line to show the user — the same sentence the container-level
    /// category with the same name shows.
    #[must_use]
    pub fn message(self) -> &'static str {
        match self {
            Self::Legacy => ERR_LEGACY_FORMAT,
            Self::Malformed => ERR_MALFORMED,
        }
    }
}

impl fmt::Display for PayloadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.message())
    }
}

impl From<PayloadError> for UnlockFailure {
    fn from(e: PayloadError) -> Self {
        match e {
            PayloadError::Legacy => Self::Legacy,
            PayloadError::Malformed => Self::Malformed,
        }
    }
}

// ── Hardware binding ─────────────────────────────────────────────────────────

/// Why a hardware-bound vault could not be unsealed on this machine.
///
/// Carries the platform's own detail text where there is any, but never shows
/// it: [`fmt::Display`] produces the sentence the user reads, and
/// [`HardwareFailure::detail`] produces the part that belongs on stderr with the
/// rest of this application's diagnostics.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HardwareFailure {
    /// The key this vault names is not in the current user's key store — a
    /// cleared TPM, a different Windows account, or a different machine.
    KeyNotFound,
    /// The key exists but will not unseal this vault's blob.
    NotThisMachine(String),
    /// The platform crypto provider itself refused or is absent.
    Unavailable(String),
}

impl HardwareFailure {
    /// The platform's own words, for stderr. Empty when there were none.
    #[must_use]
    pub fn detail(&self) -> &str {
        match self {
            Self::KeyNotFound => "",
            Self::NotThisMachine(d) | Self::Unavailable(d) => d,
        }
    }
}

impl fmt::Display for HardwareFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::KeyNotFound => f.write_str(
                "TPM key not found. If the TPM was cleared, this vault cannot be recovered.",
            ),
            // The detail is deliberately not shown. It is an NCrypt status code
            // in prose, and the sentence in front of it is the whole of what the
            // user can act on.
            Self::NotThisMachine(_) => {
                f.write_str("This vault is hardware-bound to a different machine.")
            }
            Self::Unavailable(d) => f.write_str(d),
        }
    }
}

impl From<TpmError> for HardwareFailure {
    fn from(e: TpmError) -> Self {
        match e {
            TpmError::KeyNotFound => Self::KeyNotFound,
            TpmError::UnsealFailed(d) => Self::NotThisMachine(d),
            // `NotAvailable`, and the seal/delete failures that cannot arise on
            // an unseal. Their own `Display` is already a sentence written for a
            // human, so it is carried through rather than reworded here.
            other => Self::Unavailable(other.to_string()),
        }
    }
}

// ── Unlocking ────────────────────────────────────────────────────────────────

/// Why [`crate::vault::storage::decode_vault`] did not open a container.
///
/// Every caller matches on this exhaustively; there is no catch-all arm
/// anywhere, so a category added here is a compile error at each of the places
/// that has to decide what it means.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnlockFailure {
    /// The file did not authenticate under this password: the header HMAC did
    /// not verify under a key derived from it. One outcome on purpose — see the
    /// module docs.
    Auth,
    /// The header authenticated under this password and the body then failed its
    /// AEAD tag: **the password is right and the vault's contents are damaged.**
    ///
    /// Two facts in one, and they are reported together because neither is any
    /// use alone. The header HMAC verifies under a key derived from the typed
    /// password and the salt in the header and nothing else, so verifying it
    /// proves the password (see [`crate::vault::storage::open_with_session`]);
    /// the body's Poly1305 tag then failing says those bytes are not the bytes
    /// this vault was written with. A torn write that reached the header's
    /// sector and not the body's produces exactly this, and it used to be
    /// reported as [`Self::Auth`] — "Wrong password." — which charged the
    /// throttle for a correct password and sent the owner looking for another
    /// one while the file was the problem (G-08 in `STRESS_REPORT_02.md`, removed in #222).
    ///
    /// Only reachable *after* the header HMAC has verified, exactly as
    /// [`Self::Hardware`] is, so it costs no attempt and cannot answer a guess.
    DamagedBody,
    /// The vault is hardware-bound and this machine cannot unseal it. Only
    /// reachable once the header HMAC has already verified, so reaching it
    /// proves the password was right.
    Hardware(HardwareFailure),
    /// A container from a format version this build has dropped — or, behind a
    /// header and body that both verified, a payload in a layout an older build
    /// wrote ([`PayloadError::Legacy`]). Either way the file was written by an
    /// older AgamemLock, and no password opens it here.
    Legacy,
    /// Not a well-formed container of the current format.
    Malformed,
    /// The container's header says it needs a recovery code as well as a
    /// password, and no code was supplied.
    ///
    /// SECURITY — why this is safe to report, and why it is not an oracle.
    /// Decided from the header's own `recovery_code_required` flag, which is
    /// plaintext at a fixed offset: anyone holding the file can read it with
    /// `xxd`. **No password and no code is consulted to reach it**, and no key
    /// is derived, so it says nothing about either secret and cannot be produced
    /// by guessing at one. Exactly the reasoning that makes [`Self::Legacy`] and
    /// [`Self::Malformed`] safe to distinguish.
    ///
    /// It is emphatically **not** the answer to a wrong code. A code that is
    /// supplied and wrong goes through the same single derivation and the same
    /// single HMAC verification a wrong password does, and comes back as
    /// [`Self::Auth`] — see
    /// [`crate::crypto::kdf::derive_recovery_master`].
    RecoveryCodeRequired,
    /// This process's own cryptography failed. Not something the user did, and
    /// not a diagnosis that can be improved on.
    Internal(String),
}

/// What reporting a failure does to the failed-attempt counter.
///
/// The counter is charged *before* the password is verified — see
/// `ui::lock_screen::attempt_unlock`, where that ordering is the whole of what
/// makes the throttle honest — so every failure has to say what becomes of a
/// charge that is already on disk. Three answers, not two: giving a charge back
/// and clearing the failures counted before it are different acts.
///
/// **Only a proven password clears the count** (`DEC-3`, the owner's decision
/// of 2026-12-21). A failure that proves nothing about the password gives its
/// own charge back and leaves the attempts counted before it standing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChargeEffect {
    /// A guess. The charge stays on disk and the schedule advances.
    Counted,
    /// The password is proven right, so nothing counted before it stands either:
    /// the trailer is removed and the schedule is reset, exactly as an unlock
    /// that opens resets it. [`UnlockFailure::Hardware`] alone: the hardware is
    /// consulted only after the header HMAC has verified under the password.
    Refunded,
    /// Not a guess. The charge is taken back off and whatever the counter held
    /// before the attempt stands exactly as it stood — count and timestamp.
    ///
    /// Not charging is not the same as clearing what was already counted. A
    /// damaged body proves the password against the live vault but says nothing
    /// about the attempts counted before it; a structural refusal or an
    /// internal failure — the memory pre-flight, an entropy failure — proves
    /// nothing at all. Clearing the count on those used to hand anyone who
    /// could provoke one (a memory hog, say) a reset of the schedule after every
    /// ten cheap guesses. A delay already earned is still owed.
    Restored,
}

impl UnlockFailure {
    /// What reporting this failure does to the failed-attempt counter.
    ///
    /// SECURITY — this is the rule, and it is written as an exhaustive match so
    /// that a category added later cannot inherit an answer by default.
    ///
    /// * Only [`Self::Auth`] can be produced by guessing, so only [`Self::Auth`]
    ///   is [`ChargeEffect::Counted`].
    /// * [`Self::Hardware`] alone is [`ChargeEffect::Refunded`]: a hardware
    ///   failure means the password was *right* — the header HMAC verified under
    ///   it before the TPM was asked — so the count has nothing left to be a
    ///   count *of*.
    /// * Everything else that is not a guess is [`ChargeEffect::Restored`]:
    ///   this attempt is not charged, and nothing counted before it is cleared
    ///   (`DEC-3`). `Legacy`, `Malformed`, `RecoveryCodeRequired` and `Internal`
    ///   are decided before a password is used at all, so they prove nothing
    ///   about it; `RecoveryCodeRequired` in particular must never charge — it
    ///   is reached by handing a two-secret backup one secret, which is a thing
    ///   the file says about itself. [`Self::DamagedBody`] proves the password
    ///   against the live vault's own header, but is no evidence about the
    ///   attempts that came before it, and clearing them would hand anyone who
    ///   can write the vault folder a way to wipe the schedule without the
    ///   password. Putting the trailer back as it stood is the whole of what
    ///   "not charged" means for all of them.
    ///
    /// Pinned by `charging_is_decided_by_the_category` in this module's tests,
    /// which states the rule over the type rather than over the implementation.
    #[must_use]
    pub fn charge_effect(&self) -> ChargeEffect {
        match self {
            Self::Auth => ChargeEffect::Counted,
            Self::Hardware(_) => ChargeEffect::Refunded,
            Self::Legacy
            | Self::Malformed
            | Self::RecoveryCodeRequired
            | Self::Internal(_)
            | Self::DamagedBody => ChargeEffect::Restored,
        }
    }

    /// Whether this failure is a guess at a password, and so must be charged to
    /// the failed-attempt throttle.
    ///
    /// The one question most callers have, answered from [`Self::charge_effect`]
    /// so that there is a single exhaustive match to keep honest rather than two
    /// that can drift apart.
    #[must_use]
    pub fn charges_attempt(&self) -> bool {
        matches!(self.charge_effect(), ChargeEffect::Counted)
    }

    /// The line a password prompt shows for this failure.
    ///
    /// The single source the lock screen and the Restore dialog (Ctrl+Shift+R)
    /// draw from. Before this existed the lock
    /// screen showed the hardware message verbatim while the other two printed
    /// "Wrong password." for the same file, which is how a user with a
    /// hardware-bound backup ended up locked out for eight hours.
    #[must_use]
    pub fn prompt_message(&self) -> String {
        match self {
            Self::Auth => ERR_WRONG_PASSWORD.to_string(),
            Self::DamagedBody => ERR_VAULT_DAMAGED.to_string(),
            Self::Hardware(h) => h.to_string(),
            Self::Legacy => ERR_LEGACY_FORMAT.to_string(),
            Self::Malformed => ERR_MALFORMED.to_string(),
            Self::RecoveryCodeRequired => ERR_RECOVERY_CODE_REQUIRED.to_string(),
            Self::Internal(e) => e.clone(),
        }
    }
}

impl fmt::Display for UnlockFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Auth => f.write_str(ERR_AUTH),
            Self::DamagedBody => f.write_str(ERR_DAMAGED_BODY),
            Self::Hardware(h) => write!(f, "{h}"),
            Self::Legacy => f.write_str(ERR_LEGACY_FORMAT),
            Self::Malformed => f.write_str(ERR_MALFORMED),
            Self::RecoveryCodeRequired => f.write_str(ERR_RECOVERY_CODE_REQUIRED),
            Self::Internal(e) => f.write_str(e),
        }
    }
}

impl From<HeaderError> for UnlockFailure {
    fn from(e: HeaderError) -> Self {
        match e {
            HeaderError::Legacy => Self::Legacy,
            HeaderError::Malformed => Self::Malformed,
        }
    }
}

impl From<HardwareFailure> for UnlockFailure {
    fn from(e: HardwareFailure) -> Self {
        Self::Hardware(e)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One value of every category, for the tests that must cover all of them.
    ///
    /// Written as a function returning a fixed-size array rather than a `Vec`
    /// so that adding a category without extending this list is a compile
    /// error at the array length, not a silently thinner test.
    fn every_category() -> [UnlockFailure; 7] {
        [
            UnlockFailure::Auth,
            UnlockFailure::DamagedBody,
            UnlockFailure::Hardware(HardwareFailure::KeyNotFound),
            UnlockFailure::Legacy,
            UnlockFailure::Malformed,
            UnlockFailure::RecoveryCodeRequired,
            UnlockFailure::Internal("Argon2 params error: invalid m_cost".to_string()),
        ]
    }

    /// The throttle rule, stated over the category type.
    ///
    /// SECURITY: this is the invariant, not the implementation of it. A
    /// category added to [`UnlockFailure`] fails the exhaustive match below
    /// until someone decides which side of the rule it belongs on — and the
    /// decision is forced to be explicit, because the only thing that may
    /// charge is a failure that a password guess can actually produce.
    #[test]
    fn charging_is_decided_by_the_category() {
        for failure in every_category() {
            let expected = match failure {
                UnlockFailure::Auth => ChargeEffect::Counted,
                UnlockFailure::Hardware(_) => ChargeEffect::Refunded,
                UnlockFailure::DamagedBody
                | UnlockFailure::Legacy
                | UnlockFailure::Malformed
                | UnlockFailure::RecoveryCodeRequired
                | UnlockFailure::Internal(_) => ChargeEffect::Restored,
            };
            assert_eq!(
                failure.charge_effect(),
                expected,
                "{failure:?} is on the wrong side of the charging rule"
            );
            assert_eq!(
                failure.charges_attempt(),
                expected == ChargeEffect::Counted,
                "{failure:?}: the two statements of the rule disagree"
            );
        }
    }

    /// `DEC-3`: the category that clears what was counted before it is exactly
    /// one — the one that proves the password, a hardware failure.
    ///
    /// SECURITY: stated separately from the table above so that moving another
    /// category onto the `Refunded` side — which would let a failure that proves
    /// nothing about the password reset the schedule — fails here even if the
    /// table were updated to match.
    #[test]
    fn only_a_proven_password_clears_the_earlier_count() {
        let refunded: Vec<UnlockFailure> = every_category()
            .into_iter()
            .filter(|f| f.charge_effect() == ChargeEffect::Refunded)
            .collect();
        assert!(
            refunded
                .iter()
                .all(|f| matches!(f, UnlockFailure::Hardware(_))),
            "a failure that does not prove the password clears the count: {refunded:?}"
        );
        assert!(!refunded.is_empty(), "nothing clears the count any more");
    }

    /// The damaged-body message says the password was right, says the file is
    /// damaged, names somewhere to go, and never sends the reader back to the
    /// password box.
    ///
    /// The wording is the whole of G-08's user-visible fix, so it is pinned by
    /// what it has to achieve rather than left to a copy-edit.
    #[test]
    fn the_damaged_body_message_says_the_password_was_right() {
        let msg = UnlockFailure::DamagedBody.prompt_message();
        assert_eq!(msg, ERR_VAULT_DAMAGED);
        // Two sentences for one category, as `Auth` has two: the screen's names
        // the ways back, the decryptor's states the facts and stops.
        assert_eq!(UnlockFailure::DamagedBody.to_string(), ERR_DAMAGED_BODY);
        for text in [msg.as_str(), ERR_DAMAGED_BODY] {
            let lower = text.to_lowercase();
            assert!(lower.contains("password is correct"), "{text}");
            assert!(lower.contains("damaged"), "{text}");
            assert!(!lower.contains("wrong password"), "{text}");
            assert!(!lower.contains("integrity"), "{text}");
        }
        let lower = msg.to_lowercase();
        // Somewhere to go: the copies the application writes and a backup.
        // Changed intentionally (`REL-01`, 2026-12-06): it no longer names the
        // emergency decryptor, which is an owner-only tool that no user is given,
        // so a sentence sending a user to it would point at nothing — and the
        // assertion is now that it does not.
        assert!(lower.contains("vault-safety"), "{msg}");
        assert!(lower.contains("backup"), "{msg}");
        assert!(!lower.contains("agamemlock-decrypt"), "{msg}");
        assert_ne!(msg, ERR_WRONG_PASSWORD);
        assert_ne!(msg, ERR_MALFORMED);
    }

    /// Exactly one category charges. Stated separately from the table above so
    /// that a change making two categories chargeable fails here even if the
    /// table were updated to match.
    #[test]
    fn only_authentication_failure_charges_an_attempt() {
        let charging = every_category()
            .into_iter()
            .filter(UnlockFailure::charges_attempt)
            .count();
        assert_eq!(
            charging, 1,
            "only an authentication failure may cost the user an attempt"
        );
        assert!(UnlockFailure::Auth.charges_attempt());
    }

    /// A rejected password says "Wrong password." and nothing more, whatever
    /// screen asked for it.
    #[test]
    fn a_rejected_password_says_only_that() {
        assert_eq!(UnlockFailure::Auth.prompt_message(), ERR_WRONG_PASSWORD);
        assert!(!UnlockFailure::Auth.prompt_message().contains("integrity"));
    }

    /// The two-secret sentence names both secrets, joins them with "or", and
    /// says nothing that would let a reader tell which was wrong.
    ///
    /// SECURITY: one key is derived from both, so nothing in this process knows
    /// which failed. A sentence that appeared to know would be an oracle made
    /// of words — and `ERR_WRONG_PASSWORD` on its own would be worse than that,
    /// because for half the failures that reach it the password is correct.
    #[test]
    fn the_two_secret_sentence_names_both_and_distinguishes_neither() {
        let lower = ERR_WRONG_PASSWORD_OR_CODE.to_lowercase();
        assert!(lower.contains("password"), "{ERR_WRONG_PASSWORD_OR_CODE}");
        assert!(
            lower.contains("recovery code"),
            "{ERR_WRONG_PASSWORD_OR_CODE}"
        );
        assert!(lower.contains(" or "), "{ERR_WRONG_PASSWORD_OR_CODE}");
        // Nothing that points at one of the two.
        for giveaway in [
            "but ", "however", "correct", "verified", "right", "matched", "which",
        ] {
            assert!(
                !lower.contains(giveaway),
                "{ERR_WRONG_PASSWORD_OR_CODE} contains {giveaway:?}, which narrows it down"
            );
        }
        // It is its own sentence, and not the one-secret one.
        assert_ne!(ERR_WRONG_PASSWORD_OR_CODE, ERR_WRONG_PASSWORD);
        assert_ne!(ERR_WRONG_PASSWORD_OR_CODE, ERR_AUTH);
        // …and it is not a mistyped-code message: those are local, cost
        // nothing, and are about the characters rather than about the secrets.
        assert!(
            !lower.contains("typing mistake"),
            "{ERR_WRONG_PASSWORD_OR_CODE}"
        );
        assert!(
            !lower.contains("characters"),
            "{ERR_WRONG_PASSWORD_OR_CODE}"
        );
    }

    /// The hardware wording is one string, so Restore and Import cannot invent
    /// a second phrasing for what the lock screen already says.
    #[test]
    fn the_hardware_message_is_the_same_everywhere() {
        let bound = UnlockFailure::Hardware(HardwareFailure::NotThisMachine("0x80090011".into()));
        assert_eq!(bound.prompt_message(), bound.to_string());
        assert!(bound.prompt_message().contains("hardware-bound"));
        // The platform's status code is kept for stderr and kept off screen.
        assert!(!bound.prompt_message().contains("0x80090011"));
        let HardwareFailure::NotThisMachine(detail) =
            HardwareFailure::NotThisMachine("0x80090011".into())
        else {
            unreachable!()
        };
        assert_eq!(detail, "0x80090011");
    }

    /// The recovery-code refusal says what the file needs and nothing about
    /// either secret.
    ///
    /// SECURITY: it is reached from the header's plaintext flag with no
    /// derivation, so a sentence implying the password was wrong — or right —
    /// would be a claim nothing checked, and in the wrong hands a hint about
    /// which of the two secrets to attack.
    #[test]
    fn the_recovery_code_refusal_judges_neither_secret() {
        let failure = UnlockFailure::RecoveryCodeRequired;
        assert_eq!(failure.prompt_message(), ERR_RECOVERY_CODE_REQUIRED);
        assert_eq!(failure.to_string(), ERR_RECOVERY_CODE_REQUIRED);
        let lower = ERR_RECOVERY_CODE_REQUIRED.to_lowercase();
        assert!(
            lower.contains("recovery code"),
            "{ERR_RECOVERY_CODE_REQUIRED}"
        );
        // It names the password only as something also needed, never as
        // something that was wrong.
        assert!(!lower.contains("wrong"), "{ERR_RECOVERY_CODE_REQUIRED}");
        assert!(!lower.contains("incorrect"), "{ERR_RECOVERY_CODE_REQUIRED}");
        assert!(!lower.contains("integrity"), "{ERR_RECOVERY_CODE_REQUIRED}");
        // And it is its own sentence, not one of the others reused.
        assert_ne!(ERR_RECOVERY_CODE_REQUIRED, ERR_AUTH);
        assert_ne!(ERR_RECOVERY_CODE_REQUIRED, ERR_WRONG_PASSWORD);
        assert_ne!(ERR_RECOVERY_CODE_REQUIRED, ERR_MALFORMED);
        // It costs nothing: no password was consulted to decide it — and,
        // proving nothing, it clears nothing either (`DEC-3`).
        assert!(!failure.charges_attempt());
        assert_eq!(failure.charge_effect(), ChargeEffect::Restored);
    }

    /// A structural refusal never reads as a wrong password.
    #[test]
    fn a_structural_refusal_does_not_read_as_a_wrong_password() {
        // `RecoveryCodeRequired` is deliberately **not** in this list. It has to
        // name the password, because what it says is that the password alone is
        // not enough for this file — which is the opposite of reading as a
        // wrong one. `the_recovery_code_refusal_judges_neither_secret` holds it
        // to the stronger rule that fits it: it may name the password, and may
        // not pass judgement on it.
        for failure in [UnlockFailure::Malformed, UnlockFailure::Legacy] {
            let msg = failure.prompt_message().to_lowercase();
            assert!(!msg.contains("password"), "{failure:?} says {msg}");
            assert!(!msg.contains("integrity"), "{failure:?} says {msg}");
        }
    }

    /// `TpmError` maps onto the three hardware cases without losing the
    /// platform's own detail.
    #[test]
    fn tpm_errors_map_onto_the_hardware_categories() {
        assert_eq!(
            HardwareFailure::from(TpmError::KeyNotFound),
            HardwareFailure::KeyNotFound
        );
        assert_eq!(
            HardwareFailure::from(TpmError::UnsealFailed("detail".into())),
            HardwareFailure::NotThisMachine("detail".into())
        );
        let unavailable = HardwareFailure::from(TpmError::NotAvailable);
        assert!(matches!(unavailable, HardwareFailure::Unavailable(_)));
        assert!(unavailable.to_string().contains("not available"));
    }

    /// A payload refusal carries through to the same two categories, and the
    /// older-version one says so in the words the container-level one uses.
    #[test]
    fn payload_errors_widen_into_unlock_failures() {
        assert_eq!(
            UnlockFailure::from(PayloadError::Legacy),
            UnlockFailure::Legacy
        );
        assert_eq!(
            UnlockFailure::from(PayloadError::Malformed),
            UnlockFailure::Malformed
        );
        assert_eq!(PayloadError::Legacy.to_string(), ERR_LEGACY_FORMAT);
        assert_eq!(PayloadError::Malformed.to_string(), ERR_MALFORMED);
        assert!(!UnlockFailure::from(PayloadError::Legacy).charges_attempt());
    }

    /// A header refusal carries straight through to an unlock refusal.
    #[test]
    fn header_errors_widen_into_unlock_failures() {
        assert_eq!(
            UnlockFailure::from(HeaderError::Legacy),
            UnlockFailure::Legacy
        );
        assert_eq!(
            UnlockFailure::from(HeaderError::Malformed),
            UnlockFailure::Malformed
        );
        assert_eq!(HeaderError::Legacy.message(), ERR_LEGACY_FORMAT);
        assert_eq!(HeaderError::Malformed.message(), ERR_MALFORMED);
    }

    /// The legacy wording keeps the three things it has to say. Moved here with
    /// the constant it tests.
    #[test]
    fn the_legacy_message_names_the_cause_and_the_way_out() {
        let lower = ERR_LEGACY_FORMAT.to_lowercase();
        assert!(lower.contains("older version"), "{ERR_LEGACY_FORMAT}");
        assert!(lower.contains("cannot be opened"), "{ERR_LEGACY_FORMAT}");
        assert!(lower.contains("create a new vault"), "{ERR_LEGACY_FORMAT}");
        // Never the integrity error's wording, which reads as "wrong password".
        assert!(!lower.contains("integrity"), "{ERR_LEGACY_FORMAT}");
    }
}
