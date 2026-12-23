//! S5 — the machine-local Restore attempt counter, under damage and misuse.
//!
//! Run 03's one new surface. It is the newest code in the tree and nothing had
//! attacked it: the gate tests in `security::attempts` and
//! `platform::machine_store` were written alongside the feature, which is not
//! the same thing as an adversarial run — both previous runs found ten findings
//! each in code that already had gate tests.
//!
//! # Invariants (the failed-attempt throttle and
//! the machine-local Restore attempt counter, and the code in
//! `security::attempts`)
//!
//! * **Fail-closed on damage**, which is the opposite of the vault trailer's
//!   rule. A blob that will not verify is [`MachineState::Tampered`], priced at
//!   the schedule's ceiling with the whole tier outstanding, and the next charge
//!   resumes *from* the ceiling. The asymmetry is argued in
//!   `MachineState::as_state`: the registry entry is not the protected artifact,
//!   so refusing to trust it destroys nothing.
//! * **Absent is zero, not suspicious.** A new PC and a Windows reinstall both
//!   look exactly like a deleted value, so the only honest answer is
//!   [`MachineState::Fresh`].
//! * **The key is `vault_uuid ‖ machine_identifier`.** The UUID is what makes
//!   every copy of one backup resolve to one entry; the machine identifier is
//!   what stops an entry being lifted out of one hive and replayed into
//!   another's.
//! * **One schedule.** "This schedule is the only one there is" — both
//!   counters run `delay_secs`.
//! * **No file is created anywhere.** Not in the vault directory, not in
//!   `%APPDATA%`. The vault directory is left byte-for-byte as it was.
//!
//! # What the attacker controls
//!
//! Everything about the stored blob, because it is the user's own `HKCU`
//! (conceded, and decided). What they do *not*
//! control is the HMAC key: the machine identifier is world-readable on the
//! machine but belongs to *that* machine, so an entry carried from elsewhere
//! cannot be made to verify. Through the UI, the attacker controls which file
//! the Restore picker is pointed at and how many copies of it exist.
//!
//! # Forced versus attempted
//!
//! Every test here states which it is, as run 02's convention requires. All but
//! one are **forced**: the store is addressed directly, so each interleaving is
//! constructed rather than waited for. The one exception
//! ([`two_threads_charging_one_entry_leave_it_verifiable`]) is **attempted** —
//! it runs two real threads against one entry and reports what the scheduler
//! did.
//!
//! # Off Windows
//!
//! `machine_store` serves `Scope::Machine` from an in-process map and
//! `machine_id()` from a fixed constant (the development stand-in, documented
//! there). So "another machine" below is *simulated* by keying under a
//! different byte string, which is faithful to the key mismatch and is not an
//! observation about two real machines. Anything that needs DPAPI or the
//! registry is `#[cfg(target_os = "windows")]` and says so.

use hmac::{Hmac, Mac};
use sha2::Sha256;
use zeroize::Zeroizing;

use super::{scratch, snapshot};
use crate::platform::machine_store::{self, Read};
use crate::security::attempts::{
    self, AttemptState, Charge, MachineCharge, MachineState, TrailerKey, MAX_DELAY_TIER,
};
use crate::vault::format::COUNTER_TRAILER_LEN;

/// The vault under attack. Distinct from `fixtures()`'s UUIDs so a stray entry
/// from another test's label could never be mistaken for one of these.
const UUID: [u8; 16] = [0xD3; 16];

/// A second vault, for the tests that need two.
const OTHER_UUID: [u8; 16] = [0xE4; 16];

/// The domain separator the machine-local entry's tag is built over.
///
/// Written out here rather than imported, because `attempts::MACHINE_V1` is
/// private and **this file is the outside view**: the same device
/// `counters::trailer` uses for the vault trailer's `0x03`. If the production
/// constant ever changes, the layout test below fails — which is the point. It
/// is deliberately not `0x03`: the machine key *begins* with the same sixteen
/// UUID bytes the trailer is keyed by, so without a separate domain a block
/// from one could be made to verify as the other.
const MACHINE_DOMAIN: u8 = 0x04;

/// The domain separator the **vault trailer**'s tag is built over, for the
/// tests that need a block of the other kind.
///
/// `counters::trailer` writes this one out for the trailer's own surface; it is
/// here because the two blocks have to be produced side by side to show that
/// neither verifies as the other, and importing a private helper out of another
/// stress file would make one surface's outside view depend on another's.
const TRAILER_DOMAIN: u8 = 0x03;

/// The 44 bytes both counters are built from, under `domain`: `count` u32 LE ‖
/// `last_fail_at` i64 LE ‖ HMAC-SHA256 over `domain ‖ count ‖ last_fail_at`,
/// keyed by `key_material`.
///
/// There is **one** layout and both counters use it, so there is one encoder
/// here too; what the two differ in is the separator and the key, and that is
/// exactly what the two callers below supply.
fn tagged(
    domain: u8,
    key_material: &[u8],
    count: u32,
    last_fail_at: i64,
) -> [u8; COUNTER_TRAILER_LEN] {
    let mut mac = Hmac::<Sha256>::new_from_slice(key_material).unwrap();
    mac.update(&[domain]);
    mac.update(&count.to_le_bytes());
    mac.update(&last_fail_at.to_le_bytes());
    let tag = mac.finalize().into_bytes();

    let mut out = [0u8; COUNTER_TRAILER_LEN];
    out[0..4].copy_from_slice(&count.to_le_bytes());
    out[4..12].copy_from_slice(&last_fail_at.to_le_bytes());
    out[12..44].copy_from_slice(&tag);
    out
}

/// A machine-local entry, keyed `vault_uuid ‖ machine_identifier`.
fn machine_entry(
    vault_uuid: &[u8; 16],
    machine_id: &[u8],
    count: u32,
    last_fail_at: i64,
) -> [u8; COUNTER_TRAILER_LEN] {
    let mut material = vault_uuid.to_vec();
    material.extend_from_slice(machine_id);
    tagged(MACHINE_DOMAIN, &material, count, last_fail_at)
}

/// A vault trailer for an **unbound** vault, keyed by the UUID alone — which is
/// the block anyone holding the backup can produce for any count they like,
/// because that UUID is stored in the clear in the same file at header bytes
/// `9..25`.
fn vault_trailer(
    vault_uuid: &[u8; 16],
    count: u32,
    last_fail_at: i64,
) -> [u8; COUNTER_TRAILER_LEN] {
    tagged(TRAILER_DOMAIN, vault_uuid, count, last_fail_at)
}

/// The registry value name a vault's entry lives under: its UUID in lower-case
/// hex. Written out here for the same reason the domain separator is.
fn entry_name(vault_uuid: &[u8; 16]) -> String {
    hex::encode(vault_uuid)
}

/// This machine's identifier, or `None` with a line on stderr saying the test
/// was not run.
///
/// Off Windows the stand-in is always available. On Windows `MachineGuid` can
/// genuinely be unreadable, and `read_machine_state` then answers `Fresh` for
/// everything — so a test that forges an entry has nothing to key it with and
/// must say it did not run rather than assert something else.
fn machine_id_or_skip(what: &str) -> Option<Zeroizing<Vec<u8>>> {
    let id = machine_store::machine_id();
    if id.is_none() {
        eprintln!("[s5] {what} NOT tested: this machine has no stable identifier");
    }
    id
}

/// Puts `entry` in the store under `vault_uuid`'s name.
fn plant(vault_uuid: &[u8; 16], entry: &[u8]) {
    machine_store::write_restore_attempt(&entry_name(vault_uuid), entry).unwrap();
}

