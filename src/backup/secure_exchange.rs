//! AGAMSEC1 secure exchange format for single-note transfer between identities.
//!
//! Header (217 bytes):
//!   [0..8]    magic b"AGAMSEC1"
//!   [8]       version 0x01
//!   [9..41]   sender_ed25519_pub (32 bytes)
//!   [41..73]  sender_eph_x25519_pub (32 bytes)
//!   [73..105] recipient_x25519_pub (32 bytes)
//!   [105..121] message_id (16 bytes, random)
//!   [121..129] timestamp (i64 LE, Unix seconds)
//!   [129..153] nonce (24 bytes, XChaCha20-Poly1305)
//!   [153..217] header_sig (64 bytes, Ed25519 over bytes 0..153)
//!
//! Body: XChaCha20-Poly1305 ciphertext of PKCS#7-padded plaintext (256-byte blocks).
//!
//! The plaintext is an [`ExchangeNote`] — this format's own wire type, fixint
//! bincode, five fields: `id`, `title`, `content`, `created_at`, `modified_at` —
//! and after it the sender's own X25519 public key (32 bytes; see
//! [`ExchangeBody`]). It is deliberately **not** [`Note`], the vault's model
//! type: see [`ExchangeNote`] for why, and for the test that pins its bytes.

use bincode::Options;
use chacha20poly1305::{
    aead::{Aead, KeyInit},
    XChaCha20Poly1305,
};
use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, Zeroizing};

use crate::notes::model::{Contact, IdentityKeypair, Note};

pub const MAGIC: &[u8; 8] = b"AGAMSEC1";
pub const VERSION: u8 = 0x01;
pub const HEADER_LEN: usize = 217;
pub const REPLAY_WINDOW_SECS: i64 = 7 * 24 * 3600;
const PAD_BLOCK: usize = 256;

/// Hard ceiling on an exchange file, in bytes.
///
/// SECURITY: an `.agasec` file arrives from outside — a contact, or whatever
/// Explorer handed the process on the command line. One note can never need
/// more than the header plus a padded [`MAX_CONTENT_LEN`](crate::notes::model::MAX_CONTENT_LEN)
/// note (~40 KiB in the UTF-8 worst case), so 1 MiB is generous headroom while
/// still bounding what a hostile or corrupt file can make the process allocate.
///
/// Enforced **before the file is read**, on metadata, by
/// [`read_file_under_its_cap`] — the one reader both places an `.agasec` file
/// is opened go through. It used to be enforced only by [`secure_import`], on
/// bytes already in memory, while the read in front of it was gated by the
/// 128 MiB vault cap (F-06). `secure_import` still checks it too.
pub const MAX_EXCHANGE_FILE_BYTES: usize = 1024 * 1024;

/// Hard ceiling on the decrypted, unpadded note inside an exchange file.
///
/// SECURITY: bincode reads a `String`'s length straight from the input and
/// reserves that many bytes before reading a single one, so a payload claiming a
/// 2^60-byte title turns into an allocation attempt that aborts the process.
/// Poly1305 authentication is *not* a trust boundary here: `secure_import`
/// deliberately accepts messages from senders who are not in the contact list,
/// so whoever authenticated the message may well be the attacker.
const MAX_EXCHANGE_PAYLOAD_BYTES: u64 = MAX_EXCHANGE_FILE_BYTES as u64;

/// The bincode configuration used for the exchange payload in both directions.
///
/// Byte-for-byte the configuration `bincode::serialize`/`bincode::deserialize`
/// use (fixint, little-endian, trailing bytes allowed), plus the size limit
/// above. On-the-wire bytes are unchanged; the limit only bounds what is
/// accepted.
///
/// SECURITY: the limit binds when serialising and **not** when deserialising a
/// slice — bincode 1.3's `internal::deserialize_seed` replaces the configured
/// limit with `Infinite` before it builds the deserializer. That matters more
/// here than anywhere else in this program, because this is the one decoder
/// whose input is chosen by someone who may be the attacker, so
/// [`decrypt_note`] bounds the plaintext itself rather than trusting the
/// config. See the matching note in `vault::format::bincode_config`.
fn exchange_bincode_config() -> impl Options {
    bincode::DefaultOptions::new()
        .with_fixint_encoding()
        .allow_trailing_bytes()
        .with_limit(MAX_EXCHANGE_PAYLOAD_BYTES)
}

// ── The wire type ─────────────────────────────────────────────────────────────

/// A note as it travels inside an `.agasec` file.
///
/// # Why this is not `Note`
///
/// The exchange payload used to be `notes::model::Note` serialised directly.
/// bincode writes no field names, so the bytes of that encoding *are* `Note`'s
/// field list — and that list belongs to the vault, which grows it. The day
/// `Note` gained a field, every `.agasec` written by a build already in the
/// field would have stopped decoding here (one field short), and every file this
/// build wrote would have stopped decoding there (one field long), with nothing
/// in this file having changed and no test noticing. That day was the day
/// sections were added.
///
/// So the wire format has a type of its own, and its field list is what the
/// format is: **`id`, `title`, `content`, `created_at`, `modified_at`**, in that
/// order — byte for byte what `Note` encoded to before sections existed, which
/// is why the `.agasec` format and its `VERSION` byte did not change.
/// `wire_bytes_are_pinned_independently_of_the_note_model` holds the bytes as a
/// literal, so a change to `Note` can no longer move them.
///
/// **Nothing about sections travels.** A sender's section is their own
/// filing, and the recipient's seven names are not the sender's; an imported
/// note arrives with no section, always ([`ExchangeNote::into_note`]).
///
/// SECURITY: the title and content are note plaintext. Zeroized on drop, as
/// [`Note`] is.
#[derive(Serialize, Deserialize, Zeroize)]
struct ExchangeNote {
    id: [u8; 16],
    title: String,
    content: String,
    created_at: i64,
    modified_at: i64,
}

impl Drop for ExchangeNote {
    fn drop(&mut self) {
        self.zeroize();
    }
}

impl ExchangeNote {
    /// The wire form of `note`: everything the format carries, and not its
    /// section.
    fn from_note(note: &Note) -> Self {
        Self {
            id: note.id,
            title: note.title.clone(),
            content: note.content.clone(),
            created_at: note.created_at,
            modified_at: note.modified_at,
        }
    }

    /// The model form of a received note — in no section.
    ///
    /// The strings are moved out rather than cloned, so no second copy of the
    /// plaintext is made; what is left behind is empty and is wiped on drop all
    /// the same.
    ///
    /// SECURITY (`BUG-24`): the title is one line by the time anybody sees it.
    /// AgamemLock's own title box cannot produce a line break, but the sender
    /// chooses these bytes: line breaks pushed the buttons of the Incoming
    /// window apart and drew text of the sender's choosing on lines of its own,
    /// and a direction override shows a title that reads as another one.
    fn into_note(mut self) -> Note {
        let mut title = std::mem::take(&mut self.title);
        if title.contains(is_layout_control) {
            let plain = title.replace(is_layout_control, " ");
            title.zeroize();
            title = plain;
        }
        Note {
            id: self.id,
            title,
            content: std::mem::take(&mut self.content),
            created_at: self.created_at,
            modified_at: self.modified_at,
            section: None,
        }
    }
}

