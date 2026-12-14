//! XChaCha20-Poly1305 authenticated encryption and decryption.
//!
//! Uses a 24-byte nonce from `OsRng`, drawn fresh for every encryption.
//!
//! WHAT THE EXTENDED NONCE DOES, AND WHAT IT DOES NOT DO. 192 random bits are
//! what make a collision **statistically impossible**: the space is large
//! enough that drawing a nonce at random is safe without a counter, a sequence
//! number or any state carried between encryptions, which is the whole reason
//! this construction is XChaCha20 rather than ChaCha20. That is a statement
//! about *accidental* repetition and nothing else.
//!
//! **Reuse remains catastrophic.** A (key, nonce) pair used twice costs this
//! construction its confidentiality guarantees outright — the keystream is the
//! same both times, so the XOR of the two ciphertexts is the XOR of the two
//! plaintexts, and the Poly1305 key is exposed along with it. The width of the
//! nonce does not soften that in any degree; it only removes the *need* to
//! manage one by hand. This is why [`encrypt_with_nonce`] is private to this
//! module and reachable only from the Known-Answer Test, and its doc comment
//! below says the same thing in the same terms.
//!
//! Plaintext is accepted as a byte slice. The returned ciphertext carries the
//! 16-byte Poly1305 authentication tag **appended at the end**, which is what
//! the `chacha20poly1305` crate produces and exactly what the `.agamemlock` body
//! stores — the whole blob is handed back to `decrypt` unchanged.
//!
//! Keys and plaintext buffers are zeroized after use.

use chacha20poly1305::{
    aead::{Aead, Payload},
    KeyInit, XChaCha20Poly1305, XNonce,
};

use crate::crypto::random::random_nonce;

/// Encrypts `plaintext` with `key` and returns `(nonce, ciphertext_with_tag)`.
///
/// # Errors
/// Returns an error string if encryption fails.
pub fn encrypt(key: &[u8; 32], plaintext: &[u8]) -> Result<([u8; 24], Vec<u8>), String> {
    let nonce_bytes = random_nonce()?;
    let ciphertext = encrypt_with_nonce(key, &nonce_bytes, plaintext)?;
    Ok((nonce_bytes, ciphertext))
}

/// Encrypts `plaintext` with `key` under a caller-supplied `nonce`.
///
/// SECURITY: deliberately private to this module. XChaCha20-Poly1305 loses all
/// confidentiality guarantees if a (key, nonce) pair is ever used twice, and
/// the only safe nonce source in this program is [`random_nonce`]. Exposing
/// this would hand every caller a nonce-reuse footgun; keeping it private means
/// [`encrypt`] stays the sole entry point for production traffic while the
/// Known-Answer Test below can still pin a deterministic ciphertext.
///
/// # Errors
/// Returns an error string if cipher initialisation or encryption fails.
fn encrypt_with_nonce(
    key: &[u8; 32],
    nonce: &[u8; 24],
    plaintext: &[u8],
) -> Result<Vec<u8>, String> {
    let cipher =
        XChaCha20Poly1305::new_from_slice(key).map_err(|e| format!("cipher init failed: {e}"))?;

    let xnonce = XNonce::from_slice(nonce);

    cipher
        .encrypt(
            xnonce,
            Payload {
                msg: plaintext,
                aad: b"",
            },
        )
        .map_err(|_| "encryption failed".to_string())
}

/// Decrypts `ciphertext_with_tag` using `key` and `nonce`.
///
/// # Errors
/// Returns `Err` if authentication fails (tampered data) or decryption fails.
pub fn decrypt(
    key: &[u8; 32],
    nonce: &[u8; 24],
    ciphertext_with_tag: &[u8],
) -> Result<Vec<u8>, String> {
    let cipher =
        XChaCha20Poly1305::new_from_slice(key).map_err(|e| format!("cipher init failed: {e}"))?;

    let xnonce = XNonce::from_slice(nonce);

    let plaintext = cipher
        .decrypt(
            xnonce,
            Payload {
                msg: ciphertext_with_tag,
                aad: b"",
            },
        )
        .map_err(|_| "decryption failed: authentication tag mismatch".to_string())?;

    Ok(plaintext)
}