/// The blob the store currently holds for `vault_uuid`.
fn stored(vault_uuid: &[u8; 16]) -> Vec<u8> {
    match machine_store::read_restore_attempt(&entry_name(vault_uuid)) {
        Read::Present(bytes) => bytes.to_vec(),
        other => panic!("expected a stored entry, got {other:?}"),
    }
}

/// The verified count, or a panic naming what was there instead.
fn counted(vault_uuid: &[u8; 16]) -> AttemptState {
    match attempts::read_machine_state(vault_uuid) {
        MachineState::Counted(state) => state,
        other => panic!("expected Counted, got {other:?}"),
    }
}

fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

// ── The layout, from outside ──────────────────────────────────────────────────

/// **Forced.** The entry layout the design document prints is the one the code reads and
/// writes, in both directions.
///
/// The design document prints *one* table and says both counters use it. The field-ordering
/// test in `security::attempts` reads the bytes a charge produced; this reads
/// bytes written by an encoder that never saw the production one, which is the
/// half that can catch the table and the code drifting together.
#[test]
fn the_documented_machine_entry_layout_is_the_one_the_code_reads() {
    let Some(id) = machine_id_or_skip("the machine entry layout") else {
        return;
    };
    machine_store::redirect_restore_attempts("s5_layout");

    // Written by this file, read by production.
    plant(&UUID, &machine_entry(&UUID, &id, 5, 1_700_000_000));
    assert_eq!(
        counted(&UUID),
        AttemptState {
            count: 5,
            last_fail_at: 1_700_000_000,
        },
        "the documented machine-entry layout no longer matches the code"
    );

    // Written by production, read by this file. The timestamp is `now`, so the
    // tag is recomputed over whatever it stamped rather than over a guess.
    machine_store::redirect_restore_attempts("s5_layout_reverse");
    let MachineCharge::Persisted(state) = attempts::charge_machine(&UUID) else {
        panic!("the charge did not land");
    };
    assert_eq!(state.count, 1);
    assert_eq!(
        stored(&UUID),
        machine_entry(&UUID, &id, state.count, state.last_fail_at).to_vec(),
        "the bytes a charge wrote are not the bytes the design document prints"
    );
}

// ── An entry carried from another machine ─────────────────────────────────────

/// **Forced.** An entry that verifies on one machine does not verify on
/// another, so lifting a hive's value into another machine's registry is
/// damage, not a count.
///
/// This is the whole reason the machine identifier is in the key, and nothing
/// tested it. The failure it prevents is subtle: a UUID-only key would make an
/// entry from *any* machine verify, so an attacker could carry in an entry
/// reading `count: 0` and reset the schedule without deleting anything — and a
/// deleted value is `Fresh` by design, so a defence that only catches deletion
/// catches nothing.
///
/// Every near miss is tried, not just a random other string: a one-byte change,
/// the identifier truncated, the identifier with a byte appended, an empty
/// identifier, and the identifier of a plausibly different installation. All
/// are damage, and damage costs the ceiling.
#[test]
fn an_entry_keyed_to_another_machine_is_damage_and_costs_the_ceiling() {
    let Some(id) = machine_id_or_skip("an entry from another machine") else {
        return;
    };

    let mut others: Vec<(&str, Vec<u8>)> = vec![
        ("an empty identifier", Vec::new()),
        (
            "another installation",
            b"agamemlock-some-other-machine".to_vec(),
        ),
        ("the identifier truncated", id[..id.len() - 1].to_vec()),
        ("a byte prepended", {
            let mut v = vec![0x00];
            v.extend_from_slice(&id);
            v
        }),
    ];
    let mut one_bit = id.to_vec();
    one_bit[0] ^= 0x01;
    others.push(("one byte changed", one_bit));

    for (index, (what, other_id)) in others.iter().enumerate() {
        machine_store::redirect_restore_attempts(&format!("s5_other_machine_{index}"));
        assert_ne!(
            other_id.as_slice(),
            &id[..],
            "{what}: the case must differ from this machine's identifier"
        );

        // A pristine count, carried in from elsewhere. The most useful thing an
        // attacker could plant, because zero is what a reset looks like.
        plant(&UUID, &machine_entry(&UUID, other_id, 0, now()));

        let state = attempts::read_machine_state(&UUID);
        assert!(
            matches!(state, MachineState::Tampered),
            "{what}: an entry from another machine verified"
        );
        assert_eq!(
            state.as_state().count,
            MAX_DELAY_TIER,
            "{what}: a foreign entry must be priced at the ceiling"
        );
        assert_eq!(
            state.as_state().remaining_delay(now()),
            std::time::Duration::from_secs(attempts::delay_secs(MAX_DELAY_TIER)),
            "{what}: a foreign entry must owe the whole tier"
        );

        // …and the next charge resumes from the ceiling rather than re-entering
        // the schedule at tier one, which is what would make planting one per
        // guess an unlimited supply of three-second attempts.
        match attempts::charge_machine(&UUID) {
            MachineCharge::Persisted(charged) => assert_eq!(
                charged.count,
                MAX_DELAY_TIER + 1,
                "{what}: a foreign entry re-entered the schedule at the bottom"
            ),
            MachineCharge::Unwritable(why) => panic!("{what}: charge refused: {why}"),
        }
    }
}

/// **Forced.** `H-02` — trailing NUL bytes on the machine identifier do not
/// change the HMAC key, so an entry keyed with the identifier verifies under
/// the identifier with NULs appended, and the other way round.
///
/// Pinned as **observed**, not as desired. The key is
/// `vault_uuid ‖ machine_identifier`, handed straight to `Hmac::new_from_slice`
/// — and HMAC zero-pads a key shorter than its block size (64 bytes for
/// SHA-256) before using it. So every key from `16 + id.len()` bytes up to 64
/// is the same key with NULs on the end, and the design document's claim for the identifier —
/// it "stops an entry being lifted from one machine's registry hive and
/// replayed into another's" — is weaker than it reads: two machines whose
/// identifiers differed only by trailing NULs would share every entry.
///
/// **It is not reachable today, and what makes it unreachable is two modules
/// away.** `platform::windows::machine_guid` truncates the registry value at
/// its first NUL, so the `String` it returns never carries one, and a
/// `MachineGuid` is a fixed 36-character form in any case. Nothing connects
/// that property to this construction — no length prefix, no separator between
/// the two key fields, and no test over either — which is exactly why it is
/// written down. The guard assertion at the end is the one that would catch it:
/// if `machine_id()` ever starts returning a NUL-bearing buffer — a fixed-size
/// wide-character read is how that happens — this fails.
///
/// The boundary is computed rather than hardcoded, because it moves with the
/// identifier's length: 36 characters on Windows against the stand-in's 30 off
/// it. One NUL past the block size and the key is hashed instead of padded, so
/// it genuinely differs — which is asserted too, so the test describes the
/// construction rather than one lucky length.
#[test]
fn finding_h02_trailing_nul_bytes_on_the_machine_identifier_do_not_change_the_key() {
    /// HMAC-SHA256's block size, which is where zero-padding stops.
    const HMAC_BLOCK: usize = 64;

    let Some(id) = machine_id_or_skip("H-02") else {
        return;
    };

    // The guard, first, because it is the property that keeps H-02 unreachable
    // and the only one of these assertions a reader should act on.
    assert!(
        !id.contains(&0x00),
        "H-02: the machine identifier now carries a NUL byte, so entries keyed \
         with it and without it are interchangeable. `machine_guid` truncating \
         at the first NUL was what kept the key unambiguous."
    );

    let keyed_length = UUID.len() + id.len();
    let Some(room) = HMAC_BLOCK.checked_sub(keyed_length).filter(|r| *r > 0) else {
        eprintln!(
            "[s5] H-02 NOT tested: the key is already {keyed_length} bytes, at or \
             past HMAC's block size, so there is no padding to exploit"
        );
        return;
    };

    // Every number of trailing NULs that still fits inside one HMAC block is
    // the same key.
    for extra in 1..=room {
        machine_store::redirect_restore_attempts(&format!("s5_h02_pad_{extra}"));
        let mut padded = id.to_vec();
        padded.resize(id.len() + extra, 0x00);
        assert_ne!(padded.as_slice(), &id[..], "the fixture must differ");

        plant(&UUID, &machine_entry(&UUID, &padded, 4, 1_700_000_000));
        assert_eq!(
            counted(&UUID),
            AttemptState {
                count: 4,
                last_fail_at: 1_700_000_000,
            },
            "H-02: {extra} trailing NUL(s) stopped being the same key, so the \
             finding is fixed and this pin must be inverted"
        );
    }

    // One byte past the block size and the key is hashed rather than padded, so
    // it is a different key and the entry is damage.
    machine_store::redirect_restore_attempts("s5_h02_past_the_block");
    let mut too_long = id.to_vec();
    too_long.resize(id.len() + room + 1, 0x00);
    plant(&UUID, &machine_entry(&UUID, &too_long, 4, 1_700_000_000));
    assert!(
        matches!(attempts::read_machine_state(&UUID), MachineState::Tampered),
        "a key past HMAC's block size must be hashed, and so must differ"
    );
}