/// Everything inside an `.agasec` file: the note, and after it the half of the
/// sender's key that the header does not carry.
///
/// SECURITY (`SEC-06`): a fingerprint covers both halves of a key
/// ([`crate::crypto::identity::fingerprint`]) and the header names the sender by
/// the Ed25519 half alone, so without this the recipient could not be shown the
/// fingerprint the sender's own My Identity tab shows. It is in here, not in the
/// header, because the header is not encrypted and the X25519 half is what the
/// files *sent to* that person carry in theirs: side by side the two would tell
/// anybody who sees the files which are from and which to the same person.
///
/// Nobody but the sender can have written it. The body opens only under the key
/// the signed header leads to.
#[derive(Serialize)]
struct ExchangeBody {
    note: ExchangeNote,
    sender_x25519_public: [u8; 32],
}

/// A character that changes how a line is laid out instead of being drawn on
/// it: a control character, a line or paragraph separator, or a bidirectional
/// embedding, override or isolate. The plain direction marks (U+200E, U+200F)
/// are ordinary in right-to-left titles and are kept.
fn is_layout_control(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{2028}' | '\u{2029}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

// ── Helpers ───────────────────────────────────────────────────────────────────

/// Why [`read_file_under_its_cap`] handed back no bytes.
#[derive(Debug)]
pub enum ReadRefused {
    /// The file could not be opened, examined or read. The caller reports this
    /// exactly as it reported a failed read before.
    Io(std::io::Error),
    /// An `.agasec` file larger than [`MAX_EXCHANGE_FILE_BYTES`].
    ExchangeTooLarge,
    /// Any other file larger than the vault cap — the refusal
    /// `vault::storage::reject_oversized_file` has always given.
    VaultTooLarge(crate::vault::error::UnlockFailure),
}

impl std::fmt::Display for ReadRefused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(e) => write!(f, "{e}"),
            Self::ExchangeTooLarge => write!(
                f,
                "This exchange file is too large: a single-note .agasec file is at most 1 MiB."
            ),
            Self::VaultTooLarge(e) => write!(f, "{e}"),
        }
    }
}

/// Reads a file a user opened for import, under the size cap of **the kind of
/// file it is**: [`MAX_EXCHANGE_FILE_BYTES`] for an `.agasec`, the vault cap for
/// anything else.
///
/// SECURITY (F-06). Both places an `.agasec` arrives — the Get / Import picker
/// and the path Explorer hands the process — used to gate the read with the
/// vault cap alone and then `fs::read` the whole file, so an `.agasec` up to
/// 128 MiB was in memory before `secure_import`'s 1 MiB check could refuse it.
/// Which cap applies depends on what the file is, and that is decided by its
/// magic, never by its extension: the command-line route takes whatever name
/// the file has, and a name says nothing about content. So, in order:
///
/// 1. the file is opened and its length taken from metadata, once, before a
///    byte is read;
/// 2. **eight bytes** are read — the magic, which [`is_agasec_file`] decides on,
///    the same predicate the import router uses;
/// 3. that kind's cap is enforced against the metadata length. Refusing
///    allocates nothing but the eight-byte stack buffer;
/// 4. only then is the file read, from the same handle, and never more than the
///    cap plus one byte — a file that grew between the stat and the read is
///    refused the same way rather than read whole.
///
/// A file too short to carry a magic, or with neither magic, is "anything
/// else": it gets the vault cap and goes on to the error path it always took.
/// `secure_import` still enforces [`MAX_EXCHANGE_FILE_BYTES`] itself, against a
/// caller that read the file some other way.
///
/// # Errors
/// [`ReadRefused::Io`] when the file cannot be opened or read;
/// [`ReadRefused::ExchangeTooLarge`] or [`ReadRefused::VaultTooLarge`] when it
/// is over its kind's cap.
pub fn read_file_under_its_cap(path: &std::path::Path) -> Result<Vec<u8>, ReadRefused> {
    use std::io::{Read, Seek};

    let mut file = std::fs::File::open(path).map_err(ReadRefused::Io)?;
    let len = file.metadata().map_err(ReadRefused::Io)?.len();

    let mut magic = [0u8; 8];
    let mut got = 0;
    while got < magic.len() {
        match file.read(&mut magic[got..]) {
            Ok(0) => break,
            Ok(n) => got += n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => return Err(ReadRefused::Io(e)),
        }
    }

    let exchange = is_agasec_file(&magic[..got]);
    let too_large = || {
        if exchange {
            ReadRefused::ExchangeTooLarge
        } else {
            ReadRefused::VaultTooLarge(crate::vault::error::UnlockFailure::Malformed)
        }
    };
    let cap = if exchange {
        if len > MAX_EXCHANGE_FILE_BYTES as u64 {
            return Err(ReadRefused::ExchangeTooLarge);
        }
        MAX_EXCHANGE_FILE_BYTES as u64
    } else {
        crate::vault::storage::reject_oversized_len(len).map_err(ReadRefused::VaultTooLarge)?;
        crate::vault::format::MAX_VAULT_FILE_BYTES
    };

    file.rewind().map_err(ReadRefused::Io)?;
    let mut bytes = Vec::with_capacity(usize::try_from(len).unwrap_or(0));
    file.take(cap + 1)
        .read_to_end(&mut bytes)
        .map_err(ReadRefused::Io)?;
    if bytes.len() as u64 > cap {
        return Err(too_large());
    }
    Ok(bytes)
}

/// Returns `true` if `bytes` starts with the AGAMSEC1 or legacy ZELDASEC magic.
#[must_use]
pub fn is_agasec_file(bytes: &[u8]) -> bool {
    bytes.len() >= 8 && (&bytes[0..8] == b"AGAMSEC1" || &bytes[0..8] == b"ZELDASEC")
}

/// The 16-byte `message_id` from an AGAMSEC1 header, or `None` when `bytes` is
/// too short to carry one.
///
/// It sits inside the Ed25519-signed header range `[0..153]`, so it cannot be
/// edited to dodge the duplicate check without breaking the signature
/// `secure_import` verifies.
#[must_use]
pub fn message_id_of(bytes: &[u8]) -> Option<[u8; 16]> {
    bytes.get(105..121)?.try_into().ok()
}

