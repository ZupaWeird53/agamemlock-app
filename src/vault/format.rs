//! `.agamemlock` binary container format — one format, one layout.
//!
//! There is exactly one container version. TPM 2.0 binding is a field *inside
//! it*, not a separate format: every header carries a TPM key name and a TPM
//! blob slot whether or not the user has turned the feature on. Enabling or
//! disabling it populates or clears those fields; it never changes the version
//! byte, the header length, or the shape of the container.
//!
//! ## Header (702 bytes, unencrypted)
//!
//! | Offset | Len | Field |
//! |---|---|---|
//! | `0..8`     | 8   | magic `AGAMLOCK` |
//! | `8`        | 1   | format version ([`FORMAT_VERSION`]) |
//! | `9..25`    | 16  | `vault_uuid` (UUID v4) |
//! | `25`       | 1   | `name_len` (0..=20) |
//! | `26..46`   | 20  | `vault_name`, ASCII, zero-padded |
//! | `46..78`   | 32  | `real_salt` (Argon2id) |
//! | `78..102`  | 24  | `real_nonce` (XChaCha20) |
//! | `102..138` | 36  | `tpm_key_name`, UUID v4 string (zeros when unused) |
//! | `138..140` | 2   | `tpm_blob_len` (u16 LE; **0 when TPM is off**) |
//! | `140..652` | 512 | `tpm_blob` slot, zero-padded |
//! | `652..656` | 4   | `real_ct_len` (u32 LE) |
//! | `656`      | 1   | `kdf_algorithm` ([`crate::crypto::kdf::KdfAlgorithm`]; `0x01` = Argon2id) |
//! | `657..661` | 4   | `kdf_m_cost`, Argon2id memory cost in KiB (u32 LE) |
//! | `661..665` | 4   | `kdf_t_cost`, Argon2id time cost in iterations (u32 LE) |
//! | `665..669` | 4   | `kdf_p_cost`, Argon2id parallelism in lanes (u32 LE) |
//! | `669`      | 1   | `recovery_code_required` (`0x00` = no, `0x01` = yes) |
//! | `670..702` | 32  | `header_hmac`, HMAC-SHA256 over `[0..670]` |
//!
//! The auto-lock timeout is **not** in the header. It lives in the encrypted
//! payload, which is the only copy anything reads; a second, unauthenticated
//! copy in the clear would be a field free to disagree with it.
//!
//! The HMAC is the last field, so [`crate::vault::integrity::verify_header_hmac`]
//! can be handed `&bytes[..HEADER_LEN]` with nothing to slice by hand.
//!
//! ## The key-derivation block, and why it is where it is
//!
//! `0x09` added five fields and put them **after** `real_ct_len`, at the end of
//! the authenticated material rather than beside the salt they describe. The
//! layout was free to change — nothing was in the field — and appending was
//! still the right call: every offset before `656` is where `0x08` had it, so
//! every place in this repository that addresses a header field by name kept
//! addressing the same bytes, and a diff of this change shows new fields rather
//! than a wholesale renumbering in which a mistake could hide.
//!
//! The four Argon2id fields are the cost **this file's key was derived under**.
//! They are read, not assumed: the cost used to be three compile-time constants,
//! and that made raising it — the one lever that keeps a long-lived product ahead
//! of the hardware guessing at its passwords — break every file already written.
//! See [`crate::crypto::kdf`] for the whole of that reasoning.
//!
//! `kdf_algorithm` is the same door one level up. Argon2id is the only legal
//! value today; the field is what lets the algorithm itself be replaced later
//! without a second format break. `0x00` names nothing, so a zeroed header is
//! refused here as it is on the magic.
//!
//! ### These fields are read before the HMAC can be verified
//!
//! Unavoidably: verifying the header HMAC needs a key, and deriving that key
//! needs the parameters. That is not a confidentiality problem — tampered
//! parameters derive a different key, and the HMAC then fails — but it is a
//! resource-exhaustion surface, because a hostile file would otherwise get to
//! declare an enormous memory cost and have it allocated on its word.
//!
//! So [`parse_header`] bounds all four fields **before** any derivation is
//! reached, against [`crate::crypto::kdf::KdfParams`]' accepted ranges: memory
//! from 64 MiB to 1 GiB, time from 1 to 10, parallelism from 1 to 8, and an
//! algorithm byte this build knows. Anything outside them is
//! [`HeaderError::Malformed`] — the category that charges the failed-attempt
//! throttle nothing — and never [`crate::vault::error::UnlockFailure::Auth`],
//! because no password was involved in deciding it.
//!
//! ### `recovery_code_required`
//!
//! Records whether a container needs a **recovery code** in addition to a
//! password. `0x01` means two secrets open this file and neither opens it
//! alone; `0x00` means the password is the only one.
//!
//! Only a full vault backup sets it. A backup is deliberately unbound — it has
//! to survive a dead motherboard — so a password is otherwise its only defence
//! against an attacker who holds a copy and attacks it offline. See
//! [`crate::crypto::recovery_code`] for the whole of that reasoning and
//! [`crate::crypto::kdf::derive_recovery_master`] for how the two secrets are
//! combined.
//!
//! **What reads it.** [`parse_header`] accepts `0x00` and `0x01` and refuses
//! every other byte. `vault::storage`'s decoder reads the parsed value and
//! requires a code when it is set: a container that needs one and is handed only
//! a password is refused with
//! [`crate::vault::error::UnlockFailure::RecoveryCodeRequired`] **before any key
//! is derived**, which charges the failed-attempt throttle nothing because no
//! password was consulted to decide it. That is the field's purpose — a restore
//! years later learns what the file needs from the file, rather than from the
//! user remembering what kind of backup they took.
//!
//! **What writes it.** [`build_header`] writes whichever of the two bytes
//! [`HeaderFields::recovery_code_required`] names, and
//! [`crate::vault::storage::encode_vault`] takes that from
//! [`crate::crypto::kdf::SessionKey::requires_recovery_code`] — the key itself,
//! not an option passed beside it. A container whose flag disagrees with how its
//! key was actually made is therefore unrepresentable.
//!
//! **The two second secrets can never coexist.** A hardware-bound container and
//! a recovery-code container are mutually exclusive by construction: a backup is
//! never bound, and a live vault never carries a code. [`build_header`] refuses
//! to write a header claiming both and [`parse_header`] refuses to read one, so
//! no file can ever reach a derivation asking for the TPM supplement and the
//! recovery code at once.
//!
//! ## Which features are on
//!
//! Read from the length field, never from a separate flag: `tpm_blob_len > 0`
//! means TPM binding. One source of truth per fact — a flags byte would be a
//! second one, free to disagree with the data it describes.
//!
//! ## Body (after the header)
//!
//! One ciphertext: `real_ct_len` bytes of XChaCha20-Poly1305 output with its
//! 16-byte tag at the end. Optionally followed by the
//! [`COUNTER_TRAILER_LEN`]-byte failed-attempt trailer.
//!
//! ## What versions `0x06` and `0x07` were
//!
//! Both carried a second password, and both are gone.
//!
//! `0x06` had a **duress password**: a second body block holding an empty decoy
//! vault, padded so the two halves were the same size. It could answer "open
//! it" but never "prove this is everything", and it cost a write guard in every
//! persist path. Removing it took the second block, the duress salt and nonce,
//! and the `body_half_len` padding arithmetic with it.
//!
//! `0x07` replaced it with a **destroy password**: a 66-byte Argon2id verifier
//! in the header which, typed at the lock screen, wiped the vault. It is gone
//! too, for the reason the duress password was: it protects nobody against an
//! attacker who copies the vault file before demanding a password, which is the
//! attacker it was for. What remains is the master password, the enforced
//! 12-character policy, the optional TPM binding and the throttle.
//!
//! ## What version `0x08` was
//!
//! The format this one replaced, and the reason for the replacement is above:
//! `0x08` carried no key-derivation block, so the cost its keys were derived
//! under was whatever the build that read it had compiled in. It is refused
//! exactly as `0x06` and `0x07` are.
//!
//! A `0x06`, `0x07` or `0x08` file is refused with [`HeaderError::Legacy`] rather
//! than the generic integrity message, because the user has done nothing wrong
//! and retyping the password will not help. There is no migration: `0x09` was
//! taken while there was nothing in the field to break, which is the only moment
//! at which a format change is free.

use bincode::Options;
use hmac::{Hmac, Mac};
use sha2::Sha256;

use crate::crypto::kdf::{KdfAlgorithm, KdfParams};
use crate::notes::model::{
    VaultPayload, LAST_LEGACY_PAYLOAD_VERSION, PAYLOAD_VERSION,
    PAYLOAD_VERSION_BEFORE_CAPTURE_SETTING,
};

/// File magic, at `[0..8]` of every container.
pub const MAGIC: &[u8; 8] = b"AGAMLOCK";

/// The container version byte. There is one, and this is it.
///
/// It is an identity check, not a dispatch key: a file whose byte does not
/// match is not an AgamemLock vault this build can read, and there is no other
/// branch to fall back to.
pub const FORMAT_VERSION: u8 = 0x09;

/// The highest version byte this build recognises as *ours but too old*.
///
/// Everything up to and including `0x08` is a container an earlier AgamemLock
/// wrote: `0x08` had no key-derivation block and so no way to carry the cost its
/// key was derived under, `0x07` carried a destroy-password verifier, `0x06` a
/// duress block, and `0x01`–`0x05` are the lineage before those. None can be
/// read here, and all of them earn [`HeaderError::Legacy`] instead of the
/// malformed answer, so the user is told the truth rather than left retyping a
/// password that was never the problem.
pub const LAST_LEGACY_FORMAT_VERSION: u8 = 0x08;

/// Header length in bytes. See the module docs for the layout.
pub const HEADER_LEN: usize = 702;

/// Length of the optional failed-attempt counter trailer, appended after the
/// ciphertext body.
///
/// The counter lives inside the vault file rather than beside it — see
/// [`crate::security::attempts`] for the layout and why. A file is
/// `HEADER_LEN + body_len()` bytes without one and exactly this many more with
/// one, which is the whole of the presence check: nothing in the header
/// records it, so a vault written by any other path simply has no trailer.
///
/// [`parse_header`] accepts a buffer at least as long as the body it describes,
/// and [`VaultHeader::real_ct_range`] comes from header lengths alone, so these
/// bytes are outside every range the cipher is ever handed.
pub const COUNTER_TRAILER_LEN: usize = 44;