/// **Forced.** An entry moved from one vault's name to another's is damage.
///
/// The key starts with the UUID, so the entry for vault A does not verify under
/// vault B's name. Both directions of the consequence are recorded: it stops a
/// count being *laundered* onto a vault that has none, and it means anyone who
/// can write this hive can impose the ceiling on a vault that was never
/// guessed at. The second is a denial of service against the owner's own
/// backup, and it is the same reach the design document already concedes for deleting the
/// value — see Part D of the report.
#[test]
fn an_entry_moved_to_another_vaults_name_is_damage() {
    let Some(id) = machine_id_or_skip("an entry under another vault's name") else {
        return;
    };
    machine_store::redirect_restore_attempts("s5_moved_entry");

    plant(&UUID, &machine_entry(&UUID, &id, 3, now()));
    assert_eq!(counted(&UUID).count, 3);

    // The same blob, under the other vault's name.
    let lifted = stored(&UUID);
    plant(&OTHER_UUID, &lifted);
    assert!(
        matches!(
            attempts::read_machine_state(&OTHER_UUID),
            MachineState::Tampered
        ),
        "an entry verified under a vault UUID it was not keyed to"
    );
    assert_eq!(
        attempts::read_machine_state(&OTHER_UUID).as_state().count,
        MAX_DELAY_TIER,
        "the vault it was moved onto is now priced at the ceiling"
    );
    // The vault it came from is untouched by the move.
    assert_eq!(counted(&UUID).count, 3);
}

// ── Blobs that are the right length and still not entries ────────────────────

/// **Forced.** A 44-byte blob that is not an entry is damage.
///
/// The length test in `security::attempts` walks `0`, `1`, `43`, `45` and
/// `200` — every length *except* the right one, which is the only length an
/// attacker who has read the design document would choose. All-zero, all-ones, a blob whose
/// tag is right for a different count, and a vault trailer for the same UUID
/// are each exactly 44 bytes and must each be refused.
#[test]
fn a_forty_four_byte_blob_that_is_not_an_entry_is_damage() {
    let Some(id) = machine_id_or_skip("a 44-byte non-entry") else {
        return;
    };

    let mut cases: Vec<(&str, Vec<u8>)> = vec![
        ("forty-four zero bytes", vec![0x00; COUNTER_TRAILER_LEN]),
        ("forty-four one bits", vec![0xFF; COUNTER_TRAILER_LEN]),
    ];
    // A real entry with the count field rewritten: the tag covers both fields,
    // so editing either one invalidates it.
    let mut edited = machine_entry(&UUID, &id, 9, 1_700_000_000).to_vec();
    edited[0..4].copy_from_slice(&0u32.to_le_bytes());
    cases.push(("the count rewritten under a valid tag", edited));
    let mut restamped = machine_entry(&UUID, &id, 9, 1_700_000_000).to_vec();
    restamped[4..12].copy_from_slice(&0i64.to_le_bytes());
    cases.push(("the timestamp zeroed under a valid tag", restamped));
    // The vault trailer an attacker holding the backup can write at will: the
    // UUID is in the clear in the file, so they can tag any count they like.
    cases.push((
        "a vault trailer for the same UUID",
        attempts::initial_trailer(&TrailerKey {
            vault_uuid: &UUID,
            tpm_supplement: None,
        })
        .unwrap()
        .to_vec(),
    ));

    for (index, (what, blob)) in cases.iter().enumerate() {
        machine_store::redirect_restore_attempts(&format!("s5_right_length_{index}"));
        assert_eq!(
            blob.len(),
            COUNTER_TRAILER_LEN,
            "{what}: wrong fixture length"
        );
        plant(&UUID, blob);
        assert!(
            matches!(attempts::read_machine_state(&UUID), MachineState::Tampered),
            "{what}: a 44-byte blob that is not an entry verified"
        );
    }
}

// ── The schedule, over a verified entry ───────────────────────────────────────

/// **Forced.** The machine half runs the one schedule there is, at every tier
/// boundary, and its arithmetic is total at the extremes.
///
/// "This schedule is the only one there is: both counters run it,
/// through the same `delay_secs`." A verified entry is the only way to put an
/// arbitrary count in front of it — a tampered one is pinned to the ceiling and
/// says nothing about the tiers below.
///
/// `count: u32::MAX` and `last_fail_at` at both ends of `i64` are included
/// because a counter that panics is a counter that takes the application with
/// it, and this one is read before any password is known.
#[test]
fn the_machine_half_runs_the_one_schedule_at_every_tier() {
    let Some(id) = machine_id_or_skip("the schedule over the machine half") else {
        return;
    };

    for count in [0u32, 1, 4, 5, 6, 7, 8, 100, u32::MAX] {
        machine_store::redirect_restore_attempts(&format!("s5_tier_{count}"));
        // A failure *now*, so the whole tier is still outstanding.
        let stamped = now();
        plant(&UUID, &machine_entry(&UUID, &id, count, stamped));

        let state = counted(&UUID);
        assert_eq!(state.count, count);
        let total = attempts::delay_secs(count);
        assert_eq!(
            state.remaining_delay(stamped).as_secs(),
            total,
            "count {count} does not run the one schedule"
        );
        // And the tier is spent once the clock has passed it.
        assert_eq!(
            state
                .remaining_delay(stamped.saturating_add(i64::try_from(total).unwrap()))
                .as_secs(),
            0,
            "count {count} never finishes serving its tier"
        );
    }

    // The timestamp extremes, over a tier that has a delay at all. Each is
    // stored, read back, and priced — and the three answers are deliberately
    // not the same, so they are asserted apart rather than lumped together.
    //
    // `i64::MIN`, `-1` and `0` are "no usable time was recorded": the whole
    // tier is owed. `i64::MAX` is a failure in the future, which also owes the
    // whole tier — the design document's decided behaviour, kept because clamping it to "now"
    // would let a clock moved backwards shorten a wait. `1` is a real failure
    // in 1970, whose tier was served decades ago and owes nothing: that is the
    // schedule working, not a bypass, and it is asserted so that a future
    // clamp cannot quietly turn it into a free guess either.
    for last_fail_at in [i64::MIN, -1, 0, i64::MAX] {
        machine_store::redirect_restore_attempts(&format!("s5_stamp_{last_fail_at}"));
        plant(
            &UUID,
            &machine_entry(&UUID, &id, MAX_DELAY_TIER, last_fail_at),
        );
        let state = counted(&UUID);
        assert_eq!(state.last_fail_at, last_fail_at);
        assert_eq!(
            state.remaining_delay(now()).as_secs(),
            attempts::delay_secs(MAX_DELAY_TIER),
            "last_fail_at {last_fail_at} did not owe the whole tier"
        );
    }
    machine_store::redirect_restore_attempts("s5_stamp_long_past");
    plant(&UUID, &machine_entry(&UUID, &id, MAX_DELAY_TIER, 1));
    assert_eq!(
        counted(&UUID).remaining_delay(now()).as_secs(),
        0,
        "a failure in 1970 still owes a wait, so the tier is never served"
    );

    // A count at the ceiling of the type saturates rather than wrapping to one.
    machine_store::redirect_restore_attempts("s5_saturate");
    plant(&UUID, &machine_entry(&UUID, &id, u32::MAX, now()));
    match attempts::charge_machine(&UUID) {
        MachineCharge::Persisted(state) => assert_eq!(
            state.count,
            u32::MAX,
            "a count at u32::MAX wrapped instead of saturating"
        ),
        MachineCharge::Unwritable(why) => panic!("charge refused: {why}"),
    }
}

