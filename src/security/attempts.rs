//! Failed-password attempt counter with escalating delay enforcement.
//!
//! Delays per consecutive failed attempt (the owner's schedule of 2026-12-19):
//!   1 → 2 s, then one second more per failure up to 10 → 11 s,
//!   11–15 → 600 s (10 min) each, 16+ → 28 800 s (8 h)
//!
//! Ten guesses at a few seconds each cover typos and a half-remembered
//! password; the next five cost ten minutes apiece; past fifteen the
//! assumption is a deliberate attack on a high-value secret store, and eight
//! hours per guess is the price. The UI throttle bounds guessing through the
//! application only: a copied vault file is attacked offline, where Argon2id
//! is the control (see below).
//!
//! ## Which attempts it counts
//!
//! Every password verification against a vault-format file, charged to the
//! vault it guesses at: the lock screen charges the trailer of the live vault,
//! and the backup-restore dialog (Ctrl+Shift+R) the trailer inside the backup
//! plus a machine-local record keyed by the backup's vault UUID
//! (ARCHITECTURE.md §6.1). The screens used to keep their own in-memory
//! tallies, so an attacker holding the vault file could feed it to Restore and
//! guess without limit while the trailer stayed at zero.
//!
//! ## Where the counter lives
//!
//! Inside `vault.agamemlock` itself, as an optional 44-byte trailer appended
//! after the ciphertext body:
//!
//! | Offset | Len | Field |
//! |---|---|---|
//! | `0..4`   | 4  | `count` (u32 LE) |
//! | `4..12`  | 8  | `last_fail_at` (i64 LE, unix seconds) |
//! | `12..44` | 32 | HMAC-SHA256 over `TRAILER_V1 ‖ count ‖ last_fail_at` |
//!
//! It used to live in two sibling files, `.counter` and `.app_secret`. Both
//! were free to delete: removing `.counter` reset the count to zero, and
//! removing `.app_secret` invalidated the tag, which the graceful fallback also
//! reads as zero. Either one bought unlimited unlock attempts through the UI
//! for the price of one `del`. Putting the counter inside the vault makes the
//! vault the single source of truth: resetting the throttle now means deleting
//! the file the attacker came for.
//!
//! Presence is decided purely by size — a vault is `HEADER_LEN + body_len()`
//! bytes without a trailer and exactly 44 more with one. The trailer therefore
//! falls entirely outside [`VaultHeader::real_ct_range`], which is derived from
//! lengths in the header alone, so no trailer byte ever reaches the cipher. `parse_header`
//! accepts a buffer *at least* as long as the body it describes, so an
//! appended trailer changes nothing about how a vault is read.
//!
//! [`VaultHeader::real_ct_range`]: crate::vault::format::VaultHeader::real_ct_range
//!
//! ## How the tag is keyed
//!
//! `vault_uuid ‖ tpm_supplement` for a TPM-bound vault, `vault_uuid` alone
//! otherwise. The supplement is the 32 bytes sealed to the hardware, so for a
//! bound vault the trailer cannot be forged by anyone without the original TPM
//! chip *and* the original Windows account — unsealing it needs neither the
//! master password nor the vault.
//!
//! The caller unseals it and owns zeroizing it afterwards; this module never
//! calls into [`crate::security::tpm`], so the counter has no dependency on the
//! hardware layer. A supplement that cannot be unsealed is passed as `None`,
//! which keys the tag by UUID alone: failing open on the *counter* is
//! acceptable, being locked out of one's own vault by a temporarily absent TPM
//! is not.
//!
//! ### What the tag does and does not prove
//!
//! SECURITY — scope, stated precisely because the difference matters. Without a
//! TPM binding the key is `vault_uuid` alone, and that UUID is stored *in the
//! clear* in the same file, at header bytes `9..25`. Anyone holding the vault
//! file can therefore recompute the tag over a count of their choosing. For a
//! plain vault the tag detects accidental corruption and a trailer lifted from a
//! different vault; it does **not** withstand a deliberate edit, and the throttle
//! it carries can be reset by rewriting 44 bytes rather than by deleting the
//! file. Only the TPM-bound keying above makes it unforgeable, because only the
//! supplement is a secret this code can reach before the vault is unlocked —
//! the master password is, by definition, not yet known.
//!
//! This is a bound on the throttle, not on the vault: an attacker who can edit
//! the file can equally copy it and attack it offline, where no UI-side throttle
//! applies and Argon2id, at the cost the vault file itself declares (m=256 MiB,
//! t=3, p=4 for every file this build writes), is the control that does the
//! work.
//! The throttle exists to price guessing *through the application*, and it is
//! kept honest against that attacker by [`increment`] refusing to hand out a
//! guess it cannot charge for — see the call sites in `ui::lock_screen`.

use std::io::{Seek, SeekFrom, Write};
use std::path::Path;
use std::time::Duration;

use hmac::{Hmac, Mac};
use sha2::Sha256;
use zeroize::Zeroizing;

use crate::vault::error::HeaderError;
use crate::vault::format::{self, COUNTER_TRAILER_LEN, HEADER_LEN};

/// Domain separator mixed into the tag.
///
/// Deliberately not `0x02`, the separator the old `.counter` file used: a
/// 44-byte block produced by that scheme must never verify as a trailer, nor a
/// trailer as a `.counter` file, even where the two were keyed alike.
const TRAILER_V1: u8 = 0x03;

type HmacSha256 = Hmac<Sha256>;

// ── Delay schedule ────────────────────────────────────────────────────────────

/// Returns the mandatory delay in seconds for `n` consecutive failures.
/// `n == 0` means no failures yet → 0 seconds delay.
#[must_use]
pub fn delay_secs(n: u32) -> u64 {
    match n {
        0 => 0,
        // 2 s for the first failure, one second more for each after it.
        1..=10 => u64::from(n) + 1,
        11..=15 => 600,
        _ => 28_800,
    }
}

// ── Persisted state ───────────────────────────────────────────────────────────

/// The trailer's contents: how many consecutive failures, and when the last one
/// happened (unix seconds; `0` means "unknown").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AttemptState {
    pub count: u32,
    pub last_fail_at: i64,
}

impl AttemptState {
    /// How much of the mandatory delay is still outstanding at `now`.
    ///
    /// SECURITY: the delay used to live only in memory, as an `Instant` the
    /// lock screen compared against. Closing and relaunching AgamemLock dropped
    /// it, so an attacker could take one guess, restart, guess again, and never
    /// wait — the counter grew but cost nothing. Anchoring it to the persisted
    /// failure time makes the wait survive a restart.
    ///
    /// A `last_fail_at` in the future (system clock moved backwards, or a
    /// tampered file) yields the full delay rather than zero: erring towards
    /// making the user wait is the safe direction. A `0` timestamp means no
    /// time was recorded and also yields the full delay.
    #[must_use]
    pub fn remaining_delay(&self, now: i64) -> Duration {
        let total = delay_secs(self.count);
        if total == 0 {
            return Duration::ZERO;
        }
        if self.last_fail_at <= 0 || now < self.last_fail_at {
            return Duration::from_secs(total);
        }
        let elapsed = now.saturating_sub(self.last_fail_at).unsigned_abs();
        Duration::from_secs(total.saturating_sub(elapsed))
    }
}

// ── Keying ────────────────────────────────────────────────────────────────────

/// The keying material for a vault's counter trailer.
///
/// `tpm_supplement` is `Some` only when the vault is hardware-bound *and* the
/// caller managed to unseal it; see the module docs for why an unseal failure
/// degrades to UUID-only keying instead of skipping the update.
pub struct TrailerKey<'a> {
    pub vault_uuid: &'a [u8; 16],
    pub tpm_supplement: Option<&'a [u8; 32]>,
}

impl TrailerKey<'_> {
    /// `vault_uuid ‖ tpm_supplement`, or `vault_uuid` alone.
    ///
    /// SECURITY: [`Zeroizing`] because the supplement is key material and this
    /// is a second copy of it. The caller zeroizes its own.
    fn material(&self) -> Zeroizing<Vec<u8>> {
        let mut key = Vec::with_capacity(16 + 32);
        key.extend_from_slice(self.vault_uuid);
        if let Some(supplement) = self.tpm_supplement {
            key.extend_from_slice(supplement);
        }
        Zeroizing::new(key)
    }
}

// ── HMAC helpers ──────────────────────────────────────────────────────────────

/// Builds the keyed MAC over a counter payload.
///
/// Both fields are covered: a tag over the count alone would leave the
/// timestamp forgeable, and an attacker could zero it to shorten the wait or
/// push it forward to keep the vault locked.
///
/// `domain` separates the counters that share this construction. There are two
/// — the vault trailer ([`TRAILER_V1`]) and the machine-local Restore entry
/// ([`MACHINE_V1`]) — and a block produced for one must never verify as the
/// other, even where both happen to be keyed by the same vault UUID. Which is
/// not hypothetical: the machine-local entry's key *starts* with the same
/// sixteen bytes.
fn mac_over(
    domain: u8,
    count_bytes: [u8; 4],
    ts_bytes: [u8; 8],
    key_material: &[u8],
) -> Result<HmacSha256, String> {
    let mut mac =
        HmacSha256::new_from_slice(key_material).map_err(|e| format!("HMAC init failed: {e}"))?;
    mac.update(&[domain]);
    mac.update(&count_bytes);
    mac.update(&ts_bytes);
    Ok(mac)
}

/// Serialises `state` into the 44-byte layout both counters use: `count` as a
/// little-endian `u32`, `last_fail_at` as a little-endian `i64`, then the tag
/// over both.
///
/// **One encoder, two consumers.** The machine-local Restore entry
/// ([`charge_machine`]) is the same 44 bytes in the same order under the same
/// HMAC-SHA256 construction, because a second serialisation is a second thing
/// to keep in step with the field-ordering tests that write those bytes out
/// independently — and the one that drifts is always the copy.
fn encode_state(
    domain: u8,
    state: AttemptState,
    key_material: &[u8],
) -> Result<[u8; COUNTER_TRAILER_LEN], String> {
    let count_bytes = state.count.to_le_bytes();
    let ts_bytes = state.last_fail_at.to_le_bytes();
    let tag = mac_over(domain, count_bytes, ts_bytes, key_material)?
        .finalize()
        .into_bytes();

    let mut buf = [0u8; COUNTER_TRAILER_LEN];
    buf[0..4].copy_from_slice(&count_bytes);
    buf[4..12].copy_from_slice(&ts_bytes);
    buf[12..44].copy_from_slice(&tag);
    Ok(buf)
}

/// The inverse of [`encode_state`]: verifies the tag, then returns the fields.
///
/// # Errors
/// Returns an error when the tag does not verify under `domain` and
/// `key_material`. What a caller *does* about that is not decided here: the
/// vault trailer fails open on it and the machine-local entry fails closed,
/// and both of those are decisions with reasons attached at their own call
/// sites.
fn decode_state(
    domain: u8,
    buf: &[u8; COUNTER_TRAILER_LEN],
    key_material: &[u8],
) -> Result<AttemptState, String> {
    let count_bytes: [u8; 4] = buf[0..4]
        .try_into()
        .map_err(|_| "counter decode failed".to_string())?;
    let ts_bytes: [u8; 8] = buf[4..12]
        .try_into()
        .map_err(|_| "counter decode failed".to_string())?;

    // Constant-time comparison via HMAC's own verifier.
    mac_over(domain, count_bytes, ts_bytes, key_material)?
        .verify_slice(&buf[12..44])
        .map_err(|_| "counter HMAC verification failed".to_string())?;

    Ok(AttemptState {
        count: u32::from_le_bytes(count_bytes),
        last_fail_at: i64::from_le_bytes(ts_bytes),
    })
}

fn encode_trailer(
    state: AttemptState,
    key: &TrailerKey<'_>,
) -> Result<[u8; COUNTER_TRAILER_LEN], String> {
    encode_state(TRAILER_V1, state, &key.material())
}

fn decode_trailer(
    buf: &[u8; COUNTER_TRAILER_LEN],
    key: &TrailerKey<'_>,
) -> Result<AttemptState, String> {
    decode_state(TRAILER_V1, buf, &key.material())
}

// ── Trailer location ──────────────────────────────────────────────────────────

fn now_unix() -> i64 {
    chrono::Utc::now().timestamp()
}