/// Offsets of every header field, so no code slices the header by magic number.
///
/// `pub(crate)` so tests elsewhere can poke a named field instead of a literal.
/// They used to hardcode the numbers, and when the layout last moved two fuzz
/// tests went on mutating the offsets of the *previous* format — passing, while
/// testing nothing.
pub(crate) mod off {
    pub const MAGIC: usize = 0;
    pub const VERSION: usize = 8;
    pub const UUID: usize = 9;
    pub const NAME_LEN: usize = 25;
    pub const NAME: usize = 26;
    pub const REAL_SALT: usize = 46;
    pub const REAL_NONCE: usize = 78;
    pub const TPM_KEY_NAME: usize = 102;
    pub const TPM_BLOB_LEN: usize = 138;
    pub const TPM_BLOB: usize = 140;
    pub const REAL_CT_LEN: usize = 652;
    /// The key-derivation block: one algorithm byte, then three `u32` costs.
    pub const KDF_ALGORITHM: usize = 656;
    pub const KDF_M_COST: usize = 657;
    pub const KDF_T_COST: usize = 661;
    pub const KDF_P_COST: usize = 665;
    /// Whether this container needs a recovery code as well as a password.
    pub const RECOVERY_CODE_REQUIRED: usize = 669;
    /// Everything before this is covered by the HMAC stored here.
    pub const HMAC: usize = 670;
}

/// The offsets describe a header exactly [`HEADER_LEN`] bytes long, with every
/// field where the module docs say it is. A layout edit that forgets one of
/// these is a compile error rather than a vault nobody can open.
const _: () = {
    assert!(off::REAL_SALT == off::NAME + 20);
    assert!(off::REAL_NONCE == off::REAL_SALT + 32);
    assert!(off::TPM_KEY_NAME == off::REAL_NONCE + 24);
    assert!(off::TPM_BLOB_LEN == off::TPM_KEY_NAME + TPM_KEY_NAME_LEN);
    assert!(off::TPM_BLOB == off::TPM_BLOB_LEN + 2);
    assert!(off::REAL_CT_LEN == off::TPM_BLOB + TPM_BLOB_SLOT_LEN);
    assert!(off::KDF_ALGORITHM == off::REAL_CT_LEN + 4);
    assert!(off::KDF_M_COST == off::KDF_ALGORITHM + 1);
    assert!(off::KDF_T_COST == off::KDF_M_COST + 4);
    assert!(off::KDF_P_COST == off::KDF_T_COST + 4);
    assert!(off::RECOVERY_CODE_REQUIRED == off::KDF_P_COST + 4);
    assert!(off::HMAC == off::RECOVERY_CODE_REQUIRED + 1);
    assert!(HEADER_LEN == off::HMAC + 32);
};

/// Maximum length of a vault name, in bytes (ASCII, so also in characters).
pub const VAULT_NAME_MAX: usize = 20;

/// Length of the TPM key-name field: a UUID v4 string.
pub const TPM_KEY_NAME_LEN: usize = 36;

/// Length of the TPM blob slot. The actual blob is zero-padded into it, so the
/// header length does not vary with the size the platform happens to return.
pub const TPM_BLOB_SLOT_LEN: usize = 512;

use crate::vault::error::{HeaderError, PayloadError};

type HmacSha256 = Hmac<Sha256>;

/// Everything the header carries, as parsed.
///
/// The optional features are represented by [`Option`] rather than by empty
/// fields, so a caller cannot forget to check a length before using a salt.
#[derive(Debug)]
pub struct VaultHeader {
    pub vault_uuid: [u8; 16],
    pub vault_name: Option<String>,
    pub real_salt: [u8; 32],
    pub real_nonce: [u8; 24],
    pub real_ct_len: usize,
    /// The key-derivation algorithm and cost **this file's key was derived
    /// under**, already bounded by [`parse_header`].
    ///
    /// Not a `KdfParams` the caller may second-guess: every range check the
    /// accepted window names has already passed, so a caller may hand it
    /// straight to [`crate::crypto::kdf::SessionKey::for_salt`].
    pub kdf: KdfParams,
    /// Whether this container needs a recovery code as well as a password.
    ///
    /// Read by `vault::storage`'s decoder, which requires a
    /// [`crate::crypto::recovery_code::RecoveryCode`] when it is set and refuses
    /// the container before any derivation when one was not supplied. See the
    /// module docs.
    pub recovery_code_required: bool,
    /// `Some` when the vault is TPM-bound.
    pub tpm: Option<TpmFields>,
}

/// The TPM half of a header, present only when the vault is hardware-bound.
#[derive(Debug)]
pub struct TpmFields {
    /// UUID v4 string naming the key in the platform key store.
    pub key_name: String,
    /// The sealed blob; at most [`TPM_BLOB_SLOT_LEN`] bytes.
    pub blob: Vec<u8>,
}

impl VaultHeader {
    /// Byte range of the real ciphertext within the whole file.
    #[must_use]
    pub fn real_ct_range(&self) -> std::ops::Range<usize> {
        HEADER_LEN..HEADER_LEN + self.real_ct_len
    }

    /// Total body length this header describes.
    ///
    /// One block. The duress format's two padded halves are gone, and with them
    /// `body_half_len`: there is nothing left to disguise the size of, and no
    /// second password to disguise it from.
    #[must_use]
    pub fn body_len(&self) -> usize {
        self.real_ct_len
    }
}

/// Returns `true` if `name` is a valid vault name:
/// non-empty, max 20 chars, only ASCII alphanumeric or hyphen.
#[must_use]
pub fn validate_vault_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= VAULT_NAME_MAX
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

/// Returns `true` when `name` has the shape of a UUID v4 string — the only
/// thing AgamemLock ever writes into the TPM key-name field.
///
/// SECURITY: the field is read out of a file the process did not write and is
/// then handed to `NCryptOpenKey`/`NCryptDeleteKey` as a key name. The header
/// HMAC covers it, so a tampered name cannot reach the TPM on the normal path —
/// but "36 bytes of UTF-8" is a much wider contract than the code on either
/// side assumes. Pinning it to the shape actually produced keeps arbitrary text
/// out of the Windows key-store API and costs a real vault nothing.
fn is_uuid_key_name(name: &str) -> bool {
    name.len() == TPM_KEY_NAME_LEN
        && name.bytes().enumerate().all(|(i, b)| match i {
            8 | 13 | 18 | 23 => b == b'-',
            _ => b.is_ascii_hexdigit(),
        })
}

/// Returns `true` when `bytes` begins with an AgamemLock container header this
/// build can read.
///
/// Not a version probe — there is one readable version. This is the "is this one
/// of ours at all" check the file pickers use before spending an Argon2id
/// derivation on a file the user chose by hand.
#[must_use]
pub fn is_vault_container(bytes: &[u8]) -> bool {
    bytes.len() >= HEADER_LEN
        && &bytes[off::MAGIC..off::VERSION] == MAGIC
        && bytes[off::VERSION] == FORMAT_VERSION
}

/// Returns `true` when `bytes` is an AgamemLock container from a version this
/// build has dropped support for.
///
/// The file pickers use it to tell the user *why* their file was refused
/// instead of calling a real vault "invalid".
#[must_use]
pub fn is_legacy_container(bytes: &[u8]) -> bool {
    bytes.len() > off::VERSION
        && &bytes[off::MAGIC..off::VERSION] == MAGIC
        && bytes[off::VERSION] <= LAST_LEGACY_FORMAT_VERSION
        && bytes[off::VERSION] != 0
}