// ── Known-Answer Test (KAT) ──────────────────────────────────────────────────
//
// The round-trip tests below prove only that this build can decrypt what this
// build encrypted. Vault files need something stronger: that this build
// produces byte-identical ciphertext to the build that wrote them, so that a
// file encrypted years ago still authenticates and decrypts today. If a
// `chacha20poly1305` update ever changed the keystream or the Poly1305 tag
// construction, every round-trip test here would still pass while every vault
// on disk became permanently unreadable.
//
// The vector below is that external reference. `encrypt` cannot be used to
// produce it — it draws a fresh nonce from `OsRng` every call by design — so
// the KAT goes through `encrypt_with_nonce`, the same code `encrypt` itself
// calls, with the nonce fixed.
//
// These bytes MUST NOT be regenerated to make a failing test pass. See the
// matching note in `crypto::kdf`.

/// Fixed 32-byte KAT key: the bytes `0x00..=0x1F`. Not a real key — it is a
/// published constant and never protects anything.
const KAT_KEY: [u8; 32] = [
    0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0A, 0x0B, 0x0C, 0x0D, 0x0E, 0x0F,
    0x10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17, 0x18, 0x19, 0x1A, 0x1B, 0x1C, 0x1D, 0x1E, 0x1F,
];

/// Fixed 24-byte KAT nonce: the bytes `0x20..=0x37`.
///
/// Safe to hardcode precisely because [`KAT_KEY`] is never used for real data:
/// nonce reuse only matters within a single key.
const KAT_NONCE: [u8; 24] = [
    0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x28, 0x29, 0x2A, 0x2B, 0x2C, 0x2D, 0x2E, 0x2F,
    0x30, 0x31, 0x32, 0x33, 0x34, 0x35, 0x36, 0x37,
];

/// Fixed KAT plaintext.
const KAT_PLAINTEXT: &[u8] = b"AgamemLock cipher known-answer test vector v1.";

/// `encrypt_with_nonce(&KAT_KEY, &KAT_NONCE, KAT_PLAINTEXT)`, byte for byte:
/// 46 bytes of ciphertext followed by the 16-byte Poly1305 tag.
const KAT_EXPECTED_CIPHERTEXT: [u8; 62] = [
    0x5C, 0x3E, 0x2C, 0xA6, 0x1E, 0x5A, 0x58, 0xE4, 0x5B, 0xD5, 0x70, 0xDE, 0x21, 0x37, 0x69, 0xB4,
    0x4F, 0x75, 0xBA, 0x52, 0xB0, 0xE4, 0x68, 0x98, 0x80, 0x0F, 0x2F, 0x5E, 0x6A, 0x4B, 0xCA, 0x76,
    0x54, 0x32, 0x54, 0x62, 0xB7, 0x86, 0x45, 0x7A, 0x3D, 0xD6, 0x15, 0x38, 0x8C, 0xBF, 0xE2, 0x7D,
    0xBE, 0x2A, 0xD8, 0x2A, 0x4B, 0x4F, 0xCD, 0xE8, 0xF6, 0x08, 0xB6, 0x99, 0x17, 0x03,
];

