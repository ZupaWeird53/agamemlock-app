//! S1 — adversarial harness for [`secure_import`], the one decoder in this
//! program whose input is chosen by someone who may be the attacker.
//!
//! Test-only: declared `#[cfg(test)]` at the foot of `secure_exchange.rs`, and a
//! child of that module so it can reach `pkcs7_unpad`, `decrypt_note` and the
//! bincode configuration without any of them being made more public.
//!
//! # Invariants, written down before any test
//!
//! * **Totality.** For any bytes, any recipient identity and any contact list,
//!   `secure_import` returns — `Ok` or `Err` — without panicking. `panic =
//!   "abort"` makes a panic here a crash primitive driven by a file.
//! * **Bounded allocation.** No allocation larger than a small multiple of the
//!   input is ever requested, whatever a length field claims. Measured with
//!   [`crate::stress::alloc_probe`], not inferred.
//! * **Acceptance.** A file decodes only when magic, version, recipient,
//!   timestamp window, strict Ed25519 signature, ECDH, Poly1305, PKCS#7 padding,
//!   bincode and `validate_note` all pass.
//!
//! # What the attacker controls
//!
//! Every byte. And — because unknown senders are accepted by design — the
//! attacker can hold a real identity, so a valid signature, a valid key
//! agreement and a valid Poly1305 tag are all theirs to produce. Everything past
//! the AEAD is therefore attacker-chosen plaintext handed to bincode 1.3. The
//! [`Forge`] below is how this harness gets there: a fuzzer that mutates random
//! bytes dies at the signature check and never reaches that branch.

use super::*;
use crate::notes::model::{validate_note, IdentityKeypair, Note, VaultPayload};
use crate::stress::alloc_probe::largest_allocation_during;
use crate::stress::config::{heavy_cases, seeded};
use chacha20poly1305::aead::{Aead, KeyInit};
use proptest::prelude::*;

// ── The forge ─────────────────────────────────────────────────────────────────

fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

fn salt(sender_ed25519: &[u8; 32], recipient_x25519: &[u8; 32]) -> [u8; 64] {
    let mut salt = [0u8; 64];
    salt[0..32].copy_from_slice(sender_ed25519);
    salt[32..64].copy_from_slice(recipient_x25519);
    salt
}

/// Every header field an AGAMSEC1 file carries, settable independently.
#[derive(Clone, Debug)]
struct Forge {
    magic: [u8; 8],
    version: u8,
    recipient: [u8; 32],
    message_id: [u8; 16],
    timestamp: i64,
    nonce: [u8; 24],
}

impl Forge {
    fn to(recipient: &IdentityKeypair) -> Self {
        Self {
            magic: *MAGIC,
            version: VERSION,
            recipient: recipient.x25519_public,
            message_id: [0x42; 16],
            timestamp: now(),
            nonce: [0x24; 24],
        }
    }

    /// A complete file from `sender`: signed with `sender`'s real key, keyed by
    /// a real ephemeral agreement exactly as `secure_export` keys it, and
    /// carrying `padded` **as given** — no padding is added, so the plaintext
    /// the decoder unpads and hands to bincode is entirely the caller's.
    fn seal(&self, sender: &IdentityKeypair, padded: &[u8]) -> Vec<u8> {
        let eph = crate::crypto::ecdh::EphemeralX25519::generate().unwrap();
        let eph_public = eph.public;
        let shared = eph.diffie_hellman(&self.recipient);
        let key = zeroize::Zeroizing::new(
            shared
                .derive_message_key(
                    &salt(&sender.ed25519_public, &self.recipient),
                    &self.message_id,
                )
                .expect("a freshly generated ephemeral key is never degenerate"),
        );
        let ciphertext = XChaCha20Poly1305::new((&*key).into())
            .encrypt(chacha20poly1305::XNonce::from_slice(&self.nonce), padded)
            .expect("encryption of any length the harness builds succeeds");

        let mut out = vec![0u8; HEADER_LEN];
        out[0..8].copy_from_slice(&self.magic);
        out[8] = self.version;
        out[41..73].copy_from_slice(&eph_public);
        out[73..105].copy_from_slice(&self.recipient);
        out[105..121].copy_from_slice(&self.message_id);
        out[121..129].copy_from_slice(&self.timestamp.to_le_bytes());
        out[129..153].copy_from_slice(&self.nonce);
        resign(&mut out, sender);
        out.extend_from_slice(&ciphertext);
        out
    }
}

/// Makes `bytes[0..153]` carry a valid signature by `signer`: writes `signer`'s
/// public key into the sender field and signs the result. After this the
/// signature check passes whatever else the header says.
fn resign(bytes: &mut [u8], signer: &IdentityKeypair) {
    bytes[9..41].copy_from_slice(&signer.ed25519_public);
    let sig = crate::crypto::identity::IdentitySigningKey::from_bytes(signer.ed25519_secret)
        .sign(&bytes[0..153]);
    bytes[153..217].copy_from_slice(&sig);
}

/// An `ExchangeNote` in the exact byte layout `exchange_bincode_config` reads — fixint,
/// little-endian — with both string **length prefixes** chosen independently of
/// the bytes that follow them.
fn raw_note(
    title: &[u8],
    title_len: u64,
    content: &[u8],
    content_len: u64,
    created: i64,
    modified: i64,
) -> Vec<u8> {
    let mut v = vec![0x11u8; 16];
    v.extend_from_slice(&title_len.to_le_bytes());
    v.extend_from_slice(title);
    v.extend_from_slice(&content_len.to_le_bytes());
    v.extend_from_slice(content);
    v.extend_from_slice(&created.to_le_bytes());
    v.extend_from_slice(&modified.to_le_bytes());
    v
}

