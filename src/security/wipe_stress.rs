//! S2 — the panic wipe against what its confirmation promises.
//!
//! Test-only: a child of `security::wipe`, declared `#[cfg(test)]`, so it can
//! call `wipe_vault_files`, `tpm_key_name_of`, `live_vault_tpm_key_name`,
//! `tpm_key_names_to_delete` and `destroy_files_then_key`
//! directly. The existing tests in `wipe.rs` already establish that every file
//! class the scan knows is destroyed and that one undeletable file does not
//! spare the rest; nothing here repeats them.
//!
//! # Invariant
//!
//! The first confirmation says every vault file in the vault folder is
//! destroyed and deleted, whatever it is called, and other files are left
//! alone — each overwritten three times, "a huge one, only what unlocks it".
//! The design document's recoverability table says the same at length, and of the
//! vault's TPM key: "an AgamemLock-shaped key in the Windows key store says a
//! vault existed here".
//!
//! That clause about a huge file is the overwrite policy: a file over the
//! 128 MiB vault cap has its header — the salt, the nonce and the sealed TPM
//! key material — overwritten three times and is then deleted, rather than
//! being written over end to end. See `wipe::destroy_contents`, and the section
//! "The overwrite policy above the vault cap" below.
//!
//! # What the attacker controls
//!
//! For F-03 and F-04, nothing but ordinary use of the application. For F-08, a
//! local user who can write the vault directory.

use super::*;
use crate::stress::{fixtures, PASS};
use crate::vault::format::off;
use crate::vault::storage::{decode_for_stress, VAULT_FILE};

/// Header bytes naming a TPM key, as a bound vault's header does. The header
/// HMAC is left as it was, so it no longer verifies — which `parse_header`, and
/// so everything that reads a key name, does not check.
fn naming_tpm_key(bytes: &[u8], key_name: &str) -> Vec<u8> {
    let mut v = bytes.to_vec();
    v[off::TPM_KEY_NAME..off::TPM_KEY_NAME + key_name.len()].copy_from_slice(key_name.as_bytes());
    v[off::TPM_BLOB_LEN..off::TPM_BLOB].copy_from_slice(&256u16.to_le_bytes());
    v
}

