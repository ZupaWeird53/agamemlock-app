//! Vault integrity verification.
//!
//! Two independent checks guard against tampering:
//! 1. HMAC-SHA256 of header bytes 0..(len-32) — detects header manipulation.
//! 2. Poly1305 auth tag embedded in the body — detects ciphertext tampering
//!    (verified implicitly by `cipher::decrypt`).
//!
//! If either check fails the file is rejected with
//! `"Vault integrity verification failed."` — plaintext is never shown.

use hmac::{Hmac, Mac};
use sha2::Sha256;

type HmacSha256 = Hmac<Sha256>;

/// Verifies the HMAC-SHA256 stored in the last 32 bytes of `header`
/// against all preceding bytes.
///
/// Length-agnostic by construction: the tag is always the last 32 bytes and
/// covers everything before it. For the one container format this build reads
/// that is a 702-byte header whose HMAC covers bytes `0..670`.
///
/// # Errors
/// Returns `Err("Vault integrity verification failed.")` on any mismatch.
pub fn verify_header_hmac(header: &[u8], hmac_key: &[u8]) -> Result<(), String> {
    if header.len() < 33 {
        return Err("Vault integrity verification failed.".to_string());
    }
    let pre_hmac_len = header.len() - 32;
    let mut mac = HmacSha256::new_from_slice(hmac_key)
        .map_err(|_| "Vault integrity verification failed.".to_string())?;
    mac.update(&header[0..pre_hmac_len]);
    mac.verify_slice(&header[pre_hmac_len..])
        .map_err(|_| "Vault integrity verification failed.".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto::kdf::KdfParams;
    use crate::vault::format::{build_header, HeaderFields, HEADER_LEN};

    const KEY: &[u8] = b"test-hmac-key-32-bytes-long-ok!!";
    const UUID: [u8; 16] = [7u8; 16];
    const SALT: [u8; 32] = [1u8; 32];
    const NONCE: [u8; 24] = [2u8; 24];

    fn valid_header() -> [u8; HEADER_LEN] {
        build_header(
            &HeaderFields {
                vault_uuid: &UUID,
                vault_name: None,
                real_salt: &SALT,
                real_nonce: &NONCE,
                real_ct_len: 64,
                kdf: KdfParams::DEFAULT,
                recovery_code_required: false,
                tpm: None,
            },
            KEY,
        )
        .unwrap()
    }

    #[test]
    fn a_freshly_built_header_verifies() {
        assert!(verify_header_hmac(&valid_header(), KEY).is_ok());
    }

    #[test]
    fn a_wrong_key_does_not_verify() {
        assert!(verify_header_hmac(&valid_header(), b"another-key-entirely-32-bytes!!!").is_err());
    }

    #[test]
    fn a_flipped_bit_anywhere_in_the_header_breaks_the_hmac() {
        // The last four are the key-derivation block: the algorithm byte, the
        // memory cost, the parallelism, and the recovery-code flag. They are
        // read before this HMAC can be verified, and this is the check that
        // makes that safe — tamper with them and the tag no longer matches.
        for offset in [0, 8, 9, 46, 110, 158, 194, 650, 656, 657, 665, 669] {
            let mut header = valid_header();
            header[offset] ^= 0x01;
            assert!(
                verify_header_hmac(&header, KEY).is_err(),
                "a flipped bit at offset {offset} still verified"
            );
        }
    }

    #[test]
    fn a_flipped_bit_in_the_tag_breaks_the_hmac() {
        let mut header = valid_header();
        let last = HEADER_LEN - 1;
        header[last] ^= 0x01;
        assert!(verify_header_hmac(&header, KEY).is_err());
    }

    #[test]
    fn a_header_too_short_to_hold_a_tag_is_rejected() {
        assert!(verify_header_hmac(&[], KEY).is_err());
        assert!(verify_header_hmac(&[0u8; 32], KEY).is_err());
    }
}
