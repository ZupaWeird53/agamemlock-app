//! S1 — the file-size bound in front of `secure_import`.
//!
//! # Invariant
//!
//! `MAX_EXCHANGE_FILE_BYTES` documents itself as "bounding what a hostile or
//! corrupt file can make the process allocate". Both places an `.agasec` file
//! is opened — `ui::main_window::import_file_at` (the Get / Import picker) and
//! `ui::lock_screen::open_pending_file` (`App::pending_file`, what Explorer
//! hands the process) — read it through
//! `backup::secure_exchange::read_file_under_its_cap`, which decides the file's
//! kind from its eight-byte magic and enforces that kind's cap on metadata
//! before reading the rest. Until F-06 was fixed both called
//! `vault::storage::reject_oversized_file` and then read the whole file, so the
//! bound that held in front of the read was the 128 MiB vault cap.

use super::alloc_probe::largest_allocation_during;
use super::scratch;
use crate::backup::secure_exchange::{
    read_file_under_its_cap, ReadRefused, MAX_EXCHANGE_FILE_BYTES,
};
use crate::vault::format::MAX_VAULT_FILE_BYTES;
use crate::vault::storage::reject_oversized_file;

/// Writes `magic` at the start of a file and extends it, sparsely, to `len`
/// bytes: no disk space spent beyond the first block, and nothing a gate that
/// reads only metadata and eight bytes would ever touch.
fn sparse_with_magic(path: &std::path::Path, magic: &[u8], len: u64) {
    use std::io::Write;
    let mut file = std::fs::File::create(path).unwrap();
    file.write_all(magic).unwrap();
    file.set_len(len).unwrap();
}

/// The bound every refusal here is held to: well under what reading even the
/// exchange cap's worth of file would take.
const DECIDING_BOUND: usize = 64 * 1024;