/// **Forced.** A charge takes the count from the store, never from a local
/// tally.
///
/// The module says so — "the entry is the authority, and a second copy of the
/// backup opened in a second window must see the first one's guesses" — and the
/// existing round-trip test charges from zero, which a local `+= 1` would also
/// pass. Starting from a count this process never charged is what separates
/// them.
#[test]
fn a_charge_takes_its_count_from_the_store() {
    let Some(id) = machine_id_or_skip("a charge reading the store") else {
        return;
    };
    machine_store::redirect_restore_attempts("s5_authority");

    plant(&UUID, &machine_entry(&UUID, &id, 41, now()));
    match attempts::charge_machine(&UUID) {
        MachineCharge::Persisted(state) => assert_eq!(state.count, 42),
        MachineCharge::Unwritable(why) => panic!("charge refused: {why}"),
    }
    assert_eq!(counted(&UUID).count, 42);
}

// ── The duplication attack this feature exists for ───────────────────────────

/// **Forced.** Copies of one backup on one account are one budget, and the
/// test shows both halves of why.
///
/// This is the feature's whole claim ("ten copies used to be ten budgets
/// … ten copies are now one budget") and nothing exercised it end to end. The
/// bypass and its closure are measured in the same run, with as many copies as
/// the schedule has guesses before its ceiling (`MAX_DELAY_TIER`, sixteen since
/// 2026-12-19): after one guess against each copy, **every copy's own trailer
/// reads 1** — which is the independent budgets, still there, because the
/// trailer travels with the file — and **the machine-local entry reads the
/// number of copies**, which is what collapses them.
///
/// The prices are compared too, not just the counts, because the count is only
/// interesting through `delay_secs`: trailers of 1 are two-second waits each,
/// and one entry of sixteen is the eight-hour tier. `seed_restore_counter`
/// takes the stricter of the two, which is the second half of the defence.
#[test]
fn copies_of_one_backup_are_one_machine_local_budget() {
    const COPIES: usize = MAX_DELAY_TIER as usize;
    const BACKUP_PASS: &[u8] = b"Backup-Passw0rd!x";

    if machine_id_or_skip("the duplication attack").is_none() {
        return;
    }
    machine_store::redirect_restore_attempts("s5_ten_copies");
    let dir = scratch("s5_ten_copies");

    // One real backup, written by the one function that writes them, then
    // copied — which is the attack: `copy` is the whole cost.
    let mut payload = crate::notes::model::VaultPayload::new(1_700_000_000);
    payload
        .add_note([0x07; 16], "A note", "content", 1_700_000_000)
        .unwrap();
    let first = dir.join("backup-00.agamemlock");
    crate::backup::restore::backup_vault(
        &first,
        &payload,
        UUID,
        Some("Backup"),
        BACKUP_PASS,
        &crate::crypto::recovery_code::RecoveryCode::generate().unwrap(),
    )
    .unwrap();
    let original = std::fs::read(&first).unwrap();
    let copies: Vec<std::path::PathBuf> = (0..COPIES)
        .map(|i| {
            let path = dir.join(format!("backup-{i:02}.agamemlock"));
            std::fs::write(&path, &original).unwrap();
            path
        })
        .collect();

    let key = TrailerKey {
        vault_uuid: &UUID,
        tpm_supplement: None,
    };

    // One wrong password against each copy, charged exactly as
    // `charge_failed_restore` charges: the file's trailer, then this machine's
    // entry.
    for (i, path) in copies.iter().enumerate() {
        match attempts::charge(path, &key) {
            Charge::Persisted(state) => assert_eq!(
                state.count, 1,
                "copy {i}: the trailer is the attacker's, so it starts at one"
            ),
            other => panic!(
                "copy {i}: the trailer charge did not land: {}",
                describe(&other)
            ),
        }
        match attempts::charge_machine(&UUID) {
            MachineCharge::Persisted(state) => assert_eq!(
                state.count,
                u32::try_from(i + 1).unwrap(),
                "copy {i}: the machine-local entry is not the running total"
            ),
            MachineCharge::Unwritable(why) => panic!("copy {i}: {why}"),
        }
    }

    // The bypass, still there, in the half that travels.
    for (i, path) in copies.iter().enumerate() {
        assert_eq!(
            attempts::read_state(path, &key).unwrap().count,
            1,
            "copy {i}: the trailer should carry only its own guess"
        );
    }
    assert_eq!(
        attempts::delay_secs(1),
        2,
        "the copies would each be the cheapest tier"
    );

    // …and the half that cannot be duplicated, which prices the eleventh guess.
    let on_machine = counted(&UUID);
    assert_eq!(
        on_machine.count,
        u32::try_from(COPIES).unwrap(),
        "the copies bought a budget each"
    );
    assert_eq!(
        attempts::delay_secs(on_machine.count),
        attempts::delay_secs(MAX_DELAY_TIER),
        "a guess through each copy did not reach the top tier"
    );
    assert!(
        on_machine.remaining_delay(now()).as_secs() > 0,
        "the machine-local half imposed no wait at all"
    );

    // One more copy made *after* the lockout is no better off: the entry is
    // named by the UUID, which the copy carries.
    let one_more = dir.join(format!("backup-{COPIES:02}.agamemlock"));
    std::fs::write(&one_more, &original).unwrap();
    assert_eq!(
        attempts::read_state(&one_more, &key).unwrap().count,
        0,
        "a fresh copy carries the pristine trailer, as it must"
    );
    assert_eq!(
        counted(&UUID).count,
        u32::try_from(COPIES).unwrap(),
        "a fresh copy reset the machine-local entry"
    );

    let _ = std::fs::remove_dir_all(&dir);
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

/// **Forced.** The stricter of the two halves prices the guess, field by field,
/// in both directions.
///
/// `seed_restore_counter` takes `max` of the counts and `max` of the two
/// remaining delays rather than trusting whichever record is newer, because the
/// two record guesses the other cannot see. Taking the lower of the two is both
/// bypasses at once, so both orderings are asserted rather than the convenient
/// one.
#[test]
fn the_stricter_of_the_two_halves_prices_the_guess() {
    let Some(id) = machine_id_or_skip("the stricter of the two halves") else {
        return;
    };
    let dir = scratch("s5_stricter");
    let key = TrailerKey {
        vault_uuid: &UUID,
        tpm_supplement: None,
    };

    for (index, (in_file, on_machine)) in [(2u32, 9u32), (9, 2), (0, 7), (7, 0), (5, 5)]
        .into_iter()
        .enumerate()
    {
        machine_store::redirect_restore_attempts(&format!("s5_stricter_{index}"));
        let path = dir.join(format!("backup-{index}.agamemlock"));

        // The file half: a real container with a tagged trailer on it.
        let mut bytes = super::fixtures().a.clone();
        bytes.extend_from_slice(&attempts::initial_trailer(&key).unwrap());
        std::fs::write(&path, &bytes).unwrap();
        for _ in 0..in_file {
            assert!(matches!(
                attempts::charge(&path, &key),
                Charge::Persisted(_)
            ));
        }
        assert_eq!(attempts::read_state(&path, &key).unwrap().count, in_file);

        // Both halves are priced at one instant: the moment the file was last
        // charged, or now when it never was. `stamped` used to be read *after*
        // the charges, so on a slow runner — nine fsynced charges on
        // `windows-latest` — a second boundary could fall between the last
        // charge and the read, and the file's eight hours came out as 28 799 s
        // against an expected 28 800 (`BUG-06`). The machine half is stamped
        // with the same instant, so each delay is its tier's full length.
        let file_state = attempts::read_state(&path, &key).unwrap();
        let stamped = if in_file > 0 {
            file_state.last_fail_at
        } else {
            now()
        };

        // The machine half, planted so the two can disagree by construction.
        plant(&UUID, &machine_entry(&UUID, &id, on_machine, stamped));

        // What `seed_restore_counter` computes, written out here because that
        // function is private to `ui::main_window`.
        let machine_state = attempts::read_machine_state(&UUID).as_state();
        assert_eq!(
            file_state.count.max(machine_state.count),
            in_file.max(on_machine),
            "case {index}: the stricter count is not the one taken"
        );
        assert_eq!(
            file_state
                .remaining_delay(stamped)
                .max(machine_state.remaining_delay(stamped)),
            std::time::Duration::from_secs(attempts::delay_secs(in_file.max(on_machine))),
            "case {index}: the stricter delay is not the one taken"
        );
    }

    let _ = std::fs::remove_dir_all(&dir);
}

// ── The window between the read and the charge ───────────────────────────────

/// **Forced.** The entry deleted between a read and the charge that follows it
/// restarts the schedule at tier one.
///
/// Pinned as **observed**, not as desired. The charge re-reads the store rather
/// than trusting the count it was handed, which is right — but the consequence
/// is that a delete landing in that window is a reset, and the design document already concedes
/// that a delete is a reset because a missing value is also what a new PC looks
/// like. What this adds is the *window*: the reset does not need the attacker to
/// act between two launches, only between two statements, and the delay the
/// read had already put on screen is not what the next charge is priced from.
///
/// The second half is the one that matters and it holds: a delete landing after
/// the charge's own read loses nothing, because the charge writes the count it
/// read plus one.
#[test]
fn an_entry_deleted_between_the_read_and_the_charge_restarts_the_schedule() {
    let Some(id) = machine_id_or_skip("a delete between the read and the charge") else {
        return;
    };
    machine_store::redirect_restore_attempts("s5_delete_window");

    plant(&UUID, &machine_entry(&UUID, &id, 11, now()));
    // What the UI read, and put on screen as a ten-minute wait.
    let read_by_the_ui = counted(&UUID);
    assert_eq!(read_by_the_ui.count, 11);
    assert_eq!(attempts::delay_secs(read_by_the_ui.count), 600);

    // The delete, in the window between that read and the charge.
    machine_store::remove_restore_attempt(&entry_name(&UUID)).unwrap();

    match attempts::charge_machine(&UUID) {
        MachineCharge::Persisted(state) => assert_eq!(
            state.count, 1,
            "the charge after a delete is tier one — this is the observed \
             behaviour, and the design document's decided reset"
        ),
        MachineCharge::Unwritable(why) => panic!("charge refused: {why}"),
    }
    assert_eq!(counted(&UUID).count, 1);

    // The other half of the window, which loses nothing: the charge wrote the
    // count it read, so a delete that lands after that read is overwritten.
    machine_store::redirect_restore_attempts("s5_delete_after_read");
    plant(&UUID, &machine_entry(&UUID, &id, 11, now()));
    let charged = match attempts::charge_machine(&UUID) {
        MachineCharge::Persisted(state) => state,
        MachineCharge::Unwritable(why) => panic!("charge refused: {why}"),
    };
    assert_eq!(
        charged.count, 12,
        "the charge did not take the stored count"
    );
}

/// **Attempted** — two real threads, with the scheduler choosing.
///
/// `charge_machine` is a read-modify-write across two store operations: it
/// reads the entry, adds one, and writes the whole blob back. Nothing makes the
/// pair atomic, so two charges that both read before either writes would spend
/// two guesses for one increment.
///
/// **This is not reachable in production today, and the two reasons are
/// external to this function** — which is why they are pinned separately, by
/// [`nothing_but_the_restore_path_and_the_wipe_reach_the_machine_local_store`]
/// and by the single-instance mutex (`security::single_instance`): the counter
/// is touched only on the UI thread, and a second process cannot start. This
/// test exists to record what the mechanism does *without* those two, because
/// both are arguments rather than properties of the code here.
///
/// What is asserted is only what holds under any interleaving: the final count
/// is between one and the number of charges, and the entry is **still
/// verifiable** — never left [`MachineState::Tampered`] by a torn write, since
/// every write lands a whole blob. How many increments were lost is reported on
/// stderr rather than asserted, because asserting a race landed is how a gate
/// test becomes a flake.
#[test]
fn two_threads_charging_one_entry_leave_it_verifiable() {
    const PER_THREAD: u32 = 40;
    const THREADS: u32 = 2;

    if machine_id_or_skip("two threads on one entry").is_none() {
        return;
    }
    machine_store::redirect_restore_attempts("s5_two_threads");

    // The two other declared doors, used here for the first time and for the
    // reason they were carried: a worker that touches the counter must address
    // *this* test's store, not the unscoped one. The override is thread-local,
    // so without this each thread would charge a different entry and the test
    // would prove nothing.
    let label = machine_store::restore_attempts_override();
    assert!(
        label.is_some(),
        "the redirect must have left an override to hand to a worker"
    );

    std::thread::scope(|scope| {
        for _ in 0..THREADS {
            let label = label.clone();
            scope.spawn(move || {
                machine_store::adopt_restore_attempts_override(label);
                for _ in 0..PER_THREAD {
                    let _ = attempts::charge_machine(&UUID);
                    std::thread::yield_now();
                }
            });
        }
    });

    let total = THREADS * PER_THREAD;
    let state = counted(&UUID);
    assert!(
        state.count >= 1 && state.count <= total,
        "the count after {total} charges is {}, outside 1..={total}",
        state.count
    );
    assert!(state.last_fail_at > 0, "a charge left no timestamp behind");
    eprintln!(
        "[s5] two threads, {total} charges: the entry reads {}, so {} increment(s) \
         were lost to the read-modify-write window",
        state.count,
        total - state.count
    );
}

// ── The boundary F-02 drew, one layer out ────────────────────────────────────

/// **Forced.** `H-01` — every backup this application writes shares the live
/// vault's machine-local entry, because it carries the live vault's UUID.
///
/// Pinned as **observed**. `backup::restore::backup_vault` is handed
/// `app.vault_uuid` (`ui::main_window`, the `Job::Backup` it spawns) so that
/// "restoring it leaves the vault's identity unchanged", and the machine-local
/// entry is named by that UUID and nothing else. So the two UUIDs are equal for
/// every real backup, and the entry the Restore path charges **is** the live
/// vault's entry.
///
/// The existing gate test
/// `ui::main_window::tests::a_failed_restore_leaves_the_live_vault_alone`
/// asserts that the live vault's entry stays `Fresh` after seven failed Restore
/// attempts. That assertion is true of its fixture, which gives the backup a
/// UUID of its own, and **not** of a backup this application writes. This test
/// is the same scenario with the production keying.
///
/// **F-02's boundary is not thereby broken**, and the reason is worth stating
/// because it is not keying: the lock screen never reads the machine-local
/// store at all, so a count sitting under the live vault's UUID prices nothing
/// on the unlock path. That is an argument about the absence of a call, which is
/// exactly what the scanner below pins. See Part B of the report.
#[test]
fn finding_h01_a_backup_shares_the_live_vaults_machine_local_entry() {
    const LIVE_UUID: [u8; 16] = [0xA7; 16];
    const BACKUP_PASS: &[u8] = b"Backup-Passw0rd!x";

    if machine_id_or_skip("H-01").is_none() {
        return;
    }
    machine_store::redirect_restore_attempts("s5_h01");
    let dir = scratch("s5_h01");

    // A backup written the way the application writes one: the live vault's own
    // UUID carried through, so the vault's identity survives a restore.
    let mut payload = crate::notes::model::VaultPayload::new(1_700_000_000);
    payload
        .add_note([0x08; 16], "A note", "content", 1_700_000_000)
        .unwrap();
    let backup = dir.join("agamemlock-backup-2026-01-01.agamemlock");
    crate::backup::restore::backup_vault(
        &backup,
        &payload,
        LIVE_UUID,
        Some("Live"),
        BACKUP_PASS,
        &crate::crypto::recovery_code::RecoveryCode::generate().unwrap(),
    )
    .unwrap();

    // The UUID in the backup's header is the live vault's, read back rather
    // than assumed.
    let header = crate::vault::format::parse_header(&std::fs::read(&backup).unwrap()).unwrap();
    assert_eq!(
        header.vault_uuid, LIVE_UUID,
        "a backup no longer carries the live vault's UUID; H-01 is obsolete"
    );

    // Seven failed Restore guesses, charged to the machine half as
    // `charge_failed_restore` charges them: keyed by the picked file's UUID.
    for _ in 0..7 {
        assert!(matches!(
            attempts::charge_machine(&header.vault_uuid),
            MachineCharge::Persisted(_)
        ));
    }

    // The observation: the live vault's entry is not `Fresh`.
    assert_eq!(
        counted(&LIVE_UUID).count,
        7,
        "H-01: the entry the Restore path charged is not the live vault's"
    );

    // And the mitigation, asserted rather than assumed: the live vault's
    // *trailer* — the record the lock screen actually reads — never moved.
    let live = dir.join(crate::vault::storage::VAULT_FILE);
    std::fs::write(&live, &super::fixtures().a).unwrap();
    let live_key = TrailerKey {
        vault_uuid: &super::fixtures().uuid_a,
        tpm_supplement: None,
    };
    assert_eq!(
        attempts::read_state(&live, &live_key).unwrap(),
        AttemptState::default(),
        "the live vault's trailer moved, which would be F-02 reopened"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

/// The files that may name the machine-local Restore counter, sorted.
///
/// `attempts::read_machine_state`, `charge_machine` and `reset_machine` are the
/// only way into the store from above, and what keeps F-02's boundary intact is
/// that the unlock path never calls one — see `finding_h01_*`. A fourth file
/// reading the machine-local store is therefore the edit that would break that
/// boundary silently, and this list is what makes it loud.
///
/// Each entry, and why it is allowed to be here:
///
/// * `security/attempts.rs` — the three functions themselves, and their own
///   tests.
/// * `ui/main_window.rs` — **the only production caller.** `seed_restore_counter`
///   reads, `charge_failed_restore` charges, `clear_restore_counter` resets.
///   Nothing on the lock-screen path is among them.
/// * `security/wipe.rs` — its own tests only. The wipe reaches the store
///   through `machine_store::remove_every_restore_attempt`, which takes no
///   UUID and cannot charge.
/// * `stress/machine_counter.rs` — this file.
/// * `ui/main_window_stress.rs` — run 03's `H-03` pins, which read and clear
///   the entry around a simulated relaunch. Test-only, and a child module of
///   `ui/main_window.rs`, so it reaches the same private seeding function the
///   picker does.
///
/// `platform/machine_store.rs` is deliberately **not** here, and its absence is
/// the boundary that module's own documentation claims: it moves bytes for a
/// name and "never learns that a registry exists" in the other direction
/// either — nothing in it knows what a counter is. Its DPAPI self-tests say so
/// by naming no counter function at all.
///
/// **A test file is not waved through here**, and the list says so by naming
/// every one of them: three of the five entries are reached only by tests, and
/// each had to be added deliberately. That is the same judgement
/// `only_the_authorized_files_call_the_vault_decryptor` makes — `notes/model.rs`
/// is on its list as "a test only" — and it is what makes the scanner's answer
/// to a *new* file a review rather than a shrug.
const FILES_THAT_MAY_NAME_THE_MACHINE_COUNTER: [&str; 5] = [
    "security/attempts.rs",
    "security/wipe.rs",
    "stress/machine_counter.rs",
    "ui/main_window.rs",
    "ui/main_window_stress.rs",
];

/// Every `.rs` file under `src/`, relative to it, with `/` separators.
fn rust_sources() -> Vec<String> {
    fn walk(dir: &std::path::Path, root: &std::path::Path, out: &mut Vec<String>) {
        let entries = std::fs::read_dir(dir).expect("src/ must be readable at test time");
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, root, out);
            } else if path.extension().is_some_and(|e| e == "rs") {
                out.push(
                    path.strip_prefix(root)
                        .expect("every file walked sits under the root")
                        .to_string_lossy()
                        .replace('\\', "/"),
                );
            }
        }
    }
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut out = Vec::new();
    walk(&root, &root, &mut out);
    out.sort();
    out
}