/// Parses the header at the start of `bytes`.
///
/// Does **not** verify the HMAC: the key for that comes from Argon2id over the
/// user's password, which the caller derives. Call
/// [`crate::vault::integrity::verify_header_hmac`] with `&bytes[..HEADER_LEN]`
/// once the key exists.
///
/// Every length this returns has already been checked against the buffer, so a
/// caller may slice with [`VaultHeader::real_ct_range`] without re-validating.
///
/// SECURITY — the key-derivation block is bounded here, and that is the only
/// place it can be. Those four fields have to be read before the HMAC can be
/// verified, because verifying it needs the key they describe; so a hostile file
/// gets to name a memory cost before anything has authenticated it. This
/// function is in front of every derivation in the project, so bounding them
/// here is what stops a declared cost from ever reaching an allocator. It is
/// also why an out-of-range file is [`HeaderError::Malformed`]: no password was
/// consulted to decide it, so it costs the failed-attempt throttle nothing.
///
/// # Errors
/// Returns [`HeaderError::Legacy`] for a container an older AgamemLock wrote,
/// and [`HeaderError::Malformed`] for anything else that is not a structurally
/// sound container: wrong magic, an unknown version, a short buffer, a name or
/// TPM field outside its stated bounds, a ciphertext length that does not fit
/// the body actually present, an unknown key-derivation algorithm, a cost
/// outside [`KdfParams`]' accepted ranges, or a recovery-code flag that is
/// neither `0x00` nor `0x01`.
///
/// Both answers are reached from plaintext bytes alone, with no password and no
/// key — which is why reporting the difference is safe. See
/// [`crate::vault::error`].
pub fn parse_header(bytes: &[u8]) -> Result<VaultHeader, HeaderError> {
    // The version check comes before the length check: every dropped format is
    // a different length from this one, and reporting an old vault as truncated
    // would hide the one fact the user needs.
    if bytes.len() > off::VERSION && &bytes[off::MAGIC..off::VERSION] == MAGIC {
        let version = bytes[off::VERSION];
        if version != FORMAT_VERSION {
            if version != 0 && version <= LAST_LEGACY_FORMAT_VERSION {
                return Err(HeaderError::Legacy);
            }
            return Err(HeaderError::Malformed);
        }
    } else {
        return Err(HeaderError::Malformed);
    }
    if bytes.len() < HEADER_LEN {
        return Err(HeaderError::Malformed);
    }

    let mut vault_uuid = [0u8; 16];
    vault_uuid.copy_from_slice(&bytes[off::UUID..off::NAME_LEN]);

    let name_len = bytes[off::NAME_LEN] as usize;
    if name_len > VAULT_NAME_MAX {
        return Err(HeaderError::Malformed);
    }
    let vault_name = if name_len == 0 {
        None
    } else {
        let raw = &bytes[off::NAME..off::NAME + name_len];
        // A name that is not the ASCII the writer promised is a structural
        // error, not something to render.
        let name = std::str::from_utf8(raw).map_err(|_| HeaderError::Malformed)?;
        if !validate_vault_name(name) {
            return Err(HeaderError::Malformed);
        }
        Some(name.to_string())
    };

    let mut real_salt = [0u8; 32];
    real_salt.copy_from_slice(&bytes[off::REAL_SALT..off::REAL_NONCE]);
    let mut real_nonce = [0u8; 24];
    real_nonce.copy_from_slice(&bytes[off::REAL_NONCE..off::TPM_KEY_NAME]);

    let tpm_blob_len =
        u16::from_le_bytes([bytes[off::TPM_BLOB_LEN], bytes[off::TPM_BLOB_LEN + 1]]) as usize;
    if tpm_blob_len > TPM_BLOB_SLOT_LEN {
        return Err(HeaderError::Malformed);
    }
    let tpm = if tpm_blob_len == 0 {
        None
    } else {
        let raw_name = &bytes[off::TPM_KEY_NAME..off::TPM_BLOB_LEN];
        let key_name = std::str::from_utf8(raw_name).map_err(|_| HeaderError::Malformed)?;
        if !is_uuid_key_name(key_name) {
            return Err(HeaderError::Malformed);
        }
        Some(TpmFields {
            key_name: key_name.to_string(),
            blob: bytes[off::TPM_BLOB..off::TPM_BLOB + tpm_blob_len].to_vec(),
        })
    };

    let real_ct_len = u32::from_le_bytes(
        bytes[off::REAL_CT_LEN..off::KDF_ALGORITHM]
            .try_into()
            .map_err(|_| HeaderError::Malformed)?,
    ) as usize;

    // A ciphertext shorter than a Poly1305 tag cannot be one.
    if real_ct_len < 16 {
        return Err(HeaderError::Malformed);
    }

    // The key-derivation block. Read, then bounded, then nothing else: no
    // allocation anywhere in this function is sized from any of it, and the
    // refusal below is reached before any caller can derive a key.
    let kdf = KdfParams {
        algorithm: KdfAlgorithm::from_id(bytes[off::KDF_ALGORITHM])
            .ok_or(HeaderError::Malformed)?,
        m_cost: read_u32(bytes, off::KDF_M_COST)?,
        t_cost: read_u32(bytes, off::KDF_T_COST)?,
        p_cost: read_u32(bytes, off::KDF_P_COST)?,
    };
    if !kdf.in_range() {
        return Err(HeaderError::Malformed);
    }

    // A flag is two values. Anything else is a file this build does not
    // understand, and accepting it as "no" would be inventing an answer for a
    // question a later version gives meaning to.
    let recovery_code_required = match bytes[off::RECOVERY_CODE_REQUIRED] {
        0x00 => false,
        0x01 => true,
        _ => return Err(HeaderError::Malformed),
    };

    // SECURITY: no container can need both second secrets. A backup is never
    // hardware-bound and a live vault never carries a recovery code, so a header
    // claiming both describes a file this build cannot have written and a
    // derivation it cannot perform. Refused here, from plaintext bytes, so the
    // ambiguity never reaches a key: see the module docs.
    if recovery_code_required && tpm.is_some() {
        return Err(HeaderError::Malformed);
    }

    let header = VaultHeader {
        vault_uuid,
        vault_name,
        real_salt,
        real_nonce,
        real_ct_len,
        kdf,
        recovery_code_required,
        tpm,
    };

    // The length has to describe a body this file actually has, or the range
    // the caller takes from the header is a panic waiting to happen.
    if bytes.len() < HEADER_LEN + header.body_len() {
        return Err(HeaderError::Malformed);
    }

    Ok(header)
}

/// A little-endian `u32` at `at`, with the buffer length already established.
///
/// `at` is always a named offset inside a header [`parse_header`] has length-
/// checked, so the `try_into` cannot fail; it is mapped rather than unwrapped
/// because a parser of a file the process did not write must not panic on any
/// input.
fn read_u32(bytes: &[u8], at: usize) -> Result<u32, HeaderError> {
    Ok(u32::from_le_bytes(
        bytes
            .get(at..at + 4)
            .ok_or(HeaderError::Malformed)?
            .try_into()
            .map_err(|_| HeaderError::Malformed)?,
    ))
}

/// Everything [`build_header`] needs. Grouped into one struct because eleven
/// positional arguments is how the old per-version builders became impossible
/// to call correctly.
pub struct HeaderFields<'a> {
    pub vault_uuid: &'a [u8; 16],
    pub vault_name: Option<&'a str>,
    pub real_salt: &'a [u8; 32],
    pub real_nonce: &'a [u8; 24],
    pub real_ct_len: usize,
    /// The algorithm and cost the key behind `hmac_key` was **actually** derived
    /// under — not what this build would have chosen.
    ///
    /// Every write path in this build passes
    /// [`crate::crypto::kdf::SessionKey::kdf`], so a vault opened under the
    /// parameters in its header is re-saved under those same parameters.
    pub kdf: KdfParams,
    /// Whether this container needs a recovery code as well as a password.
    ///
    /// `vault::storage::encode_vault` passes
    /// [`crate::crypto::kdf::SessionKey::requires_recovery_code`], so this is
    /// what the key in hand was actually made with rather than a separate
    /// opinion about it. [`build_header`] refuses to write it alongside `tpm`:
    /// the two second secrets are mutually exclusive.
    pub recovery_code_required: bool,
    /// `None` when the vault is not TPM-bound; the key name and blob slot are
    /// then written as zeros.
    pub tpm: Option<TpmHeaderFields<'a>>,
}

/// The TPM fields to write, when the vault is bound.
pub struct TpmHeaderFields<'a> {
    pub key_name: &'a str,
    pub blob: &'a [u8],
}

/// Builds a header and seals it with an HMAC over everything before the tag.
///
/// # Errors
/// Returns an error if the vault name, TPM key name or blob is out of bounds,
/// a ciphertext length will not fit a `u32`, the key-derivation parameters are
/// outside [`KdfParams`]' accepted ranges, or HMAC initialisation fails.
pub fn build_header(
    fields: &HeaderFields<'_>,
    hmac_key: &[u8],
) -> Result<[u8; HEADER_LEN], String> {
    let mut header = [0u8; HEADER_LEN];
    header[off::MAGIC..off::VERSION].copy_from_slice(MAGIC);
    header[off::VERSION] = FORMAT_VERSION;
    header[off::UUID..off::NAME_LEN].copy_from_slice(fields.vault_uuid);

    if let Some(name) = fields.vault_name {
        if !validate_vault_name(name) {
            return Err("Invalid vault name".to_string());
        }
        let name_bytes = name.as_bytes();
        header[off::NAME_LEN] =
            u8::try_from(name_bytes.len()).map_err(|_| "Invalid vault name".to_string())?;
        header[off::NAME..off::NAME + name_bytes.len()].copy_from_slice(name_bytes);
    }

    header[off::REAL_SALT..off::REAL_NONCE].copy_from_slice(fields.real_salt);
    header[off::REAL_NONCE..off::TPM_KEY_NAME].copy_from_slice(fields.real_nonce);

    if let Some(t) = &fields.tpm {
        if !is_uuid_key_name(t.key_name) {
            return Err("Invalid TPM key name".to_string());
        }
        if t.blob.is_empty() || t.blob.len() > TPM_BLOB_SLOT_LEN {
            return Err("TPM blob does not fit its slot".to_string());
        }
        header[off::TPM_KEY_NAME..off::TPM_BLOB_LEN].copy_from_slice(t.key_name.as_bytes());
        let blob_len = u16::try_from(t.blob.len())
            .map_err(|_| "TPM blob does not fit its slot".to_string())?;
        header[off::TPM_BLOB_LEN..off::TPM_BLOB].copy_from_slice(&blob_len.to_le_bytes());
        header[off::TPM_BLOB..off::TPM_BLOB + t.blob.len()].copy_from_slice(t.blob);
    }

    let real_ct_len = u32::try_from(fields.real_ct_len)
        .map_err(|_| "Ciphertext too large for header".to_string())?;
    header[off::REAL_CT_LEN..off::KDF_ALGORITHM].copy_from_slice(&real_ct_len.to_le_bytes());

    // SECURITY: the mutual exclusion, applied on the way out as well. Writing a
    // container that claims both second secrets would be writing one this build
    // then refuses to read, and `parse_header` does refuse it — so the defect
    // belongs here, at the save, rather than on somebody's next restore.
    if fields.recovery_code_required && fields.tpm.is_some() {
        return Err("a container cannot require a recovery code and be hardware-bound".to_string());
    }

    // The same ranges `parse_header` holds a file to, applied on the way out.
    // Writing a container this build would then refuse to read is a defect worth
    // failing the save for, not one to discover on the next unlock.
    fields.kdf.validate()?;
    header[off::KDF_ALGORITHM] = fields.kdf.algorithm.id();
    header[off::KDF_M_COST..off::KDF_T_COST].copy_from_slice(&fields.kdf.m_cost.to_le_bytes());
    header[off::KDF_T_COST..off::KDF_P_COST].copy_from_slice(&fields.kdf.t_cost.to_le_bytes());
    header[off::KDF_P_COST..off::RECOVERY_CODE_REQUIRED]
        .copy_from_slice(&fields.kdf.p_cost.to_le_bytes());
    header[off::RECOVERY_CODE_REQUIRED] = u8::from(fields.recovery_code_required);

    let mut mac =
        HmacSha256::new_from_slice(hmac_key).map_err(|e| format!("HMAC init failed: {e}"))?;
    mac.update(&header[0..off::HMAC]);
    let tag = mac.finalize().into_bytes();
    header[off::HMAC..HEADER_LEN].copy_from_slice(&tag);

    Ok(header)
}

/// Hard ceiling on a decoded payload, in bytes.
///
/// A full vault is [`MAX_NOTES`](crate::notes::model::MAX_NOTES) = 999 notes x
/// (16 id + 20 title chars + 9999 content chars + two timestamps + the two
/// bincode length prefixes + a 5-byte section — an `Option` tag and a `u32`
/// variant index), which is 40,129 bytes a note — just over 38 MiB for the vault
/// once every character is a 4-byte codepoint, plus the identity keypair, the
/// contact book and the seven section names (at most 7 x (8 + 48) bytes). Serialisation fails outright when this limit
/// is below the worst case, so it has to clear it: 48 MiB does, with headroom,
/// while still being a limit.
pub const MAX_PAYLOAD_BYTES: u64 = 48 * 1024 * 1024;