#[allow(clippy::cast_possible_truncation)] // pad_len % 256 is always 0..=255
fn pkcs7_pad(data: &[u8]) -> Vec<u8> {
    let remainder = data.len() % PAD_BLOCK;
    let pad_len = PAD_BLOCK - remainder; // 1..=PAD_BLOCK
                                         // When pad_len == PAD_BLOCK (256), store pad_byte = 0 as the sentinel.
                                         // 256 % 256 == 0, which fits in u8 and is unambiguous because PKCS#7
                                         // always pads by at least 1 byte, so a pad_byte of 0 can only mean 256.
    let pad_byte = (pad_len % PAD_BLOCK) as u8; // safe: result is 0..=255
    let mut out = data.to_vec();
    out.extend(std::iter::repeat_n(pad_byte, pad_len));
    out
}

fn pkcs7_unpad(data: &[u8]) -> Result<Vec<u8>, String> {
    if data.is_empty() || !data.len().is_multiple_of(PAD_BLOCK) {
        return Err("invalid padded length".to_string());
    }
    // INVARIANT: the emptiness check above returns early, so `data` is
    // non-empty here and `last()` is always `Some`. Moving or weakening that
    // check turns this into a panic on an attacker-supplied `.agasec` file.
    let last = *data.last().unwrap();
    // 0 is the sentinel for pad_len = PAD_BLOCK (256); all other values are direct.
    let pad_len = if last == 0 { PAD_BLOCK } else { last as usize };
    if pad_len > PAD_BLOCK {
        return Err("invalid padding byte".to_string());
    }
    let data_len = data.len().checked_sub(pad_len).ok_or("padding underflow")?;
    if data[data_len..].iter().any(|&b| b != last) {
        return Err("padding bytes are inconsistent".to_string());
    }
    Ok(data[..data_len].to_vec())
}

fn encrypt_note(
    key: &[u8; 32],
    nonce: &[u8; 24],
    note: &Note,
    sender_x25519_public: [u8; 32],
) -> Result<Vec<u8>, String> {
    // SECURITY: both buffers hold the note in the clear; wipe them before the
    // allocations go back to the allocator, on the error paths too.
    let mut plaintext = Zeroizing::new(
        exchange_bincode_config()
            .serialize(&ExchangeBody {
                note: ExchangeNote::from_note(note),
                sender_x25519_public,
            })
            .map_err(|e| format!("serialize: {e}"))?,
    );
    let padded = Zeroizing::new(pkcs7_pad(&plaintext));
    plaintext.zeroize();

    let cipher = XChaCha20Poly1305::new(key.into());
    let nonce_arr = chacha20poly1305::XNonce::from_slice(nonce);
    cipher
        .encrypt(nonce_arr, padded.as_slice())
        .map_err(|_| "encryption failed".to_string())
}

/// The note, and the sender's X25519 public key when the file holds one: the
/// builds before `SEC-06` wrote the note alone.
fn decrypt_note(
    key: &[u8; 32],
    nonce: &[u8; 24],
    ciphertext: &[u8],
) -> Result<(Note, Option<[u8; 32]>), String> {
    let cipher = XChaCha20Poly1305::new(key.into());
    let nonce_arr = chacha20poly1305::XNonce::from_slice(nonce);
    let padded = Zeroizing::new(
        cipher
            .decrypt(nonce_arr, ciphertext)
            .map_err(|_| "decryption failed — wrong key or tampered file".to_string())?,
    );
    let plaintext = Zeroizing::new(pkcs7_unpad(&padded)?);
    // SECURITY: the cap `exchange_bincode_config` declares is dropped by bincode
    // on the slice-deserialise path, so it is applied here where it runs.
    if plaintext.len() as u64 > MAX_EXCHANGE_PAYLOAD_BYTES {
        return Err("exchange payload too large for a single note".to_string());
    }
    let note = exchange_bincode_config()
        .deserialize::<ExchangeNote>(&plaintext)
        .map_err(|e| format!("deserialize: {e}"))?;
    // What follows the note. In this encoding a value's size is the number of
    // bytes it was read from.
    let sender_x25519_public = exchange_bincode_config()
        .serialized_size(&note)
        .ok()
        .and_then(|size| plaintext.get(usize::try_from(size).ok()?..)?.first_chunk())
        .copied();
    let note = note.into_note();

    // SECURITY: authentication only proves the message was produced by whoever
    // holds the sending key — and an unknown sender is explicitly accepted here.
    // Reject a note that breaks the model limits rather than handing the rest of
    // the app a "note" with a megabyte-long title.
    crate::notes::model::validate_note(&note).map_err(|e| format!("invalid note: {e}"))?;
    Ok((note, sender_x25519_public))
}

// ── Public API ────────────────────────────────────────────────────────────────

/// Encodes `note` into an AGAMSEC1 file sent from `sender_identity` to `recipient`.
///
/// # Errors
/// Returns an error if key derivation, encryption, or serialisation fails.
pub fn secure_export(
    sender_identity: &IdentityKeypair,
    recipient: &Contact,
    note: &Note,
) -> Result<Vec<u8>, String> {
    // Every random value below comes from the one fallible source (`M-18`):
    // an entropy failure is this function's error, never a panic.
    // Generate ephemeral X25519 key for forward secrecy
    let eph = crate::crypto::ecdh::EphemeralX25519::generate()?;
    let sender_eph_pub = eph.public;

    // ECDH: ephemeral sender × static recipient
    let shared = eph.diffie_hellman(&recipient.x25519_public);

    // Message ID (random nonce for HKDF info)
    let mut message_id = [0u8; 16];
    crate::crypto::random::fill_random(&mut message_id)?;

    // Timestamp
    let timestamp = chrono::Utc::now().timestamp();

    // XChaCha20 nonce
    let mut nonce = [0u8; 24];
    crate::crypto::random::fill_random(&mut nonce)?;

    // Build the signed header portion (bytes 0..153)
    let mut header = [0u8; HEADER_LEN];
    header[0..8].copy_from_slice(MAGIC);
    header[8] = VERSION;
    header[9..41].copy_from_slice(&sender_identity.ed25519_public);
    header[41..73].copy_from_slice(&sender_eph_pub);
    header[73..105].copy_from_slice(&recipient.x25519_public);
    header[105..121].copy_from_slice(&message_id);
    header[121..129].copy_from_slice(&timestamp.to_le_bytes());
    header[129..153].copy_from_slice(&nonce);

    // Sign bytes 0..153
    let signing_key =
        crate::crypto::identity::IdentitySigningKey::from_bytes(sender_identity.ed25519_secret);
    let sig = signing_key.sign(&header[0..153]);
    header[153..217].copy_from_slice(&sig);

    // Derive message key: HKDF salt = sender_ed25519_pub || recipient_x25519_pub
    let mut salt = [0u8; 64];
    salt[0..32].copy_from_slice(&sender_identity.ed25519_public);
    salt[32..64].copy_from_slice(&recipient.x25519_public);
    // SECURITY: `Zeroizing` so the message key is wiped when this function
    // returns, on the error path below as well as on success.
    let key = Zeroizing::new(shared.derive_message_key(&salt, &message_id)?);

    // Encrypt
    let ciphertext = encrypt_note(&key, &nonce, note, sender_identity.x25519_public)?;

    let mut out = Vec::with_capacity(HEADER_LEN + ciphertext.len());
    out.extend_from_slice(&header);
    out.extend_from_slice(&ciphertext);
    Ok(out)
}