/// Whether one source line reaches the machine-local counter.
///
/// Whole-line comments are prose about the counter, not a call to it. A mention
/// in a *trailing* comment still counts: the scanner errs towards flagging,
/// never towards missing.
fn names_the_counter(line: &str, needles: &[&str]) -> bool {
    let trimmed = line.trim_start();
    if trimmed.starts_with("//") || trimmed.starts_with("/*") || trimmed.starts_with('*') {
        return false;
    }
    needles.iter().any(|needle| line.contains(needle))
}

/// The set of files that reach the machine-local Restore counter is closed.
///
/// Read **line by line** through `str::lines()`, never as one string with a
/// newline in the needle: `.gitattributes` exempts only `vendor/**` from
/// end-of-line translation, so `src/` is checked out CRLF on Windows and a
/// needle spanning two lines would match nothing on the one platform this
/// application ships to.
///
/// The needles are built by `concat!` so that writing the list does not make the
/// scanner find itself — the same device `release.rs`'s scanners and
/// `only_the_authorized_files_call_the_vault_decryptor` use.
#[test]
fn nothing_but_the_restore_path_and_the_wipe_reach_the_machine_local_store() {
    let needles = [
        concat!("read_machine", "_state("),
        concat!("charge_", "machine("),
        concat!("reset_", "machine("),
    ];

    // The end-of-line check, before the scan that depends on it. `src/` is
    // checked out **CRLF on Windows** — `.gitattributes` exempts only
    // `vendor/**` from translation — and three scanners in this repository have
    // already been written that could never match there. `str::lines()` drops
    // the `\r`, and no needle spans a line, so this scanner reads both; that is
    // asserted rather than argued, the same way
    // `release::the_cfg_test_scanner_ignores_literals_and_reads_both_line_endings`
    // asserts it for the scanners next door.
    let probe = concat!("    let x = read_machine", "_state(&uuid);");
    for (ending, what) in [("\n", "LF"), ("\r\n", "CRLF")] {
        let source = format!("fn f() {{{ending}{probe}{ending}}}{ending}");
        assert!(
            source.lines().any(|line| names_the_counter(line, &needles)),
            "the scanner cannot see a call under {what} line endings"
        );
        assert!(
            !format!("    // {probe}{ending}")
                .lines()
                .any(|line| names_the_counter(line, &needles)),
            "the scanner reads a whole-line comment as a call under {what}"
        );
    }

    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut found: Vec<String> = rust_sources()
        .into_iter()
        .filter(|rel| {
            let source = std::fs::read_to_string(root.join(rel))
                .unwrap_or_else(|e| panic!("cannot read {rel}: {e}"));
            source.lines().any(|line| names_the_counter(line, &needles))
        })
        .collect();
    found.sort();

    let expected: Vec<String> = FILES_THAT_MAY_NAME_THE_MACHINE_COUNTER
        .iter()
        .map(|s| (*s).to_string())
        .collect();

    let unexpected: Vec<&String> = found.iter().filter(|f| !expected.contains(f)).collect();
    assert!(
        unexpected.is_empty(),
        "A new file reaches the machine-local Restore counter: {unexpected:?}.\n\
         What keeps F-02's boundary — the Restore path may not reach the live \
         vault's count — is that the unlock path never reads this store, and a \
         new caller is how that stops being true with nothing going red. Review \
         the call, then add the file to \
         `FILES_THAT_MAY_NAME_THE_MACHINE_COUNTER` with the reason.\n\
         Allowed: {expected:?}"
    );

    let missing: Vec<&String> = expected.iter().filter(|f| !found.contains(f)).collect();
    assert!(
        missing.is_empty(),
        "The allowed set lists a file that no longer reaches the machine-local \
         counter: {missing:?}. Remove it, so the list stays an exact description \
         of where the counter is read and charged."
    );
}

