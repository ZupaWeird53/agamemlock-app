//! The slice of `crate::security` that the vault decoder needs, for the
//! `agamemlock-decrypt` binary.
//!
//! `src/security/mod.rs` cannot be included wholesale here: it declares
//! `pub mod wipe`, and `security::wipe::execute_vault_wipe` takes a
//! `&mut crate::app::App` — a type that exists only in the GUI binary. Pulling
//! it in would either fail to compile or force this recovery tool to carry a
//! stub of the application state it exists to work without.
//!
//! So this file declares exactly the submodules the decode path reaches for,
//! by `#[path]` into the application's own sources:
//!
//! - `crash_guard` — what `memlock` registers each locked buffer with, so a
//!   crash wipes it and Windows Error Reporting leaves it out (`PRIV-01`)
//! - `memlock` — the `VirtualLock` guard `crypto::kdf` puts around every
//!   derived key, so key material is never paged to disk here either
//! - `tpm`     — unsealing the hardware-bound key supplement, which
//!   `vault::storage` calls for a TPM-bound vault
//!
//! These are the same files the GUI compiles, not copies of them. Nothing is
//! reimplemented and nothing can drift.
//!
//! ## Why this file lives in a directory of its own
//!
//! `#[path]` is resolved against a base directory derived from the *module
//! nesting*, not from the file the attribute is written in. Declaring these two
//! inside an inline `mod security { … }` in `decrypt.rs` would resolve them
//! against `src/bin/security/`, a directory that does not exist — and `..`
//! cannot traverse a directory that is not there. A real `mod.rs` fixes the base
//! to the directory that actually contains it, which is `src/bin/decrypt_security/`,
//! so `../../security/…` reaches `src/security/…`.
//!
//! Cargo only auto-discovers a subdirectory of `src/bin/` as a binary target
//! when it contains a `main.rs`, so this directory adds no target.

// `memlock` registers every buffer it locks with `crash_guard`, so the crash
// wipe and the WER exclusion reach this binary's keys too (`PRIV-01`).
#[path = "../../security/crash_guard.rs"]
pub mod crash_guard;

#[path = "../../security/memlock.rs"]
pub mod memlock;

// `DEC-4`: the password input rule, so the prompt takes a password exactly as
// the GUI's boxes do.
#[path = "../../security/password.rs"]
pub mod password;

#[path = "../../security/tpm.rs"]
pub mod tpm;