/// What an `.agasec` file held, and what it says about itself: everything the
/// Incoming window shows.
#[derive(Debug)]
pub struct Received {
    /// The note, in no section.
    pub note: Note,
    /// The sender's name in the contact list; `None` for one who is not in it.
    pub sender_name: Option<String>,
    /// Whether the user has compared that contact's fingerprint.
    ///
    /// SECURITY: not merely that the sender is in the contact list. Keying the
    /// green line off the name showed it for a contact that had been added and
    /// never verified — the ones the rest of the interface marks with `?` and
    /// refuses to send to.
    pub sender_verified: bool,
    /// The fingerprint the sender's own My Identity tab shows. `None` when the
    /// sender is unknown and the file does not hold their whole key.
    pub sender_fingerprint: Option<String>,
    /// When the sender's computer says it was sent, in Unix seconds.
    pub sent_at: i64,
    /// What the vault's import log knows the file by.
    pub message_id: [u8; 16],
}

/// Decodes an AGAMSEC1 file addressed to `recipient_identity`.
///
/// # Errors
/// - Wrong magic / version
/// - Not addressed to this recipient
/// - Invalid / expired timestamp
/// - Bad signature
/// - Decryption failure
pub fn secure_import(
    recipient_identity: &IdentityKeypair,
    known_contacts: &[Contact],
    bytes: &[u8],
) -> Result<Received, String> {
    let now = chrono::Utc::now().timestamp();
    secure_import_at(recipient_identity, known_contacts, bytes, now)
}