// ── No file, anywhere ────────────────────────────────────────────────────────

/// **Forced.** The machine-local half creates no file: not in the vault
/// directory, not beside the backup.
///
/// The claim is load-bearing rather than tidiness, and the design document and
/// `platform::machine_store`'s own module docs both make it: a file beside the
/// vault would be copied by the same `xcopy` that copies the backup — the
/// bypass being closed — and a file anywhere else would be one more thing a
/// panic wipe has to find. A directory listing before and after is the only
/// thing that can say so.
///
/// It also covers the other direction, which is the half a listing of the vault
/// folder alone would miss: the entry **survives** the vault directory being
/// emptied, because it was never in it.
#[test]
fn the_machine_local_half_creates_no_file_and_outlives_the_vault_directory() {
    if machine_id_or_skip("the no-file claim").is_none() {
        return;
    }
    // `redirect_vault_dir` redirects the machine store too, under the same
    // label, so this is one call rather than two and the order cannot matter.
    let dir = crate::platform::redirect_vault_dir("s5_no_file");
    std::fs::write(
        dir.join(crate::vault::storage::VAULT_FILE),
        &super::fixtures().a,
    )
    .unwrap();

    let backups = scratch("s5_no_file_backups");
    let backup = backups.join("backup.agamemlock");
    std::fs::write(&backup, &super::fixtures().b).unwrap();

    let vault_dir_before = snapshot(&dir);
    let backup_dir_before = snapshot(&backups);

    for _ in 0..3 {
        assert!(matches!(
            attempts::charge_machine(&UUID),
            MachineCharge::Persisted(_)
        ));
    }
    assert_eq!(counted(&UUID).count, 3);

    assert_eq!(
        snapshot(&dir),
        vault_dir_before,
        "a machine-local charge wrote into the vault directory"
    );
    assert_eq!(
        snapshot(&backups),
        backup_dir_before,
        "a machine-local charge wrote a file beside the backup"
    );

    // And it is not in the vault directory in the strongest sense: emptying
    // that directory does not reach it.
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(
        counted(&UUID).count,
        3,
        "the machine-local entry went with the vault directory, so it is a file \
         after all"
    );

    // A reset is what clears it, and that is the only thing that does.
    attempts::reset_machine(&UUID).unwrap();
    assert!(matches!(
        attempts::read_machine_state(&UUID),
        MachineState::Fresh
    ));

    let _ = std::fs::remove_dir_all(&backups);
}

