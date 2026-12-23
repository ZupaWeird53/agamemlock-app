//! S2 — the failed-attempt counter trailers, under damage and misuse.
//!
//! # Invariants (the design document's failed-attempt throttle, and the code in
//! `security::attempts`)
//!
//! * **Fail-open on counter damage, fail-closed on decryption.** A trailer that
//!   is truncated, over-long, or whose HMAC does not verify reads as the zero
//!   state; the vault it sits on still opens with the right password and still
//!   refuses the wrong one.
//! * **Arithmetic is total.** `count` at `u32::MAX` and `last_fail_at` anywhere
//!   in `i64` neither panic nor wrap.
//! * **The Restore counter cannot reach the live vault's.** "A wrong
//!   backup password does not write `vault.agamemlock` … Nothing a failed
//!   Restore does writes anything into the vault directory at all."
//!
//! # What the attacker controls
//!
//! A local user controls the trailer bytes outright — the tag is keyed by a
//! UUID stored in the clear, which the design document concedes. Through the UI, the attacker
//! controls which file the Restore picker is pointed at.

use hmac::{Hmac, Mac};
use sha2::Sha256;

use super::{fixtures, scratch, PASS};
use crate::security::attempts::{self, AttemptState, Charge, TrailerKey};
use crate::vault::format::COUNTER_TRAILER_LEN;
use crate::vault::storage::decode_for_stress;

/// The documented trailer layout, written independently of
/// `attempts::encode_trailer`: `count` u32 LE ‖ `last_fail_at` i64 LE ‖
/// HMAC-SHA256 over `0x03 ‖ count ‖ last_fail_at`, keyed by `uuid ‖ supplement`.
fn trailer(count: u32, last_fail_at: i64, key: &TrailerKey<'_>) -> [u8; COUNTER_TRAILER_LEN] {
    let mut material = key.vault_uuid.to_vec();
    if let Some(s) = key.tpm_supplement {
        material.extend_from_slice(s);
    }
    let mut mac = Hmac::<Sha256>::new_from_slice(&material).unwrap();
    mac.update(&[0x03]);
    mac.update(&count.to_le_bytes());
    mac.update(&last_fail_at.to_le_bytes());
    let tag = mac.finalize().into_bytes();
    let mut out = [0u8; COUNTER_TRAILER_LEN];
    out[0..4].copy_from_slice(&count.to_le_bytes());
    out[4..12].copy_from_slice(&last_fail_at.to_le_bytes());
    out[12..44].copy_from_slice(&tag);
    out
}

/// `Charge` has no `Debug`, and production code is not touched to add one.
fn describe(charge: &Charge) -> String {
    match charge {
        Charge::Persisted(state) => format!("Persisted({state:?})"),
        Charge::NoVaultFile => "NoVaultFile".to_string(),
        Charge::Unwritable(why) => format!("Unwritable({why})"),
        Charge::NotAContainer => "NotAContainer".to_string(),
    }
}

fn key_a() -> TrailerKey<'static> {
    TrailerKey {
        vault_uuid: &fixtures().uuid_a,
        tpm_supplement: None,
    }
}

/// The documented layout and the code agree: the independent encoder above
/// produces the bytes `attempts` writes and reads.
#[test]
fn the_documented_trailer_layout_is_the_one_the_code_writes() {
    assert_eq!(
        attempts::initial_trailer(&key_a()).unwrap(),
        trailer(0, 0, &key_a()),
        "the documented trailer layout no longer matches attempts::encode_trailer"
    );
    let dir = scratch("counters_layout");
    let path = dir.join("vault.agamemlock");
    let mut bytes = fixtures().a.clone();
    bytes.extend_from_slice(&trailer(5, 1_700_000_000, &key_a()));
    std::fs::write(&path, bytes).unwrap();
    assert_eq!(
        attempts::read_state(&path, &key_a()).unwrap(),
        AttemptState {
            count: 5,
            last_fail_at: 1_700_000_000
        }
    );
}