/// F-06 (FILE) — **fixed**. The gate in front of the read used to be the
/// **vault** cap, 128 MiB, not the exchange cap, 1 MiB, so an `.agasec` file up
/// to 128 times the size the exchange format can ever need was read into memory
/// whole before anything refused it.
///
/// What it guarantees now: the gate the import paths use,
/// `read_file_under_its_cap`, refuses a 127 MiB `.agasec` on metadata alone,
/// allocating under 64 KiB to decide. Still a sparse file; it now begins with
/// the `AGAMSEC1` magic, because the gate judges a file by its content and a
/// file of zeros named `.agasec` is — correctly — not judged an `.agasec` at all.
#[test]
fn finding_f06_an_agasec_file_is_read_under_the_vault_cap_not_the_exchange_cap() {
    let dir = scratch("exchange_io_f03");
    let path = dir.join("big.agasec");
    let len = MAX_VAULT_FILE_BYTES - 1024 * 1024;
    sparse_with_magic(&path, b"AGAMSEC1", len);

    assert!(len > (MAX_EXCHANGE_FILE_BYTES as u64) * 100);
    // The vault cap alone would still let it through — that is not the gate.
    assert!(reject_oversized_file(&path).is_ok());
    let (result, largest) = largest_allocation_during(|| read_file_under_its_cap(&path));
    assert!(
        matches!(result, Err(ReadRefused::ExchangeTooLarge)),
        "F-06: a {len}-byte .agasec file passes the size gate the import paths use"
    );
    assert!(
        largest < DECIDING_BOUND,
        "F-06: the gate allocated {largest} bytes deciding"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// The half that does hold: past the vault cap, the gate refuses on metadata
/// alone. The file is sparse and larger than the cap, so a gate that read it
/// first would have allocated 128 MiB before answering.
#[test]
fn past_the_vault_cap_the_gate_refuses_on_metadata_alone() {
    let dir = scratch("exchange_io_over_cap");
    let path = dir.join("huge.agasec");
    let file = std::fs::File::create(&path).unwrap();
    file.set_len(MAX_VAULT_FILE_BYTES + 1).unwrap();
    drop(file);

    let (result, largest) =
        super::alloc_probe::largest_allocation_during(|| reject_oversized_file(&path));
    assert!(result.is_err());
    assert!(
        largest < 64 * 1024,
        "the gate allocated {largest} bytes deciding"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// The exchange cap is exact: a file of exactly `MAX_EXCHANGE_FILE_BYTES` is
/// read, one byte more is refused — both magics the router treats as an
/// exchange file.
#[test]
fn the_exchange_cap_is_exact() {
    let dir = scratch("exchange_io_exact");
    for magic in [b"AGAMSEC1", b"ZELDASEC"] {
        let at = dir.join("at.agasec");
        sparse_with_magic(&at, magic, MAX_EXCHANGE_FILE_BYTES as u64);
        let bytes = read_file_under_its_cap(&at).expect("a file at the cap is read");
        assert_eq!(bytes.len(), MAX_EXCHANGE_FILE_BYTES);
        assert_eq!(&bytes[..8], magic);

        let over = dir.join("over.agasec");
        sparse_with_magic(&over, magic, MAX_EXCHANGE_FILE_BYTES as u64 + 1);
        let (result, largest) = largest_allocation_during(|| read_file_under_its_cap(&over));
        assert!(matches!(result, Err(ReadRefused::ExchangeTooLarge)));
        assert!(largest < DECIDING_BOUND, "allocated {largest}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A vault-magic file still follows the vault cap, unchanged: well past the
/// exchange cap it is read, and past the vault cap it is refused on metadata
/// with the refusal `reject_oversized_file` has always given.
#[test]
fn a_vault_file_still_follows_the_vault_cap() {
    let dir = scratch("exchange_io_vault_cap");
    let two_mib = dir.join("vault.agamemlock");
    sparse_with_magic(&two_mib, b"AGAMLOCK", 2 * 1024 * 1024);
    assert_eq!(
        read_file_under_its_cap(&two_mib).unwrap().len(),
        2 * 1024 * 1024
    );

    let huge = dir.join("huge.agamemlock");
    sparse_with_magic(&huge, b"AGAMLOCK", MAX_VAULT_FILE_BYTES + 1);
    let (result, largest) = largest_allocation_during(|| read_file_under_its_cap(&huge));
    match result {
        Err(ReadRefused::VaultTooLarge(e)) => {
            assert_eq!(
                e.to_string(),
                reject_oversized_file(&huge).unwrap_err().to_string()
            );
        }
        other => panic!("expected the vault cap's refusal, got {other:?}"),
    }
    assert!(largest < DECIDING_BOUND, "allocated {largest}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The magic decides, never the extension — in both directions.
#[test]
fn a_file_is_judged_by_its_magic_not_its_extension() {
    let dir = scratch("exchange_io_extension");
    let size: usize = 2 * 1024 * 1024; // over the exchange cap, under the vault cap

    // Named like a vault, content of an exchange file: the exchange cap.
    let disguised = dir.join("looks-like-a-vault.agamemlock");
    sparse_with_magic(&disguised, b"AGAMSEC1", size as u64);
    assert!(matches!(
        read_file_under_its_cap(&disguised),
        Err(ReadRefused::ExchangeTooLarge)
    ));

    // Named like an exchange file, content of a vault: the vault cap.
    let vault = dir.join("looks-like-an-exchange-file.agasec");
    sparse_with_magic(&vault, b"AGAMLOCK", size as u64);
    assert_eq!(read_file_under_its_cap(&vault).unwrap().len(), size);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A file too short to carry a magic is not an exchange file: it is read under
/// the vault cap and goes on to the error path it always took. No panic.
#[test]
fn a_file_too_short_for_a_magic_takes_the_existing_path() {
    let dir = scratch("exchange_io_short");
    let ctx = crate::app::test_context();
    for len in [0usize, 1, 7] {
        let path = dir.join(format!("short{len}.agasec"));
        std::fs::write(&path, &b"AGAMSEC1"[..len]).unwrap();
        assert_eq!(read_file_under_its_cap(&path).unwrap().len(), len);

        // …and through the picker it is refused on the path a non-vault always
        // took: the malformed-file message, not a second error.
        let mut app = crate::app::App::with_context(&ctx, None);
        crate::ui::main_window::import_file_at(&mut app, &path);
        assert_eq!(
            app.status_message,
            crate::i18n::t().status_malformed_file,
            "len {len}"
        );
    }
    // A missing file is an I/O refusal, reported as a failed read always was.
    assert!(matches!(
        read_file_under_its_cap(&dir.join("absent.agasec")),
        Err(ReadRefused::Io(_))
    ));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Both entry points — the in-app picker and the command-line route — refuse an
/// oversized `.agasec` through the same gate, within the same allocation bound,
/// and say what was wrong without naming the file.
#[test]
fn both_entry_points_refuse_an_oversized_agasec_through_the_gate() {
    let dir = scratch("exchange_io_entry_points");
    let path = dir.join("big.agasec");
    sparse_with_magic(&path, b"AGAMSEC1", MAX_VAULT_FILE_BYTES - 1024 * 1024);
    let ctx = crate::app::test_context();

    let mut app = crate::app::App::with_context(&ctx, None);
    let ((), largest) =
        largest_allocation_during(|| crate::ui::main_window::import_file_at(&mut app, &path));
    assert_eq!(
        app.status_message,
        ReadRefused::ExchangeTooLarge.to_string()
    );
    assert!(
        largest < DECIDING_BOUND,
        "the picker route allocated {largest}"
    );

    let mut app = crate::app::App::with_context(&ctx, None);
    let ((), largest) =
        largest_allocation_during(|| crate::ui::lock_screen::open_pending_file(&mut app, &path));
    assert_eq!(
        app.status_message,
        format!("Cannot open file: {}", ReadRefused::ExchangeTooLarge)
    );
    assert!(
        largest < DECIDING_BOUND,
        "the command-line route allocated {largest}"
    );
    assert!(!app.status_message.contains("big.agasec"));

    let _ = std::fs::remove_dir_all(&dir);
}

/// `BUG-59`: …and in the language in use. The picker route showed the sentence in
/// English whatever the interface spoke; every other way to it went through the
/// catalogue.
#[test]
fn an_oversized_agasec_is_refused_in_the_language_in_use() {
    let dir = scratch("exchange_io_languages");
    let path = dir.join("big.agasec");
    sparse_with_magic(&path, b"AGAMSEC1", 2 * 1024 * 1024);
    let ctx = crate::app::test_context();

    for lang in crate::i18n::Lang::ALL {
        crate::i18n::set(lang);
        let mut app = crate::app::App::with_context(&ctx, None);
        crate::ui::main_window::import_file_at(&mut app, &path);
        assert_eq!(
            app.status_message,
            crate::i18n::t().core_exchange_too_large,
            "{lang:?}"
        );
    }
    crate::i18n::set(crate::i18n::Lang::En);

    let _ = std::fs::remove_dir_all(&dir);
}

/// `BUG-39`: a double-clicked file that is gone by the time the vault is open —
/// deleted by the mail program it was opened from, or on a drive that was pulled
/// — is said to be so, without its name, and nothing else changes.
#[test]
fn a_double_clicked_file_that_cannot_be_read_is_reported() {
    let dir = scratch("exchange_io_unreadable");
    let path = dir.join("Olena-secret.agasec");
    let ctx = crate::app::test_context();
    let mut app = crate::app::App::with_context(&ctx, None);
    crate::ui::lock_screen::open_pending_file(&mut app, &path);
    assert!(
        app.status_message.starts_with("Cannot open file: "),
        "{:?}",
        app.status_message
    );
    assert!(!app.status_message.contains("Olena"));
    assert!(app.secure_import_note.is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

/// Neither entry point reads a file any other way. Read off the source: a
/// second, unguarded `fs::read` added to either would still compile.
#[test]
fn both_entry_points_read_only_through_the_gate() {
    for (file, source, function) in [
        (
            "main_window.rs",
            include_str!("../ui/main_window.rs"),
            "pub(crate) fn import_file_at(",
        ),
        (
            "lock_screen.rs",
            include_str!("../ui/lock_screen.rs"),
            "pub(crate) fn open_pending_file(",
        ),
    ] {
        let lines: Vec<&str> = source.lines().collect();
        let start = lines
            .iter()
            .position(|l| l.starts_with(function))
            .unwrap_or_else(|| panic!("{file}: {function} must exist"));
        let len = lines[start..].iter().position(|l| *l == "}").unwrap();
        let body = &lines[start..start + len];
        assert!(
            body.iter()
                .any(|l| l.contains("read_file_under_its_cap(path)")),
            "{file}: the entry point must read through the gate"
        );
        for line in body {
            assert!(
                !line.contains("fs::read(") && !line.contains("reject_oversized_file"),
                "{file}: a second read or size check beside the gate: {}",
                line.trim()
            );
        }
    }
}

// ── Stress run 02, S5: the reader's edges ────────────────────────────────────

/// The kind is the magic's, never the extension's: an exchange file named like
/// a vault gets the exchange cap, and a vault named like an exchange file gets
/// the vault cap.
#[test]
fn magic_and_extension_disagreeing_the_magic_decides_the_cap() {
    let dir = scratch("s5_magic_vs_extension");
    let over_exchange = MAX_EXCHANGE_FILE_BYTES as u64 + 1;

    let disguised = dir.join("looks-like-a-vault.agamemlock");
    sparse_with_magic(&disguised, b"AGAMSEC1", over_exchange);
    assert!(matches!(
        read_file_under_its_cap(&disguised),
        Err(ReadRefused::ExchangeTooLarge)
    ));

    let vault_named_agasec = dir.join("looks-like-an-exchange.agasec");
    sparse_with_magic(&vault_named_agasec, b"AGAMLOCK", over_exchange);
    let read = read_file_under_its_cap(&vault_named_agasec);
    assert!(
        read.is_ok_and(|b| b.len() as u64 == over_exchange),
        "the vault cap applies"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// Files shorter than a magic — zero to seven bytes — are "anything else": read
/// whole, under the vault cap, and handed on to the error path they always took.
#[test]
fn files_shorter_than_a_magic_are_read_under_the_vault_cap() {
    let dir = scratch("s5_short_files");
    for n in 0..8usize {
        let path = dir.join(format!("short-{n}.agasec"));
        std::fs::write(&path, &b"AGAMSEC1"[..n]).unwrap();
        let read = read_file_under_its_cap(&path);
        assert!(read.is_ok_and(|b| b.len() == n), "{n} bytes");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// **Attempted, not forced.** A file that grows while it is read: a thread keeps
/// appending to an exchange file that started just under the cap while the
/// reader runs, repeatedly. Whatever the interleaving, the reader returns at
/// most the cap or refuses, and never allocates more than the cap plus a small
/// margin.
#[test]
fn a_file_growing_during_the_read_is_bounded_by_the_cap() {
    let dir = scratch("s5_growing_file");
    let path = dir.join("growing.agasec");
    let cap = MAX_EXCHANGE_FILE_BYTES;
    let mut outcomes = (0, 0);
    for _ in 0..20 {
        let mut start = b"AGAMSEC1".to_vec();
        start.resize(cap - 4096, 0x11);
        std::fs::write(&path, &start).unwrap();
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let grower = {
            let (path, stop) = (path.clone(), stop.clone());
            std::thread::spawn(move || {
                let mut f = std::fs::OpenOptions::new()
                    .append(true)
                    .open(&path)
                    .unwrap();
                while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                    let _ = std::io::Write::write_all(&mut f, &[0x22; 8192]);
                }
            })
        };
        let (read, largest) = largest_allocation_during(|| read_file_under_its_cap(&path));
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
        grower.join().unwrap();
        match read {
            Ok(bytes) => {
                assert!(
                    bytes.len() <= cap,
                    "{} bytes read past the cap",
                    bytes.len()
                );
                outcomes.0 += 1;
            }
            Err(_) => outcomes.1 += 1,
        }
        assert!(largest <= 2 * cap + 64 * 1024, "allocated {largest}");
    }
    eprintln!(
        "[stress] growing file: {} read within the cap, {} refused",
        outcomes.0, outcomes.1
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// Unix: a named pipe called `.agasec`, fed an exchange magic and more than the
/// cap. Its metadata length is zero; the reader must neither hang nor read past
/// the cap.
#[cfg(unix)]
#[test]
fn a_named_pipe_is_refused_without_reading_past_the_cap() {
    let dir = scratch("s5_fifo");
    let path = dir.join("pipe.agasec");
    let made = std::process::Command::new("mkfifo").arg(&path).status();
    assert!(made.is_ok_and(|s| s.success()));
    let feeder = {
        let path = path.clone();
        std::thread::spawn(move || {
            if let Ok(mut f) = std::fs::OpenOptions::new().write(true).open(&path) {
                let _ = std::io::Write::write_all(&mut f, b"AGAMSEC1");
                let _ = std::io::Write::write_all(&mut f, &vec![0x33; MAX_EXCHANGE_FILE_BYTES * 2]);
            }
        })
    };
    let (read, largest) = largest_allocation_during(|| read_file_under_its_cap(&path));
    eprintln!("[stress] named pipe: {:?}", read.as_ref().map(Vec::len));
    assert!(
        read.as_ref()
            .map_or(true, |b| b.len() <= MAX_EXCHANGE_FILE_BYTES),
        "read past the cap"
    );
    assert!(
        largest <= 2 * MAX_EXCHANGE_FILE_BYTES + 64 * 1024,
        "allocated {largest}"
    );
    // A reader that stopped early closed its end: the feeder's next write fails
    // with a broken pipe and it returns.
    feeder.join().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}