/// [`secure_import`] as of `now`, in Unix seconds. Private: the application's own
/// clock is the only one that may decide the replay window, and only the test that
/// opens a file from long ago names another.
fn secure_import_at(
    recipient_identity: &IdentityKeypair,
    known_contacts: &[Contact],
    bytes: &[u8],
    now: i64,
) -> Result<Received, String> {
    if bytes.len() >= 8 && &bytes[0..8] == b"ZELDASEC" {
        return Err(
            "This file uses the old ZELDASEC format which is no longer supported. \
             Ask the sender to re-send using the updated AgamemLock."
                .to_string(),
        );
    }
    if bytes.len() < HEADER_LEN {
        return Err("file too short".to_string());
    }
    // SECURITY: bound the work before any of it is done — see
    // `MAX_EXCHANGE_FILE_BYTES`. The two places the application opens an
    // `.agasec` read it through `read_file_under_its_cap`, which refuses an
    // oversized one on metadata before reading it; this is the decoder's own
    // guard, for a caller that read the bytes some other way.
    if bytes.len() > MAX_EXCHANGE_FILE_BYTES {
        return Err("file too large for a single-note exchange file".to_string());
    }
    if &bytes[0..8] != MAGIC {
        return Err("not an AGASEC file".to_string());
    }
    if bytes[8] != VERSION {
        return Err(format!("unsupported AGASEC version: {}", bytes[8]));
    }

    let mut sender_ed25519_pub = [0u8; 32];
    let mut sender_eph_x25519_pub = [0u8; 32];
    let mut recipient_x25519_pub = [0u8; 32];
    let mut nonce = [0u8; 24];
    let mut header_sig = [0u8; 64];

    sender_ed25519_pub.copy_from_slice(&bytes[9..41]);
    sender_eph_x25519_pub.copy_from_slice(&bytes[41..73]);
    recipient_x25519_pub.copy_from_slice(&bytes[73..105]);
    let message_id = message_id_of(bytes).ok_or("file too short")?;
    // INVARIANT: `bytes.len() >= HEADER_LEN` (217) was checked above, so this
    // 8-byte window exists and the `try_into` into `[u8; 8]` cannot fail. The
    // length check is what keeps every fixed offset in this block in bounds.
    let timestamp = i64::from_le_bytes(bytes[121..129].try_into().unwrap());
    nonce.copy_from_slice(&bytes[129..153]);
    header_sig.copy_from_slice(&bytes[153..217]);

    // Check this file is addressed to us
    let my_x25519_pub =
        crate::crypto::ecdh::StaticX25519Secret::from_bytes(recipient_identity.x25519_secret)
            .public_key();
    if recipient_x25519_pub != my_x25519_pub {
        return Err("this file is not addressed to you".to_string());
    }

    // Replay-window check.
    //
    // SECURITY: `timestamp` is read straight out of an attacker-supplied file, so
    // the arithmetic has to survive `i64::MIN`. `(now - timestamp).abs()`
    // overflowed on subtraction and then panicked in `abs()` on the one input
    // that maps to `i64::MIN` — and with `panic = "abort"` in the release profile
    // that is a crafted `.agasec` file killing the process, including one opened
    // straight from Explorer. Saturating subtraction plus `unsigned_abs` is total.
    if now.saturating_sub(timestamp).unsigned_abs() > REPLAY_WINDOW_SECS.unsigned_abs() {
        return Err("message timestamp outside the ±7-day replay window".to_string());
    }

    // Verify header signature (covers bytes 0..153)
    crate::crypto::identity::verify_signature(&sender_ed25519_pub, &bytes[0..153], &header_sig)?;

    // ECDH: recipient static × sender ephemeral
    let my_static =
        crate::crypto::ecdh::StaticX25519Secret::from_bytes(recipient_identity.x25519_secret);
    let shared = my_static.diffie_hellman(&sender_eph_x25519_pub);

    // Derive message key: HKDF salt = sender_ed25519_pub || recipient_x25519_pub
    let mut salt = [0u8; 64];
    salt[0..32].copy_from_slice(&sender_ed25519_pub);
    salt[32..64].copy_from_slice(&recipient_x25519_pub);
    // SECURITY: `Zeroizing` so the message key is wiped on every exit path.
    let key = Zeroizing::new(shared.derive_message_key(&salt, &message_id)?);

    // Decrypt
    let (note, sender_x25519_pub) = decrypt_note(&key, &nonce, &bytes[HEADER_LEN..])?;

    // Look up sender in contacts.
    //
    // SECURITY (`SEC-06`): by both halves of the key. An entry that holds the
    // sender's Ed25519 half beside another X25519 half is a key somebody changed
    // on its way here, and the sender is not the person it was verified as: the
    // window shows an unknown sender and the fingerprint of the key that did
    // sign the file.
    let contact = known_contacts.iter().find(|c| {
        c.ed25519_public == sender_ed25519_pub
            && sender_x25519_pub.is_none_or(|x25519_pub| c.x25519_public == x25519_pub)
    });

    Ok(Received {
        note,
        sender_name: contact.map(|c| c.name.clone()),
        sender_verified: contact.is_some_and(|c| c.fingerprint_verified),
        sender_fingerprint: sender_x25519_pub
            .or_else(|| contact.map(|c| c.x25519_public))
            .map(|x25519_pub| {
                crate::crypto::identity::fingerprint(&sender_ed25519_pub, &x25519_pub)
            }),
        sent_at: timestamp,
        message_id,
    })
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notes::model::{Contact, IdentityKeypair, Note};

    fn make_identity() -> IdentityKeypair {
        IdentityKeypair::generate()
    }

    fn make_contact(identity: &IdentityKeypair) -> Contact {
        Contact {
            id: [0xAAu8; 16],
            name: "Alice".to_string(),
            ed25519_public: identity.ed25519_public,
            x25519_public: identity.x25519_public,
            fingerprint_verified: true,
            added_at: 0,
        }
    }

    fn sample_note() -> Note {
        Note::new([0x11u8; 16], "Test Note", "Secret content", 1_000_000).unwrap()
    }

    #[test]
    fn roundtrip_known_sender() {
        let sender_id = make_identity();
        let recipient_id = make_identity();
        let recipient_contact = Contact {
            id: [0xBBu8; 16],
            name: "Recipient".to_string(),
            ed25519_public: recipient_id.ed25519_public,
            x25519_public: recipient_id.x25519_public,
            fingerprint_verified: true,
            added_at: 0,
        };
        let sender_contact = make_contact(&sender_id);
        let note = sample_note();

        let bytes = secure_export(&sender_id, &recipient_contact, &note).unwrap();
        assert!(bytes.len() >= HEADER_LEN);
        assert_eq!(&bytes[0..8], MAGIC);

        let received = secure_import(&recipient_id, &[sender_contact], &bytes).unwrap();
        assert_eq!(received.note.title, note.title);
        assert_eq!(received.note.content, note.content);
        assert_eq!(received.sender_name.as_deref(), Some("Alice"));
    }

    /// `BUG-24`: a received title is one line, whatever the sender put in it,
    /// and the body keeps its line breaks.
    #[test]
    fn a_received_title_cannot_carry_line_breaks_or_direction_overrides() {
        let sender_id = make_identity();
        let recipient_id = make_identity();
        let mut note = sample_note();
        note.title = "a\nb\u{202E}c\u{2028}d\u{200F}e".to_string();
        note.content = "one\ntwo".to_string();
        let bytes = secure_export(&sender_id, &make_contact(&recipient_id), &note).unwrap();
        let received = secure_import(&recipient_id, &[], &bytes).unwrap();
        assert_eq!(received.note.title, "a b c d\u{200F}e");
        assert_eq!(received.note.content, "one\ntwo");
    }

    #[test]
    fn roundtrip_unknown_sender_returns_none_name() {
        let sender_id = make_identity();
        let recipient_id = make_identity();
        let recipient_contact = Contact {
            id: [0xCCu8; 16],
            name: "Recipient".to_string(),
            ed25519_public: recipient_id.ed25519_public,
            x25519_public: recipient_id.x25519_public,
            fingerprint_verified: true,
            added_at: 0,
        };
        let note = sample_note();

        let bytes = secure_export(&sender_id, &recipient_contact, &note).unwrap();
        let received = secure_import(&recipient_id, &[], &bytes).unwrap();
        assert_eq!(received.note.title, note.title);
        assert!(
            received.sender_name.is_none(),
            "unknown sender should return None"
        );
    }

    /// `SEC-06`: the fingerprint shown for a file is the one its sender reads in
    /// their own My Identity tab, whether or not they are a contact.
    #[test]
    fn a_file_shows_the_fingerprint_the_sender_sees() {
        let sender_id = make_identity();
        let recipient_id = make_identity();
        let bytes = secure_export(&sender_id, &make_contact(&recipient_id), &sample_note());
        let bytes = bytes.unwrap();
        let own = crate::crypto::identity::fingerprint(
            &sender_id.ed25519_public,
            &sender_id.x25519_public,
        );

        for contacts in [vec![], vec![make_contact(&sender_id)]] {
            let received = secure_import(&recipient_id, &contacts, &bytes).unwrap();
            assert_eq!(received.sender_fingerprint.as_deref(), Some(&*own));
            assert_eq!(received.sender_name.is_some(), !contacts.is_empty());
            assert_eq!(received.sender_verified, !contacts.is_empty());
        }

        // A contact nobody has verified is named, and is not verified.
        let mut unverified = make_contact(&sender_id);
        unverified.fingerprint_verified = false;
        let received = secure_import(&recipient_id, &[unverified], &bytes).unwrap();
        assert_eq!(received.sender_name.as_deref(), Some("Alice"));
        assert!(!received.sender_verified);
    }

    /// `SEC-06`, from the other side: whoever carries a key text can put an
    /// X25519 half of their own in it, and could then read everything sent to
    /// that contact. The contact no longer shows the owner's fingerprint, so the
    /// comparison finds it, and a file from the owner no longer passes for one
    /// from the contact with the changed key.
    #[test]
    fn a_contact_with_half_of_somebody_elses_key_is_not_the_sender() {
        use crate::crypto::identity::{fingerprint, format_public_key, parse_public_key};

        let owner = make_identity();
        let carrier = make_identity();
        let recipient_id = make_identity();

        let text = format_public_key(&owner.ed25519_public, &carrier.x25519_public);
        let mut changed = make_contact(&owner);
        (changed.ed25519_public, changed.x25519_public) = parse_public_key(&text).unwrap();
        let own = fingerprint(&owner.ed25519_public, &owner.x25519_public);
        assert_ne!(
            fingerprint(&changed.ed25519_public, &changed.x25519_public),
            own,
            "the comparison would pass"
        );

        let bytes = secure_export(&owner, &make_contact(&recipient_id), &sample_note()).unwrap();
        let received = secure_import(&recipient_id, &[changed], &bytes).unwrap();
        assert_eq!(received.sender_name, None);
        assert!(!received.sender_verified);
        assert_eq!(received.sender_fingerprint.as_deref(), Some(&*own));
    }

    /// `SEC-06`: nothing outside the encrypted body tells which X25519 key the
    /// sender receives files under.
    #[test]
    fn the_senders_other_half_is_not_in_the_clear() {
        let sender_id = make_identity();
        let contact = make_contact(&make_identity());
        let bytes = secure_export(&sender_id, &contact, &sample_note()).unwrap();
        let half = sender_id.x25519_public;
        assert!(!bytes.windows(half.len()).any(|window| window == half));
    }

    #[test]
    fn wrong_recipient_fails() {
        let sender_id = make_identity();
        let intended_recipient = make_identity();
        let wrong_recipient = make_identity();
        let recipient_contact = Contact {
            id: [0xDDu8; 16],
            name: "Intended".to_string(),
            ed25519_public: intended_recipient.ed25519_public,
            x25519_public: intended_recipient.x25519_public,
            fingerprint_verified: true,
            added_at: 0,
        };
        let note = sample_note();

        let bytes = secure_export(&sender_id, &recipient_contact, &note).unwrap();
        let result = secure_import(&wrong_recipient, &[], &bytes);
        assert!(result.is_err(), "wrong recipient must fail");
        assert!(result.unwrap_err().contains("not addressed to you"));
    }

    #[test]
    fn tampered_signature_rejected() {
        let sender_id = make_identity();
        let recipient_id = make_identity();
        let recipient_contact = Contact {
            id: [0xEEu8; 16],
            name: "R".to_string(),
            ed25519_public: recipient_id.ed25519_public,
            x25519_public: recipient_id.x25519_public,
            fingerprint_verified: true,
            added_at: 0,
        };
        let note = sample_note();

        let mut bytes = secure_export(&sender_id, &recipient_contact, &note).unwrap();
        // Flip a bit in the signature area
        bytes[160] ^= 0xFF;

        let result = secure_import(&recipient_id, &[], &bytes);
        assert!(result.is_err(), "tampered signature must be rejected");
    }

    #[test]
    fn is_agasec_file_detects_magic() {
        let mut buf = [0u8; 16];
        buf[0..8].copy_from_slice(MAGIC);
        assert!(is_agasec_file(&buf));
        // Legacy ZELDASEC magic also recognized
        let mut zelda_buf = [0u8; 16];
        zelda_buf[0..8].copy_from_slice(b"ZELDASEC");
        assert!(is_agasec_file(&zelda_buf));
        assert!(!is_agasec_file(b"AGAMLOCK\x01\x00"));
        assert!(!is_agasec_file(b""));
        assert!(!is_agasec_file(b"short"));
    }

    #[test]
    fn import_zeldasec_magic_returns_helpful_error() {
        let mut fake = b"ZELDASEC".to_vec();
        fake.extend([0u8; 200]);
        let err = secure_import(&make_identity(), &[], &fake).unwrap_err();
        assert!(err.contains("old ZELDASEC format"), "got: {err}");
    }

    #[test]
    fn agasec_roundtrip_between_different_identities() {
        let sender_id = make_identity();
        let recipient_id = make_identity();
        let recipient_contact = Contact {
            id: [0xFFu8; 16],
            name: "Recipient".to_string(),
            ed25519_public: recipient_id.ed25519_public,
            x25519_public: recipient_id.x25519_public,
            fingerprint_verified: true,
            added_at: 0,
        };
        let note = sample_note();
        let bytes = secure_export(&sender_id, &recipient_contact, &note).unwrap();
        assert_eq!(&bytes[0..8], b"AGAMSEC1");
        let imported = secure_import(&recipient_id, &[], &bytes).unwrap().note;
        assert_eq!(imported.title, note.title);
        assert_eq!(imported.content, note.content);
    }

    /// An exchange file the released 4.0.0 wrote is read, within its seven days and
    /// not after. The file and why it is never regenerated: `stress::old_files`.
    #[test]
    fn an_exchange_file_written_by_4_0_0_is_read() {
        let file = include_bytes!("../stress/testdata/note-4.0.0.bin");
        let sent_at = 1_797_904_569;
        let secret = x25519_dalek::StaticSecret::from([9; 32]);
        let recipient = IdentityKeypair {
            ed25519_secret: [7; 32],
            ed25519_public: [0; 32],
            x25519_secret: secret.to_bytes(),
            x25519_public: x25519_dalek::PublicKey::from(&secret).to_bytes(),
        };

        let last_moment = sent_at + REPLAY_WINDOW_SECS;
        let received = secure_import_at(&recipient, &[], file, last_moment).unwrap();
        let note = received.note;
        assert_eq!(note.title, "Від друга");
        assert_eq!(note.content, "Meet at 19:00.\nДо зустрічі!");
        assert_eq!((note.id, note.section), ([0xEE; 16], None));
        assert_eq!(note.created_at, 1_796_083_205);
        assert_eq!(received.sender_name, None, "nobody is in the contact list");
        assert_eq!(
            received.sender_fingerprint, None,
            "4.0.0 did not write the other half of the sender's key"
        );
        assert_eq!(received.sent_at, sent_at);
        assert_eq!(Some(received.message_id), message_id_of(file));

        // A sender who is a contact is still named, and shown with the
        // fingerprint of the key in the contact list.
        let mut contact = make_contact(&make_identity());
        contact.ed25519_public.copy_from_slice(&file[9..41]);
        let fingerprint =
            crate::crypto::identity::fingerprint(&contact.ed25519_public, &contact.x25519_public);
        let received = secure_import_at(&recipient, &[contact], file, last_moment).unwrap();
        assert_eq!(received.sender_name.as_deref(), Some("Alice"));
        assert_eq!(received.sender_fingerprint, Some(fingerprint));

        assert!(secure_import_at(&recipient, &[], file, last_moment + 1)
            .unwrap_err()
            .contains("replay window"));
    }

    /// The same for the files 4.0.1 writes, which carry both halves of the
    /// sender's key: the fingerprint shown is the sender's own, contact or not.
    #[test]
    fn an_exchange_file_written_by_4_0_1_is_read() {
        let file = include_bytes!("../stress/testdata/note-4.0.1.bin");
        let sent_at = i64::from_le_bytes(file[121..129].try_into().unwrap());
        let (sender, recipient) = (golden_identity(11, 13), golden_identity(7, 9));
        let received = secure_import_at(&recipient, &[], file, sent_at).unwrap();
        assert_eq!(received.note.title, "Від друга");
        assert_eq!(received.note.content, "Meet at 19:00.\nДо зустрічі!");
        assert_eq!(
            (received.note.id, received.note.section),
            ([0xEF; 16], None)
        );
        assert_eq!(received.sender_name, None);
        let fingerprint =
            crate::crypto::identity::fingerprint(&sender.ed25519_public, &sender.x25519_public);
        assert_eq!(received.sender_fingerprint, Some(fingerprint));
    }

    /// The keypair made of these two secrets, as `stress::old_files` makes it.
    fn golden_identity(sign: u8, agree: u8) -> IdentityKeypair {
        let signing = ed25519_dalek::SigningKey::from_bytes(&[sign; 32]);
        let secret = x25519_dalek::StaticSecret::from([agree; 32]);
        IdentityKeypair {
            ed25519_secret: signing.to_bytes(),
            ed25519_public: signing.verifying_key().to_bytes(),
            x25519_secret: secret.to_bytes(),
            x25519_public: x25519_dalek::PublicKey::from(&secret).to_bytes(),
        }
    }

    #[test]
    fn agasec_addressed_to_wrong_recipient_fails() {
        let sender_id = make_identity();
        let intended_recipient = make_identity();
        let wrong_recipient = make_identity();
        let recipient_contact = Contact {
            id: [0xFEu8; 16],
            name: "Intended".to_string(),
            ed25519_public: intended_recipient.ed25519_public,
            x25519_public: intended_recipient.x25519_public,
            fingerprint_verified: true,
            added_at: 0,
        };
        let bytes = secure_export(&sender_id, &recipient_contact, &sample_note()).unwrap();
        let result = secure_import(&wrong_recipient, &[], &bytes);
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("not addressed to you"));
    }

    #[test]
    fn extreme_timestamp_is_rejected_without_panicking() {
        // Regression: the replay-window check was `(now - timestamp).abs()`,
        // which overflows for a far-past timestamp and then panics in `abs()` on
        // the input that lands exactly on `i64::MIN`. With `panic = "abort"` in
        // the release profile that is a crafted file killing the process.
        let sender_id = make_identity();
        let recipient_id = make_identity();
        let recipient_contact = Contact {
            id: [0x01u8; 16],
            name: "R".to_string(),
            ed25519_public: recipient_id.ed25519_public,
            x25519_public: recipient_id.x25519_public,
            fingerprint_verified: true,
            added_at: 0,
        };
        let base = secure_export(&sender_id, &recipient_contact, &sample_note()).unwrap();

        let now = chrono::Utc::now().timestamp();
        for ts in [i64::MIN, i64::MIN + 1, i64::MAX, now.wrapping_sub(i64::MIN)] {
            let mut bytes = base.clone();
            bytes[121..129].copy_from_slice(&ts.to_le_bytes());
            assert!(
                secure_import(&recipient_id, &[], &bytes).is_err(),
                "timestamp {ts} must be rejected, not panic"
            );
        }
    }

    #[test]
    fn oversized_file_is_rejected_before_any_work() {
        let recipient_id = make_identity();
        let mut bytes = vec![0u8; MAX_EXCHANGE_FILE_BYTES + 1];
        bytes[0..8].copy_from_slice(MAGIC);
        bytes[8] = VERSION;
        let err = secure_import(&recipient_id, &[], &bytes).unwrap_err();
        assert!(err.contains("too large"), "got: {err}");
    }

    #[test]
    fn note_breaking_the_model_limits_is_rejected() {
        // A note is authenticated by whoever sent it — and an unknown sender is
        // explicitly accepted — so authentication alone must not be enough to get
        // an over-long note into the vault.
        use crate::notes::model::MAX_CONTENT_LEN;
        let sender_id = make_identity();
        let recipient_id = make_identity();
        let recipient_contact = Contact {
            id: [0x02u8; 16],
            name: "R".to_string(),
            ed25519_public: recipient_id.ed25519_public,
            x25519_public: recipient_id.x25519_public,
            fingerprint_verified: true,
            added_at: 0,
        };

        // Build the note directly: `Note::new` would reject it at construction.
        let oversized = Note {
            id: [0x03u8; 16],
            title: "Oversized".to_string(),
            content: "x".repeat(MAX_CONTENT_LEN + 1),
            created_at: 0,
            modified_at: 0,
            section: None,
        };
        let bytes = secure_export(&sender_id, &recipient_contact, &oversized).unwrap();
        let err = secure_import(&recipient_id, &[], &bytes).unwrap_err();
        assert!(err.contains("invalid note"), "got: {err}");
    }

    #[test]
    fn pkcs7_pad_and_unpad_roundtrip() {
        for len in [0_usize, 1, 255, 256, 257, 511, 512] {
            let data: Vec<u8> = (0..len)
                .map(|i| u8::try_from(i % 256).expect("i % 256 always fits u8"))
                .collect();
            let padded = pkcs7_pad(&data);
            assert_eq!(padded.len() % PAD_BLOCK, 0);
            let unpadded = pkcs7_unpad(&padded).unwrap();
            assert_eq!(unpadded, data);
        }
    }

    #[test]
    fn pkcs7_pad_always_adds_a_whole_block_when_already_aligned() {
        // The block-aligned case is the one with the sentinel: a full 256-byte
        // pad is stored as pad_byte 0, because 256 does not fit in a u8.
        let data = vec![0xAAu8; PAD_BLOCK];
        let padded = pkcs7_pad(&data);
        assert_eq!(padded.len(), 2 * PAD_BLOCK);
        assert!(
            padded[PAD_BLOCK..].iter().all(|&b| b == 0),
            "a full-block pad must be written as the 0 sentinel"
        );
        assert_eq!(pkcs7_unpad(&padded).unwrap(), data);
    }

    #[test]
    fn pkcs7_unpad_rejects_a_misaligned_or_empty_buffer() {
        assert!(pkcs7_unpad(&[]).is_err(), "empty input is not padded data");
        assert!(
            pkcs7_unpad(&[0u8; PAD_BLOCK - 1]).is_err(),
            "a length that is not a multiple of the block size is invalid"
        );
    }

    #[test]
    fn pkcs7_unpad_rejects_inconsistent_padding_bytes() {
        // Decryption authenticates first, so this only fires on a genuinely
        // malformed plaintext — but it must be an error, not a silent truncation.
        let mut padded = pkcs7_pad(b"hello");
        let last = padded.len() - 1;
        padded[last - 1] ^= 0xFF;
        assert!(pkcs7_unpad(&padded).is_err());
    }

    #[test]
    fn padding_hides_the_note_length() {
        // The point of padding to 256-byte blocks: two notes of very different
        // sizes must produce the same ciphertext length as long as they land in
        // the same block, so the file size does not leak the note's length.
        let short = pkcs7_pad(b"a");
        let long_note = [b'x'; 200];
        let longer = pkcs7_pad(&long_note);
        assert_eq!(short.len(), longer.len());
    }

    /// I-1: the decrypted exchange payload is bounded before it is decoded.
    ///
    /// This is the decoder whose input is chosen by someone who may be the
    /// attacker — `secure_import` accepts unknown senders by design, so passing
    /// Poly1305 proves only that the *sender* authenticated the message. The
    /// bound is reached directly rather than through `secure_import`, which
    /// caps the whole file at the same size and so can never present an
    /// oversized plaintext: that layering is the point, and this pins the inner
    /// half of it independently of the outer one.
    ///
    /// Discriminating, not merely a contract test: the oversized buffer is
    /// valid padded input carrying a well-formed `Note`, so without the length
    /// check it decodes successfully.
    #[test]
    fn an_oversized_exchange_payload_is_refused_before_it_is_decoded() {
        use chacha20poly1305::aead::{Aead, KeyInit};

        let key = [0x3Cu8; 32];
        let nonce = [0x4Du8; 24];

        // A real note, then padding out past the cap. PKCS#7 here pads to the
        // next 256-byte block, so the result stays a shape `pkcs7_unpad`
        // accepts and the only thing wrong with it is its size.
        let note = Note::new([0x11u8; 16], "Big", "x", 1_000).unwrap();
        let mut plaintext = exchange_bincode_config()
            .serialize(&ExchangeNote::from_note(&note))
            .unwrap();
        plaintext.resize(usize::try_from(MAX_EXCHANGE_PAYLOAD_BYTES).unwrap() + 1, 0);
        let padded = pkcs7_pad(&plaintext);

        let cipher = XChaCha20Poly1305::new((&key).into());
        let ciphertext = cipher
            .encrypt(
                chacha20poly1305::XNonce::from_slice(&nonce),
                padded.as_slice(),
            )
            .unwrap();

        let err = decrypt_note(&key, &nonce, &ciphertext).unwrap_err();
        assert!(
            err.contains("too large"),
            "an oversized payload must be refused by the size bound, got: {err}"
        );

        // …and the same construction inside the cap decodes, so the test is
        // measuring the bound rather than a broken fixture.
        let small = pkcs7_pad(
            &exchange_bincode_config()
                .serialize(&ExchangeNote::from_note(&note))
                .unwrap(),
        );
        let ok_ct = cipher
            .encrypt(
                chacha20poly1305::XNonce::from_slice(&nonce),
                small.as_slice(),
            )
            .unwrap();
        assert_eq!(decrypt_note(&key, &nonce, &ok_ct).unwrap().0.title, "Big");
    }

    // ── The wire type ────────────────────────────────────────────────────────

    /// The exchange payload's bytes, written out as a literal.
    ///
    /// The format's regression anchor. It used to have none: the payload was
    /// `Note` serialised directly, so its bytes were whatever `Note`'s field list
    /// happened to be, and a field added to the vault's model would have changed
    /// the wire format of every `.agasec` with every test still green — the
    /// round-trip tests encode and decode with the same build, so they agree
    /// with themselves whatever the bytes are.
    ///
    /// The expectation is built by hand, field by field, in the fixint
    /// little-endian layout, and the note it is compared against **carries a
    /// section** — so this fails if `Note`'s shape leaks into the wire again,
    /// not only if `ExchangeNote` changes. These are the same bytes a pre-section
    /// build wrote for the same note, which is what keeps the `.agasec` format,
    /// and its version byte, unchanged.
    #[test]
    fn wire_bytes_are_pinned_independently_of_the_note_model() {
        use crate::notes::model::Section;

        let mut note = Note::new([0x11u8; 16], "Ab", "xyz", 0x0102_0304).unwrap();
        note.modified_at = -2;
        note.section = Some(Section::Violet);

        #[rustfmt::skip]
        let expected: Vec<u8> = [
            &[0x11u8; 16][..],                        // id
            &[2, 0, 0, 0, 0, 0, 0, 0], b"Ab",         // title: u64 length, bytes
            &[3, 0, 0, 0, 0, 0, 0, 0], b"xyz",        // content
            &[0x04, 0x03, 0x02, 0x01, 0, 0, 0, 0],    // created_at, i64 LE
            &[0xFE, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF], // modified_at = -2
        ]
        .concat();

        let wire = exchange_bincode_config()
            .serialize(&ExchangeNote::from_note(&note))
            .unwrap();
        assert_eq!(wire, expected, "the .agasec payload bytes moved");
        assert_eq!(wire.len(), 16 + 8 + 2 + 8 + 3 + 8 + 8);

        // `SEC-06`: the whole body is those bytes and the sender's X25519 public
        // key after them, with nothing in between.
        let body = exchange_bincode_config()
            .serialize(&ExchangeBody {
                note: ExchangeNote::from_note(&note),
                sender_x25519_public: [0x5E; 32],
            })
            .unwrap();
        assert_eq!(body, [&expected[..], &[0x5E; 32]].concat());

        // …and they decode back, into a note with no section.
        let back = exchange_bincode_config()
            .deserialize::<ExchangeNote>(&expected)
            .unwrap()
            .into_note();
        assert_eq!(back.title, "Ab");
        assert_eq!(back.content, "xyz");
        assert_eq!(back.created_at, 0x0102_0304);
        assert_eq!(back.modified_at, -2);
        assert_eq!(back.section, None);
    }

    /// A note sent from a section arrives in none, through the whole format.
    #[test]
    fn an_imported_note_has_no_section() {
        use crate::notes::model::Section;

        let sender_id = make_identity();
        let recipient_id = make_identity();
        let recipient_contact = Contact {
            id: [0x0Au8; 16],
            name: "R".to_string(),
            ed25519_public: recipient_id.ed25519_public,
            x25519_public: recipient_id.x25519_public,
            fingerprint_verified: true,
            added_at: 0,
        };
        for section in Section::ALL {
            let mut note = sample_note();
            note.section = Some(section);
            let bytes = secure_export(&sender_id, &recipient_contact, &note).unwrap();
            let imported = secure_import(&recipient_id, &[], &bytes).unwrap().note;
            assert_eq!(imported.section, None, "{section:?} travelled");
            assert_eq!(imported.title, note.title);
            assert_eq!(imported.content, note.content);
        }
    }

    /// D-1: the advisory register must not excuse bincode on a claim this
    /// module contradicts.
    ///
    /// `.cargo/audit.toml` ignores RUSTSEC-2025-0141 (bincode 1.3.3,
    /// unmaintained), and justified it with "it is never exposed to
    /// attacker-chosen input" — true of the vault payload, whose HMAC and
    /// Poly1305 tag are checked first, and false of this file. `secure_import`
    /// accepts unknown senders by design, so the party who authenticated an
    /// `.agasec` message may be the attacker, and `decrypt_note` hands its
    /// plaintext straight to bincode.
    ///
    /// An ignore is only as good as its stated reason: the next reader inherits
    /// the conclusion, so a reason that has stopped being true is the thing to
    /// catch. This asserts the claim is gone and that the register names the
    /// path that disproved it.
    #[test]
    fn the_advisory_register_does_not_call_this_decoder_unreachable() {
        let register = std::fs::read_to_string(".cargo/audit.toml")
            .expect(".cargo/audit.toml must be readable at test time");

        assert!(
            register.contains("RUSTSEC-2025-0141"),
            "the bincode advisory entry has moved — re-check this test"
        );
        assert!(
            !register.contains("it is never exposed to attacker-chosen input"),
            "the bincode ignore claims a reachability property this module breaks"
        );
        assert!(
            register.contains("secure_exchange"),
            "the bincode ignore must name the path that decodes untrusted input"
        );
    }
}

// Adversarial stress harness for this decoder — see `crate::stress`.
// A child module so it can reach the private helpers above; test-only.
#[cfg(test)]
#[path = "secure_exchange_stress.rs"]
mod stress;