/// A well-formed note payload.
fn honest(title: &str, content: &str) -> Vec<u8> {
    raw_note(
        title.as_bytes(),
        title.len() as u64,
        content.as_bytes(),
        content.len() as u64,
        1_000,
        2_000,
    )
}

/// Runs `secure_import` under the allocation probe and checks the two
/// properties every case in this file shares: the largest allocation it asked
/// for is bounded by its input, and anything it accepted is a note the model
/// accepts.
fn import_bounded(recipient: &IdentityKeypair, bytes: &[u8]) -> Result<Received, String> {
    let (result, largest) = largest_allocation_during(|| secure_import(recipient, &[], bytes));
    // The AEAD copies the ciphertext once and unpadding copies it once more;
    // bincode's slice reader never reserves more than the bytes that remain.
    // Anything past twice the input plus a page is an allocation sized from a
    // field rather than from the data.
    let bound = 2 * bytes.len() + 64 * 1024;
    assert!(
        largest <= bound,
        "secure_import asked for {largest} bytes on a {}-byte input (bound {bound})",
        bytes.len()
    );
    if let Ok(Received { note, .. }) = &result {
        assert!(
            validate_note(note).is_ok(),
            "secure_import returned a note the model refuses: title {} chars, content {} chars",
            note.title.chars().count(),
            note.content.chars().count()
        );
    }
    result
}

// ── The forge is sound ────────────────────────────────────────────────────────

/// Without this every property below could be vacuous: a forge that built a
/// broken file would make every hostile case "fail" for the wrong reason.
#[test]
fn the_forge_builds_what_secure_export_builds() {
    let sender = IdentityKeypair::generate();
    let recipient = IdentityKeypair::generate();

    let note = Note::new([0x11; 16], "Forged", "content", 1_000).unwrap();
    let mut expected = exchange_bincode_config()
        .serialize(&ExchangeNote::from_note(&note))
        .unwrap();
    // `Note::new` sets both timestamps to `now`; `honest` writes 1000 and 2000.
    expected.truncate(expected.len() - 8);
    expected.extend_from_slice(&2_000i64.to_le_bytes());
    assert_eq!(
        honest("Forged", "content"),
        expected,
        "raw_note layout drifted"
    );

    let file = Forge::to(&recipient).seal(&sender, &pkcs7_pad(&expected));
    let received = import_bounded(&recipient, &file).expect("a forged file must decode");
    assert_eq!(received.note.title, "Forged");
    assert_eq!(received.note.content, "content");
    assert!(
        received.sender_name.is_none(),
        "the sender is not a contact"
    );
}

/// `SEC-06`: whatever a sender writes after the note, the sender's fingerprint
/// is over the key that signed the file. Fewer than 32 bytes there are no key
/// and show none; the first 32 are the X25519 half; the rest is nothing.
#[test]
fn what_follows_the_note_is_the_other_half_of_the_signing_key_or_nothing() {
    let sender = IdentityKeypair::generate();
    let recipient = IdentityKeypair::generate();
    let somebody = IdentityKeypair::generate();
    let theirs =
        crate::crypto::identity::fingerprint(&somebody.ed25519_public, &somebody.x25519_public);
    let claims = [&somebody.x25519_public[..], &somebody.ed25519_public[..]].concat();
    for len in 0..=claims.len() {
        let mut plaintext = honest("Forged", "content");
        plaintext.extend_from_slice(&claims[..len]);
        let file = Forge::to(&recipient).seal(&sender, &pkcs7_pad(&plaintext));
        let received = import_bounded(&recipient, &file).expect("a forged file must decode");
        assert_eq!(received.note.content, "content");
        let expected = (len >= 32).then(|| {
            crate::crypto::identity::fingerprint(&sender.ed25519_public, &somebody.x25519_public)
        });
        assert_eq!(received.sender_fingerprint, expected, "{len} bytes");
        assert_ne!(received.sender_fingerprint.as_ref(), Some(&theirs));
    }
}

// ── Valid signature, hostile payload ──────────────────────────────────────────

/// Length prefixes at and around every boundary that matters, plus the whole
/// `u64` range.
fn hostile_len() -> impl Strategy<Value = u64> {
    prop_oneof![
        Just(0u64),
        Just(1),
        Just(20),
        Just(80),
        Just(81),
        Just(9_999),
        Just(40_000),
        Just(MAX_EXCHANGE_PAYLOAD_BYTES - 1),
        Just(MAX_EXCHANGE_PAYLOAD_BYTES),
        Just(MAX_EXCHANGE_PAYLOAD_BYTES + 1),
        Just(1u64 << 32),
        Just(u64::MAX / 2),
        Just(u64::MAX - 1),
        Just(u64::MAX),
        0u64..70_000,
        any::<u64>(),
    ]
}

fn check_hostile_prefixes(
    title: &[u8],
    title_len: u64,
    content: &[u8],
    content_len: u64,
    trailing: &[u8],
    stamps: (i64, i64),
) {
    let sender = IdentityKeypair::generate();
    let recipient = IdentityKeypair::generate();
    let mut plaintext = raw_note(title, title_len, content, content_len, stamps.0, stamps.1);
    plaintext.extend_from_slice(trailing);
    let file = Forge::to(&recipient).seal(&sender, &pkcs7_pad(&plaintext));
    let _ = import_bounded(&recipient, &file);
}

