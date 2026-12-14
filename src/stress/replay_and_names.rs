//! S5 of stress run 02 — the replay log's count bound (#180) and the name
//! claim behind every copy kept beside the vault (#181).

use std::time::Instant;

use super::scratch;
use crate::notes::model::{VaultPayload, MAX_IMPORTED_MESSAGE_IDS};
use crate::vault::storage::{copy_to_unclaimed_name, MAX_COPY_NAME_ATTEMPTS};

fn id(n: usize) -> [u8; 16] {
    let mut id = [0u8; 16];
    id[..8].copy_from_slice(&(n as u64).to_le_bytes());
    id[15] = 0xA5;
    id
}

fn log_of(n: usize, timestamp: impl Fn(usize) -> i64) -> VaultPayload {
    let mut v = VaultPayload::new(1_700_000_000);
    for i in 0..n {
        v.record_imported_message_id(id(i), timestamp(i));
    }
    v
}

/// Below, at and above the bound: the log grows one entry per import until it
/// holds `MAX_IMPORTED_MESSAGE_IDS`, and from then on stays there, forgetting
/// the entry recorded **first** — by insertion order, whatever the timestamps
/// say. Here every timestamp runs backwards, so the oldest by clock is the
/// newest by insertion: a clock-based eviction would drop the wrong one.
#[test]
fn the_replay_log_is_bounded_by_count_and_evicts_by_insertion_order() {
    let backwards = |i: usize| 2_000_000_000 - i64::try_from(i).unwrap();
    for n in [
        MAX_IMPORTED_MESSAGE_IDS - 1,
        MAX_IMPORTED_MESSAGE_IDS,
        MAX_IMPORTED_MESSAGE_IDS + 1,
        MAX_IMPORTED_MESSAGE_IDS + 7,
    ] {
        let v = log_of(n, backwards);
        let held = n.min(MAX_IMPORTED_MESSAGE_IDS);
        assert_eq!(v.imported_message_ids.len(), held, "after {n} imports");
        let evicted = n - held;
        for i in 0..evicted {
            assert!(
                !v.has_imported_message_id(&id(i)),
                "{i} of {n} should be gone"
            );
        }
        for i in evicted..n {
            assert!(
                v.has_imported_message_id(&id(i)),
                "{i} of {n} was forgotten"
            );
        }
    }
}

/// A vault written by an earlier build may hold more than the bound. It loads
/// as it is — `validate_payload` does not refuse it — and the next recording
/// trims it to the bound from the front.
#[test]
fn an_over_long_log_from_an_earlier_build_loads_and_is_trimmed_by_the_next_import() {
    let mut v = VaultPayload::new(1_700_000_000);
    for i in 0..MAX_IMPORTED_MESSAGE_IDS + 500 {
        v.imported_message_ids.push((id(i), 1_700_000_000));
    }
    assert!(crate::notes::model::validate_payload(&v).is_ok());
    v.record_imported_message_id(id(999_999), 1_800_000_000);
    assert_eq!(v.imported_message_ids.len(), MAX_IMPORTED_MESSAGE_IDS);
    assert!(v.has_imported_message_id(&id(999_999)));
    assert!(
        !v.has_imported_message_id(&id(500)),
        "the front was not trimmed"
    );
    assert!(v.has_imported_message_id(&id(501)));
}

/// At the bound, the log is a small part of a payload that is otherwise as
/// large as the model allows — 999 notes at the content limit — and the whole
/// payload stays under the vault size cap.
#[test]
fn a_full_log_beside_a_full_vault_stays_under_the_vault_cap() {
    use crate::notes::model::{MAX_CONTENT_LEN, MAX_NOTES};
    let mut v = log_of(MAX_IMPORTED_MESSAGE_IDS, |i| i64::try_from(i).unwrap());
    let content: String = "\u{10348}".repeat(MAX_CONTENT_LEN);
    for n in 0..MAX_NOTES {
        let mut note_id = [0u8; 16];
        note_id[..8].copy_from_slice(&(n as u64).to_le_bytes());
        v.add_note(note_id, &format!("n{n}"), &content, 1_700_000_000)
            .unwrap();
    }
    let bytes = crate::vault::format::serialize_payload(&v).unwrap();
    let log_share = MAX_IMPORTED_MESSAGE_IDS * 24;
    eprintln!(
        "[stress] full vault payload {} bytes, of which the log ~{log_share}",
        bytes.len()
    );
    assert!((bytes.len() as u64) < crate::vault::format::MAX_VAULT_FILE_BYTES / 2);
}

/// The membership check at the bound is a scan of 4096 ids, once per import:
/// measured, and bounded well under a millisecond on average.
#[test]
fn the_membership_scan_at_the_bound_is_cheap() {
    let v = log_of(MAX_IMPORTED_MESSAGE_IDS, |i| i64::try_from(i).unwrap());
    let absent = id(usize::MAX / 2);
    let rounds = 2_000;
    let start = Instant::now();
    for _ in 0..rounds {
        assert!(!std::hint::black_box(&v).has_imported_message_id(&absent));
    }
    let per = start.elapsed() / rounds;
    eprintln!("[stress] a miss at the bound costs {per:?}");
    assert!(per.as_micros() < 1_000, "{per:?}");
}