/// Hard ceiling on a whole `.agamemlock` file, in bytes — header plus body,
/// checked before the file is even read off disk.
///
/// SECURITY: decoding bounds the *decrypted* payload via [`MAX_PAYLOAD_BYTES`],
/// but every caller that hands it bytes — the main vault load, and the
/// restore/import file pickers in the UI — first calls `std::fs::read` on a
/// file it does not control the size of. That read allocates the whole file
/// before decoding ever runs, so the payload limit alone does not stop it.
/// 128 MiB is comfortably past the worst case a real vault reaches — one block
/// of just over 38 MiB — while still bounding the allocation a hostile or
/// corrupted file can force. It was sized for the duress format's two padded
/// blocks and is deliberately left where it is: lowering a ceiling that nothing
/// legitimate approaches buys nothing and would refuse files this build wrote.
pub const MAX_VAULT_FILE_BYTES: u64 = 128 * 1024 * 1024;

/// The bincode configuration used for both directions.
///
/// SECURITY: the configuration `bincode::serialize` / `bincode::deserialize`
/// use (fixint, little-endian), plus a size limit.
///
/// The limit is real on the *serialise* side, and it is deliberately not
/// trusted on the deserialise side, because bincode 1.3 does not honour it
/// there. `Options::deserialize` on a slice routes through
/// `internal::deserialize_seed`, whose first statement is
/// `let options = WithOtherLimit::new(options, Infinite)` — the configured
/// limit is replaced before the deserializer is built. Only the reader-based
/// `deserialize_from` keeps it, and that form does not check for trailing
/// bytes, which this format does want. So [`deserialize_payload`] bounds its
/// input explicitly instead of relying on the config, and this comment no
/// longer claims a protection the call does not get.
///
/// What bincode does still guarantee on a slice: `SliceReader::get_byte_slice`
/// length-checks against the remaining input before `get_byte_buffer` allocates,
/// and serde caps sequence pre-allocation at one MiB's worth of elements, so a
/// length field claiming 2^60 notes fails rather than aborting the process. The
/// explicit bound is defence in depth on top of that, and it is worth having:
/// this is the one input that arrives from outside the process, and reaching
/// here requires only that a payload passed Poly1305 — which for the exchange
/// format means only that the *sender* authenticated it.
///
/// Trailing bytes are rejected. They were allowed once, to accept a payload
/// shape an older build wrote; with one format there is one shape, and bytes
/// after it mean the input is not what it claims to be.
fn bincode_config() -> impl Options {
    bincode::DefaultOptions::new()
        .with_fixint_encoding()
        .with_limit(MAX_PAYLOAD_BYTES)
}

/// Serialises `VaultPayload` to bincode bytes.
///
/// The version byte is **stamped**, not taken from `payload.version`: it
/// describes the layout these bytes are in, and this function is the only thing
/// that knows what that layout is. Trusting the field would let a caller that
/// filled the struct by hand — a test fixture, a payload built from parts —
/// label the current layout as an older one, and [`deserialize_payload`]
/// dispatches on exactly that byte, so the vault it just wrote would be refused
/// as legacy on the next unlock. That is not a hypothetical: two test fixtures
/// mislabelled a payload the moment a second layout existed.
///
/// # Errors
/// Returns an error if bincode serialisation fails or the payload exceeds
/// [`MAX_PAYLOAD_BYTES`].
pub fn serialize_payload(payload: &VaultPayload) -> Result<Vec<u8>, String> {
    let mut bytes = bincode_config()
        .serialize(payload)
        .map_err(|e| format!("serialize failed: {e}"))?;
    // The first field of the struct is `version: u8`, and the encoding is
    // fixint, so byte 0 is that field and nothing else.
    *bytes
        .first_mut()
        .ok_or_else(|| "serialize failed: empty payload".to_string())? = PAYLOAD_VERSION;
    Ok(bytes)
}