fn check_arbitrary_plaintext(body: &[u8], pad_it: bool) {
    let sender = IdentityKeypair::generate();
    let recipient = IdentityKeypair::generate();
    let padded = if pad_it {
        pkcs7_pad(body)
    } else {
        // Hostile padding too: a block-aligned buffer whose last byte is
        // whatever the generator produced.
        let mut raw = body.to_vec();
        raw.resize(raw.len().div_ceil(PAD_BLOCK).max(1) * PAD_BLOCK, 0xA5);
        raw
    };
    let file = Forge::to(&recipient).seal(&sender, &padded);
    let _ = import_bounded(&recipient, &file);
}

proptest! {
    #![proptest_config(seeded(256, 0x51_01))]

    /// The branch RUSTSEC-2025-0141 is about: bincode 1.3 fed attacker-chosen
    /// plaintext behind a signature, key agreement and tag that all verify.
    #[test]
    fn hostile_length_prefixes_behind_a_valid_signature(
        title in prop::collection::vec(any::<u8>(), 0..128),
        title_len in hostile_len(),
        content in prop::collection::vec(any::<u8>(), 0..2048),
        content_len in hostile_len(),
        trailing in prop::collection::vec(any::<u8>(), 0..512),
        stamps in (any::<i64>(), any::<i64>()),
    ) {
        check_hostile_prefixes(&title, title_len, &content, content_len, &trailing, stamps);
    }

    #[test]
    fn arbitrary_plaintext_behind_a_valid_signature(
        body in prop::collection::vec(any::<u8>(), 0..8192),
        pad_it in any::<bool>(),
    ) {
        check_arbitrary_plaintext(&body, pad_it);
    }
}

proptest! {
    #![proptest_config(seeded(heavy_cases(20_000), 0x51_01))]

    #[test]
    #[ignore = "heavy tier: ~20k forged files, minutes; run by hand with --ignored heavy_"]
    fn heavy_hostile_length_prefixes_behind_a_valid_signature(
        title in prop::collection::vec(any::<u8>(), 0..128),
        title_len in hostile_len(),
        content in prop::collection::vec(any::<u8>(), 0..2048),
        content_len in hostile_len(),
        trailing in prop::collection::vec(any::<u8>(), 0..512),
        stamps in (any::<i64>(), any::<i64>()),
    ) {
        check_hostile_prefixes(&title, title_len, &content, content_len, &trailing, stamps);
    }

    #[test]
    #[ignore = "heavy tier: ~20k forged files, minutes; run by hand with --ignored heavy_"]
    fn heavy_arbitrary_plaintext_behind_a_valid_signature(
        body in prop::collection::vec(any::<u8>(), 0..65_536),
        pad_it in any::<bool>(),
    ) {
        check_arbitrary_plaintext(&body, pad_it);
    }
}

/// Every string-level hostility a sender can put in a note, one at a time,
/// behind a valid signature. The expectations are what the code does today;
/// the ones marked "accepted" that a reader might not expect are carried to the
/// report's Part D rather than decided here.
#[test]
fn string_hostility_behind_a_valid_signature() {
    let sender = IdentityKeypair::generate();
    let recipient = IdentityKeypair::generate();
    let clef = "\u{1D11E}"; // four bytes of UTF-8, one char

    let cases: Vec<(&str, Vec<u8>, bool)> = vec![
        (
            "invalid UTF-8 in the title",
            raw_note(b"\xFF\xFE", 2, b"x", 1, 0, 0),
            false,
        ),
        (
            "overlong NUL in the title",
            raw_note(b"\xC0\x80", 2, b"x", 1, 0, 0),
            false,
        ),
        (
            "UTF-16 surrogate in the title",
            raw_note(b"\xED\xA0\x80", 3, b"x", 1, 0, 0),
            false,
        ),
        (
            "invalid UTF-8 in the content",
            raw_note(b"t", 1, b"\x80", 1, 0, 0),
            false,
        ),
        ("empty title", honest("", "x"), false),
        ("20 four-byte chars", honest(&clef.repeat(20), "x"), true),
        ("21 four-byte chars", honest(&clef.repeat(21), "x"), false),
        (
            "9999 four-byte chars of content",
            honest("t", &clef.repeat(9_999)),
            true,
        ),
        (
            "10000 chars of content",
            honest("t", &"a".repeat(10_000)),
            false,
        ),
        (
            "title prefix one past the data",
            raw_note(b"abc", 4, b"", 0, 0, 0),
            false,
        ),
        (
            "content prefix one past the data",
            raw_note(b"t", 1, b"abc", 4, 0, 0),
            false,
        ),
        (
            "payload cut inside the timestamps",
            {
                let mut v = honest("t", "c");
                v.truncate(v.len() - 3);
                v
            },
            false,
        ),
        // Accepted today — see Part D.
        ("NUL inside the title", honest("a\0b", "x"), true),
        (
            "right-to-left override in the title",
            honest("gpj.\u{202E}exe", "x"),
            true,
        ),
        ("newlines in the title", honest("line\nbreak", "x"), true),
        (
            "timestamps at the i64 extremes",
            raw_note(b"t", 1, b"c", 1, i64::MIN, i64::MAX),
            true,
        ),
    ];

    for (what, plaintext, accepted) in cases {
        let file = Forge::to(&recipient).seal(&sender, &pkcs7_pad(&plaintext));
        let result = import_bounded(&recipient, &file);
        assert_eq!(
            result.is_ok(),
            accepted,
            "{what}: expected {}, got {result:?}",
            if accepted { "accepted" } else { "refused" }
        );
    }
}

