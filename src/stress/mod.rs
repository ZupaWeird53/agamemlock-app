//! Adversarial stress harness — test-only, and deliberately so.
//!
//! Reconnaissance runs 01, 02 and 03. Their findings are pinned by tests that
//! name the finding — `F-nn`, `G-nn`, `H-nn` — in their doc comments and in the
//! assertion message that will fail, and each surface's own module
//! documentation says what it covers and what it did not reach; the dated
//! reports themselves have been deleted, and this module is the machinery.
//! Nothing here may change
//! a release build: the module is declared `#[cfg(test)]` in `main.rs`, and
//! `release.rs`'s scanners audit that rather than take it on trust — deleting
//! this whole directory leaves the release binaries byte-identical.
//!
//! # The two tiers
//!
//! * **Gate** — every test without `#[ignore]`. Fixed seeds, bounded case
//!   counts, and part of `cargo test --frozen --bin agamemlock` on every pull
//!   request.
//! * **Heavy** — `#[ignore]`d tests whose names start `heavy_`. The same
//!   properties at much higher case counts, run by hand with
//!   `cargo test --frozen --bin agamemlock -- --ignored heavy_` (no scheduled
//!   workflow since 2026-12-14).
//!
//! # Findings are pinned — runs 01 and 02 are closed, run 03's five are open
//!
//! A test whose name starts `finding_f`, and every test whose doc comment or
//! assertion message names a `G-` or `H-` finding, reproduces an entry in its
//! report's Part B: `F-01`–`F-10` and `W-1` in run 01, `G-01`–`G-10` and
//! `W-2`/`W-3` in run 02, `H-01`–`H-05` in run 03.
//!
//! Such a pin is **written to assert the behaviour the harness observed**,
//! defect included, so that the gate stays green while the finding is open and
//! fails loudly the day it is fixed — and whoever fixes one inverts its
//! assertion in the same change.
//!
//! **That has happened for every `F-` and `G-` pin.** Each now asserts the fixed
//! behaviour, none is `#[ignore]`d, and each one's doc comment says what it used
//! to assert and what it asserts instead; run 01's Part E is the ledger, finding
//! by finding and PR by PR. So an `F-` or `G-` name in this tree marks a
//! **regression guard over a closed defect**.
//!
//! **Run 03's `H-01`–`H-05` are the open ones**, so the convention above is a
//! live description rather than a historical note: those five pins assert
//! defects, and inverting one is part of fixing it. None of the five costs data
//! and four cost nothing at all, which is why they ship while the owner rules on
//! them; run 03's Part E is the section that is still empty. No production code
//! was touched to write any of these pins.

pub(crate) mod alloc_probe;
pub(crate) mod config;

mod counters;
mod exchange_io;
mod hostile_fs;
mod jobs;
mod lock_machine;
mod machine_counter;
pub(crate) mod old_files;
pub(crate) mod recovery;
mod replay_and_names;
mod unlock_writes;
mod vault_decode;

// ── Shared fixtures ───────────────────────────────────────────────────────────

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use crate::notes::model::VaultPayload;
use crate::vault::storage::{encode_vault_with_password, EncodeOptions};

/// The master password every fixture vault is encoded under.
pub(crate) const PASS: &[u8] = b"Stress-Harness-Passw0rd!";

/// Two real, distinct vaults, encoded once for the whole test binary.
///
/// Distinct payloads and UUIDs so that a test can tell *which* file ended up at
/// a path by its bytes alone. Built lazily behind a `OnceLock`: each costs one
/// Argon2id derivation, and every S2 test shares them.
pub(crate) struct Fixtures {
    pub a: Vec<u8>,
    pub b: Vec<u8>,
    pub uuid_a: [u8; 16],
    pub uuid_b: [u8; 16],
}

fn fixture_vault(uuid: [u8; 16], name: &str, note: &str) -> Vec<u8> {
    let mut payload = VaultPayload::new(1_700_000_000);
    payload
        .add_note([uuid[0]; 16], note, "stress fixture", 1_700_000_000)
        .expect("fixture note");
    encode_vault_with_password(PASS, &payload, &EncodeOptions::plain(uuid, Some(name)))
        .expect("fixture vault encodes")
}

pub(crate) fn fixtures() -> &'static Fixtures {
    static F: OnceLock<Fixtures> = OnceLock::new();
    F.get_or_init(|| {
        let uuid_a = [0xA1; 16];
        let uuid_b = [0xB2; 16];
        Fixtures {
            a: fixture_vault(uuid_a, "StressA", "Fixture A"),
            b: fixture_vault(uuid_b, "StressB", "Fixture B"),
            uuid_a,
            uuid_b,
        }
    })
}

/// A fresh, empty directory unique to `label`, under the system temp dir.
pub(crate) fn scratch(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join("agamemlock_stress").join(label);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("scratch dir");
    dir
}

/// Every regular file directly in `dir`, by name, with its bytes.
pub(crate) fn snapshot(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .flatten()
                .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
                .map(|e| {
                    (
                        e.file_name().to_string_lossy().into_owned(),
                        std::fs::read(e.path()).expect("snapshot read"),
                    )
                })
                .collect()
        })
        .unwrap_or_default()
}