/// Deserialises `VaultPayload` from bincode bytes — the current layout, and only
/// the current layout.
///
/// The payload's first field is its version byte, and it is read before
/// anything else is decoded:
///
/// * [`PAYLOAD_VERSION`] is decoded as the current shape;
/// * [`PAYLOAD_VERSION_BEFORE_CAPTURE_SETTING`] is decoded as the current shape
///   with its one missing last byte supplied as `false`: the layouts differ by
///   exactly the appended `screen_capture_protection` field, so this is the
///   current decoder, not a second shape, and the vault reads with protection
///   off (`REL-04`);
/// * `1..=`[`LAST_LEGACY_PAYLOAD_VERSION`] is a layout an older AgamemLock wrote,
///   and is refused as [`PayloadError::Legacy`] **without being parsed** — there
///   is no read path for it, and none is to be built (see [`PAYLOAD_VERSION`]
///   for why the old shapes were deleted rather than kept);
/// * anything else — `0`, a version from a future build, an empty buffer — is
///   [`PayloadError::Malformed`].
///
/// Reaching this function means the header HMAC and the Poly1305 tag have both
/// verified, so neither refusal is a verdict on the password. `vault::storage`
/// widens them into [`crate::vault::error::UnlockFailure::Legacy`] and
/// [`crate::vault::error::UnlockFailure::Malformed`], which cost the
/// failed-attempt throttle nothing — exactly what a payload that would not
/// decode always cost.
///
/// A value no field of the current layout can hold — a section index past the
/// seventh, an `Option` discriminant other than 0 or 1 — is bincode's own
/// decode error and therefore `Malformed`, never a panic.
///
/// # Errors
/// [`PayloadError::Legacy`] for an older layout, and [`PayloadError::Malformed`]
/// for bytes that are not the current one: malformed, too short, carrying
/// trailing bytes, or larger than [`MAX_PAYLOAD_BYTES`].
pub fn deserialize_payload(bytes: &[u8]) -> Result<VaultPayload, PayloadError> {
    // SECURITY: the size cap `bincode_config` declares is dropped by bincode on
    // the slice-deserialise path, so it is applied here where it actually runs.
    if bytes.len() as u64 > MAX_PAYLOAD_BYTES {
        return Err(PayloadError::Malformed);
    }
    match bytes.first().copied() {
        Some(PAYLOAD_VERSION) => bincode_config()
            .deserialize::<VaultPayload>(bytes)
            .map_err(|_| PayloadError::Malformed),
        Some(PAYLOAD_VERSION_BEFORE_CAPTURE_SETTING) => {
            // The version-6 bytes, then the one byte version 7 appended:
            // `false`, which fixint bincode writes as a single zero. The copy is
            // decrypted content, so it is wiped whatever the decode says.
            let mut current = zeroize::Zeroizing::new(Vec::with_capacity(bytes.len() + 1));
            current.extend_from_slice(bytes);
            current.push(0);
            let mut payload = bincode_config()
                .deserialize::<VaultPayload>(&current)
                .map_err(|_| PayloadError::Malformed)?;
            payload.version = PAYLOAD_VERSION;
            Ok(payload)
        }
        Some(version) if version != 0 && version <= LAST_LEGACY_PAYLOAD_VERSION => {
            Err(PayloadError::Legacy)
        }
        _ => Err(PayloadError::Malformed),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &[u8] = b"unit-test-hmac-key-32-bytes-ok!!";
    const UUID: [u8; 16] = [0xABu8; 16];
    const SALT: [u8; 32] = [0x11u8; 32];
    const NONCE: [u8; 24] = [0x33u8; 24];
    const TPM_KEY_NAME: &str = "12345678-1234-1234-1234-123456789abc";

    fn fields<'a>(name: Option<&'a str>, tpm: Option<TpmHeaderFields<'a>>) -> HeaderFields<'a> {
        HeaderFields {
            vault_uuid: &UUID,
            vault_name: name,
            real_salt: &SALT,
            real_nonce: &NONCE,
            real_ct_len: 2048,
            kdf: KdfParams::DEFAULT,
            recovery_code_required: false,
            tpm,
        }
    }

    /// A parameter set inside the accepted range and different from the default
    /// in all three costs.
    fn non_default_params() -> KdfParams {
        KdfParams {
            algorithm: KdfAlgorithm::Argon2id,
            m_cost: KdfParams::MIN_M_COST,
            t_cost: 2,
            p_cost: 1,
        }
    }

    fn tpm_fields() -> TpmHeaderFields<'static> {
        TpmHeaderFields {
            key_name: TPM_KEY_NAME,
            blob: &[0xCDu8; 300],
        }
    }

    /// Builds a whole file: the header plus a body of the size it claims, so
    /// `parse_header`'s bounds checks are satisfied.
    fn file_with(header: &[u8; HEADER_LEN], real_ct_len: usize) -> Vec<u8> {
        let mut bytes = header.to_vec();
        bytes.resize(HEADER_LEN + real_ct_len, 0);
        bytes
    }

    // ── The header round-trips in both shapes ────────────────────────────────

    #[test]
    fn a_header_with_no_optional_fields_round_trips() {
        let header = build_header(&fields(Some("MyVault"), None), KEY).unwrap();
        let bytes = file_with(&header, 2048);
        let h = parse_header(&bytes).unwrap();

        assert_eq!(h.vault_uuid, UUID);
        assert_eq!(h.vault_name.as_deref(), Some("MyVault"));
        assert_eq!(h.real_salt, SALT);
        assert_eq!(h.real_nonce, NONCE);
        assert_eq!(h.real_ct_len, 2048);
        assert_eq!(h.kdf, KdfParams::DEFAULT);
        assert!(!h.recovery_code_required);
        assert!(h.tpm.is_none());
        assert_eq!(h.body_len(), 2048);
        assert_eq!(h.real_ct_range(), HEADER_LEN..HEADER_LEN + 2048);
    }

    #[test]
    fn a_header_with_tpm_round_trips() {
        let header = build_header(&fields(None, Some(tpm_fields())), KEY).unwrap();
        let bytes = file_with(&header, 2048);
        let h = parse_header(&bytes).unwrap();

        let t = h.tpm.as_ref().expect("the TPM fields came back empty");
        assert_eq!(t.key_name, TPM_KEY_NAME);
        assert_eq!(t.blob.len(), 300);
        assert!(t.blob.iter().all(|&b| b == 0xCD));
    }

    /// Bound or not, the header is the same length and the same version — that
    /// is the whole point of one format.
    #[test]
    fn every_combination_is_the_same_length_and_version() {
        for tpm in [None, Some(tpm_fields())] {
            let header = build_header(&fields(Some("V"), tpm), KEY).unwrap();
            assert_eq!(header.len(), HEADER_LEN);
            assert_eq!(&header[0..8], MAGIC);
            assert_eq!(header[8], FORMAT_VERSION);
        }
    }

    /// …and the body is one block either way. It was two while `0x06` carried a
    /// duress decoy, which is what `body_half_len` existed to pad; `0x07`'s
    /// destroy verifier lived in the header and never added a block at all.
    #[test]
    fn the_body_is_one_block_whatever_is_turned_on() {
        for tpm in [None, Some(tpm_fields())] {
            let header = build_header(&fields(Some("V"), tpm), KEY).unwrap();
            let h = parse_header(&file_with(&header, 2048)).unwrap();
            assert_eq!(h.body_len(), 2048);
            assert_eq!(h.body_len(), h.real_ct_len);
        }
    }

    /// The unset TPM fields are *present and zeroed*, not absent.
    #[test]
    fn unset_optional_fields_are_written_as_zeros() {
        let header = build_header(&fields(None, None), KEY).unwrap();
        assert!(
            header[off::TPM_KEY_NAME..off::TPM_BLOB]
                .iter()
                .all(|&b| b == 0),
            "the TPM key name and blob length should be zeroed when unused"
        );
        assert!(
            header[off::TPM_BLOB..off::REAL_CT_LEN]
                .iter()
                .all(|&b| b == 0),
            "the TPM blob slot should be zeroed when unused"
        );
    }

    /// Nothing sits between the TPM blob slot and the ciphertext length any
    /// more. `0x07` put a 66-byte destroy verifier there; this pins the gap
    /// shut so re-adding a field cannot silently shift the layout.
    #[test]
    fn the_header_has_no_room_left_between_the_tpm_slot_and_the_length() {
        assert_eq!(off::REAL_CT_LEN, off::TPM_BLOB + TPM_BLOB_SLOT_LEN);
        assert_eq!(HEADER_LEN, off::HMAC + 32);
        assert_eq!(HEADER_LEN, 702);
    }

    /// The key-derivation block is where the module docs say it is, is contiguous
    /// with the fields on either side of it, and is inside the HMAC.
    ///
    /// The last clause is the one that matters: the parameters are read before
    /// the HMAC can be verified, and what makes that safe is that tampering with
    /// them produces a different key and so a failing HMAC. A block that fell
    /// outside the signed range would be a field anyone could rewrite without
    /// detection.
    #[test]
    fn the_key_derivation_block_is_authenticated_header_material() {
        assert_eq!(off::KDF_ALGORITHM, 656);
        assert_eq!(off::KDF_M_COST, 657);
        assert_eq!(off::KDF_T_COST, 661);
        assert_eq!(off::KDF_P_COST, 665);
        assert_eq!(off::RECOVERY_CODE_REQUIRED, 669);
        assert_eq!(off::HMAC, 670);
        // No gap in front of it, and none behind it.
        assert_eq!(off::KDF_ALGORITHM, off::REAL_CT_LEN + 4);
        assert_eq!(off::HMAC, off::RECOVERY_CODE_REQUIRED + 1);
        // Every byte of it is inside what the HMAC covers.
        for at in [
            off::KDF_ALGORITHM,
            off::KDF_M_COST,
            off::KDF_T_COST,
            off::KDF_P_COST,
            off::RECOVERY_CODE_REQUIRED,
        ] {
            assert!(at < off::HMAC, "{at} is outside the authenticated range");
        }
    }

    /// The parameters a header is built with are the parameters it comes back
    /// with — not the default.
    #[test]
    fn the_key_derivation_parameters_round_trip() {
        let params = non_default_params();
        let mut f = fields(Some("Vault"), None);
        f.kdf = params;
        let header = build_header(&f, KEY).unwrap();
        let h = parse_header(&file_with(&header, 2048)).unwrap();
        assert_eq!(h.kdf, params);
        assert_ne!(h.kdf, KdfParams::DEFAULT);
        // …and the bytes are where the layout says, little-endian.
        assert_eq!(header[off::KDF_ALGORITHM], KdfAlgorithm::Argon2id.id());
        assert_eq!(
            u32::from_le_bytes(header[off::KDF_M_COST..off::KDF_T_COST].try_into().unwrap()),
            params.m_cost
        );
        assert_eq!(
            u32::from_le_bytes(header[off::KDF_T_COST..off::KDF_P_COST].try_into().unwrap()),
            params.t_cost
        );
        assert_eq!(
            u32::from_le_bytes(
                header[off::KDF_P_COST..off::RECOVERY_CODE_REQUIRED]
                    .try_into()
                    .unwrap()
            ),
            params.p_cost
        );
    }

    /// Every container this build writes declares the default profile and says
    /// no recovery code is needed.
    ///
    /// The second half is this phase's whole commitment about that flag: it is
    /// carried and validated, and nothing sets it.
    #[test]
    fn every_header_this_build_writes_declares_the_default_profile_and_no_recovery_code() {
        for tpm in [None, Some(tpm_fields())] {
            let header = build_header(&fields(Some("V"), tpm), KEY).unwrap();
            assert_eq!(header[off::KDF_ALGORITHM], KdfAlgorithm::Argon2id.id());
            let h = parse_header(&file_with(&header, 2048)).unwrap();
            assert_eq!(h.kdf, KdfParams::DEFAULT);
            assert_eq!(header[off::RECOVERY_CODE_REQUIRED], 0x00);
            assert!(!h.recovery_code_required);
        }
    }

    /// The flag is carried both ways, and only its two legal bytes parse.
    #[test]
    fn the_recovery_code_flag_is_carried_and_validated() {
        let mut f = fields(Some("Vault"), None);
        f.recovery_code_required = true;
        let header = build_header(&f, KEY).unwrap();
        assert_eq!(header[off::RECOVERY_CODE_REQUIRED], 0x01);
        let h = parse_header(&file_with(&header, 2048)).unwrap();
        assert!(h.recovery_code_required);

        // Every other byte is a file this build does not understand.
        for byte in [0x02u8, 0x7F, 0x80, 0xFF] {
            let mut bytes = file_with(&build_header(&fields(None, None), KEY).unwrap(), 2048);
            bytes[off::RECOVERY_CODE_REQUIRED] = byte;
            assert_eq!(
                parse_header(&bytes).unwrap_err(),
                HeaderError::Malformed,
                "recovery flag {byte:#04x} was accepted"
            );
        }
    }

    /// A cost outside the accepted range is a malformed container.
    ///
    /// SECURITY: this is the resource-exhaustion control, stated at the only
    /// layer that can enforce it — the parameters are read before the HMAC can
    /// be verified, so this refusal is what stands between a declared 4 TiB
    /// memory cost and an allocator. `Malformed` is also the right *category*:
    /// no password was consulted, so it charges the throttle nothing.
    #[test]
    fn a_cost_outside_the_accepted_range_is_malformed() {
        let header = build_header(&fields(None, None), KEY).unwrap();
        let cases: [(usize, u32); 12] = [
            (off::KDF_M_COST, 0),
            (off::KDF_M_COST, 1),
            (off::KDF_M_COST, KdfParams::MIN_M_COST - 1),
            (off::KDF_M_COST, KdfParams::MAX_M_COST + 1),
            (off::KDF_M_COST, u32::MAX),
            (off::KDF_T_COST, 0),
            (off::KDF_T_COST, KdfParams::MAX_T_COST + 1),
            (off::KDF_T_COST, u32::MAX),
            (off::KDF_P_COST, 0),
            (off::KDF_P_COST, KdfParams::MAX_P_COST + 1),
            (off::KDF_P_COST, 1_000_000),
            (off::KDF_P_COST, u32::MAX),
        ];
        for (at, value) in cases {
            let mut bytes = file_with(&header, 2048);
            bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
            assert_eq!(
                parse_header(&bytes).unwrap_err(),
                HeaderError::Malformed,
                "offset {at} = {value} was accepted"
            );
        }
        // …and each boundary itself is accepted, so the test is about the range
        // rather than about the fields being rejected outright.
        for (at, value) in [
            (off::KDF_M_COST, KdfParams::MIN_M_COST),
            (off::KDF_M_COST, KdfParams::MAX_M_COST),
            (off::KDF_T_COST, KdfParams::MIN_T_COST),
            (off::KDF_T_COST, KdfParams::MAX_T_COST),
            (off::KDF_P_COST, KdfParams::MIN_P_COST),
            (off::KDF_P_COST, KdfParams::MAX_P_COST),
        ] {
            let mut bytes = file_with(&header, 2048);
            bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
            assert!(
                parse_header(&bytes).is_ok(),
                "offset {at} = {value} is a boundary and must be accepted"
            );
        }
    }

    /// An algorithm identifier this build does not know is a malformed
    /// container — never a legacy one, and never an authentication failure.
    ///
    /// `Legacy` would be a lie: the *container* version is one this build reads,
    /// so there is no older AgamemLock to point the user at. What the file names
    /// is a derivation this build cannot perform.
    #[test]
    fn an_unknown_key_derivation_algorithm_is_malformed() {
        let header = build_header(&fields(None, None), KEY).unwrap();
        for id in [0x00u8, 0x02, 0x03, 0x10, 0x7F, 0xFF] {
            let mut bytes = file_with(&header, 2048);
            bytes[off::KDF_ALGORITHM] = id;
            assert_eq!(
                parse_header(&bytes).unwrap_err(),
                HeaderError::Malformed,
                "algorithm {id:#04x} was accepted"
            );
            // Not mistaken for an old container: the version byte is current.
            assert!(!is_legacy_container(&bytes));
        }
        // The one byte that is a known algorithm still parses.
        let mut bytes = file_with(&header, 2048);
        bytes[off::KDF_ALGORITHM] = KdfAlgorithm::ARGON2ID_ID;
        assert!(parse_header(&bytes).is_ok());
    }

    /// The builder refuses to write a container this build would then refuse to
    /// read.
    #[test]
    fn the_builder_refuses_parameters_outside_the_accepted_range() {
        for params in [
            KdfParams {
                m_cost: KdfParams::MIN_M_COST - 1,
                ..KdfParams::DEFAULT
            },
            KdfParams {
                m_cost: KdfParams::MAX_M_COST + 1,
                ..KdfParams::DEFAULT
            },
            KdfParams {
                t_cost: 0,
                ..KdfParams::DEFAULT
            },
            KdfParams {
                p_cost: KdfParams::MAX_P_COST + 1,
                ..KdfParams::DEFAULT
            },
        ] {
            let mut f = fields(Some("Vault"), None);
            f.kdf = params;
            let error = build_header(&f, KEY).unwrap_err();
            assert!(error.contains("out of range"), "{error}");
        }
    }

    // ── Rejection ────────────────────────────────────────────────────────────

    #[test]
    fn the_magic_and_version_are_both_required() {
        let header = build_header(&fields(None, None), KEY).unwrap();

        let mut wrong_magic = file_with(&header, 2048);
        wrong_magic[0] = b'Z';
        assert!(parse_header(&wrong_magic).is_err());
        assert!(!is_vault_container(&wrong_magic));

        // Nothing but the current version parses.
        for v in [
            0x00u8, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x0A, 0xFF,
        ] {
            let mut bytes = file_with(&header, 2048);
            bytes[8] = v;
            assert!(
                parse_header(&bytes).is_err(),
                "version {v:#04x} was accepted"
            );
            assert!(!is_vault_container(&bytes));
        }
    }

    // ── The formats this build dropped ───────────────────────────────────────

    /// A vault an older AgamemLock wrote is refused with its own message.
    ///
    /// The generic integrity error reads as "wrong password", so a user whose
    /// file is simply too old would retype it — and walk into the failed-attempt
    /// throttle — for a vault no password will ever open. `0x08` is the format
    /// with no key-derivation block, `0x07` the destroy-password format, `0x06`
    /// the duress one, and `0x01`–`0x05` the lineage before them.
    #[test]
    fn a_container_from_an_older_version_says_so_instead_of_failing_integrity() {
        let header = build_header(&fields(None, None), KEY).unwrap();
        for v in [
            0x01u8,
            0x02,
            0x03,
            0x04,
            0x05,
            0x06,
            0x07,
            LAST_LEGACY_FORMAT_VERSION,
        ] {
            let mut bytes = file_with(&header, 2048);
            bytes[8] = v;
            assert_eq!(
                parse_header(&bytes).unwrap_err(),
                HeaderError::Legacy,
                "version {v:#04x} did not report as a legacy container"
            );
            assert!(is_legacy_container(&bytes), "version {v:#04x}");
            assert!(!is_vault_container(&bytes));
        }
    }

    /// The version this build replaced is exactly the highest legacy one, and
    /// the current version is one above it.
    #[test]
    fn the_dropped_versions_stop_one_below_the_current_one() {
        assert_eq!(FORMAT_VERSION, 0x09);
        assert_eq!(LAST_LEGACY_FORMAT_VERSION, 0x08);
        assert_eq!(LAST_LEGACY_FORMAT_VERSION + 1, FORMAT_VERSION);
    }

    /// A file of the **previous** container version is refused as legacy, not as
    /// malformed and not as an authentication failure.
    ///
    /// Stated on its own because `0x08` is the one version anybody might still
    /// have a file of: it is what this repository shipped before the
    /// key-derivation block existed. There is no migration — nothing was in the
    /// field — so the only thing the user is owed is the truth about why the file
    /// will not open, which is what `Legacy` carries.
    #[test]
    fn a_file_of_the_previous_container_version_is_refused_as_legacy() {
        let header = build_header(&fields(Some("Vault"), None), KEY).unwrap();
        let mut bytes = file_with(&header, 2048);
        bytes[off::VERSION] = 0x08;
        assert_eq!(bytes[off::VERSION], LAST_LEGACY_FORMAT_VERSION);
        assert_eq!(parse_header(&bytes).unwrap_err(), HeaderError::Legacy);
        assert!(is_legacy_container(&bytes));
        assert!(!is_vault_container(&bytes));
        // A `0x08` header was 688 bytes, so a real one is shorter than this
        // build's — and still reports as legacy rather than as truncated,
        // because the version is read before the length.
        let mut short = vec![0u8; 688];
        short[..8].copy_from_slice(MAGIC);
        short[off::VERSION] = 0x08;
        assert_eq!(parse_header(&short).unwrap_err(), HeaderError::Legacy);
    }

    /// A version this build has never heard of is not "too old" — it is not a
    /// vault, and "malformed" is the honest answer.
    #[test]
    fn a_version_above_the_current_one_is_not_reported_as_legacy() {
        let header = build_header(&fields(None, None), KEY).unwrap();
        for v in [0x0Au8, 0x40, 0xFF] {
            let mut bytes = file_with(&header, 2048);
            bytes[8] = v;
            assert_eq!(parse_header(&bytes).unwrap_err(), HeaderError::Malformed);
            assert!(!is_legacy_container(&bytes));
        }
        // …and neither is a file that is not ours at all.
        let mut not_ours = file_with(&header, 2048);
        not_ours[0] = b'Z';
        assert!(!is_legacy_container(&not_ours));
    }

    /// A `0x08` header is 688 bytes, a `0x07` one 754 and a `0x06` one 748 —
    /// none of them this build's 702, and a *truncated* old file is shorter
    /// still. Either way the version has to be read before the length is
    /// checked, or the user is told their vault is damaged when it is merely
    /// old.
    #[test]
    fn a_short_legacy_container_still_reports_as_legacy() {
        let mut old = vec![0u8; HEADER_LEN - 5];
        old[..8].copy_from_slice(MAGIC);
        old[8] = LAST_LEGACY_FORMAT_VERSION;
        assert_eq!(parse_header(&old).unwrap_err(), HeaderError::Legacy);
    }

    /// Everything `parse_header` refuses that is not a legacy container reports
    /// as malformed, and never as anything a password could fix.
    ///
    /// The categories are the contract now, so the cases are asserted against
    /// the type rather than against a message that a copy-edit could change.
    #[test]
    fn every_other_structural_refusal_is_malformed() {
        let header = build_header(&fields(None, None), KEY).unwrap();

        // Not ours at all.
        let mut not_ours = file_with(&header, 2048);
        not_ours[0] = b'Z';
        assert_eq!(parse_header(&not_ours).unwrap_err(), HeaderError::Malformed);

        // Too short to hold a header.
        assert_eq!(
            parse_header(&header[..HEADER_LEN - 1]).unwrap_err(),
            HeaderError::Malformed
        );

        // A name length past the maximum.
        let mut long_name = file_with(&header, 2048);
        long_name[off::NAME_LEN] = u8::try_from(VAULT_NAME_MAX + 1).unwrap();
        assert_eq!(
            parse_header(&long_name).unwrap_err(),
            HeaderError::Malformed
        );

        // A body shorter than the header says.
        let short_body = file_with(&header, 8);
        assert_eq!(
            parse_header(&short_body).unwrap_err(),
            HeaderError::Malformed
        );
    }

    #[test]
    fn a_short_buffer_is_rejected() {
        let header = build_header(&fields(None, None), KEY).unwrap();
        assert!(parse_header(&[]).is_err());
        assert!(parse_header(&header[..HEADER_LEN - 1]).is_err());
        // Header present, body missing.
        assert!(parse_header(&header).is_err());
    }

    #[test]
    fn a_body_shorter_than_the_lengths_claim_is_rejected() {
        let header = build_header(&fields(None, None), KEY).unwrap();
        let mut bytes = file_with(&header, 2048);
        bytes.truncate(bytes.len() - 1);
        assert!(parse_header(&bytes).is_err());
    }

    #[test]
    fn a_ciphertext_shorter_than_a_poly1305_tag_is_rejected() {
        let mut f = fields(None, None);
        f.real_ct_len = 8;
        let header = build_header(&f, KEY).unwrap();
        assert!(parse_header(&file_with(&header, 8)).is_err());
    }

    #[test]
    fn an_out_of_range_name_length_is_rejected() {
        let header = build_header(&fields(Some("Named"), None), KEY).unwrap();
        let mut bytes = file_with(&header, 2048);
        bytes[25] = 21; // past VAULT_NAME_MAX
        assert!(parse_header(&bytes).is_err());
    }

    #[test]
    fn a_tpm_blob_longer_than_its_slot_is_rejected() {
        let header = build_header(&fields(None, Some(tpm_fields())), KEY).unwrap();
        let mut bytes = file_with(&header, 2048);
        let over = u16::try_from(TPM_BLOB_SLOT_LEN + 1).unwrap();
        bytes[138..140].copy_from_slice(&over.to_le_bytes());
        assert!(parse_header(&bytes).is_err());
    }

    /// SECURITY: the key name is handed to the Windows key-store API, so it has
    /// to be the shape this application writes and nothing else.
    #[test]
    fn a_tpm_key_name_that_is_not_uuid_shaped_is_rejected() {
        assert!(is_uuid_key_name(TPM_KEY_NAME));
        for bad in [
            "",
            "not-a-uuid",
            "12345678-1234-1234-1234-123456789abcd",
            "12345678_1234_1234_1234_123456789abc",
            "gggggggg-1234-1234-1234-123456789abc",
        ] {
            assert!(!is_uuid_key_name(bad), "{bad:?} was accepted as a key name");
            assert!(build_header(
                &fields(
                    None,
                    Some(TpmHeaderFields {
                        key_name: bad,
                        blob: &[1u8; 8],
                    })
                ),
                KEY
            )
            .is_err());
        }

        // …and a header carrying one is refused on the way back in.
        let header = build_header(&fields(None, Some(tpm_fields())), KEY).unwrap();
        let mut bytes = file_with(&header, 2048);
        bytes[102] = b'!';
        assert!(parse_header(&bytes).is_err());
    }

    #[test]
    fn an_empty_or_oversized_tpm_blob_is_refused_by_the_builder() {
        for blob in [vec![], vec![0u8; TPM_BLOB_SLOT_LEN + 1]] {
            assert!(build_header(
                &fields(
                    None,
                    Some(TpmHeaderFields {
                        key_name: TPM_KEY_NAME,
                        blob: &blob,
                    })
                ),
                KEY
            )
            .is_err());
        }
    }

    // ── Vault names ──────────────────────────────────────────────────────────

    #[test]
    fn validate_vault_name_accepts_what_the_ui_allows() {
        for name in ["a", "MyVault", "my-vault-2024", &"x".repeat(VAULT_NAME_MAX)] {
            assert!(validate_vault_name(name), "{name:?} was rejected");
        }
    }

    #[test]
    fn validate_vault_name_rejects_everything_else() {
        for name in [
            "",
            &"x".repeat(VAULT_NAME_MAX + 1),
            "has space",
            "under_score",
            "emoji\u{1F512}",
            "slash/name",
        ] {
            assert!(!validate_vault_name(name), "{name:?} was accepted");
        }
    }

    #[test]
    fn a_name_at_the_limit_round_trips_and_an_invalid_one_is_refused() {
        let max = "x".repeat(VAULT_NAME_MAX);
        let header = build_header(&fields(Some(&max), None), KEY).unwrap();
        let parsed = parse_header(&file_with(&header, 2048)).unwrap();
        assert_eq!(parsed.vault_name.as_deref(), Some(max.as_str()));

        assert!(build_header(&fields(Some("bad name"), None), KEY).is_err());
    }

    // ── Payload serialisation ────────────────────────────────────────────────

    #[test]
    fn a_payload_round_trips_through_bincode() {
        let mut payload = VaultPayload::new(1_700_000_000);
        payload
            .add_note([9u8; 16], "Title", "content", 1_700_000_000)
            .unwrap();
        let bytes = serialize_payload(&payload).unwrap();
        let back = deserialize_payload(&bytes).unwrap();

        assert_eq!(back.created_at, payload.created_at);
        assert_eq!(back.notes.len(), 1);
        assert_eq!(back.notes[0].title, "Title");
        assert_eq!(back.notes[0].content, "content");
    }

    #[test]
    fn an_empty_payload_round_trips() {
        let payload = VaultPayload::new(0);
        let back = deserialize_payload(&serialize_payload(&payload).unwrap()).unwrap();
        assert!(back.notes.is_empty());
        assert!(back.contacts.is_empty());
        assert!(back.identity.is_none());
    }

    // ── Payload versioning ──────────────────────────────────────────────────

    /// The one note the fixtures carry.
    fn fixture_notes() -> Vec<crate::notes::model::Note> {
        vec![
            crate::notes::model::Note::new([7u8; 16], "Old note", "old secret", 1_700_000_000)
                .unwrap(),
        ]
    }

    /// A current payload with a note, a modified time and a timeout set.
    fn fixture_current(autolock_minutes: u16) -> VaultPayload {
        let mut payload = VaultPayload::new(1_700_000_000);
        payload.modified_at = 1_700_000_001;
        payload.autolock_minutes = autolock_minutes;
        payload.notes = fixture_notes();
        payload
    }

    /// The current shape round-trips, including a timeout no `u8` could hold.
    #[test]
    fn the_current_payload_round_trips_an_eight_hour_timeout() {
        let mut payload = VaultPayload::new(1_700_000_000);
        payload.autolock_minutes = 480;
        let back = deserialize_payload(&serialize_payload(&payload).unwrap()).unwrap();
        assert_eq!(back.autolock_minutes, 480);
        assert_eq!(back.version, PAYLOAD_VERSION);
    }

    /// A recorded id survives the round trip, and the log is not something the
    /// reader invents: two entries out, two entries back.
    #[test]
    fn the_import_log_round_trips() {
        let mut payload = fixture_current(15);
        payload.record_imported_message_id([1u8; 16], 1_700_000_100);
        payload.record_imported_message_id([2u8; 16], 1_700_000_200);

        let back = deserialize_payload(&serialize_payload(&payload).unwrap()).unwrap();
        assert_eq!(
            back.imported_message_ids,
            vec![([1u8; 16], 1_700_000_100), ([2u8; 16], 1_700_000_200)]
        );
    }

    /// The written version byte describes the layout, whatever the in-memory
    /// `version` field happens to say.
    ///
    /// A payload built by hand — a test fixture, or a struct assembled from
    /// parts — can carry any value in that field. Writing it verbatim would
    /// label the current layout as the older one, and the read path dispatches
    /// on that byte, so the vault would come back parsed through the wrong
    /// shape.
    #[test]
    fn the_version_byte_is_stamped_not_taken_from_the_struct() {
        let mut payload = VaultPayload::new(1_700_000_000);
        payload.autolock_minutes = 480;
        payload.version = LAST_LEGACY_PAYLOAD_VERSION; // a lie, as a fixture might set

        let bytes = serialize_payload(&payload).unwrap();
        assert_eq!(bytes.first().copied(), Some(PAYLOAD_VERSION));

        // …and it therefore reads back through the current shape, intact.
        let back = deserialize_payload(&bytes).unwrap();
        assert_eq!(back.autolock_minutes, 480);
        assert_eq!(back.version, PAYLOAD_VERSION);
    }

    /// `REL-04`: the setting round-trips in both states, and a new vault has it
    /// **on** (`N3`, 2026-12-15).
    ///
    /// Changed intentionally for `N3`: until then this test was
    /// `the_capture_setting_round_trips_and_starts_off` and pinned the
    /// `REL-04` default, off. The round trip itself is unchanged.
    #[test]
    fn the_capture_setting_round_trips_and_starts_on() {
        assert!(VaultPayload::new(0).screen_capture_protection);
        // …and the byte on disk says so: a new vault's payload ends in `1`.
        assert_eq!(
            serialize_payload(&VaultPayload::new(0)).unwrap().last(),
            Some(&1)
        );
        for on in [false, true] {
            let mut payload = fixture_current(30);
            payload.screen_capture_protection = on;
            let back = deserialize_payload(&serialize_payload(&payload).unwrap()).unwrap();
            assert_eq!(back.screen_capture_protection, on);
            assert_eq!(back.autolock_minutes, 30);
            assert_eq!(back.notes.len(), 1);
        }
    }

    /// `REL-04`: a vault written before the setting existed — payload version 6,
    /// which is version 7 without its last byte — opens with every note intact
    /// and protection **off**.
    ///
    /// `N3` (2026-12-15) left this as it is, on purpose: off is the value a
    /// pre-setting file stores, not the default for new vaults, and existing
    /// vaults are not migrated. The fixture below starts from a new vault's
    /// payload — protection on — so this also shows the new-vault default does
    /// not leak into the decoder.
    ///
    /// The version-6 bytes are made the way the previous build made them: the
    /// current encoding of the same payload with the appended byte removed and
    /// the version byte set back to 6. That they are exactly what version 6
    /// wrote is what `the_v6_prefix_of_a_current_payload_is_byte_identical`
    /// holds.
    #[test]
    fn a_version_6_payload_reads_with_capture_protection_off() {
        let mut payload = fixture_current(240);
        payload.screen_capture_protection = true;
        let mut v6 = serialize_payload(&payload).unwrap();
        assert_eq!(v6.pop(), Some(1), "the setting is the last byte");
        v6[0] = PAYLOAD_VERSION_BEFORE_CAPTURE_SETTING;

        let back = deserialize_payload(&v6).unwrap();
        assert!(!back.screen_capture_protection);
        assert_eq!(back.version, PAYLOAD_VERSION);
        assert_eq!(back.autolock_minutes, 240);
        assert_eq!(back.notes[0].title, "Old note");
        assert_eq!(back.notes[0].content, "old secret");

        // A version-7 payload cut short is not a version-6 one: it is refused.
        let mut cut = serialize_payload(&payload).unwrap();
        cut.pop();
        assert_eq!(
            deserialize_payload(&cut).unwrap_err(),
            PayloadError::Malformed
        );
        // …and a version-6 payload with a byte too many is refused as well.
        let mut long = v6.clone();
        long.push(0);
        long.push(0);
        assert_eq!(
            deserialize_payload(&long).unwrap_err(),
            PayloadError::Malformed
        );
    }

    /// The appended field moves nothing: every byte before it is the same in
    /// both states of the setting, so the version-6 prefix is byte for byte what
    /// version 6 wrote for the same payload.
    #[test]
    fn the_v6_prefix_of_a_current_payload_is_byte_identical() {
        let mut off = fixture_current(15);
        off.record_imported_message_id([3u8; 16], 1_700_000_300);
        // Set explicitly since `N3`: a new vault's payload starts with it on.
        off.screen_capture_protection = false;
        let mut on = fixture_current(15);
        on.record_imported_message_id([3u8; 16], 1_700_000_300);
        on.screen_capture_protection = true;
        let off = serialize_payload(&off).unwrap();
        let on = serialize_payload(&on).unwrap();
        assert_eq!(off.len(), on.len());
        assert_eq!(off[..off.len() - 1], on[..on.len() - 1]);
        assert_eq!((off.last(), on.last()), (Some(&0), Some(&1)));
    }

    /// `REL-04`: the setting travels with a backup — the copy a backup is made
    /// from carries it — and so comes back with a restore.
    #[test]
    fn a_backup_copy_carries_the_capture_setting() {
        for on in [false, true] {
            let mut payload = fixture_current(15);
            payload.screen_capture_protection = on;
            assert_eq!(payload.clone_for_backup().screen_capture_protection, on);
        }
    }

    /// A version byte naming no known layout is refused rather than guessed at —
    /// including the one immediately above the current layout, so a vault from a
    /// future build reports as unreadable instead of being parsed through the
    /// wrong shape.
    #[test]
    fn an_unknown_payload_version_is_rejected() {
        let mut bytes = serialize_payload(&VaultPayload::new(0)).unwrap();
        for version in [0xFE, 0, PAYLOAD_VERSION + 1] {
            bytes[0] = version;
            assert_eq!(
                deserialize_payload(&bytes).unwrap_err(),
                PayloadError::Malformed,
                "version {version} is not an older layout and must not say so"
            );
        }
    }

    /// Every payload version an older AgamemLock wrote is refused as **legacy**
    /// — "created with an older version" — and never as a wrong password or a
    /// damaged file.
    ///
    /// There is no read path for any of them: the shapes and their conversions
    /// were deleted (see `notes::model::PAYLOAD_VERSION`), so this is decided
    /// from the version byte alone, before a byte of the body is parsed. Both
    /// a well-formed current body and a body of garbage behind an old version
    /// byte get the same answer, which is what "not parsed" means.
    #[test]
    fn an_older_payload_version_is_refused_as_legacy() {
        // Changed intentionally (`REL-04`, 2026-12-06): version 7 appended the
        // screen-capture setting, and version 6 — the layout without it — is
        // read as protection off rather than refused (see
        // `a_version_6_payload_reads_with_capture_protection_off`). The legacy
        // range is unchanged: 1 to 5 are still refused unparsed.
        assert_eq!(PAYLOAD_VERSION, 7);
        assert_eq!(PAYLOAD_VERSION_BEFORE_CAPTURE_SETTING, 6);
        assert_eq!(LAST_LEGACY_PAYLOAD_VERSION, 5);
        assert_eq!(
            LAST_LEGACY_PAYLOAD_VERSION + 1,
            PAYLOAD_VERSION_BEFORE_CAPTURE_SETTING
        );
        assert_eq!(PAYLOAD_VERSION_BEFORE_CAPTURE_SETTING + 1, PAYLOAD_VERSION);

        let current = serialize_payload(&fixture_current(15)).unwrap();
        for version in 1..=LAST_LEGACY_PAYLOAD_VERSION {
            let mut bytes = current.clone();
            bytes[0] = version;
            let refused = deserialize_payload(&bytes).unwrap_err();
            assert_eq!(refused, PayloadError::Legacy, "version {version}");
            let shown = crate::vault::error::UnlockFailure::from(refused).prompt_message();
            assert_eq!(shown, crate::vault::error::ERR_LEGACY_FORMAT);
            assert!(shown.to_lowercase().contains("older version"), "{shown}");
            assert!(!shown.to_lowercase().contains("password"), "{shown}");

            let mut garbage = vec![0xA5u8; 64];
            garbage[0] = version;
            assert_eq!(
                deserialize_payload(&garbage).unwrap_err(),
                PayloadError::Legacy
            );
        }
    }

    // ── Sections on disk ─────────────────────────────────────────────────────

    /// The on-disk encoding of each section is its declaration index, as a
    /// little-endian fixint `u32` — so the variant order **is** the format.
    ///
    /// Written out as literal bytes rather than derived from `Section::index`:
    /// the point is to fail if a variant moves, and a test that computed its
    /// expectation from the enum would move with it.
    #[test]
    fn each_section_is_encoded_as_its_declaration_index() {
        use crate::notes::model::Section;
        let expected: [(Section, [u8; 4]); 7] = [
            (Section::Red, [0, 0, 0, 0]),
            (Section::Orange, [1, 0, 0, 0]),
            (Section::Yellow, [2, 0, 0, 0]),
            (Section::Green, [3, 0, 0, 0]),
            (Section::Blue, [4, 0, 0, 0]),
            (Section::Indigo, [5, 0, 0, 0]),
            (Section::Violet, [6, 0, 0, 0]),
        ];
        for (section, bytes) in expected {
            assert_eq!(
                bincode_config().serialize(&section).unwrap(),
                bytes,
                "{section:?} is no longer written as the index the vaults hold"
            );
            // And `Some(section)` — what a note actually stores — is the option
            // tag followed by the same four bytes; `None` is the tag alone.
            let mut some = vec![1u8];
            some.extend_from_slice(&bytes);
            assert_eq!(bincode_config().serialize(&Some(section)).unwrap(), some);
        }
        assert_eq!(
            bincode_config()
                .serialize(&Option::<Section>::None)
                .unwrap(),
            [0u8]
        );
    }

    /// The tail of a one-note payload is exactly the note's section and then
    /// the seven names, with no length prefix in front of the names: the
    /// registry is a fixed array, so its size is not on disk to be claimed.
    #[test]
    fn the_section_and_names_are_the_last_bytes_of_the_payload() {
        use crate::notes::model::Section;
        let mut payload = fixture_current(15);
        payload.notes[0].section = Some(Section::Violet);
        let names = [
            "Work".to_owned(),
            String::new(),
            String::new(),
            String::new(),
            String::new(),
            String::new(),
            String::new(),
        ];
        payload.rename_sections(&names, 1_700_000_002).unwrap();
        let bytes = serialize_payload(&payload).unwrap();

        let mut tail = Vec::new();
        // imported_message_ids: an empty Vec, an 8-byte zero length.
        tail.extend_from_slice(&0u64.to_le_bytes());
        // section_names: "Work", then six empty strings — 7 x (u64 len + bytes).
        tail.extend_from_slice(&4u64.to_le_bytes());
        tail.extend_from_slice(b"Work");
        for _ in 0..6 {
            tail.extend_from_slice(&0u64.to_le_bytes());
        }
        // screen_capture_protection: one bool byte. Updated on purpose for
        // REL-04 (payload v7): the capture setting is now the last field, so
        // the section names end one byte before the payload does. Updated on
        // purpose again for N3 (2026-12-15): a new vault's payload has it on,
        // so the byte is 1 (it was 0 while the default was off).
        tail.push(1);
        assert!(
            bytes.ends_with(&tail),
            "the payload no longer ends as pinned"
        );

        // The note's own last field, before `autolock_minutes`: Some(Violet).
        let note_end = bytes.len() - tail.len() - (2 + 1 + 8);
        assert_eq!(bytes[note_end - 5..note_end], [1, 6, 0, 0, 0]);
    }

    /// A section and the names survive the payload format, both ways.
    #[test]
    fn sections_and_names_round_trip() {
        use crate::notes::model::{Section, SECTION_COUNT};
        let mut payload = fixture_current(15);
        payload.notes[0].section = Some(Section::Indigo);
        payload
            .add_note([8u8; 16], "Untagged", "x", 1_700_000_003)
            .unwrap();
        let mut names: [String; SECTION_COUNT] = Default::default();
        names[0] = "Work".to_owned();
        names[6] = "Home".to_owned();
        payload.rename_sections(&names, 1_700_000_004).unwrap();

        let back = deserialize_payload(&serialize_payload(&payload).unwrap()).unwrap();
        assert_eq!(back.notes[0].section, Some(Section::Indigo));
        assert_eq!(back.notes[1].section, None);
        assert_eq!(back.section_names, payload.section_names);
        assert_eq!(
            back.section_names.all(),
            ["Work", "Of", "York", "Gave", "Battle", "In", "Home"]
        );
        assert!(crate::notes::model::validate_payload(&back).is_ok());
    }

    /// A section index past the seventh is a decode error, not a panic and not
    /// a vault with an eighth section in it.
    ///
    /// `Option<Section>` cannot hold such a value, so it never reaches the
    /// model: bincode refuses the unknown variant while decoding, and
    /// `deserialize_payload` reports it as `Malformed` — which the unlock path
    /// shows as a damaged file and charges nothing for.
    #[test]
    fn an_out_of_range_section_is_a_decode_error() {
        use crate::notes::model::Section;
        let mut payload = fixture_current(15);
        payload.notes[0].section = Some(Section::Violet);
        let bytes = serialize_payload(&payload).unwrap();
        let at = bytes
            .windows(5)
            .rposition(|w| w == [1, 6, 0, 0, 0])
            .expect("the section is in the payload");
        for bad in [7u32, 8, 255, u32::MAX] {
            let mut tampered = bytes.clone();
            tampered[at + 1..at + 5].copy_from_slice(&bad.to_le_bytes());
            let refused = std::panic::catch_unwind(|| deserialize_payload(&tampered))
                .expect("an out-of-range section panicked the decoder");
            assert_eq!(refused.unwrap_err(), PayloadError::Malformed, "index {bad}");
        }
        // The option tag itself out of range: neither `None` nor `Some`.
        let mut tampered = bytes.clone();
        tampered[at] = 2;
        assert_eq!(
            deserialize_payload(&tampered).unwrap_err(),
            PayloadError::Malformed
        );
        // …and the untouched bytes still decode, so the offsets above are real.
        assert_eq!(
            deserialize_payload(&bytes).unwrap().notes[0].section,
            Some(Section::Violet)
        );
    }

    #[test]
    fn garbage_is_not_deserializable() {
        assert!(deserialize_payload(&[]).is_err());
        assert!(deserialize_payload(b"not bincode at all").is_err());
        assert!(deserialize_payload(&[0xFFu8; 64]).is_err());
    }

    /// One format means one payload shape: bytes after it mean the input is not
    /// what it claims to be. The old config allowed them, to accept a layout an
    /// older build wrote.
    #[test]
    fn trailing_bytes_are_rejected() {
        let mut bytes = serialize_payload(&VaultPayload::new(0)).unwrap();
        bytes.push(0x00);
        assert!(deserialize_payload(&bytes).is_err());
    }

    /// SECURITY: bincode reads a `Vec` length straight from the input and
    /// reserves that many elements. Without a limit, a payload claiming 2^60
    /// notes is an allocation attempt that aborts the process.
    #[test]
    fn an_oversized_length_prefix_is_rejected_not_allocated() {
        let mut bytes = vec![0u8; 8];
        bytes[0] = PAYLOAD_VERSION;
        bytes.extend_from_slice(&0i64.to_le_bytes()); // created_at
        bytes.extend_from_slice(&0i64.to_le_bytes()); // modified_at
        bytes.extend_from_slice(&u64::MAX.to_le_bytes()); // notes: absurd count
        assert!(deserialize_payload(&bytes).is_err());
    }

    // ── Body geometry ────────────────────────────────────────────────────────

    // ── I-1: the declared size limit, and where bincode drops it ─────────────

    /// Pins the upstream behaviour the explicit bound exists to compensate for.
    ///
    /// `bincode_config()` declares `.with_limit(MAX_PAYLOAD_BYTES)`, and the
    /// comment on it used to present that as the thing standing between a
    /// hostile length field and an aborting allocation. It is not: bincode
    /// 1.3's `internal::deserialize_seed` replaces the configured limit with
    /// `Infinite` before building the deserializer, so the limit binds on the
    /// reader form and on serialising, and never on the slice form this code
    /// actually calls.
    ///
    /// If this test ever starts failing, bincode has changed that and the
    /// manual bound in `deserialize_payload` can be reconsidered — which is
    /// exactly why it asserts the current behaviour rather than the desired one.
    #[test]
    fn bincode_drops_its_size_limit_when_deserialising_a_slice() {
        let limited = || {
            bincode::DefaultOptions::new()
                .with_fixint_encoding()
                .with_limit(4)
        };
        let encoded = bincode::DefaultOptions::new()
            .with_fixint_encoding()
            .serialize(&vec![1u8, 2, 3, 4, 5, 6, 7, 8])
            .unwrap();
        assert!(encoded.len() > 4, "the input must exceed the 4-byte limit");

        assert!(
            limited()
                .deserialize_from::<_, Vec<u8>>(encoded.as_slice())
                .is_err(),
            "the reader form honours the limit"
        );
        assert!(
            limited().deserialize::<Vec<u8>>(&encoded).is_ok(),
            "the slice form ignores it — this is what the manual bound covers"
        );
    }

    /// The cap `deserialize_payload` now applies itself, at its documented
    /// threshold. A contract test: it fixes where the boundary sits so a later
    /// edit cannot move or drop it unnoticed.
    #[test]
    fn a_payload_larger_than_the_cap_is_refused() {
        let oversized = vec![PAYLOAD_VERSION; usize::try_from(MAX_PAYLOAD_BYTES).unwrap() + 1];
        assert_eq!(
            deserialize_payload(&oversized).unwrap_err(),
            PayloadError::Malformed
        );
    }
}
