//! Ed25519 identity keypair helpers: sign, verify, encode, fingerprint.

use ed25519_dalek::{Signer, VerifyingKey};
use sha2::{Digest, Sha256};
use zeroize::{Zeroize, ZeroizeOnDrop};

/// Ed25519 signing key bytes (secret, zeroized on drop).
#[derive(Zeroize, ZeroizeOnDrop)]
pub struct IdentitySigningKey {
    secret_bytes: [u8; 32],
}

// The exchange path uses `from_bytes` and `sign`; `as_bytes` and `public_key`
// are reached only from this module's tests. The impl is kept whole rather
// than trimmed to today's callers: it is the Ed25519 half of the identity
// API, its X25519 counterpart in `ecdh` carries the same four operations,
// and a key type that cannot show its own public half is a trap for the next
// caller. Allowed here rather than per-method so the set stays symmetric.
#[allow(dead_code)]
impl IdentitySigningKey {
    pub fn from_bytes(bytes: [u8; 32]) -> Self {
        Self {
            secret_bytes: bytes,
        }
    }

    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.secret_bytes
    }

    pub fn public_key(&self) -> [u8; 32] {
        let sk = ed25519_dalek::SigningKey::from_bytes(&self.secret_bytes);
        sk.verifying_key().to_bytes()
    }

    pub fn sign(&self, message: &[u8]) -> [u8; 64] {
        let sk = ed25519_dalek::SigningKey::from_bytes(&self.secret_bytes);
        sk.sign(message).to_bytes()
    }
}

/// Verifies an Ed25519 `signature` over `message` using `public_key`.
///
/// SECURITY: `verify_strict`, not `verify`. The lenient check accepts a
/// signature under a small-order ("weak") public key — the identity point among
/// them — and for such a key a valid-looking signature over *any* message can be
/// written down without a secret key at all. `secure_import` trusts this check
/// to say that the holder of `public_key` sent the file, and names the sender
/// from the contact list by that key, so a key nobody holds a secret for must
/// not verify. `verify_strict` also refuses non-canonical `R` encodings.
///
/// No honest signature is lost: every signature `ed25519-dalek` produces, from
/// every key it generates, passes the strict check.
///
/// # Errors
/// Returns an error if the key is malformed or the signature is invalid.
pub fn verify_signature(
    public_key: &[u8; 32],
    message: &[u8],
    signature: &[u8; 64],
) -> Result<(), String> {
    let vk =
        VerifyingKey::from_bytes(public_key).map_err(|e| format!("invalid public key: {e}"))?;
    let sig = ed25519_dalek::Signature::from_bytes(signature);
    vk.verify_strict(message, &sig)
        .map_err(|_| "signature verification failed".to_string())
}

/// Longest string [`format_public_key`] can produce, in characters.
///
/// The encoding is `"agamem1"` (7 characters) followed by base58 of the two
/// 32-byte keys concatenated — 64 bytes. A 64-byte number needs at most
/// `floor(64 × log₅₈(256)) + 1 = 88` base58 digits, and leading zero bytes each
/// encode to a single `'1'`, so 88 is the ceiling rather than a typical length.
/// 7 + 88 = 95.
///
/// Note this is *not* bech32 and *not* a lone Ed25519 key: it carries the
/// X25519 key too, because a contact needs both to be sent to.
///
/// `the_longest_key_is_exactly_the_advertised_maximum` derives this from the
/// encoder rather than trusting the arithmetic.
pub const MAX_PUBLIC_KEY_LEN: usize = 95;

/// Encodes ed25519 and x25519 public keys into a single agamem1-format string.
#[must_use]
pub fn format_public_key(ed25519_pub: &[u8; 32], x25519_pub: &[u8; 32]) -> String {
    let mut combined = [0u8; 64];
    combined[0..32].copy_from_slice(ed25519_pub);
    combined[32..64].copy_from_slice(x25519_pub);
    format!("agamem1{}", bs58::encode(combined).into_string())
}

