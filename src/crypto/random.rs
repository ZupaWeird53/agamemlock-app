//! Cryptographically secure random byte generation via `OsRng`.
//!
//! This is the ONLY source of randomness in AgamemLock. Timestamps, counters,
//! and `rand::thread_rng` are never used for security-sensitive values.

use rand::rngs::OsRng;
use rand::RngCore;

/// Fills `buf` with cryptographically secure random bytes.
///
/// # Errors
/// Returns an error if the OS fails to supply entropy (extremely rare).
pub fn fill_random(buf: &mut [u8]) -> Result<(), String> {
    OsRng
        .try_fill_bytes(buf)
        .map_err(|e| format!("OsRng failed: {e}"))
}

/// Returns a 32-byte salt for Argon2id, sourced from `OsRng`.
pub fn random_salt() -> Result<[u8; 32], String> {
    let mut salt = [0u8; 32];
    fill_random(&mut salt)?;
    Ok(salt)
}

/// A random (version 4) UUID from [`fill_random`].
///
/// `uuid::Uuid::new_v4` draws through `getrandom` and **panics** when the
/// operating system supplies no entropy, which under `panic = "abort"` ends the
/// process (`M-18`); this returns the failure instead. The bytes become a
/// UUID exactly as `new_v4` makes one: `Builder::from_random_bytes` sets the
/// version and variant bits.
///
/// # Errors
/// Returns an error if the OS fails to supply entropy (extremely rare).
pub fn random_uuid_v4() -> Result<uuid::Uuid, String> {
    let mut bytes = [0u8; 16];
    fill_random(&mut bytes)?;
    Ok(uuid::Builder::from_random_bytes(bytes).into_uuid())
}

/// Returns a 24-byte nonce for XChaCha20-Poly1305, sourced from `OsRng`.
pub fn random_nonce() -> Result<[u8; 24], String> {
    let mut nonce = [0u8; 24];
    fill_random(&mut nonce)?;
    Ok(nonce)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn fill_random_produces_nonzero_output() {
        let mut buf = [0u8; 32];
        fill_random(&mut buf).expect("fill_random should succeed");
        // Statistically impossible to get all-zero from OsRng
        assert_ne!(buf, [0u8; 32]);
    }

    #[test]
    fn random_salt_unique() {
        let a = random_salt().unwrap();
        let b = random_salt().unwrap();
        assert_ne!(a, b, "two salts must differ");
    }

    #[test]
    fn random_nonce_unique() {
        let a = random_nonce().unwrap();
        let b = random_nonce().unwrap();
        assert_ne!(a, b, "two nonces must differ");
    }

    #[test]
    fn random_salt_correct_length() {
        let salt = random_salt().unwrap();
        assert_eq!(salt.len(), 32);
    }

    #[test]
    fn random_nonce_correct_length() {
        let nonce = random_nonce().unwrap();
        assert_eq!(nonce.len(), 24);
    }

    // ── Tests migrated from tests/crypto_correctness.rs (random subset) ───────

    #[test]
    fn test_nonce_uniqueness() {
        let nonces: HashSet<[u8; 24]> = (0..1000).map(|_| random_nonce().unwrap()).collect();
        assert_eq!(nonces.len(), 1000, "all 1000 nonces must be unique");
    }

    #[test]
    fn test_salt_uniqueness() {
        let salts: HashSet<[u8; 32]> = (0..1000).map(|_| random_salt().unwrap()).collect();
        assert_eq!(salts.len(), 1000, "all 1000 salts must be unique");
    }
}