/// Every kind of trailer damage reads as the zero state (fail-open), and none
/// of them stops the vault opening with the right password or lets it open
/// with a wrong one (fail-closed). Decryption is checked once per distinct file
/// length — the only thing a trailer can change about what the decoder reads —
/// because each check is an Argon2id derivation.
#[test]
fn trailer_damage_fails_open_and_decryption_stays_closed() {
    let a = &fixtures().a;
    let good = trailer(6, 1_700_000_000, &key_a());
    let other_uuid = [0x99u8; 16];
    let supplement = [0x5Cu8; 32];

    let mut cases: Vec<(&str, Vec<u8>)> = Vec::new();
    for cut in [1usize, 22, 43] {
        cases.push(("truncated trailer", good[..cut].to_vec()));
    }
    cases.push(("one byte too many", {
        let mut v = good.to_vec();
        v.push(0);
        v
    }));
    cases.push(("tag flipped", {
        let mut v = good.to_vec();
        v[43] ^= 1;
        v
    }));
    cases.push(("count edited, tag not", {
        let mut v = good.to_vec();
        v[0] = 0;
        v
    }));
    cases.push((
        "tagged for another vault",
        trailer(
            6,
            1_700_000_000,
            &TrailerKey {
                vault_uuid: &other_uuid,
                tpm_supplement: None,
            },
        )
        .to_vec(),
    ));
    cases.push((
        "tagged with a TPM supplement, read without one",
        trailer(
            6,
            1_700_000_000,
            &TrailerKey {
                vault_uuid: &fixtures().uuid_a,
                tpm_supplement: Some(&supplement),
            },
        )
        .to_vec(),
    ));

    let dir = scratch("counters_damage");
    let path = dir.join("vault.agamemlock");
    let mut decoded_lengths = std::collections::BTreeSet::new();
    for (what, tail) in cases {
        let mut bytes = a.clone();
        bytes.extend_from_slice(&tail);
        std::fs::write(&path, &bytes).unwrap();
        assert_eq!(
            attempts::read_state(&path, &key_a()).unwrap(),
            AttemptState::default(),
            "{what}: damage must read as the zero state"
        );
        if decoded_lengths.insert(bytes.len()) {
            assert!(
                decode_for_stress(PASS, &bytes).is_ok(),
                "{what}: the right password no longer opens it"
            );
        }
    }
    // Fail-closed, once: a wrong password is refused whatever the trailer says.
    let mut bytes = a.clone();
    bytes.extend_from_slice(&trailer(0, 0, &key_a()));
    assert!(decode_for_stress(b"not the password", &bytes).is_err());
}

/// `count` at `u32::MAX` charges without wrapping and holds the top tier.
#[test]
fn a_count_at_u32_max_saturates() {
    let dir = scratch("counters_u32_max");
    let path = dir.join("vault.agamemlock");
    let mut bytes = fixtures().a.clone();
    bytes.extend_from_slice(&trailer(u32::MAX, 1_700_000_000, &key_a()));
    std::fs::write(&path, bytes).unwrap();

    match attempts::charge(&path, &key_a()) {
        Charge::Persisted(state) => {
            assert_eq!(state.count, u32::MAX, "the count wrapped");
            assert_eq!(
                attempts::delay_secs(state.count),
                attempts::delay_secs(attempts::MAX_DELAY_TIER)
            );
        }
        other => panic!("charge refused: {}", describe(&other)),
    }
    assert_eq!(
        attempts::read_state(&path, &key_a()).unwrap().count,
        u32::MAX
    );
}

/// `remaining_delay` over the whole `i64` range of both clocks: total, and never
/// more than the tier's own delay.
#[test]
fn remaining_delay_is_total_over_both_clocks() {
    let edges = [
        i64::MIN,
        i64::MIN + 1,
        -1,
        0,
        1,
        1_700_000_000,
        i64::MAX - 1,
        i64::MAX,
    ];
    for count in [0u32, 1, 4, 5, 6, 7, 8, u32::MAX] {
        for last_fail_at in edges {
            for now in edges {
                let d = AttemptState {
                    count,
                    last_fail_at,
                }
                .remaining_delay(now);
                assert!(d.as_secs() <= attempts::delay_secs(count));
            }
        }
    }
}

/// A `last_fail_at` in the future — clock skew when the failure was recorded,
/// or a trailer a local user wrote — holds the **full** delay for as long as
/// the clock is behind it, and only starts counting down once the clock passes
/// it. Deliberate in the code (a clock wound back must not shorten a wait);
/// recorded here because the consequence is a product question for Part D:
/// `last_fail_at = i64::MAX` re-imposes the top tier on every launch, forever.
#[test]
fn a_future_last_failure_holds_the_full_delay_until_the_clock_passes_it() {
    let now = 1_800_000_000i64;
    let full = attempts::delay_secs(attempts::MAX_DELAY_TIER);
    for ahead in [1i64, 3_600, 10 * 365 * 86_400, i64::MAX - now] {
        let state = AttemptState {
            count: attempts::MAX_DELAY_TIER,
            last_fail_at: now + ahead,
        };
        assert_eq!(state.remaining_delay(now).as_secs(), full, "{ahead}s ahead");
    }
    let state = AttemptState {
        count: attempts::MAX_DELAY_TIER,
        last_fail_at: now,
    };
    assert_eq!(state.remaining_delay(now + 100).as_secs(), full - 100);
}

