//! S3 — vault decode robustness: the parts that need the allocation probe or a
//! key derivation.
//!
//! The derivation-free properties of the header parser live in the existing
//! `vault::storage::tests::fuzz` module, beside the ones they extend. This file
//! holds what that module cannot: allocation bounds (the probe is only in this
//! binary's test build, and `fuzz` is also compiled into the decryptor), the
//! size gate on every path that reads a vault-format file, and the expensive
//! layer.
//!
//! # Invariants
//!
//! * No allocation is sized from a field the parser has not validated.
//! * `reject_oversized_file` refuses on metadata alone, before any read, on
//!   every path that reads a vault-format file whole.
//! * A header that **authenticates** — correct HMAC under the real key — and
//!   carries hostile fields, and a payload that **decrypts** under the real key
//!   and carries hostile structure, are both refused or decoded to a payload the
//!   model accepts, without panicking and with allocation bounded by the
//!   Argon2id arena the *header* declares plus a small multiple of the input.
//! * A container declaring a key-derivation cost outside the accepted range, or
//!   an algorithm this build does not know, is refused as a malformed container
//!   without the memory it named ever being asked for — the one property that
//!   cannot be read off a return value, since the parameters are necessarily
//!   read before the header HMAC can be verified.
//!
//! # Who can reach the expensive layer
//!
//! Only someone holding the password: the HMAC and the Poly1305 key both come
//! from it. That is not nobody. A note export (`.agamemlock`, Import) or a
//! backup (Restore) handed over **with** its password is exactly this: a file
//! authenticated by whoever made it, decoded by `decode_vault_real`.

use proptest::prelude::*;

use super::alloc_probe::largest_allocation_during;
use super::config::{heavy_cases, seeded};
use super::{fixtures, scratch, PASS};
use crate::crypto::{cipher, kdf};
use crate::notes::model::validate_payload;
use crate::security::attempts::{self, Charge, TrailerKey};
use crate::security::tpm::KeepSet;
use crate::vault::format::{self, MAX_VAULT_FILE_BYTES};
use crate::vault::storage::{
    self, decode_for_stress, reject_oversized_file, VAULT_FILE, VAULT_TMP,
};

// ── The parser allocates nothing sized from a field ───────────────────────────

fn check_parse_allocation(bytes: &[u8]) {
    let (_, largest) = largest_allocation_during(|| format::parse_header(bytes));
    // A name of at most 20 bytes, a key name of 36 and a blob of at most 512 —
    // the only things the parser copies.
    assert!(largest <= 1024, "parse_header allocated {largest} bytes");
}

proptest! {
    #![proptest_config(seeded(2_048, 0x53_01))]

    #[test]
    fn parse_header_never_allocates_from_a_field(
        mut bytes in prop::collection::vec(any::<u8>(), format::HEADER_LEN..8_192),
        ct_len in any::<u32>(),
        blob_len in any::<u16>(),
        name_len in any::<u8>(),
    ) {
        bytes[..8].copy_from_slice(format::MAGIC);
        bytes[format::off::VERSION] = format::FORMAT_VERSION;
        bytes[format::off::REAL_CT_LEN..format::off::KDF_ALGORITHM].copy_from_slice(&ct_len.to_le_bytes());
        bytes[format::off::TPM_BLOB_LEN..format::off::TPM_BLOB].copy_from_slice(&blob_len.to_le_bytes());
        bytes[format::off::NAME_LEN] = name_len;
        check_parse_allocation(&bytes);
    }
}

// ── The size gate, on every path that reads a vault-format file ───────────────

/// One named entry-point check: `true` when the entry point refused.
type Check<'a> = (&'static str, Box<dyn Fn() -> bool + 'a>);

/// A sparse file of `len` bytes: no disk space spent, and no read ever made by
/// creating it.
fn sparse(path: &std::path::Path, len: u64) {
    let f = std::fs::File::create(path).unwrap();
    f.set_len(len).unwrap();
}