// ── What the panic wipe reaches ───────────────────────────────────────────────

/// **Forced.** The panic wipe's sweep removes every entry, including entries
/// for vaults the wipe never saw a file for.
///
/// The recoverability table answers "No" for a confirmed panic wipe, and the
/// machine-local store is the one place a record of a vault survives the vault
/// — "an AgamemLock-shaped key in the Windows key store says a vault existed
/// here" is the same argument one layer over. The sweep takes no UUID, so it
/// cannot be given the wrong one; what it has to be is **exhaustive**, and that
/// is what this measures.
///
/// Ten entries under ten UUIDs, only one of which has a file anywhere. The
/// count the sweep reports is asserted as well as the emptiness, because the
/// panic wipe's whole reporting contract is that it says what it could not
/// reach rather than assuming it reached everything.
#[test]
fn the_wipes_sweep_removes_every_entry_whatever_named_it() {
    const VAULTS: u8 = 10;

    if machine_id_or_skip("the wipe's sweep").is_none() {
        return;
    }
    machine_store::redirect_restore_attempts("s5_wipe_sweep");

    let uuids: Vec<[u8; 16]> = (0..VAULTS).map(|i| [0x10 | i; 16]).collect();
    for uuid in &uuids {
        assert!(matches!(
            attempts::charge_machine(uuid),
            MachineCharge::Persisted(_)
        ));
    }
    for uuid in &uuids {
        assert_eq!(counted(uuid).count, 1);
    }

    let removal = machine_store::remove_every_restore_attempt();
    assert_eq!(
        removal.removed,
        usize::from(VAULTS),
        "the sweep did not reach every entry"
    );
    assert_eq!(removal.failed, 0, "the sweep could not remove an entry");

    for uuid in &uuids {
        assert!(
            matches!(attempts::read_machine_state(uuid), MachineState::Fresh),
            "an entry outlived the wipe's sweep"
        );
    }

    // A second sweep finds nothing and says so, so the wipe's report cannot
    // over-count what it destroyed.
    assert_eq!(
        machine_store::remove_every_restore_attempt(),
        machine_store::Removal::default()
    );

    // …and a charge after the sweep starts the schedule again at tier one,
    // which is the correct answer: there is no evidence of any attempt left.
    match attempts::charge_machine(&uuids[0]) {
        MachineCharge::Persisted(state) => assert_eq!(state.count, 1),
        MachineCharge::Unwritable(why) => panic!("charge refused: {why}"),
    }
}