/// Where the trailer starts: the first byte after the ciphertext body.
///
/// # Errors
/// Returns the header's own refusal if `bytes` is not a structurally sound
/// container. The distinction between "not a container" and "could not be
/// written" is the whole point of [`ChargeFailure`], so it is carried as a type
/// from here rather than flattened into prose the caller would have to re-read.
fn trailer_offset(bytes: &[u8]) -> Result<usize, HeaderError> {
    let header = format::parse_header(bytes)?;
    Ok(HEADER_LEN + header.body_len())
}

// ── Transient Windows file locks ─────────────────────────────────────────────

/// `ERROR_SHARING_VIOLATION` — another process has the file open without
/// sharing the access this one is asking for.
const ERROR_SHARING_VIOLATION: i32 = 32;
/// `ERROR_LOCK_VIOLATION` — a byte-range lock is held over the region.
const ERROR_LOCK_VIOLATION: i32 = 33;

/// How long to wait before the single retry.
///
/// Long enough to outlast the file handle an on-access antivirus scan or the
/// Windows Search indexer holds over a file that was just written, short enough
/// that a user who is about to be told the attempt failed does not notice it.
/// It runs on the UI thread, on a failure path only.
const RETRY_DELAY: Duration = Duration::from_millis(120);

/// Whether `code` is a Windows sharing or lock violation.
///
/// SECURITY — the narrowness is the point. These two codes mean "someone else
/// has this file open right now", which is a condition that passes on its own.
/// Every other I/O failure — no such file, access denied, a read-only ACL, a
/// full disk — is a standing condition that a retry cannot improve and that
/// [`Charge::Unwritable`] exists to report honestly. Retrying those would turn
/// the "an attempt that cannot be charged is not a free one" rule into a delay
/// loop with the same outcome.
///
/// `cfg!` rather than `#[cfg]` so the classification is the same expression on
/// every platform and can be asserted from a test on any of them; off Windows
/// these numbers are unrelated errnos (`EPIPE`, `EDOM`) and must never match.
fn is_transient_os_code(code: Option<i32>) -> bool {
    cfg!(target_os = "windows")
        && matches!(code, Some(ERROR_SHARING_VIOLATION | ERROR_LOCK_VIOLATION))
}

/// Runs `attempt`, and on a transient failure waits `delay` and runs it once
/// more.
///
/// Once, never in a loop: a file held by a scanner is free again within
/// milliseconds, and anything still refusing after that is not transient. A
/// retry loop on the unlock path would also be a way to stall the UI thread by
/// holding the vault file open.
fn retry_once_on_transient<T>(
    mut attempt: impl FnMut() -> std::io::Result<T>,
    transient: impl Fn(&std::io::Error) -> bool,
    delay: Duration,
) -> std::io::Result<T> {
    match attempt() {
        Err(e) if transient(&e) => {
            std::thread::sleep(delay);
            attempt()
        }
        other => other,
    }
}

/// [`retry_once_on_transient`] with this module's classification and delay.
fn retry_once_on_share_violation<T>(
    attempt: impl FnMut() -> std::io::Result<T>,
) -> std::io::Result<T> {
    retry_once_on_transient(
        attempt,
        |e| is_transient_os_code(e.raw_os_error()),
        RETRY_DELAY,
    )
}

/// Reads the whole vault file, refusing an absurd size before allocating it.
///
/// # Errors
/// Returns an error if the file is oversized or cannot be read.
fn read_vault(path: &Path) -> Result<Vec<u8>, String> {
    if let Ok(meta) = std::fs::metadata(path) {
        if meta.len() > format::MAX_VAULT_FILE_BYTES {
            return Err("vault file is implausibly large".to_string());
        }
    }
    retry_once_on_share_violation(|| std::fs::read(path))
        .map_err(|e| format!("cannot read vault file: {e}"))
}

// ── Public API ────────────────────────────────────────────────────────────────

/// Reads the attempt state out of a vault file's bytes.
///
/// Never fails. A vault with no trailer, a trailer whose tag does not verify
/// (a different vault, a different TPM, a corrupt file), or bytes that are not
/// a container at all, all yield the zero state — a damaged counter must not be
/// able to lock the owner out of their own vault.
fn state_from_bytes(bytes: &[u8], key: &TrailerKey<'_>) -> AttemptState {
    let Ok(base) = trailer_offset(bytes) else {
        return AttemptState::default();
    };
    if bytes.len() != base + COUNTER_TRAILER_LEN {
        return AttemptState::default();
    }
    let Ok(buf) = <[u8; COUNTER_TRAILER_LEN]>::try_from(&bytes[base..]) else {
        return AttemptState::default();
    };
    decode_trailer(&buf, key).unwrap_or_default()
}

/// Reads the attempt state from the vault file at `path`.
///
/// A missing file yields the zero state, as does anything the trailer rules
/// above reject.
///
/// # Errors
/// Returns an error only if the file exists but cannot be read.
pub fn read_state(path: &Path, key: &TrailerKey<'_>) -> Result<AttemptState, String> {
    if !path.exists() {
        return Ok(AttemptState::default());
    }
    Ok(state_from_bytes(&read_vault(path)?, key))
}

/// Why a failed attempt could not be written to the vault's trailer.
///
/// Two outcomes, and they were one until this split. Collapsing them told a
/// user whose vault file had been left unparseable — by an interrupted save,
/// say — to "restore write access to the vault file", which is advice about a
/// problem they do not have, pointing away from the one they do.
#[derive(Debug)]
pub enum ChargeFailure {
    /// The file exists but is not a readable container, so it has no trailer
    /// position to write to. Nothing is wrong with the file's permissions.
    NotAContainer,
    /// The trailer position is known and the read or the write did not land:
    /// a read-only file, a denied ACL, a full disk, a sharing violation that
    /// outlasted the one retry.
    Io(String),
}

impl std::fmt::Display for ChargeFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotAContainer => f.write_str("the vault file is not a readable container"),
            Self::Io(e) => f.write_str(e),
        }
    }
}

/// Increments the failure count, stamps it with the current time, writes it
/// into the vault file's trailer, and returns the new state.
///
/// The write seeks to the end of the body and lands exactly
/// [`COUNTER_TRAILER_LEN`] bytes there, replacing any trailer already present.
/// Nothing before that offset is touched, so the header and the ciphertext are
/// bit-identical afterwards.
///
/// The read and the open are each retried once on a Windows sharing or lock
/// violation — see [`retry_once_on_share_violation`]. SECURITY: the retry makes
/// no guess cheaper. It sits *inside* the charge, so either the trailer is
/// written and the attempt is counted, or the caller is told it was not and
/// prices the attempt accordingly; there is no path on which the retry turns a
/// failed charge into a free one.
///
/// # Errors
/// Returns [`ChargeFailure::NotAContainer`] if the file is not a vault
/// container, and [`ChargeFailure::Io`] if it cannot be read or written.
pub fn increment(path: &Path, key: &TrailerKey<'_>) -> Result<AttemptState, ChargeFailure> {
    let bytes = read_vault(path).map_err(ChargeFailure::Io)?;
    let base = trailer_offset(&bytes).map_err(|_| ChargeFailure::NotAContainer)?;
    let previous = state_from_bytes(&bytes, key);
    drop(bytes);

    let state = AttemptState {
        count: previous.count.saturating_add(1),
        last_fail_at: now_unix(),
    };
    let buf = encode_trailer(state, key).map_err(ChargeFailure::Io)?;

    write_trailer_at(path, base, &buf).map_err(ChargeFailure::Io)?;

    Ok(state)
}

/// Writes `buf` as the trailer of the vault at `path`, whose body ends at
/// `base`, and truncates anything past it.
///
/// The write half of [`increment`], split out so that putting a trailer back —
/// [`ChargedAttempt::give_back`] — lands the same bytes in the same place by the
/// same route, rather than by a second copy of this that could drift from it.
///
/// # Errors
/// Returns the message for [`ChargeFailure::Io`] if the file cannot be opened,
/// sought, written, truncated or flushed.
fn write_trailer_at(
    path: &Path,
    base: usize,
    buf: &[u8; COUNTER_TRAILER_LEN],
) -> Result<(), String> {
    let base = u64::try_from(base).map_err(|_| "vault body length out of range".to_string())?;
    let mut file =
        retry_once_on_share_violation(|| std::fs::OpenOptions::new().write(true).open(path))
            .map_err(|e| format!("cannot open vault file: {e}"))?;
    file.seek(SeekFrom::Start(base))
        .map_err(|e| format!("cannot seek vault file: {e}"))?;
    file.write_all(buf)
        .map_err(|e| format!("cannot write counter trailer: {e}"))?;
    // Anything past the trailer is not ours and cannot be authenticated; a file
    // that somehow carries more is trimmed back to the one layout this reads.
    file.set_len(base + COUNTER_TRAILER_LEN as u64)
        .map_err(|e| format!("cannot truncate vault file: {e}"))?;
    file.sync_all()
        .map_err(|e| format!("fsync vault file failed: {e}"))?;
    Ok(())
}

/// One charged attempt: the state the charge wrote, and the trailer it replaced.
///
/// WHY THE SECOND HALF EXISTS. The charge is taken before the password is
/// verified, so an outcome that turns out not to be a guess has to put the
/// counter back. There are two ways to put it back and they are not the same:
///
/// * [`reset`] removes the trailer, which clears the count as a correct password
///   does. That is right for every failure the password is not in question for —
///   a hardware binding, a container this build cannot read — because none of
///   them leaves the count with a subject.
/// * [`ChargedAttempt::give_back`] restores **exactly** what was there. That is
///   what [`crate::vault::error::UnlockFailure::DamagedBody`] needs: the
///   password is proven, so this attempt is not charged, but the failures counted
///   before it are not thereby proved innocent and a delay already earned is
///   still owed.
///
/// Restoring means the *bytes*, not a reconstruction of them. `count - 1` would
/// be right and `last_fail_at` would not: the charge overwrote it with the
/// current time, and re-stamping it would leave a proven password serving a
/// fresh eight hours on the next launch — G-08's own harm, through the back
/// door. The 44 bytes that were there are already authenticated under the same
/// key, so putting them back needs no key at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChargedAttempt {
    /// The state the charge wrote: what the throttle prices this attempt at.
    pub state: AttemptState,
    replaced: Replaced,
}

/// What a charge overwrote at the trailer position.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Replaced {
    /// The file ended after its body: it carried no trailer, and a file that
    /// carries none reads as the zero state.
    Nothing,
    /// These 44 bytes, verbatim and still tagged.
    Trailer([u8; COUNTER_TRAILER_LEN]),
}

impl ChargedAttempt {
    /// Records that `state` was charged against a vault whose bytes, as they
    /// stood *before* the charge, are `before`.
    ///
    /// `before` is the copy the caller already read to find the vault's UUID, so
    /// this costs no I/O. Anything that is not a trailer at the trailer position
    /// — no trailer, a short file, a file that is not a container — is
    /// [`Replaced::Nothing`], which gives back by truncating: the same thing
    /// [`reset`] does, and the same bytes the file had.
    #[must_use]
    pub fn new(state: AttemptState, before: &[u8]) -> Self {
        let replaced = match trailer_offset(before) {
            Ok(base) if before.len() == base + COUNTER_TRAILER_LEN => {
                match <[u8; COUNTER_TRAILER_LEN]>::try_from(&before[base..]) {
                    Ok(buf) => Replaced::Trailer(buf),
                    Err(_) => Replaced::Nothing,
                }
            }
            _ => Replaced::Nothing,
        };
        Self { state, replaced }
    }

    /// Puts the trailer back exactly as it stood before this charge.
    ///
    /// The file is left byte for byte as it was: the 44 bytes that were there,
    /// or no trailer at all where there was none. Nothing before the trailer
    /// position is touched, so the header and the ciphertext are bit-identical
    /// either way.
    ///
    /// # Errors
    /// Returns an error if the file cannot be read, is not a container, or
    /// cannot be written. The count then stands one higher than it should, which
    /// the caller reports rather than hides.
    pub fn give_back(&self, path: &Path) -> Result<(), String> {
        if !path.exists() {
            return Ok(());
        }
        let bytes = read_vault(path)?;
        let base = trailer_offset(&bytes).map_err(|e| e.to_string())?;
        drop(bytes);
        match &self.replaced {
            Replaced::Trailer(buf) => write_trailer_at(path, base, buf),
            Replaced::Nothing => truncate_to(path, base),
        }
    }
}

/// The lowest failure count that earns the longest delay in the schedule.
///
/// Used as the penalty when an attempt cannot be charged to the trailer: if the
/// count cannot be made to survive a relaunch, the session it happened in at
/// least prices the guess at the schedule's ceiling.
pub const MAX_DELAY_TIER: u32 = 16;