/// Parses an agamem1-format key string into `(ed25519_pub, x25519_pub)`.
///
/// # Errors
/// Returns an error if the prefix is not "agamem1", base58 is invalid, or length is not 64 bytes.
pub fn parse_public_key(s: &str) -> Result<([u8; 32], [u8; 32]), String> {
    let stripped = s
        .strip_prefix("agamem1")
        .ok_or_else(|| "Key must start with 'agamem1'".to_string())?;
    let bytes = bs58::decode(stripped)
        .into_vec()
        .map_err(|e| format!("invalid base58: {e}"))?;
    if bytes.len() != 64 {
        return Err(format!("expected 64 bytes, got {}", bytes.len()));
    }
    let mut ed25519_pub = [0u8; 32];
    let mut x25519_pub = [0u8; 32];
    ed25519_pub.copy_from_slice(&bytes[0..32]);
    x25519_pub.copy_from_slice(&bytes[32..64]);
    Ok((ed25519_pub, x25519_pub))
}

/// How many bytes of the hash a [`fingerprint`] shows.
///
/// SECURITY (`SEC-06`): a forger may choose the Ed25519 half freely when only
/// the other half has to be theirs, so a try costs one hash and no key: 8 bytes
/// were about fifty years of one graphics card of 2026, weeks on a thousand
/// rented ones. Two bytes more are 65 536 times that.
const FINGERPRINT_BYTES: usize = 10;

/// What two people compare, by voice or in person, before one trusts the key
/// they were sent: the first [`FINGERPRINT_BYTES`] of SHA-256 over the 64 bytes
/// [`format_public_key`] encodes, as uppercase hex grouped in 4s.
///
/// SECURITY (`SEC-06`): over **both** halves. It covered the Ed25519 half alone,
/// and nothing else tied the X25519 half to it: whoever carried the key text
/// could put an X25519 key of their own in it, the fingerprint still matched,
/// and every note sent to that contact was theirs to read.
///
/// Example: `"A1B2 C3D4 E5F6 0789 1A2B"` — five groups of four, 24 characters.
#[must_use]
pub fn fingerprint(ed25519_pub: &[u8; 32], x25519_pub: &[u8; 32]) -> String {
    let hash = Sha256::new()
        .chain_update(ed25519_pub)
        .chain_update(x25519_pub)
        .finalize();
    let hex = hex::encode_upper(&hash[..FINGERPRINT_BYTES]);
    hex.as_bytes()
        .chunks(4)
        .map(|c| std::str::from_utf8(c).unwrap_or("????"))
        .collect::<Vec<_>>()
        .join(" ")
}

// ── Ed25519 Known-Answer Test (KAT) ──────────────────────────────────────────
//
// `M-05`. Ed25519 is one of the six primitives a vault depends on and was one
// of the four the startup gate did not cover. A sign-then-verify round trip
// proves only that this build verifies what this build signed: a changed
// construction would keep that green while making every `.agasec` file this
// build writes unverifiable by anyone else, and every file anyone else writes
// unverifiable here — and `secure_import` names a sender from the contact list
// on the strength of that verification, so a build whose Ed25519 drifted would
// be attributing files to the wrong person, not merely failing.
//
// The vectors are RFC 8032 §7.1's own. Two of them, and the pair matters for
// one specific reason: TEST 1 signs the **empty** message, which is the only
// case where no message bytes at all enter the hash, and TEST 2 signs a single
// byte. A construction that mishandled a zero-length message — and the empty
// message is a real input here, since nothing forbids an empty note — would
// pass TEST 2 and fail TEST 1.
//
// Each vector is checked in both directions: the public key is derived from the
// private key, the signature is reproduced, and the published signature is
// verified through `verify_signature` — the same `verify_strict` call the
// import path uses, not a lenient check.
//
// These bytes MUST NOT be regenerated to make a failing test pass. See the
// matching note in `crypto::kdf`.