/// `Note` is `[u8; 16], String, String, i64, i64` — no sequence, no enum, no
/// `Option`, nothing recursive. So the "deeply nested bincode" hostility the
/// advisory worries about has no shape to take here: whatever the bytes say,
/// bincode reads exactly five fields and stops. This pins that by feeding a
/// megabyte of what, to a recursive type, would be nesting markers, and checking
/// the decode is refused promptly and without a large allocation.
#[test]
fn a_flat_type_gives_nesting_nowhere_to_go() {
    let sender = IdentityKeypair::generate();
    let recipient = IdentityKeypair::generate();
    let biggest_padded = (MAX_EXCHANGE_FILE_BYTES - HEADER_LEN - 16) / PAD_BLOCK * PAD_BLOCK;
    for fill in [0x00u8, 0x01, 0x7F, 0xFF] {
        let mut plaintext = vec![fill; biggest_padded - 1];
        plaintext.truncate(biggest_padded - 1);
        let file = Forge::to(&recipient).seal(&sender, &pkcs7_pad(&plaintext));
        assert!(file.len() <= MAX_EXCHANGE_FILE_BYTES);
        let started = std::time::Instant::now();
        let result = import_bounded(&recipient, &file);
        assert!(result.is_err(), "fill {fill:#04x} decoded as a note");
        assert!(
            started.elapsed() < std::time::Duration::from_secs(10),
            "a 1 MiB hostile payload took {:?}",
            started.elapsed()
        );
    }
}

// ── The size caps ─────────────────────────────────────────────────────────────

/// The largest file with a valid shape is `HEADER_LEN + (a multiple of 256) +
/// 16` bytes, so the file cap — not the payload cap — is the one that binds, and
/// the inner cap in `decrypt_note` is defence in depth that no file reaching it
/// through `secure_import` can hit.
#[test]
fn the_file_cap_binds_before_the_payload_cap() {
    let biggest_padded = (MAX_EXCHANGE_FILE_BYTES - HEADER_LEN - 16) / PAD_BLOCK * PAD_BLOCK;
    assert!(HEADER_LEN + biggest_padded + 16 <= MAX_EXCHANGE_FILE_BYTES);
    assert!(HEADER_LEN + biggest_padded + PAD_BLOCK + 16 > MAX_EXCHANGE_FILE_BYTES);
    // Unpadding removes at least one byte.
    assert!(
        (biggest_padded as u64) - 1 < MAX_EXCHANGE_PAYLOAD_BYTES,
        "the payload cap would be reachable through secure_import"
    );
}

/// At the file cap: the biggest well-shaped file carrying a real note and a
/// megabyte of trailing bytes decodes (bincode is configured to allow trailing
/// bytes — see Part D), and one block more is refused by size before any work.
#[test]
fn a_file_at_the_cap_decodes_and_one_block_more_is_refused() {
    let sender = IdentityKeypair::generate();
    let recipient = IdentityKeypair::generate();
    let biggest_padded = (MAX_EXCHANGE_FILE_BYTES - HEADER_LEN - 16) / PAD_BLOCK * PAD_BLOCK;

    let mut plaintext = honest("At the cap", "small");
    plaintext.resize(biggest_padded - 1, 0xEE);
    let file = Forge::to(&recipient).seal(&sender, &pkcs7_pad(&plaintext));
    assert_eq!(file.len(), HEADER_LEN + biggest_padded + 16);
    let note = import_bounded(&recipient, &file)
        .expect("the largest valid file decodes")
        .note;
    assert_eq!(note.title, "At the cap");

    let mut over = honest("Over", "small");
    over.resize(biggest_padded + PAD_BLOCK - 1, 0xEE);
    let file = Forge::to(&recipient).seal(&sender, &pkcs7_pad(&over));
    assert!(file.len() > MAX_EXCHANGE_FILE_BYTES);
    let err = import_bounded(&recipient, &file).unwrap_err();
    assert!(err.contains("too large"), "got: {err}");
}

// ── Header fields, independently hostile ──────────────────────────────────────

/// Which header field a case attacks.
#[derive(Clone, Copy, Debug)]
enum Field {
    Magic,
    Version,
    Sender,
    Ephemeral,
    Recipient,
    MessageId,
    Timestamp,
    Nonce,
    Signature,
}

fn field_range(f: Field) -> std::ops::Range<usize> {
    match f {
        Field::Magic => 0..8,
        Field::Version => 8..9,
        Field::Sender => 9..41,
        Field::Ephemeral => 41..73,
        Field::Recipient => 73..105,
        Field::MessageId => 105..121,
        Field::Timestamp => 121..129,
        Field::Nonce => 129..153,
        Field::Signature => 153..217,
    }
}

fn any_field() -> impl Strategy<Value = Field> {
    prop_oneof![
        Just(Field::Magic),
        Just(Field::Version),
        Just(Field::Sender),
        Just(Field::Ephemeral),
        Just(Field::Recipient),
        Just(Field::MessageId),
        Just(Field::Timestamp),
        Just(Field::Nonce),
        Just(Field::Signature),
    ]
}

/// Fill patterns at the edges of every field's value space, plus random bytes.
fn hostile_fill() -> impl Strategy<Value = Vec<u8>> {
    prop_oneof![
        Just(vec![0x00u8; 64]),
        Just(vec![0xFFu8; 64]),
        Just({
            let mut v = vec![0u8; 64];
            v[0] = 1;
            v
        }),
        Just({
            let mut v = vec![0xFFu8; 64];
            v[7] = 0x7F; // i64::MAX when it lands on the timestamp
            v
        }),
        prop::collection::vec(any::<u8>(), 64..=64),
    ]
}

