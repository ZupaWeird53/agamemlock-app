//! Vault file management: `.agamemlock` binary format, atomic storage, and
//! integrity verification.
//!
//! Sub-modules:
//! - `error`     — the typed reasons a vault will not open, and the one copy of
//!   the wording for each of them
//! - `format`    — header / body layout, serialisation of `VaultPayload`
//! - `storage`   — path resolution, atomic save (temp → fsync → rename),
//!   high-level `encode_vault` / `decode_vault`
//! - `integrity` — HMAC header verification
//! - `recovery`  — putting the vault back after a save was interrupted

pub mod error;
pub mod format;
pub mod integrity;
pub mod recovery;
pub mod storage;
