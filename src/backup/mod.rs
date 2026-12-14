//! Backup and restore logic.
//!
//! Two sub-modules:
//!
//! `restore` — password-based backup and restore:
//! - `backup_vault`             — re-encrypt the open vault into a user-chosen
//!   path, under its own password and with no hardware binding
//! - `restore_vault_re_encrypt` — re-encrypt under a new password → safety
//!   backup → atomic replace
//! - `validate_exchange_password`  — thin wrapper over `security::password`
//! - `default_vault_backup_name`  — UI filename helper
//!
//! `secure_exchange` — the AGAMSEC1 `.agasec` format: `secure_export` and
//! `secure_import` move one note between two identities with no shared
//! password (X25519 ECDH + Ed25519 signature). The note travels as the format's
//! own wire type, not as the vault's `Note`, and carries no tag.
//!
//! A full backup carries every note's tag and none of the seven custom tag
//! names: the copy a backup is made from is where that is decided (see
//! `notes::model::VaultPayload`'s one copying method).

pub mod restore;
pub mod secure_exchange;