fn check_header_field(field: Field, fill: &[u8], resign_by: u8) {
    let sender = IdentityKeypair::generate();
    let attacker = IdentityKeypair::generate();
    let recipient = IdentityKeypair::generate();
    let base = Forge::to(&recipient).seal(&sender, &pkcs7_pad(&honest("Header", "x")));
    let mut bytes = base.clone();
    let range = field_range(field);
    let width = range.len();
    bytes[range.clone()].copy_from_slice(&fill[..width]);
    if bytes == base {
        return; // the fill happened to equal the original
    }
    // 0: leave the signature as it is; 1: re-sign as the sender; 2: re-sign as
    // an attacker with an identity of their own.
    match resign_by % 3 {
        1 if !matches!(field, Field::Sender | Field::Signature) => resign(&mut bytes, &sender),
        2 if !matches!(field, Field::Signature) => resign(&mut bytes, &attacker),
        _ => {}
    }
    let result = import_bounded(&recipient, &bytes);

    // The one mutation that may legitimately decode: the sender re-signing a
    // timestamp that is still inside the window.
    let ts = i64::from_le_bytes(bytes[121..129].try_into().unwrap());
    let resigned_by_sender = bytes[9..41] == sender.ed25519_public && bytes != base;
    let in_window = now().saturating_sub(ts).unsigned_abs() <= REPLAY_WINDOW_SECS.unsigned_abs();
    let may_decode = matches!(field, Field::Timestamp) && resigned_by_sender && in_window;
    if !may_decode {
        assert!(
            result.is_err(),
            "{field:?} set to {:02x?} (re-signed: {}) decoded",
            &fill[..width],
            resign_by % 3
        );
    }
}

proptest! {
    #![proptest_config(seeded(512, 0x51_02))]

    #[test]
    fn every_header_field_independently_hostile(
        field in any_field(),
        fill in hostile_fill(),
        resign_by in any::<u8>(),
    ) {
        check_header_field(field, &fill, resign_by);
    }
}

proptest! {
    #![proptest_config(seeded(heavy_cases(50_000), 0x51_02))]

    #[test]
    #[ignore = "heavy tier: ~50k forged headers, minutes; run by hand with --ignored heavy_"]
    fn heavy_every_header_field_independently_hostile(
        field in any_field(),
        fill in hostile_fill(),
        resign_by in any::<u8>(),
    ) {
        check_header_field(field, &fill, resign_by);
    }
}

/// The small-order Curve25519 points (libsodium's blocklist) and their
/// high-bit and non-canonical twins, as the sender's ephemeral key behind a
/// signature that verifies. Each yields an all-zero shared secret, which
/// `derive_message_key` refuses.
#[test]
fn low_order_ephemeral_keys_are_refused_behind_a_valid_signature() {
    let mut points: Vec<[u8; 32]> = vec![
        [0u8; 32],
        {
            let mut p = [0u8; 32];
            p[0] = 1;
            p
        },
        [
            0xe0, 0xeb, 0x7a, 0x7c, 0x3b, 0x41, 0xb8, 0xae, 0x16, 0x56, 0xe3, 0xfa, 0xf1, 0x9f,
            0xc4, 0x6a, 0xda, 0x09, 0x8d, 0xeb, 0x9c, 0x32, 0xb1, 0xfd, 0x86, 0x62, 0x05, 0x16,
            0x5f, 0x49, 0xb8, 0x00,
        ],
        [
            0x5f, 0x9c, 0x95, 0xbc, 0xa3, 0x50, 0x8c, 0x24, 0xb1, 0xd0, 0xb1, 0x55, 0x9c, 0x83,
            0xef, 0x5b, 0x04, 0x44, 0x5c, 0xc4, 0x58, 0x1c, 0x8e, 0x86, 0xd8, 0x22, 0x4e, 0xdd,
            0xd0, 0x9f, 0x11, 0x57,
        ],
    ];
    for low in [0xec_u8, 0xed, 0xee] {
        // p - 1, p and p + 1.
        let mut p = [0xFFu8; 32];
        p[0] = low;
        p[31] = 0x7F;
        points.push(p);
    }
    let with_high_bit: Vec<[u8; 32]> = points
        .iter()
        .map(|p| {
            let mut q = *p;
            q[31] |= 0x80;
            q
        })
        .collect();
    points.extend(with_high_bit);

    let sender = IdentityKeypair::generate();
    let recipient = IdentityKeypair::generate();
    let base = Forge::to(&recipient).seal(&sender, &pkcs7_pad(&honest("Low", "x")));
    for point in points {
        let mut bytes = base.clone();
        bytes[41..73].copy_from_slice(&point);
        resign(&mut bytes, &sender);
        let err = import_bounded(&recipient, &bytes).unwrap_err();
        assert!(
            err.contains("degenerate"),
            "ephemeral {point:02x?} was not refused as degenerate: {err}"
        );
    }
}

// ── Timestamps, with signatures that verify ───────────────────────────────────

/// The existing `extreme_timestamp_is_rejected_without_panicking` edits the
/// timestamp without re-signing, so nothing proves the window check — rather
/// than the signature check behind it — is what refuses those files. These
/// are the same values and the window's edges, each **re-signed**.
#[test]
fn timestamps_across_the_i64_range_with_a_valid_signature() {
    let sender = IdentityKeypair::generate();
    let recipient = IdentityKeypair::generate();
    let plaintext = pkcs7_pad(&honest("Stamp", "x"));

    let n = now();
    for ts in [
        i64::MIN,
        i64::MIN + 1,
        i64::MAX,
        i64::MAX - 1,
        0,
        -1,
        n.wrapping_sub(i64::MIN),
        n.saturating_add(REPLAY_WINDOW_SECS * 2),
        n.saturating_sub(REPLAY_WINDOW_SECS * 2),
    ] {
        let mut forge = Forge::to(&recipient);
        forge.timestamp = ts;
        let err = import_bounded(&recipient, &forge.seal(&sender, &plaintext)).unwrap_err();
        assert!(err.contains("replay window"), "ts {ts}: {err}");
    }
}