/// What the user is told when a failed attempt cannot be recorded because the
/// vault file cannot be written.
///
/// Names the cause and the remedy. The alternative — a silent free guess — is
/// the bug this message exists to replace, and a user whose vault file has
/// genuinely lost write access needs to be told that is what happened rather
/// than being shown "Wrong password" for a password that was right.
pub const ERR_UNCHARGEABLE: &str = "The vault file cannot be written, so this attempt cannot \
                                    be recorded. Restore write access to the vault file, then \
                                    try again.";

/// What the user is told when the vault file is not a readable container.
///
/// Deliberately **not** phrased as a throttling message. This case used to
/// share [`ERR_UNCHARGEABLE`], which told a user whose vault file was damaged
/// or half-written to go and fix its permissions — sending them to look at an
/// ACL that was never the problem. The file is intact on disk and its
/// permissions are fine; what is wrong is its contents, and the way back is a
/// backup, not a `chmod`.
pub const ERR_NOT_A_CONTAINER: &str = "The vault file is damaged: it is not a readable \
                                       AgamemLock vault. Restore from a backup to recover it.";

/// What charging one failed password attempt against a vault achieved.
///
/// SECURITY: the three cases exist because two of them used to be one. Both
/// call sites wrote `increment(..).ok()` and fell back to an in-memory `+1`
/// whenever the write did not land — which is right for a vault that does not
/// exist yet, and a throttle bypass for one that does. `App::new` seeds the
/// counter purely from the trailer, so an in-memory count is gone on the next
/// launch: making the vault file read-only turned every charge into a no-op and
/// bought unlimited guesses through the UI, for the price of an `attrib +R` and
/// without deleting the file the throttle exists to protect.
pub enum Charge {
    /// The trailer is on disk. The schedule survives a relaunch.
    Persisted(AttemptState),
    /// There is no vault file, so there is no trailer to write — a first run,
    /// or a vault that was never created. Counting this one in memory bypasses
    /// nothing, because there is nothing on disk yet to guess at.
    NoVaultFile,
    /// A vault file exists and its trailer could not be written. The attempt
    /// cannot be accounted for, so the caller must not price it as a cheap one.
    Unwritable(String),
    /// A file exists at the vault path but is not a readable container, so
    /// there is no trailer position to write to.
    ///
    /// Split out of [`Self::Unwritable`] because the two need different advice:
    /// this one is not about write access at all. The attempt still cannot be
    /// accounted for, so callers must price it exactly as they price
    /// `Unwritable` — only the message differs.
    NotAContainer,
}

/// Charges one failed attempt against the vault at `path`, reporting which of
/// the outcomes in [`Charge`] occurred.
///
/// SECURITY — *whether* to call this at all is decided one level up, by
/// [`crate::vault::error::UnlockFailure::charge_effect`]: only a genuine
/// authentication failure is a guess, and only a guess may be charged. This
/// function assumes that decision has already been made and simply records it.
///
/// It is called *before* the outcome is known, so the same rule decides what
/// becomes of the charge afterwards: [`reset`] clears it, and
/// [`ChargedAttempt::give_back`] puts back the trailer it replaced.
///
/// The whole of the rule lives here so that the lock screen and the restore
/// dialog cannot drift apart on it again.
pub fn charge(path: &Path, key: &TrailerKey<'_>) -> Charge {
    if !path.exists() {
        return Charge::NoVaultFile;
    }
    match increment(path, key) {
        Ok(state) => Charge::Persisted(state),
        Err(ChargeFailure::NotAContainer) => Charge::NotAContainer,
        Err(ChargeFailure::Io(e)) => Charge::Unwritable(e),
    }
}

/// The trailer a file starts life with: no failures, no timestamp, tagged.
///
/// A backup carries one from the moment it is written — see
/// [`crate::backup::restore::backup_vault`]. Functionally it is the same as
/// carrying none, because [`read_state`] reads an absent trailer as the zero
/// state too; what it buys is a uniform layout, so every backup this
/// application writes is `HEADER_LEN + body_len() + COUNTER_TRAILER_LEN` and a
/// reader never has to ask which of the two shapes it has.
///
/// The key is the caller's, and for a backup it is the vault UUID alone: a
/// backup is re-encrypted **unbound** (§4.7 of the reference), so there is no
/// sealed supplement to mix in and no machine it could be unsealed on.
///
/// # Errors
/// Returns an error only if the HMAC cannot be keyed, which needs a key length
/// `Hmac` rejects.
pub fn initial_trailer(key: &TrailerKey<'_>) -> Result<[u8; COUNTER_TRAILER_LEN], String> {
    encode_trailer(AttemptState::default(), key)
}

/// Resets the failure count by removing the trailer: truncates the vault file
/// back to `HEADER_LEN + body_len`.
///
/// Called after a correct password. A vault with no trailer reads as the zero
/// state, so removing it *is* the reset.
///
/// This is the *clearing* way to give a charge back, and it is not the only one:
/// [`ChargedAttempt::give_back`] puts back what was there instead, for the
/// failure that is not a guess and is no evidence about the guesses before it.
///
/// # Errors
/// Returns an error if the vault file cannot be read, is not a container, or
/// cannot be truncated.
pub fn reset(path: &Path) -> Result<(), String> {
    if !path.exists() {
        return Ok(());
    }
    let bytes = read_vault(path)?;
    let base = trailer_offset(&bytes).map_err(|e| e.to_string())?;
    drop(bytes);
    truncate_to(path, base)
}

// ── The machine-local Restore counter ────────────────────────────────────────
//
// ## The problem it closes
//
// The trailer above lives inside the file it prices guesses at, which is right
// for the live vault — there is one of it, in a directory the application owns
// — and was a bypass for a backup, which is a file the attacker holds. Copy
// `backup.agamemlock` ten times before making any attempt and each copy carries
// its own trailer: exhaust the lockout on the first and switch to the second,
// which is pristine. Ten copies, ten attempt budgets, and the cost of making
// them is one `copy` command.
//
// **The UUID is identical in every copy.** That is the property the fix rests
// on. Key the state on the vault UUID and put it somewhere no copy of the file
// can carry, and the ten budgets collapse back into one.
//
// ## What is stored, and where
//
// `HKCU\Software\AgamemLock\RestoreAttempts`, one DPAPI-protected value per
// vault UUID. The registry, the DPAPI call and the machine identifier are all
// `platform::machine_store`'s business; this module asks it for bytes and never
// learns that a registry exists. **No file is created anywhere**, so the vault
// directory is byte-for-byte what it was.
//
// The plaintext inside the blob is [`encode_state`]'s 44 bytes — the same
// `count` ‖ `last_fail_at` ‖ HMAC-SHA256 layout, in the same order, through the
// same encoder — under a different domain separator and a different key.
//
// The middle field is `last_fail_at`, not a lockout end. It was tempting to
// store the moment the lockout expires, and it would have been wrong: the
// expiry is `last_fail_at + delay_secs(count)`, so storing it would put a
// second copy of the schedule in the file format, where it could disagree with
// [`delay_secs`]. One schedule, one anchor, one [`AttemptState::remaining_delay`].
//
// ## How it is keyed
//
// `vault_uuid ‖ machine_identifier`. The UUID is what makes every copy of one
// backup resolve to one entry. The machine identifier is what stops an entry
// being lifted out of one machine's hive and replayed into another's, which a
// UUID-only key could not tell from a genuine entry. Neither is a secret and
// neither is claimed to be: DPAPI provides the confidentiality, and §3.8 of the
// reference states the boundary plainly.
//
// ## This is not the live vault's counter, and cannot reach it
//
// A different registry namespace from a file, keyed differently, under a
// different domain separator. There is no argument to any function here that
// could name `vault.agamemlock`, so the boundary F-02 established — the Restore
// path may not read or write the live vault's count — is structural here rather
// than a check that could be forgotten.

/// Domain separator for the machine-local entry's tag.
///
/// Deliberately not [`TRAILER_V1`]: the machine-local key *begins* with the
/// same sixteen UUID bytes the trailer is keyed by, so without a separate
/// domain a 44-byte block from one could be made to verify as the other.
const MACHINE_V1: u8 = 0x04;

/// The keying material for a vault's machine-local Restore entry.
struct MachineKey<'a> {
    vault_uuid: &'a [u8; 16],
    machine_id: &'a [u8],
}

impl MachineKey<'_> {
    /// `vault_uuid ‖ machine_identifier`.
    ///
    /// [`Zeroizing`] for the same reason [`TrailerKey::material`] is: it is a
    /// second copy of material the caller also holds.
    fn material(&self) -> Zeroizing<Vec<u8>> {
        let mut key = Vec::with_capacity(16 + self.machine_id.len());
        key.extend_from_slice(self.vault_uuid);
        key.extend_from_slice(self.machine_id);
        Zeroizing::new(key)
    }
}

/// The registry value name a vault's entry is stored under: its UUID in
/// lower-case hex.
///
/// Every copy of one backup carries one UUID, so every copy resolves to this
/// one name. That sentence is the whole feature.
fn machine_entry_name(vault_uuid: &[u8; 16]) -> String {
    hex::encode(vault_uuid)
}

/// What the machine-local store says about a vault.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MachineState {
    /// No entry. This machine has never had a failed Restore attempt against
    /// this vault.
    ///
    /// **Zero attempts, not locked**, and that is not a concession — it is the
    /// correct answer. A backup opened on a new PC, or after a Windows
    /// reinstall, has no entry here and is a legitimate restore. Penalising it
    /// would make the feature punish exactly the case a backup exists for.
    Fresh,
    /// A verified entry.
    Counted(AttemptState),
    /// An entry is there and could not be verified: DPAPI refused it, its tag
    /// does not match, or it is not 44 bytes.
    ///
    /// See [`MachineState::as_state`] for what this costs and why.
    Tampered,
}

impl MachineState {
    /// The attempt state this reads as, with the tamper policy applied.
    ///
    /// ## The tamper policy: fail **closed**, and why it differs from the
    /// trailer's
    ///
    /// The vault trailer fails *open* — a tag that will not verify reads as
    /// zero — because it lives inside the artifact being protected and a
    /// damaged trailer must never be able to lock an owner out of their own
    /// vault. Neither half of that reasoning transfers here:
    ///
    /// * **The registry entry is not the protected artifact.** Nothing is lost
    ///   by refusing to trust it. Destroying it destroys no vault, no backup
    ///   and no note; the owner's data is untouched either way.
    /// * **DPAPI is already the integrity check on the ciphertext.** A flipped
    ///   bit makes `CryptUnprotectData` fail rather than hand back corrupted
    ///   plaintext. So a blob that *decrypts* and then fails its own HMAC was
    ///   written by something that could call `CryptProtectData` as this user
    ///   and chose to put the wrong contents in it. That is not bit rot.
    ///
    /// So damage here is treated as hostile and priced at the schedule's
    /// ceiling. The two damage kinds — DPAPI refusing, and the tag failing —
    /// get the **same** answer deliberately: splitting them would mean
    /// reasoning about which of two attacker-reachable states is the more
    /// innocent, and there is no honest basis for that distinction.
    ///
    /// `last_fail_at` is `0`, which [`AttemptState::remaining_delay`] already
    /// defines as "no time was recorded, so owe the whole tier". The lockout
    /// is therefore the full eight hours, recomputed from now on each read,
    /// until the entry is replaced — which the next [`charge_machine`] does,
    /// and which a correct password removes outright through [`reset_machine`].
    /// So the penalty is recoverable through the ordinary flow rather than
    /// permanent, without this read path ever writing anything.
    ///
    /// **What this does not claim.** An attacker who can write this user's
    /// `HKCU` can also simply *delete* the value, and a deleted value is
    /// [`Self::Fresh`] by the rule above — which is not negotiable, because it
    /// is the new-PC case. Failing closed on damage therefore buys strictly
    /// less than it looks like it buys, and `ARCHITECTURE.md` §6.2 on the
    /// machine-local Restore attempt counter says so rather than implying
    /// otherwise. What it does buy is that damage short of a
    /// clean delete — a partial overwrite, a substituted blob, a hive restored
    /// from elsewhere — is not a free reset.
    #[must_use]
    pub fn as_state(self) -> AttemptState {
        match self {
            Self::Fresh => AttemptState::default(),
            Self::Counted(state) => state,
            Self::Tampered => AttemptState {
                count: MAX_DELAY_TIER,
                last_fail_at: 0,
            },
        }
    }
}