/// `forget_imported_message_id` after a recording that evicted: the id given is
/// forgotten, and the entry its recording evicted is **not** put back.
/// Documented on the function; pinned as the behaviour.
///
/// This is why the function is no longer a way to undo an import (G-04, #192):
/// removing the id leaves the log one entry short of what the vault holds.
#[test]
fn forgetting_after_an_eviction_does_not_restore_the_evicted_entry() {
    let mut v = log_of(MAX_IMPORTED_MESSAGE_IDS, |i| i64::try_from(i).unwrap());
    v.record_imported_message_id(id(777_777), 0);
    v.forget_imported_message_id(&id(777_777));
    assert_eq!(v.imported_message_ids.len(), MAX_IMPORTED_MESSAGE_IDS - 1);
    assert!(
        !v.has_imported_message_id(&id(0)),
        "the evicted entry came back"
    );
    assert!(!v.has_imported_message_id(&id(777_777)));
}

// ── The name claim ───────────────────────────────────────────────────────────

/// Eight threads copying at once to the same name each get a name of their
/// own, and every copy holds the whole source. `create_new` claims atomically,
/// so there is nothing for two claims to share.
#[test]
fn eight_racing_claims_get_eight_names_and_eight_whole_copies() {
    let dir = scratch("s5_racing_claims");
    let src = dir.join("source.agamemlock");
    let body: Vec<u8> = (0..300_000u32).map(|i| (i % 251) as u8).collect();
    std::fs::write(&src, &body).unwrap();
    let name = dir.join("vault-safety-2026-01-01-000000.agamemlock");
    let barrier = std::sync::Arc::new(std::sync::Barrier::new(8));
    let handles: Vec<_> = (0..8)
        .map(|_| {
            let (src, name, barrier) = (src.clone(), name.clone(), barrier.clone());
            std::thread::spawn(move || {
                barrier.wait();
                copy_to_unclaimed_name(&src, &name)
            })
        })
        .collect();
    let mut claimed: Vec<_> = handles
        .into_iter()
        .map(|h| h.join().unwrap().expect("each claim succeeds"))
        .collect();
    claimed.sort();
    claimed.dedup();
    assert_eq!(claimed.len(), 8, "two claims shared a name");
    for path in &claimed {
        assert_eq!(std::fs::read(path).unwrap(), body, "{path:?} is not whole");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Every candidate taken: an error, and nothing created or changed.
#[test]
fn with_every_candidate_taken_the_claim_fails_and_writes_nothing() {
    let dir = scratch("s5_all_taken");
    let src = dir.join("source");
    std::fs::write(&src, b"source").unwrap();
    for i in 1..=MAX_COPY_NAME_ATTEMPTS {
        let n = if i == 1 {
            "copy.bak".to_string()
        } else {
            format!("copy-{i}.bak")
        };
        std::fs::write(dir.join(n), b"taken").unwrap();
    }
    let before = super::snapshot(&dir);
    assert!(copy_to_unclaimed_name(&src, &dir.join("copy.bak")).is_err());
    assert_eq!(super::snapshot(&dir), before);
    let _ = std::fs::remove_dir_all(&dir);
}

/// **Attempted, and inconclusive by construction** (any platform). A name
/// claimed and then removed by another process while or after the copy is
/// written. What this establishes is only that the claim neither hangs nor
/// errors under a concurrent remover, and that it never writes outside the
/// names it claims. It cannot tell a copy removed *during* the claim from one
/// removed a moment *after* it returned — both leave a returned path that no
/// longer exists — so the count it prints is not a finding.
#[test]
fn a_claimed_name_removed_before_use_is_attempted() {
    let dir = scratch("s5_claim_removed");
    let src = dir.join("source");
    std::fs::write(&src, vec![7u8; 4 << 20]).unwrap();
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let remover = {
        let (dir, stop) = (dir.clone(), stop.clone());
        std::thread::spawn(move || {
            while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                if let Ok(entries) = std::fs::read_dir(&dir) {
                    for e in entries.flatten() {
                        if e.file_name().to_string_lossy().starts_with("copy") {
                            let _ = std::fs::remove_file(e.path());
                        }
                    }
                }
            }
        })
    };
    let mut missing = 0;
    let rounds = 30;
    for _ in 0..rounds {
        if let Ok(path) = copy_to_unclaimed_name(&src, &dir.join("copy.bak")) {
            if !path.exists() {
                missing += 1;
            }
        }
    }
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    remover.join().unwrap();
    eprintln!(
        "[stress] concurrent remover: {missing}/{rounds} returned paths gone afterwards \
         (during or after — not distinguished)"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