/// Both edges of the window, exactly and one second either side, re-signed.
/// The clock moves while the test runs, so a sample is retried when the second
/// rolled over between building the file and importing it.
#[test]
fn both_edges_of_the_replay_window_with_a_valid_signature() {
    let sender = IdentityKeypair::generate();
    let recipient = IdentityKeypair::generate();
    let plaintext = pkcs7_pad(&honest("Edge", "x"));
    let w = REPLAY_WINDOW_SECS;

    for (offset, accepted) in [(-w, true), (w, true), (-w - 1, false), (w + 1, false)] {
        let mut settled = None;
        for _ in 0..5 {
            let before = now();
            let mut forge = Forge::to(&recipient);
            forge.timestamp = before + offset;
            let result = import_bounded(&recipient, &forge.seal(&sender, &plaintext));
            if now() == before {
                settled = Some(result);
                break;
            }
        }
        let result = settled.expect("the clock never held still for one second");
        assert_eq!(
            result.is_ok(),
            accepted,
            "timestamp now{offset:+}: {result:?}"
        );
    }
}

// ── Truncated and empty input ─────────────────────────────────────────────────

/// Every prefix of a valid file, from empty to whole.
#[test]
fn every_prefix_of_a_valid_file() {
    let sender = IdentityKeypair::generate();
    let recipient = IdentityKeypair::generate();
    let file = Forge::to(&recipient).seal(&sender, &pkcs7_pad(&honest("Prefix", "x")));
    for len in 0..=file.len() {
        let prefix = &file[..len];
        let result = import_bounded(&recipient, prefix);
        assert_eq!(result.is_ok(), len == file.len(), "prefix of {len} bytes");
        assert_eq!(
            message_id_of(prefix).is_some(),
            len >= 121,
            "message_id_of at {len}"
        );
        assert_eq!(is_agasec_file(prefix), len >= 8, "is_agasec_file at {len}");
    }
}

fn check_raw_bytes(bytes: &[u8]) {
    let recipient = IdentityKeypair::generate();
    let _ = import_bounded(&recipient, bytes);
    assert_eq!(message_id_of(bytes).is_some(), bytes.len() >= 121);
    if let Some(id) = message_id_of(bytes) {
        assert_eq!(&id[..], &bytes[105..121]);
    }
    let magic = bytes.get(0..8);
    assert_eq!(
        is_agasec_file(bytes),
        magic == Some(&MAGIC[..]) || magic == Some(&b"ZELDASEC"[..])
    );
}

proptest! {
    #![proptest_config(seeded(4_096, 0x51_03))]

    #[test]
    fn raw_bytes_never_panic_the_exchange_entry_points(
        bytes in prop_oneof![
            prop::collection::vec(any::<u8>(), 0..300),
            prop::collection::vec(any::<u8>(), 0..300).prop_map(|mut v| {
                v.splice(0..v.len().min(8), MAGIC.iter().copied());
                v
            }),
        ]
    ) {
        check_raw_bytes(&bytes);
    }
}

proptest! {
    #![proptest_config(seeded(heavy_cases(500_000), 0x51_03))]

    #[test]
    #[ignore = "heavy tier: ~500k inputs, a minute or two; run by hand with --ignored heavy_"]
    fn heavy_raw_bytes_never_panic_the_exchange_entry_points(
        bytes in prop_oneof![
            prop::collection::vec(any::<u8>(), 0..300),
            prop::collection::vec(any::<u8>(), 0..300).prop_map(|mut v| {
                v.splice(0..v.len().min(8), MAGIC.iter().copied());
                v
            }),
        ]
    ) {
        check_raw_bytes(&bytes);
    }
}

// ── PKCS#7 ────────────────────────────────────────────────────────────────────

/// Every pad-byte value against every block count from one to four, with the
/// tail consistent, and then with each tail byte in turn made inconsistent.
/// PKCS#7 as implemented here is a bijection, so a successful unpad must
/// re-pad to exactly the input.
#[test]
fn pkcs7_unpad_every_pad_byte_against_every_block_count() {
    for blocks in 1..=4usize {
        let len = blocks * PAD_BLOCK;
        for last in 0..=255u8 {
            let pad_len = if last == 0 { PAD_BLOCK } else { last as usize };
            let mut data: Vec<u8> = (0..len)
                .map(|i| u8::try_from(i % 251).unwrap() ^ 0x5A)
                .collect();
            for b in &mut data[len - pad_len..] {
                *b = last;
            }
            let body = pkcs7_unpad(&data).unwrap_or_else(|e| {
                panic!("{blocks} block(s), pad byte {last}: consistent tail refused: {e}")
            });
            assert_eq!(body.len(), len - pad_len);
            assert_eq!(pkcs7_pad(&body), data, "{blocks} block(s), pad byte {last}");

            for i in len - pad_len..len - 1 {
                let mut broken = data.clone();
                broken[i] ^= 0x01;
                assert!(
                    pkcs7_unpad(&broken).is_err(),
                    "{blocks} block(s), pad byte {last}: tail byte {i} altered and accepted"
                );
            }
        }
    }
}