/// One past the cap, at every production entry point that reads a
/// vault-format file whole: each refuses, and none allocates more than a few
/// kilobytes deciding to — which it could not do had it read the file.
///
/// The three pickers in the UI (`cmd_restore`, `cmd_import`, the command-line
/// `.agasec` route) call `reject_oversized_file` themselves before
/// `std::fs::read`; every other path reads through `read_vault_bytes_at` or
/// `attempts`' own gate, which are what is driven here. The one production
/// `fs::read` that is not gated reads a system font (`app::system_fallback_font`)
/// and is out of scope.
#[test]
fn every_vault_read_path_refuses_past_the_cap_on_metadata_alone() {
    let dir = crate::platform::redirect_vault_dir("stress_s3_oversized");
    let live = dir.join(VAULT_FILE);
    sparse(&live, MAX_VAULT_FILE_BYTES + 1);
    let key = TrailerKey {
        vault_uuid: &fixtures().uuid_a,
        tpm_supplement: None,
    };

    let checks: Vec<Check<'_>> = vec![
        (
            "reject_oversized_file",
            Box::new(|| reject_oversized_file(&live).is_err()),
        ),
        (
            "read_vault_bytes",
            Box::new(|| storage::read_vault_bytes().is_err()),
        ),
        (
            "read_vault_bytes_at",
            Box::new(|| storage::read_vault_bytes_at(&live).is_err()),
        ),
        (
            "attempts::read_state",
            Box::new(|| attempts::read_state(&live, &key).is_err()),
        ),
        (
            "attempts::charge",
            Box::new(|| matches!(attempts::charge(&live, &key), Charge::Unwritable(_))),
        ),
        (
            "tpm_keys_in_use",
            Box::new(|| matches!(storage::tpm_keys_in_use(), KeepSet::Incomplete(_))),
        ),
        (
            "recover_interrupted_save (oversized live, no temp)",
            Box::new(|| crate::vault::recovery::recover_interrupted_save().is_none()),
        ),
    ];
    for (what, check) in checks {
        let (refused, largest) = largest_allocation_during(check);
        assert!(refused, "{what} did not refuse an oversized vault");
        assert!(
            largest < 64 * 1024,
            "{what} allocated {largest} bytes deciding"
        );
    }
    assert_eq!(
        std::fs::metadata(&live).unwrap().len(),
        MAX_VAULT_FILE_BYTES + 1,
        "the file was changed"
    );

    // An oversized temp file is never judged complete, so never promoted.
    std::fs::remove_file(&live).unwrap();
    sparse(&dir.join(VAULT_TMP), MAX_VAULT_FILE_BYTES + 1);
    let (outcome, largest) =
        largest_allocation_during(crate::vault::recovery::recover_interrupted_save);
    assert!(outcome.is_none());
    assert!(
        largest < 64 * 1024,
        "recovery allocated {largest} bytes judging an oversized temp file"
    );
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// Exactly at the cap is allowed through; one byte past is not.
#[test]
fn the_size_gate_boundary_is_exact() {
    let dir = scratch("s3_gate_boundary");
    let at = dir.join("at.agamemlock");
    let past = dir.join("past.agamemlock");
    sparse(&at, MAX_VAULT_FILE_BYTES);
    sparse(&past, MAX_VAULT_FILE_BYTES + 1);
    assert!(reject_oversized_file(&at).is_ok());
    assert!(reject_oversized_file(&past).is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

// ── The expensive layer ───────────────────────────────────────────────────────

/// The allocation a decode may make: the Argon2id arena, plus a small multiple
/// of the input. Anything past this was sized by a field.
///
/// The arena is `KdfParams::DEFAULT`'s, because every fixture here is written at
/// the default profile. It is not a global constant any more — a container
/// carries its own cost — which is why the cases that declare *another* cost
/// assert against the figure they declared rather than against this bound.
fn decode_bound(input_len: usize) -> usize {
    kdf::KdfParams::DEFAULT.memory_bytes() + 2 * input_len + 2 * 1024 * 1024
}

/// The fixture vault's own subkeys, derived once for the whole binary: the
/// cases below need them to write headers and payloads that authenticate.
fn fixture_subkeys() -> &'static ([u8; 32], [u8; 32], [u8; 32]) {
    static KEYS: std::sync::OnceLock<([u8; 32], [u8; 32], [u8; 32])> = std::sync::OnceLock::new();
    KEYS.get_or_init(|| {
        let h = format::parse_header(&fixtures().a).unwrap();
        let session = kdf::SessionKey::for_salt(PASS, h.real_salt, &h.kdf).unwrap();
        let (enc, mac) = session.subkeys().unwrap();
        let mut e = [0u8; 32];
        e.copy_from_slice(&enc[..]);
        let mut m = [0u8; 32];
        m.copy_from_slice(&mac[..]);
        (e, m, h.real_salt)
    })
}

/// Re-signs `bytes`' header under the fixture's real HMAC key.
fn re_mac(bytes: &mut [u8]) {
    use hmac::{Hmac, Mac};
    let (_, mac_key, _) = fixture_subkeys();
    let mut mac = Hmac::<sha2::Sha256>::new_from_slice(mac_key).unwrap();
    mac.update(&bytes[..format::off::HMAC]);
    let tag = mac.finalize().into_bytes();
    bytes[format::off::HMAC..format::HEADER_LEN].copy_from_slice(&tag);
}

/// A fixture-keyed container around an arbitrary plaintext payload: encrypted
/// under the fixture's real key, header built and HMAC'd under its real MAC key.
fn authenticated_container(plaintext: &[u8]) -> Vec<u8> {
    let (enc, mac_key, salt) = fixture_subkeys();
    let (nonce, ct) = cipher::encrypt(enc, plaintext).unwrap();
    let header = format::build_header(
        &format::HeaderFields {
            vault_uuid: &fixtures().uuid_a,
            vault_name: Some("StressA"),
            real_salt: salt,
            real_nonce: &nonce,
            real_ct_len: ct.len(),
            kdf: kdf::KdfParams::DEFAULT,
            recovery_code_required: false,
            tpm: None,
        },
        mac_key,
    )
    .unwrap();
    let mut v = header.to_vec();
    v.extend_from_slice(&ct);
    v
}

/// The whole decode of `bytes`, bounded and checked.
fn check_decode(bytes: &[u8]) {
    let (result, largest) = largest_allocation_during(|| decode_for_stress(PASS, bytes));
    assert!(
        largest <= decode_bound(bytes.len()),
        "decode_for_stress allocated {largest} bytes on a {}-byte input",
        bytes.len()
    );
    if let Ok(crate::vault::storage::UnlockResult::Real { payload, .. }) = &result {
        assert!(
            validate_payload(payload).is_ok(),
            "a decoded payload breaks the model limits"
        );
    }
}

// ── The declared key-derivation cost is never allocated on a file's word ─────

/// A hostile file's declared Argon2id memory cost is refused before anything is
/// allocated for it.
///
/// SECURITY — why this needs the probe. The key-derivation parameters are read
/// before the header HMAC can be verified: verifying it needs a key, and
/// deriving that key needs the parameters. So a hostile container gets to name a
/// memory cost before anything has authenticated it, and "that cost is never
/// allocated" is not observable from a return value — on a platform that
/// overcommits, a reservation of 4 TiB simply succeeds, and on one that does not,
/// the release profile's `panic = "abort"` turns the failure into a process that
/// vanishes. The property is therefore measured.
///
/// Three things are asserted per case, and each is a different failure:
///
/// * the decode allocates no more than an **honest** default-profile decode
///   would, so nothing was sized from the declared figure;
/// * the answer is `Malformed`, which is the category that charges the
///   failed-attempt throttle nothing — reporting it as `Auth` would let a file
///   like this walk a user's working vault into an eight-hour lockout for a
///   password that was never wrong;
/// * and, stated separately because it is the whole point, the largest
///   allocation is nowhere near the figure the file declared.
#[test]
fn a_declared_cost_outside_the_range_is_refused_before_it_is_allocated() {
    // Each case names a figure far past `MAX_M_COST`, so "less than declared" is
    // a meaningful statement rather than one the honest bound satisfies anyway.
    let declared: [u32; 4] = [
        kdf::KdfParams::MAX_M_COST + 1,
        4 * 1024 * 1024,  // 4 GiB
        64 * 1024 * 1024, // 64 GiB
        u32::MAX,         // ~4 TiB
    ];
    for m_cost in declared {
        let mut bytes = fixtures().a.clone();
        bytes[format::off::KDF_M_COST..format::off::KDF_T_COST]
            .copy_from_slice(&m_cost.to_le_bytes());
        // Re-signed under the fixture's real MAC key, so the refusal is the
        // range check rather than a header that simply would not verify. (A
        // real attacker could not produce this signature — which is the point of
        // the HMAC — but a test that relied on that would be testing the HMAC,
        // not the bound.)
        re_mac(&mut bytes);

        let (result, largest) = largest_allocation_during(|| decode_for_stress(PASS, &bytes));

        assert_eq!(
            result.err(),
            Some(crate::vault::error::UnlockFailure::Malformed),
            "a declared m_cost of {m_cost} KiB was not refused as malformed"
        );
        assert!(
            largest <= decode_bound(bytes.len()),
            "a declared m_cost of {m_cost} KiB led to a {largest}-byte allocation"
        );
        assert!(
            largest < m_cost as usize * 1024,
            "a declared m_cost of {m_cost} KiB was allocated: {largest} bytes"
        );
        // Nothing even the size of the *honest* arena: the file was refused
        // before a derivation was reached at all.
        assert!(
            largest < kdf::KdfParams::DEFAULT.memory_bytes(),
            "a refused container still paid for an Argon2id arena: {largest} bytes"
        );
    }
}

/// The same, for a time cost and a parallelism past their ceilings, and for an
/// algorithm byte this build does not know.
///
/// A time cost is a wall-clock denial of service rather than a memory one, so
/// the probe cannot see it; what is asserted is that it never reaches a
/// derivation — which the allocation bound does state, since a derivation that
/// ran would have taken the arena.
#[test]
fn an_out_of_range_cost_or_unknown_algorithm_never_reaches_a_derivation() {
    let mut cases: Vec<(&str, Vec<u8>)> = Vec::new();
    for (label, at, value) in [
        ("t_cost = 0", format::off::KDF_T_COST, 0u32),
        (
            "t_cost past the ceiling",
            format::off::KDF_T_COST,
            kdf::KdfParams::MAX_T_COST + 1,
        ),
        ("t_cost = u32::MAX", format::off::KDF_T_COST, u32::MAX),
        ("p_cost = 0", format::off::KDF_P_COST, 0),
        (
            "p_cost past the ceiling",
            format::off::KDF_P_COST,
            kdf::KdfParams::MAX_P_COST + 1,
        ),
        ("p_cost = u32::MAX", format::off::KDF_P_COST, u32::MAX),
        (
            "m_cost below the floor",
            format::off::KDF_M_COST,
            kdf::KdfParams::MIN_M_COST - 1,
        ),
    ] {
        let mut bytes = fixtures().a.clone();
        bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
        re_mac(&mut bytes);
        cases.push((label, bytes));
    }
    for (label, id) in [
        ("algorithm 0x00", 0x00u8),
        ("algorithm 0x02", 0x02),
        ("algorithm 0xFF", 0xFF),
    ] {
        let mut bytes = fixtures().a.clone();
        bytes[format::off::KDF_ALGORITHM] = id;
        re_mac(&mut bytes);
        cases.push((label, bytes));
    }
    // The recovery-code flag is carried and validated in this phase, so an
    // illegal value belongs in the same list.
    for (label, byte) in [("recovery flag 0x02", 0x02u8), ("recovery flag 0xFF", 0xFF)] {
        let mut bytes = fixtures().a.clone();
        bytes[format::off::RECOVERY_CODE_REQUIRED] = byte;
        re_mac(&mut bytes);
        cases.push((label, bytes));
    }

    for (label, bytes) in cases {
        let (result, largest) = largest_allocation_during(|| decode_for_stress(PASS, &bytes));
        assert_eq!(
            result.err(),
            Some(crate::vault::error::UnlockFailure::Malformed),
            "{label} was not refused as malformed"
        );
        assert!(
            largest < kdf::KdfParams::DEFAULT.memory_bytes(),
            "{label} reached a derivation: {largest} bytes allocated"
        );
    }

    // The unmodified fixture still opens, so the cases above are about the
    // fields they edit and not about `re_mac`.
    assert!(decode_for_stress(PASS, &fixtures().a).is_ok());
}

/// An in-range, non-default cost is honoured rather than merely tolerated: the
/// container decodes, and the derivation it pays for is the one the *file* names.
///
/// The arena is the observable: at `MIN_M_COST` the decode allocates a 64 MiB
/// block, nothing like the default profile's 256 MiB. A build that read the
/// parameters and then derived under its own default would both fail to open the
/// file and show the larger arena here.
#[test]
fn an_in_range_non_default_cost_is_the_cost_actually_paid() {
    let params = kdf::KdfParams {
        algorithm: kdf::KdfAlgorithm::Argon2id,
        m_cost: kdf::KdfParams::MIN_M_COST,
        t_cost: 1,
        p_cost: 1,
    };
    let mut payload = crate::notes::model::VaultPayload::new(1_700_000_000);
    payload
        .add_note([0x3C; 16], "Cheap", "derived at 64 MiB", 1_700_000_000)
        .expect("fixture note");
    let key = kdf::SessionKey::for_salt(PASS, [0x3Cu8; 32], &params).unwrap();
    let bytes = storage::encode_vault(
        &key,
        &payload,
        &storage::EncodeOptions::plain([0x3C; 16], Some("Cheap")),
    )
    .expect("a non-default profile encodes");

    assert_eq!(format::parse_header(&bytes).unwrap().kdf, params);

    let (result, largest) = largest_allocation_during(|| decode_for_stress(PASS, &bytes));
    assert!(result.is_ok(), "a non-default-cost container did not open");
    assert!(
        largest >= params.memory_bytes(),
        "the 64 MiB arena the file names was never allocated: {largest} bytes"
    );
    assert!(
        largest < kdf::KdfParams::DEFAULT.memory_bytes(),
        "the decode paid the default profile's 256 MiB for a file that names \
         64 MiB: {largest} bytes"
    );
}

/// The hostile values a length prefix can take.
fn hostile_u64() -> impl Strategy<Value = u64> {
    prop_oneof![
        Just(0u64),
        Just(1),
        Just(999),
        Just(1_000),
        Just(u64::from(u32::MAX)),
        Just(u64::MAX),
        Just(format::MAX_PAYLOAD_BYTES),
        any::<u64>(),
    ]
}

/// A real payload with eight bytes overwritten by a hostile `u64` — at offset 17
/// (the notes vector's length prefix, after `version`, `created_at` and
/// `modified_at`) or anywhere else.
fn hostile_payload(offset: Option<usize>, value: u64) -> Vec<u8> {
    let mut payload = crate::notes::model::VaultPayload::new(1_700_000_000);
    payload.add_note([1; 16], "One", "first", 1).unwrap();
    payload.add_note([2; 16], "Two", "second", 1).unwrap();
    let mut bytes = format::serialize_payload(&payload).unwrap();
    let at = offset.unwrap_or(17).min(bytes.len().saturating_sub(8));
    bytes[at..at + 8].copy_from_slice(&value.to_le_bytes());
    bytes
}

// The cheap half of the expensive layer: `deserialize_payload` and
// `validate_payload` — what `decode_vault` runs after decryption — at high case
// counts, with no derivation.
proptest! {
    #![proptest_config(seeded(2_048, 0x53_02))]

    #[test]
    fn hostile_decrypted_payloads_are_bounded(
        offset in prop::option::of(0usize..400),
        value in hostile_u64(),
        version in prop_oneof![Just(None), (0u8..=6).prop_map(Some)],
    ) {
        let mut bytes = hostile_payload(offset, value);
        if let Some(v) = version {
            bytes[0] = v;
        }
        let (result, largest) = largest_allocation_during(|| format::deserialize_payload(&bytes));
        prop_assert!(
            largest <= 2 * bytes.len() + 2 * 1024 * 1024,
            "deserialize_payload allocated {} bytes on {}", largest, bytes.len()
        );
        if let Ok(payload) = result {
            let _ = validate_payload(&payload);
        }
    }
}

fn check_authenticated_header(ct_len: Option<u32>, blob_len: Option<u16>, name_len: Option<u8>) {
    let mut bytes = fixtures().a.clone();
    if let Some(n) = ct_len {
        bytes[format::off::REAL_CT_LEN..format::off::KDF_ALGORITHM]
            .copy_from_slice(&n.to_le_bytes());
    }
    if let Some(n) = blob_len {
        bytes[format::off::TPM_KEY_NAME..format::off::TPM_KEY_NAME + 36]
            .copy_from_slice(b"12345678-1234-1234-1234-123456789abc");
        bytes[format::off::TPM_BLOB_LEN..format::off::TPM_BLOB].copy_from_slice(&n.to_le_bytes());
    }
    if let Some(n) = name_len {
        bytes[format::off::NAME_LEN] = n;
    }
    re_mac(&mut bytes);
    check_decode(&bytes);
}

proptest! {
    // Each case is one Argon2id derivation (~0.6 s optimised, per
    // `profile.test.package.argon2`). Eight, deliberately.
    #![proptest_config(seeded(8, 0x53_03))]

    #[test]
    fn authenticated_hostile_headers_decode_safely(
        ct_len in prop::option::of(prop_oneof![Just(0u32), Just(16), Just(u32::MAX), any::<u32>()]),
        blob_len in prop::option::of(prop_oneof![Just(1u16), Just(512), Just(513), any::<u16>()]),
        name_len in prop::option::of(prop_oneof![Just(0u8), Just(20), Just(21), any::<u8>()]),
    ) {
        check_authenticated_header(ct_len, blob_len, name_len);
    }

    #[test]
    fn authenticated_hostile_payloads_decode_safely(
        offset in prop::option::of(0usize..400),
        value in hostile_u64(),
    ) {
        check_decode(&authenticated_container(&hostile_payload(offset, value)));
    }
}

proptest! {
    #![proptest_config(seeded(heavy_cases(256), 0x53_03))]

    #[test]
    #[ignore = "heavy tier: 256 Argon2id derivations, several minutes; run by hand with --ignored heavy_"]
    fn heavy_authenticated_hostile_headers_decode_safely(
        ct_len in prop::option::of(prop_oneof![Just(0u32), Just(16), Just(u32::MAX), any::<u32>()]),
        blob_len in prop::option::of(prop_oneof![Just(1u16), Just(512), Just(513), any::<u16>()]),
        name_len in prop::option::of(prop_oneof![Just(0u8), Just(20), Just(21), any::<u8>()]),
    ) {
        check_authenticated_header(ct_len, blob_len, name_len);
    }

    #[test]
    #[ignore = "heavy tier: 256 Argon2id derivations, several minutes; run by hand with --ignored heavy_"]
    fn heavy_authenticated_hostile_payloads_decode_safely(
        offset in prop::option::of(0usize..400),
        value in hostile_u64(),
    ) {
        check_decode(&authenticated_container(&hostile_payload(offset, value)));
    }
}

proptest! {
    #![proptest_config(seeded(heavy_cases(200_000), 0x53_02))]

    #[test]
    #[ignore = "heavy tier: ~200k payloads, a minute or two; run by hand with --ignored heavy_"]
    fn heavy_hostile_decrypted_payloads_are_bounded(
        offset in prop::option::of(0usize..400),
        value in hostile_u64(),
        version in prop_oneof![Just(None), (0u8..=6).prop_map(Some)],
    ) {
        let mut bytes = hostile_payload(offset, value);
        if let Some(v) = version {
            bytes[0] = v;
        }
        let (_, largest) = largest_allocation_during(|| format::deserialize_payload(&bytes));
        prop_assert!(largest <= 2 * bytes.len() + 2 * 1024 * 1024);
    }
}

/// The authenticated-container builder is sound: an honest payload built this
/// way opens, so the hostile cases above are measuring their hostility rather
/// than a broken fixture.
#[test]
fn the_authenticated_container_builder_is_sound() {
    let payload = crate::notes::model::VaultPayload::new(1_700_000_000);
    let bytes = authenticated_container(&format::serialize_payload(&payload).unwrap());
    assert!(decode_for_stress(PASS, &bytes).is_ok());
    let mut tampered = fixtures().a.clone();
    tampered[format::off::NAME_LEN] = 3; // "Str" — still a valid name
    re_mac(&mut tampered);
    assert!(
        decode_for_stress(PASS, &tampered).is_ok(),
        "re_mac must produce a header that verifies"
    );
}