/// What charging one failed attempt to the machine-local store achieved.
///
/// The two arms of [`Charge`] that cannot happen here are absent rather than
/// unreachable: there is no file, so there is no "no vault file" and no "not a
/// container".
#[derive(Debug)]
pub enum MachineCharge {
    /// The new count is in the registry and survives a relaunch, a reboot, and
    /// every copy of the backup the attacker makes next.
    Persisted(AttemptState),
    /// It could not be written — the store refused, or this machine has no
    /// stable identifier to key it with. The attempt cannot be accounted for,
    /// so the caller must not price it as a cheap one. Same rule, same
    /// ceiling, as [`Charge::Unwritable`].
    Unwritable(String),
}

/// What the machine-local store says about the vault `vault_uuid`.
///
/// Never fails: every way of not getting an answer is one of the three
/// [`MachineState`] arms, each of which the caller has a rule for.
#[must_use]
pub fn read_machine_state(vault_uuid: &[u8; 16]) -> MachineState {
    use crate::platform::machine_store::{self, Read};

    // No stable identifier means nothing here can be keyed — not to verify and
    // not to write. There is no evidence of any attempt in that, so it reads as
    // fresh; the *charge* is what refuses, and prices the guess at the ceiling.
    let Some(machine_id) = machine_store::machine_id() else {
        return MachineState::Fresh;
    };

    let stored = match machine_store::read_restore_attempt(&machine_entry_name(vault_uuid)) {
        Read::Absent => return MachineState::Fresh,
        Read::Unreadable(_) => return MachineState::Tampered,
        Read::Present(bytes) => bytes,
    };

    let Ok(buf) = <[u8; COUNTER_TRAILER_LEN]>::try_from(&stored[..]) else {
        return MachineState::Tampered;
    };
    let key = MachineKey {
        vault_uuid,
        machine_id: &machine_id,
    };
    match decode_state(MACHINE_V1, &buf, &key.material()) {
        Ok(state) => MachineState::Counted(state),
        Err(_) => MachineState::Tampered,
    }
}

/// Charges one failed Restore attempt to the machine-local store.
///
/// The count comes back from the store, not from a local `+= 1`: the entry is
/// the authority, and a second copy of the backup opened in a second window
/// must see the first one's guesses.
///
/// A [`MachineState::Tampered`] entry is charged **from the ceiling**, so a
/// damaged entry cannot be used to re-enter the schedule at tier one.
#[must_use]
pub fn charge_machine(vault_uuid: &[u8; 16]) -> MachineCharge {
    use crate::platform::machine_store;

    let Some(machine_id) = machine_store::machine_id() else {
        return MachineCharge::Unwritable(
            "this machine has no stable identifier to key the counter with".to_string(),
        );
    };

    let previous = match read_machine_state(vault_uuid) {
        MachineState::Fresh => 0,
        MachineState::Counted(state) => state.count,
        MachineState::Tampered => MAX_DELAY_TIER,
    };

    let state = AttemptState {
        count: previous.saturating_add(1),
        last_fail_at: now_unix(),
    };
    let key = MachineKey {
        vault_uuid,
        machine_id: &machine_id,
    };
    let buf = match encode_state(MACHINE_V1, state, &key.material()) {
        Ok(buf) => buf,
        Err(e) => return MachineCharge::Unwritable(e),
    };

    match machine_store::write_restore_attempt(&machine_entry_name(vault_uuid), &buf) {
        Ok(()) => MachineCharge::Persisted(state),
        Err(e) => MachineCharge::Unwritable(e),
    }
}

/// Removes the machine-local entry for `vault_uuid`.
///
/// The machine-local half of the refund [`reset`] performs on the trailer, and
/// called from the same place for the same reason: the charge is taken before
/// the password is known to be wrong, so a password that opens the backup has
/// to get it back.
///
/// # Errors
/// Returns a message if an entry exists and will not delete.
pub fn reset_machine(vault_uuid: &[u8; 16]) -> Result<(), String> {
    crate::platform::machine_store::remove_restore_attempt(&machine_entry_name(vault_uuid))
}