#[test]
fn pkcs7_unpad_refuses_every_misaligned_length() {
    for len in 0..=(4 * PAD_BLOCK + 1) {
        if len != 0 && len % PAD_BLOCK == 0 {
            continue;
        }
        assert!(pkcs7_unpad(&vec![0u8; len]).is_err(), "length {len}");
        assert!(pkcs7_unpad(&vec![1u8; len]).is_err(), "length {len}");
    }
}

proptest! {
    #![proptest_config(seeded(1_024, 0x51_04))]

    #[test]
    fn pkcs7_round_trips_any_length(data in prop::collection::vec(any::<u8>(), 0..2_048)) {
        let padded = pkcs7_pad(&data);
        prop_assert_eq!(padded.len() % PAD_BLOCK, 0);
        prop_assert!(padded.len() > data.len() && padded.len() - data.len() <= PAD_BLOCK);
        prop_assert_eq!(pkcs7_unpad(&padded).unwrap(), data);
    }

    #[test]
    fn pkcs7_unpad_is_canonical_on_arbitrary_blocks(
        blocks in 1usize..=3,
        seed in prop::collection::vec(any::<u8>(), 3 * PAD_BLOCK..=3 * PAD_BLOCK),
    ) {
        let data = &seed[..blocks * PAD_BLOCK];
        if let Ok(body) = pkcs7_unpad(data) {
            prop_assert_eq!(pkcs7_pad(&body), data.to_vec());
        }
    }
}

// ── The replay log ────────────────────────────────────────────────────────────

fn accept(vault: &mut VaultPayload, id: &[u8; 16], at: i64) -> bool {
    crate::ui::identity_dialog::accept_message_id(vault, id, at)
}

proptest! {
    #![proptest_config(seeded(2_048, 0x51_05))]

    /// Recording and accepting are total over the whole `i64` range of both
    /// clocks — the recipient's and whatever was recorded under a clock that has
    /// since moved — and no clock value makes the log forget anything.
    ///
    /// The window parameter this property used to draw went with the pruning it
    /// fed: nothing takes a window any more. What it still covers is totality
    /// (no timestamp, recorded or current, can panic the log) and, now, that
    /// every recorded id is still refused afterwards.
    #[test]
    fn replay_log_arithmetic_is_total(
        recorded in prop::collection::vec(any::<i64>(), 0..16),
        now_at in any::<i64>(),
    ) {
        let mut vault = VaultPayload::new(0);
        for (i, at) in recorded.iter().enumerate() {
            vault.record_imported_message_id([u8::try_from(i).unwrap(); 16], *at);
        }
        let _ = accept(&mut vault, &[0xFFu8; 16], now_at);
        prop_assert!(vault.imported_message_ids.len() <= recorded.len());
        for i in 0..recorded.len() {
            prop_assert!(!accept(&mut vault, &[u8::try_from(i).unwrap(); 16], now_at));
        }
    }
}

/// A clock that moves **backwards** never forgets an import.
///
/// It held before for a narrower reason — an entry recorded in what is now the
/// future was not old enough to prune. It holds now because no clock movement,
/// in any direction, forgets anything: the log is bounded by count and never
/// reads a clock. The assertions are unchanged.
#[test]
fn a_clock_moving_backwards_never_forgets_an_import() {
    let t = 1_800_000_000i64;
    for back in [1, 60, REPLAY_WINDOW_SECS, 10 * REPLAY_WINDOW_SECS, t] {
        let mut vault = VaultPayload::new(0);
        vault.record_imported_message_id([7; 16], t);
        assert!(!accept(&mut vault, &[7; 16], t - back), "back {back}s");
        assert_eq!(vault.imported_message_ids.len(), 1);
    }
}

/// F-09 (LOCAL) — **fixed**. A clock that jumped **forward** past the window
/// and came back forgot the import: the jump pruned the entry, and on return the
/// file's own timestamp was inside the window again, so `secure_import` took it
/// and the log no longer refused it.
///
/// What it guarantees now: the log never reads a clock, so a forward jump
/// prunes nothing and, when the clock comes back, message 7 is still refused.
/// Fixture unchanged. Two assertions changed with the rule: the middle one
/// (the jump used to empty the log; it now leaves it as it was) and the final
/// one, inverted.
#[test]
fn finding_f09_a_clock_jump_past_the_window_forgets_an_import() {
    let t = 1_800_000_000i64;
    let mut vault = VaultPayload::new(0);
    assert!(accept(&mut vault, &[7; 16], t));
    vault.record_imported_message_id([7; 16], t);

    // The clock jumps a window and a second ahead; an import happens.
    assert!(accept(&mut vault, &[8; 16], t + REPLAY_WINDOW_SECS + 1));
    assert_eq!(
        vault.imported_message_ids.len(),
        1,
        "F-09: the forward jump pruned the entry"
    );

    // The clock comes back. The first message is still refused.
    assert!(
        !accept(&mut vault, &[7; 16], t + 60),
        "F-09: the import of message 7 was forgotten after a forward clock jump"
    );
}