/// **Forced.** The two counters cannot be made to verify as each other at any
/// count, in either direction.
///
/// The domain-separation test in `security::attempts` does this once, at
/// `count: 0`. Once is enough to catch a missing separator and not enough to
/// catch one that collides for some other count — HMAC makes that
/// vanishingly unlikely rather than impossible to have got wrong, and the
/// construction is cheap to walk. Both directions at every tier boundary, since
/// the machine key *begins with the same sixteen UUID bytes* the trailer is
/// keyed by and the vault trailer is a block an attacker holding the backup can
/// write at will.
#[test]
fn neither_counter_verifies_as_the_other_at_any_count() {
    let Some(id) = machine_id_or_skip("domain separation at every tier") else {
        return;
    };
    let trailer_key = TrailerKey {
        vault_uuid: &UUID,
        tpm_supplement: None,
    };

    for count in [0u32, 1, 4, 5, 6, 7, 8, u32::MAX] {
        machine_store::redirect_restore_attempts(&format!("s5_domains_{count}"));

        // A machine entry put where a trailer goes: the vault must read as
        // having no counter at all, which is the trailer's fail-open rule.
        let dir = scratch(&format!("s5_domains_{count}"));
        let path = dir.join("vault.agamemlock");
        let mut bytes = super::fixtures().a.clone();
        bytes.extend_from_slice(&machine_entry(&UUID, &id, count, 1_700_000_000));
        std::fs::write(&path, &bytes).unwrap();
        assert_eq!(
            attempts::read_state(&path, &trailer_key).unwrap(),
            AttemptState::default(),
            "count {count}: a machine entry verified as a vault trailer"
        );

        // The fixture is honest: the *right* block at that position does
        // verify, so what the vault refused above was the separator and not the
        // position or this file's arithmetic.
        let mut sound = super::fixtures().a.clone();
        sound.extend_from_slice(&vault_trailer(&UUID, count, 1_700_000_000));
        let sound_path = dir.join("sound.agamemlock");
        std::fs::write(&sound_path, &sound).unwrap();
        assert_eq!(
            attempts::read_state(&sound_path, &trailer_key).unwrap(),
            AttemptState {
                count,
                last_fail_at: 1_700_000_000,
            },
            "count {count}: this file's trailer encoder disagrees with the code"
        );

        // And a trailer put where a machine entry goes: damage, which is the
        // machine entry's fail-closed rule. The two rules are opposite and both
        // are correct — see `MachineState::as_state`.
        plant(&UUID, &vault_trailer(&UUID, count, 1_700_000_000));
        assert!(
            matches!(attempts::read_machine_state(&UUID), MachineState::Tampered),
            "count {count}: a vault trailer verified as a machine entry"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// **Forced.** The entry name is thirty-two lower-case hex characters for every
/// UUID, including the ones at the ends of the range.
///
/// Not cosmetic. `reg query
/// HKCU\Software\AgamemLock\RestoreAttempts /v <uuid>` as the way a user — or
/// whoever is auditing the machine — looks at the entry, and that command is
/// case-sensitive in its argument. A name that became upper-case, dashed, or
/// `{braced}` for some UUIDs would leave a documented command that does not
/// work and an entry nobody can find, with nothing failing.
#[test]
fn the_entry_name_is_thirty_two_lower_case_hex_characters_for_every_uuid() {
    let uuids = [
        [0x00u8; 16],
        [0xFFu8; 16],
        [0x0Fu8; 16],
        UUID,
        OTHER_UUID,
        // The shape a real UUID has: distinct bytes across the whole range.
        [
            0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xAA, 0xBB, 0xCC, 0xDD,
            0xEE, 0xFF,
        ],
    ];
    let mut seen: Vec<String> = Vec::new();
    for uuid in uuids {
        let name = entry_name(&uuid);
        assert_eq!(name.len(), 32, "{name} is not thirty-two characters");
        assert!(
            name.chars()
                .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c)),
            "{name} is not lower-case hex, so the design document's `reg query` would not find it"
        );
        assert!(!seen.contains(&name), "{name} names two different vaults");
        seen.push(name);
    }
    assert_eq!(
        entry_name(&[
            0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xAA, 0xBB, 0xCC, 0xDD,
            0xEE, 0xFF,
        ]),
        "00112233445566778899aabbccddeeff",
        "the name is no longer the UUID's bytes in order"
    );
}

/// **Forced, heavy.** Every single-bit flip in a stored entry is damage, and so
/// is every mutation a seeded generator can make to one.
///
/// The gate test in `security::attempts` disturbs one bit per byte position —
/// forty-four cases, `^= 0x01`. This walks all three hundred and fifty-two
/// single-bit flips and then mutates at the configured case count, so the claim
/// is about the construction rather than about the low bit of each byte.
///
/// Every outcome must be [`MachineState::Tampered`] **except** a mutation that
/// happens to reproduce the original bytes, which is not damage and is counted
/// separately; a single-bit flip never can.
#[test]
#[ignore = "heavy: a few hundred thousand HMAC verifications"]
fn heavy_every_mutation_of_a_stored_entry_is_damage() {
    use rand::{Rng, SeedableRng};

    let Some(id) = machine_id_or_skip("every mutation of an entry") else {
        return;
    };
    machine_store::redirect_restore_attempts("s5_heavy_mutations");

    let genuine = machine_entry(&UUID, &id, 3, 1_700_000_000);
    plant(&UUID, &genuine);
    assert_eq!(counted(&UUID).count, 3, "the fixture must verify first");

    // Every single-bit flip.
    for byte in 0..COUNTER_TRAILER_LEN {
        for bit in 0..8u32 {
            let mut damaged = genuine;
            damaged[byte] ^= 1u8 << bit;
            plant(&UUID, &damaged);
            assert!(
                matches!(attempts::read_machine_state(&UUID), MachineState::Tampered),
                "byte {byte}, bit {bit} flipped and the entry still verified"
            );
        }
    }

    // …and then mutations with no structure to them.
    // `StdRng` seeded by hand rather than a `proptest!` property: the
    // deterministic prelude above and the generated half belong in one test,
    // and `rand` is already a dependency where a second RNG crate would be a
    // new one. The seed is fixed, so a failure reproduces exactly.
    let cases = super::config::heavy_cases(50_000);
    let mut rng = rand::rngs::StdRng::seed_from_u64(0x5EED_0003_C0FF_EE03);
    let mut reproduced = 0u32;
    for case in 0..cases {
        let mut damaged = genuine;
        for _ in 0..rng.gen_range(1..=6) {
            let at = rng.gen_range(0..COUNTER_TRAILER_LEN);
            damaged[at] = rng.gen();
        }
        plant(&UUID, &damaged);
        if damaged == genuine {
            reproduced += 1;
            assert_eq!(
                counted(&UUID).count,
                3,
                "case {case} reproduced the original bytes, which must verify"
            );
        } else {
            assert!(
                matches!(attempts::read_machine_state(&UUID), MachineState::Tampered),
                "case {case}: a mutated entry verified"
            );
        }
    }
    eprintln!(
        "[s5] heavy mutations: {} single-bit flips and {cases} random mutations, \
         {reproduced} of which reproduced the original",
        COUNTER_TRAILER_LEN * 8
    );
}