/// Cuts the vault file at `path` back to `base` bytes, if it is longer.
///
/// The removal half of [`reset`], split out so that giving a charge back to a
/// file that carried no trailer — [`ChargedAttempt::give_back`] — leaves the
/// same file `reset` would, by the same route.
///
/// `BUG-30`: the open is retried once on a sharing violation, as the charge's
/// own is. This runs right after a read of the whole file and a derivation, so a
/// scanner still holding the file is the likeliest thing in its way, and
/// without the retry a correct password left its own charge standing.
///
/// # Errors
/// Returns an error if the file cannot be opened, measured, truncated or
/// flushed.
fn truncate_to(path: &Path, base: usize) -> Result<(), String> {
    let base = u64::try_from(base).map_err(|_| "vault body length out of range".to_string())?;
    let file = retry_once_on_share_violation(|| std::fs::OpenOptions::new().write(true).open(path))
        .map_err(|e| format!("cannot open vault file: {e}"))?;
    if file
        .metadata()
        .map_err(|e| format!("cannot stat vault file: {e}"))?
        .len()
        > base
    {
        file.set_len(base)
            .map_err(|e| format!("cannot truncate vault file: {e}"))?;
        file.sync_all()
            .map_err(|e| format!("fsync vault file failed: {e}"))?;
    }
    Ok(())
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    use crate::vault::format::{build_header, HeaderFields, TpmHeaderFields};

    const UUID: [u8; 16] = [0xABu8; 16];
    const SUPPLEMENT: [u8; 32] = [0x5Au8; 32];
    const SALT: [u8; 32] = [0x11u8; 32];
    const NONCE: [u8; 24] = [0x22u8; 24];
    const TPM_KEY_NAME: &str = "12345678-1234-1234-1234-123456789abc";
    const REAL_CT_LEN: usize = 64;

    fn state(count: u32, last_fail_at: i64) -> AttemptState {
        AttemptState {
            count,
            last_fail_at,
        }
    }

    fn plain_key() -> TrailerKey<'static> {
        TrailerKey {
            vault_uuid: &UUID,
            tpm_supplement: None,
        }
    }

    fn tpm_key() -> TrailerKey<'static> {
        TrailerKey {
            vault_uuid: &UUID,
            tpm_supplement: Some(&SUPPLEMENT),
        }
    }

    fn tmp_dir(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "agamemlock_test_trailer_{label}_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// The smallest byte sequence `parse_header` accepts: a real header built by
    /// the one builder, followed by a body of exactly the declared size.
    ///
    /// The body is filler — nothing here decrypts anything. What matters is that
    /// the file has the shape the trailer code measures against, produced by the
    /// same function that writes real vaults, so a change to the header layout
    /// breaks these tests rather than silently passing them.
    fn synthetic_vault(tpm: bool) -> Vec<u8> {
        let blob = [0xBBu8; 256];
        let header = build_header(
            &HeaderFields {
                vault_uuid: &UUID,
                vault_name: None,
                real_salt: &SALT,
                real_nonce: &NONCE,
                real_ct_len: REAL_CT_LEN,
                kdf: crate::crypto::kdf::KdfParams::DEFAULT,
                recovery_code_required: false,
                tpm: tpm.then_some(TpmHeaderFields {
                    key_name: TPM_KEY_NAME,
                    blob: &blob,
                }),
            },
            b"header-hmac-key",
        )
        .unwrap();

        // One block, bound or not: the TPM binding is header fields, never a
        // second body.
        let mut bytes = header.to_vec();
        bytes.extend(std::iter::repeat_n(0xCDu8, REAL_CT_LEN));
        bytes
    }

    fn write_vault(dir: &Path, tpm: bool) -> PathBuf {
        let path = dir.join("vault.agamemlock");
        std::fs::write(&path, synthetic_vault(tpm)).unwrap();
        path
    }

    fn base_of(path: &Path) -> usize {
        let bytes = std::fs::read(path).unwrap();
        trailer_offset(&bytes).unwrap()
    }

    fn file_len(path: &Path) -> usize {
        usize::try_from(std::fs::metadata(path).unwrap().len()).unwrap()
    }

    // ── delay_secs ────────────────────────────────────────────────────────────

    #[test]
    fn delay_zero_on_no_failures() {
        assert_eq!(delay_secs(0), 0);
    }

    #[test]
    fn the_first_failure_costs_two_seconds() {
        assert_eq!(delay_secs(1), 2);
    }

    #[test]
    fn failures_two_to_ten_cost_one_second_more_each() {
        // 2 s, 3 s, … 11 s: the cheap tier, one second steeper per failure.
        for n in 2u32..=10 {
            assert_eq!(
                delay_secs(n),
                delay_secs(n - 1) + 1,
                "failure {n} must cost one second more than failure {}",
                n - 1
            );
        }
        assert_eq!(delay_secs(10), 11);
    }

    #[test]
    fn failures_eleven_to_fifteen_cost_ten_minutes_each() {
        for n in 11u32..=15 {
            assert_eq!(delay_secs(n), 600, "failure {n} must cost 600 s");
        }
    }

    #[test]
    fn the_sixteenth_failure_costs_eight_hours() {
        assert_eq!(delay_secs(16), 28_800);
    }

    #[test]
    fn max_delay_tier_is_the_first_eight_hour_failure() {
        assert_eq!(delay_secs(MAX_DELAY_TIER), 28_800);
        assert!(delay_secs(MAX_DELAY_TIER - 1) < 28_800);
    }

    #[test]
    fn an_absurd_failure_count_still_costs_eight_hours() {
        // Saturating arithmetic parks a runaway counter at `u32::MAX`; the
        // schedule must answer for that value rather than wrapping or panicking.
        assert_eq!(delay_secs(u32::MAX), 28_800);
    }

    #[test]
    fn delay_schedule_is_monotone() {
        let delays: Vec<u64> = (0..=64).map(delay_secs).collect();
        for window in delays.windows(2) {
            assert!(window[1] >= window[0], "delay at n+1 must be >= delay at n");
        }
    }

    #[test]
    fn delay_schedule_is_bounded_by_eight_hours() {
        for n in MAX_DELAY_TIER..=200 {
            assert_eq!(delay_secs(n), 28_800, "delay at n>={n} must be 28800s");
        }
    }

    // ── remaining_delay ───────────────────────────────────────────────────────

    #[test]
    fn no_failures_means_no_delay() {
        assert_eq!(
            state(0, 1_700_000_000).remaining_delay(1_700_000_000),
            Duration::ZERO
        );
    }

    #[test]
    fn delay_counts_down_from_the_recorded_failure() {
        let s = state(3, 1_700_000_000); // 4 s schedule
        assert_eq!(s.remaining_delay(1_700_000_000), Duration::from_secs(4));
        assert_eq!(s.remaining_delay(1_700_000_003), Duration::from_secs(1));
        assert_eq!(s.remaining_delay(1_700_000_004), Duration::ZERO);
        assert_eq!(s.remaining_delay(1_700_000_999), Duration::ZERO);
    }

    #[test]
    fn restart_during_the_delay_does_not_clear_it() {
        // The whole point of persisting the timestamp: a relaunch two seconds
        // into a ten-minute penalty still owes 598 seconds.
        let s = state(11, 1_700_000_000);
        assert_eq!(s.remaining_delay(1_700_000_002), Duration::from_secs(598));
    }

    /// The short tier resumes across a relaunch on exactly the same terms as the
    /// long ones, at each failure's own length.
    ///
    /// Pinned separately because the short tier is the only one short enough
    /// that a relaunch could plausibly outlast it: one second in, all but one
    /// second is still owed, and the wait is over at exactly the failure's own
    /// delay after it and not before.
    #[test]
    fn the_short_tier_resumes_after_a_relaunch() {
        for count in 1u32..=10 {
            let s = state(count, 1_700_000_000);
            let owed = delay_secs(count);
            assert_eq!(
                s.remaining_delay(1_700_000_000),
                Duration::from_secs(owed),
                "failure {count}: nothing elapsed, so the whole delay is owed"
            );
            assert_eq!(
                s.remaining_delay(1_700_000_001),
                Duration::from_secs(owed - 1),
                "failure {count}: one second in, the rest is still owed"
            );
            assert_eq!(
                s.remaining_delay(1_700_000_000 + i64::try_from(owed).unwrap()),
                Duration::ZERO,
                "failure {count}: the delay is served at {owed} seconds"
            );
        }
    }

    /// …and on the short tier a clock moved backwards, or a timestamp that was
    /// never recorded, still costs the failure's full delay rather than nothing.
    ///
    /// The long tiers have had this pinned since the timestamp was persisted;
    /// the tier that changed length needs it too, because "the full delay" is
    /// now a different number.
    #[test]
    fn the_short_tier_charges_in_full_for_an_unusable_timestamp() {
        for count in 1u32..=10 {
            let owed = Duration::from_secs(delay_secs(count));
            // A failure recorded in the future: the system clock moved back, or
            // the trailer was edited.
            assert_eq!(
                state(count, 1_700_000_000).remaining_delay(1_600_000_000),
                owed,
                "failure {count}: a clock moved backwards shortened the wait"
            );
            // No time recorded at all.
            assert_eq!(
                state(count, 0).remaining_delay(1_700_000_000),
                owed,
                "failure {count}: a missing timestamp bought a free guess"
            );
        }
    }

    /// The delay schedule is specified in seconds — `delay_secs` returns
    /// seconds, and so is the trailer's timestamp arithmetic —
    /// so these two assertions name the seconds the schedule promises.
    /// `clippy::duration_suboptimal_units` would have them read `from_hours(8)`
    /// and `from_mins(10)`, which is the same quantity spelled in a unit the
    /// code under test never uses.
    #[test]
    #[allow(clippy::duration_suboptimal_units)]
    fn clock_moved_backwards_yields_the_full_delay() {
        let s = state(16, 1_700_000_000); // 8 h schedule
        assert_eq!(
            s.remaining_delay(1_600_000_000),
            Duration::from_secs(28_800)
        );
    }

    #[test]
    #[allow(clippy::duration_suboptimal_units)]
    fn missing_timestamp_yields_the_full_delay() {
        let s = state(15, 0);
        assert_eq!(s.remaining_delay(1_700_000_000), Duration::from_secs(600));
    }

    // ── encode / decode roundtrip ─────────────────────────────────────────────

    #[test]
    fn encode_decode_roundtrip_zero() {
        let buf = encode_trailer(state(0, 0), &plain_key()).unwrap();
        assert_eq!(decode_trailer(&buf, &plain_key()).unwrap(), state(0, 0));
    }

    #[test]
    fn encode_decode_roundtrip_max() {
        let s = state(u32::MAX, i64::MAX);
        let buf = encode_trailer(s, &plain_key()).unwrap();
        assert_eq!(decode_trailer(&buf, &plain_key()).unwrap(), s);
    }

    #[test]
    fn the_encoded_trailer_is_exactly_44_bytes_in_the_documented_layout() {
        let buf = encode_trailer(state(7, 1_700_000_000), &plain_key()).unwrap();
        assert_eq!(buf.len(), COUNTER_TRAILER_LEN);
        assert_eq!(&buf[0..4], &7u32.to_le_bytes());
        assert_eq!(&buf[4..12], &1_700_000_000i64.to_le_bytes());
    }

    #[test]
    fn wrong_uuid_fails_hmac() {
        let buf = encode_trailer(state(5, 100), &plain_key()).unwrap();
        let other = [0x00u8; 16];
        let wrong = TrailerKey {
            vault_uuid: &other,
            tpm_supplement: None,
        };
        assert!(decode_trailer(&buf, &wrong).is_err());
    }

    #[test]
    fn tampered_count_fails_hmac() {
        let mut buf = encode_trailer(state(5, 100), &plain_key()).unwrap();
        buf[0] ^= 0x01;
        assert!(decode_trailer(&buf, &plain_key()).is_err());
    }

    #[test]
    fn tampered_timestamp_fails_hmac() {
        let mut buf = encode_trailer(state(5, 100), &plain_key()).unwrap();
        buf[4] ^= 0x01;
        assert!(
            decode_trailer(&buf, &plain_key()).is_err(),
            "the timestamp must be covered by the tag, or the delay is forgeable"
        );
    }

    // ── TPM keying ────────────────────────────────────────────────────────────

    #[test]
    fn the_tpm_supplement_changes_the_tag() {
        let plain = encode_trailer(state(3, 100), &plain_key()).unwrap();
        let bound = encode_trailer(state(3, 100), &tpm_key()).unwrap();
        assert_eq!(plain[0..12], bound[0..12], "the fields are the same");
        assert_ne!(plain[12..44], bound[12..44], "the tags must not be");
    }

    #[test]
    fn a_tpm_keyed_trailer_does_not_verify_without_the_supplement() {
        // The point of requirement 2: an attacker who copies the vault to
        // another machine cannot forge a trailer, because they cannot produce
        // the supplement the tag is keyed with.
        let buf = encode_trailer(state(4, 100), &tpm_key()).unwrap();
        assert!(decode_trailer(&buf, &plain_key()).is_err());
        assert_eq!(decode_trailer(&buf, &tpm_key()).unwrap(), state(4, 100));
    }

    /// C-1: pins the boundary the module docs state, in both directions.
    ///
    /// The trailer key for a plain vault is `vault_uuid` alone, and the UUID is
    /// stored unencrypted at header bytes `9..25` — so everything needed to
    /// forge a trailer travels inside the file being defended. Mixing in the
    /// TPM supplement, which is not in the file, is what removes that. The test
    /// asserts the weakness as well as the strength: a "fix" that quietly
    /// changed the plain keying would break the first half and should, because
    /// the format would no longer be the one the docs describe.
    #[test]
    fn a_plain_trailer_is_forgeable_from_the_public_uuid_but_a_bound_one_is_not() {
        // Everything the attacker has: the vault file, hence the UUID.
        let from_the_file_alone = TrailerKey {
            vault_uuid: &UUID,
            tpm_supplement: None,
        };
        let forged = encode_trailer(state(0, 0), &from_the_file_alone).unwrap();

        assert_eq!(
            decode_trailer(&forged, &plain_key()).unwrap(),
            state(0, 0),
            "a plain vault's trailer is forgeable from public data — the \
             throttle is priced by Argon2id, not by this tag"
        );
        assert!(
            decode_trailer(&forged, &tpm_key()).is_err(),
            "the same forgery must not verify once the supplement keys the tag"
        );
    }

    #[test]
    fn a_wrong_supplement_fails_hmac() {
        let buf = encode_trailer(state(4, 100), &tpm_key()).unwrap();
        let other = [0x5Bu8; 32];
        let wrong = TrailerKey {
            vault_uuid: &UUID,
            tpm_supplement: Some(&other),
        };
        assert!(decode_trailer(&buf, &wrong).is_err());
    }

    /// A block from the old `.counter` scheme must not read as a trailer.
    ///
    /// The two layouts are byte-identical and, for a vault that was never
    /// TPM-bound, could even be keyed identically. Only the domain separator
    /// keeps them apart, so it is worth an explicit test rather than a comment.
    #[test]
    fn a_legacy_counter_block_does_not_verify_as_a_trailer() {
        const FORMAT_V2: u8 = 0x02;
        assert_ne!(TRAILER_V1, FORMAT_V2);

        let count_bytes = 5u32.to_le_bytes();
        let ts_bytes = 1_700_000_000i64.to_le_bytes();
        let mut mac = HmacSha256::new_from_slice(&UUID).unwrap();
        mac.update(&[FORMAT_V2]);
        mac.update(&count_bytes);
        mac.update(&ts_bytes);
        let tag = mac.finalize().into_bytes();

        let mut buf = [0u8; COUNTER_TRAILER_LEN];
        buf[0..4].copy_from_slice(&count_bytes);
        buf[4..12].copy_from_slice(&ts_bytes);
        buf[12..44].copy_from_slice(&tag);

        assert!(decode_trailer(&buf, &plain_key()).is_err());
    }

    // ── The trailer's position in the file ────────────────────────────────────

    #[test]
    fn the_trailer_starts_after_the_body_for_every_vault_shape() {
        for tpm in [false, true] {
            let bytes = synthetic_vault(tpm);
            let base = trailer_offset(&bytes).unwrap();
            assert_eq!(
                base,
                bytes.len(),
                "a trailerless vault ends exactly where the trailer would start"
            );
        }
    }

    /// Requirement 7, checked rather than assumed: no trailer byte can reach the
    /// cipher, because every range the decoder slices ends at or before the
    /// offset the trailer starts at.
    #[test]
    fn no_trailer_byte_falls_inside_a_ciphertext_range() {
        for tpm in [false, true] {
            let mut bytes = synthetic_vault(tpm);
            let base = trailer_offset(&bytes).unwrap();
            bytes.extend_from_slice(&[0xEEu8; COUNTER_TRAILER_LEN]);

            let header = format::parse_header(&bytes).unwrap();
            assert!(header.real_ct_range().end <= base);
            // And the header still parses with the trailer appended: the parser
            // takes `>= HEADER_LEN + body_len`, not `==`.
            assert_eq!(header.body_len(), base - HEADER_LEN);
        }
    }

    // ── File round trips ──────────────────────────────────────────────────────

    #[test]
    fn first_use_has_no_trailer_and_reads_as_zero() {
        let dir = tmp_dir("first_use");
        let path = write_vault(&dir, false);
        assert_eq!(file_len(&path), base_of(&path));
        assert_eq!(
            read_state(&path, &plain_key()).unwrap(),
            AttemptState::default()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_missing_vault_reads_as_zero() {
        let dir = tmp_dir("missing");
        let path = dir.join("vault.agamemlock");
        assert_eq!(
            read_state(&path, &plain_key()).unwrap(),
            AttemptState::default()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn increment_appends_a_valid_trailer_and_reads_back() {
        let dir = tmp_dir("increment");
        let path = write_vault(&dir, false);
        let base = base_of(&path);

        let first = increment(&path, &plain_key()).unwrap();
        assert_eq!(first.count, 1);
        assert!(first.last_fail_at > 0);
        assert_eq!(file_len(&path), base + COUNTER_TRAILER_LEN);
        assert_eq!(read_state(&path, &plain_key()).unwrap(), first);

        let second = increment(&path, &plain_key()).unwrap();
        assert_eq!(second.count, 2);
        assert_eq!(
            file_len(&path),
            base + COUNTER_TRAILER_LEN,
            "the trailer is replaced, never appended twice"
        );
        assert_eq!(read_state(&path, &plain_key()).unwrap(), second);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn increment_leaves_the_header_and_body_untouched() {
        let dir = tmp_dir("untouched");
        let path = write_vault(&dir, true);
        let before = std::fs::read(&path).unwrap();

        increment(&path, &tpm_key()).unwrap();

        let after = std::fs::read(&path).unwrap();
        assert_eq!(
            before[..],
            after[..before.len()],
            "the trailer must be appended, not written over the vault"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_trailer_written_with_the_tpm_key_reads_back_with_it() {
        let dir = tmp_dir("tpm_rw");
        let path = write_vault(&dir, true);

        let written = increment(&path, &tpm_key()).unwrap();
        assert_eq!(read_state(&path, &tpm_key()).unwrap(), written);
        // …and not without it — the counter fails open rather than trusting a
        // tag it cannot verify.
        assert_eq!(
            read_state(&path, &plain_key()).unwrap(),
            AttemptState::default()
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_trailer_with_a_wrong_hmac_reads_as_zero() {
        let dir = tmp_dir("tamper");
        let path = write_vault(&dir, false);
        increment(&path, &plain_key()).unwrap();

        let mut bytes = std::fs::read(&path).unwrap();
        let last = bytes.len() - 1;
        bytes[last] ^= 0x01;
        std::fs::write(&path, &bytes).unwrap();

        assert_eq!(
            read_state(&path, &plain_key()).unwrap(),
            AttemptState::default(),
            "a tampered trailer must not lock the owner out"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_wrongly_sized_tail_reads_as_zero() {
        let dir = tmp_dir("size");
        let path = write_vault(&dir, false);
        let mut bytes = std::fs::read(&path).unwrap();
        bytes.extend_from_slice(&[0x01u8; 10]);
        std::fs::write(&path, &bytes).unwrap();

        assert_eq!(
            read_state(&path, &plain_key()).unwrap(),
            AttemptState::default()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_that_is_not_a_container_reads_as_zero() {
        assert_eq!(
            state_from_bytes(&[0xFFu8; 128], &plain_key()),
            AttemptState::default()
        );
        assert_eq!(state_from_bytes(&[], &plain_key()), AttemptState::default());
    }

    #[test]
    fn the_counter_survives_a_restart() {
        let dir = tmp_dir("restart");
        let path = write_vault(&dir, false);
        for _ in 0..5 {
            increment(&path, &plain_key()).unwrap();
        }
        // "Restart": read from the file with no in-memory state at all.
        let loaded = read_state(&path, &plain_key()).unwrap();
        assert_eq!(loaded.count, 5);
        assert!(loaded.remaining_delay(now_unix()) > Duration::ZERO);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn saturating_add_does_not_overflow() {
        let dir = tmp_dir("saturation");
        let path = write_vault(&dir, false);
        let base = base_of(&path);

        // Plant a maxed-out trailer by hand, then increment on top of it.
        let buf = encode_trailer(state(u32::MAX, 1), &plain_key()).unwrap();
        let mut bytes = std::fs::read(&path).unwrap();
        bytes.truncate(base);
        bytes.extend_from_slice(&buf);
        std::fs::write(&path, &bytes).unwrap();

        assert_eq!(increment(&path, &plain_key()).unwrap().count, u32::MAX);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `BUG-30`: a correct password gets its charge back even when another
    /// program — an antivirus scan, the search indexer — is holding the vault
    /// file open for a moment, on both routes a charge is given back by.
    ///
    /// Windows only: nowhere else does an open handle refuse another open.
    #[cfg(target_os = "windows")]
    #[test]
    fn a_charge_is_given_back_past_a_scanner_holding_the_file() {
        use std::os::windows::fs::OpenOptionsExt;

        type GiveBack = fn(&Path, &[u8]) -> Result<(), String>;
        /// `FILE_SHARE_READ`: others may read the file, nobody may write it.
        const SHARE_READ: u32 = 1;

        let dir = tmp_dir("give_back_shared");
        let path = write_vault(&dir, false);
        let base = u64::try_from(base_of(&path)).unwrap();
        let before = std::fs::read(&path).unwrap();
        let routes: [(&str, GiveBack); 2] = [
            ("reset", |path, _| reset(path)),
            ("give_back", |path, before| {
                ChargedAttempt::new(state(1, 1), before).give_back(path)
            }),
        ];
        for (route, give_back) in routes {
            increment(&path, &plain_key()).unwrap();
            let held = std::fs::OpenOptions::new()
                .read(true)
                .share_mode(SHARE_READ)
                .open(&path)
                .unwrap();
            assert!(
                std::fs::OpenOptions::new().write(true).open(&path).is_err(),
                "the file is not held, so this proves nothing"
            );
            let release = std::thread::spawn(move || {
                std::thread::sleep(RETRY_DELAY / 3);
                drop(held);
            });
            give_back(&path, &before).unwrap_or_else(|e| panic!("{route}: {e}"));
            release.join().unwrap();
            assert_eq!(
                std::fs::metadata(&path).unwrap().len(),
                base,
                "{route}: the charge is still in the file"
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ── giving one back ───────────────────────────────────────────────────────

    /// The give-back puts back the trailer that was there, count and timestamp
    /// both — not a `count - 1` rebuilt from what the charge wrote.
    ///
    /// The timestamp is the half that matters and the half a reconstruction would
    /// get wrong: the charge stamps the current time over it, so a rebuilt trailer
    /// would restart the tier's wait from now and leave a proven password serving
    /// a fresh eight hours on the next launch.
    #[test]
    fn a_charge_given_back_restores_the_trailer_that_was_there() {
        let dir = tmp_dir("give_back");
        let path = write_vault(&dir, false);

        // A tier already standing, with a timestamp well in the past — a wait
        // that has been served.
        let old = state(3, now_unix() - 10_000);
        let buf = encode_trailer(old, &plain_key()).unwrap();
        write_trailer_at(&path, base_of(&path), &buf).unwrap();
        let before = std::fs::read(&path).unwrap();

        let charged = ChargedAttempt::new(increment(&path, &plain_key()).unwrap(), &before);
        assert_eq!(charged.state.count, 4, "the charge did not land");
        assert_ne!(
            std::fs::read(&path).unwrap(),
            before,
            "the charge changed nothing"
        );

        charged.give_back(&path).unwrap();

        assert_eq!(
            read_state(&path, &plain_key()).unwrap(),
            old,
            "the count or its timestamp came back different"
        );
        assert_eq!(
            std::fs::read(&path).unwrap(),
            before,
            "the file is not byte-for-byte what it was"
        );
        // The wait the tier owes is the wait it owed: nearly all of it served.
        assert!(
            read_state(&path, &plain_key())
                .unwrap()
                .remaining_delay(now_unix())
                .is_zero(),
            "the give-back restarted the tier's clock"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Given back on a vault that carried no trailer, the file ends with none —
    /// which is what [`reset`] would leave, and the same bytes it started with.
    #[test]
    fn a_charge_given_back_on_a_fresh_vault_leaves_no_trailer() {
        let dir = tmp_dir("give_back_fresh");
        let path = write_vault(&dir, false);
        let base = base_of(&path);
        let before = std::fs::read(&path).unwrap();
        assert_eq!(before.len(), base, "the fixture already carries a trailer");

        let charged = ChargedAttempt::new(increment(&path, &plain_key()).unwrap(), &before);
        assert_eq!(charged.state.count, 1);
        assert_eq!(file_len(&path), base + COUNTER_TRAILER_LEN);

        charged.give_back(&path).unwrap();

        assert_eq!(file_len(&path), base, "the trailer was not removed");
        assert_eq!(std::fs::read(&path).unwrap(), before);
        assert_eq!(
            read_state(&path, &plain_key()).unwrap(),
            AttemptState::default()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A give-back is not a reset: it restores, and the two differ exactly where
    /// the charge was not the first failure.
    #[test]
    fn a_give_back_is_not_a_reset() {
        let dir = tmp_dir("give_back_vs_reset");
        let path = write_vault(&dir, false);
        for _ in 0..2 {
            increment(&path, &plain_key()).unwrap();
        }
        let before = std::fs::read(&path).unwrap();
        let charged = ChargedAttempt::new(increment(&path, &plain_key()).unwrap(), &before);

        charged.give_back(&path).unwrap();
        assert_eq!(
            read_state(&path, &plain_key()).unwrap().count,
            2,
            "the give-back cleared what was counted before the attempt"
        );

        reset(&path).unwrap();
        assert_eq!(
            read_state(&path, &plain_key()).unwrap().count,
            0,
            "a reset is what clears it"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A give-back against a file that is no longer a container, or no longer
    /// there, reports rather than panicking. The caller says so on stderr and
    /// leaves the count one high; nothing else in the flow depends on it.
    #[test]
    fn a_give_back_that_cannot_land_says_so() {
        let dir = tmp_dir("give_back_gone");
        let path = write_vault(&dir, false);
        let before = std::fs::read(&path).unwrap();
        let charged = ChargedAttempt::new(increment(&path, &plain_key()).unwrap(), &before);

        std::fs::write(&path, b"not a container any more").unwrap();
        assert!(charged.give_back(&path).is_err());

        std::fs::remove_file(&path).unwrap();
        assert!(
            charged.give_back(&path).is_ok(),
            "no file, nothing to put back"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ── reset ─────────────────────────────────────────────────────────────────

    #[test]
    fn reset_truncates_the_trailer_away() {
        let dir = tmp_dir("reset");
        let path = write_vault(&dir, false);
        let base = base_of(&path);
        let pristine = std::fs::read(&path).unwrap();

        for _ in 0..3 {
            increment(&path, &plain_key()).unwrap();
        }
        assert_eq!(read_state(&path, &plain_key()).unwrap().count, 3);
        assert_eq!(file_len(&path), base + COUNTER_TRAILER_LEN);

        reset(&path).unwrap();

        assert_eq!(file_len(&path), base, "the file is back to header + body");
        assert_eq!(
            std::fs::read(&path).unwrap(),
            pristine,
            "and byte-for-byte what it was before the first failure"
        );
        assert_eq!(
            read_state(&path, &plain_key()).unwrap(),
            AttemptState::default()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reset_on_a_vault_with_no_trailer_is_a_no_op() {
        let dir = tmp_dir("reset_noop");
        let path = write_vault(&dir, false);
        let before = std::fs::read(&path).unwrap();
        reset(&path).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), before);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reset_on_a_missing_vault_is_a_no_op() {
        let dir = tmp_dir("reset_missing");
        reset(&dir.join("vault.agamemlock")).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ── L-1: an attempt that cannot be charged is not a free one ──────────────

    /// The bypass this closes: `increment` opens the vault with
    /// `OpenOptions::write(true)`, so a read-only vault file made every charge
    /// fail. Both call sites swallowed that with `.ok()` and fell back to an
    /// in-memory `+1`, and `App::new` seeds the counter purely from the trailer
    /// — so the count died with the process and the next launch started from
    /// zero. `charge` reports the three outcomes apart so a caller can tell
    /// "nothing to write" from "the write failed".
    #[test]
    fn a_vault_whose_trailer_cannot_be_written_reports_unwritable() {
        let dir = tmp_dir("unwritable");
        let path = write_vault(&dir, false);

        // A writable vault charges to its trailer, and the count lands on disk.
        match charge(&path, &plain_key()) {
            Charge::Persisted(state) => assert_eq!(state.count, 1),
            _ => panic!("a writable vault must charge to its trailer"),
        }

        // A path that exists but cannot be opened as a writable file is the
        // general shape of the bypass — the concrete instance is a read-only
        // vault file, staged below where the platform allows it. What must hold
        // in every instance is the classification: an existing vault whose
        // trailer could not be written is `Unwritable`, never something the
        // caller may price as an ordinary guess.
        let blocked = dir.join("blocked.agamemlock");
        std::fs::create_dir(&blocked).unwrap();
        assert!(
            matches!(charge(&blocked, &plain_key()), Charge::Unwritable(_)),
            "an existing path whose trailer cannot be written must not be chargeable"
        );

        // The read-only case itself, which is the one an attacker stages with
        // `attrib +R` or by dropping the write ACL. Skipped when the test runs
        // with an identity that ignores the permission bits — root does, and CI
        // containers commonly are root — because then the scenario cannot be
        // set up at all, not because it stops mattering.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o444)).unwrap();
            let bits_enforced = std::fs::OpenOptions::new().write(true).open(&path).is_err();
            let outcome = bits_enforced.then(|| charge(&path, &plain_key()));
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();

            if let Some(outcome) = outcome {
                assert!(
                    matches!(outcome, Charge::Unwritable(_)),
                    "a read-only vault must not yield a chargeable attempt"
                );
                // …and the count on disk is still only the one that was paid for.
                assert_eq!(read_state(&path, &plain_key()).unwrap().count, 1);
            }
        }

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A file that exists but is not a container reports as such, not as a
    /// write failure.
    ///
    /// The two used to be one outcome, and the message the user got was
    /// [`ERR_UNCHARGEABLE`]: "restore write access to the vault file". For a
    /// vault left unparseable — by an interrupted save, or by anything that
    /// truncated it — that advice points at an ACL that is perfectly fine and
    /// away from the problem the user actually has.
    #[test]
    fn a_file_that_is_not_a_container_reports_as_such_not_as_unwritable() {
        let dir = tmp_dir("notacontainer");
        let path = dir.join("vault.agamemlock");

        // Writable, present, and not a vault.
        std::fs::write(&path, b"not a container at all").unwrap();
        assert!(
            matches!(charge(&path, &plain_key()), Charge::NotAContainer),
            "a writable non-container must not be reported as unwritable"
        );

        // A file of zeros the length of a real vault — what an interrupted save
        // leaves behind, and the case the old message was most wrong about.
        let len = synthetic_vault(false).len();
        std::fs::write(&path, vec![0u8; len]).unwrap();
        assert!(matches!(charge(&path, &plain_key()), Charge::NotAContainer));

        // …and a real container still charges.
        std::fs::write(&path, synthetic_vault(false)).unwrap();
        assert!(matches!(charge(&path, &plain_key()), Charge::Persisted(_)));

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The not-a-container message is not phrased as a throttling message, and
    /// does not send the user to look at file permissions.
    #[test]
    fn the_not_a_container_message_does_not_talk_about_write_access() {
        let lower = ERR_NOT_A_CONTAINER.to_lowercase();
        assert!(!lower.contains("write access"), "{ERR_NOT_A_CONTAINER}");
        assert!(
            !lower.contains("cannot be written"),
            "{ERR_NOT_A_CONTAINER}"
        );
        assert!(!lower.contains("recorded"), "{ERR_NOT_A_CONTAINER}");
        // …and it does say what is wrong and where to go.
        assert!(lower.contains("damaged"), "{ERR_NOT_A_CONTAINER}");
        assert!(lower.contains("backup"), "{ERR_NOT_A_CONTAINER}");
        // The two messages are genuinely different text.
        assert_ne!(ERR_NOT_A_CONTAINER, ERR_UNCHARGEABLE);
    }

    // ── The one retry for a transient Windows file lock ───────────────────────

    /// Only a sharing or lock violation is transient, and only on Windows.
    ///
    /// SECURITY: the narrowness is what keeps "an attempt that cannot be
    /// charged is not a free one" intact. A read-only file or a denied ACL is a
    /// standing condition; retrying it would spend 120 ms and reach the same
    /// answer, and widening this predicate towards "retry anything" would turn
    /// the refusal into a delay.
    #[test]
    fn only_a_sharing_or_lock_violation_counts_as_transient() {
        // Asserted against the platform rather than hardcoded true, so this
        // test states the same rule wherever it runs: these numbers are Windows
        // error codes, and off Windows they are unrelated errnos that must
        // never be mistaken for them.
        let on_windows = cfg!(target_os = "windows");
        assert_eq!(
            is_transient_os_code(Some(ERROR_SHARING_VIOLATION)),
            on_windows
        );
        assert_eq!(is_transient_os_code(Some(ERROR_LOCK_VIOLATION)), on_windows);

        // Everything else, on every platform. 5 is ERROR_ACCESS_DENIED — the
        // read-only vault an attacker stages, which must stay unchargeable
        // rather than being retried into the same answer.
        for code in [1, 2, 3, 4, 5, 13, 31, 34, 112, 1224] {
            assert!(
                !is_transient_os_code(Some(code)),
                "os error {code} must not be treated as transient"
            );
        }
        assert!(!is_transient_os_code(None));
    }

    /// A transient failure is retried exactly once, and the second answer is
    /// the one reported.
    #[test]
    fn a_transient_failure_is_retried_exactly_once() {
        use std::cell::Cell;

        let calls = Cell::new(0u32);
        let out = retry_once_on_transient(
            || {
                calls.set(calls.get() + 1);
                if calls.get() == 1 {
                    Err(std::io::Error::other("busy"))
                } else {
                    Ok(7)
                }
            },
            |_| true,
            Duration::ZERO,
        );
        assert_eq!(out.unwrap(), 7);
        assert_eq!(calls.get(), 2, "a transient failure must be retried once");

        // Still failing on the second go: reported, not retried a third time.
        let calls = Cell::new(0u32);
        let out: std::io::Result<u32> = retry_once_on_transient(
            || {
                calls.set(calls.get() + 1);
                Err(std::io::Error::other("still busy"))
            },
            |_| true,
            Duration::ZERO,
        );
        assert!(out.is_err());
        assert_eq!(calls.get(), 2, "the retry happens once, never in a loop");
    }

    /// Anything that is not transient is reported immediately, with no delay
    /// and no second attempt.
    #[test]
    fn a_non_transient_failure_is_not_retried() {
        use std::cell::Cell;

        let calls = Cell::new(0u32);
        let out: std::io::Result<u32> = retry_once_on_transient(
            || {
                calls.set(calls.get() + 1);
                Err(std::io::Error::other("access denied"))
            },
            |_| false,
            Duration::from_hours(1),
        );
        assert!(out.is_err());
        assert_eq!(
            calls.get(),
            1,
            "a standing I/O failure must be reported at once"
        );
    }

    /// The retry cannot turn a failed charge into a free guess.
    ///
    /// Stated over the outcome rather than over the mechanism: whatever the
    /// retry does, a vault whose trailer cannot be written still reports an
    /// outcome the caller must price at the schedule's ceiling, and a vault
    /// whose trailer *can* be written still has the count on disk afterwards.
    #[test]
    fn the_retry_never_makes_a_guess_cheaper() {
        let dir = tmp_dir("retry_not_cheaper");
        let path = write_vault(&dir, false);

        // The ordinary path still lands the count on disk.
        assert!(matches!(charge(&path, &plain_key()), Charge::Persisted(_)));
        assert_eq!(read_state(&path, &plain_key()).unwrap().count, 1);

        // A path that cannot be opened for writing is still not chargeable —
        // the retry classifies, it does not forgive.
        let blocked = dir.join("blocked.agamemlock");
        std::fs::create_dir(&blocked).unwrap();
        assert!(matches!(
            charge(&blocked, &plain_key()),
            Charge::Unwritable(_)
        ));

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The one case where counting in memory bypasses nothing: there is no
    /// vault file, so there is nothing on disk for an attacker to guess at.
    #[test]
    fn a_missing_vault_file_reports_no_vault_rather_than_unwritable() {
        let dir = tmp_dir("novault");
        let path = dir.join("vault.agamemlock");
        assert!(matches!(charge(&path, &plain_key()), Charge::NoVaultFile));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The penalty tier the unchargeable case falls back to has to be the
    /// ceiling of the schedule, or "fail closed" is only a comment.
    #[test]
    fn the_max_delay_tier_is_the_longest_delay_in_the_schedule() {
        assert_eq!(delay_secs(MAX_DELAY_TIER), 28_800);
        assert_eq!(
            delay_secs(MAX_DELAY_TIER),
            delay_secs(u32::MAX),
            "the tier must already be in the schedule's top band"
        );
    }

    // ── The password-verifying paths are a closed set ─────────────────────────

    /// Every file under `src/` that may call the vault decryptor, sorted.
    ///
    /// `vault::storage::decode_vault` (and its one-outcome wrapper
    /// `decode_vault_real`) is *the* place a password is checked against a
    /// vault-format file. Every dialog reachable from a *locked* vault that
    /// calls it must charge this module's counter — inline with [`charge`]
    /// before it, as the lock screen does, or through
    /// `ui::main_window::charge_failed_restore` for a backup — or that
    /// dialog is an unmetered password oracle for anyone holding the file,
    /// which is exactly the bug the shared counter was introduced to close.
    ///
    /// Each entry, and why it is allowed to be here:
    ///
    /// * `backup/restore.rs` — its own tests only. The restore's decode is the
    ///   `OpenBackup` job in `jobs.rs` below.
    /// * `jobs.rs` — **the only place a password is now verified.** Every
    ///   derivation moved off the UI thread, so the decode that used to sit
    ///   inline in the two screens happens on a worker instead. The throttle is
    ///   unaffected by that move and the ordering is the reason this entry
    ///   needs reading rather than skimming:
    ///   - The unlock path charges with [`charge`] **on the UI thread, before
    ///     the job is spawned** (`ui::lock_screen::attempt_unlock`), and
    ///     refunds in `finish_unlock` — also on the UI thread — for any
    ///     category that is not a guess. A job cannot start while one is out,
    ///     so the charge and the refund cannot interleave.
    ///   - Restore (Ctrl+Shift+R) charges the **backup's own** record through
    ///     `ui::main_window::charge_failed_restore`, and
    ///     `ui::main_window::finish_open_backup` refunds or clears it when the
    ///     outcome lands. The single-note Import, which charged the live
    ///     vault's trailer for a guess at another file, is gone (`IMP-01`).
    ///   - `ChangePassword`, `EnableTpm`, `DisableTpm`, `EnableCapture` and
    ///     `DisableCapture` re-verify the master password and deliberately do
    ///     **not** charge: they are reachable only from Settings, which needs an
    ///     already-unlocked vault, so whoever is typing into them is looking at
    ///     the decrypted notes and has nothing left to guess for.
    /// * `notes/model.rs` — a test only (`test_payload_limits_after_decrypt`):
    ///   a vault holding more than `MAX_NOTES` notes must not decode.
    /// * `vault/storage.rs` — the decryptor itself, its internal wrapper and
    ///   its own tests, plus `change_master_password`, `enable_tpm_on_vault`,
    ///   `disable_tpm_on_vault` and `verify_master_password` (the
    ///   screen-capture toggle, `REL-04`), which `jobs.rs` calls.
    ///
    /// The set is unchanged by the two-secret backup: the new entry point
    /// `decode_vault_real_with_recovery_code` is called from `jobs.rs` (the
    /// Restore flow's `OpenBackup`), from `backup/restore.rs` (its tests) and
    /// from `vault/storage.rs` (where it lives), all three of which were
    /// already here. What *did* have to change is the scanner's needle list —
    /// see `files_calling_the_decryptor`.
    ///
    /// `ui/lock_screen.rs` and `ui/main_window.rs` were on this list until the
    /// derivations moved; neither verifies a password any more, and the test
    /// below fails if a stale entry is left behind for exactly that reason.
    ///
    /// `src/bin/` is out of scope: the emergency decryptor is a separate binary
    /// with no UI, no dialog and no counter, and it grants no capability the
    /// vault file did not already carry.
    const AUTHORIZED_DECODE_CALL_SITES: [&str; 4] = [
        "backup/restore.rs",
        "jobs.rs",
        "notes/model.rs",
        "vault/storage.rs",
    ];

    /// Collects every `.rs` file under `dir`, skipping `src/bin`.
    fn rust_sources(dir: &std::path::Path, root: &std::path::Path, out: &mut Vec<String>) {
        let entries = std::fs::read_dir(dir).expect("src/ must be readable at test time");
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                if path.file_name().is_some_and(|n| n == "bin") {
                    continue;
                }
                rust_sources(&path, root, out);
            } else if path.extension().is_some_and(|e| e == "rs") {
                let rel = path
                    .strip_prefix(root)
                    .expect("every file walked sits under the root")
                    .to_string_lossy()
                    .replace('\\', "/");
                out.push(rel);
            }
        }
    }

    /// The set of files that actually call the decryptor, read off the source.
    fn files_calling_the_decryptor() -> Vec<String> {
        // Built by concatenation on purpose: written out whole, the needle would
        // match this file and make the scanner find itself.
        let call = concat!("decode_", "vault(");
        let call_real = concat!("decode_", "vault_real(");
        // The two-secret entry point. It had to be added by hand: the needles
        // above are matched as substrings, and `decode_vault_with…` does not
        // contain `decode_vault(` — the `(` is what stops it. So a new decode
        // function is invisible to this scanner until it is named here, which is
        // exactly the gap a feature that adds one would otherwise open.
        let call_code = concat!("decode_", "vault_real_with_recovery_code(");

        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = Vec::new();
        rust_sources(&root, &root, &mut files);

        let mut hits: Vec<String> = files
            .into_iter()
            .filter(|rel| {
                let source = std::fs::read_to_string(root.join(rel))
                    .unwrap_or_else(|e| panic!("cannot read {rel}: {e}"));
                source.lines().any(|line| {
                    // Whole-line comments are prose about the decryptor, not a
                    // call to it. A mention in a *trailing* comment still counts:
                    // the scanner errs towards flagging, never towards missing.
                    let trimmed = line.trim_start();
                    if trimmed.starts_with("//")
                        || trimmed.starts_with("/*")
                        || trimmed.starts_with('*')
                    {
                        return false;
                    }
                    line.contains(call) || line.contains(call_real) || line.contains(call_code)
                })
            })
            .collect();
        hits.sort();
        hits.dedup();
        hits
    }

    /// The set of files that decrypt a vault with a password is closed.
    ///
    /// A fourth password-verifying dialog is a silent security regression if it
    /// forgets the throttle: it compiles, it works, and it lets an attacker
    /// holding the vault file guess through it for free. Nothing else in the
    /// suite would notice, so this test notices.
    ///
    /// The prose half of this invariant used to live in two documents that have
    /// both since been deleted. A pointer to a document that does not exist is
    /// worse than no pointer, so the invariant is stated here in full instead.
    /// **This test is the enforceable copy**, and `ARCHITECTURE.md` §6.1 on the
    /// failed-attempt throttle describes it rather than the other way round — if
    /// the two ever disagree, this one is right, because it is the one that can
    /// fail.
    #[test]
    fn only_the_authorized_files_call_the_vault_decryptor() {
        let found = files_calling_the_decryptor();
        let expected: Vec<String> = AUTHORIZED_DECODE_CALL_SITES
            .iter()
            .map(|s| (*s).to_string())
            .collect();

        let unexpected: Vec<&String> = found.iter().filter(|f| !expected.contains(f)).collect();
        assert!(
            unexpected.is_empty(),
            "New call site detected outside the authorized set. This path must \
             charge an attempt counter before it can be added here.\n\
             Unexpected: {unexpected:?}\n\
             Authorized: {expected:?}\n\
             Every path that verifies a password against a vault-format file \
             must charge the counter of the vault it guesses at on failure, \
             then be added to `AUTHORIZED_DECODE_CALL_SITES` in this test."
        );

        let missing: Vec<&String> = expected.iter().filter(|f| !found.contains(f)).collect();
        assert!(
            missing.is_empty(),
            "The authorized set lists a file that no longer calls the vault \
             decryptor: {missing:?}. Remove it, so the list stays an exact \
             description of where passwords are verified."
        );
    }
    /// The 44-byte attempt trailer's key is untouched by the backup's second
    /// secret.
    ///
    /// SECURITY — why the recovery code is deliberately **not** in it, stated
    /// where the key is built. Two reasons, and the second settles it:
    ///
    /// * The trailer has to be readable *before* the file is opened, to serve
    ///   the delay the next guess owes. At that point no code has been typed —
    ///   the Restore dialog is still on screen asking for it — so keying the
    ///   trailer by one would make the throttle unreadable exactly when it is
    ///   needed, and a user would be let through unthrottled or locked out at
    ///   random.
    /// * The trailer never bounded an offline attacker, and was never meant to:
    ///   it prices guesses made *through the application*, which is what it
    ///   still does. What bounds the offline attack on a backup is now the code
    ///   itself, which is the whole reason for adding it.
    ///
    /// So the key is `vault_uuid` alone for every unbound file, exactly as
    /// before — asserted here by producing the trailer twice and comparing the
    /// 44 bytes. The decrypting half of this — that a two-secret backup with a
    /// trailer appended still opens — is
    /// `backup::restore::tests::a_two_secret_backup_with_a_trailer_still_opens`,
    /// and it lives there because this file must not call the vault decryptor:
    /// `only_the_authorized_files_call_the_vault_decryptor` is in this very
    /// module, and growing its list for a test's convenience is what #172
    /// declined to do.
    #[test]
    fn the_attempt_trailer_key_is_unchanged_by_the_second_secret() {
        const TRAILER_UUID: [u8; 16] = [0x6Bu8; 16];

        let trailer = initial_trailer(&TrailerKey {
            vault_uuid: &TRAILER_UUID,
            tpm_supplement: None,
        })
        .unwrap();
        assert_eq!(trailer.len(), COUNTER_TRAILER_LEN);
        assert_eq!(COUNTER_TRAILER_LEN, 44, "the trailer's length is unchanged");

        // The same 44 bytes however many times it is built: nothing about a
        // recovery code enters the key, so there is nothing for it to vary.
        let again = initial_trailer(&TrailerKey {
            vault_uuid: &TRAILER_UUID,
            tpm_supplement: None,
        })
        .unwrap();
        assert_eq!(trailer, again);

        // The key material itself is the UUID and nothing else — 16 bytes, not
        // 16 plus a code. Read off `TrailerKey::material`, which is the one
        // place the key is assembled.
        let key = TrailerKey {
            vault_uuid: &TRAILER_UUID,
            tpm_supplement: None,
        };
        assert_eq!(&*key.material(), &TRAILER_UUID[..]);
        // …and with a supplement it is the UUID plus those 32 bytes, which is
        // the only other shape it has ever had.
        let supplement = [0xAAu8; 32];
        let bound = TrailerKey {
            vault_uuid: &TRAILER_UUID,
            tpm_supplement: Some(&supplement),
        };
        assert_eq!(bound.material().len(), 16 + 32);

        // And the module's own source names no recovery code anywhere: the
        // trailer is unchanged in every respect, which a scan states more
        // strongly than any single assertion.
        let source = include_str!("attempts.rs");
        let production = source
            .lines()
            .take_while(|line| *line != "#[cfg(test)]")
            .collect::<Vec<_>>()
            .join("\n");
        for forbidden in ["RecoveryCode", "recovery_code"] {
            assert!(
                !production.contains(forbidden),
                "the attempt counter mentions {forbidden:?}; it must not depend \
                 on a secret that is not available before the file is opened"
            );
        }
    }

    // ── The machine-local Restore counter ────────────────────────────────────

    /// A vault this machine has never seen: zero attempts, not locked.
    ///
    /// The rule that keeps this feature from punishing the case a backup exists
    /// for. It is asserted on the `MachineState` itself rather than through the
    /// Restore flow so that it fails here, at the rule, rather than four layers
    /// up where it would look like a UI bug.
    #[test]
    fn an_unseen_vault_reads_as_fresh_and_costs_nothing() {
        crate::platform::machine_store::redirect_restore_attempts("attempts_unseen");

        let state = read_machine_state(&UUID);
        assert!(matches!(state, MachineState::Fresh));
        assert_eq!(state.as_state(), AttemptState::default());
        assert_eq!(
            state.as_state().remaining_delay(now_unix()),
            Duration::ZERO,
            "a vault this machine has never seen was locked out"
        );
    }

    /// A charge persists, and the next read picks it up from the store rather
    /// than from memory.
    #[test]
    fn a_machine_charge_persists_and_is_read_back() {
        crate::platform::machine_store::redirect_restore_attempts("attempts_machine_roundtrip");

        for expected in 1..=3u32 {
            match charge_machine(&UUID) {
                MachineCharge::Persisted(state) => assert_eq!(state.count, expected),
                MachineCharge::Unwritable(e) => panic!("charge refused: {e}"),
            }
            match read_machine_state(&UUID) {
                MachineState::Counted(state) => {
                    assert_eq!(state.count, expected);
                    assert!(state.last_fail_at > 0, "the charge recorded no time");
                }
                other => panic!("expected Counted, got {other:?}"),
            }
        }

        reset_machine(&UUID).unwrap();
        assert!(matches!(read_machine_state(&UUID), MachineState::Fresh));
    }

    /// Two vaults do not share an entry, because the entry is named by the
    /// UUID.
    #[test]
    fn each_vault_uuid_addresses_its_own_entry() {
        const OTHER: [u8; 16] = [0x11u8; 16];
        crate::platform::machine_store::redirect_restore_attempts("attempts_machine_two_uuids");

        let _ = charge_machine(&UUID);
        let _ = charge_machine(&UUID);
        assert!(matches!(read_machine_state(&OTHER), MachineState::Fresh));

        let _ = charge_machine(&OTHER);
        match read_machine_state(&UUID) {
            MachineState::Counted(state) => assert_eq!(state.count, 2),
            other => panic!("expected Counted, got {other:?}"),
        }
        match read_machine_state(&OTHER) {
            MachineState::Counted(state) => assert_eq!(state.count, 1),
            other => panic!("expected Counted, got {other:?}"),
        }
    }

    /// **The tamper policy, asserted deterministically.**
    ///
    /// A stored blob whose tag does not verify is [`MachineState::Tampered`],
    /// which reads as the schedule's ceiling with the whole delay outstanding —
    /// and a charge taken against it resumes *from* the ceiling rather than
    /// re-entering the schedule at tier one. Both halves matter: without the
    /// second, damaging the entry once per guess would be an unlimited supply
    /// of three-second attempts.
    ///
    /// Every byte position in the payload is disturbed in turn, so this pins the
    /// policy rather than one lucky offset.
    #[test]
    fn a_tampered_entry_fails_closed_at_the_ceiling() {
        use crate::platform::machine_store::{self, Read};

        for offset in 0..COUNTER_TRAILER_LEN {
            machine_store::redirect_restore_attempts(&format!("attempts_tamper_{offset}"));
            let name = machine_entry_name(&UUID);

            let _ = charge_machine(&UUID);
            let Read::Present(stored) = machine_store::read_restore_attempt(&name) else {
                panic!("the charge did not land");
            };
            let mut damaged = stored.to_vec();
            damaged[offset] ^= 0x01;
            machine_store::write_restore_attempt(&name, &damaged).unwrap();

            let state = read_machine_state(&UUID);
            assert!(
                matches!(state, MachineState::Tampered),
                "byte {offset} disturbed and the entry still verified"
            );
            assert_eq!(
                state.as_state().count,
                MAX_DELAY_TIER,
                "a tampered entry must be priced at the ceiling"
            );
            assert_eq!(
                state.as_state().remaining_delay(now_unix()),
                Duration::from_secs(delay_secs(MAX_DELAY_TIER)),
                "a tampered entry must owe the whole tier"
            );

            // The next charge resumes from the ceiling, not from tier one.
            match charge_machine(&UUID) {
                MachineCharge::Persisted(state) => assert_eq!(
                    state.count,
                    MAX_DELAY_TIER + 1,
                    "damaging the entry re-entered the schedule at the bottom"
                ),
                MachineCharge::Unwritable(e) => panic!("charge refused: {e}"),
            }
            // …and the charge repaired it, so the penalty counts down rather
            // than standing forever.
            match read_machine_state(&UUID) {
                MachineState::Counted(state) => assert_eq!(state.count, MAX_DELAY_TIER + 1),
                other => panic!("the charge did not repair the entry: {other:?}"),
            }
        }
    }

    /// A stored blob of the wrong length is damage, not a shorter counter.
    #[test]
    fn an_entry_that_is_not_forty_four_bytes_is_tampering() {
        use crate::platform::machine_store;

        for len in [
            0usize,
            1,
            COUNTER_TRAILER_LEN - 1,
            COUNTER_TRAILER_LEN + 1,
            200,
        ] {
            machine_store::redirect_restore_attempts(&format!("attempts_len_{len}"));
            machine_store::write_restore_attempt(&machine_entry_name(&UUID), &vec![0x00u8; len])
                .unwrap();
            assert!(
                matches!(read_machine_state(&UUID), MachineState::Tampered),
                "a {len}-byte entry was not treated as damage"
            );
        }
    }

    /// An entry written for one vault does not verify as another's, and a vault
    /// trailer does not verify as a machine entry.
    ///
    /// SECURITY: the machine key **begins with the same sixteen UUID bytes** the
    /// trailer is keyed by, so without the separate domain separator a 44-byte
    /// block from one could be made to verify as the other — and the vault
    /// trailer is a block an attacker holding the backup can write at will.
    /// That would turn "I can edit the backup file" back into "I can reset the
    /// machine-local counter", which is the whole thing this feature takes
    /// away.
    #[test]
    fn a_vault_trailer_does_not_verify_as_a_machine_entry() {
        use crate::platform::machine_store::{self, Read};

        machine_store::redirect_restore_attempts("attempts_domain_separation");

        // The trailer an attacker holding the backup can produce for any count
        // they like: it is keyed by the UUID, which is in the clear in the file.
        let forged = encode_trailer(state(0, 0), &plain_key()).unwrap();
        machine_store::write_restore_attempt(&machine_entry_name(&UUID), &forged).unwrap();
        assert!(
            matches!(read_machine_state(&UUID), MachineState::Tampered),
            "a vault trailer verified as a machine-local entry"
        );

        // And the converse: the machine entry is not a trailer either.
        machine_store::redirect_restore_attempts("attempts_domain_separation_2");
        let _ = charge_machine(&UUID);
        let Read::Present(entry) = machine_store::read_restore_attempt(&machine_entry_name(&UUID))
        else {
            panic!("the charge did not land");
        };
        let buf = <[u8; COUNTER_TRAILER_LEN]>::try_from(&entry[..]).unwrap();
        assert!(
            decode_trailer(&buf, &plain_key()).is_err(),
            "a machine-local entry verified as a vault trailer"
        );
    }

    /// The entry is named by the vault UUID and by nothing else — which is the
    /// whole of why every copy of one backup shares one entry.
    #[test]
    fn the_entry_name_is_the_uuid_and_nothing_else() {
        assert_eq!(machine_entry_name(&UUID), hex::encode(UUID));
        assert_eq!(machine_entry_name(&UUID).len(), 32);
        assert_ne!(machine_entry_name(&UUID), machine_entry_name(&[0x11u8; 16]));
    }

    /// The machine entry's 44 bytes are the trailer's 44 bytes: same fields, in
    /// the same order, at the same offsets.
    ///
    /// There is one layout and both counters use it. This is what makes that
    /// checkable — the two differ in their key and their domain separator, and
    /// in nothing about the layout.
    #[test]
    fn the_machine_entry_uses_the_trailers_own_layout() {
        use crate::platform::machine_store::{self, Read};

        machine_store::redirect_restore_attempts("attempts_layout");
        let before = now_unix();
        let _ = charge_machine(&UUID);
        let Read::Present(entry) = machine_store::read_restore_attempt(&machine_entry_name(&UUID))
        else {
            panic!("the charge did not land");
        };

        assert_eq!(entry.len(), COUNTER_TRAILER_LEN, "44 bytes, as §3.8 prints");
        assert_eq!(
            u32::from_le_bytes(entry[0..4].try_into().unwrap()),
            1,
            "`count` is a little-endian u32 at 0..4"
        );
        let stamped = i64::from_le_bytes(entry[4..12].try_into().unwrap());
        assert!(
            stamped >= before,
            "`last_fail_at` is a little-endian i64 at 4..12"
        );
        assert_eq!(entry[12..44].len(), 32, "the tag is 32 bytes at 12..44");
    }
}