/// RFC 8032 §7.1, TEST 1 — the private key.
const KAT_1_SECRET: [u8; 32] = [
    0x9D, 0x61, 0xB1, 0x9D, 0xEF, 0xFD, 0x5A, 0x60, 0xBA, 0x84, 0x4A, 0xF4, 0x92, 0xEC, 0x2C, 0xC4,
    0x44, 0x49, 0xC5, 0x69, 0x7B, 0x32, 0x69, 0x19, 0x70, 0x3B, 0xAC, 0x03, 0x1C, 0xAE, 0x7F, 0x60,
];

/// RFC 8032 §7.1, TEST 1 — the public key.
const KAT_1_PUBLIC: [u8; 32] = [
    0xD7, 0x5A, 0x98, 0x01, 0x82, 0xB1, 0x0A, 0xB7, 0xD5, 0x4B, 0xFE, 0xD3, 0xC9, 0x64, 0x07, 0x3A,
    0x0E, 0xE1, 0x72, 0xF3, 0xDA, 0xA6, 0x23, 0x25, 0xAF, 0x02, 0x1A, 0x68, 0xF7, 0x07, 0x51, 0x1A,
];

/// RFC 8032 §7.1, TEST 1 — the message, which is empty.
const KAT_1_MESSAGE: &[u8] = b"";

/// RFC 8032 §7.1, TEST 1 — the signature.
const KAT_1_SIGNATURE: [u8; 64] = [
    0xE5, 0x56, 0x43, 0x00, 0xC3, 0x60, 0xAC, 0x72, 0x90, 0x86, 0xE2, 0xCC, 0x80, 0x6E, 0x82, 0x8A,
    0x84, 0x87, 0x7F, 0x1E, 0xB8, 0xE5, 0xD9, 0x74, 0xD8, 0x73, 0xE0, 0x65, 0x22, 0x49, 0x01, 0x55,
    0x5F, 0xB8, 0x82, 0x15, 0x90, 0xA3, 0x3B, 0xAC, 0xC6, 0x1E, 0x39, 0x70, 0x1C, 0xF9, 0xB4, 0x6B,
    0xD2, 0x5B, 0xF5, 0xF0, 0x59, 0x5B, 0xBE, 0x24, 0x65, 0x51, 0x41, 0x43, 0x8E, 0x7A, 0x10, 0x0B,
];

/// RFC 8032 §7.1, TEST 2 — the private key.
const KAT_2_SECRET: [u8; 32] = [
    0x4C, 0xCD, 0x08, 0x9B, 0x28, 0xFF, 0x96, 0xDA, 0x9D, 0xB6, 0xC3, 0x46, 0xEC, 0x11, 0x4E, 0x0F,
    0x5B, 0x8A, 0x31, 0x9F, 0x35, 0xAB, 0xA6, 0x24, 0xDA, 0x8C, 0xF6, 0xED, 0x4F, 0xB8, 0xA6, 0xFB,
];

/// RFC 8032 §7.1, TEST 2 — the public key.
const KAT_2_PUBLIC: [u8; 32] = [
    0x3D, 0x40, 0x17, 0xC3, 0xE8, 0x43, 0x89, 0x5A, 0x92, 0xB7, 0x0A, 0xA7, 0x4D, 0x1B, 0x7E, 0xBC,
    0x9C, 0x98, 0x2C, 0xCF, 0x2E, 0xC4, 0x96, 0x8C, 0xC0, 0xCD, 0x55, 0xF1, 0x2A, 0xF4, 0x66, 0x0C,
];

/// RFC 8032 §7.1, TEST 2 — the message, one byte.
const KAT_2_MESSAGE: &[u8] = &[0x72];

/// RFC 8032 §7.1, TEST 2 — the signature.
const KAT_2_SIGNATURE: [u8; 64] = [
    0x92, 0xA0, 0x09, 0xA9, 0xF0, 0xD4, 0xCA, 0xB8, 0x72, 0x0E, 0x82, 0x0B, 0x5F, 0x64, 0x25, 0x40,
    0xA2, 0xB2, 0x7B, 0x54, 0x16, 0x50, 0x3F, 0x8F, 0xB3, 0x76, 0x22, 0x23, 0xEB, 0xDB, 0x69, 0xDA,
    0x08, 0x5A, 0xC1, 0xE4, 0x3E, 0x15, 0x99, 0x6E, 0x45, 0x8F, 0x36, 0x13, 0xD0, 0xF1, 0x1D, 0x8C,
    0x38, 0x7B, 0x2E, 0xAE, 0xB4, 0x30, 0x2A, 0xEE, 0xB0, 0x0D, 0x29, 0x16, 0x12, 0xBB, 0x0C, 0x00,
];

