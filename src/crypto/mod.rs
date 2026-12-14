//! Cryptographic primitives for AgamemLock.
//!
//! Sub-modules:
//! - `kdf`      — Argon2id key derivation under the cost a container carries
//!   (`KdfParams::DEFAULT` is m=262144, t=3, p=4 — what write paths choose, not
//!   what read paths assume), the HMAC-SHA256 subkey split, and the HKDF mix for
//!   TPM-bound keys
//! - `cipher`   — XChaCha20-Poly1305 authenticated encryption/decryption
//! - `ecdh`     — X25519 Diffie-Hellman and HKDF-SHA256 message keys (AGASEC)
//! - `identity` — Ed25519 sign/verify, `agamem1` key encoding, fingerprints
//! - `random`   — OsRng wrapper ensuring no timestamp or Math::random usage
//! - `recovery_code` — the 128-bit backup recovery code, its Crockford base32
//!   rendering and its check character

pub mod cipher;
pub mod ecdh;
pub mod identity;
pub mod kdf;
pub mod random;
pub mod recovery_code;
