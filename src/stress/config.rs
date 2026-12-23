//! Deterministic proptest configuration for the stress harness.
//!
//! Every gate property runs from a **fixed seed**, so a run is reproducible
//! byte for byte and a failure reported by one person reproduces for the next.
//! The seed can be moved with `AGAMEMLOCK_STRESS_SEED`, which is what the
//! scheduled heavy tier does to cover new ground each week; proptest prints the
//! failing input and persists it under `proptest-regressions/` either way.

use proptest::test_runner::{Config, FileFailurePersistence, RngSeed};

/// The seed every property starts from unless the environment moves it.
const DEFAULT_SEED: u64 = 0x5EED_0001_A6A5_EC01;

/// The base seed: `AGAMEMLOCK_STRESS_SEED` when set to a `u64`, otherwise
/// [`DEFAULT_SEED`].
fn base_seed() -> u64 {
    std::env::var("AGAMEMLOCK_STRESS_SEED")
        .ok()
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or(DEFAULT_SEED)
}

/// A proptest config for `cases` cases, seeded from the base seed mixed with
/// `salt` so that two properties sharing a base seed do not walk the same
/// sequence.
pub(crate) fn seeded(cases: u32, salt: u64) -> Config {
    Config {
        cases,
        rng_seed: RngSeed::Fixed(base_seed() ^ salt.wrapping_mul(0x9E37_79B9_7F4A_7C15)),
        failure_persistence: Some(Box::new(FileFailurePersistence::SourceParallel(
            "proptest-regressions",
        ))),
        ..Config::default()
    }
}

/// Case count for a heavy-tier property: `AGAMEMLOCK_STRESS_HEAVY_CASES` when
/// set, otherwise `default`.
pub(crate) fn heavy_cases(default: u32) -> u32 {
    std::env::var("AGAMEMLOCK_STRESS_HEAVY_CASES")
        .ok()
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or(default)
}