/// F-05 (FILE) — **fixed**. A file whose signed timestamp is in the
/// **future** — inside the ±7-day window, so `secure_import` accepts it —
/// stayed importable after the log entry recorded at import time had been
/// pruned. The log was keyed by the recipient's import time, the window by the
/// file's timestamp, and the two only coincide for a file sent "now".
///
/// Reproduced with the real decoder and the real replay rule, in the order
/// `identity_dialog::cmd_import_agasec_note` applies them. The first import is
/// placed `W + 1` seconds in the past, which is what "imported a week ago" means
/// to the log; the file's timestamp is chosen so it was inside the window then
/// and is still inside it now.
///
/// What it guarantees now: the decoder still takes the file — the window is
/// unchanged — but the log still holds its entry, so the second offer is
/// refused. Fixture unchanged; the final assertion is inverted.
#[test]
fn finding_f05_a_future_dated_file_outlives_its_replay_record() {
    let sender = IdentityKeypair::generate();
    let recipient = IdentityKeypair::generate();
    let w = REPLAY_WINDOW_SECS;

    let second_import = now();
    let first_import = second_import - w - 1;
    let mut forge = Forge::to(&recipient);
    forge.timestamp = second_import - 60; // a minute old now…
    assert!(
        forge.timestamp - first_import <= w,
        "…and a week minus a minute in the future at the first import, inside the window then"
    );
    let file = forge.seal(&sender, &pkcs7_pad(&honest("Twice", "x")));
    let mid = message_id_of(&file).unwrap();

    let mut vault = VaultPayload::new(0);
    // First import, a week and a second ago.
    assert!(accept(&mut vault, &mid, first_import));
    vault.record_imported_message_id(mid, first_import);

    // Second import, now: the decoder takes the same file again…
    assert!(secure_import(&recipient, &[], &file).is_ok());
    // …and the replay rule refuses it.
    assert!(
        !accept(&mut vault, &mid, second_import),
        "F-05: the same .agasec file was accepted for import a second time"
    );
}

/// A future-dated file, imported once, is refused on every later offer — at
/// every point up to, and past, the moment its own signed timestamp leaves the
/// window. The file is dated a week minus a minute ahead, the furthest the
/// window lets in, so it stays decodable for up to two weeks after the import:
/// the longest a log entry ever has to outlive its recording.
///
/// The decoder reads the real clock and cannot be moved in a test, so what is
/// swept is the replay rule's clock; that it no longer reads one is the point.
#[test]
fn a_future_dated_file_is_refused_until_and_after_it_leaves_the_window() {
    let sender = IdentityKeypair::generate();
    let recipient = IdentityKeypair::generate();
    let w = REPLAY_WINDOW_SECS;
    let imported_at = now();

    let mut forge = Forge::to(&recipient);
    forge.timestamp = imported_at + w - 60;
    let file = forge.seal(&sender, &pkcs7_pad(&honest("Ahead", "x")));
    assert!(
        secure_import(&recipient, &[], &file).is_ok(),
        "inside the window now"
    );
    let mid = message_id_of(&file).unwrap();

    let mut vault = VaultPayload::new(0);
    assert!(accept(&mut vault, &mid, imported_at));
    vault.record_imported_message_id(mid, imported_at);

    let leaves = forge.timestamp + w; // the instant its own timestamp leaves the window
    for later in [
        imported_at + 1,
        imported_at + w,
        imported_at + w + 1,
        leaves - 1,
        leaves,
        leaves + 1,
        leaves + 10 * w,
    ] {
        assert!(
            !accept(&mut vault, &mid, later),
            "offered again at +{}s, the file was accepted",
            later - imported_at
        );
    }
}

/// A clock moved forward past the window and back again forgets nothing, and
/// neither does one moved backwards by a year.
#[test]
fn clock_movements_forget_nothing() {
    let t = 1_800_000_000i64;
    let year = 365 * 24 * 3600;
    let mut vault = VaultPayload::new(0);
    vault.record_imported_message_id([1; 16], t);
    vault.record_imported_message_id([2; 16], t + 5);

    for at in [
        t + REPLAY_WINDOW_SECS + 1,
        t + 10 * REPLAY_WINDOW_SECS,
        t,
        t - year,
        t + year,
        i64::MIN,
        i64::MAX,
    ] {
        // An import happening at that clock, of a different message.
        assert!(accept(&mut vault, &[9; 16], at));
        assert!(!accept(&mut vault, &[1; 16], at), "at {at}");
        assert!(!accept(&mut vault, &[2; 16], at), "at {at}");
        assert_eq!(vault.imported_message_ids.len(), 2, "at {at}");
    }
}

/// The log grows by exactly one entry per recorded import, and never past
/// `MAX_IMPORTED_MESSAGE_IDS` however many imports are recorded.
///
/// Restated. The growth half is unchanged and exactly as before: one entry per
/// recorded import, no faster. The half that changed is the bound. It used to
/// be "imports in the last seven days" — a prune a window later emptied the
/// log, and a clock moving backwards suspended pruning — which is the rule F-05
/// and F-09 came from. It is now a count, reached and held without any clock:
/// recordings a window apart do not empty it.
#[test]
fn the_replay_log_grows_one_entry_per_import_and_no_faster() {
    use crate::notes::model::MAX_IMPORTED_MESSAGE_IDS;
    let t = 1_800_000_000i64;
    let mut vault = VaultPayload::new(0);
    for i in 0..10_000u32 {
        let mut id = [0u8; 16];
        id[..4].copy_from_slice(&i.to_le_bytes());
        // Half recorded "now", half a window and more later: time plays no part.
        let at = if i % 2 == 0 {
            t
        } else {
            t + REPLAY_WINDOW_SECS + 1
        };
        vault.record_imported_message_id(id, at);
        assert_eq!(
            vault.imported_message_ids.len(),
            (i as usize + 1).min(MAX_IMPORTED_MESSAGE_IDS),
            "after {} recordings",
            i + 1
        );
    }
    assert_eq!(vault.imported_message_ids.len(), MAX_IMPORTED_MESSAGE_IDS);
}