/// The half of the Restore scoping claim that holds: a backup outside the
/// vault directory takes its own charges, and the live vault's bytes do not
/// change by one bit.
#[test]
fn a_failed_restore_never_writes_the_live_vault() {
    let live_dir = scratch("counters_restore_live");
    let backup_dir = scratch("counters_restore_backup");
    let live = live_dir.join("vault.agamemlock");
    let backup = backup_dir.join("agamemlock-backup-2026-01-01.agamemlock");
    std::fs::write(&live, &fixtures().a).unwrap();
    let mut b = fixtures().b.clone();
    let backup_key = TrailerKey {
        vault_uuid: &fixtures().uuid_b,
        tpm_supplement: None,
    };
    b.extend_from_slice(&attempts::initial_trailer(&backup_key).unwrap());
    std::fs::write(&backup, b).unwrap();

    for _ in 0..3 {
        assert!(matches!(
            attempts::charge(&backup, &backup_key),
            Charge::Persisted(_)
        ));
    }
    assert_eq!(attempts::read_state(&backup, &backup_key).unwrap().count, 3);
    attempts::reset(&backup).unwrap();
    assert_eq!(
        std::fs::read(&live).unwrap(),
        fixtures().a,
        "the live vault changed"
    );
}

/// F-02 (UI) — **fixed**. This test used to pin the defect; it now asserts the
/// fix, through the Restore path itself rather than through `attempts` alone.
///
/// The defect: the Restore picker accepted `vault.agamemlock` itself, so the
/// Restore counter became the 44 bytes at the end of the live vault — the lock
/// screen's counter — keyed **without** the TPM supplement where the lock
/// screen keys it **with** it. A failed Restore wrote into the live vault, and
/// on a TPM-bound vault one Restore guess made the lock screen read count 0.
///
/// What it guarantees now, for both an unbound and a TPM-bound live vault:
///
/// 1. `main_window::begin_restore_from` — what every `cmd_restore` entry point
///    runs — refuses the live vault as a source: no dialog, no path taken.
/// 2. Even with the live vault forced into `restore_backup_path`, neither the
///    Restore charge nor the Restore reset writes a byte of it: the file is
///    byte-identical afterwards, and the refused charge is priced at
///    `MAX_DELAY_TIER`, not waved through.
/// 3. On the TPM-bound vault, the lock screen's count of seven survives the
///    whole Restore flow, and its next charge is the eighth.
///
/// The supplement is represented by a fixed 32 bytes: on this platform there is
/// no TPM to unseal it, and the counter only ever sees it as key material.
#[test]
fn finding_f02_restore_pointed_at_the_live_vault_reaches_the_live_counter() {
    use crate::ui::main_window::{
        begin_restore_from, charge_failed_restore, clear_restore_counter,
    };

    let dir = crate::platform::redirect_vault_dir("stress_f02");
    let live = dir.join(crate::vault::storage::VAULT_FILE);
    let uuid = fixtures().uuid_a;
    let ctx = crate::app::test_context();

    // Runs the whole Restore path against the live vault and asserts it wrote
    // nothing. Returns the app so the caller can inspect what it priced.
    let run_restore_against_live = |what: &str| -> crate::app::App {
        let before = std::fs::read(&live).unwrap();
        let mut app = crate::app::App::with_context(&ctx, None);

        begin_restore_from(&mut app, &live);
        assert!(
            app.restore_backup_path.is_empty(),
            "{what}: the live vault was accepted as a Restore source"
        );
        assert_ne!(app.active_dialog, crate::app::ActiveDialog::RestorePassword);

        // Defence in depth: the live vault forced into the flow anyway.
        app.restore_backup_path = live.to_string_lossy().into_owned();
        app.restore_backup_uuid = uuid;
        charge_failed_restore(&mut app);
        assert_eq!(
            app.restore_failed_attempts,
            attempts::MAX_DELAY_TIER,
            "{what}: a refused Restore charge must not be a free guess"
        );
        let failed_attempts = app.restore_failed_attempts;
        clear_restore_counter(&mut app);
        assert_eq!(
            std::fs::read(&live).unwrap(),
            before,
            "{what}: the Restore path wrote into vault.agamemlock"
        );
        app.restore_failed_attempts = failed_attempts;
        app
    };

    // Unbound vault.
    std::fs::write(&live, &fixtures().a).unwrap();
    run_restore_against_live("unbound");
    assert_eq!(
        attempts::read_state(&live, &key_a()).unwrap(),
        AttemptState::default()
    );

    // TPM-bound vault: the lock screen has spent seven guesses — the eight-hour
    // tier.
    let supplement = [0x5Cu8; 32];
    let lock_key = TrailerKey {
        vault_uuid: &uuid,
        tpm_supplement: Some(&supplement),
    };
    let mut bytes = fixtures().a.clone();
    bytes.extend_from_slice(&trailer(7, chrono::Utc::now().timestamp(), &lock_key));
    std::fs::write(&live, bytes).unwrap();

    run_restore_against_live("TPM-bound");
    assert_eq!(
        attempts::read_state(&live, &lock_key).unwrap().count,
        7,
        "the lock screen's count must survive the Restore flow"
    );
    match attempts::charge(&live, &lock_key) {
        Charge::Persisted(state) => assert_eq!(state.count, 8),
        other => panic!("charge refused: {}", describe(&other)),
    }
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}
