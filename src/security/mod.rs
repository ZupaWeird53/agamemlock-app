//! Session security: auto-lock, clipboard clearing, attempt throttling,
//! and screenshot protection.
//!
//! Sub-modules:
//! - `app_window`      — which of the process's windows is the application's own
//!   (`BUG-34`)
//! - `attempts`        — failed-login counter with exponential delay schedule,
//!   persisted in a trailer inside the vault file so the delay survives a
//!   restart and cannot be reset by deleting a file beside the vault
//! - `autolock`        — the auto-lock countdown, which starts at the unlock
//!   (1 minute to 8 hours, per vault)
//! - `clipboard`       — 30-second clipboard auto-clear after any copy
//! - `crash_guard`     — keeps secrets out of Windows crash reports: the panic
//!   wipe, the WER-excluded regions and the no-heap flag (`PRIV-01`)
//! - `memlock`         — VirtualLock/VirtualUnlock for derived key material;
//!   what it locks is also registered with `crash_guard`
//! - `password`        — the single source of truth for password policy
//! - `screenshot`      — OS-level screen capture protection (Windows)
//! - `session_lock`    — a Windows session lock (`Win+L`) seals the vault, and
//!   the end of the session saves it first (Windows)
//! - `single_instance` — per-user mutex guard, named from the user's SID
//! - `tpm`             — TPM 2.0 seal/unseal of the key supplement (Windows)
//! - `wipe`            — three-pass panic wipe

pub mod app_window;
pub mod attempts;
pub mod autolock;
pub mod clipboard;
pub mod crash_guard;
// The development crash drill (the manual WER check): a debug-assertions
// build only, never a release, and never a default feature —
// `release::the_crash_drill_is_absent_from_every_release_artefact`.
#[cfg(feature = "crash-drill")]
pub(crate) mod crash_drill;
pub mod memlock;
pub mod password;
pub mod screenshot;
pub mod session_lock;
pub mod single_instance;
pub mod tpm;
pub mod wipe;