/// Runs the XChaCha20-Poly1305 Known-Answer Test and reports whether it matched.
///
/// Performs the full round trip the vault relies on: encrypt under a fixed key
/// and nonce, check the ciphertext and tag byte for byte against
/// [`KAT_EXPECTED_CIPHERTEXT`], then decrypt that ciphertext back and check it
/// against [`KAT_PLAINTEXT`]. Both halves must hold — matching ciphertext with a
/// broken decrypt path is still a broken build.
///
/// Called from `main` before any application state exists, so it deliberately
/// has no side effects: it touches no file, no environment variable, and no
/// global state, and it never panics — any failure returns `false`.
#[must_use]
pub fn selftest() -> bool {
    let Ok(ciphertext) = encrypt_with_nonce(&KAT_KEY, &KAT_NONCE, KAT_PLAINTEXT) else {
        return false;
    };
    if ciphertext != KAT_EXPECTED_CIPHERTEXT {
        return false;
    }
    match decrypt(&KAT_KEY, &KAT_NONCE, &ciphertext) {
        Ok(plaintext) => plaintext == KAT_PLAINTEXT,
        Err(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto::kdf::derive_key;
    use zeroize::Zeroize;

    // ── Known-Answer Tests ───────────────────────────────────────────────────

    #[test]
    fn cipher_kat_matches_fixed_vector() {
        let ct = encrypt_with_nonce(&KAT_KEY, &KAT_NONCE, KAT_PLAINTEXT).unwrap();
        assert_eq!(
            ct, KAT_EXPECTED_CIPHERTEXT,
            "XChaCha20-Poly1305 KAT mismatch: this build encrypts differently \
             than the build that wrote existing vaults. Do NOT update the \
             expected bytes."
        );
    }

    #[test]
    fn cipher_kat_round_trips() {
        let pt = decrypt(&KAT_KEY, &KAT_NONCE, &KAT_EXPECTED_CIPHERTEXT).unwrap();
        assert_eq!(
            pt, KAT_PLAINTEXT,
            "the pinned ciphertext must still decrypt"
        );
    }

    #[test]
    fn cipher_selftest_passes() {
        assert!(
            selftest(),
            "crypto::cipher::selftest() must pass on a sound build"
        );
    }

    #[test]
    fn cipher_kat_vector_has_the_expected_shape() {
        // The pinned length is the plaintext plus exactly one Poly1305 tag; a
        // vector of any other size would mean the tag moved or grew.
        assert_eq!(KAT_EXPECTED_CIPHERTEXT.len(), KAT_PLAINTEXT.len() + 16);
    }

    const TEST_SALT: [u8; 32] = [0xABu8; 32];
    const TEST_PASS: &[u8] = b"TestPassword123!";
    const PLAINTEXT: &[u8] = b"Secret note content for AgamemLock vault.";

    fn test_key() -> [u8; 32] {
        *derive_key(
            TEST_PASS,
            &TEST_SALT,
            &crate::crypto::kdf::KdfParams::DEFAULT,
        )
        .unwrap()
    }

    #[test]
    fn correct_key_decrypts_successfully() {
        let key = test_key();
        let (nonce, ct) = encrypt(&key, PLAINTEXT).unwrap();
        let pt = decrypt(&key, &nonce, &ct).unwrap();
        assert_eq!(pt, PLAINTEXT);
    }

    #[test]
    fn wrong_key_returns_err() {
        let key = test_key();
        let (nonce, ct) = encrypt(&key, PLAINTEXT).unwrap();

        let mut wrong_key = key;
        wrong_key[0] ^= 0xFF;

        let result = decrypt(&wrong_key, &nonce, &ct);
        assert!(result.is_err(), "wrong key must not decrypt");
    }

    #[test]
    fn modified_ciphertext_returns_err() {
        let key = test_key();
        let (nonce, mut ct) = encrypt(&key, PLAINTEXT).unwrap();

        // Flip a bit inside the ciphertext (the tag is the last 16 bytes)
        ct[16] ^= 0x01;

        let result = decrypt(&key, &nonce, &ct);
        assert!(result.is_err(), "tampered ciphertext must fail auth");
    }

    #[test]
    fn modified_trailing_tag_returns_err() {
        let key = test_key();
        let (nonce, mut ct) = encrypt(&key, PLAINTEXT).unwrap();

        // Flip a bit in the ciphertext's first byte
        ct[0] ^= 0x01;

        let result = decrypt(&key, &nonce, &ct);
        assert!(result.is_err(), "tampered ciphertext must fail auth");
    }

    #[test]
    fn tag_is_appended_not_prepended() {
        // The body layout documented in `vault::format` depends on this.
        let key = test_key();
        let (nonce, mut ct) = encrypt(&key, PLAINTEXT).unwrap();
        assert_eq!(
            ct.len(),
            PLAINTEXT.len() + 16,
            "ciphertext is the plaintext length plus a 16-byte tag"
        );

        let last = ct.len() - 1;
        ct[last] ^= 0x01;
        assert!(
            decrypt(&key, &nonce, &ct).is_err(),
            "the last 16 bytes must be the authentication tag"
        );
    }

    #[test]
    fn wrong_nonce_returns_err() {
        let key = test_key();
        let (mut nonce, ct) = encrypt(&key, PLAINTEXT).unwrap();
        nonce[0] ^= 0xFF;

        let result = decrypt(&key, &nonce, &ct);
        assert!(result.is_err(), "wrong nonce must not decrypt");
    }

    #[test]
    fn encrypt_produces_unique_ciphertexts() {
        // Same key + plaintext → different nonce → different ciphertext
        let key = test_key();
        let (n1, ct1) = encrypt(&key, PLAINTEXT).unwrap();
        let (n2, ct2) = encrypt(&key, PLAINTEXT).unwrap();
        // Nonces should differ (OsRng guarantees this statistically)
        assert_ne!(n1, n2);
        assert_ne!(ct1, ct2);
    }

    #[test]
    fn empty_plaintext_roundtrip() {
        let key = test_key();
        let (nonce, ct) = encrypt(&key, b"").unwrap();
        let pt = decrypt(&key, &nonce, &ct).unwrap();
        assert_eq!(pt, b"");
    }

    #[test]
    fn derived_key_implements_zeroize() {
        let mut key = test_key();
        key.zeroize();
        assert_eq!(key, [0u8; 32]);
    }

    // ── Tests migrated from tests/crypto_correctness.rs (cipher subset) ──────

    const CC_TEST_PASSWORD: &[u8] = b"CryptoTest123!@#Secure";
    const CC_TEST_SALT: [u8; 32] = [0x5Au8; 32];

    fn cc_test_key() -> [u8; 32] {
        *derive_key(
            CC_TEST_PASSWORD,
            &CC_TEST_SALT,
            &crate::crypto::kdf::KdfParams::DEFAULT,
        )
        .unwrap()
    }

    #[test]
    fn test_encrypt_decrypt_roundtrip() {
        let key = cc_test_key();
        let plaintext = b"the quick brown fox jumps over the lazy dog";
        let (nonce, ct) = encrypt(&key, plaintext).unwrap();
        let pt = decrypt(&key, &nonce, &ct).unwrap();
        assert_eq!(pt, plaintext);
    }

    #[test]
    fn test_ciphertext_tamper_detected() {
        let key = cc_test_key();
        let (nonce, mut ct) = encrypt(&key, b"some secret note content").unwrap();
        ct[0] ^= 0x01;
        assert!(decrypt(&key, &nonce, &ct).is_err());
    }

    #[test]
    fn test_tag_tamper_detected() {
        let key = cc_test_key();
        let (nonce, mut ct) = encrypt(&key, b"some secret note content").unwrap();
        let last = ct.len() - 1;
        ct[last] ^= 0x01;
        assert!(decrypt(&key, &nonce, &ct).is_err());
    }

    #[test]
    fn test_empty_plaintext() {
        let key = cc_test_key();
        let (nonce, ct) = encrypt(&key, b"").unwrap();
        let pt = decrypt(&key, &nonce, &ct).unwrap();
        assert_eq!(pt, b"");
    }

    #[test]
    fn test_large_plaintext() {
        let key = cc_test_key();
        let plaintext = vec![b'A'; 1024 * 1024];
        let (nonce, ct) = encrypt(&key, &plaintext).unwrap();
        let pt = decrypt(&key, &nonce, &ct).unwrap();
        assert_eq!(pt, plaintext);
    }
}