/// Runs the Ed25519 Known-Answer Tests and reports whether all of them matched.
///
/// Called from `main` — and from `agamemlock-decrypt`'s `main` — before any
/// application state exists, so like the other self-tests it has no side
/// effects, touches no file and never panics.
///
/// Six checks: for each vector, the public key derived from the private key,
/// the signature reproduced byte for byte, and the published signature accepted
/// by [`verify_signature`].
#[must_use]
pub fn selftest() -> bool {
    [
        (
            &KAT_1_SECRET,
            &KAT_1_PUBLIC,
            KAT_1_MESSAGE,
            &KAT_1_SIGNATURE,
        ),
        (
            &KAT_2_SECRET,
            &KAT_2_PUBLIC,
            KAT_2_MESSAGE,
            &KAT_2_SIGNATURE,
        ),
    ]
    .into_iter()
    .all(|(secret, public, message, signature)| {
        let key = IdentitySigningKey::from_bytes(*secret);
        key.public_key() == *public
            && key.sign(message) == *signature
            && verify_signature(public, message, signature).is_ok()
    })
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    /// RFC 8032's Ed25519 vectors reproduce, byte for byte.
    ///
    /// `M-05`. The sign-then-verify tests in this module cannot see a changed
    /// construction, because both halves of the round trip are this build.
    /// This can.
    #[test]
    fn ed25519_matches_the_rfc_8032_vectors() {
        assert!(
            selftest(),
            "Ed25519 no longer reproduces RFC 8032's published vectors. Do NOT \
             update the expected bytes: they are the specification. A changed \
             output means this build cannot verify a `.agasec` file written by \
             any other implementation — and `secure_import` names the sender \
             from that verification."
        );
    }

    /// The pair of vectors covers the empty message, which is the case a
    /// single-vector suite would miss and which this product can really produce.
    #[test]
    fn the_ed25519_vectors_cover_the_empty_message() {
        assert!(KAT_1_MESSAGE.is_empty());
        assert_eq!(KAT_2_MESSAGE.len(), 1);
        assert_ne!(KAT_1_SIGNATURE, KAT_2_SIGNATURE);
        assert_ne!(KAT_1_PUBLIC, KAT_2_PUBLIC);
        // …and the strict check is the one the vectors go through, so this is
        // not quietly weaker than the import path.
        assert!(verify_signature(&KAT_1_PUBLIC, KAT_1_MESSAGE, &KAT_1_SIGNATURE).is_ok());
        // A signature from one vector must not verify under the other's key.
        assert!(verify_signature(&KAT_2_PUBLIC, KAT_1_MESSAGE, &KAT_1_SIGNATURE).is_err());
    }

    /// The advertised maximum is the encoder's actual worst case.
    ///
    /// All-`0xFF` keys are the largest 64-byte number, so they produce the
    /// longest base58 string the format can. Anything shorter is a key with
    /// leading zero bytes, which base58 encodes one character each.
    #[test]
    fn the_longest_key_is_exactly_the_advertised_maximum() {
        let longest = format_public_key(&[0xFF; 32], &[0xFF; 32]);
        assert_eq!(longest.chars().count(), MAX_PUBLIC_KEY_LEN);
        assert!(longest.starts_with("agamem1"));
        // …and it is a key the parser accepts, so the bound is reachable.
        assert!(parse_public_key(&longest).is_ok());
    }

    /// No key of any shape exceeds it — including the all-zero key, which is the
    /// other extreme of the encoding.
    #[test]
    fn no_key_exceeds_the_maximum() {
        for (ed, x) in [
            ([0x00u8; 32], [0x00u8; 32]),
            ([0x00u8; 32], [0xFFu8; 32]),
            ([0xFFu8; 32], [0x00u8; 32]),
            ([0xABu8; 32], [0xCDu8; 32]),
            ([0x01u8; 32], [0x80u8; 32]),
        ] {
            let key = format_public_key(&ed, &x);
            assert!(
                key.chars().count() <= MAX_PUBLIC_KEY_LEN,
                "{} characters for {ed:?}/{x:?}",
                key.chars().count()
            );
        }
    }

    /// Every character the encoder emits is ASCII, so a character cap and a byte
    /// cap are the same cap — which is what lets the input field truncate on
    /// bytes without splitting a codepoint.
    #[test]
    fn a_formatted_key_is_ascii() {
        assert!(format_public_key(&[0xFF; 32], &[0xFF; 32]).is_ascii());
        assert!(format_public_key(&[0x00; 32], &[0x00; 32]).is_ascii());
    }

    use ed25519_dalek::SigningKey;

    fn make_keypair() -> (IdentitySigningKey, [u8; 32]) {
        use rand::rngs::OsRng;
        let sk = SigningKey::generate(&mut OsRng);
        let pk = sk.verifying_key().to_bytes();
        (IdentitySigningKey::from_bytes(sk.to_bytes()), pk)
    }

    #[test]
    fn sign_and_verify_roundtrip() {
        let (sk, pk) = make_keypair();
        let msg = b"hello agamemlock";
        let sig = sk.sign(msg);
        assert!(verify_signature(&pk, msg, &sig).is_ok());
    }

    #[test]
    fn verify_rejects_tampered_message() {
        let (sk, pk) = make_keypair();
        let sig = sk.sign(b"original");
        assert!(verify_signature(&pk, b"tampered", &sig).is_err());
    }

    #[test]
    fn verify_rejects_a_forgery_under_a_weak_key() {
        use ed25519_dalek::Verifier;

        // The identity point as the public key, and R = identity, s = 0 as the
        // signature: [s]B - [k]A is the identity for every message, so the
        // lenient check accepts this over anything, with no secret key behind it.
        let mut weak_key = [0u8; 32];
        weak_key[0] = 1;
        let mut forged = [0u8; 64];
        forged[0] = 1;

        let vk = VerifyingKey::from_bytes(&weak_key).unwrap();
        let sig = ed25519_dalek::Signature::from_bytes(&forged);
        assert!(
            vk.verify(b"any message at all", &sig).is_ok(),
            "precondition: the lenient check accepts this forgery, or the test \
             is not exercising the weakness"
        );

        assert!(
            verify_signature(&weak_key, b"any message at all", &forged).is_err(),
            "a signature under a small-order key must not verify"
        );
    }

    #[test]
    fn format_parse_agamem1_roundtrip() {
        let ed_key = [0x42u8; 32];
        let x_key = [0x7Fu8; 32];
        let encoded = format_public_key(&ed_key, &x_key);
        assert!(encoded.starts_with("agamem1"));
        let (ed_decoded, x_decoded) = parse_public_key(&encoded).unwrap();
        assert_eq!(ed_decoded, ed_key);
        assert_eq!(x_decoded, x_key);
    }

    #[test]
    fn format_parse_roundtrip_with_real_identity() {
        use crate::notes::model::IdentityKeypair;
        let id = IdentityKeypair::generate();
        let encoded = format_public_key(&id.ed25519_public, &id.x25519_public);
        assert!(encoded.starts_with("agamem1"));
        let (ed, x) = parse_public_key(&encoded).unwrap();
        assert_eq!(ed, id.ed25519_public);
        assert_eq!(x, id.x25519_public);
    }

    #[test]
    fn parse_old_zelda1_format_returns_error() {
        let old_key = format!("zelda1{}", bs58::encode([0x42u8; 32]).into_string());
        assert!(parse_public_key(&old_key).is_err());
    }

    #[test]
    fn parse_wrong_length_returns_error() {
        // agamem1 + base58(32 bytes) — too short (only 32 bytes, not 64)
        let short = format!("agamem1{}", bs58::encode([0u8; 32]).into_string());
        assert!(parse_public_key(&short).is_err());
    }

    #[test]
    fn parse_rejects_missing_prefix() {
        let encoded = bs58::encode([0x42u8; 64]).into_string(); // no "agamem1" prefix
        assert!(parse_public_key(&encoded).is_err());
    }

    #[test]
    fn fingerprint_is_20_hex_chars_grouped() {
        let fp = fingerprint(&[0xABu8; 32], &[0xCDu8; 32]);
        // Should be 5 groups of 4 hex chars separated by spaces = 24 chars
        assert_eq!(fp.len(), 24, "fingerprint: {fp}");
        assert_eq!(fp.chars().filter(|&c| c == ' ').count(), 4);
    }

    #[test]
    fn fingerprint_is_uppercase_hex() {
        let fp = fingerprint(&[0x0Fu8; 32], &[0xF0u8; 32]);
        for c in fp.chars() {
            assert!(c.is_ascii_uppercase() || c.is_ascii_digit() || c == ' ');
        }
    }

    /// The value itself, so that two builds never show two fingerprints for one
    /// key: `printf '%064s' | tr ' ' B`, hashed by `sha256sum`, starts like this.
    #[test]
    fn the_fingerprint_is_the_hash_of_what_the_key_text_holds() {
        assert_eq!(
            fingerprint(&[b'B'; 32], &[b'B'; 32]),
            "C422 E707 0CB1 CB45 5B5D"
        );
        let (ed25519_pub, x25519_pub) = (KAT_1_PUBLIC, KAT_2_PUBLIC);
        let text = format_public_key(&ed25519_pub, &x25519_pub);
        let held = bs58::decode(&text["agamem1".len()..]).into_vec().unwrap();
        let hash = hex::encode_upper(Sha256::digest(held));
        let shown = fingerprint(&ed25519_pub, &x25519_pub).replace(' ', "");
        assert!(
            hash.starts_with(&shown),
            "{shown} is not the start of {hash}"
        );
    }

    /// `SEC-06`: a key with any byte of either half changed has another
    /// fingerprint. A key text whose second half somebody had swapped for their
    /// own used to show the owner's fingerprint, and passed every comparison.
    #[test]
    fn the_fingerprint_covers_both_halves_of_the_key() {
        let (ed25519_pub, x25519_pub) = (KAT_1_PUBLIC, KAT_2_PUBLIC);
        let right = fingerprint(&ed25519_pub, &x25519_pub);
        for at in 0..32 {
            let mut other = ed25519_pub;
            other[at] ^= 1;
            assert_ne!(fingerprint(&other, &x25519_pub), right, "Ed25519 byte {at}");
            let mut other = x25519_pub;
            other[at] ^= 1;
            assert_ne!(fingerprint(&ed25519_pub, &other), right, "X25519 byte {at}");
        }
        assert_ne!(
            fingerprint(&x25519_pub, &ed25519_pub),
            right,
            "halves swapped"
        );
    }

    /// `RUSTSEC-2026-0620`'s exemption still rests on what the build actually
    /// compiles.
    ///
    /// `curve25519-dalek 4.1.3` has an arithmetic bug in its AVX-512 backend,
    /// and that crate is directly under this module: `ed25519-dalek` signs with
    /// it. `.cargo/audit.toml` acknowledges the advisory on the strongest claim
    /// available — **the affected code is not compiled** — because every
    /// AVX-512 path in it is behind
    /// `cfg(all(curve25519_dalek_backend = "simd", nightly))`, and the crate's
    /// own `build.rs` emits the `nightly` cfg **only** when the compiler's
    /// release channel is nightly.
    ///
    /// So the whole exemption hangs on one line of `rust-toolchain.toml`, and
    /// this is what stops that line being changed quietly. A channel bump is
    /// already described there as "a deliberate, reviewed act" that invalidates
    /// the Known-Answer Tests; what that file does not say, and could not, is
    /// that it would also compile a known-buggy scalar multiplication into the
    /// code that signs identities. Now something does.
    ///
    /// # Why this reads the file rather than the compiler
    ///
    /// `cfg(nightly)` belongs to `curve25519-dalek`, not to this crate, so it
    /// cannot be read from here. The `rustup` channel the build will use is
    /// however declared in the repository, which is the input `build.rs`
    /// ultimately reads, and it is checkable without compiling anything.
    ///
    /// # The check is proved on synthetic input first
    ///
    /// **Because the real failure cannot be staged.** Editing the channel to
    /// `nightly` to watch this go red does not work: `rustup` then selects a
    /// nightly compiler and the build stops on the workspace MSRV
    /// (`rustc 1.94.0-nightly is not supported ... requires rustc 1.95`), so
    /// the test never runs and nothing is demonstrated. The probe below is
    /// what makes the assertion trustworthy instead — it exercises the parser
    /// and the nightly predicate on strings, including a CRLF spelling, before
    /// either is pointed at the file — line-ending handling asserted before
    /// the scan that depends on it.
    ///
    /// The second half asserts the register still **states** the condition. An
    /// exemption is worth exactly as much as its stated reason, so a reason
    /// deleted while the ID stays is the failure to catch — the same shape as
    /// `backup::secure_exchange`'s pin on the bincode entry.
    #[test]
    fn the_dalek_avx512_advisory_analysis_still_holds() {
        /// The channel `toml` declares, on either line ending.
        fn channel_of(toml: &str) -> Option<String> {
            toml.lines()
                .map(str::trim)
                .find_map(|line| line.strip_prefix("channel"))
                .and_then(|rest| rest.split_once('='))
                .map(|(_, value)| value.trim().trim_matches('"').to_owned())
        }

        // The probe, before the check that depends on it.
        for (declared, is_nightly) in [
            ("[toolchain]\nchannel = \"1.97.1\"\n", false),
            ("[toolchain]\nchannel = \"nightly\"\n", true),
            ("[toolchain]\nchannel = \"nightly-2026-01-01\"\n", true),
            ("[toolchain]\r\nchannel = \"beta\"\r\n", false),
            ("[toolchain]\r\nchannel = \"nightly\"\r\n", true),
        ] {
            let found = channel_of(declared)
                .unwrap_or_else(|| panic!("the probe {declared:?} declares a channel"));
            assert_eq!(
                found.contains("nightly"),
                is_nightly,
                "this check reads {found:?} out of {declared:?} and judges it \
                 wrongly, so it cannot be trusted against the real file"
            );
        }

        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));

        let toolchain = std::fs::read_to_string(root.join("rust-toolchain.toml"))
            .expect("rust-toolchain.toml must be readable at test time");
        let channel = channel_of(&toolchain).expect("rust-toolchain.toml must declare a channel");
        assert!(
            !channel.contains("nightly"),
            "rust-toolchain.toml now names the {channel:?} channel. On a nightly              channel `curve25519-dalek`'s build script emits `cfg(nightly)`,              which compiles the AVX-512 backend that RUSTSEC-2026-0620 is              against — into the scalar multiplication behind this module's              signatures. The exemption in .cargo/audit.toml rests on that code              being absent and no longer holds: either upgrade the dalek stack              past the advisory or do not ship from this channel."
        );

        let register = std::fs::read_to_string(root.join(".cargo/audit.toml"))
            .expect(".cargo/audit.toml must be readable at test time");
        assert!(
            // The **quoted** form, which is the ignore-list entry itself. A bare
            // `contains` matched the ID in the comment above it too, so it passed
            // with the entry deleted — found by deleting it.
            register.contains("\"RUSTSEC-2026-0620\""),
            "the curve25519-dalek advisory is no longer acknowledged in              .cargo/audit.toml — if it was closed by an upgrade, this test has              nothing left to guard and goes with it"
        );
        assert!(
            register.contains("nightly"),
            "the RUSTSEC-2026-0620 entry no longer states the condition its              exemption depends on. The reason is the whole value of an ignore:              the next reader inherits the conclusion, so a stated reason that              has been deleted is worse than no entry."
        );
    }
}