/// F-03 (UI) — **fixed**. A complete vault saved into the vault folder under
/// any other name used to survive a confirmed wipe: the scan matched four
/// filename patterns (`backup::restore::is_vault_content_file`), not "vault
/// content". **Settings → Data → [Backup vault]** asks where to save and the
/// vault folder is a place a user can pick; so is a copy made by hand.
///
/// What it guarantees now: every file in the vault folder whose header is an
/// AgamemLock container is destroyed whatever it is called — the three names
/// below are the fixture the finding was reported with — and nothing is left
/// that opens. The existing test that leaves `unrelated.txt` alone still
/// passes: files that are not vaults are not touched.
#[test]
fn finding_f03_a_vault_saved_under_another_name_in_the_folder_survives_the_wipe() {
    let dir = crate::platform::redirect_vault_dir("stress_wipe_f06");
    std::fs::write(dir.join(VAULT_FILE), &fixtures().a).unwrap();
    let survivors = [
        // What the backup flow names a backup, saved into this folder.
        "agamemlock-backup-2026-09-22.agamemlock",
        // A copy made by hand in Explorer.
        "vault - Copy.agamemlock",
        "vault.agamemlock.bak",
    ];
    for name in survivors {
        std::fs::write(dir.join(name), &fixtures().b).unwrap();
    }
    // Before the wipe the fixture really is a vault that opens.
    let before = std::fs::read(dir.join(survivors[0])).unwrap();
    assert!(decode_for_stress(PASS, &before).is_ok());

    wipe_vault_files();

    assert!(
        !dir.join(VAULT_FILE).exists(),
        "the live vault must be destroyed"
    );
    for name in survivors {
        assert!(
            !dir.join(name).exists(),
            "F-03: {name}, a complete vault in the vault folder, survived the wipe"
        );
    }
    // And there is nothing left to open.
    assert!(
        std::fs::read(dir.join(survivors[0])).is_err(),
        "F-03: a vault saved under another name is still there to open"
    );
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// A `vault-unreadable-<ts>.bak` that **does** hold vault contents is destroyed
/// by a confirmed wipe.
///
/// The documentation for that name used to say the file is not decryptable, and
/// G-09 was one way it could be a complete vault anyway — recovery copied
/// whatever was at the live path rather than the file it had diagnosed. That is
/// fixed, and the claim is still wrong: a file recovery finds unreadable is one
/// whose *header* this build cannot parse, and a header damaged in its first bytes
/// leaves the encrypted body behind it whole. So the documents now say what the
/// file is — a copy of something that would not open, which may still hold vault
/// contents — and the sentence they lean on instead is this one: whatever it
/// holds, the wipe destroys it.
///
/// Asserted directly rather than by the name being in a list. The existing tests
/// already put a vault under this name and check it is gone; what this adds is
/// the precondition stated out loud — the file opens with the password before the
/// wipe — so that the test fails if the wipe's reach ever stops covering it, and
/// the documentation change has something under it.
#[test]
fn an_unreadable_copy_that_holds_a_vault_is_still_destroyed() {
    let dir = crate::platform::redirect_vault_dir("s4_unreadable_copy_holds_a_vault");
    std::fs::write(dir.join(VAULT_FILE), &fixtures().a).unwrap();

    // A vault under the name the documents describe: what a recovery of a vault
    // whose header alone was damaged preserves.
    let bak = dir.join(format!(
        "{}2026-09-27-101010{}",
        crate::vault::recovery::UNREADABLE_PREFIX,
        crate::vault::recovery::UNREADABLE_SUFFIX
    ));
    std::fs::write(&bak, &fixtures().b).unwrap();
    assert!(
        decode_for_stress(PASS, &std::fs::read(&bak).unwrap()).is_ok(),
        "the fixture must really be a vault this password opens"
    );
    // …and Settings offers it for deletion under that name, unchanged.
    assert!(crate::backup::restore::leftover_vault_files_in(&dir).contains(&bak));

    wipe_vault_files();

    assert!(
        !bak.exists(),
        "a copy named unreadable that held a vault survived the wipe"
    );
    assert!(
        std::fs::read(&bak).is_err(),
        "there is still something to open"
    );
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

thread_local! {
    /// The key names a test deleter was asked about, in order.
    static ASKED: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// A deleter that records the name it was asked to delete and succeeds.
#[allow(clippy::unnecessary_wraps)] // signature must match `tpm::delete_tpm_key`
fn record(key_name: &str) -> Result<(), crate::security::tpm::TpmError> {
    ASKED.with(|asked| asked.borrow_mut().push(key_name.to_owned()));
    Ok(())
}

/// F-04 (UI) — **fixed**, and restated rather than inverted.
///
/// The defect: the wipe deleted one TPM key, the one the **live** vault's header
/// names. A restore over a bound vault leaves the bound vault behind as a
/// safety copy — naming its key — and puts an unbound vault at the live path.
/// The wipe destroyed the safety copy and never learned the key's name, so the
/// key survived in the store: the "AgamemLock-shaped key … says a vault existed
/// here" that the design document says the wipe removes.
///
/// The old pin asserted `live_vault_tpm_key_name()` was `None` here. That is
/// still true — the live vault is unbound — and the wipe no longer asks that
/// function, so inverting it would pin the wrong layer. What this pin now
/// guarantees is that **the safety copy's key name reaches the deletion step**:
/// the survey the wipe asks (`tpm_key_names_to_delete`) returns it, and
/// `destroy_files_then_key` hands it to the deleter after the files are gone.
///
/// Layer: no TPM. The deleter is a recorder; whether the real one deletes the
/// key is `delete_tpm_key`'s business, and it refuses anything it cannot prove
/// is AgamemLock's.
#[test]
fn finding_f04_a_safety_copys_tpm_key_is_never_named_to_the_wipe() {
    let dir = crate::platform::redirect_vault_dir("stress_wipe_f08");
    let key = "0f0f0f0f-1111-2222-3333-444444444444";
    std::fs::write(dir.join(VAULT_FILE), &fixtures().a).unwrap(); // unbound, after the restore
    let safety = dir.join("vault-safety-2026-01-01-000000.agamemlock");
    std::fs::write(&safety, naming_tpm_key(&fixtures().a, key)).unwrap();

    assert_eq!(
        tpm_key_name_of(&safety).as_deref(),
        Some(key),
        "the safety copy names its key"
    );

    // F-04: the wipe's survey names the safety copy's key…
    let survey = tpm_key_names_to_delete();
    assert!(
        survey.names.contains(key),
        "F-04: the safety copy's key is never named to the wipe"
    );

    // …and it reaches the deletion step, after the files are destroyed.
    ASKED.with(|asked| asked.borrow_mut().clear());
    destroy_files_then_key(survey.names, record);
    assert!(
        ASKED.with(|asked| asked.borrow().iter().any(|k| k == key)),
        "F-04: the safety copy's key never reached the deletion step"
    );
    assert!(!safety.exists(), "the safety copy itself is destroyed");

    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// F-08 (LOCAL) — **fixed**, and restated rather than inverted.
///
/// The defect: the key the wipe deletes is read from the live header
/// **without** verifying its HMAC, and `execute_vault_wipe` passed it straight
/// to `tpm::delete_tpm_key`, which checked nothing about whose key it was. A
/// user who could write the vault directory could name any UUID-shaped key in
/// the current user's store, and the owner's next panic wipe deleted it.
///
/// What was fixed is the deletion, not the reading. `live_vault_tpm_key_name`
/// still reads the name from an unauthenticated header — changing which
/// headers are consulted is F-04's business — so the first assertion below
/// still holds and is kept as the fixture's precondition. What this pin now
/// guarantees is that **naming a key is no longer enough to destroy it**:
///
/// 1. The UUID a forged header supplies is a *vault key id*. `delete_tpm_key`
///    prefixes it, and the deletion gate owns only the prefixed form — so the
///    bare UUID the header actually names is refused with `NotOwned`, and the
///    name AgamemLock does open is one that exists only if AgamemLock created
///    it.
/// 2. `delete_tpm_key` consults that gate before `NCryptDeleteKey`, and returns
///    on refusal.
///
/// The gate's evidence used to be a custom `AppTag` property read off the open
/// key handle. It was replaced by the key's own name because the property was
/// not readable on the Microsoft Platform Crypto Provider: the gate answered
/// "not ours" for every key, including AgamemLock's own. A name cannot fail
/// that way — `delete_tpm_key` builds it — and the F-08 defence does not weaken
/// in the swap, because what the forged header controls is still only the UUID
/// and never the prefix.
///
/// Layer: no TPM. (1) is the pure gate; (2) is read off `tpm.rs`, because the
/// deleting half is Windows FFI. Neither proves the store behaves as assumed —
/// the ignored `tpm::tests::delete_tpm_key_leaves_a_key_it_did_not_name_alone` does,
/// on hardware.
#[test]
fn finding_f08_the_wipe_names_a_key_from_an_unauthenticated_header() {
    use crate::security::tpm::{
        deletion_permitted, store_name, vault_key_id_from_store_name, TpmError,
    };

    let dir = crate::platform::redirect_vault_dir("stress_wipe_f09");
    let foreign = "8badf00d-aaaa-bbbb-cccc-ddddeeeeffff";
    let forged = naming_tpm_key(&fixtures().a, foreign);
    std::fs::write(dir.join(VAULT_FILE), &forged).unwrap();

    // The header no longer authenticates under the vault's own key…
    assert!(decode_for_stress(PASS, &forged).is_err());
    // …and still names the key the wipe will ask to delete. Unchanged by the
    // fix, and not what the finding is about any more.
    assert_eq!(live_vault_tpm_key_name().as_deref(), Some(foreign));

    // F-08: naming is not enough. The UUID the forged header supplies is the
    // bare name another application's key carries, and the deletion gate owns
    // only `AgamemLock-<uuid>` — so the forged name is refused.
    assert!(
        matches!(deletion_permitted(foreign), Err(TpmError::NotOwned)),
        "F-08: the bare name the forged header gives would be deleted"
    );
    // …and the name AgamemLock *does* reach for is one only AgamemLock creates,
    // so the forged UUID cannot be aimed at a key the header's author does not
    // already own.
    assert!(
        deletion_permitted(&store_name(foreign)).is_ok(),
        "the prefixed name must remain the one deletable form"
    );
    assert_eq!(
        vault_key_id_from_store_name(&store_name(foreign)),
        Some(foreign),
        "the prefix must be the only difference between the two"
    );

    // …and that refusal stands between the name and NCryptDeleteKey.
    let tpm_source: Vec<&str> = include_str!("tpm.rs").lines().collect();
    let start = tpm_source
        .iter()
        .position(|l| *l == "pub fn delete_tpm_key(vault_key_id: &str) -> Result<(), TpmError> {")
        .expect("the Windows delete_tpm_key must exist");
    let len = tpm_source[start..].iter().position(|l| *l == "}").unwrap();
    let body = &tpm_source[start..start + len];
    let gate = body.iter().position(|l| l.contains("deletion_permitted("));
    let delete = body
        .iter()
        .position(|l| l.contains("NCryptDeleteKey(key, 0)"));
    assert!(
        matches!((gate, delete), (Some(g), Some(d)) if g < d),
        "F-08: delete_tpm_key deletes without proving the key is AgamemLock's"
    );

    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

// ── Stress run 02, S4: the content scan, the key survey, and the wipe beside
// ── a job that is still writing ─────────────────────────────────────────────

const OTHER: &str = "Other-Stress-Passw0rd!";

/// Makes `link` a symlink to the file `target`. Always possible on Unix; on
/// Windows a file symlink needs `SeCreateSymbolicLinkPrivilege` or Developer
/// Mode, so `false` means "could not be made here".
///
/// The same helper `wipe::coverage_tests` has, which is a sibling module rather
/// than an ancestor of this one.
fn file_link(target: &std::path::Path, link: &std::path::Path) -> bool {
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(target, link).unwrap();
        true
    }
    #[cfg(target_os = "windows")]
    {
        std::os::windows::fs::symlink_file(target, link).is_ok()
    }
}

/// G-06 (LOCAL) — **fixed**, and the assertion inverted.
///
/// What it pinned: a **hard link** in the vault folder carrying one of the
/// wipe's known names reached a file outside the folder. A hard link is not a
/// reparse point — `must_not_follow` rightly says it is not a link — and it is
/// the same file as its target, so three-pass-overwriting it overwrote the file
/// outside the folder too, against the first confirmation's promise that copies
/// saved elsewhere are not touched.
///
/// What it guarantees now: **the file outside the folder is byte-identical
/// afterwards, and the link's entry is gone from the vault folder.** The entry
/// is still one of the wipe's targets — the name does leave the folder — and the
/// contents are left alone, because they are not only ours: they survive through
/// the link the wipe never saw. Rule 2 in `wipe.rs`, and it is counted in the
/// survivor tally rather than reported as a destruction.
#[test]
fn a_hard_link_at_a_known_name_overwrites_a_file_outside_the_folder() {
    const DOCUMENT: &[u8] = b"a document that has nothing to do with AgamemLock";

    let dir = crate::platform::redirect_vault_dir("s4_hard_link_known_name");
    let outside = dir.parent().unwrap().join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    let document = outside.join("thesis.docx");
    std::fs::write(&document, DOCUMENT).unwrap();
    std::fs::write(dir.join(VAULT_FILE), &fixtures().a).unwrap();
    let link = dir.join(crate::vault::storage::VAULT_TMP);
    std::fs::hard_link(&document, &link).unwrap();

    let targets = wipe_targets(&dir);
    assert!(
        targets.paths.contains(&link),
        "the hard link is a target: its entry leaves the folder"
    );
    let survived = wipe_vault_files();

    assert_eq!(
        std::fs::read(&document).unwrap().as_slice(),
        DOCUMENT,
        "G-06: the wipe wrote through a hard link to a file outside the folder"
    );
    assert!(
        std::fs::symlink_metadata(&link).is_err(),
        "G-06: the hard link's entry must be gone from the vault folder"
    );
    assert!(
        !dir.join(VAULT_FILE).exists(),
        "the real vault must still be destroyed"
    );
    assert_eq!(
        survived, 1,
        "the hard link's contents were not destroyed, and the tally must say so"
    );
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// G-06, through the content half — **fixed**, and the assertion inverted.
///
/// What it pinned: a hard link under any name to a vault kept outside the folder
/// is vault-shaped, so the content scan claimed it and the vault outside was
/// destroyed with it.
///
/// What it guarantees now: **the outside vault still opens with its password,
/// and the entry is gone.** Being vault-shaped is what made this a target; being
/// a hard link is what decides that only the name goes.
#[test]
fn a_hard_link_to_a_vault_outside_the_folder_destroys_that_vault() {
    let dir = crate::platform::redirect_vault_dir("s4_hard_link_vault");
    let outside = dir.parent().unwrap().join("usb");
    std::fs::create_dir_all(&outside).unwrap();
    let copy = outside.join("my-vault-copy.agamemlock");
    std::fs::write(&copy, &fixtures().a).unwrap();
    let link = dir.join("linked.dat");
    std::fs::hard_link(&copy, &link).unwrap();

    let survived = wipe_vault_files();

    let after = std::fs::read(&copy).unwrap();
    assert_eq!(
        after,
        fixtures().a,
        "G-06: the outside vault was written to"
    );
    assert!(
        decode_for_stress(PASS, &after).is_ok(),
        "G-06: the vault outside the folder no longer opens with its password"
    );
    assert!(
        std::fs::symlink_metadata(&link).is_err(),
        "G-06: the entry must be gone from the vault folder"
    );
    assert_eq!(survived, 1, "the tally must count the link it left intact");
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// G-10 (NONE; a boundary of #177) — **fixed**, and the assertion inverted.
///
/// What it pinned: a vault-shaped file **larger than the vault size cap** was
/// not a container to the content scan — it was not opened at all — so under a
/// name the filename half does not know it survived the wipe. Its first
/// `HEADER_LEN + body_len()` bytes were a complete vault: truncated back, it
/// opened with the password.
///
/// What it guarantees now: **it is destroyed.** The classifier reads the header
/// and nothing else, so the cap — which exists to bound the decoder's allocation
/// — no longer decides what the wipe destroys.
///
/// The fixture is unchanged: one sparse file of `MAX_VAULT_FILE_BYTES + 1`.
/// Destroying it briefly cost three passes over the whole of it; since the
/// overwrite policy it costs three passes over the first 64 KiB, which is what
/// `one_byte_over_the_cap_only_the_key_material_is_overwritten` pins and
/// `a_wipe_far_over_the_cap_costs_less_than_one_at_the_cap` times. What this
/// test is about is unchanged either way: the file is a target and it goes.
#[test]
fn a_vault_padded_past_the_size_cap_survives_the_wipe() {
    use crate::vault::format::MAX_VAULT_FILE_BYTES;

    let dir = crate::platform::redirect_vault_dir("s4_padded_vault");
    let padded = dir.join("notes.dat");
    std::fs::write(&padded, &fixtures().a).unwrap();
    std::fs::OpenOptions::new()
        .write(true)
        .open(&padded)
        .unwrap()
        .set_len(MAX_VAULT_FILE_BYTES + 1)
        .unwrap();

    assert!(
        wipe_targets(&dir).paths.contains(&padded),
        "G-10: a vault past the cap is not even a target"
    );
    let survived = wipe_vault_files();

    assert!(
        !padded.exists(),
        "G-10: a vault padded past the size cap survived the wipe"
    );
    assert_eq!(survived, 0, "nothing was left behind");
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// A vault-shaped file **at** the cap, **one byte over** it and **far over** it:
/// all three destroyed, and each one a complete vault before the wipe.
///
/// The cap is not a boundary the classifier has any more, so the three sizes are
/// one property; they are all here because the previous behaviour turned on
/// exactly this comparison and a fix that moved the boundary rather than
/// removing it would pass a test at only one of them.
///
/// Sparse files, so they cost blocks rather than bytes to create. The passes
/// over them were real writes when this was written, which is why "far over" is
/// twice the cap here and not the gigabyte
/// `heavy_the_wipe_over_a_very_large_vault_shaped_file` uses; since the overwrite
/// policy only the file *at* the cap is written end to end, and the two above it
/// cost 64 KiB each. The three sizes stay: what they pin is that the cap decides
/// nothing about whether a file is a target, which is a different question from
/// how much of one is overwritten. The classification at a gigabyte is asserted,
/// cheaply, in
/// `wipe::coverage_tests::a_large_file_is_classified_without_being_read_whole`.
#[test]
fn a_vault_shaped_file_at_the_cap_and_over_it_is_destroyed() {
    use crate::vault::format::MAX_VAULT_FILE_BYTES;

    let dir = crate::platform::redirect_vault_dir("s4_cap_edges");
    let sizes = [
        ("at the cap.dat", MAX_VAULT_FILE_BYTES),
        ("one byte over.dat", MAX_VAULT_FILE_BYTES + 1),
        ("far over.dat", MAX_VAULT_FILE_BYTES * 2),
    ];
    for (name, len) in sizes {
        let path = dir.join(name);
        std::fs::write(&path, &fixtures().a).unwrap();
        std::fs::OpenOptions::new()
            .write(true)
            .open(&path)
            .unwrap()
            .set_len(len)
            .unwrap();
        // Each one really is a complete vault before the wipe: truncated back to
        // its own declared length it opens with the password.
        let mut head = vec![0u8; fixtures().a.len()];
        std::io::Read::read_exact(&mut std::fs::File::open(&path).unwrap(), &mut head).unwrap();
        let header = crate::vault::format::parse_header(&head).unwrap();
        head.truncate(crate::vault::format::HEADER_LEN + header.body_len());
        assert!(decode_for_stress(PASS, &head).is_ok(), "{name}");
    }

    let survived = wipe_vault_files();

    for (name, len) in sizes {
        assert!(!dir.join(name).exists(), "{name} ({len} bytes) survived");
    }
    assert_eq!(survived, 0);
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// **Heavy.** What the wipe costs over a very large vault-shaped file, now that
/// one can be a target.
///
/// This is the measurement the overwrite policy was decided from, so it is kept
/// and extended rather than retired: the same three sizes, run before and after
/// the policy, are what the decision rests on. Before it, all three were three
/// full passes over the file. After it, only the one *at* the cap is; the two
/// above it are three passes over `KEY_MATERIAL_PREFIX` and a delete, and the
/// line below reports which of the two happened rather than assuming.
///
/// Reported, never asserted — the same reason
/// `a_wipe_with_no_job_out_destroys_everything_and_adds_no_measurable_delay`
/// reports rather than asserts: a wall-clock number on a shared runner is
/// decided by the runner's neighbours. The file is written with real bytes rather
/// than `set_len`, because a sparse file makes the first pass an allocation
/// benchmark and the number meaningless.
///
/// A panic wipe is started when someone is standing in the room, so this number
/// is the whole reason the wipe's reach and its latency are now one question. See
/// the PR that introduced it.
#[test]
#[ignore = "heavy: writes several GiB"]
fn heavy_the_wipe_over_a_very_large_vault_shaped_file() {
    use crate::vault::format::MAX_VAULT_FILE_BYTES;

    for len in [
        MAX_VAULT_FILE_BYTES,
        1024 * 1024 * 1024,
        4 * 1024 * 1024 * 1024,
    ] {
        let dir = crate::platform::redirect_vault_dir(&format!("s4_heavy_big_{len}"));
        let path = dir.join("big.dat");
        {
            let mut file = std::fs::File::create(&path).unwrap();
            let mut written = 0u64;
            let block = {
                let mut block = fixtures().a.clone();
                block.resize(4 * 1024 * 1024, 0x5A);
                block
            };
            // The header first, so the file really is vault-shaped, then real
            // bytes to the target length: nothing sparse.
            while written < len {
                let n = usize::try_from((len - written).min(block.len() as u64)).unwrap();
                std::io::Write::write_all(&mut file, &block[..n]).unwrap();
                written += n as u64;
            }
            std::io::Write::flush(&mut file).unwrap();
            file.sync_all().unwrap();
        }
        assert_eq!(std::fs::metadata(&path).unwrap().len(), len);

        let started = std::time::Instant::now();
        let survived = wipe_vault_files();
        let elapsed = started.elapsed();

        assert!(!path.exists(), "the file must be destroyed");
        assert_eq!(survived, 0);
        // Integer arithmetic throughout: the numbers are MiB and milliseconds,
        // and a float cast of a `u64` is a clippy error in this crate.
        let mib = len / (1024 * 1024);
        let ms = elapsed.as_millis().max(1);
        let written = overwrite_len(len);
        eprintln!(
            "[g10] {mib} MiB of real bytes, three passes over {written} of them: \
             {elapsed:?} ({} MiB/s of file, {} MiB/s written)",
            u128::from(mib) * 1000 / ms,
            u128::from(written / (1024 * 1024)).max(1) * 3 * 1000 / ms,
        );
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }
}

// ── The overwrite policy above the vault cap ───────────────────────────

/// What a vault-shaped fixture is padded with, so a window of it that the wipe
/// did not touch is recognisable and one it did is not.
const FILLER: u8 = 0x5A;

/// What a marker window looks like, for the bytes above the prefix that must
/// still be there afterwards. Neither `FILLER` nor a value three passes could
/// leave: pass one writes zeros, pass two `0xFF`, pass three random, so a whole
/// window of this byte surviving is proof it was never written.
const MARKER: u8 = 0x3C;

/// Writes a vault-shaped file of exactly `len` bytes at `path`: a real header,
/// then `FILLER` to the end.
///
/// `real_bytes` writes every one of them. Otherwise only the header is written
/// and the length is set, which leaves the rest unallocated — right wherever the
/// test is about what the *wipe* writes rather than about what the file holds,
/// and wrong for the one measurement at the cap, where a sparse file would make
/// the first pass an allocation benchmark and the number meaningless.
fn vault_shaped_file(path: &std::path::Path, len: u64, real_bytes: bool) {
    use std::io::Write;

    let mut file = std::fs::File::create(path).unwrap();
    file.write_all(&fixtures().a).unwrap();
    if real_bytes {
        let block = vec![FILLER; 4 * 1024 * 1024];
        let mut written = fixtures().a.len() as u64;
        while written < len {
            let n = usize::try_from((len - written).min(block.len() as u64)).unwrap();
            file.write_all(&block[..n]).unwrap();
            written += n as u64;
        }
    }
    file.flush().unwrap();
    file.sync_all().unwrap();
    drop(file);
    std::fs::OpenOptions::new()
        .write(true)
        .open(path)
        .unwrap()
        .set_len(len)
        .unwrap();
}

/// Writes `len` bytes of [`MARKER`] at `at`, past everything the wipe should
/// reach, so "this was not written" can be asserted rather than inferred from a
/// hole that was always empty.
fn mark(path: &std::path::Path, at: u64, len: usize) {
    use std::io::{Seek, Write};
    let mut file = std::fs::OpenOptions::new().write(true).open(path).unwrap();
    file.seek(std::io::SeekFrom::Start(at)).unwrap();
    file.write_all(&vec![MARKER; len]).unwrap();
    file.sync_all().unwrap();
}

/// `len` bytes of the file at `path`, starting at `at`.
fn window(path: &std::path::Path, at: u64, len: usize) -> Vec<u8> {
    use std::io::{Read, Seek};
    let mut file = std::fs::File::open(path).unwrap();
    file.seek(std::io::SeekFrom::Start(at)).unwrap();
    let mut buf = vec![0u8; len];
    file.read_exact(&mut buf).unwrap();
    buf
}

/// Runs the wipe's own destruction primitive over the file at `path`, with the
/// length taken off the handle the passes go through — the composition
/// `act_on` makes, and the only place the policy is applied.
///
/// Through `destroy_contents` rather than through `wipe_vault_files` wherever
/// the assertion is about *bytes*: the wipe unlinks what it destroys, and on
/// Windows there is then no name left to read them back through. What the wipe
/// does end to end is asserted separately, by deletion and by the clock.
fn destroy_the_contents_of(path: &std::path::Path) {
    let file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(path)
        .unwrap();
    let len = file.metadata().unwrap().len();
    destroy_contents(&file, len).unwrap();
    drop(file);
}

/// The policy itself, at its boundary and on both sides of it.
///
/// A file at or below the vault cap is overwritten in full; one byte over it is
/// overwritten down to its key material. The cap is not restated here — it is
/// taken from `format::MAX_VAULT_FILE_BYTES`, which is the whole reason it is
/// the right number: every file this application can write is at or below it, so
/// no real vault, temp file, safety copy or recovery fragment is affected by any
/// of this.
#[test]
fn the_overwrite_policy_is_the_whole_file_to_the_cap_and_a_prefix_above_it() {
    use crate::vault::format::{HEADER_LEN, MAX_VAULT_FILE_BYTES};

    assert_eq!(
        OVERWRITE_IN_FULL_MAX, MAX_VAULT_FILE_BYTES,
        "the threshold must be the vault cap itself, not a number beside it"
    );
    for len in [
        0,
        1,
        HEADER_LEN as u64,
        KEY_MATERIAL_PREFIX,
        MAX_VAULT_FILE_BYTES - 1,
        MAX_VAULT_FILE_BYTES,
    ] {
        assert_eq!(
            overwrite_len(len),
            len,
            "{len} bytes must be overwritten in full"
        );
    }
    for len in [MAX_VAULT_FILE_BYTES + 1, MAX_VAULT_FILE_BYTES * 8, u64::MAX] {
        assert_eq!(
            overwrite_len(len),
            KEY_MATERIAL_PREFIX,
            "{len} bytes must lose its key material and no more"
        );
    }

    // The prefix covers the header, which is where every byte that contributes
    // to deriving or unwrapping the key lives — the salt, the nonce, the TPM key
    // name, the blob length, the blob itself in its fixed slot, the ciphertext
    // length and the header HMAC. The margin above it is not a spare number
    // someone chose: it is `HEADER_LEN` rounded up to a whole `CHUNK`, so a
    // header that outgrew it would enlarge the prefix rather than escape it.
    assert!(KEY_MATERIAL_PREFIX >= HEADER_LEN as u64);
    assert!(KEY_MATERIAL_PREFIX.is_multiple_of(CHUNK as u64));
    assert_eq!(
        KEY_MATERIAL_PREFIX,
        (HEADER_LEN as u64).div_ceil(CHUNK as u64) * CHUNK as u64
    );
}

/// **At exactly the cap: every part of the file is overwritten.** Real bytes,
/// so this is the full three passes over 128 MiB and not an assertion about a
/// hole.
///
/// The boundary is pinned on this side by a file of exactly
/// `MAX_VAULT_FILE_BYTES` and on the other by the test below it, at one byte
/// more. "Every byte changed" is asserted as *every sampled window changed*,
/// which is the strongest form the third pass allows: it writes `OsRng` random
/// bytes, so an individual byte coincides with what it replaced once in 256,
/// while a whole 4 KiB window doing so has a probability of 2^-32768.
#[test]
fn at_exactly_the_cap_every_part_of_the_file_is_overwritten() {
    use crate::vault::format::{HEADER_LEN, MAX_VAULT_FILE_BYTES as CAP};
    const SAMPLE: usize = 4096;

    let dir = crate::platform::redirect_vault_dir("policy_at_the_cap");
    let path = dir.join("at the cap.dat");
    vault_shaped_file(&path, CAP, true);
    assert_eq!(std::fs::metadata(&path).unwrap().len(), CAP);
    let header_before = window(&path, 0, HEADER_LEN);

    let started = std::time::Instant::now();
    destroy_the_contents_of(&path);
    let elapsed = started.elapsed();

    assert_eq!(
        std::fs::metadata(&path).unwrap().len(),
        CAP,
        "a full overwrite must not change the length"
    );
    assert_ne!(
        window(&path, 0, HEADER_LEN),
        header_before,
        "the header was not overwritten"
    );
    for at in [
        SAMPLE as u64,
        CAP / 4,
        CAP / 2,
        CAP / 4 * 3,
        CAP - SAMPLE as u64,
    ] {
        assert_ne!(
            window(&path, at, SAMPLE),
            vec![FILLER; SAMPLE],
            "the file was not overwritten at byte {at}"
        );
    }
    eprintln!("[policy] three passes over the whole of {CAP} bytes: {elapsed:?}");

    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// **One byte over the cap: the key material goes and the ciphertext stays** —
/// under the live vault's own name and under a name nothing recognises, because
/// the rule is about the size and about nothing else.
///
/// What is asserted is the boundary of what was written, from both sides: the
/// last bytes inside `KEY_MATERIAL_PREFIX` are not what they were, and a marker
/// written immediately above it, and another near the end of the file, are
/// exactly as they were left. The header no longer reads as a container, so
/// nothing that could name a key or a salt survives at the front of the file.
#[test]
fn one_byte_over_the_cap_only_the_key_material_is_overwritten() {
    use crate::vault::format::{HEADER_LEN, MAX_VAULT_FILE_BYTES as CAP};
    const SAMPLE: usize = 4096;

    for name in [VAULT_FILE, "a file nothing recognises.dat"] {
        let dir = crate::platform::redirect_vault_dir("policy_one_over");
        let path = dir.join(name);
        vault_shaped_file(&path, CAP + 1, false);
        mark(&path, KEY_MATERIAL_PREFIX, SAMPLE);
        mark(&path, CAP - SAMPLE as u64, SAMPLE);
        let header_before = window(&path, 0, HEADER_LEN);

        destroy_the_contents_of(&path);

        assert_eq!(
            std::fs::metadata(&path).unwrap().len(),
            CAP + 1,
            "{name}: the length must not change"
        );
        assert_ne!(
            window(&path, 0, HEADER_LEN),
            header_before,
            "{name}: the header survived"
        );
        assert!(
            !is_vault_shaped(&window(&path, 0, HEADER_LEN)),
            "{name}: what is left at the front still reads as a container"
        );
        assert_ne!(
            window(&path, KEY_MATERIAL_PREFIX - SAMPLE as u64, SAMPLE),
            vec![0u8; SAMPLE],
            "{name}: the prefix was not written to its end"
        );
        assert_eq!(
            window(&path, KEY_MATERIAL_PREFIX, SAMPLE),
            vec![MARKER; SAMPLE],
            "{name}: the wipe wrote past the prefix"
        );
        assert_eq!(
            window(&path, CAP - SAMPLE as u64, SAMPLE),
            vec![MARKER; SAMPLE],
            "{name}: the wipe reached the bulk of the file"
        );

        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }
}

/// **A header that lies loses exactly the same prefix as an honest one.**
///
/// The TPM blob sits *inside* the header, in a fixed 512-byte slot, and
/// `tpm_blob_len` only says how much of that slot is meaningful — `parse_header`
/// refuses a length past it. So no field in the file can move key material out
/// from under the prefix, and the prefix is a constant derived from the format
/// rather than a number read out of the file being destroyed. The fixture here
/// says what a lie would have to do: the blob length claims 65,535 bytes and the
/// ciphertext length claims 4 GiB, both far past where they could be, and the
/// bytes destroyed are the same ones to the byte.
///
/// This is the safe direction by construction rather than by choice. There is no
/// smaller candidate to pick, because nothing about the destroyed extent is read
/// from the file at all.
#[test]
fn a_header_that_lies_about_its_key_material_loses_exactly_the_same_prefix() {
    use crate::vault::format::{off, MAX_VAULT_FILE_BYTES as CAP};
    const SAMPLE: usize = 4096;

    let dir = crate::platform::redirect_vault_dir("policy_lying_header");
    let honest = dir.join("honest.dat");
    let lying = dir.join("lying.dat");
    for path in [&honest, &lying] {
        vault_shaped_file(path, CAP + 1, false);
        mark(path, KEY_MATERIAL_PREFIX, SAMPLE);
    }
    {
        use std::io::{Seek, Write};
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .open(&lying)
            .unwrap();
        file.seek(std::io::SeekFrom::Start(off::TPM_BLOB_LEN as u64))
            .unwrap();
        file.write_all(&u16::MAX.to_le_bytes()).unwrap();
        file.seek(std::io::SeekFrom::Start(off::REAL_CT_LEN as u64))
            .unwrap();
        file.write_all(&u32::MAX.to_le_bytes()).unwrap();
        file.sync_all().unwrap();
    }
    // The lie is a real one: the header no longer parses at all, and the file is
    // still a wipe target, which is the case this is about.
    assert!(crate::vault::format::parse_header(&window(&lying, 0, 1024)).is_err());
    let targets = wipe_targets(&dir);
    assert!(targets.paths.contains(&honest) && targets.paths.contains(&lying));

    for path in [&honest, &lying] {
        destroy_the_contents_of(path);
    }

    for path in [&honest, &lying] {
        let name = path.file_name().unwrap().to_string_lossy();
        assert_ne!(
            window(path, KEY_MATERIAL_PREFIX - SAMPLE as u64, SAMPLE),
            vec![0u8; SAMPLE],
            "{name}: the prefix was not destroyed to its end"
        );
        assert_eq!(
            window(path, KEY_MATERIAL_PREFIX, SAMPLE),
            vec![MARKER; SAMPLE],
            "{name}: a different amount was destroyed"
        );
    }

    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// **A wipe far over the cap costs less than one at the cap**, under the live
/// vault's own name as much as under a planted one — which is the whole point
/// of the policy, so it is asserted rather than reported.
///
/// The bound is *measured, not chosen*. A wall-clock number on a shared runner
/// is decided by the runner's neighbours, which is why this module reports rather
/// than asserts everywhere else; what makes an assertion safe here is that the
/// thing it is compared against is measured on the same machine moments earlier.
/// Three full passes over exactly the cap are timed first; then four times as
/// much file, in two files, is wiped and must take *less*. Under the previous
/// behaviour it would have taken eight times as long.
///
/// The large pair is sparse: what is being timed is what the wipe writes, and
/// writing into a hole costs what writing over data costs. The calibration is
/// not sparse, for the reason `vault_shaped_file` gives.
#[test]
fn a_wipe_far_over_the_cap_costs_less_than_one_at_the_cap() {
    use crate::vault::format::MAX_VAULT_FILE_BYTES as CAP;

    let dir = crate::platform::redirect_vault_dir("policy_calibrate");
    vault_shaped_file(&dir.join("at the cap.dat"), CAP, true);
    let started = std::time::Instant::now();
    assert_eq!(wipe_vault_files(), 0);
    let full = started.elapsed();
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());

    let dir = crate::platform::redirect_vault_dir("policy_far_over");
    for name in [VAULT_FILE, "planted.dat"] {
        vault_shaped_file(&dir.join(name), CAP * 2, false);
    }
    let started = std::time::Instant::now();
    assert_eq!(wipe_vault_files(), 0);
    let over = started.elapsed();

    for name in [VAULT_FILE, "planted.dat"] {
        assert!(!dir.join(name).exists(), "{name} survived the wipe");
    }
    eprintln!("[policy] the whole of 128 MiB: {full:?}; the key material of 2 x 256 MiB: {over:?}");
    assert!(
        over < full,
        "the wipe still scales with the file: 2 x 256 MiB took {over:?}, \
         128 MiB took {full:?}"
    );

    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// **A hard link wins over the size rule**: a vault-shaped file far over the cap,
/// kept outside the folder and hard-linked into it, is not written to at all.
///
/// Rule 2 decides *whether* anything is overwritten and the size rule decides
/// *how much*; the order is what it has to be, because a prefix of someone
/// else's file is still someone else's file destroyed. The entry goes, the
/// contents stay, and it counts as a survivor exactly as it did before.
#[test]
fn a_hard_link_far_over_the_cap_is_still_only_unlinked() {
    use crate::vault::format::{HEADER_LEN, MAX_VAULT_FILE_BYTES as CAP};

    let dir = crate::platform::redirect_vault_dir("policy_hard_link");
    let outside = dir.parent().unwrap().join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    let theirs = outside.join("their big vault.dat");
    vault_shaped_file(&theirs, CAP + 1, false);
    let header_before = window(&theirs, 0, HEADER_LEN);
    let link = dir.join("linked in.dat");
    std::fs::hard_link(&theirs, &link).unwrap();
    std::fs::write(dir.join(VAULT_FILE), &fixtures().a).unwrap();

    let survived = wipe_vault_files();

    assert_eq!(
        window(&theirs, 0, HEADER_LEN),
        header_before,
        "the key material of a file outside the folder was destroyed"
    );
    assert_eq!(std::fs::metadata(&theirs).unwrap().len(), CAP + 1);
    assert!(
        std::fs::symlink_metadata(&link).is_err(),
        "the entry must still go"
    );
    assert!(!dir.join(VAULT_FILE).exists(), "the real vault survived");
    assert_eq!(survived, 1, "a hard link is still a survivor");

    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// **A file that grows after its size was read does not escape**, because
/// growth can never *reduce* what is written.
///
/// The length comes off the handle the passes go through, at the moment the
/// wipe decides about the file, and never from a second look at the name — the
/// G-06 rule, which the policy leans on harder than anything before it did,
/// since the length now decides how much is written and not merely in what order
/// files are reached.
///
/// The fixture is the awkward case: a file below the cap when it was opened,
/// grown past the cap before a byte is written. What the wipe writes is the
/// length it decided on, which here is **more** than the prefix it would have
/// chosen had it looked again — so the header goes either way, and the bytes
/// appended afterwards, which are appended after everything that was there, are
/// not a header and not key material of the file this decided about. The entry
/// goes regardless.
///
/// The bytes are read back through a descriptor opened *before* the wipe, since
/// afterwards there is no name left to open one with; an unlinked file is still
/// readable through an open descriptor, which is how a forensic recovery reaches
/// it and therefore the right way to ask whether the bytes are gone. That half
/// is asserted on Unix, where those semantics are guaranteed. The length the
/// decision was made on, and the entry, are asserted everywhere.
#[test]
fn a_file_that_grows_after_its_size_was_read_still_loses_what_was_decided() {
    use crate::vault::format::MAX_VAULT_FILE_BYTES as CAP;
    // Only the witness half reads the header back, and only on Unix, so the
    // import is conditional too — an unconditional one is an unused import on
    // Windows, which is where this suite's gate runs.
    #[cfg(unix)]
    use crate::vault::format::HEADER_LEN;
    const STARTED_AT: u64 = 2 * KEY_MATERIAL_PREFIX;
    const SAMPLE: usize = 4096;

    let dir = crate::platform::redirect_vault_dir("policy_grows_under_us");
    let path = dir.join("grows.dat");
    vault_shaped_file(&path, STARTED_AT, true);
    #[cfg(unix)]
    let header_before = window(&path, 0, HEADER_LEN);

    // The decision, off the handle the passes will be written through.
    let opened = open_candidate(&path);
    let decided = match &opened {
        Ok(candidate) => candidate.len,
        Err(e) => panic!("the fixture must open: {e:?}"),
    };
    assert_eq!(
        decided, STARTED_AT,
        "the length must come off the handle, at the moment of the decision"
    );
    assert_eq!(
        overwrite_len(decided),
        STARTED_AT,
        "below the cap the whole of it was decided on"
    );

    // …and now it grows, past the cap, before a byte has been written.
    std::fs::OpenOptions::new()
        .write(true)
        .open(&path)
        .unwrap()
        .set_len(CAP + 1)
        .unwrap();
    mark(&path, CAP, SAMPLE);
    #[cfg(unix)]
    let mut witness = std::fs::File::open(&path).unwrap();

    assert_eq!(
        act_on(&path, opened, 1, &mut BTreeSet::new()),
        Destruction::Destroyed
    );
    assert!(!path.exists(), "the entry must go whatever the file did");

    #[cfg(unix)]
    {
        use std::io::{Read, Seek};
        let read_at = |witness: &mut std::fs::File, at: u64, len: usize| {
            let mut buf = vec![0u8; len];
            witness.seek(std::io::SeekFrom::Start(at)).unwrap();
            witness.read_exact(&mut buf).unwrap();
            buf
        };
        assert_ne!(
            read_at(&mut witness, 0, HEADER_LEN),
            header_before,
            "the header of a file that grew under the wipe survived"
        );
        assert_ne!(
            read_at(&mut witness, STARTED_AT - SAMPLE as u64, SAMPLE),
            vec![FILLER; SAMPLE],
            "less than the decided length was written"
        );
        assert_eq!(
            read_at(&mut witness, CAP, SAMPLE),
            vec![MARKER; SAMPLE],
            "more than the decided length was written"
        );
    }

    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// A hard link with a link count of exactly 2, and one with several links:
/// neither target is touched, and both entries are removed.
///
/// The link count is not a threshold the rule reads — anything above one name is
/// one name the wipe does not hold — and this says so at two of its values. The
/// four-link fixture also has its other names *outside* the folder, so the
/// census in `wipe_vault_files` can never mistake it for the inside-the-folder
/// case below.
#[test]
fn a_hard_link_with_two_names_and_one_with_several_are_both_only_unlinked() {
    let dir = crate::platform::redirect_vault_dir("s4_hard_link_counts");
    let outside = dir.parent().unwrap().join("outside");
    std::fs::create_dir_all(&outside).unwrap();

    // Exactly two names: one outside, one in the vault folder.
    let two = outside.join("two names.dat");
    std::fs::write(&two, &fixtures().a).unwrap();
    let link_to_two = dir.join("a.agamemlock");
    std::fs::hard_link(&two, &link_to_two).unwrap();

    // Four names: three outside, one in the vault folder.
    let many = outside.join("many names.dat");
    std::fs::write(&many, &fixtures().b).unwrap();
    for extra in ["second", "third"] {
        std::fs::hard_link(&many, outside.join(extra)).unwrap();
    }
    let link_to_many = dir.join("b.agamemlock");
    std::fs::hard_link(&many, &link_to_many).unwrap();

    // And a real vault, so the wipe has something it must still destroy.
    std::fs::write(dir.join(VAULT_FILE), &fixtures().a).unwrap();

    let survived = wipe_vault_files();

    assert_eq!(
        std::fs::read(&two).unwrap(),
        fixtures().a,
        "the 2-link target"
    );
    assert_eq!(
        std::fs::read(&many).unwrap(),
        fixtures().b,
        "the 4-link target"
    );
    for link in [&link_to_two, &link_to_many] {
        assert!(
            std::fs::symlink_metadata(link).is_err(),
            "{} must be unlinked",
            link.display()
        );
    }
    assert!(!dir.join(VAULT_FILE).exists(), "the real vault survived");
    assert_eq!(
        survived, 2,
        "both links' contents were left, and both count"
    );
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// A hard link **inside** the vault folder to another file inside it: both
/// entries are removed **and** the contents are overwritten.
///
/// The deliberate decision, and why it is not the rule above. Rule 2 spares
/// contents because a second name means the file may not be the application's.
/// Here every name it has is one of the wipe's own targets, holding what the
/// wipe itself classified as vault content — so nothing outside the folder is at
/// stake, and unlinking both names without overwriting would leave a complete
/// vault's bytes on the disk unscrubbed. That is the failure the three passes
/// exist to prevent, so the exception is stated as *every name accounted for*
/// rather than *one name only*: the link count equals the number of targets
/// naming the file, which can only happen when the wipe holds them all.
///
/// That the contents really were overwritten is read back through a descriptor
/// opened **before** the wipe, since afterwards there is no name left to open
/// one with: an unlinked file is still readable through an open descriptor,
/// which is how a forensic recovery reaches it and therefore the right way to
/// ask whether the bytes are gone. That half is asserted on Unix, where those
/// semantics are guaranteed; the entries and the tally are asserted everywhere.
#[test]
fn a_hard_link_between_two_files_inside_the_folder_is_overwritten_once() {
    let dir = crate::platform::redirect_vault_dir("s4_hard_link_inside");
    let first = dir.join("vault-copy.agamemlock");
    std::fs::write(&first, &fixtures().a).unwrap();
    let second = dir.join("the same file.dat");
    std::fs::hard_link(&first, &second).unwrap();
    #[cfg(unix)]
    let mut witness = std::fs::File::open(&first).unwrap();

    let survived = wipe_vault_files();

    for path in [&first, &second] {
        assert!(
            std::fs::symlink_metadata(path).is_err(),
            "{} must be unlinked",
            path.display()
        );
    }
    assert_eq!(
        survived, 0,
        "both names were the wipe's own, so nothing survived"
    );

    #[cfg(unix)]
    {
        use std::io::{Read, Seek};
        let mut left = Vec::new();
        witness.seek(std::io::SeekFrom::Start(0)).unwrap();
        witness.read_to_end(&mut left).unwrap();
        assert_ne!(
            left,
            fixtures().a,
            "the contents of a file the wipe held every name of were not overwritten"
        );
        assert!(
            decode_for_stress(PASS, &left).is_err(),
            "what is left of it still opens"
        );
    }
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// A file that is vault-shaped **and** a hard link: the hard-link rule wins.
///
/// The two halves of the target set disagree about nothing — both say this is a
/// target — and the question is what happens to it once it is one. Being a vault
/// is not a licence to overwrite a file the application does not own.
#[test]
fn the_hard_link_rule_wins_over_a_vault_shaped_header() {
    let dir = crate::platform::redirect_vault_dir("s4_hard_link_vs_content");
    let outside = dir.parent().unwrap().join("usb");
    std::fs::create_dir_all(&outside).unwrap();
    let their_vault = outside.join("their vault.agamemlock");
    std::fs::write(&their_vault, &fixtures().b).unwrap();
    // Vault-shaped by its header, and named like one of ours as well, so both
    // halves of the set claim it.
    let link = dir.join("vault-safety-2026-01-01-000000.agamemlock");
    std::fs::hard_link(&their_vault, &link).unwrap();

    let targets = wipe_targets(&dir);
    assert!(targets.paths.contains(&link), "both halves claim it");
    assert_eq!(
        targets.not_followed, 0,
        "a hard link is not a reparse point"
    );

    let survived = wipe_vault_files();

    assert_eq!(std::fs::read(&their_vault).unwrap(), fixtures().b);
    assert!(decode_for_stress(PASS, &std::fs::read(&their_vault).unwrap()).is_ok());
    assert!(std::fs::symlink_metadata(&link).is_err());
    assert_eq!(survived, 1);
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// The survivor tally counts **every** entry whose contents the wipe left:
/// reparse points, which keep their entries, and hard links, which lose theirs.
///
/// One number is reported to the user on the way out, and it has to mean the
/// same thing for both rules. The symlink half is skipped where a file symlink
/// cannot be made — Windows without `SeCreateSymbolicLinkPrivilege` or Developer
/// Mode — and the expected count follows the fixture that was actually built.
#[test]
fn the_survivor_tally_counts_reparse_points_and_hard_links_alike() {
    let dir = crate::platform::redirect_vault_dir("s4_tally");
    let outside = dir.parent().unwrap().join("outside");
    std::fs::create_dir_all(&outside).unwrap();

    // Destroyed: an ordinary vault. Never counted.
    std::fs::write(dir.join(VAULT_FILE), &fixtures().a).unwrap();

    // Rule 2: the entry goes, the contents stay. Counted.
    let theirs = outside.join("theirs.dat");
    std::fs::write(&theirs, &fixtures().b).unwrap();
    let hard = dir.join("hard.agamemlock");
    std::fs::hard_link(&theirs, &hard).unwrap();
    let mut expected = 1;

    // Rule 1: the entry stays and so do the contents. Counted too.
    let target = outside.join("pointed at.dat");
    std::fs::write(&target, &fixtures().b).unwrap();
    let soft = dir.join("soft.agamemlock");
    let made_symlink = file_link(&target, &soft);
    if made_symlink {
        expected += 1;
    } else {
        eprintln!("[g06] a file symlink could not be made here; the rule 1 half is NOT tested");
    }

    let survived = wipe_vault_files();

    assert_eq!(
        survived, expected,
        "the tally must count every entry the wipe left the contents of"
    );
    assert!(!dir.join(VAULT_FILE).exists());
    assert_eq!(std::fs::read(&theirs).unwrap(), fixtures().b);
    assert!(std::fs::symlink_metadata(&hard).is_err(), "rule 2 unlinks");
    if made_symlink {
        assert_eq!(std::fs::read(&target).unwrap(), fixtures().b);
        assert!(
            std::fs::symlink_metadata(&soft).is_ok(),
            "rule 1 leaves the entry where it is"
        );
    }
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// `unrelated.txt` still survives a wipe, and Settings' leftover list is
/// unchanged by any of this.
///
/// Both halves of the promise the first confirmation makes, restated against the
/// two rules that were added: a folder holding a hard link and a padded vault is
/// still a folder where a file that is not vault content is left exactly as it
/// was, and the list Settings offers to delete is still decided by the filename
/// predicate alone — the wipe's reach and Settings' offer are different
/// questions and stay so.
#[test]
fn nothing_here_widened_what_survives_or_what_settings_offers() {
    use crate::vault::format::MAX_VAULT_FILE_BYTES;

    let dir = crate::platform::redirect_vault_dir("s4_unrelated_and_settings");
    let outside = dir.parent().unwrap().join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(dir.join("unrelated.txt"), b"not ours").unwrap();
    std::fs::write(dir.join(VAULT_FILE), &fixtures().a).unwrap();
    let leftovers = [
        "vault-safety-2026-01-01-000000.agamemlock",
        "vault-unreadable-2026-01-01-000000.bak",
    ];
    for name in leftovers {
        std::fs::write(dir.join(name), &fixtures().b).unwrap();
    }
    // A hard link, and a vault past the cap: the two states this change added.
    let theirs = outside.join("theirs.dat");
    std::fs::write(&theirs, &fixtures().b).unwrap();
    std::fs::hard_link(&theirs, dir.join("hard.agamemlock")).unwrap();
    let padded = dir.join("padded.dat");
    std::fs::write(&padded, &fixtures().a).unwrap();
    std::fs::OpenOptions::new()
        .write(true)
        .open(&padded)
        .unwrap()
        .set_len(MAX_VAULT_FILE_BYTES + 1)
        .unwrap();

    // What Settings offers: the filename predicate's answer, and nothing the
    // wipe decides. Neither the hard link nor the padded vault is in it, and it
    // never holds the live vault.
    let offered: Vec<String> = crate::backup::restore::leftover_vault_files_in(&dir)
        .iter()
        .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    let mut expected: Vec<String> = leftovers.iter().map(|&n| n.to_owned()).collect();
    expected.sort();
    assert_eq!(offered, expected, "Settings' leftover list changed");

    wipe_vault_files();

    assert_eq!(
        std::fs::read(dir.join("unrelated.txt")).unwrap(),
        b"not ours",
        "the wipe destroyed a file that is not vault content"
    );
    assert!(!padded.exists(), "the padded vault survived");
    assert_eq!(std::fs::read(&theirs).unwrap(), fixtures().b);
    for name in leftovers {
        assert!(!dir.join(name).exists(), "{name} survived");
    }
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// Classifying a folder of large files reads their headers and nothing more:
/// the largest single allocation while the whole target set is decided stays
/// under 64 KiB, with six sparse files of 64 MiB each — vault-shaped and not —
/// beside the vault.
///
/// Extended for G-10 with two more files **past the 128 MiB cap**, one
/// vault-shaped and one not. The classifier used to decline to open an oversized
/// file at all, which held the allocation bound by not looking; it now looks, and
/// the bound is unchanged, because what bounds it is the `HEADER_LEN` buffer on
/// the stack and never the file's length. All sparse: this decides the set, it
/// does not destroy it.
#[test]
fn classifying_a_folder_of_large_files_does_not_read_them() {
    use crate::stress::alloc_probe::largest_allocation_during;
    use crate::vault::format::MAX_VAULT_FILE_BYTES;
    const LARGE: u64 = 64 * 1024 * 1024;

    let dir = crate::platform::redirect_vault_dir("s4_large_files");
    std::fs::write(dir.join(VAULT_FILE), &fixtures().a).unwrap();
    for (i, head) in [
        fixtures().a.as_slice(),
        fixtures().b.as_slice(),
        b"not a vault".as_slice(),
    ]
    .iter()
    .enumerate()
    {
        for ext in ["agamemlock", "bin"] {
            let path = dir.join(format!("large-{i}.{ext}"));
            std::fs::write(&path, head).unwrap();
            std::fs::OpenOptions::new()
                .write(true)
                .open(&path)
                .unwrap()
                .set_len(LARGE)
                .unwrap();
        }
    }
    // And two past the cap, which the classifier used to refuse to open.
    for (name, head) in [
        ("huge vault.dat", fixtures().a.as_slice()),
        ("huge video.mp4", b"not a vault".as_slice()),
    ] {
        let path = dir.join(name);
        std::fs::write(&path, head).unwrap();
        std::fs::OpenOptions::new()
            .write(true)
            .open(&path)
            .unwrap()
            .set_len(MAX_VAULT_FILE_BYTES + 1)
            .unwrap();
    }

    let (targets, largest) = largest_allocation_during(|| wipe_targets(&dir));
    assert!(largest < 64 * 1024, "classifying allocated {largest} bytes");
    // The four vault-shaped ones, the vault-shaped one past the cap, the live
    // vault, and the temp file's path — joined whether or not it exists — are
    // targets; the three that are not vaults are not.
    assert_eq!(targets.paths.len(), 7, "{:?}", targets.paths);
    assert!(targets.paths.contains(&dir.join("huge vault.dat")));
    assert!(targets
        .paths
        .iter()
        .all(|p| !p.to_string_lossy().contains("large-2")));
    assert!(!targets.paths.contains(&dir.join("huge video.mp4")));
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

thread_local! {
    static SEEN: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// A deleter that refuses the first key with `NotOwned` — what `delete_tpm_key`
/// returns for a key it cannot show is AgamemLock's — and accepts the rest.
fn refuse_the_first(key_name: &str) -> Result<(), crate::security::tpm::TpmError> {
    SEEN.with(|seen| {
        let mut seen = seen.borrow_mut();
        seen.push(key_name.to_owned());
        if seen.len() == 1 {
            Err(crate::security::tpm::TpmError::NotOwned)
        } else {
            Ok(())
        }
    })
}

/// `NotOwned` on one key stops neither the other keys nor the wipe: every name
/// the survey returns is still asked about, and every file is gone. Thread-local
/// bookkeeping, so it cannot race another test.
#[test]
fn a_key_refused_as_not_owned_stops_neither_the_rest_nor_the_wipe() {
    let dir = crate::platform::redirect_vault_dir("s4_not_owned");
    let names = [
        "0a0a0a0a-aaaa-bbbb-cccc-111111111111",
        "0b0b0b0b-aaaa-bbbb-cccc-222222222222",
        "0c0c0c0c-aaaa-bbbb-cccc-333333333333",
    ];
    std::fs::write(
        dir.join(VAULT_FILE),
        naming_tpm_key(&fixtures().a, names[0]),
    )
    .unwrap();
    std::fs::write(
        dir.join("vault-safety-2026-01-01-000000.agamemlock"),
        naming_tpm_key(&fixtures().a, names[1]),
    )
    .unwrap();
    std::fs::write(
        dir.join("elsewhere.agamemlock"),
        naming_tpm_key(&fixtures().b, names[2]),
    )
    .unwrap();

    let survey = tpm_key_names_to_delete();
    assert!(survey.incomplete.is_none(), "the survey read every file");
    SEEN.with(|s| s.borrow_mut().clear());
    destroy_files_then_key(survey.names.iter().cloned(), refuse_the_first);
    let mut seen = SEEN.with(|s| s.borrow().clone());
    seen.sort_unstable();
    assert_eq!(seen, names, "a refusal stopped the rest");
    assert_eq!(
        std::fs::read_dir(&dir).unwrap().count(),
        0,
        "a refusal left files behind"
    );
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// The survey passes on whatever names headers carry — it cannot do otherwise
/// without the password — and none of them is proof.
///
/// A surveyed name is a *vault key id*. Taken as a store name it is refused
/// outright, whatever it looks like: a bare UUID is not a name AgamemLock
/// creates a key under. The prefixed form `delete_tpm_key` actually opens is
/// accepted only when the id is UUID-shaped — and a key under that name exists
/// only if AgamemLock made it, which is what turns a name read from an
/// unauthenticated header into a request rather than an instruction.
#[test]
fn no_surveyed_name_is_proof_the_gate_accepts() {
    use crate::security::tpm::{deletion_permitted, store_name, TpmError};

    let dir = crate::platform::redirect_vault_dir("s4_survey_names");
    let names = [
        "0d0d0d0d-aaaa-bbbb-cccc-444444444444",
        "0E0E0E0E-AAAA-BBBB-CCCC-555555555555",
        "not-a-uuid-at-all-but-thirty-six-chr",
        "{0f0f0f0f-aaaa-bbbb-cccc-666666666666",
    ];
    for (i, name) in names.iter().enumerate() {
        std::fs::write(
            dir.join(format!("v{i}.agamemlock")),
            naming_tpm_key(&fixtures().a, name),
        )
        .unwrap();
    }
    let survey = tpm_key_names_to_delete();
    let is_uuid = |n: &str| {
        n.len() == 36
            && n.char_indices().all(|(i, c)| {
                if [8, 13, 18, 23].contains(&i) {
                    c == '-'
                } else {
                    c.is_ascii_hexdigit()
                }
            })
    };
    for name in &survey.names {
        // The surveyed name itself — a bare id — is never a deletable name.
        assert!(matches!(deletion_permitted(name), Err(TpmError::NotOwned)));
        let prefixed = deletion_permitted(&store_name(name));
        eprintln!(
            "[stress] surveyed {name:?}: prefixed form permitted = {}",
            prefixed.is_ok()
        );
        if is_uuid(name) {
            assert!(
                prefixed.is_ok(),
                "{name:?} is a UUID and its prefixed form was refused"
            );
        } else {
            assert!(
                prefixed.is_err(),
                "{name:?} is not a UUID and its prefixed form was accepted"
            );
        }
    }
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// A `vault-safety` copy an unlock writes — under its first name and under the
/// `-2` a claimed name forces — is inside what the panic wipe destroys. Two
/// fixes from different runs meet here: #183 writes the copy, #177/#179 decide
/// what the wipe reaches.
#[test]
fn the_copies_an_unlock_writes_are_destroyed_by_the_wipe() {
    use crate::stress::recovery::{newer_save_of_a, pass_str, unlock_through_the_lock_screen};
    use std::collections::BTreeMap;

    let mut files = BTreeMap::new();
    files.insert(VAULT_FILE.to_string(), fixtures().a.clone());
    files.insert(
        crate::vault::storage::VAULT_TMP.to_string(),
        newer_save_of_a().clone(),
    );
    // Claim this second's and the next few seconds' base names, so the copy
    // the unlock makes lands under a `-2` name.
    let now = chrono::Utc::now();
    for s in -1..=5 {
        let stamp = (now + chrono::Duration::seconds(s)).format("%Y-%m-%d-%H%M%S");
        files.insert(
            format!("vault-safety-{stamp}.agamemlock"),
            b"an earlier copy".to_vec(),
        );
    }
    let (mut app, dir) =
        unlock_through_the_lock_screen("s4_unlock_copies_wiped", &files, pass_str());
    assert_eq!(
        app.screen,
        crate::app::AppScreen::Main,
        "{}",
        app.lock_error
    );
    let suffixed: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with("-2.agamemlock"))
        .collect();
    assert_eq!(suffixed.len(), 1, "the unlock's copy was not suffixed");

    // As `execute_vault_wipe` does: lock first. On Windows the open session
    // holds the vault file without delete sharing until it is locked.
    app.lock();
    wipe_vault_files();
    let left: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().collect();
    assert!(left.is_empty(), "the wipe left {left:?}");
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

thread_local! {
    /// The worker [`wait_for_the_workers_write`] holds the wipe's window open
    /// across.
    ///
    /// The deleter `destroy_files_then_key` calls is a bare `fn` — it has to
    /// be, its signature is `tpm::delete_tpm_key`'s — so it cannot capture the
    /// job. It runs on the test's own thread, which is what this is for.
    ///
    /// Holding the receiver here is the one thing these tests do that the
    /// production sequence does not: `App::lock` drops it, and the worker's
    /// `send` then fails. Nothing the worker *writes* depends on that — `run`
    /// does the same work either way, and the `Outcome` is wiped on both paths
    /// — and keeping it is what lets the deleter tell that the worker has been
    /// all the way through its write, instead of waiting out a deadline for a
    /// file that is never going to appear.
    static WORKER: std::cell::RefCell<Option<crate::jobs::Pending>> =
        const { std::cell::RefCell::new(None) };
}

/// Blocks until the worker in [`WORKER`] has been through its write — whatever
/// it decided — then accepts the key.
///
/// Stands for the key deletions (one NCrypt call each, on hardware) that
/// occupy the window between the files being destroyed and `exit(0)`. This is
/// what makes the race the pins below describe a forced one rather than a
/// hoped-for one: the window is held open for the whole of the worker's write,
/// not for however long the test's scheduling happened to give it.
///
/// The deadline is a backstop against a worker that never answers, not the
/// wait itself.
#[allow(clippy::unnecessary_wraps)] // signature must match `tpm::delete_tpm_key`
fn wait_for_the_workers_write(_key_name: &str) -> Result<(), crate::security::tpm::TpmError> {
    let deadline = std::time::Instant::now() + std::time::Duration::from_mins(1);
    WORKER.with(|worker| {
        let worker = worker.borrow();
        let Some(pending) = worker.as_ref() else {
            return;
        };
        while std::time::Instant::now() < deadline {
            if !matches!(pending.collect(), crate::jobs::Collected::Waiting) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    });
    Ok(())
}

/// G-01 (UI) — **fixed**, and the assertion inverted.
///
/// What it pinned: a panic wipe confirmed while a job that rewrites the vault
/// was still running was followed by that job writing a complete vault back.
/// `execute_vault_wipe` locks with `App::lock` — the immediate teardown, which
/// lets the worker go on — destroys the files, deletes the keys, and exits. A
/// password change (or a restore) still deriving on its worker wrote its new
/// vault when it finished; landing after the files were destroyed and before
/// `exit(0)`, a complete vault under the new password was what the wipe left.
/// **Security → WIPE** stays enabled while a job runs: the top bar is live
/// beside the busy dialog.
///
/// What it guarantees now: **nothing openable is left, and nothing is left at
/// all.** The wipe still does not wait for the job — it is the duress feature —
/// and still uses `App::lock`. The write is what gives way:
/// `storage::begin_vault_destruction`, armed before anything is destroyed,
/// refuses the worker's `atomic_write` at the last point before either the
/// temp file or the live vault can exist, and the wipe sweeps the directory
/// once more after the key deletions. The assertion is non-existence rather
/// than "does not open", so a file written part-way cannot pass it.
///
/// **Forced**, and how — unchanged: the real job runs on its real worker, and
/// the wipe's own sequence runs here — `tpm_key_names_to_delete`, `App::lock`,
/// `destroy_files_then_key` — with a deleter that waits for the worker's write,
/// standing for the key deletions (NCrypt calls) that occupy the window between
/// destroying the files and exiting. Only `exit(0)` is left out. The deleter
/// now waits for the worker to *finish*, however it finished, since the write
/// it used to wait for no longer happens.
#[test]
fn a_wipe_during_a_password_change_leaves_the_new_vault_behind() {
    use crate::stress::recovery::{click_open_vault, pass_str};

    let dir = crate::platform::redirect_vault_dir("s4_wipe_during_job");
    std::fs::write(dir.join(VAULT_FILE), &fixtures().a).unwrap();
    // A bound safety copy, so the survey names a key and the deletions run.
    std::fs::write(
        dir.join("vault-safety-2026-01-01-000000.agamemlock"),
        naming_tpm_key(&fixtures().b, "0a0a0a0a-aaaa-bbbb-cccc-777777777777"),
    )
    .unwrap();
    let ctx = crate::app::test_context();
    let mut app = crate::app::App::with_context(&ctx, None);
    click_open_vault(&ctx, &mut app, pass_str());
    assert_eq!(app.screen, crate::app::AppScreen::Main);

    let _ = app.take_vault_file_lock();
    let pending = crate::jobs::spawn(
        &ctx,
        crate::jobs::Job::ChangePassword {
            current: zeroize::Zeroizing::new(pass_str().to_string()),
            new: zeroize::Zeroizing::new(OTHER.to_string()),
            vault_bytes: crate::vault::storage::read_vault_bytes().unwrap(),
        },
        None,
    );
    WORKER.with(|worker| *worker.borrow_mut() = Some(pending));

    // `execute_vault_wipe`, less the exit. The gate is armed first, before the
    // survey and before the teardown, exactly where the production sequence
    // arms it.
    crate::vault::storage::begin_vault_destruction();
    let names = tpm_key_names_to_delete();
    app.lock();
    destroy_files_then_key(names.names, wait_for_the_workers_write);

    // Not merely "does not open": not there. A partially written file must not
    // be able to pass this.
    let live = dir.join(VAULT_FILE);
    assert!(
        !live.exists(),
        "G-01: the wipe left {} behind",
        live.display()
    );
    assert!(
        !dir.join(crate::vault::storage::VAULT_TMP).exists(),
        "G-01: the wipe left the temp file behind — it is a complete vault too"
    );
    let left: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().collect();
    assert!(left.is_empty(), "G-01: the wipe left {left:?}");
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// The payload inside fixture `b`, for a job that has to be handed one.
fn fixture_payload() -> crate::notes::model::VaultPayload {
    let crate::vault::storage::UnlockResult::Real { payload, .. } =
        decode_for_stress(PASS, &fixtures().b).expect("the fixture opens");
    payload
}

/// G-01, the restore's rewrite rather than a password change.
///
/// A restore writes **two** complete vaults into the folder — the safety copy
/// of the vault it is replacing, through `storage::copy_to_unclaimed_name`,
/// and the restored vault itself through `storage::atomic_write` — so it
/// reaches the gate by a second path that a password change never touches.
/// Same fixture as the pin above: the real job on its real worker, the wipe's
/// own sequence, and a deleter that holds the window open across the worker's
/// write.
#[test]
fn a_wipe_during_a_restore_leaves_the_restored_vault_behind() {
    use crate::stress::recovery::{click_open_vault, pass_str};

    let dir = crate::platform::redirect_vault_dir("s4_wipe_during_restore");
    std::fs::write(dir.join(VAULT_FILE), &fixtures().a).unwrap();
    std::fs::write(
        dir.join("vault-safety-2026-01-01-000000.agamemlock"),
        naming_tpm_key(&fixtures().b, "0b0b0b0b-aaaa-bbbb-cccc-888888888888"),
    )
    .unwrap();
    let ctx = crate::app::test_context();
    let mut app = crate::app::App::with_context(&ctx, None);
    click_open_vault(&ctx, &mut app, pass_str());
    assert_eq!(
        app.screen,
        crate::app::AppScreen::Main,
        "{}",
        app.lock_error
    );

    let _ = app.take_vault_file_lock();
    let pending = crate::jobs::spawn(
        &ctx,
        crate::jobs::Job::RestoreVault {
            payload: Box::new(fixture_payload()),
            vault_uuid: [0x77u8; 16],
            vault_name: Some("Restored".to_string()),
            new_password: zeroize::Zeroizing::new(OTHER.to_string()),
        },
        None,
    );
    WORKER.with(|worker| *worker.borrow_mut() = Some(pending));

    // `execute_vault_wipe`, less the exit.
    crate::vault::storage::begin_vault_destruction();
    let names = tpm_key_names_to_delete();
    app.lock();
    destroy_files_then_key(names.names, wait_for_the_workers_write);

    let left: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().collect();
    assert!(
        left.is_empty(),
        "G-01: the wipe left {left:?} — a restore wrote the folder back"
    );
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// **Attempted, not forced.** A write that is already *inside* the filesystem
/// when the wipe arms the gate.
///
/// A writer thread puts a large vault through `storage::atomic_write` — large
/// enough that the `write_all` and the `sync_all` take real time — and this
/// thread arms the gate the moment the temp file appears, which is after the
/// writer's own check and while it is inside the call that follows it. The
/// wipe's sequence then runs as it does in production: destroy, the window the
/// key deletions occupy, sweep.
///
/// The interleaving is not forced, and cannot be from outside `atomic_write`:
/// arming between the check before the rename and the rename itself would need
/// a hook inside that function. What is asserted is the post-condition that
/// holds however the round falls — the folder is empty afterwards — and which
/// side caught it is counted and reported.
#[test]
fn a_write_already_in_the_filesystem_when_the_wipe_arms_leaves_nothing() {
    use crate::vault::storage::ERR_VAULT_DESTROYED;
    const ROUNDS: usize = 6;
    // Big enough to spend real time in `write_all` and `sync_all`, small
    // enough not to make the suite about disk throughput.
    const PADDED: usize = 24 * 1024 * 1024;

    let mut refused = 0usize;
    let mut landed_and_undone = 0usize;
    for round in 0..ROUNDS {
        let dir = crate::platform::redirect_vault_dir(&format!("s4_write_in_flight_{round}"));
        std::fs::write(dir.join(VAULT_FILE), &fixtures().a).unwrap();

        let mut big = fixtures().b.clone();
        big.resize(PADDED, 0x5A);
        let writer = {
            let (dir, override_dir) = (dir.clone(), crate::platform::vault_dir_override());
            std::thread::spawn(move || {
                crate::platform::adopt_vault_dir_override(override_dir);
                crate::vault::storage::atomic_write(&dir, &big)
            })
        };

        // Arm the moment the writer is inside the call that creates the temp
        // file, rather than before it started.
        let tmp = dir.join(crate::vault::storage::VAULT_TMP);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        while std::time::Instant::now() < deadline
            && std::fs::metadata(&tmp).is_ok_and(|m| m.len() == 0)
        {
            std::hint::spin_loop();
        }
        crate::vault::storage::begin_vault_destruction();

        // The wipe's own sequence, less the keys and the exit.
        wipe_vault_files();
        let wrote = writer.join().unwrap();
        wipe_vault_files();

        match &wrote {
            Err(e) if e == ERR_VAULT_DESTROYED => refused += 1,
            Err(e) => panic!("the write failed for an unrelated reason: {e}"),
            Ok(()) => landed_and_undone += 1,
        }
        let left: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().collect();
        assert!(
            left.is_empty(),
            "round {round}: a write racing the wipe left {left:?}"
        );
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }
    eprintln!(
        "[g01] a write in flight when the gate was armed: refused in {refused}/{ROUNDS} rounds, \
         landed and was swept in {landed_and_undone}/{ROUNDS}"
    );
}

/// A wipe with **no job out**: every vault file destroyed, every key the
/// folder names deleted, control back at the `exit(0)` — and the gate and the
/// sweep between them cost nothing worth measuring.
///
/// The two numbers are printed rather than asserted, for the same reason
/// `storage::tests::measure_save_latency` is: a wall-clock assertion on a
/// shared runner is decided by the runner's neighbours. What the added sweep
/// actually does with no job out is scan an empty directory, and that is what
/// the second number measures.
#[test]
fn a_wipe_with_no_job_out_destroys_everything_and_adds_no_measurable_delay() {
    /// How many sweeps the marginal cost below is averaged over.
    const SWEEPS: u32 = 20;

    let dir = crate::platform::redirect_vault_dir("s4_wipe_no_job");
    let key = "0c0c0c0c-aaaa-bbbb-cccc-999999999999";
    let vault_files = [
        VAULT_FILE,
        crate::vault::storage::VAULT_TMP,
        "vault-safety-2026-01-01-000000.agamemlock",
        "a backup saved here.agamemlock",
    ];
    std::fs::write(dir.join(VAULT_FILE), naming_tpm_key(&fixtures().a, key)).unwrap();
    for name in &vault_files[1..] {
        std::fs::write(dir.join(name), &fixtures().b).unwrap();
    }
    std::fs::write(dir.join("notes.txt"), b"not ours").unwrap();

    crate::vault::storage::begin_vault_destruction();
    let survey = tpm_key_names_to_delete();
    assert!(survey.names.contains(key));
    ASKED.with(|asked| asked.borrow_mut().clear());

    let started = std::time::Instant::now();
    destroy_files_then_key(survey.names, record);
    let whole = started.elapsed();

    for name in vault_files {
        assert!(!dir.join(name).exists(), "{name} survived");
    }
    assert!(
        dir.join("notes.txt").exists(),
        "the wipe destroyed a file that is not vault content"
    );
    assert!(
        ASKED.with(|asked| asked.borrow().iter().any(|k| k == key)),
        "the key was not deleted"
    );

    // What the final sweep adds to a wipe with no job out: one scan of a
    // directory that no longer holds anything to destroy.
    let started = std::time::Instant::now();
    for _ in 0..SWEEPS {
        wipe_vault_files();
    }
    let sweep = started.elapsed() / SWEEPS;
    eprintln!(
        "[g01] a wipe with no job out: {whole:?} for destroy + keys + sweep; \
         the added sweep alone {sweep:?} (reported, not asserted)"
    );

    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// A wipe beside a job that **fails** completes exactly as one beside a job
/// that succeeds: the failure is the worker's business, and the wipe neither
/// waits for it to be reported nor is stopped by it.
///
/// The job is a password change with the wrong current password, so the worker
/// spends a derivation and then writes nothing at all.
#[test]
fn a_wipe_while_a_job_that_fails_is_out_still_completes() {
    use crate::stress::recovery::{click_open_vault, pass_str};

    let dir = crate::platform::redirect_vault_dir("s4_wipe_failing_job");
    std::fs::write(dir.join(VAULT_FILE), &fixtures().a).unwrap();
    let ctx = crate::app::test_context();
    let mut app = crate::app::App::with_context(&ctx, None);
    click_open_vault(&ctx, &mut app, pass_str());
    assert_eq!(
        app.screen,
        crate::app::AppScreen::Main,
        "{}",
        app.lock_error
    );

    let _ = app.take_vault_file_lock();
    let pending = crate::jobs::spawn(
        &ctx,
        crate::jobs::Job::ChangePassword {
            current: zeroize::Zeroizing::new("not the current password".to_string()),
            new: zeroize::Zeroizing::new(OTHER.to_string()),
            vault_bytes: crate::vault::storage::read_vault_bytes().unwrap(),
        },
        None,
    );
    WORKER.with(|worker| *worker.borrow_mut() = Some(pending));

    crate::vault::storage::begin_vault_destruction();
    let names = tpm_key_names_to_delete();
    app.lock();
    destroy_files_then_key(names.names, wait_for_the_workers_write);

    let left: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().collect();
    assert!(left.is_empty(), "the wipe left {left:?}");
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

thread_local! {
    /// What the write attempted from inside the wipe's window reported.
    static LANDED: std::cell::RefCell<Option<Result<(), String>>> =
        const { std::cell::RefCell::new(None) };
}

/// A deleter that writes a complete vault back, from exactly where a worker's
/// write would land: after the files are destroyed and before the exit.
#[allow(clippy::unnecessary_wraps)] // signature must match `tpm::delete_tpm_key`
fn write_the_vault_back(_key_name: &str) -> Result<(), crate::security::tpm::TpmError> {
    let wrote = crate::vault::storage::write_vault_bytes(&fixtures().b);
    LANDED.with(|landed| *landed.borrow_mut() = Some(wrote));
    Ok(())
}

/// A write that lands in the one window the wipe has — between the files being
/// destroyed and `exit(0)` — writes nothing, and nothing is there afterwards.
///
/// Both halves, as the mechanism claims: the write is **refused** with
/// `storage::ERR_VAULT_DESTROYED` rather than reported as made, and the folder
/// is empty when the wipe returns. The refusal is the gate; the empty folder is
/// the gate and the sweep together.
#[test]
fn a_write_that_lands_between_the_destruction_and_the_exit_writes_nothing() {
    let dir = crate::platform::redirect_vault_dir("s4_write_in_the_window");
    std::fs::write(dir.join(VAULT_FILE), &fixtures().a).unwrap();
    std::fs::write(
        dir.join("vault-safety-2026-01-01-000000.agamemlock"),
        naming_tpm_key(&fixtures().b, "0d0d0d0d-aaaa-bbbb-cccc-aaaaaaaaaaaa"),
    )
    .unwrap();

    crate::vault::storage::begin_vault_destruction();
    let survey = tpm_key_names_to_delete();
    LANDED.with(|landed| *landed.borrow_mut() = None);
    destroy_files_then_key(survey.names, write_the_vault_back);

    let reported = LANDED.with(|landed| landed.borrow().clone());
    assert_eq!(
        reported.expect("the write must have been attempted"),
        Err(crate::vault::storage::ERR_VAULT_DESTROYED.to_string()),
        "a write inside the wipe's window was not refused"
    );
    let left: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().collect();
    assert!(left.is_empty(), "the wipe left {left:?}");
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// Why the Windows vault-file lock is **not** the mechanism, pinned so the
/// reasoning cannot quietly stop being true.
///
/// The obvious fix for G-01 would have been an operating-system exclusion the
/// worker has to hold to write at all: the wipe takes it before destroying
/// anything and holds it through `exit(0)`, and the worker's write fails
/// instead of landing. That is the only shape that makes the race impossible
/// rather than narrow, and this repository does not have it.
///
/// `vault_file_lock` is a read handle on `vault.agamemlock` opened without
/// `FILE_SHARE_DELETE`. It is held by the **UI thread**, released before a job
/// is spawned and re-acquired when the outcome lands, so a worker's write never
/// passes through it — which is what the two assertions below say. It also
/// exists only on Windows, it blocks deletion rather than a rename onto the
/// path, and after the wipe has deleted the vault there is no file left to hold
/// a handle on. See `storage::acquire_vault_file_lock`.
#[test]
fn the_vault_file_lock_is_not_on_a_workers_write_path() {
    /// Everything above the file's own `#[cfg(test)] mod`, comments stripped.
    fn production_code(source: &str) -> Vec<&str> {
        source
            .lines()
            .take_while(|l| *l != "#[cfg(test)]")
            .map(|l| l.split("//").next().unwrap_or(""))
            .collect()
    }

    // Nothing a job does — not `Job`, not `run`, not `spawn` — touches the
    // handle. There is therefore nothing for the wipe to take that a worker
    // would have to wait for.
    let mentions: Vec<&str> = production_code(include_str!("../jobs.rs"))
        .into_iter()
        .filter(|l| l.contains("vault_file_lock"))
        .collect();
    assert!(
        mentions.is_empty(),
        "a job now touches the vault file lock; the G-01 mechanism should be \
         reconsidered: {mentions:?}"
    );

    // And off Windows there is no handle at all, so it could not have been the
    // portable answer either.
    //
    // Scanned line by line, never as one string with a `\n` in the needle:
    // `.gitattributes` turns end-of-line translation off for `vendor/` only, so
    // a Windows checkout has CRLF here and a needle spanning two lines would
    // never match. `str::lines` drops the `\r`; every other source scan in this
    // repository is written the same way.
    let storage: Vec<&str> = include_str!("../vault/storage.rs").lines().collect();
    let start = storage
        .iter()
        .position(|l| l.trim_end() == "#[cfg(not(target_os = \"windows\"))]")
        .filter(|i| storage[i + 1].starts_with("pub fn acquire_vault_file_lock()"))
        .expect("the non-Windows vault file lock must exist");
    let len = storage[start..]
        .iter()
        .position(|l| l.trim_end() == "}")
        .expect("the non-Windows vault file lock must end");
    assert!(
        storage[start..start + len]
            .iter()
            .any(|l| l.contains("None")),
        "the non-Windows vault file lock is no longer a no-op"
    );
}

/// **Attempted, not forced** (Unix) — and now asserted.
///
/// What it probed: the link check and the overwrite were two separate looks at a
/// path. `wipe_targets` asked `must_not_follow` without resolving, and
/// `destroy_file` later opened the path again, following whatever was there by
/// then. A thread swaps one vault-shaped entry between a regular file and a
/// symlink to a file outside the folder, as fast as it can, while the wipe runs;
/// repeated.
///
/// What it guarantees now: **the outside file is never written through, in any
/// round.** There is no second look to lose the race with — the link status, the
/// link count and the length all come off the handle the passes are written
/// through, and off Unix the entry is checked against that handle rather than the
/// handle against the entry. The interleaving is still not forced, so the count
/// of rounds in which the swap actually landed in the window is reported rather
/// than asserted; `a_swap_between_the_decision_and_the_action_is_not_written_through`
/// forces the same interleaving deterministically.
#[cfg(unix)]
#[test]
fn the_link_check_and_the_overwrite_race_a_swapped_entry() {
    const ROUNDS: usize = 40;
    const OUTSIDE: &[u8] = b"outside the vault folder";
    let mut written_through = 0;
    let mut flips_total = 0u64;
    let mut a_link_was_there = 0;
    for round in 0..ROUNDS {
        let dir = crate::platform::redirect_vault_dir(&format!("s4_link_race_{round}"));
        let outside = dir.parent().unwrap().join("victim.txt");
        std::fs::write(&outside, OUTSIDE).unwrap();
        std::fs::write(dir.join(VAULT_FILE), &fixtures().a).unwrap();
        let entry = dir.join("swapped.agamemlock");
        std::fs::write(&entry, &fixtures().b).unwrap();

        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flips = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
        let flipper = {
            let (stop, flips, entry, outside) =
                (stop.clone(), flips.clone(), entry.clone(), outside.clone());
            std::thread::spawn(move || {
                let mut link = false;
                while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                    let _ = std::fs::remove_file(&entry);
                    if link {
                        let _ = std::os::unix::fs::symlink(&outside, &entry);
                    } else {
                        let _ = std::fs::write(&entry, &fixtures().b);
                    }
                    link = !link;
                    flips.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                }
            })
        };
        wipe_vault_files();
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
        flipper.join().unwrap();
        flips_total += flips.load(std::sync::atomic::Ordering::Relaxed);
        // A symlink still sitting at the entry once the flipper has stopped is a
        // round in which the wipe met one and declined it rather than unlinking
        // it — evidence the swap reached the window, not proof of it.
        if std::fs::symlink_metadata(&entry).is_ok_and(|m| m.file_type().is_symlink()) {
            a_link_was_there += 1;
        }
        if std::fs::read(&outside).unwrap() != OUTSIDE {
            written_through += 1;
        }
        assert_eq!(
            std::fs::read(&outside).unwrap(),
            OUTSIDE,
            "round {round}: the wipe wrote through a swapped-in link"
        );
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }
    eprintln!(
        "[g06] link swap race: {ROUNDS} rounds, {flips_total} swaps performed \
         ({} per round), a link was at the entry afterwards in \
         {a_link_was_there}/{ROUNDS} rounds, written through in \
         {written_through}/{ROUNDS}",
        flips_total / ROUNDS as u64
    );
    assert_eq!(written_through, 0);
}

/// **Forced** (Unix). The entry is swapped for a symlink in the exact window the
/// report describes: after the wipe has decided about a file and before it acts
/// on it.
///
/// This needs no hook and no scheduling luck, because deciding and acting are no
/// longer one path-based step: `open_candidate` returns the handle the decision
/// was read from, and `act_on` is handed that handle. Swapping the entry between
/// the two calls *is* the race, at the one instant it exists.
///
/// Both halves of "acted on the file it decided about, or refused" are asserted.
/// The file the handle is on is read back through a descriptor opened before the
/// swap — after the wipe there is no name left for it — and its bytes are gone;
/// the file the symlink points at is byte-identical.
#[cfg(unix)]
#[test]
fn a_swap_between_the_decision_and_the_action_is_not_written_through() {
    use std::io::{Read, Seek};
    const OUTSIDE: &[u8] = b"someone else's file, outside the vault folder";

    let dir = crate::platform::redirect_vault_dir("s4_forced_swap");
    let outside = dir.parent().unwrap().join("victim.txt");
    std::fs::write(&outside, OUTSIDE).unwrap();
    let entry = dir.join("swapped.agamemlock");
    std::fs::write(&entry, &fixtures().b).unwrap();
    let mut witness = std::fs::File::open(&entry).unwrap();

    // The decision, on a handle.
    let decided = open_candidate(&entry).expect("the entry is an ordinary file");

    // The swap, in the window between the decision and the action.
    std::fs::remove_file(&entry).unwrap();
    std::os::unix::fs::symlink(&outside, &entry).unwrap();

    // The action.
    let outcome = act_on(
        &entry,
        Ok(decided),
        1,
        &mut std::collections::BTreeSet::new(),
    );

    assert_eq!(
        std::fs::read(&outside).unwrap(),
        OUTSIDE,
        "the wipe wrote through the link swapped in after it decided"
    );
    let mut left = Vec::new();
    witness.seek(std::io::SeekFrom::Start(0)).unwrap();
    witness.read_to_end(&mut left).unwrap();
    assert_ne!(
        left,
        fixtures().b,
        "the wipe did not act on the file it decided about"
    );
    assert_eq!(outcome, Destruction::Destroyed);
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

// ── The Windows half of the decision-to-action window (run 03) ───────────────
//
// The two tests above exercise that window on Unix, with a symlink. The two
// platforms close it by different means and only one of them had evidence:
//
// * **Off Windows** `std` has no `O_NOFOLLOW`, so the open follows whatever is
//   at the path and the missing piece is put back afterwards — the entry is
//   compared against the handle by device and inode.
// * **On Windows** the open itself does not traverse a reparse point
//   (`FILE_FLAG_OPEN_REPARSE_POINT`), so the handle *is* the entry at that name
//   and one `GetFileInformationByHandle` answers the whole decision. There is no
//   second look to lose a race with.
//
// So the Unix runs were evidence for the Unix arm of `open_candidate_with` and
// for nothing else, and that was carried as a gap in evidence — the only one in
// the programme whose finding could mean data loss **outside** the vault
// directory. The four tests below are its Windows twin.
//
// **A junction, not a file symlink, and that is the point.** `mklink /J` needs
// no elevation and no Developer Mode, so a junction is the reparse point an
// ordinary local user can actually plant; `mklink` without a flag needs
// `SeCreateSymbolicLinkPrivilege`, which is why the file-symlink test in
// `wipe.rs` is conditional and these are not.

/// A directory junction at `link` pointing at `target`.
///
/// `mklink /J` through `cmd`, which is the only way to ask for one without
/// calling `DeviceIoControl` by hand. It needs no elevation, so a failure here
/// is a real failure and is asserted rather than skipped — the same judgement
/// `wipe::tests::a_junction_in_the_vault_folder_is_not_followed` already makes.
#[cfg(target_os = "windows")]
fn make_junction(link: &std::path::Path, target: &std::path::Path) {
    let made = std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(link)
        .arg(target)
        .output()
        .expect("mklink must be runnable");
    assert!(
        made.status.success(),
        "mklink /J {} {} failed: {made:?}",
        link.display(),
        target.display()
    );
}

/// A directory outside the vault folder, holding one file that is not the
/// application's and must not be touched.
#[cfg(target_os = "windows")]
fn a_victim_outside(
    dir: &std::path::Path,
    label: &str,
) -> (std::path::PathBuf, std::path::PathBuf) {
    const OUTSIDE: &[u8] = b"someone else's file, outside the vault folder";
    let elsewhere = dir
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join(format!("agamemlock_elsewhere_{label}"));
    let _ = std::fs::remove_dir_all(&elsewhere);
    std::fs::create_dir_all(&elsewhere).unwrap();
    let victim = elsewhere.join("victim.txt");
    std::fs::write(&victim, OUTSIDE).unwrap();
    (elsewhere, victim)
}

/// Asserts the file outside the vault folder is byte-for-byte what it was, and
/// is still there at all.
///
/// Both halves, because the wipe has two ways to reach past a name: writing
/// three passes through it, and unlinking it. A test that checked only the bytes
/// would pass while the file was deleted.
#[cfg(target_os = "windows")]
fn assert_the_victim_is_untouched(victim: &std::path::Path, what: &str) {
    const OUTSIDE: &[u8] = b"someone else's file, outside the vault folder";
    assert!(
        victim.exists(),
        "{what}: the file outside the vault folder was deleted through the junction"
    );
    assert_eq!(
        std::fs::read(victim).unwrap(),
        OUTSIDE,
        "{what}: the wipe wrote through the junction to a file outside the vault folder"
    );
}

/// **Forced** (Windows). A junction swapped into the entry in the exact window
/// between the decision and the action is neither written through nor deleted
/// through.
///
/// The Windows twin of
/// `a_swap_between_the_decision_and_the_action_is_not_written_through`, and it
/// needs no hook and no scheduling luck for the same reason that one does not:
/// deciding and acting are two calls, `open_candidate` returns the handle the
/// decision was read from, and `act_on` is handed that handle. Swapping the
/// entry between them *is* the race, at the one instant it exists.
///
/// The swap is a **rename** rather than a delete followed by a `mklink`, and the
/// reason is a Windows property worth knowing: a file deleted while a handle is
/// open enters a delete-pending state and **keeps its directory entry** until
/// the last handle closes, so `mklink /J` at that name would fail with "file
/// already exists" and the test would prove nothing. Renaming the decided file
/// out of the way frees the name at once, and has the second virtue of leaving
/// the file readable by path afterwards — which is how what the wipe did to it
/// is checked.
///
/// Three things are asserted and the fourth is reported:
///
/// 1. The file outside the vault folder is byte-identical, so nothing was
///    written through the junction.
/// 2. It still exists, so nothing was unlinked through the junction.
/// 3. The file the wipe *decided* about was destroyed, so the handle is what it
///    acted on. Without this the test would pass on a wipe that did nothing at
///    all.
/// 4. The `Destruction` it reported is printed rather than asserted. Whether
///    `std::fs::remove_file` removes a directory junction is a detail of `std`
///    and of the Windows version, both answers are safe — the junction is left
///    in place, or the junction alone is removed and its target is not — and
///    neither is this test's subject.
#[cfg(target_os = "windows")]
#[test]
fn a_junction_swapped_in_between_the_decision_and_the_action_is_not_written_through() {
    let dir = crate::platform::redirect_vault_dir("s4_forced_junction_swap");
    let (elsewhere, victim) = a_victim_outside(&dir, "forced_junction_swap");

    let entry = dir.join("swapped.agamemlock");
    std::fs::write(&entry, &fixtures().b).unwrap();

    // The decision, on a handle. Everything rule 1 and rule 2 turn on was read
    // from it here, before anything moved.
    let decided = open_candidate(&entry).expect("the entry is an ordinary file");

    // The swap, in the window between the decision and the action.
    let moved_aside = elsewhere
        .parent()
        .unwrap()
        .join("the file the wipe decided about.bin");
    let _ = std::fs::remove_file(&moved_aside);
    std::fs::rename(&entry, &moved_aside).expect("the decided file must move out of the name");
    make_junction(&entry, &elsewhere);

    // The action.
    let outcome = act_on(
        &entry,
        Ok(decided),
        1,
        &mut std::collections::BTreeSet::new(),
    );

    assert_the_victim_is_untouched(&victim, "a junction swapped in after the decision");
    assert_ne!(
        std::fs::read(&moved_aside).unwrap(),
        fixtures().b,
        "the wipe did not act on the file it decided about"
    );
    eprintln!("[g04] forced junction swap: act_on reported {outcome:?}");

    let _ = std::fs::remove_dir(&entry);
    let _ = std::fs::remove_file(&moved_aside);
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    let _ = std::fs::remove_dir_all(&elsewhere);
}

/// **Forced** (Windows). A junction already at the entry when the wipe looks is
/// refused by the one look, off the handle rather than off the path.
///
/// This is the Windows mechanism's central claim and nothing asserted it at this
/// level. `wipe::tests::a_junction_in_the_vault_folder_is_not_followed` asserts
/// the outcome through `wipe_targets`, which refuses the path with
/// `must_not_follow` — a **path-based** check, and therefore evidence about a
/// different mechanism from the one that closes the race. What closes the race
/// is that `open_candidate` opens the junction *as itself*
/// (`FILE_FLAG_OPEN_REPARSE_POINT`) and reads `FILE_ATTRIBUTE_REPARSE_POINT`
/// back from `GetFileInformationByHandle`, so even with the path check removed
/// the entry would be declined. That is what this asserts.
///
/// `FILE_FLAG_BACKUP_SEMANTICS` is what makes it reach the attribute check at
/// all: a junction is a directory, and without that flag the open would fail
/// and the entry would come back `Unopenable` — unlinked rather than refused,
/// which is a different and weaker answer.
#[cfg(target_os = "windows")]
#[test]
fn a_junction_at_the_entry_is_refused_by_the_one_look_not_by_the_path_check() {
    let dir = crate::platform::redirect_vault_dir("s4_junction_one_look");
    let (elsewhere, victim) = a_victim_outside(&dir, "junction_one_look");

    let entry = dir.join("looks-like-a-vault.agamemlock");
    make_junction(&entry, &elsewhere);

    match open_candidate(&entry) {
        Err(NotOpened::NotFollowed) => {}
        Err(other) => panic!(
            "a junction must be refused as NotFollowed, not as {other:?} — \
             `Unopenable` would mean the attribute check was never reached"
        ),
        Ok(_) => panic!("a junction was opened as an ordinary file to be destroyed"),
    }

    // …and the answer `act_on` gives that refusal is "survived", with nothing
    // written and nothing unlinked.
    let outcome = act_on(
        &entry,
        Err(NotOpened::NotFollowed),
        1,
        &mut std::collections::BTreeSet::new(),
    );
    assert_eq!(outcome, Destruction::Survived);
    assert_the_victim_is_untouched(&victim, "a junction at the entry");
    assert!(
        std::fs::symlink_metadata(&entry).is_ok(),
        "the junction itself was removed, which rule 1 says it must not be"
    );

    let _ = std::fs::remove_dir(&entry);
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    let _ = std::fs::remove_dir_all(&elsewhere);
}

/// **Forced** (Windows). The one path-based step left in `act_on` does not
/// delete through a junction swapped in under it.
///
/// `act_on`'s `NotOpened::Unopenable` arm is the only place the wipe still acts
/// on a **name** rather than on a handle: overwriting is out of reach, so the
/// weaker guarantee — `std::fs::remove_file(path)` — is attempted anyway, and
/// that is right, because a file that cannot be opened must not thereby be
/// spared. It does mean there is a window between the failed open and that
/// `remove_file`, and on Windows a junction is what an unprivileged local user
/// can put in it.
///
/// What holds is that `remove_file` does not traverse a reparse point: it
/// removes the junction or it fails, and either way the directory the junction
/// named keeps its contents. Asserted over the file inside that directory,
/// because that is what would be lost.
#[cfg(target_os = "windows")]
#[test]
fn a_junction_swapped_in_under_the_unopenable_arm_is_not_deleted_through() {
    let dir = crate::platform::redirect_vault_dir("s4_junction_unopenable");
    let (elsewhere, victim) = a_victim_outside(&dir, "junction_unopenable");

    let entry = dir.join("could-not-be-opened.agamemlock");
    make_junction(&entry, &elsewhere);

    // The decision the wipe reached — a file it could not open — with the
    // junction now at the name its `remove_file` will use.
    let outcome = act_on(
        &entry,
        Err(NotOpened::Unopenable),
        1,
        &mut std::collections::BTreeSet::new(),
    );

    assert_the_victim_is_untouched(&victim, "a junction under the Unopenable arm");
    assert!(
        elsewhere.is_dir(),
        "the directory the junction named was removed"
    );
    eprintln!("[g04] junction under the Unopenable arm: act_on reported {outcome:?}");

    let _ = std::fs::remove_dir(&entry);
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    let _ = std::fs::remove_dir_all(&elsewhere);
}

/// **Attempted, not forced** (Windows) — the junction equivalent of
/// `the_link_check_and_the_overwrite_race_a_swapped_entry`.
///
/// A thread swaps one vault-shaped entry between an ordinary file and a
/// junction pointing outside the vault folder, as fast as it can, while a real
/// `wipe_vault_files()` runs; repeated over forty rounds. The interleaving is
/// not forced, so the number of rounds in which a junction was still at the
/// entry when the flipper stopped is **reported** rather than asserted —
/// evidence the swap reached the window, not proof of it. The forced test above
/// is what proves the one instant.
///
/// The junction is made once per round with `mklink /J` and then **renamed**
/// into and out of the entry, rather than created and destroyed each flip. One
/// `cmd` process per flip would be tens of milliseconds, which is slower than
/// the whole wipe it is supposed to race; a rename is a single metadata
/// operation. The junction `mklink /J` makes is the same junction either way.
#[cfg(target_os = "windows")]
#[test]
fn the_junction_swap_race_against_a_wipe_in_flight() {
    junction_swap_race(40);
}

/// **Attempted, heavy** (Windows). The same race at the scheduled tier's case
/// count.
///
/// The gate's forty rounds are enough to show the mechanism holding and cheap
/// enough for a pull request; a race is worth more rounds than a gate can
/// afford, so the heavy run (by hand, `-- --ignored heavy_`) runs this on
/// Windows. `AGAMEMLOCK_STRESS_HEAVY_CASES` overrides the count, as it does for
/// every heavy property.
#[cfg(target_os = "windows")]
#[test]
#[ignore = "heavy: thousands of wipes, each with a junction swapped under it"]
fn heavy_the_junction_swap_race_against_a_wipe_in_flight() {
    junction_swap_race(crate::stress::config::heavy_cases(2_000) as usize);
}

/// `rounds` rounds of the junction swap race, shared by both tiers so neither
/// can drift from the other.
#[cfg(target_os = "windows")]
fn junction_swap_race(rounds: usize) {
    let mut flips_total = 0u64;
    let mut a_junction_was_there = 0;

    for round in 0..rounds {
        let dir = crate::platform::redirect_vault_dir(&format!("s4_junction_race_{round}"));
        let (elsewhere, victim) = a_victim_outside(&dir, &format!("junction_race_{round}"));
        std::fs::write(dir.join(VAULT_FILE), &fixtures().a).unwrap();

        // The entry under attack, and the junction parked outside the vault
        // folder so the wipe's own scan never claims it.
        let entry = dir.join("swapped.agamemlock");
        std::fs::write(&entry, &fixtures().b).unwrap();
        let parking = elsewhere.parent().unwrap().join("parked");
        let _ = std::fs::remove_dir_all(&parking);
        std::fs::create_dir_all(&parking).unwrap();
        let parked = parking.join("junction");
        make_junction(&parked, &elsewhere);

        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flips = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
        let flipper = {
            let (stop, flips, entry, parked) =
                (stop.clone(), flips.clone(), entry.clone(), parked.clone());
            std::thread::spawn(move || {
                let mut junction_is_at_the_entry = false;
                while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                    if junction_is_at_the_entry {
                        // Put the ordinary file back.
                        if std::fs::rename(&entry, &parked).is_ok() {
                            let _ = std::fs::write(&entry, &fixtures().b);
                            junction_is_at_the_entry = false;
                        }
                    } else {
                        // Swap the junction in.
                        let _ = std::fs::remove_file(&entry);
                        if std::fs::rename(&parked, &entry).is_ok() {
                            junction_is_at_the_entry = true;
                        }
                    }
                    flips.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                }
            })
        };
        wipe_vault_files();
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
        flipper.join().unwrap();
        flips_total += flips.load(std::sync::atomic::Ordering::Relaxed);

        // A junction still at the entry once the flipper has stopped is a round
        // in which the wipe met one and declined it rather than unlinking it.
        if std::fs::symlink_metadata(&entry).is_ok_and(|m| m.is_dir()) {
            a_junction_was_there += 1;
        }
        assert_the_victim_is_untouched(&victim, &format!("round {round}"));

        let _ = std::fs::remove_dir(&entry);
        let _ = std::fs::remove_dir(&parked);
        let _ = std::fs::remove_dir_all(&parking);
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
        let _ = std::fs::remove_dir_all(&elsewhere);
    }

    eprintln!(
        "[g04] junction swap race: {rounds} rounds, {flips_total} swaps performed \
         ({} per round), a junction was at the entry afterwards in \
         {a_junction_was_there}/{rounds} rounds",
        flips_total / rounds as u64
    );
}
