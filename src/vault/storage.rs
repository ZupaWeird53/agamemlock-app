//! Vault file read/write with atomic save semantics.
//!
//! Write sequence: encrypt payload → write to `.agamemlock.tmp` → fsync →
//! zero-overwrite the outgoing `vault.agamemlock` (F12) → atomically rename →
//! **fsync the containing directory**. The vault is never left in a partially
//! written state, whatever happens to this process or to the machine: a
//! complete copy always exists, either as the old vault or as the fsynced temp
//! file, and the rename that swaps them is durable before this returns.
//!
//! ## Why the directory sync is part of the sequence, and not a nicety
//!
//! The claim above used to stop one step short of being the code's own. A
//! `rename` is atomic in the filesystem's *view* the moment it returns, so no
//! kill of this process could ever expose a half-written vault — that half was
//! always true. What `rename` returning does not by itself promise is that the
//! new directory entry has reached the disk, and that promise was being
//! borrowed from the NTFS metadata journal: a property of one filesystem, named
//! nowhere, and absent on the FAT32 stick a backup can live on. Recorded as
//! `R-05`.
//!
//! [`sync_directory`] closes it. It is called after **every** rename this
//! module makes, and `backup::restore` calls it after its own, so the guarantee
//! is unconditional rather than inherited from whatever volume the file happens
//! to sit on. It opens the directory — on Windows that needs
//! `FILE_FLAG_BACKUP_SEMANTICS`, which is the only way `CreateFile` will hand
//! back a directory handle at all — and fsyncs it.
//!
//! One honesty note the wording above is careful about: a directory sync the
//! platform refuses is **reported and not fatal**, because by then the rename
//! has already succeeded and the vault is at its name. Failing the save there
//! would tell the user their work did not land when it did, set the
//! unsaved-work flag over a file that holds exactly what memory holds, and send
//! the next save down the recovery branch below for nothing. So what the
//! sequence guarantees is that the sync is always *made*; a platform that
//! refuses it leaves durability where it was before this existed, and says so
//! on stderr.
//!
//! ## Two destinations, one set of primitives
//!
//! There are two places bytes become a file in this application, and they
//! differ in exactly one respect. [`atomic_write`] writes the vault's **own
//! fixed name** into a directory this application owns, and it zero-overwrites
//! the outgoing `vault.agamemlock` on the way (F12). [`write_bytes_to`] writes
//! **arbitrary bytes to an arbitrary path the user chose in a file picker** — a
//! vault backup, an `.agasec` export — and it deliberately scrubs nothing,
//! because the file it would be scrubbing belongs to the user and this
//! application did not write it. Destroying that file is `P-07` itself, not a
//! protection, which is why the two are separate functions and why the second
//! one is never expressed in terms of the first.
//!
//! Everything else is shared rather than copied: [`rename_into_place`]'s retry
//! (`R-04`), [`sync_directory`] after the rename (`R-05`), the [`TMP_SUFFIX`]
//! naming convention, and the panic-wipe gate at its three positions. There is
//! **one** implementation of "atomically write arbitrary bytes to an arbitrary
//! destination" in this codebase, it is [`write_bytes_to`], and `backup::restore`
//! and `ui::identity_dialog` both call it. A second one is precisely what `R-05`
//! was decided to prevent.
//!
//! ## A rename that fails is retried, and then recovered from
//!
//! On Windows a rename onto the live vault can fail transiently — an antivirus
//! scanner, an indexer or a sync client holding the file without delete sharing
//! — and the failure used to be terminal for the session: the outgoing vault
//! had already been scrubbed, so the live file no longer parsed, and
//! [`save_vault`] refused every later save until the process was restarted
//! (`R-04`). Two things answer it, in this order:
//!
//! * [`rename_into_place`] retries on the two transient Windows codes before
//!   giving up, which is enough for a holder that lets go.
//! * [`write_vault_bytes`] and [`save_vault`] then **ask
//!   [`crate::vault::recovery`]** whether what the failed write left behind can
//!   be put in place. They ask; they do not decide. The decision table lives in
//!   that module and has exactly one implementation, which is the same function
//!   startup calls — see [`save_vault`] for why a second rule here would be a
//!   worse defect than the one being fixed.
//!
//! There is one container format (see [`crate::vault::format`]) and therefore
//! one [`encode_vault`] and one [`decode_vault`]. The TPM binding is an optional
//! field those two functions read and write; nothing here branches on a file
//! version, because there is only one.
//!
//! Storage path: the package's `LocalState` folder when AgamemLock runs as a
//! packaged (Microsoft Store) application, `%APPDATA%\AgamemLock\` otherwise.
//! See [`crate::platform::vault_dir`].

use std::io::Write;
use std::path::{Path, PathBuf};

use zeroize::{Zeroize, Zeroizing};

use crate::crypto::recovery_code::RecoveryCode;
use crate::crypto::{cipher, kdf};
use crate::notes::model::VaultPayload;
use crate::security::tpm;
use crate::vault::error::{HardwareFailure, UnlockFailure};
use crate::vault::{format, integrity};

pub const VAULT_FILE: &str = "vault.agamemlock";
/// Name of the temp file `atomic_write` fsyncs before renaming it into place.
///
/// Public because the panic wipe has to destroy it too: between the fsync and
/// the rename it holds a complete, decryptable copy of the vault.
pub const VAULT_TMP: &str = "vault.agamemlock.tmp";

/// The suffix every temp file in this application's write paths carries,
/// appended to the destination's own file name.
///
/// `vault.agamemlock` is staged through `vault.agamemlock.tmp`, and
/// `agamemlock-backup-2026-11-01.agamemlock` through
/// `agamemlock-backup-2026-11-01.agamemlock.tmp`. One convention, so a temp file
/// that outlives its write is recognisable wherever it was left and
/// [`VAULT_TMP`] is not a second spelling of the same idea —
/// `vault_tmp_is_the_vault_file_plus_the_shared_suffix` is what holds those two
/// together.
///
/// It is **appended** rather than replacing the extension so that two files
/// written to one folder under names differing only in extension cannot collide
/// on one temp path, and so that a temp file that does somehow outlive its write
/// still says which file it was for.
///
/// Was `backup::restore::BACKUP_TMP_SUFFIX`, and moved here with
/// [`write_bytes_to`] under `P-07`: the convention is the write path's, not the
/// backup's, now that an `.agasec` export is staged through it too.
pub const TMP_SUFFIX: &str = ".tmp";

/// Returns the AgamemLock data directory.
///
/// The choice between the package's `LocalState` folder and
/// `%APPDATA%\AgamemLock\` belongs to [`crate::platform::vault_dir`], which
/// asks Windows which of the two this process is. This wrapper only adapts the
/// answer to the `Result` the rest of the storage layer reports through.
///
/// # Errors
/// Returns an error when the location does not resolve: `APPDATA`, or
/// `LOCALAPPDATA` inside a package, is not set in the environment.
pub fn vault_dir() -> Result<PathBuf, String> {
    crate::platform::vault_dir()
        .ok_or_else(|| "APPDATA / LOCALAPPDATA environment variable not set".to_string())
}

/// Reads and returns the raw bytes of `vault.agamemlock` from the default path.
///
/// # Errors
/// Returns an error if the file does not exist or cannot be read.
pub fn read_vault_bytes() -> Result<Vec<u8>, String> {
    read_vault_bytes_at(&vault_dir()?.join(VAULT_FILE))
}

/// Atomically writes `bytes` to `vault.agamemlock` at the default path.
///
/// `R-04` — **a write whose rename failed asks [`crate::vault::recovery`] to
/// put right what it left behind, and then checks.** This is the branch the
/// session did not have. [`atomic_write`] scrubs the outgoing vault before the
/// rename, so a rename that fails leaves the live file unreadable and the
/// complete new vault in the temp file beside it: exactly the state startup
/// recovery exists for, reached while the application is running, where until
/// now nothing looked at it. Every later save then failed — on the unreadable
/// live file or, if it parsed under another salt, on [`save_vault`]'s salt check
/// — until the process was restarted.
///
/// **The decision is not made here.** `recover_interrupted_save_in` is the same
/// function startup calls, implementing the same table in
/// `vault::recovery`'s module docs, and it is called rather than copied: a
/// readable live vault is still never replaced without a password, an incomplete
/// temp file is still not a candidate, and the file that loses is still copied
/// aside rather than destroyed. Two sources of truth about which file is valid
/// would be a worse failure than the one this closes.
///
/// **Then it checks instead of writing again.** Recovery renames the temp file
/// — the file this very call fsynced — onto the live path, so the bytes are
/// already where they were going, and this reads them back and compares before
/// reporting success. A second `atomic_write` would scrub the file recovery just
/// put in place and stage the same bytes again, which on a holder that has not
/// let go would undo the one good outcome available. Anything other than those
/// bytes at the live path is **not** this write's success, whatever recovery
/// did with it, and the original error is reported.
///
/// # Errors
/// Returns an error if any step of the atomic write sequence fails and the
/// recovery branch above did not put this write's own bytes in place.
pub fn write_vault_bytes(bytes: &[u8]) -> Result<(), String> {
    let dir = vault_dir()?;
    let Err(failed) = atomic_write(&dir, bytes) else {
        return Ok(());
    };
    // A panic wipe is final: a directory it has begun destroying must not have
    // a vault put back into it by a recovery, and the refusal is not a
    // filesystem obstruction to recover from in the first place.
    refuse_if_destroyed(&dir)?;
    if crate::vault::recovery::recover_interrupted_save_in(&dir).is_none() {
        return Err(failed);
    }
    match read_vault_bytes_at(&dir.join(VAULT_FILE)) {
        Ok(live) if live == bytes => Ok(()),
        _ => Err(failed),
    }
}

/// Whether the vault folder holds a vault: anything at all at the live vault's
/// path — by its directory entry, not through it, so a link counts as something
/// — or a complete interrupted save beside it.
///
/// `BUG-09`. `Ok(false)` **only** when the entry is not there at all: a file
/// that exists but cannot be read — held open by another process, denied by
/// its ACL, too large to be a vault — is `Ok(true)`, and a directory that
/// cannot be asked is the error. Creating a vault writes through
/// [`write_vault_bytes`], whose [`atomic_write`] zero-overwrites whatever is at
/// that path and renames the new file over it, so the question a create asks
/// has to fail closed: "could not read it" is not "nothing is there".
///
/// `BUG-28`: with the live file gone, the complete temp file of an interrupted
/// save is the vault — recovery puts it in place — and a new vault would be
/// staged at that very path, over it.
///
/// # Errors
/// Returns the I/O error when the entry's presence cannot be established.
pub fn vault_file_exists() -> std::io::Result<bool> {
    let dir = vault_dir().map_err(std::io::Error::other)?;
    match std::fs::symlink_metadata(dir.join(VAULT_FILE)) {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            Ok(crate::vault::recovery::holds_an_interrupted_save_in(&dir))
        }
        Err(e) => Err(e),
    }
}

/// Reads raw vault bytes from an explicit file path.
///
/// # Errors
/// Returns an error if the file cannot be read, or if its size exceeds
/// [`format::MAX_VAULT_FILE_BYTES`] — checked via metadata *before* the file
/// is read, so a huge file never gets fully allocated in memory.
pub fn read_vault_bytes_at(path: &Path) -> Result<Vec<u8>, String> {
    reject_oversized_file(path).map_err(|e| e.to_string())?;
    std::fs::read(path).map_err(|e| format!("cannot read vault: {e}"))
}

/// Reads raw vault bytes from a handle the caller already opened.
///
/// The rule [`read_vault_bytes_at`] applies — the size gate first, then the
/// whole file — for a caller that has the file open already and must not look
/// at the path a second time. `vault::recovery` is that caller: the copy it
/// keeps of a file it found unreadable has to be of the file it read, not of
/// whatever the live path leads to by the time the copy is made (G-09 in
/// `STRESS_REPORT_02.md`, removed in #222).
///
/// The size comes from `fstat` on the handle rather than from a `stat` of a
/// path, so it is this file's length and the gate is the same gate.
///
/// **Reads from wherever the handle stands**, and does not seek: it is for a
/// handle that has just been opened. Seeking would be the more defensive
/// choice for a regular file and an error for one on a pipe, which the caller
/// above can be handed — a named pipe at the live vault path is how the G-09
/// interleaving is forced.
///
/// # Errors
/// When the handle cannot be described or read, or when the file it is on
/// exceeds [`format::MAX_VAULT_FILE_BYTES`].
pub fn read_vault_bytes_from(file: &std::fs::File) -> Result<Vec<u8>, String> {
    use std::io::Read;

    let len = file
        .metadata()
        .map_err(|e| format!("cannot read vault: {e}"))?
        .len();
    reject_oversized_len(len).map_err(|e| e.to_string())?;
    let mut bytes = Vec::new();
    let mut file = file;
    file.read_to_end(&mut bytes)
        .map_err(|e| format!("cannot read vault: {e}"))?;
    Ok(bytes)
}

/// Rejects `path` if its size on disk exceeds [`format::MAX_VAULT_FILE_BYTES`].
///
/// A missing file is not an error here — the subsequent read reports that.
///
/// This used to answer with the *authentication* failure message, which was
/// wrong in a way that cost the user something real rather than merely reading
/// oddly: only an authentication failure charges the failed-attempt throttle
/// (see [`UnlockFailure::charges_attempt`]), so a file too large to be a vault
/// was priced as a password guess. A size read off the filesystem says nothing
/// about any password, and a file this large is not a container — which is
/// exactly [`UnlockFailure::Malformed`].
///
/// # Errors
/// Returns [`UnlockFailure::Malformed`] if the file exists and is oversized.
pub fn reject_oversized_file(path: &Path) -> Result<(), UnlockFailure> {
    if let Ok(meta) = std::fs::metadata(path) {
        reject_oversized_len(meta.len())?;
    }
    Ok(())
}

/// The vault cap, for a length already taken from metadata.
///
/// The rule [`reject_oversized_file`] applies, split out so a caller that has
/// the file open already — and must not stat it twice — enforces the same cap
/// rather than a copy of it. `backup::secure_exchange::read_file_under_its_cap`
/// is that caller: it applies this to every file that is not an `.agasec`.
///
/// # Errors
/// Returns [`UnlockFailure::Malformed`] when `len` exceeds
/// [`format::MAX_VAULT_FILE_BYTES`].
pub fn reject_oversized_len(len: u64) -> Result<(), UnlockFailure> {
    if len > format::MAX_VAULT_FILE_BYTES {
        return Err(UnlockFailure::Malformed);
    }
    Ok(())
}

// ── The panic wipe's gate on every write into the vault directory ────────────

/// Why a write into the vault directory was refused: a panic wipe has begun
/// destroying it, and nothing may put vault content back.
///
/// Names no path, no key and no password. Almost nobody will ever read it —
/// it can only be produced in the milliseconds between the wipe's confirmation
/// and `process::exit(0)` — but a refusal that reports itself is what keeps a
/// caller from treating the write as having happened.
pub const ERR_VAULT_DESTROYED: &str =
    "Not written: a panic wipe has destroyed this vault directory.";

/// Why [`write_bytes_to`] refuses the vault in use as a destination (`BUG-22`).
pub const ERR_DESTINATION_IS_THE_VAULT: &str =
    "Not saved: this file is the vault in use. Choose another name or folder.";

/// Whether *any* vault directory in this process has been marked destroyed.
///
/// Read by every write below, before anything else. While it is false — which
/// is every run of this program that does not end in a panic wipe — the gate
/// costs one acquire load, and no lock, no allocation and no syscall. That is
/// what keeps it off the price of an ordinary save.
static ANY_DESTROYED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The vault directories a panic wipe has begun destroying in this process.
///
/// Append-only and never cleared: a wipe is final, so a directory that has been
/// destroyed stays closed for the rest of the process's life. There is no
/// "disarm", because a disarm is exactly the hole this gate exists to shut.
///
/// **Keyed by directory rather than being a bare process-wide flag**, for the
/// same reason `platform::VAULT_DIR_OVERRIDE` is thread-local: `cargo test`
/// runs the suite in parallel threads inside one process, each test with a
/// vault directory of its own. A bare flag armed by one test would refuse every
/// other test's saves, and the only way back would be a reset — a test-only
/// door into the one mechanism that must not have one. Keyed by directory, the
/// isolation is structural, the production behaviour is the same code the tests
/// drive, and a worker thread sees the arming through the directory it was
/// already resolving. In production there is exactly one vault directory, so
/// this holds exactly one entry.
static DESTROYED_DIRS: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(Vec::new());

/// Closes every vault-directory write path against this thread's vault
/// directory, permanently.
///
/// Called by `security::wipe::execute_vault_wipe` **before it destroys
/// anything** — before the key survey, before `App::lock`, before the first
/// overwrite pass. From here on [`atomic_write`], [`copy_to_unclaimed_name`]
/// and `backup::restore`'s file writer refuse to create vault content in that
/// directory, and each of them also undoes a write that had already reached the
/// filesystem when this was called.
///
/// The wipe does not wait for a job to finish — it is the duress feature, and
/// blocking it behind an Argon2id derivation would be a worse defect than the
/// one this closes. This is the other way to stop a worker's write: make it
/// fail, or undo it.
///
/// When no vault directory resolves there is nothing to record and nothing to
/// refuse: every writer reaches the filesystem through a path derived from the
/// same [`vault_dir`] call, so a directory that cannot be named cannot be
/// written to either.
pub fn begin_vault_destruction() {
    let Ok(dir) = vault_dir() else {
        return;
    };
    {
        let mut destroyed = DESTROYED_DIRS
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if !destroyed.contains(&dir) {
            destroyed.push(dir);
        }
    }
    // Released after the push, so a writer that sees `true` also sees the path.
    ANY_DESTROYED.store(true, std::sync::atomic::Ordering::Release);
}

/// Whether a panic wipe has begun destroying `dir`.
#[must_use]
pub fn vault_dir_destroyed(dir: &Path) -> bool {
    if !ANY_DESTROYED.load(std::sync::atomic::Ordering::Acquire) {
        return false;
    }
    let destroyed = DESTROYED_DIRS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    destroyed.iter().any(|known| same_directory(known, dir))
}

/// [`vault_dir_destroyed`] as the refusal a write path returns.
///
/// # Errors
/// Returns [`ERR_VAULT_DESTROYED`] when a panic wipe has begun destroying
/// `dir`.
pub fn refuse_if_destroyed(dir: &Path) -> Result<(), String> {
    if vault_dir_destroyed(dir) {
        return Err(ERR_VAULT_DESTROYED.to_string());
    }
    Ok(())
}

/// Whether two paths name the same directory.
///
/// The cheap comparison first, and in production it is the only one that ever
/// runs: the wipe and every writer derive the directory from the same
/// [`vault_dir`] call, so the paths are equal byte for byte. `canonicalize` is
/// there for the one path a user can spell themselves — the destination of a
/// vault backup, which may reach the vault directory by another route, another
/// case or a relative path.
fn same_directory(a: &Path, b: &Path) -> bool {
    a == b
        || matches!(
            (std::fs::canonicalize(a), std::fs::canonicalize(b)),
            (Ok(x), Ok(y)) if x == y
        )
}

/// Undoes one file that landed in a directory a panic wipe had already begun
/// destroying: the same zero-overwrite the F12 scrub gives the outgoing vault,
/// then the unlink.
///
/// Best-effort and silent about the path. This is the second half of the gate,
/// for the interleaving a flag alone cannot catch: the wipe arms the gate while
/// a writer is *inside* the filesystem call that creates the file, so the check
/// before that call had nothing to refuse. The writer undoes its own work the
/// moment the call returns. The wipe's own final sweep covers the same case
/// from the other side; whichever runs first, the file is gone.
///
/// One zero pass, not the wipe's three: this runs on a worker thread that the
/// `exit(0)` a few milliseconds away may cut off at any point, and the scrub
/// most likely to finish is the one worth making. Anything it leaves is a
/// target of the sweep, which does apply the three passes.
pub(crate) fn scrub_and_remove(path: &Path) {
    if let Err(e) = overwrite_with_zeros(path) {
        eprintln!("[debug] undoing a write into a destroyed vault directory: {e}");
    }
    let _ = std::fs::remove_file(path);
}

/// How many names [`copy_to_unclaimed_name`] tries before it gives up: the
/// name it was given, then that name with `-2` … `-100` before its extension.
///
/// A copy is named to the second, and a hundred copies inside one second is
/// not something this application does — a restore or a startup recovery each
/// makes one. The bound exists so that a directory in which every candidate is
/// already taken ends in an error rather than a loop.
pub const MAX_COPY_NAME_ATTEMPTS: u32 = 100;

/// Copies `src` to `name`, or — when a file of that name already exists — to
/// the first of `stem-2.ext`, `stem-3.ext`, … `stem-100.ext` that does not, and
/// returns where the copy went. **It never writes over an existing file.**
///
/// The one rule for both copies this application keeps beside a vault it is
/// about to replace: the `vault-unreadable-<ts>.bak` a startup recovery
/// preserves and the `vault-safety-<ts>.agamemlock` a restore leaves. Both are
/// named to the second, and both used to be written with `std::fs::copy`, which
/// overwrites — so a second copy in the same second destroyed the first (F-10).
///
/// The name claim is [`claim_a_name_and_write`], which the two sibling functions
/// below share: what the copy is *of* differs, and nothing about how its name is
/// taken does.
///
/// # Errors
/// When every one of [`MAX_COPY_NAME_ATTEMPTS`] names is taken, when a name
/// cannot be claimed for any reason other than already existing, or when the
/// copy itself fails — `src` not opening included.
pub fn copy_to_unclaimed_name(src: &Path, name: &Path) -> Result<PathBuf, String> {
    claim_a_name_and_write(name, |dest| {
        let mut from = std::fs::File::open(src)?;
        std::io::copy(&mut from, dest).map(|_| ())
    })
}

/// [`copy_to_unclaimed_name`] of contents already in memory.
///
/// For a caller that has read the bytes it means to keep and must copy *those*
/// and not the file they came from: `vault::recovery` preserving a live file it
/// read and found unreadable, where another instance can replace that file
/// between the read and the copy (G-09 in `STRESS_REPORT_02.md`, removed in #222). The file it
/// read is what the user is entitled to have kept, so the bytes are the source.
///
/// # Errors
/// As [`copy_to_unclaimed_name`].
pub fn write_to_unclaimed_name(bytes: &[u8], name: &Path) -> Result<PathBuf, String> {
    claim_a_name_and_write(name, |dest| dest.write_all(bytes))
}

/// [`copy_to_unclaimed_name`] from a handle the caller already holds, rather
/// than from a path.
///
/// The same reason as [`write_to_unclaimed_name`], for a file whose bytes the
/// caller may not hold in memory: one past the 128 MiB vault cap cannot be read
/// whole, and must not be, so the copy streams from the handle instead. The
/// handle is the file that was decided about, whatever the path it was opened
/// from now leads to — the pattern `security::wipe::open_candidate` and
/// `security::wipe::three_passes` established for the wipe: decide and act
/// through one handle.
///
/// `src` is rewound first, which is what lets one handle serve a look and then a
/// copy. A handle on something that cannot seek — a pipe — is therefore refused
/// rather than copied from wherever it happens to stand.
///
/// # Errors
/// As [`copy_to_unclaimed_name`], plus a handle that cannot be rewound.
pub fn copy_handle_to_unclaimed_name(src: &std::fs::File, name: &Path) -> Result<PathBuf, String> {
    claim_a_name_and_write(name, |dest| {
        use std::io::Seek;
        let mut from = src;
        from.seek(std::io::SeekFrom::Start(0))?;
        std::io::copy(&mut from, dest).map(|_| ())
    })
}

/// Claims the first free name of `name`, `stem-2.ext` … `stem-100.ext` and has
/// `write_contents` put the copy's contents into it.
///
/// Each name is claimed with `create_new`, which the filesystem refuses
/// atomically if the name exists, so there is no gap between "is it free?" and
/// "take it" for anything to slip into. The counter keeps the prefix and the
/// extension, so every name still matches what Settings counts and offers to
/// delete (`backup::restore::is_leftover_vault_file`). The copy is created
/// owner-only on Unix, as `atomic_write` creates the vault, and flushed to disk
/// before this returns. A copy that fails part-way is removed rather than left
/// holding a name with half a vault in it.
///
/// `write_contents` is called at most once — after a name has been claimed — so a
/// source that cannot be read costs one created-and-removed file and never a
/// name.
///
/// # Errors
/// When every one of [`MAX_COPY_NAME_ATTEMPTS`] names is taken, when a name
/// cannot be claimed for any reason other than already existing, or when
/// `write_contents` fails.
fn claim_a_name_and_write(
    name: &Path,
    mut write_contents: impl FnMut(&mut std::fs::File) -> std::io::Result<()>,
) -> Result<PathBuf, String> {
    let dir = name.parent().unwrap_or_else(|| Path::new(""));
    let stem = name
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or("a copy needs a file name")?;
    let ext = name.extension().and_then(|e| e.to_str());

    for attempt in 1..=MAX_COPY_NAME_ATTEMPTS {
        let candidate = if attempt == 1 {
            name.to_path_buf()
        } else {
            let file_name = match ext {
                Some(ext) => format!("{stem}-{attempt}.{ext}"),
                None => format!("{stem}-{attempt}"),
            };
            dir.join(file_name)
        };
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        // The last point before a second complete vault can exist in `dir`.
        refuse_if_destroyed(dir)?;
        let mut dest = match options.open(&candidate) {
            Ok(file) => file,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("cannot create the copy: {e}")),
        };
        let copied = write_contents(&mut dest).and_then(|()| dest.sync_all());
        if let Err(e) = copied {
            drop(dest);
            let _ = std::fs::remove_file(&candidate);
            return Err(format!("cannot copy: {e}"));
        }
        // …and if a panic wipe armed the gate while the write and the sync above
        // were running, the copy is undone rather than reported as made.
        if refuse_if_destroyed(dir).is_err() {
            drop(dest);
            scrub_and_remove(&candidate);
            return Err(ERR_VAULT_DESTROYED.to_string());
        }
        return Ok(candidate);
    }
    Err(format!(
        "every name for a copy made this second is taken ({MAX_COPY_NAME_ATTEMPTS} tried)"
    ))
}

/// F12 — the overwrite before a delete, level 1: overwrites `path` with zeros in place.
///
/// Writes `len(file)` zero bytes over the existing file and fsyncs, so the
/// previous ciphertext is gone from the filesystem's view of those blocks
/// before the file is replaced or removed. A missing file is a no-op.
///
/// On SSD/NVMe this is best-effort: wear levelling may leave copies of the old
/// blocks in unreachable sectors. Full-disk encryption (BitLocker) is the only
/// complete answer, which the UI tells the user after every note delete.
///
/// # Errors
/// Returns any I/O error from stat, open, write, or fsync.
pub fn overwrite_with_zeros(path: &Path) -> std::io::Result<()> {
    // Write in fixed-size chunks rather than allocating the file's length: the
    // size comes from the filesystem, so a corrupt or absurdly large file must
    // not turn into an equally large allocation.
    const CHUNK: usize = 64 * 1024;

    if !path.exists() {
        return Ok(());
    }

    let mut remaining = std::fs::metadata(path)?.len();
    let mut file = std::fs::OpenOptions::new().write(true).open(path)?;

    let zeros = vec![0u8; CHUNK];
    while remaining > 0 {
        let n = usize::try_from(remaining.min(CHUNK as u64)).unwrap_or(CHUNK);
        file.write_all(&zeros[..n])?;
        remaining -= n as u64;
    }

    file.flush()?;
    file.sync_all()?; // fsync
    Ok(())
}

/// `R-05` — fsyncs the directory itself, so a rename made inside it is on the
/// disk and not merely in the filesystem's view of it.
///
/// A file's own `sync_all` flushes that file's data and its own metadata. It
/// says nothing about the *directory entry* that gives the file its name, and a
/// rename is nothing but a change to two directory entries. Until this ran,
/// every atomic save in this application was relying on the NTFS metadata
/// journal to make that change durable — true in practice on the one filesystem
/// the product ships on, written down nowhere, and not true of FAT32, which is
/// exactly where a backup on a USB stick lives.
///
/// **Windows needs `FILE_FLAG_BACKUP_SEMANTICS` to open a directory at all.**
/// Without it `CreateFile` refuses a directory path outright, which is why
/// there was no directory handle to sync before this. The flag is passed through
/// `std::os::windows::fs::OpenOptionsExt::custom_flags`; the constant is named
/// here rather than imported, exactly as `security::wipe::open_candidate`
/// already names it, because it lives in `winapi::um::winbase` and that feature
/// is **not** enabled — enabling it would be a `Cargo.toml` change for a single
/// `u32`. `std` provides the plumbing and the value is a fixed part of the
/// Win32 ABI.
///
/// The handle is opened for reading **and** writing: `FlushFileBuffers`, which
/// is what `sync_all` calls on Windows, requires write access to the handle it
/// is given. On Unix the read-only open is the ordinary POSIX form and
/// `fsync` on it is the documented way to make a rename durable.
///
/// # Errors
/// Any I/O error from the open or the fsync. Callers treat it as a report
/// rather than a failure — see the module header — because by the time this
/// runs the rename it is about has already succeeded.
pub fn sync_directory(dir: &Path) -> std::io::Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // `winapi::um::winbase::FILE_FLAG_BACKUP_SEMANTICS`, named locally for
        // the reason in the doc comment above.
        const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
        std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
            .open(dir)?
            .sync_all()
    }
    #[cfg(not(windows))]
    {
        std::fs::File::open(dir)?.sync_all()
    }
}

/// The waits between [`rename_into_place`]'s attempts, in milliseconds — which
/// is also how many attempts there are: the first one, then one per entry here.
///
/// Four attempts is the number that answers the scenario and not one more. The
/// holder this exists for is a scanner opening a file it has just seen change —
/// it holds it for a scan, not for a session — so either it is gone within a few
/// hundred milliseconds or it is something that will not let go at all, and no
/// amount of waiting on the UI thread helps the second case. What helps that one
/// is the recovery branch in [`write_vault_bytes`].
///
/// Backing off rather than polling at a fixed interval, and bounded at 175 ms in
/// total: an ordinary save runs on the UI thread, so this is a budget for a
/// frozen window, and it is spent only on a save that has already failed once.
const RENAME_BACKOFF_MS: [u64; 3] = [25, 50, 100];

/// Whether a rename failure is one of the two transient Windows codes worth
/// retrying.
///
/// `ERROR_ACCESS_DENIED` (5) and `ERROR_SHARING_VIOLATION` (32), and nothing
/// else. Both are what another process holding the destination without delete
/// sharing produces — an antivirus scanner, a search indexer, a cloud-sync
/// client — and both are gone the moment that process lets go. Matched on the
/// **raw OS code** rather than on `io::ErrorKind`, because the mapping from code
/// to kind is a `std` implementation detail that has moved between releases and
/// this has to name exactly the two conditions it means.
///
/// Everything else is permanent for this attempt and is not retried: a
/// destination that is a directory, a path too long, a read-only volume, a full
/// disk. Retrying those spends the UI thread to reach the same answer.
///
/// Always `false` off Windows. The codes are Win32 codes, and the product is
/// Windows-only; the gate runs on Linux, where a rename that fails fails for a
/// reason this list does not describe.
fn rename_is_worth_retrying(e: &std::io::Error) -> bool {
    #[cfg(windows)]
    {
        const ERROR_ACCESS_DENIED: i32 = 5;
        const ERROR_SHARING_VIOLATION: i32 = 32;
        matches!(
            e.raw_os_error(),
            Some(ERROR_ACCESS_DENIED | ERROR_SHARING_VIOLATION)
        )
    }
    #[cfg(not(windows))]
    {
        let _ = e;
        false
    }
}

/// `R-04` — renames `from` onto `to`, retrying the two transient Windows codes.
///
/// The one rename both write paths make: this module's [`atomic_write`] and
/// [`write_bytes_to`]. One function so that the retry rule
/// cannot be in one of them and missing from the other.
///
/// Nothing is retried off Windows and nothing permanent is retried on it — see
/// [`rename_is_worth_retrying`]. A rename that keeps failing is reported, and
/// the caller above decides what that means: for the live vault, the recovery
/// branch in [`write_vault_bytes`]; for a backup, the previous file at that path
/// left exactly as it was.
///
/// # Errors
/// The last attempt's error, with the attempts spent named, so a log line says
/// whether the obstruction was momentary or total.
pub fn rename_into_place(from: &Path, to: &Path) -> Result<(), String> {
    let mut last = match std::fs::rename(from, to) {
        Ok(()) => return Ok(()),
        Err(e) => e,
    };
    for wait in RENAME_BACKOFF_MS {
        if !rename_is_worth_retrying(&last) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(wait));
        match std::fs::rename(from, to) {
            Ok(()) => return Ok(()),
            Err(e) => last = e,
        }
    }
    Err(format!("atomic rename failed: {last}"))
}

/// Atomically writes bytes into `dir/vault.agamemlock` via a temp file.
///
/// Steps: create dir → write temp → fsync → zero-overwrite the outgoing vault
/// (F12) → atomically rename temp over it → [`sync_directory`].
///
/// The zero-overwrite deliberately happens *after* the replacement has been
/// fully written and fsynced, never before: at every point in the sequence at
/// least one complete, valid vault exists on disk — the old file until it is
/// scrubbed, and `vault.agamemlock.tmp` from the moment it is fsynced.
///
/// The rename is [`rename_into_place`], which retries the two transient Windows
/// codes (`R-04`), and the directory fsync that follows it is what makes the
/// swap durable rather than merely visible (`R-05`). Neither changes what this
/// function promises on the way through; both are in the module header.
///
/// # After a panic wipe has begun, this writes nothing
///
/// A password change, a restore or a TPM toggle runs whole on a worker, and the
/// panic wipe does not wait for it — it is the duress feature, and blocking it
/// behind an Argon2id derivation would be worse than the defect it would fix.
/// So the write is what gives way. [`begin_vault_destruction`] is armed before
/// the wipe destroys anything, and this function consults it at each of the two
/// points where bytes become vault content in the directory — the temp file's
/// creation and the rename that puts it live — and once more *after* the
/// rename, undoing what it just wrote if the gate was armed while that syscall
/// was running. A check at the top of a save would not do: a write already past
/// it still lands.
pub fn atomic_write(dir: &Path, bytes: &[u8]) -> Result<(), String> {
    // Cheap and first: a wipe already confirmed means none of the work below is
    // worth doing. It is not what narrows the race; the two checks further down
    // and the undo after the rename are.
    refuse_if_destroyed(dir)?;
    std::fs::create_dir_all(dir).map_err(|e| format!("cannot create vault directory: {e}"))?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))
            .map_err(|e| format!("cannot set directory permissions: {e}"))?;
    }

    let tmp_path = dir.join(VAULT_TMP);
    let vault_path = dir.join(VAULT_FILE);

    // The last point before a complete vault can exist at `vault.agamemlock.tmp`
    // — which, between the fsync below and the rename, is exactly that.
    refuse_if_destroyed(dir)?;

    #[cfg(unix)]
    let mut file = {
        use std::os::unix::fs::OpenOptionsExt;
        std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&tmp_path)
            .map_err(|e| format!("cannot create temp file: {e}"))?
    };
    #[cfg(not(unix))]
    let mut file =
        std::fs::File::create(&tmp_path).map_err(|e| format!("cannot create temp file: {e}"))?;

    // `BUG-04`: a write or fsync that fails takes the temp file with it, as
    // `write_bytes_to` does. What it leaves is not a vault recovery could use —
    // it is incomplete, or at least not known to be on the disk — and on a full
    // disk it occupies exactly the space the next unlock needs to append its
    // 44-byte counter trailer. The live vault is untouched at this point: the
    // scrub below runs only after the fsync.
    if let Err(e) = file
        .write_all(bytes)
        .map_err(|e| format!("cannot write temp file: {e}"))
        .and_then(|()| file.sync_all().map_err(|e| format!("fsync failed: {e}")))
    {
        drop(file);
        let _ = std::fs::remove_file(&tmp_path);
        return Err(e);
    }

    drop(file);

    // F12: scrub the outgoing vault now that its replacement is safely on disk.
    // Non-fatal — a scrub failure must never block the save itself.
    if let Err(e) = overwrite_with_zeros(&vault_path) {
        eprintln!("[debug] secure overwrite of previous vault failed: {e}");
    }

    // The last point before a complete vault can exist at `vault.agamemlock`.
    // The temp file goes with the refusal: it holds the same complete vault,
    // and leaving it would be the survivor the wipe exists to prevent under a
    // different name.
    if let Err(refused) = refuse_if_destroyed(dir) {
        scrub_and_remove(&tmp_path);
        return Err(refused);
    }

    // `R-04`: retried on the two transient Windows codes before it is reported.
    // A failure that survives the retries leaves the temp file where it is —
    // it holds the complete new vault, and it is what `vault::recovery` puts in
    // place, either at the next start or at the next save through
    // [`write_vault_bytes`].
    rename_into_place(&tmp_path, &vault_path)?;

    // `R-05`: the rename is in the filesystem's view; this puts it on the disk.
    // Reported and not fatal — the vault is already at its name, and failing a
    // save whose rename succeeded would be a lie about where the user's work
    // is. See the module header.
    if let Err(e) = sync_directory(dir) {
        eprintln!("[debug] directory fsync after the vault rename failed: {e}");
    }

    // The other half of the gate: a flag cannot stop a write that is already
    // inside the `rename` above, so the write undoes itself instead. Both paths
    // are scrubbed — the rename leaves nothing at `tmp_path`, but a retry or a
    // platform that did not move the file might.
    if vault_dir_destroyed(dir) {
        scrub_and_remove(&vault_path);
        scrub_and_remove(&tmp_path);
        return Err(ERR_VAULT_DESTROYED.to_string());
    }

    Ok(())
}

/// `B-04`, `P-07` — the one way this application writes arbitrary bytes to an
/// arbitrary destination path: into a temporary file alongside, fsync, then
/// rename onto the destination.
///
/// ## What this is for
///
/// Every file this application writes to a path the **user** chose in a file
/// picker comes through here: a full vault backup (`backup::restore`) and an
/// `.agasec` note export (`ui::identity_dialog`). It used to open `dest` itself
/// with `truncate(true)` and write in place. The first byte of that write
/// destroyed whatever was already at that path, so a write that failed part-way
/// — the USB stick pulled out, the disk filling up — left the user with a
/// truncated old file and an incomplete new one. §7.4 of ARCHITECTURE.md asks
/// the user to keep exactly the file a backup lands on, and it was being
/// destroyed by the operation that exists to create it (`B-04`); the `.agasec`
/// export reached the same shape by a different route, with `std::fs::write`,
/// against a path that can be any file the user owns (`P-07`).
///
/// Now the destination is replaced by a rename, so there is no instant at which
/// it holds anything but a complete file: whatever was there until the rename,
/// the new bytes afterwards. An interrupted write leaves the previous file
/// **byte for byte** as it was.
///
/// ## Where it deliberately differs from [`atomic_write`]
///
/// [`atomic_write`] zero-overwrites the outgoing `vault.agamemlock` before the
/// rename — F12, so the previous ciphertext leaves the filesystem's view of
/// those blocks. **This does not, and must not.** The outgoing file here is the
/// user's own file at a path they chose, and scrubbing it is precisely the
/// destruction these two findings are about: a rename that then failed would
/// have left a scrubbed old file and no new one. Nothing is lost by the
/// omission that was not lost before — `truncate(true)` and `std::fs::write`
/// did not scrub either — and the panic wipe still destroys a file that happens
/// to live in the vault directory, by its header rather than its name.
///
/// That difference is also why this is **not** expressed in terms of
/// [`atomic_write`]. That function takes a directory and writes one fixed name
/// into it; bending it to take an arbitrary path would widen the function that
/// scrubs, and applying its scrub at a user-chosen path would make `P-07` worse
/// rather than closing it.
///
/// ## The panic wipe, at the same positions
///
/// `dest` is wherever the user pointed the picker, and the vault directory is
/// somewhere they can point it: a backup saved there is a complete vault beside
/// the live one, which is why the panic wipe destroys it (F-03). An `.agasec`
/// export saved there is a write into that directory on the same footing. The
/// gate is consulted at the same points in this sequence as in
/// [`atomic_write`]'s, and the positions are what the check means rather than
/// the line numbers:
///
/// 1. **Before bytes can become a complete file** — here that is the temp
///    file's creation, because from its fsync to the rename the temp file *is*
///    that complete file. That is the check that used to sit before the open of
///    `dest`, moved with the open it guards and not past it.
/// 2. **Before a complete file can exist at `dest`** — immediately before the
///    rename, the point [`atomic_write`] also checks. The temp file goes with
///    the refusal rather than being left behind: it holds the same bytes under
///    another name.
/// 3. **After the rename**, because a flag cannot stop a write already inside
///    the syscall. The write undoes its own work, both paths, exactly as
///    [`atomic_write`] does.
///
/// ## Never onto the vault in use (`BUG-22`)
///
/// The picker lets the user choose `vault.agamemlock` itself. A backup renamed
/// onto it would leave a vault that opens only with the backup's password and
/// recovery code; an `.agasec` export would leave no vault at all. While the
/// vault is open the handle [`acquire_vault_file_lock`] holds makes Windows
/// refuse that rename, but the handle is best-effort by its own documentation
/// and a lock during a backup lets it go, so the destination is refused here.
///
/// ## The temp file is cleaned up on every failure
///
/// It appears in a folder of the user's own — a Documents folder, a USB stick —
/// so leaving `….tmp` lying beside their file is a visible mess and was called
/// out as a regression before it could be written. Every error path below
/// removes it, and the one that removes it because a panic wipe armed scrubs it
/// first.
///
/// ## Where it lives, and why there is only one of it
///
/// It was private to `backup::restore` until `P-07`, which found the `.agasec`
/// export writing to a user-chosen path through `std::fs::write`. It moved here
/// unchanged rather than being copied or re-implemented beside that export:
/// every primitive it depends on is in this module, and a second
/// arbitrary-path write path is the defect `R-05` was decided to prevent, not a
/// fix for one.
///
/// # Errors
/// When the directory cannot be created, when the temp file cannot be created,
/// written or fsynced, when the rename onto `dest` fails after its retries,
/// when `dest` is the vault in use ([`ERR_DESTINATION_IS_THE_VAULT`]), or
/// when a panic wipe has begun destroying the directory it would land in. In
/// every one of those cases except the last, nothing at `dest` has been read or
/// written and the file previously there is unchanged.
pub fn write_bytes_to(dest: &Path, bytes: &[u8]) -> Result<(), String> {
    let parent = dest.parent().unwrap_or_else(|| Path::new(""));
    if !parent.as_os_str().is_empty() {
        std::fs::create_dir_all(parent).map_err(|e| format!("cannot create directory: {e}"))?;
    }

    let Some(name) = dest.file_name() else {
        // "a backup needs a file name" until `P-07`, when the `.agasec` export
        // became the second caller: the sentence named the one caller there
        // was, and a message that names the wrong operation is worse than a
        // general one. The condition is unreachable through either file picker
        // — both hand back a path with a name on it — so nothing a user can do
        // produces either wording.
        return Err("a destination needs a file name".to_string());
    };
    // `BUG-22`: before anything is created, because for the live vault the temp
    // file below would be the save path's own `vault.agamemlock.tmp`.
    if is_live_vault_file(dest) {
        return Err(ERR_DESTINATION_IS_THE_VAULT.to_string());
    }

    let mut tmp_name = name.to_os_string();
    tmp_name.push(TMP_SUFFIX);
    let tmp = dest.with_file_name(tmp_name);

    // Position 1 — the last point before a complete file can exist at the temp
    // path. This is the check that used to guard the open of `dest`.
    refuse_if_destroyed(parent)?;

    #[cfg(unix)]
    let mut file = {
        use std::os::unix::fs::OpenOptionsExt;
        std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&tmp)
            .map_err(|e| format!("cannot create file: {e}"))?
    };
    #[cfg(not(unix))]
    let mut file = std::fs::File::create(&tmp).map_err(|e| format!("cannot create file: {e}"))?;

    if let Err(e) = file
        .write_all(bytes)
        .and_then(|()| file.sync_all())
        .map_err(|e| format!("cannot write file: {e}"))
    {
        drop(file);
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    drop(file);

    // Position 2 — the last point before a complete file can exist at `dest`.
    if refuse_if_destroyed(parent).is_err() {
        scrub_and_remove(&tmp);
        return Err(ERR_VAULT_DESTROYED.to_string());
    }

    // `R-04`'s retry, through the one rename both write paths share. A failure
    // that survives it has replaced nothing: the previous file is still at
    // `dest`, unread and unwritten, which is the whole point of this function.
    if let Err(e) = rename_into_place(&tmp, dest) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }

    // `R-05`, through the primitive the live vault's own write uses. Reported
    // and not fatal: the file is already at its name.
    if let Err(e) = sync_directory(parent) {
        eprintln!("[debug] directory fsync after the rename failed: {e}");
    }

    // Position 3 — a flag cannot stop a write already inside the rename above.
    if vault_dir_destroyed(parent) {
        scrub_and_remove(dest);
        scrub_and_remove(&tmp);
        return Err(ERR_VAULT_DESTROYED.to_string());
    }

    Ok(())
}

// ── The one encoder ──────────────────────────────────────────────────────────

/// What to do about the TPM binding when encoding.
pub enum Tpm<'a> {
    /// Not hardware-bound. The key-name and blob fields are zeroed.
    None,
    /// Bound to `key_name`, whose sealed `blob` unseals to `supplement`.
    Bound {
        key_name: &'a str,
        blob: &'a [u8],
        supplement: &'a [u8; 32],
    },
}

/// Everything [`encode_vault`] needs beyond the payload and the password.
pub struct EncodeOptions<'a> {
    pub vault_uuid: [u8; 16],
    pub vault_name: Option<&'a str>,
    pub tpm: Tpm<'a>,
}

impl<'a> EncodeOptions<'a> {
    /// A vault that is not hardware-bound: a new vault, a backup, or a
    /// single-note export.
    #[must_use]
    pub fn plain(vault_uuid: [u8; 16], vault_name: Option<&'a str>) -> Self {
        Self {
            vault_uuid,
            vault_name,
            tpm: Tpm::None,
        }
    }
}

/// Encrypts `payload` into a complete container.
///
/// The body is one block, encrypted under Argon2id over `password`; when
/// `opts.tpm` is `Bound`, the TPM supplement is mixed into that key by HKDF, so
/// the file cannot be opened without both the password and the hardware.
///
/// The header records the key-derivation algorithm and cost `key` was derived
/// under, so the file carries what is needed to re-derive it, and whether a
/// recovery code went into it. `key` decides all three;
/// [`encode_vault_with_password`] is where this build's default profile is
/// chosen, and it is the only place that chooses one.
///
/// A two-secret container comes from a `key` built by
/// [`kdf::SessionKey::fresh_with_recovery_code`] — the backup write path, and
/// the only caller that passes one. Everything else passes a password-only key
/// and writes `recovery_code_required = 0x00`.
///
/// A payload that [`decode_vault`] would refuse to hand back is refused here,
/// before anything is encrypted: a vault is written only if it can be opened
/// again, so a fault anywhere above this costs one save and never the notes.
///
/// # Errors
/// Returns an error if the payload breaks a limit of the model, or if any key
/// derivation, encryption, serialisation or header step fails.
pub fn encode_vault(
    key: &kdf::SessionKey,
    payload: &VaultPayload,
    opts: &EncodeOptions<'_>,
) -> Result<Vec<u8>, String> {
    crate::notes::model::validate_payload(payload).map_err(|e| e.to_string())?;
    encode_checked_payload(key, payload, opts)
}

/// [`encode_vault`] after its check of the payload.
fn encode_checked_payload(
    key: &kdf::SessionKey,
    payload: &VaultPayload,
    opts: &EncodeOptions<'_>,
) -> Result<Vec<u8>, String> {
    // No Argon2id here any more: the caller derived once and carries the
    // result. `SessionKey` documents why that is sound, and why a save paying
    // for a KDF was the wrong party paying.
    let (real_enc_subkey, real_mac_key) = key.subkeys()?;

    // With TPM the encryption key is HKDF(enc_subkey || supplement); without
    // it, the subkey itself. This is the only place the two differ.
    let mut real_plaintext = format::serialize_payload(payload)?;
    let encrypted = match &opts.tpm {
        Tpm::Bound { supplement, .. } => {
            match kdf::derive_tpm_enc_key(&real_enc_subkey, supplement, &opts.vault_uuid) {
                Ok(key) => cipher::encrypt(&key, &real_plaintext),
                Err(e) => Err(e),
            }
        }
        Tpm::None => cipher::encrypt(&real_enc_subkey, &real_plaintext),
    };
    // SECURITY: the serialised payload is the whole vault in the clear. Wipe it
    // before the allocation goes back to the allocator, on the error path too.
    real_plaintext.zeroize();
    let (real_nonce, real_ct) = encrypted?;

    let tpm_fields = match &opts.tpm {
        Tpm::Bound { key_name, blob, .. } => Some(format::TpmHeaderFields { key_name, blob }),
        Tpm::None => None,
    };

    let header = format::build_header(
        &format::HeaderFields {
            vault_uuid: &opts.vault_uuid,
            vault_name: opts.vault_name,
            real_salt: key.salt(),
            real_nonce: &real_nonce,
            real_ct_len: real_ct.len(),
            // What the key in hand was derived under, taken from the key itself
            // rather than from a default here: a vault opened at the parameters
            // in its header is re-saved at those same parameters, and nothing in
            // this function has an opinion about which they should be.
            kdf: *key.kdf(),
            // Taken from the key, exactly as the salt and the cost above are:
            // the flag records whether a recovery code was mixed into the
            // master key, and `SessionKey` is the only thing that knows. There
            // is deliberately no option on `EncodeOptions` for it, so a
            // container whose flag disagrees with how its key was made cannot
            // be built. `build_header` refuses it alongside a TPM binding.
            recovery_code_required: key.requires_recovery_code(),
            tpm: tpm_fields,
        },
        &*real_mac_key,
    )?;

    let mut file_bytes = Vec::with_capacity(format::HEADER_LEN + real_ct.len());
    file_bytes.extend_from_slice(&header);
    file_bytes.extend_from_slice(&real_ct);

    Ok(file_bytes)
}

/// Derives a fresh key from `password` at this build's default profile, and
/// encodes under it.
///
/// The convenience for every caller that is *not* an open session: creating a
/// vault, restoring a backup, changing the master password, and turning the TPM
/// binding on or off. Each of those is a moment the password may be new, so
/// each wants a brand-new salt and this build's current cost — which is exactly
/// [`kdf::SessionKey::fresh`]. There is no user-facing choice of profile, so
/// there is no parameter here to pass one through.
///
/// An open session must not come through here. It holds a [`kdf::SessionKey`]
/// derived once at unlock and passes it to [`encode_vault`] directly; routing a
/// save through this function would put an Argon2id derivation back on the save
/// path, which is the cost this split exists to remove.
///
/// # Errors
/// As [`encode_vault`], plus any failure deriving the key.
pub fn encode_vault_with_password(
    password: &[u8],
    payload: &VaultPayload,
    opts: &EncodeOptions<'_>,
) -> Result<Vec<u8>, String> {
    encode_vault_fresh(password, payload, opts).map(|(bytes, _)| bytes)
}

/// Encodes under a key derived from `password` with a fresh salt, and returns
/// that key with the bytes.
///
/// `OPT-01` — for the three operations that rewrite the container while a
/// session stays open (a password change and the two TPM toggles). The session
/// has to adopt the key the new bytes were written under; deriving it again from
/// the header, as [`adopt_rewritten`] does, is a second full Argon2id run that
/// produces the same bytes as the one made here. Returning the key is the same
/// key, at no cost.
///
/// # Errors
/// Returns an error if the salt cannot be drawn, Argon2id fails, or encoding
/// fails.
pub fn encode_vault_fresh(
    password: &[u8],
    payload: &VaultPayload,
    opts: &EncodeOptions<'_>,
) -> Result<(Vec<u8>, kdf::SessionKey), String> {
    let key = kdf::SessionKey::fresh(password)?;
    let bytes = encode_vault(&key, payload, opts)?;
    Ok((bytes, key))
}

/// A container rewritten while the session stays open: the bytes to write and
/// the key they were encoded under, which the session adopts once the write has
/// landed (`OPT-01`).
///
/// Three operations produce one: a master-password change, and turning the TPM
/// binding on or off. Each lands a *new* salt on disk, which leaves the key the
/// session holds derived under the old one.
///
/// SECURITY — adopting `key` is not housekeeping, at least not for the password
/// change. The session key is what every later save encrypts with. A session
/// still holding the key derived from the *previous* password would re-encrypt
/// the vault under that password on the very next note save, silently undoing
/// the change. For the two TPM toggles the password is unchanged and the
/// consequence is only that the fresh salt gets rotated back.
pub struct Rewrite {
    /// The new container, ready for [`write_vault_bytes`].
    pub bytes: Vec<u8>,
    /// The session key for `bytes`: same password and salt as the header holds.
    pub key: kdf::SessionKey,
}

// ── The one decoder ──────────────────────────────────────────────────────────

/// Which password opened a vault.
///
/// One variant, and deliberately still an enum. Two second-password schemes
/// have come and gone through this type — a duress decoy in `0x06`, a destroy
/// verifier in `0x07` — and each arrived by adding a variant here, which made
/// every caller's `match` a compile error until it had decided what to do. A
/// bare `VaultPayload` return would let the next one be bolted on with an
/// `if` in one caller and forgotten in the others.
pub enum UnlockResult {
    /// The master password was used; carries the vault payload and the
    /// Argon2id key it was opened with.
    Real {
        payload: VaultPayload,
        /// The key this vault was just opened under, for the session to keep.
        ///
        /// Handed back rather than thrown away because the caller would
        /// otherwise have to derive it again on the very next save — the same
        /// password, the same salt, the same memory-hard work, for a key that
        /// was in this function's hand a moment ago. See
        /// [`kdf::SessionKey`].
        key: kdf::SessionKey,
    },
}

/// Decrypts a container with `password`.
///
/// One password opens a vault, and it is the master password. There is no
/// second slot to try: `0x06`'s duress decoy and `0x07`'s destroy verifier are
/// both gone, and a wrong password is simply wrong.
///
/// SECURITY — the timing profile:
///
/// * A **correct** password costs one Argon2id derivation and returns.
/// * A **wrong** one costs the same derivation and then fails the header HMAC.
///
/// A correct password over a damaged body costs the same derivation again and
/// fails at the body's AEAD tag, which is [`UnlockFailure::DamagedBody`] rather
/// than [`UnlockFailure::Auth`]: the header HMAC verified, so the password is
/// not what is wrong. See [`open_with_session`].
///
/// There is no second derivation on the failing path any more. It existed to
/// hide whether `0x07`'s destroy verifier was configured; with no such field in
/// the header there is nothing left for the clock to leak, and the work would be
/// pure cost — it made every wrong password take twice as long to reject. An
/// attacker still learns "that password was right" from the vault opening
/// rather than from timing it.
///
/// The TPM is consulted only after the header HMAC has verified, so a wrong
/// password never reaches the hardware.
///
/// # Errors
/// Returns an [`UnlockFailure`] naming which kind of failure occurred. Every
/// caller matches on it exhaustively; the categories, and the reasoning that
/// makes reporting them safe, are in [`crate::vault::error`].
pub fn decode_vault(password: &[u8], bytes: &[u8]) -> Result<UnlockResult, UnlockFailure> {
    decode_vault_inner(password, bytes, None, None)
}

/// Decrypts a container that needs **two** secrets: the password and the
/// recovery code it was written under.
///
/// The read half of the backup feature. The payload is all any caller wants —
/// a restore immediately re-encrypts it under a new device password, so the
/// backup's own key is of no further use and is not handed back.
///
/// SECURITY — what a caller can and cannot learn. There is exactly one
/// derivation and exactly one HMAC verification, and both secrets are inside
/// them: `password` goes through Argon2id under the cost the header carries, and
/// `code` is mixed into that output before the subkey split
/// ([`kdf::derive_recovery_master`]). So a wrong password, a wrong code, and
/// both wrong are **one** outcome — [`UnlockFailure::Auth`] — reached by the
/// same code path in the same time. Nothing checks the two in sequence, because
/// nothing checks them separately at all: there is one key, and it is either the
/// key that tagged this header or it is not.
///
/// A container that does **not** declare a recovery code is refused here rather
/// than opened with the code quietly discarded: being handed two secrets for a
/// one-secret file is a caller mistake, and silently ignoring a secret is how
/// one goes missing. [`decode_vault`] is the one-secret entry point.
///
/// # Errors
/// Returns [`UnlockFailure::Malformed`] when the container declares no recovery
/// code — a one-secret file handed two secrets is as structurally wrong as a
/// two-secret file handed one, and both are decided from the header before any
/// key is derived. Otherwise as [`decode_vault`].
pub fn decode_vault_real_with_recovery_code(
    password: &[u8],
    code: &RecoveryCode,
    bytes: &[u8],
) -> Result<VaultPayload, UnlockFailure> {
    match decode_vault_inner(password, bytes, None, Some(code))? {
        UnlockResult::Real { payload, .. } => Ok(payload),
    }
}

/// [`decode_vault`], with the TPM supplement optionally supplied by the caller.
///
/// The single injection point that lets the TPM-bound paths be tested on a
/// machine with no TPM: `decode_vault` passes `None` and the supplement is
/// unsealed from the header's blob, exactly as in production. There is still
/// one decoder.
fn decode_vault_inner(
    password: &[u8],
    bytes: &[u8],
    supplement_override: Option<&[u8; 32]>,
    recovery_code: Option<&RecoveryCode>,
) -> Result<UnlockResult, UnlockFailure> {
    let h = parse_container(bytes)?;

    // SECURITY — how many secrets this container takes is decided here, from
    // the header's own plaintext flag, **before any key is derived**.
    //
    // The flag is authoritative, and the two mismatches are refused rather than
    // papered over. Both refusals are reached without consulting either secret,
    // so neither charges the throttle and neither says anything about a password
    // or a code — exactly the reasoning that makes `Legacy` and `Malformed` safe
    // to report. See `UnlockFailure::RecoveryCodeRequired`.
    //
    // What this is *not* is a check of the code. Once the branch is chosen, a
    // wrong code and a wrong password are the same single failure: both feed one
    // key, and one HMAC verification decides it.
    let session = match (h.recovery_code_required, recovery_code) {
        (true, Some(code)) => kdf::SessionKey::for_salt_with_recovery_code(
            password,
            h.real_salt,
            &h.kdf,
            code,
            &h.vault_uuid,
        ),
        (false, None) => kdf::SessionKey::for_salt(password, h.real_salt, &h.kdf),
        // Needs a code and was given one secret.
        (true, None) => return Err(UnlockFailure::RecoveryCodeRequired),
        // Needs no code and was given two. A caller mistake, and refused as
        // such: opening it anyway would mean discarding a secret the caller
        // believed was required, which is how a backup gets restored without
        // anyone noticing its code never mattered.
        (false, Some(_)) => return Err(UnlockFailure::Malformed),
    };

    // A failure here is this process's own cryptography refusing to run — bad
    // Argon2 parameters, an HMAC that will not take its key. It has nothing to
    // do with the password or with the file, and reporting it as either would
    // send the user hunting for a problem that is not theirs.
    // The cost comes out of the header, already bounded by `parse_container`
    // above: a container declaring an out-of-range cost was refused as
    // `Malformed` before this line, so nothing here can be asked to allocate on
    // a hostile file's word.
    let session = session.map_err(UnlockFailure::Internal)?;
    let payload = open_with_session(&session, bytes, &h, supplement_override)?;
    Ok(UnlockResult::Real {
        payload,
        key: session,
    })
}

/// The structural checks every decode makes before any password is used.
///
/// A file this large is not a container. Nothing about a password has been
/// consulted to decide that, so it is structural, not authentication — and
/// therefore does not cost the user an attempt.
fn parse_container(bytes: &[u8]) -> Result<format::VaultHeader, UnlockFailure> {
    if bytes.len() as u64 > format::MAX_VAULT_FILE_BYTES {
        return Err(UnlockFailure::Malformed);
    }
    Ok(format::parse_header(bytes)?)
}

/// Opens `bytes`, whose header is `h`, under a key already derived for it.
///
/// Split from the derivation so that two files carrying the same salt — the
/// live vault and the temp file an interrupted save left, when that save was an
/// ordinary one — cost one Argon2id derivation between them, not two. See
/// [`decode_live_or_interrupted_save`].
///
/// # The two checks, and what each one proves
///
/// SECURITY — the order matters, and so does what is concluded from each step.
///
/// 1. **The header HMAC proves the password.** The key it is verified under is
///    `session`'s MAC subkey, and the chain behind it is closed: `session` is
///    `SessionKey::for_salt(password, h.real_salt)`, whose `master` is
///    Argon2id over the typed password and that salt and nothing else; the MAC
///    subkey is `HMAC-SHA256(master, "…mac…")`
///    ([`kdf::derive_subkeys`]). No secret the file carries, no hardware, and
///    nothing about the body enters it. So a header that verifies could only
///    have been tagged by someone holding that key, which means someone holding
///    the password: **verifying it is proof of the password**, and this is the
///    fact the branch below rests on. Verified in the other direction by
///    `a_flipped_bit_anywhere_in_the_header_breaks_the_hmac` and
///    `the_header_mac_verifies_only_under_the_password` — no other password, and
///    no edit to the header, produces a verifying header.
/// 2. **The AEAD tag proves the body.** Inside that branch the password is no
///    longer in question, so a body that fails its Poly1305 tag is not a
///    rejected password: it is a body that is not the body this vault was
///    written with. That is [`UnlockFailure::DamagedBody`] — "the password is
///    right, the contents are damaged" — which costs no attempt. A torn write
///    that reached the header's sector and not the body's is exactly this state
///    (G-08 in `STRESS_REPORT_02.md`, removed in #222), and reporting it as `Auth` charged the
///    owner for a password they had just proved.
///
/// A failure of the header HMAC is [`UnlockFailure::Auth`] and nothing more:
/// there is no way to tell a wrong password from an edited header, and no
/// reason to try.
///
/// SECURITY — why `DamagedBody` is not an oracle. It lives *inside* the branch
/// the header HMAC guards, so reaching it costs what reaching the vault itself
/// costs: the password. Someone who does not have it gets `Auth` from the line
/// at the end of this function, whatever state the body is in, because the
/// header check is decided before the body is looked at. Someone who *can*
/// write the vault folder can damage a body, but that only turns their own
/// correct password from "opens" into "`DamagedBody`", and turns nothing at all
/// for a password they do not know — and they can zero the counter trailer
/// outright, which needs no password at all (see `security::attempts`).
fn open_with_session(
    session: &kdf::SessionKey,
    bytes: &[u8],
    h: &format::VaultHeader,
    supplement_override: Option<&[u8; 32]>,
) -> Result<VaultPayload, UnlockFailure> {
    let (real_enc_subkey, real_mac_key) = session.subkeys().map_err(UnlockFailure::Internal)?;

    if integrity::verify_header_hmac(&bytes[..format::HEADER_LEN], &real_mac_key[..]).is_ok() {
        let real_ct = &bytes[h.real_ct_range()];
        let mut plaintext = match &h.tpm {
            Some(t) => {
                let mut supplement = match supplement_override {
                    Some(s) => *s,
                    None => tpm::unseal_supplement(&t.key_name, &t.blob)
                        .map_err(|e| UnlockFailure::Hardware(HardwareFailure::from(e)))?,
                };
                let key = kdf::derive_tpm_enc_key(&real_enc_subkey, &supplement, &h.vault_uuid);
                supplement.zeroize();
                let key = key.map_err(UnlockFailure::Internal)?;
                // The header HMAC verified above, so the password is proven and
                // a failing body tag is a damaged body, not a rejected password.
                cipher::decrypt(&key, &h.real_nonce, real_ct)
                    .map_err(|_| UnlockFailure::DamagedBody)?
            }
            None => cipher::decrypt(&real_enc_subkey, &h.real_nonce, real_ct)
                .map_err(|_| UnlockFailure::DamagedBody)?,
        };
        let payload = format::deserialize_payload(&plaintext);
        plaintext.zeroize();
        // The AEAD tag has already verified, so the password was right and these
        // bytes are the ones this vault was written with. A payload that will
        // not decode, or that breaks the model limits, is therefore a damaged or
        // wrongly-produced *container* rather than a rejected password —
        // `Malformed`, not `Auth` — and one in a layout an older build wrote is
        // `Legacy`, which says so in as many words (`PayloadError`). Neither
        // costs an attempt, and neither can be an oracle: a wrong password
        // never reaches this line.
        let payload = payload.map_err(UnlockFailure::from)?;
        crate::notes::model::validate_payload(&payload).map_err(|_| UnlockFailure::Malformed)?;
        return Ok(payload);
    }

    // The header HMAC did not verify under a key derived from this password,
    // so this is not the password. There is nothing else to try — and nothing
    // more to say than `Auth`: a wrong password and an edited header are one
    // outcome, and the body has not been looked at.
    Err(UnlockFailure::Auth)
}

/// Which file an unlock opened when an interrupted save had left a second
/// candidate beside the vault — see `vault::recovery` for the whole rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Candidate {
    /// There was one candidate, the live vault, and it opened.
    LiveOnly,
    /// The live vault opened and the interrupted save did not win: it is
    /// older by the payload's own `modified_at`.
    LiveOverOlderSave,
    /// The live vault opened and the interrupted save did not open with this
    /// password.
    LiveOverUnopenedSave,
    /// The interrupted save opened and is to be put in place of the live file.
    ///
    /// Reached both when the password opened the save alone and when it opened
    /// both files and the save is the newer. Those two are not the same fact
    /// about the live vault, and the difference decides what an unlock may do
    /// when the file moves fail — so it is carried by
    /// [`Decoded::live_also_opened`] rather than by this enum, which says which
    /// file the rule chose and nothing else.
    InterruptedSave,
}

/// What one unlock's decode decided, and what it can fall back to.
///
/// [`decode_live_or_interrupted_save`] can open **two** vaults from one
/// password: the file the rule chose, and the live vault when the same password
/// opened that too. Both are handed back, because whether the live vault opened
/// is what the unlock needs to know if the file moves the choice requires cannot
/// be carried out — see `ui::lock_screen::finish_unlock`.
pub struct Decoded {
    /// The file the rule chose, and the key it opened under.
    pub opened: UnlockResult,
    /// Which file that was.
    pub chosen: Candidate,
    /// The live vault, opened by this same decode under this same password.
    ///
    /// SECURITY: `Some` **only** in the one case where the live file's own
    /// header HMAC verified under a key derived from the password that was
    /// typed — that is, only when the password is proven against the live vault
    /// itself. It is `None` whenever the live file did not open, whatever the
    /// temp file did, which is what keeps a temp file anyone can plant from
    /// standing in for the live vault's own proof. See
    /// [`LiveAlsoOpened`] and the charge in `finish_unlock`.
    ///
    /// Carrying it means a second decrypted payload exists for the frames the
    /// unlock job is in flight. It is no new class of exposure — a payload has
    /// always lived in unlocked heap memory, only the derived key is page-locked
    /// — and `VaultPayload` zeroizes on drop, which happens the moment the
    /// promotion succeeds.
    pub live_also_opened: Option<LiveAlsoOpened>,
}

/// The live vault, opened by the same attempt that chose the interrupted save.
pub struct LiveAlsoOpened {
    /// The live vault's payload, as this attempt decrypted it.
    pub payload: VaultPayload,
    /// The key the live file opened under, when that is **not** the key
    /// [`Decoded::opened`] carries.
    ///
    /// `None` exactly when the two files share a salt. A key is a function of
    /// the password and the salt and nothing else, so there is then one key for
    /// both files and it is handed back once, with the chosen file. The two
    /// cases are kept apart in the type because a session left holding a key
    /// derived for another salt could not save at all: the salt check every save
    /// makes would refuse it.
    pub key: Option<kdf::SessionKey>,
}

/// [`decode_vault`] for an unlock that has a second candidate: the complete
/// temp file an interrupted save left beside the live vault.
///
/// `interrupted` is `None` for every ordinary unlock, and then this **is**
/// `decode_vault` — one derivation, one decode, the same result.
///
/// When it is `Some`, the one password is tried against both files and the rule
/// in `vault::recovery` decides between them:
///
/// * **Both open** — the newer by the payload's own `modified_at` wins; a tie
///   goes to the interrupted save, which is by construction the later write.
///   Both payloads come back: the winner as [`Decoded::opened`] and the live
///   vault as [`Decoded::live_also_opened`], so a caller that cannot move the
///   files still has the live vault this password proved.
/// * **One opens** — that one, and `live_also_opened` is `None`: either the live
///   file is the winner, or it did not open at all.
///
///   The second of those two is the branch the unlock screen now stops at.
///   `Candidate::InterruptedSave` with `live_also_opened` `None` says: the file
///   the rule chose is the temp file, and this password has proved **nothing**
///   about the vault currently in place. Promoting on that basis replaces a vault
///   the password does not open, and the two ways to arrive here cannot be told
///   apart by content — a save interrupted after a password change and a
///   container planted by whoever can write the folder look the same, both under
///   a fresh salt and a password the live file does not share. So
///   `ui::lock_screen::finish_unlock` asks the user before any file moves, and
///   `vault::recovery`'s module docs hold the rule in full. Nothing here changes
///   for it: this function reads no file and moves none, and the fact the answer
///   turns on is the one it already reported.
/// * **Neither** — the live file's own failure, exactly as a single decode
///   would have reported it. The second file adds nothing to the verdict, so it
///   cannot turn a wrong password into a refunded one. It cannot take a refund
///   away either: a live file whose header verified and whose body did not is
///   [`UnlockFailure::DamagedBody`] here as it is anywhere, however the temp
///   file failed.
///
/// SECURITY — the cost. The two files share a salt whenever the interrupted
/// save was an ordinary one, and then the key is derived **once** and both are
/// opened under it. A password change, a TPM toggle or a restore writes a fresh
/// salt, and only then is there a second derivation. The caller charged the
/// attempt once before this ran, however many candidates there are.
///
/// SECURITY — what the caller may conclude about the live vault. The live file
/// opened if and only if [`Decoded::live_also_opened`] is `Some` or
/// [`Decoded::chosen`] is one of the three `Live…` variants. Nothing else in
/// the result says so, and in particular `Candidate::InterruptedSave` on its
/// own does not: the save may have been the only file that opened.
///
/// # Errors
/// As [`decode_vault`], for the live file.
pub fn decode_live_or_interrupted_save(
    password: &[u8],
    live: &[u8],
    interrupted: Option<&[u8]>,
) -> Result<Decoded, UnlockFailure> {
    let plain = |opened, chosen| Decoded {
        opened,
        chosen,
        live_also_opened: None,
    };
    let Some(interrupted) = interrupted else {
        return decode_vault(password, live).map(|r| plain(r, Candidate::LiveOnly));
    };
    let live_header = parse_container(live)?;
    let live_key = kdf::SessionKey::for_salt(password, live_header.real_salt, &live_header.kdf)
        .map_err(UnlockFailure::Internal)?;
    let live_opened = open_with_session(&live_key, live, &live_header, None);

    // The interrupted save's header was checked for completeness before it was
    // offered; a failure to parse it here means it is not a candidate at all.
    let Ok(save_header) = parse_container(interrupted) else {
        return live_opened.map(|payload| {
            plain(
                UnlockResult::Real {
                    payload,
                    key: live_key,
                },
                Candidate::LiveOverUnopenedSave,
            )
        });
    };
    let save_key = if save_header.real_salt == live_header.real_salt {
        None
    } else {
        Some(
            kdf::SessionKey::for_salt(password, save_header.real_salt, &save_header.kdf)
                .map_err(UnlockFailure::Internal)?,
        )
    };
    let save_opened = open_with_session(
        save_key.as_ref().unwrap_or(&live_key),
        interrupted,
        &save_header,
        None,
    );

    let real = |payload, key| UnlockResult::Real { payload, key };
    match (live_opened, save_opened) {
        (Ok(live_payload), Ok(save_payload)) => {
            if save_payload.modified_at >= live_payload.modified_at {
                // Both opened and the save is the newer. The live vault goes
                // back with it: this attempt proved the password against the
                // live file, and an unlock that cannot move the files may open
                // it instead of refusing.
                //
                // Which key goes where is decided by the same fact that decided
                // whether a second one was derived at all — `save_key` is
                // `Some` exactly when the salts differ — so the chosen file and
                // the live file can never be handed a key derived for the
                // other's salt.
                let (key, live_key) = match save_key {
                    Some(save_key) => (save_key, Some(live_key)),
                    None => (live_key, None),
                };
                Ok(Decoded {
                    opened: real(save_payload, key),
                    chosen: Candidate::InterruptedSave,
                    live_also_opened: Some(LiveAlsoOpened {
                        payload: live_payload,
                        key: live_key,
                    }),
                })
            } else {
                drop(save_payload);
                Ok(plain(
                    real(live_payload, live_key),
                    Candidate::LiveOverOlderSave,
                ))
            }
        }
        // The save alone. There is no proof about the live vault here, so there
        // is nothing to fall back to and nothing to refund.
        (Err(_), Ok(save_payload)) => {
            let key = save_key.unwrap_or(live_key);
            Ok(plain(real(save_payload, key), Candidate::InterruptedSave))
        }
        (Ok(live_payload), Err(_)) => Ok(plain(
            real(live_payload, live_key),
            Candidate::LiveOverUnopenedSave,
        )),
        // Neither: the live file's failure, as a single decode reports it.
        (Err(failure), Err(_)) => Err(failure),
    }
}

/// Decrypts a container and hands back the payload.
///
/// The convenience every caller outside the lock screen wants: it has one
/// outcome to handle rather than a `match` on a one-variant enum.
///
/// # Errors
/// As [`decode_vault`].
pub fn decode_vault_real(password: &[u8], bytes: &[u8]) -> Result<VaultPayload, UnlockFailure> {
    match decode_vault(password, bytes)? {
        UnlockResult::Real { payload, .. } => Ok(payload),
    }
}

// ── Which TPM keys are still referenced ──────────────────────────────────────

/// Whether a filename in the vault directory names a file that could be a
/// vault-format container.
///
/// Two shapes, and the boundary matters enough to state both halves:
///
/// * **In** — anything ending `.agamemlock`. That is the live vault, every
///   `vault-safety-*.agamemlock` a restore left behind, and any backup a user
///   happens to have parked next to them. Also [`VAULT_TMP`] by its exact name:
///   it does *not* end in `.agamemlock`, and it is a complete, decryptable
///   vault whenever it exists — that is the whole point of it.
/// * **Out** — every other name. A `.agasec` exchange file is a different
///   format that references no TPM key. A `.txt`, a `.log`, a stray download,
///   a subdirectory: none of them can name a key, so none of them is a reason
///   to refuse to sweep.
///
/// That second half is deliberate. The sweep fails closed on anything it cannot
/// account for, and if an unrecognised file counted as unaccountable then one
/// stray file in the vault folder would suppress the sweep for good and let the
/// key store grow without limit. The rule is therefore: a file that *claims* to
/// be one of ours must be readable and parseable; a file that does not claim to
/// be one of ours is not this function's business.
#[must_use]
pub fn is_vault_format_filename(name: &std::ffi::OsStr) -> bool {
    let Some(name) = name.to_str() else {
        // A name that is not UTF-8 cannot be one this application wrote: every
        // vault-format file it creates is ASCII. Treated as "not ours".
        return false;
    };
    name == VAULT_TMP || name.ends_with(".agamemlock")
}

/// Surveys `dir` and reports which TPM key names its vault-format files still
/// reference.
///
/// Returns [`tpm::KeepSet::Incomplete`] — which suppresses the sweep entirely —
/// when the directory cannot be listed, or when any *candidate* file (see
/// [`is_vault_format_filename`]) cannot be read or will not parse as a header.
///
/// An unparseable `.agamemlock` blocks the sweep on purpose. It may be a
/// damaged vault that is still bound, and the one thing that cannot be done is
/// to guess: its key name is exactly what could not be read. The block is not
/// permanent — Settings lists the complete copies of the vault sitting in this
/// folder and offers to securely delete them, which clears the obstruction —
/// but it is the right way round, because the cost of being wrong here is a
/// user's data.
///
/// The survey itself is [`survey_tpm_key_names_in`], with [`read_every_entry`] as
/// its rule: every candidate is read, by path, following whatever is at it.
/// Nothing is declined. This is the view of it the orphan sweep needs, and it is
/// exactly what this function returned before the panic wipe began to use the
/// same survey — including for the two kinds of entry the wipe's own view now
/// declines.
///
/// SECURITY — **this view must not narrow.** The set it returns is a *protection*
/// list: every name in it is a key the sweep will spare. Declining to read an
/// entry here would mean a key that entry references stops being protected, and
/// the sweep would delete the key to a vault that still needs it — the F-08
/// failure, in the direction that costs a user their data. Whatever the panic
/// wipe's view of the same survey declines, this one still reads; see
/// [`survey_tpm_key_names_in`] for the two views side by side, and
/// `security::wipe::coverage_tests::the_sweeps_keep_set_still_spares_what_it_always_spared`
/// for the pin.
#[must_use]
pub fn tpm_keys_in_use_in(dir: &Path) -> tpm::KeepSet {
    survey_tpm_key_names_in(dir, read_every_entry).into_keep_set()
}

/// Every TPM key a vault under this Windows account still needs: what
/// [`tpm_keys_in_use_in`] finds in the vault directory this process uses, and in
/// every other installation's.
///
/// `BUG-33`: the key store is the account's, not this installation's. A keep-set
/// read off this folder alone called the key of the Store package's vault an
/// orphan whenever TPM Protection was switched in a plain executable, and the
/// other way round — and the sweep deleted it. A folder that cannot be accounted
/// for blocks the sweep, as a file in this one does.
#[must_use]
pub fn tpm_keys_in_use() -> tpm::KeepSet {
    let own = match vault_dir() {
        Ok(dir) => dir,
        Err(e) => {
            return tpm::KeepSet::Incomplete(format!("the vault directory did not resolve: {e}"))
        }
    };
    let others = match crate::platform::other_vault_dirs(&own) {
        Ok(dirs) => dirs,
        Err(e) => {
            return tpm::KeepSet::Incomplete(format!(
                "another installation's vault directory could not be looked for: {e}"
            ))
        }
    };
    others.iter().fold(tpm_keys_in_use_in(&own), |keep, dir| {
        keep.and(tpm_keys_in_use_in(dir))
    })
}

/// What a survey of the vault directory found: the TPM key names its
/// vault-format files reference, and whether it could account for all of them.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct TpmKeySurvey {
    /// Every key name read from a vault-format file that could be read.
    pub names: std::collections::BTreeSet<String>,
    /// Why the survey is not exhaustive, when it is not: the first thing it
    /// could not account for. Never names a file or a key — it reaches stderr.
    pub incomplete: Option<String>,
}

impl TpmKeySurvey {
    /// The orphan sweep's view: every name found when the survey is complete,
    /// and nothing at all otherwise — see [`tpm::KeepSet`] for why an
    /// incomplete survey must sweep nothing.
    #[must_use]
    pub fn into_keep_set(self) -> tpm::KeepSet {
        match self.incomplete {
            Some(why) => tpm::KeepSet::Incomplete(why),
            None => tpm::KeepSet::Surveyed(self.names),
        }
    }
}

/// What a survey's entry rule made of one candidate entry.
///
/// Three variants and not a `bool`, because the panic wipe has entries it
/// declines to read *deliberately* and entries it *could not* read, and the
/// difference between those two is the difference between a survey that is
/// complete and one that has to say it is not.
///
/// The rule reads the bytes itself rather than returning a verdict for the survey
/// to act on, because the panic wipe's rule decides from an open handle and then
/// has to read the header **through that same handle** — reading the path again
/// afterwards would be a second look at a name the decision was already made
/// about, which is the race `security::wipe` carries a fix for everywhere else.
pub enum SurveyedEntry {
    /// The entry's bytes, for a header to be parsed out of.
    Read(Vec<u8>),
    /// Contributes no key name, deliberately. Not a failure: the survey is still
    /// complete.
    Declined,
    /// Contributes no key name because it could not be read, so the survey is not
    /// exhaustive and records why.
    ///
    /// SECURITY: names no file and no key. It reaches stderr.
    Unreadable(String),
}

/// The orphan sweep's entry rule: read every candidate, by path, following
/// whatever is at it.
///
/// Exactly what [`survey_tpm_key_names_in`] did for every entry before it took a
/// rule, and it must stay that way — see [`tpm_keys_in_use_in`] for why a keep-set
/// may only ever grow.
#[must_use]
pub fn read_every_entry(path: &Path) -> SurveyedEntry {
    match read_vault_bytes_at(path) {
        Ok(bytes) => SurveyedEntry::Read(bytes),
        // Deliberately not naming the file: this string reaches stderr.
        Err(_) => SurveyedEntry::Unreadable(
            "a vault-format file in the vault directory could not be read".to_string(),
        ),
    }
}

/// The one survey of the TPM key names the vault directory's files reference.
///
/// Two consumers read it differently, which is why it records both what it
/// found and whether it found everything, instead of stopping at the first
/// file it cannot account for:
///
/// * the orphan sweep ([`tpm_keys_in_use_in`]) must sweep nothing unless the
///   survey is complete, so it takes `incomplete` as a veto;
/// * the panic wipe deletes every key the survey *did* find, each one only if
///   `tpm::delete_tpm_key` can prove it is AgamemLock's, and records that the
///   survey was incomplete rather than deleting nothing.
///
/// `read` is where the two views differ, and it is the *only* place they differ:
/// one directory listing, one filename predicate, one header parse, one place
/// that records incompleteness.
///
/// * The orphan sweep passes [`read_every_entry`] — every candidate, by path,
///   following whatever is at it. It declines nothing, and it may never start to:
///   its result is a list of keys to *spare*.
/// * The panic wipe passes a rule that decides from an **open handle** and
///   declines two kinds of entry, because a key name read through either belongs
///   to a vault the wipe is not entitled to reach: a **reparse point**, which it
///   does not follow, and an entry with **more than one hard link**, whose
///   contents live somewhere it deliberately leaves alone. See
///   `security::wipe::key_name_readable_from`.
///
/// A declined entry does not make the survey incomplete — it is a decision, not a
/// failure. An entry the rule could not read does, and says so.
#[must_use]
pub fn survey_tpm_key_names_in(dir: &Path, read: fn(&Path) -> SurveyedEntry) -> TpmKeySurvey {
    let mut survey = TpmKeySurvey::default();
    let mut incomplete = |why: String| {
        survey.incomplete.get_or_insert(why);
    };

    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) => {
            incomplete(format!("the vault directory could not be listed: {e}"));
            return survey;
        }
    };

    let mut names = std::collections::BTreeSet::new();
    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(e) => {
                incomplete(format!("a vault directory entry could not be read: {e}"));
                continue;
            }
        };
        if !is_vault_format_filename(&entry.file_name()) {
            continue;
        }
        // A directory that happens to be named like a vault is not a vault, and
        // reading it would fail for a reason that says nothing about keys.
        if entry.file_type().is_ok_and(|t| t.is_dir()) {
            continue;
        }
        let bytes = match read(&entry.path()) {
            SurveyedEntry::Read(bytes) => bytes,
            SurveyedEntry::Declined => continue,
            SurveyedEntry::Unreadable(why) => {
                incomplete(why);
                continue;
            }
        };
        let Ok(header) = format::parse_header(&bytes) else {
            incomplete(
                "a vault-format file in the vault directory has an unreadable header".to_string(),
            );
            continue;
        };
        if let Some(t) = header.tpm {
            names.insert(t.key_name);
        }
    }
    survey.names = names;
    survey
}

/// [`survey_tpm_key_names_in`] for the vault directory this process uses.
#[must_use]
pub fn survey_tpm_key_names(read: fn(&Path) -> SurveyedEntry) -> TpmKeySurvey {
    match vault_dir() {
        Ok(dir) => survey_tpm_key_names_in(&dir, read),
        Err(e) => TpmKeySurvey {
            names: std::collections::BTreeSet::new(),
            incomplete: Some(format!("the vault directory did not resolve: {e}")),
        },
    }
}

// ── Saving ───────────────────────────────────────────────────────────────────

/// The optional protection a vault already has, lifted out of its current file.
///
/// Every ordinary save has to carry it forward: re-sealing a fresh TPM
/// supplement on every save would orphan the previous key. Reading it back off
/// disk keeps the file itself the authority on what protection it carries.
///
/// Still a struct rather than a bare `Option`, because it has held two fields
/// before and the shape is what makes adding a third a change every caller
/// sees.
pub struct CarriedProtections {
    tpm: Option<(String, Vec<u8>, [u8; 32])>,
}

impl CarriedProtections {
    /// Reads the TPM binding out of `bytes`.
    ///
    /// # Errors
    /// Returns [`UnlockFailure::Malformed`] or [`UnlockFailure::Legacy`] if the
    /// header will not parse, and [`UnlockFailure::Hardware`] if the vault is
    /// TPM-bound and the supplement cannot be unsealed — never a silent "no
    /// protections", which would write them away.
    pub fn read_from(bytes: &[u8]) -> Result<Self, UnlockFailure> {
        let h = format::parse_header(bytes)?;
        let tpm = match &h.tpm {
            Some(t) => {
                let supplement = tpm::unseal_supplement(&t.key_name, &t.blob)
                    .map_err(|e| UnlockFailure::Hardware(HardwareFailure::from(e)))?;
                Some((t.key_name.clone(), t.blob.clone(), supplement))
            }
            None => None,
        };
        Ok(Self { tpm })
    }

    /// Borrows the carried TPM binding as an encoder input.
    #[must_use]
    pub fn tpm(&self) -> Tpm<'_> {
        match &self.tpm {
            Some((key_name, blob, supplement)) => Tpm::Bound {
                key_name,
                blob,
                supplement,
            },
            None => Tpm::None,
        }
    }
}

impl Drop for CarriedProtections {
    fn drop(&mut self) {
        // The supplement is the secret half of the TPM-bound key.
        if let Some((_, _, supplement)) = &mut self.tpm {
            supplement.zeroize();
        }
    }
}

/// Re-encrypts the open vault and writes it, keeping the protections it has.
///
/// The one save path behind every note, contact and settings change. It reads
/// the vault back to lift its TPM binding, then encodes once — there is no
/// format to choose, only a field to carry.
///
/// SECURITY — **a save never overwrites a vault this session did not open**
/// (F-01). The session key is derived from the password *and* the salt of the
/// file it unlocked, and every save under it writes that same salt back. A
/// password change, a TPM toggle and a restore each rewrite the vault under a
/// fresh salt. So a file on disk whose salt is not the session key's is a vault
/// that has been rewritten since this session opened it, and encrypting over it
/// with the session's key would silently put back the password it was rewritten
/// under — which is exactly how an abandoned password change used to be undone.
/// The vault UUID cannot tell the two apart: it survives every rewrite. The salt
/// is already in the header; nothing is added to the format to make this check.
///
/// The session's own rewrites adopt the new key before the next save
/// (`adopt_rewritten`), so they pass it.
///
/// `R-04` — **a save is no longer permanently refused by what an earlier failed
/// rename left behind.** Two branches, one on each side of the write, and
/// neither of them decides anything:
/// [`recover_before_reading_the_live_vault`] runs first, for a live file this
/// build cannot parse, and [`write_vault_bytes`] holds the other, for a rename
/// that fails inside this very call. Both ask `vault::recovery`, which owns the
/// decision table and has one implementation of it.
///
/// What is *not* recovered from, deliberately: a live file that parses under a
/// salt this session's key does not hold. That is the refusal below, it means
/// the vault was rewritten by something else, and replacing it on this
/// session's authority is precisely what the check exists to prevent. It stays
/// permanent for the session, and `ui::main_window::persist_vault` now shows it
/// without an expiry instead of for five seconds.
///
/// # Errors
/// Returns an error if the current vault cannot be read or parsed, **if it was
/// rewritten since this session opened it** — in which case nothing is written
/// — if its TPM supplement cannot be unsealed, or if any crypto or write step
/// fails.
pub fn save_vault(
    key: &kdf::SessionKey,
    vault_uuid: [u8; 16],
    vault_name: Option<&str>,
    payload: &VaultPayload,
) -> Result<(), String> {
    recover_before_reading_the_live_vault();
    let existing = read_vault_bytes()?;
    let on_disk = format::parse_header(&existing).map_err(|e| e.to_string())?;
    if on_disk.real_salt != *key.salt() {
        return Err(ERR_VAULT_REWRITTEN_SINCE_OPENED.to_string());
    }
    let carried = CarriedProtections::read_from(&existing).map_err(|e| e.to_string())?;
    let bytes = encode_vault(
        key,
        payload,
        &EncodeOptions {
            vault_uuid,
            vault_name,
            tpm: carried.tpm(),
        },
    )?;
    // `T-05` — the supplement is wiped here, not at the end of the function.
    // `encode_vault` above is the only thing that needs it: it mixes the
    // supplement into the encryption key with HKDF and is done with it. What
    // follows is a temp file, an `fsync`, a rename and another `fsync` — a disk
    // write, which can block for as long as the disk takes, and used to be
    // exactly as long as half the vault's encryption key stayed in unlocked,
    // pageable heap for no reason. Dropping the binding runs
    // `CarriedProtections::drop`, which zeroizes it.
    drop(carried);
    write_vault_bytes(&bytes)
}

/// `R-04` — the other half of the in-session recovery branch: the one a save
/// hits **before** it writes anything.
///
/// A rename that failed on an earlier save left the live file unreadable, so
/// [`save_vault`] does not even reach its own write — it fails on the
/// `read_vault_bytes` or the `parse_header` at the top, and did so for every
/// save for the rest of the session. The write-side branch in
/// [`write_vault_bytes`] cannot help there: the failure is in front of it.
///
/// So the question is asked once, before the read, and **only when the live file
/// is not one a save could proceed over**: missing, or with a header this build
/// cannot parse. That is the narrowest condition that covers the finding, and
/// narrowing it matters, because the answer costs a `read_dir`-free pair of
/// opens and the common case is a healthy vault, which is excluded by the
/// `is_some` below before anything else runs.
///
/// **It decides nothing.** Same function, same table, same module as the
/// write-side branch — see [`write_vault_bytes`] for the whole of that
/// argument. A live file whose header *parses* is deliberately not offered to
/// recovery here, and that is not a shortcut: recovery would decline it anyway
/// (a parsable live vault is never replaced without a password), and the save
/// that follows has its own answer for it — the salt check, whose refusal is
/// permanent for the session by design and is now reported as such rather than
/// for five seconds.
///
/// Silent in both directions. A recovery that happened is reported by the save
/// succeeding; one that could not be made leaves the save to fail exactly as it
/// did before this existed.
fn recover_before_reading_the_live_vault() {
    let Ok(dir) = vault_dir() else {
        return;
    };
    let live_parses = read_vault_bytes_at(&dir.join(VAULT_FILE))
        .ok()
        .and_then(|bytes| format::parse_header(&bytes).ok())
        .is_some();
    if live_parses {
        return;
    }
    // As in `write_vault_bytes`: a wipe is final, and nothing puts a vault back
    // into a directory it has begun destroying.
    if vault_dir_destroyed(&dir) {
        return;
    }
    let _ = crate::vault::recovery::recover_interrupted_save_in(&dir);
}

/// Why [`save_vault`] refused: the vault file was rewritten — under a new
/// password, a TPM change or a restore — after this session opened it.
///
/// Says what to do and names nothing: no path, no password.
pub const ERR_VAULT_REWRITTEN_SINCE_OPENED: &str = "Not saved: the vault file was changed \
     after this session opened it (a new password, a TPM change or a restore). \
     Lock and unlock again to continue.";

// ── Turning the optional feature on and off ──────────────────────────────────

/// Proves `password` opens `vault_bytes`, and nothing more (`REL-04`).
///
/// The screen-capture toggle's verification, and the TPM toggles' verification
/// exactly: the same decoder over the same live vault bytes, so a wrong
/// password, a vault this machine cannot unseal and a damaged file come back as
/// the same [`UnlockFailure`] categories the TPM dialogs show. The payload it
/// decodes is dropped — and so wiped — before this returns; the caller's open
/// session already holds the vault, and the setting is saved through it.
///
/// It charges nothing, for the reason `enable_tpm_on_vault` charges nothing:
/// it is reachable only from Settings, behind an open vault, so whoever is
/// typing is already looking at the notes (`security::attempts`).
///
/// # Errors
/// The decoder's own [`UnlockFailure`] when the vault will not open.
pub fn verify_master_password(password: &[u8], vault_bytes: &[u8]) -> Result<(), UnlockFailure> {
    decode_vault_real(password, vault_bytes).map(drop)
}

/// Rewrites `vault_bytes` bound to a freshly created TPM key.
///
/// Returns the rewrite and the key name, which the caller must remember: the
/// key is created here but only becomes load-bearing once the bytes are on
/// disk, so the caller writes first and records second.
///
/// # Errors
/// Returns the decoder's own [`UnlockFailure`] when the vault will not open —
/// so a wrong password, a hardware refusal and a damaged file stay apart all
/// the way to the dialog — and [`UnlockFailure::Internal`] for a failure of the
/// TPM seal or of any crypto step. A key created here is deleted again if the
/// seal or the encode fails.
pub fn enable_tpm_on_vault(
    password: &[u8],
    vault_bytes: &[u8],
) -> Result<(Rewrite, String), UnlockFailure> {
    let h = format::parse_header(vault_bytes)?;
    let payload = decode_vault_real(password, vault_bytes)?;

    // The password is verified and the live vault is not bound yet, so this is
    // the one moment a sweep can run — which is why there is no separate
    // button. It must not sweep blind, though: "the vault is unbound, therefore
    // every key is an orphan" is true of the live file and false of copies of
    // it. A backup taken while bound, or a `vault-safety-*.agamemlock` a
    // restore left behind, still names a key it needs. The keep-set is read off
    // the files actually in the directory, and the sweep declines to run at all
    // if that survey was not exhaustive. See `tpm::KeepSet`.
    let keep = tpm_keys_in_use();
    let (orphans_deleted, orphan_errors) = tpm::cleanup_orphan_tpm_keys(&keep);
    if orphans_deleted > 0 || !orphan_errors.is_empty() {
        eprintln!(
            "[debug] Pre-enable TPM cleanup: {} removed, {} error(s)",
            orphans_deleted,
            orphan_errors.len()
        );
        for err in &orphan_errors {
            eprintln!("[debug] Pre-enable TPM cleanup: {err}");
        }
    }

    // `M-18`: the key's name and the supplement come from the one fallible
    // randomness source; an entropy failure is this function's error, before
    // any key is created.
    let key_name = crate::crypto::random::random_uuid_v4()
        .map_err(UnlockFailure::Internal)?
        .to_string();
    let mut supplement = [0u8; 32];
    crate::crypto::random::fill_random(&mut supplement).map_err(UnlockFailure::Internal)?;

    // SECURITY: zeroize the binding, not a copy — `[u8; 32]` is `Copy`, so
    // wiping a shadowed clone would leave the real supplement on the stack.
    let blob = match tpm::seal_supplement(&key_name, &supplement) {
        Ok(blob) => blob,
        Err(e) => {
            supplement.zeroize();
            // `BUG-05`: `seal_supplement` creates and finalises the persisted
            // key before it encrypts, so a failure in `NCryptEncrypt` (or a blob
            // too large for the slot) leaves a key in the store that no file
            // references. It opens nothing, but an `AgamemLock-<uuid>` key says
            // a vault existed here. Deleted for the same reason as on the
            // encode failure below; `delete_tpm_key` refuses a key it did not
            // name and does nothing for one that was never created.
            let _ = tpm::delete_tpm_key(&key_name);
            // Sealing, not unsealing: this is the hardware refusing to create a
            // binding rather than refusing to honour one, so it is not the
            // "this vault belongs to another machine" category. The platform's
            // own sentence is carried through.
            return Err(UnlockFailure::Internal(e.to_string()));
        }
    };

    let result = encode_vault_fresh(
        password,
        &payload,
        &EncodeOptions {
            vault_uuid: h.vault_uuid,
            vault_name: h.vault_name.as_deref(),
            tpm: Tpm::Bound {
                key_name: &key_name,
                blob: &blob,
                supplement: &supplement,
            },
        },
    );
    supplement.zeroize();

    match result {
        Ok((bytes, key)) => Ok((Rewrite { bytes, key }, key_name)),
        Err(e) => {
            // The key is useless without the file that references it.
            let _ = tpm::delete_tpm_key(&key_name);
            Err(UnlockFailure::Internal(e))
        }
    }
}

/// Rewrites `vault_bytes` with the TPM binding removed.
///
/// Returns the rewrite and the key name that is now unreferenced. Does **not**
/// delete the key: the caller writes the new vault first and deletes only once
/// that write succeeded, or a failed write would leave a bound vault whose key
/// is gone.
///
/// # Errors
/// Returns the decoder's own [`UnlockFailure`] when the vault will not open,
/// and [`UnlockFailure::Internal`] if the vault is not TPM-bound (a state the
/// Settings dialog does not offer this action from) or any crypto step fails.
pub fn disable_tpm_on_vault(
    password: &[u8],
    vault_bytes: &[u8],
) -> Result<(Rewrite, String), UnlockFailure> {
    let h = format::parse_header(vault_bytes)?;
    let Some(tpm_fields) = &h.tpm else {
        return Err(UnlockFailure::Internal(
            "This vault is not TPM-protected.".to_string(),
        ));
    };
    let key_name = tpm_fields.key_name.clone();
    let payload = decode_vault_real(password, vault_bytes)?;

    let (bytes, key) = encode_vault_fresh(
        password,
        &payload,
        &EncodeOptions {
            vault_uuid: h.vault_uuid,
            vault_name: h.vault_name.as_deref(),
            tpm: Tpm::None,
        },
    )
    .map_err(UnlockFailure::Internal)?;
    Ok((Rewrite { bytes, key }, key_name))
}

/// Re-encrypts a vault under `new_password`, keeping everything else.
///
/// The TPM binding survives: it is a field, and a password change rewrites the
/// body only.
///
/// # Errors
/// Returns the decoder's own [`UnlockFailure`] when the vault will not open
/// under `current_password` — the dialog needs to tell "that is not your
/// current password" apart from "this machine cannot unseal this vault", and
/// used to report both as the former — and [`UnlockFailure::Internal`] if any
/// crypto step fails.
pub fn change_master_password(
    current_password: &[u8],
    new_password: &[u8],
    vault_bytes: &[u8],
) -> Result<Rewrite, UnlockFailure> {
    let h = format::parse_header(vault_bytes)?;
    let payload = decode_vault_real(current_password, vault_bytes)?;
    let carried = CarriedProtections::read_from(vault_bytes)?;
    let rewrite = encode_vault_fresh(
        new_password,
        &payload,
        &EncodeOptions {
            vault_uuid: h.vault_uuid,
            vault_name: h.vault_name.as_deref(),
            tpm: carried.tpm(),
        },
    )
    .map(|(bytes, key)| Rewrite { bytes, key })
    .map_err(UnlockFailure::Internal);
    // `T-05` — wiped as soon as the HKDF mixing inside the encode is done,
    // rather than when the function returns. It made no difference today, since
    // the encode was the tail expression; it makes one the moment anything is
    // added after it, which is how this stopped being true on the save path.
    drop(carried);
    rewrite
}

/// `T-08` — what the vault file on disk says about its hardware binding, read
/// back after an operation rather than inferred from what the operation was
/// trying to do.
///
/// The reason this type exists at all is that there was no way to answer the
/// question except by trusting the attempt. `ui::main_window::finish_tpm_toggle`
/// reported "TPM Protection enabled." on a job that returned `Ok`, and
/// "enable failed" on one that did not, and neither sentence had looked at the
/// file. An enable interrupted between the scrub and the rename could therefore
/// tell the user the vault was **not** hardware-bound when the next start would
/// recover a vault that is — §5.4 then has them move that vault to another
/// machine, where it will not open. The inverse is reachable too: a write that
/// landed and an `adopt_rewritten` that then failed reports a failure over a
/// vault whose binding did change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BindingOnDisk {
    /// The live vault's header carries a TPM binding.
    Bound,
    /// It parses and carries none.
    Unbound,
    /// It could not be read or will not parse, so the file itself cannot say.
    /// Carries the reason, for the sentence the user is shown.
    ///
    /// Reachable, and the state `T-08` is about: an interrupted enable leaves
    /// the live file scrubbed. By the time anything asks this question the
    /// recovery branch in [`write_vault_bytes`] has already been offered the
    /// state, so this means recovery could not put a vault in place either —
    /// which is a thing to say plainly, not to guess past.
    Unreadable(String),
}

impl BindingOnDisk {
    /// `true` or `false` when the file said so, `None` when it could not.
    ///
    /// For the one caller that has to decide what to put in `App::tpm_enabled`:
    /// a field that mirrors the file must not be set from a guess.
    #[must_use]
    pub fn bound(&self) -> Option<bool> {
        match self {
            Self::Bound => Some(true),
            Self::Unbound => Some(false),
            Self::Unreadable(_) => None,
        }
    }
}

/// [`BindingOnDisk`] for the live vault in `dir`.
///
/// **Header only, and no hardware.** The binding is a field in the header, so
/// this reads `tpm.is_some()` and never asks NCrypt to unseal anything: the
/// question is "is this file bound", not "can this machine open it". That is
/// what makes the answer available on the UI thread, in a container with no
/// TPM, and on the gate.
#[must_use]
pub fn binding_on_disk_in(dir: &Path) -> BindingOnDisk {
    let bytes = match read_vault_bytes_at(&dir.join(VAULT_FILE)) {
        Ok(bytes) => bytes,
        Err(e) => return BindingOnDisk::Unreadable(e),
    };
    match format::parse_header(&bytes) {
        Ok(header) if header.tpm.is_some() => BindingOnDisk::Bound,
        Ok(_) => BindingOnDisk::Unbound,
        Err(e) => BindingOnDisk::Unreadable(e.to_string()),
    }
}

/// [`binding_on_disk_in`], in the vault directory this process uses.
#[must_use]
pub fn binding_on_disk() -> BindingOnDisk {
    match vault_dir() {
        Ok(dir) => binding_on_disk_in(&dir),
        Err(e) => BindingOnDisk::Unreadable(e),
    }
}

/// Unseals the TPM supplement that keys a vault's failed-attempt trailer.
///
/// `None` when the vault is not hardware-bound, and — deliberately — also when
/// it is bound but the hardware refuses. The counter is the one thing that
/// fails *open*: a temporarily unavailable TPM must not stop a failed attempt
/// from being recorded, and `security::attempts` keys the trailer by vault UUID
/// alone when handed `None`. Vault decryption never degrades this way; it is
/// `decode_vault` that reports a TPM error instead of opening anything.
///
/// SECURITY: the supplement is half of the vault's encryption key, so it comes
/// back in a [`Zeroizing`] wrapper and is wiped when the caller drops it — on
/// error paths too. Unsealing needs the NCrypt key in the current user's store
/// and nothing else: not the master password, not the vault.
#[must_use]
pub fn counter_trailer_supplement(header: &format::VaultHeader) -> Option<Zeroizing<[u8; 32]>> {
    let t = header.tpm.as_ref()?;
    tpm::unseal_supplement(&t.key_name, &t.blob)
        .ok()
        .map(Zeroizing::new)
}

/// Whether `candidate` is the live vault file — the file at
/// `vault_dir()/vault.agamemlock` — under any name.
///
/// SECURITY: the Restore flow uses this to refuse the live vault as a "backup"
/// and to refuse ever writing a Restore counter trailer into it (F-02 in
/// `STRESS_REPORT_01.md`, removed in #222). A string comparison would be the
/// appearance of a
/// check rather than one: on Windows the same file is reachable through a
/// different case, an 8.3 short name, a junction, a trailing dot, a `\\?\`
/// prefix or a UNC path, and on any platform through a symlink, `..`
/// components or a **hard link**. So both paths are canonicalised, and when the
/// canonical paths differ the two files' identities — device and inode, or
/// volume serial and file index — are compared as well, which is what catches a
/// hard link: it canonicalises to its own name but is the same file.
///
/// `false` when there is no live vault (a fresh install, or after a wipe):
/// there is nothing to protect. `false` too when `candidate` cannot be
/// resolved: it cannot be read either, and the caller's read reports that.
#[must_use]
pub fn is_live_vault_file(candidate: &Path) -> bool {
    let Ok(dir) = vault_dir() else {
        return false;
    };
    is_same_file(&dir.join(VAULT_FILE), candidate)
}

/// Whether `a` and `b` name the same existing file. See [`is_live_vault_file`].
#[must_use]
pub fn is_same_file(a: &Path, b: &Path) -> bool {
    let (Ok(a), Ok(b)) = (std::fs::canonicalize(a), std::fs::canonicalize(b)) else {
        return false;
    };
    if a == b {
        return true;
    }
    match (file_identity(&a), file_identity(&b)) {
        (Some(x), Some(y)) => x == y,
        _ => false,
    }
}

/// A file's identity on its volume: `(device, inode)`.
#[cfg(unix)]
fn file_identity(path: &Path) -> Option<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    let meta = std::fs::metadata(path).ok()?;
    Some((meta.dev(), meta.ino()))
}

/// A file's identity on its volume: `(volume serial number, file index)`, from
/// `GetFileInformationByHandle` — what `std`'s own unstable `file_index` reads.
#[cfg(target_os = "windows")]
fn file_identity(path: &Path) -> Option<(u64, u64)> {
    use std::os::windows::io::AsRawHandle;
    use winapi::um::fileapi::{GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION};

    let file = std::fs::File::open(path).ok()?;
    // SAFETY: `file` owns a valid, open handle for the duration of the call,
    // and `info` is a plain-data out-parameter the call fully initialises when
    // it returns non-zero; it is read only in that case.
    #[allow(unsafe_code)]
    let info = unsafe {
        let mut info: BY_HANDLE_FILE_INFORMATION = std::mem::zeroed();
        if GetFileInformationByHandle(file.as_raw_handle().cast(), &raw mut info) == 0 {
            return None;
        }
        info
    };
    let index = (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow);
    Some((u64::from(info.dwVolumeSerialNumber), index))
}

#[cfg(not(any(unix, target_os = "windows")))]
fn file_identity(_path: &Path) -> Option<(u64, u64)> {
    None
}

/// Opens `vault.agamemlock` with a read-only handle that excludes FILE_SHARE_DELETE.
///
/// While the handle is open, Windows blocks deletion of the vault file. The
/// handle is closed in `App::lock()` and released around every write, because a
/// rename onto an existing file requires that no handle without
/// FILE_SHARE_DELETE is open on the destination — the barrier would otherwise
/// block the one writer it exists to protect.
///
/// # What this handle is, and what it is not
///
/// It is a **best-effort barrier against an accidental delete while the vault is
/// open**, and nothing more. It has never been a security boundary, and three
/// facts say so plainly:
///
/// * It is absent whenever AgamemLock is not running, which is almost all of
///   the time. Anything that wants to delete the vault can simply wait.
/// * It blocks deletion, not modification by a rename onto the path: anyone who
///   can write the vault directory can replace the file whether or not this
///   handle is open.
/// * It cannot protect the user's own data against the user's own tools. A
///   backup program, an antivirus quarantine or Explorer will report a
///   sharing violation, which is exactly the "not now" the barrier is for.
///
/// A *second AgamemLock* is made unlikely by the single-instance mutex in
/// `security::single_instance`, which since D-07 is one per user across every
/// session that user is signed into. That mutex is an interface courtesy and
/// not a data barrier, and it can be absent entirely — if Windows refuses to
/// create it the application starts without it, by decision — so nothing here
/// rests on it. What holds against a second writer either way is `save_vault`
/// refusing to write over a vault whose salt is not the session key's, recovery
/// copying before it renames so the live path is never empty, and `create_new`
/// claiming the name of every copy. None of those is affected by how long this
/// handle is released for.
///
/// This matters because the release windows are no longer uniformly short. The
/// three operations that re-derive the master key — change password, enable TPM,
/// disable TPM — and a restore now run whole on a worker thread, and the handle
/// is released for the duration of the job rather than for the duration of a
/// rename. Each release site states its own window; see
/// `ui::main_window::apply_password_change` for the reasoning in full.
///
/// Returns `None` if the vault file does not exist or the handle cannot be opened.
///
/// # Opened through the wide-character API (`BUG-01`)
///
/// This used to call `CreateFileA` with the path's UTF-8 bytes. The `A` entry
/// points read their argument in the system's ANSI code page, not in UTF-8, so
/// on any vault path with a non-ASCII character — a Windows account named in
/// Cyrillic is enough — the name `CreateFileA` looked for was a different one,
/// the open failed, and the vault was held with no lock and nothing to say so.
/// `std::fs::OpenOptions` calls `CreateFileW` with the path in UTF-16, and
/// `share_mode` keeps exactly the access the old call asked for: `GENERIC_READ`,
/// `FILE_SHARE_READ` alone, an existing file only.
#[cfg(target_os = "windows")]
pub fn acquire_vault_file_lock() -> Option<std::fs::File> {
    use std::os::windows::fs::OpenOptionsExt;
    use winapi::um::winnt::FILE_SHARE_READ;

    let vault_path = vault_dir().ok()?.join(VAULT_FILE);
    std::fs::OpenOptions::new()
        .read(true)
        // NO FILE_SHARE_DELETE — blocks deletion while the vault is open; no
        // FILE_SHARE_WRITE either. `open` without `create` is `OPEN_EXISTING`.
        .share_mode(FILE_SHARE_READ)
        .open(vault_path)
        .ok()
}

#[cfg(not(target_os = "windows"))]
pub fn acquire_vault_file_lock() -> Option<std::fs::File> {
    None
}

/// The session key for a vault that was just rewritten under a fresh salt,
/// derived again from the bytes' header.
///
/// Test-only since `OPT-01`: the three operations that rewrite the container
/// while a session stays open hand their key back in a [`Rewrite`], and calling
/// this after them was a second Argon2id run for a key already in hand. Tests
/// use it to model a file rewritten elsewhere, whose key is not in hand.
///
/// # Errors
/// Returns an error if `vault_bytes` will not parse or Argon2id fails.
#[cfg(test)]
pub fn adopt_rewritten(password: &[u8], vault_bytes: &[u8]) -> Result<kdf::SessionKey, String> {
    let h = format::parse_header(vault_bytes).map_err(|e| e.to_string())?;
    kdf::SessionKey::for_salt(password, h.real_salt, &h.kdf)
}

/// Test-only: the door the stress harness (`crate::stress`,
/// `security::wipe::stress`) opens vaults through.
///
/// `security::attempts::tests::only_the_authorized_files_call_the_vault_decryptor`
/// keeps the set of files that verify a password closed, so that a new dialog
/// cannot verify one without charging the throttle. The harness verifies
/// passwords constantly — that is what it tests — and adding five test files to
/// that set would make it a list extended for a test's convenience, which #172
/// already declined to do. So the calls come here, into a file that is already
/// in the set.
///
/// It cannot become the unthrottled path the scanner guards against: it is
/// `#[cfg(test)]`, so production code that called it would not compile.
/// Declared after every production item in this file and just before the test
/// module, so no production line moves. `allow(dead_code)`: `agamemlock-decrypt`
/// compiles this file too and has no stress harness to call it.
#[cfg(test)]
#[allow(dead_code)]
pub(crate) fn decode_for_stress(
    password: &[u8],
    bytes: &[u8],
) -> Result<UnlockResult, UnlockFailure> {
    decode_vault(password, bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notes::model::Note;

    const PASS: &[u8] = b"CorrectHorse1!Battery";
    const UUID: [u8; 16] = [0x42u8; 16];

    /// A fake TPM key name and blob. The unified format never calls the TPM to
    /// *encode*, only to unseal on decode, so a mock supplement is enough to
    /// exercise both bound paths on a machine that has no TPM.
    const TPM_KEY_NAME: &str = "12345678-1234-1234-1234-123456789abc";
    const TPM_BLOB: &[u8] = &[0xBBu8; 256];
    const SUPPLEMENT: [u8; 32] = [0xAAu8; 32];

    fn sample_payload() -> VaultPayload {
        let mut payload = VaultPayload::new(1_700_000_000);
        payload
            .add_note([1u8; 16], "Secret Key", "hunter2", 1_700_000_000)
            .unwrap();
        payload
            .add_note([2u8; 16], "Bank PIN", "1234", 1_700_000_001)
            .unwrap();
        payload
    }

    // ── The session key ──────────────────────────────────────────────────────

    /// A save under a carried key writes the salt that key was derived under,
    /// so the file stays self-consistent without a second Argon2id run.
    #[test]
    fn a_carried_key_writes_its_own_salt_and_still_opens() {
        let key = kdf::SessionKey::fresh(PASS).unwrap();
        let salt = *key.salt();

        let first = encode_vault(&key, &sample_payload(), &opts_plain()).unwrap();
        let second = encode_vault(&key, &sample_payload(), &opts_plain()).unwrap();

        for bytes in [&first, &second] {
            assert_eq!(
                format::parse_header(bytes).unwrap().real_salt,
                salt,
                "a save under a carried key must write that key's salt"
            );
            assert_eq!(expect_real(decode_vault(PASS, bytes)).notes.len(), 2);
        }
    }

    /// …and the ciphertext still differs between the two, because the *nonce*
    /// is what has to be fresh per encryption, not the salt.
    #[test]
    fn a_reused_salt_does_not_mean_a_reused_nonce() {
        let key = kdf::SessionKey::fresh(PASS).unwrap();
        let first = encode_vault(&key, &sample_payload(), &opts_plain()).unwrap();
        let second = encode_vault(&key, &sample_payload(), &opts_plain()).unwrap();

        let h1 = format::parse_header(&first).unwrap();
        let h2 = format::parse_header(&second).unwrap();
        assert_eq!(h1.real_salt, h2.real_salt, "the salt is carried");
        assert_ne!(
            h1.real_nonce, h2.real_nonce,
            "every encryption must still draw its own nonce"
        );
        assert_ne!(first, second, "identical bytes would mean a reused nonce");
    }

    /// Unlocking hands back a key that opens the vault it came from, so the
    /// session never has to re-derive to save.
    #[test]
    fn unlocking_returns_a_key_that_matches_the_vault_it_opened() {
        let bytes = encode_vault_with_password(PASS, &sample_payload(), &opts_plain()).unwrap();
        let on_disk = format::parse_header(&bytes).unwrap().real_salt;

        let UnlockResult::Real { key, .. } = decode_vault(PASS, &bytes).unwrap();
        assert_eq!(*key.salt(), on_disk, "the key came from this vault's salt");

        // Saving under it produces a vault the same password still opens.
        let resaved = encode_vault(&key, &sample_payload(), &opts_plain()).unwrap();
        assert_eq!(expect_real(decode_vault(PASS, &resaved)).notes.len(), 2);
    }

    // ── Two secrets: the backup recovery code ────────────────────────────────

    /// A wrong password and a wrong recovery code are **one** failure, and
    /// nothing a caller can see tells them apart.
    ///
    /// SECURITY — this is the requirement the whole feature rests on, and it is
    /// why the code is mixed into the Argon2id *master* key rather than into the
    /// encryption subkey the way the TPM supplement is. Mixed the TPM's way, the
    /// header HMAC would still be keyed by the password alone: it would verify,
    /// and the body's AEAD tag would then fail, giving `DamagedBody` — whose
    /// message is literally *"the password is correct"*. An attacker with a
    /// stolen backup could use that to confirm a password guess without knowing
    /// the code, and attack the two secrets separately.
    ///
    /// Four assertions, because "indistinguishable" has four parts and three of
    /// them are not the error value:
    ///
    /// * the **category** is `Auth` for every wrong combination;
    /// * the **message** is byte-identical;
    /// * the **charge** is identical — one attempt, in every case;
    /// * and the **control flow** is identical, which is asserted by reading the
    ///   decoder: both secrets enter one key and one HMAC verification decides
    ///   it, so there is no order in which they are checked and no branch that
    ///   depends on which is wrong. See
    ///   `the_decoder_checks_the_two_secrets_in_one_step`.
    #[test]
    fn a_wrong_password_and_a_wrong_recovery_code_are_indistinguishable() {
        const WRONG: &[u8] = b"WrongPass1!xyz";

        let code = RecoveryCode::generate().unwrap();
        let other = RecoveryCode::generate().unwrap();
        let key = kdf::SessionKey::fresh_with_recovery_code(PASS, &code, &UUID).unwrap();
        let bytes = encode_vault(&key, &sample_payload(), &opts_plain()).unwrap();
        let cases: [(&str, &[u8], &RecoveryCode); 3] = [
            ("wrong password, right code", WRONG, &code),
            ("right password, wrong code", PASS, &other),
            ("both wrong", WRONG, &other),
        ];

        let mut seen: Vec<(UnlockFailure, String, bool)> = Vec::new();
        for (label, password, supplied) in cases {
            let failure =
                decode_vault_real_with_recovery_code(password, supplied, &bytes).unwrap_err();
            assert_eq!(
                failure,
                UnlockFailure::Auth,
                "{label} was not a plain authentication failure"
            );
            seen.push((
                failure.clone(),
                failure.prompt_message(),
                failure.charges_attempt(),
            ));
        }

        // Every case produced the same category, the same sentence and the same
        // charge. A difference in any of the three would be the oracle.
        let first = seen[0].clone();
        for (index, case) in seen.iter().enumerate() {
            assert_eq!(
                *case, first,
                "case {index} is distinguishable from the first"
            );
        }
        assert_eq!(first.1, crate::vault::error::ERR_WRONG_PASSWORD);
        assert!(
            first.2,
            "a guess at a two-secret backup must still be charged"
        );

        // …and the right pair opens it, so the three refusals are about the
        // secrets rather than about a broken fixture.
        assert_eq!(
            decode_vault_real_with_recovery_code(PASS, &code, &bytes)
                .unwrap()
                .notes
                .len(),
            2
        );
    }

    /// Neither secret opens a two-secret container on its own.
    ///
    /// The password alone goes through the one-secret entry point and is refused
    /// before any key is derived — `RecoveryCodeRequired`, which charges nothing
    /// because no password was consulted to decide it. "The code alone" cannot
    /// even be written as a call: every entry point takes a password, so the
    /// nearest thing is a right code with a wrong password, which is the `Auth`
    /// above.
    #[test]
    fn a_two_secret_container_opens_under_neither_secret_alone() {
        let code = RecoveryCode::generate().unwrap();
        let key = kdf::SessionKey::fresh_with_recovery_code(PASS, &code, &UUID).unwrap();
        let bytes = encode_vault(&key, &sample_payload(), &opts_plain()).unwrap();

        let failure = expect_failure(decode_vault(PASS, &bytes));
        assert_eq!(failure, UnlockFailure::RecoveryCodeRequired);
        assert!(
            !failure.charges_attempt(),
            "being handed one secret for a two-secret file is not a guess"
        );
        assert_eq!(
            failure.charge_effect(),
            crate::vault::error::ChargeEffect::Restored
        );
        // The same through the payload-only wrapper, which is what the Restore
        // flow and the decryptor call.
        assert_eq!(
            decode_vault_real(PASS, &bytes).unwrap_err(),
            UnlockFailure::RecoveryCodeRequired
        );
    }

    /// A recovery code offered to a container that needs none is refused rather
    /// than quietly discarded.
    ///
    /// Silently ignoring a secret the caller believed was required is how one
    /// goes missing: a restore would succeed, and nobody would learn that the
    /// code never mattered. Decided from the header flag before any derivation,
    /// so it charges nothing.
    #[test]
    fn a_recovery_code_offered_to_a_one_secret_container_is_refused() {
        let bytes = encode_vault_with_password(PASS, &sample_payload(), &opts_plain()).unwrap();
        assert!(!format::parse_header(&bytes).unwrap().recovery_code_required);

        let code = RecoveryCode::generate().unwrap();
        let failure = decode_vault_real_with_recovery_code(PASS, &code, &bytes).unwrap_err();
        assert_eq!(failure, UnlockFailure::Malformed);
        assert!(!failure.charges_attempt());
        // …and the file still opens the way it was written.
        assert_eq!(expect_real(decode_vault(PASS, &bytes)).notes.len(), 2);
    }

    /// The decoder decides how many secrets a container takes **before** it
    /// derives anything, and then runs one derivation and one verification for
    /// both.
    ///
    /// Read off the source, because the property is about ordering and about
    /// what is *absent*: there must be no second HMAC check, no second
    /// derivation, and no branch downstream of the key that depends on which
    /// secret was wrong. A test on return values cannot see an ordering, and
    /// this is the ordering the indistinguishability rests on.
    #[test]
    fn the_decoder_checks_the_two_secrets_in_one_step() {
        let source = include_str!("storage.rs");
        let body = source
            .split_once("fn decode_vault_inner(")
            .expect("decode_vault_inner must exist")
            .1;
        let body = body.split_once("\n}").expect("the function must end").0;

        let at = |needle: &str| {
            body.find(needle)
                .unwrap_or_else(|| panic!("decode_vault_inner no longer contains {needle:?}"))
        };
        // The flag is read, and both refusals are reached, before either
        // constructor is named.
        assert!(
            at("h.recovery_code_required") < at("for_salt_with_recovery_code"),
            "the header flag must be read before a key is derived"
        );
        assert!(
            at("RecoveryCodeRequired") < at("open_with_session"),
            "the missing-code refusal must come before the vault is opened"
        );
        // Exactly one call to each constructor, and exactly one hand-off to the
        // one function that verifies the HMAC.
        for (needle, expected) in [
            ("for_salt_with_recovery_code(", 1),
            ("for_salt(password", 1),
            ("open_with_session(", 1),
        ] {
            assert_eq!(
                body.matches(needle).count(),
                expected,
                "decode_vault_inner should contain {needle:?} exactly {expected} time(s)"
            );
        }
        // And `open_with_session` — the one place the header HMAC is checked —
        // knows nothing about a recovery code at all, so it cannot branch on
        // one.
        let opener = source
            .split_once("fn open_with_session(")
            .expect("open_with_session must exist")
            .1;
        let opener = opener.split_once("\n}").expect("the function must end").0;
        assert_eq!(
            opener.matches("verify_header_hmac").count(),
            1,
            "there must be exactly one header HMAC verification"
        );
        for forbidden in ["recovery_code", "RecoveryCode"] {
            assert!(
                !opener.contains(forbidden),
                "open_with_session mentions {forbidden:?}; it must not be able to \
                 tell which secret was wrong"
            );
        }
    }

    /// A backup container declares that it needs a recovery code; a live vault
    /// does not.
    ///
    /// The header flag is what a restore years later reads to know what the file
    /// takes, so the two kinds of container have to differ in it — and the flag
    /// has to come from how the key was actually made rather than from a
    /// separate opinion about it.
    #[test]
    fn a_two_secret_container_declares_it_and_a_live_vault_does_not() {
        let code = RecoveryCode::generate().unwrap();

        let two_secret = encode_vault(
            &kdf::SessionKey::fresh_with_recovery_code(PASS, &code, &UUID).unwrap(),
            &sample_payload(),
            &opts_plain(),
        )
        .unwrap();
        let header = format::parse_header(&two_secret).unwrap();
        assert!(header.recovery_code_required);
        assert_eq!(two_secret[format::off::RECOVERY_CODE_REQUIRED], 0x01);

        // Every one-secret write path: a new vault, a save under a carried key,
        // and a password change.
        let live = encode_vault_with_password(PASS, &sample_payload(), &opts_plain()).unwrap();
        let session = kdf::SessionKey::fresh(PASS).unwrap();
        let saved = encode_vault(&session, &sample_payload(), &opts_plain()).unwrap();
        let changed = change_master_password(PASS, b"NewMasterPass1!x", &live)
            .unwrap()
            .bytes;
        for (label, bytes) in [("new vault", &live), ("save", &saved), ("change", &changed)] {
            assert!(
                !format::parse_header(bytes).unwrap().recovery_code_required,
                "{label} declared a recovery code"
            );
            assert_eq!(bytes[format::off::RECOVERY_CODE_REQUIRED], 0x00, "{label}");
        }
        assert!(!session.requires_recovery_code());
    }

    /// A container cannot require a recovery code **and** be hardware-bound.
    ///
    /// The two second secrets are mutually exclusive: a backup is never bound
    /// and a live vault never carries a code. Refused on the way out by
    /// `build_header` and on the way in by `parse_header`, so no file can reach
    /// a derivation claiming both.
    #[test]
    fn the_two_second_secrets_cannot_coexist_in_one_container() {
        let code = RecoveryCode::generate().unwrap();
        let key = kdf::SessionKey::fresh_with_recovery_code(PASS, &code, &UUID).unwrap();

        // The builder refuses it.
        let error = encode_vault(
            &key,
            &sample_payload(),
            &EncodeOptions {
                vault_uuid: UUID,
                vault_name: None,
                tpm: Tpm::Bound {
                    key_name: TPM_KEY_NAME,
                    blob: TPM_BLOB,
                    supplement: &SUPPLEMENT,
                },
            },
        )
        .unwrap_err();
        assert!(error.contains("hardware-bound"), "{error}");

        // …and the parser refuses one assembled by hand. The header is re-signed
        // under the right key, so what refuses it is the rule and not the HMAC.
        let mut bytes = encode_vault(&key, &sample_payload(), &opts_plain()).unwrap();
        bytes[format::off::TPM_KEY_NAME..format::off::TPM_BLOB_LEN]
            .copy_from_slice(TPM_KEY_NAME.as_bytes());
        bytes[format::off::TPM_BLOB_LEN..format::off::TPM_BLOB]
            .copy_from_slice(&64u16.to_le_bytes());
        assert_eq!(
            format::parse_header(&bytes).unwrap_err(),
            crate::vault::error::HeaderError::Malformed
        );
    }

    // The 44-byte attempt trailer's own pin — that the second secret does not
    // enter its key, and that a two-secret container with one appended still
    // opens — lives in `security::attempts`. It cannot live here: this file is
    // compiled into `agamemlock-decrypt`, whose hand-assembled `security` shim
    // carries only `memlock` and `tpm`, so a `security::attempts` path in this
    // module breaks that binary's build.

    // ── The cost is a property of the file ───────────────────────────────────

    /// A container written at in-range but **non-default** parameters round-trips:
    /// it is written, read back, and decrypted under the parameters it carries.
    ///
    /// This is the whole of what moving the cost into the header buys, stated
    /// end to end. A build that read the parameters and then derived under its
    /// own default would fail at `decode_vault` here, because the key that
    /// tagged this header is not the key such a build would produce.
    ///
    /// It also pins the direction that matters for the future: the file does not
    /// have to be at this build's cost to open, which is what makes raising the
    /// default a non-breaking change the next time it needs raising.
    #[test]
    fn a_container_at_non_default_parameters_round_trips() {
        let params = kdf::KdfParams {
            algorithm: kdf::KdfAlgorithm::Argon2id,
            m_cost: kdf::KdfParams::MIN_M_COST,
            t_cost: 2,
            p_cost: 1,
        };
        assert_ne!(params, kdf::KdfParams::DEFAULT, "the point is a difference");

        let key = kdf::SessionKey::for_salt(PASS, [0x5Cu8; 32], &params).unwrap();
        let bytes = encode_vault(&key, &sample_payload(), &opts_plain()).unwrap();

        // Written: the header declares what the key was actually derived under.
        let header = format::parse_header(&bytes).unwrap();
        assert_eq!(header.kdf, params);
        assert_ne!(header.kdf, kdf::KdfParams::DEFAULT);

        // Read back and decrypted under those parameters, by the ordinary
        // decoder with nothing told to it.
        let UnlockResult::Real { payload, key } = decode_vault(PASS, &bytes).unwrap();
        assert_eq!(payload.notes.len(), 2);
        assert_eq!(payload.notes[0].content, "hunter2");

        // The key handed back carries them too, so the next save does not
        // silently migrate the file to this build's default.
        assert_eq!(*key.kdf(), params);
        let resaved = encode_vault(&key, &sample_payload(), &opts_plain()).unwrap();
        assert_eq!(format::parse_header(&resaved).unwrap().kdf, params);
        assert_eq!(expect_real(decode_vault(PASS, &resaved)).notes.len(), 2);

        // …and a wrong password is still just wrong at this cost.
        assert_eq!(
            expect_failure(decode_vault(b"WrongPass1!xyz", &bytes)),
            UnlockFailure::Auth
        );
    }

    /// A container declaring an out-of-range cost is refused as **malformed**,
    /// and so charges the failed-attempt throttle nothing.
    ///
    /// SECURITY: the parameters have to be read before the header HMAC can be
    /// verified, so this is the refusal that stands between a hostile file's
    /// declared memory cost and an allocator. Two things are asserted, and the
    /// second is as important as the first: the category is `Malformed`, which
    /// `UnlockFailure::charges_attempt` answers `false` for, so a file like this
    /// cannot be used to walk a user's *working* vault into an eight-hour
    /// lockout. Reporting it as `Auth` would do exactly that — for a file no
    /// password will ever open.
    ///
    /// That no allocation is attempted is pinned separately, with the allocation
    /// probe, by `stress::vault_decode`.
    #[test]
    fn a_container_declaring_an_out_of_range_cost_is_malformed_and_charges_nothing() {
        let honest = encode_vault_with_password(PASS, &sample_payload(), &opts_plain()).unwrap();
        let cases: [(usize, u32); 8] = [
            (format::off::KDF_M_COST, 0),
            (format::off::KDF_M_COST, kdf::KdfParams::MIN_M_COST - 1),
            (format::off::KDF_M_COST, kdf::KdfParams::MAX_M_COST + 1),
            (format::off::KDF_M_COST, u32::MAX),
            (format::off::KDF_T_COST, 0),
            (format::off::KDF_T_COST, u32::MAX),
            (format::off::KDF_P_COST, 0),
            (format::off::KDF_P_COST, u32::MAX),
        ];
        for (at, value) in cases {
            let mut bytes = honest.clone();
            bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
            let failure = expect_failure(decode_vault(PASS, &bytes));
            assert_eq!(
                failure,
                UnlockFailure::Malformed,
                "offset {at} = {value} was not reported as a malformed container"
            );
            assert!(
                !failure.charges_attempt(),
                "offset {at} = {value} charged the user an attempt"
            );
            assert_eq!(
                failure.charge_effect(),
                crate::vault::error::ChargeEffect::Restored
            );
            // And never the message that sends someone back to the password box.
            let message = failure.prompt_message().to_lowercase();
            assert!(!message.contains("password"), "{message}");
        }
    }

    /// An unknown key-derivation algorithm identifier is refused as malformed,
    /// and charges nothing either.
    ///
    /// Not `Legacy`: the container *version* is one this build reads, so there is
    /// no older AgamemLock to send the user to. What the file names is a
    /// derivation this build cannot perform.
    #[test]
    fn an_unknown_key_derivation_algorithm_is_malformed_and_charges_nothing() {
        let honest = encode_vault_with_password(PASS, &sample_payload(), &opts_plain()).unwrap();
        for id in [0x00u8, 0x02, 0x55, 0xFF] {
            let mut bytes = honest.clone();
            bytes[format::off::KDF_ALGORITHM] = id;
            let failure = expect_failure(decode_vault(PASS, &bytes));
            assert_eq!(
                failure,
                UnlockFailure::Malformed,
                "algorithm {id:#04x} was not reported as a malformed container"
            );
            assert!(!failure.charges_attempt(), "algorithm {id:#04x} charged");
        }
        // The honest file still opens, so the cases above are about the field.
        assert_eq!(expect_real(decode_vault(PASS, &honest)).notes.len(), 2);
    }

    /// A file of the previous container version is refused as legacy, through
    /// the whole decoder rather than only in the parser.
    ///
    /// There is no migration to build and none to test: `0x09` was taken while
    /// nothing was in the field. What the user is owed is the truth about why
    /// the file will not open, and that it costs them no attempt.
    #[test]
    fn a_file_of_the_previous_container_version_is_refused_as_legacy() {
        let mut bytes = encode_vault_with_password(PASS, &sample_payload(), &opts_plain()).unwrap();
        bytes[format::off::VERSION] = format::LAST_LEGACY_FORMAT_VERSION;
        assert_eq!(format::LAST_LEGACY_FORMAT_VERSION, 0x08);

        let failure = expect_failure(decode_vault(PASS, &bytes));
        assert_eq!(failure, UnlockFailure::Legacy);
        assert!(!failure.charges_attempt());
        assert!(format::is_legacy_container(&bytes));
        assert!(!format::is_vault_container(&bytes));
        // The message says the file is old, and never that a password is wrong.
        let message = failure.prompt_message().to_lowercase();
        assert!(message.contains("older version"), "{message}");
        assert!(!message.contains("password"), "{message}");
    }

    /// Every vault this build writes declares the default profile.
    ///
    /// The other half of "the cost is a property of the file": reading any cost
    /// does not mean writing one. There is no user-facing choice of profile, so
    /// every path that creates or rewrites a vault from a password lands on
    /// `KdfParams::DEFAULT`.
    #[test]
    fn every_vault_this_build_writes_from_a_password_declares_the_default_profile() {
        const NEW: &[u8] = b"NewMasterPass1!x";

        let created = encode_vault_with_password(PASS, &sample_payload(), &opts_plain()).unwrap();
        assert_eq!(
            format::parse_header(&created).unwrap().kdf,
            kdf::KdfParams::DEFAULT
        );

        let changed = change_master_password(PASS, NEW, &created).unwrap().bytes;
        assert_eq!(
            format::parse_header(&changed).unwrap().kdf,
            kdf::KdfParams::DEFAULT
        );

        let session = kdf::SessionKey::fresh(PASS).unwrap();
        assert_eq!(*session.kdf(), kdf::KdfParams::DEFAULT);
    }

    /// `SessionKey::fresh` rotates the salt; `for_salt` does not.
    #[test]
    fn fresh_rotates_the_salt_and_for_salt_pins_it() {
        let a = kdf::SessionKey::fresh(PASS).unwrap();
        let b = kdf::SessionKey::fresh(PASS).unwrap();
        assert_ne!(a.salt(), b.salt(), "a fresh key must draw a fresh salt");

        let pinned = kdf::SessionKey::for_salt(PASS, *a.salt(), a.kdf()).unwrap();
        assert_eq!(pinned.salt(), a.salt());
    }

    /// SECURITY REGRESSION: the session key must follow a password change.
    ///
    /// `change_master_password` rewrites the vault under a fresh salt derived
    /// from the *new* password. A session still holding the key derived from
    /// the old one would re-encrypt the vault under the old password on the
    /// very next note save — silently undoing the change, and leaving the vault
    /// open to a password the user believes they have retired. This pins
    /// `adopt_rewritten` as the thing that prevents it.
    #[test]
    fn adopting_after_a_password_change_saves_under_the_new_password() {
        const OLD: &[u8] = b"OldPassword1!xyz";
        const NEW: &[u8] = b"NewPassword2@abc";

        let original = encode_vault_with_password(OLD, &sample_payload(), &opts_plain()).unwrap();
        let stale = kdf::SessionKey::for_salt(
            OLD,
            format::parse_header(&original).unwrap().real_salt,
            &format::parse_header(&original).unwrap().kdf,
        )
        .unwrap();

        let changed = change_master_password(OLD, NEW, &original).unwrap().bytes;
        let adopted = adopt_rewritten(NEW, &changed).unwrap();

        // A save under the adopted key stays on the new password…
        let after = encode_vault(&adopted, &sample_payload(), &opts_plain()).unwrap();
        assert!(
            decode_vault(NEW, &after).is_ok(),
            "the new password must open it"
        );
        assert!(
            decode_vault(OLD, &after).is_err(),
            "the old password must not open it"
        );

        // …whereas a save under the stale key is exactly the regression: it
        // hands the vault back to the old password.
        let regressed = encode_vault(&stale, &sample_payload(), &opts_plain()).unwrap();
        assert!(
            decode_vault(OLD, &regressed).is_ok(),
            "this is what adopt_rewritten exists to prevent"
        );
    }

    // ── The two feature combinations ─────────────────────────────────────────
    //
    // One container format carries both. There is one optional field left — the
    // TPM binding — so the matrix is on and off, and each has to round-trip
    // through the same `encode_vault` / `decode_vault` pair, because there is no
    // other pair.

    fn opts_plain() -> EncodeOptions<'static> {
        EncodeOptions::plain(UUID, Some("Vault"))
    }

    fn opts_tpm() -> EncodeOptions<'static> {
        EncodeOptions {
            vault_uuid: UUID,
            vault_name: Some("Vault"),
            tpm: Tpm::Bound {
                key_name: TPM_KEY_NAME,
                blob: TPM_BLOB,
                supplement: &SUPPLEMENT,
            },
        }
    }

    /// Decodes with the mock supplement, so a TPM-bound container opens without
    /// hardware. Non-bound containers ignore it.
    fn decode_mock(password: &[u8], bytes: &[u8]) -> Result<UnlockResult, UnlockFailure> {
        decode_vault_inner(password, bytes, Some(&SUPPLEMENT), None)
    }

    /// A fresh, empty directory for a test that needs a vault folder.
    ///
    /// Named after the test rather than shared, because several of these write
    /// a `vault.agamemlock` and `cargo test` runs them in parallel.
    fn tmp_dir(label: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("agamemlock_storage_test_{label}"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// The failure out of a decode that must not have succeeded.
    ///
    /// Written by hand rather than through `unwrap_err`, which would need
    /// `Debug` on [`UnlockResult`] — and that type carries the decrypted
    /// payload and the session key, so making it printable would put vault
    /// contents and key material one `dbg!` away from a log.
    #[track_caller]
    fn expect_failure(result: Result<UnlockResult, UnlockFailure>) -> UnlockFailure {
        match result {
            Ok(_) => panic!("the decode was expected to fail and did not"),
            Err(e) => e,
        }
    }

    fn expect_real(result: Result<UnlockResult, UnlockFailure>) -> VaultPayload {
        match result.expect("decode failed") {
            UnlockResult::Real { payload, .. } => payload,
        }
    }

    /// A vault that could not be opened again is never written.
    #[test]
    fn a_payload_that_would_not_open_is_not_encoded() {
        let key = kdf::SessionKey::fresh(PASS).unwrap();
        let mut too_long = sample_payload();
        too_long.notes[0].content = "x".repeat(crate::notes::model::MAX_CONTENT_LEN + 1);
        let mut untitled = sample_payload();
        untitled.notes[1].title.clear();
        for payload in [too_long, untitled] {
            let refused = encode_vault(&key, &payload, &opts_plain()).unwrap_err();
            assert!(!refused.is_empty());
        }
    }

    /// A TPM-bound vault as this format has it opens: the header's two TPM
    /// fields, the label the supplement is mixed in under, the salt it is mixed
    /// with. `vault-4.0.0.bin` holds none of them, and without this file a
    /// change to any would pass every test and lock out every bound vault. The
    /// file and why it is never regenerated: `stress::old_files`.
    #[test]
    fn a_bound_vault_written_by_4_0_1_opens() {
        let file = include_bytes!("../stress/testdata/vault-tpm-4.0.1.bin");
        let h = format::parse_header(file).unwrap();
        let tpm = h.tpm.as_ref().expect("bound");
        assert_eq!(tpm.key_name, "0a1b2c3d-4e5f-4a6b-8c7d-9e0f1a2b3c4d");
        assert_eq!(tpm.blob, [0xB1; 256]);
        let opened = decode_vault_inner(b"Golden-Bound-4.0.1!", file, Some(&[0x5A; 32]), None);
        let payload = expect_real(opened);
        assert_eq!(payload.notes[0].title, "Прив\u{2019}язана");
        assert_eq!(payload.notes[0].content, "Лише на цьому комп\u{2019}ютері.");
        let another_chip =
            decode_vault_inner(b"Golden-Bound-4.0.1!", file, Some(&[0x5B; 32]), None);
        assert_eq!(expect_failure(another_chip), UnlockFailure::DamagedBody);
    }

    /// Every container, whatever is turned on inside it, is the same version
    /// and the same header length.
    fn assert_one_format(bytes: &[u8]) {
        assert_eq!(&bytes[0..8], format::MAGIC);
        assert_eq!(
            bytes[8],
            format::FORMAT_VERSION,
            "a container was written with a version byte other than the one format's"
        );
        assert!(bytes.len() > format::HEADER_LEN);
    }

    #[test]
    fn a_vault_with_no_optional_features_round_trips() {
        let bytes = encode_vault_with_password(PASS, &sample_payload(), &opts_plain()).unwrap();
        assert_one_format(&bytes);

        let h = format::parse_header(&bytes).unwrap();
        assert!(h.tpm.is_none(), "an unset TPM field came back set");
        assert_eq!(h.vault_uuid, UUID);
        assert_eq!(h.vault_name.as_deref(), Some("Vault"));

        let payload = expect_real(decode_vault(PASS, &bytes));
        assert_eq!(payload.notes.len(), 2);
        assert_eq!(payload.notes[0].title, "Secret Key");
        assert_eq!(payload.notes[1].content, "1234");
    }

    #[test]
    fn a_vault_with_tpm_only_round_trips() {
        let bytes = encode_vault_with_password(PASS, &sample_payload(), &opts_tpm()).unwrap();
        assert_one_format(&bytes);

        let h = format::parse_header(&bytes).unwrap();
        let tpm = h.tpm.expect("the TPM fields came back empty");
        assert_eq!(tpm.key_name, TPM_KEY_NAME);
        assert_eq!(tpm.blob, TPM_BLOB);

        let payload = expect_real(decode_mock(PASS, &bytes));
        assert_eq!(payload.notes.len(), 2);

        // Without the supplement the same password gets nowhere: the binding is
        // load-bearing, not decorative.
        assert!(
            decode_vault_inner(PASS, &bytes, Some(&[0x00u8; 32]), None).is_err(),
            "a TPM-bound vault opened with the wrong supplement"
        );
    }

    #[test]
    fn every_combination_writes_the_same_version_and_header_length() {
        let payload = sample_payload();
        for opts in [opts_plain(), opts_tpm()] {
            let bytes = encode_vault_with_password(PASS, &payload, &opts).unwrap();
            assert_eq!(bytes[8], format::FORMAT_VERSION);
            // The header is fixed-length: the optional fields are always there,
            // populated or zeroed.
            assert!(bytes.len() >= format::HEADER_LEN);
            assert!(format::parse_header(&bytes).is_ok());
        }
    }

    /// Every vault carries one block. The duress format's two equal halves —
    /// and the `body_half_len` rounding that produced them — went with `0x06`,
    /// and `0x07`'s destroy verifier never added a block in the first place.
    #[test]
    fn every_vault_carries_exactly_one_block() {
        for opts in [EncodeOptions::plain(UUID, Some("Vault")), opts_tpm()] {
            let bytes = encode_vault_with_password(PASS, &sample_payload(), &opts).unwrap();
            let h = format::parse_header(&bytes).unwrap();
            assert_eq!(h.body_len(), h.real_ct_len);
            assert_eq!(bytes.len(), format::HEADER_LEN + h.real_ct_len);
        }
    }

    /// `T-05` — the unsealed TPM supplement never outlives the HKDF mixing it
    /// was unsealed for, on any path.
    ///
    /// The owner's decision for `T-05` was to shorten the supplement's
    /// lifetime in line with `M-02` option B, not to page-lock it: unseal, mix
    /// into HKDF, wipe. That is a statement about the **order of statements**
    /// in four functions — and about the absence of a supplement in a fifth —
    /// which no value this test can hold will show, so the order is read off
    /// the source, the way `the_probe_guards_the_only_derivation` reads
    /// `derive_key`'s.
    ///
    /// Why a test rather than a comment. A supplement left alive longer breaks
    /// nothing: every vault still opens, every save still lands, and the only
    /// difference is how long half of a hardware-bound vault's encryption key
    /// sits in pageable heap. It is also the kind of thing an ordinary edit
    /// does by accident — one statement added after an encode, as had already
    /// happened on the save path, where the supplement stayed live across the
    /// temp file, the `fsync`, the rename and the second `fsync`.
    ///
    /// None of this needs a TPM, which is the point: every TPM test in this
    /// repository is `#[ignore]`d and none has ever run in CI (§15), so a
    /// property checked by reading the source is the only one that is actually
    /// checked.
    #[test]
    fn the_tpm_supplement_never_outlives_the_hkdf_mixing() {
        /// The body of the top-level `fn name`, up to its closing brace.
        fn body_of<'a>(source: &'a str, signature: &str) -> &'a str {
            source
                .split_once(signature)
                .unwrap_or_else(|| panic!("{signature} is no longer in this file"))
                .1
                .split_once("\n}")
                .unwrap_or_else(|| panic!("{signature} has no closing brace"))
                .0
        }

        let source = include_str!("storage.rs");

        // Each row: the function, then the needles that must appear in this
        // order. The wipe is never last in a row where something follows it —
        // that is the whole assertion.
        let order: [(&str, &[&str]); 4] = [
            // The decode path: unseal, mix, wipe, and only then touch the body.
            (
                "fn open_with_session(",
                &[
                    "unseal_supplement(",
                    "derive_tpm_enc_key(",
                    "supplement.zeroize()",
                    "cipher::decrypt(",
                ],
            ),
            // Enable: a fresh supplement, sealed, mixed in by the encode, then
            // wiped before the result is even looked at.
            (
                "pub fn enable_tpm_on_vault(",
                &[
                    "crate::crypto::random::fill_random(&mut supplement)",
                    "encode_vault_fresh(",
                    "supplement.zeroize()",
                    "match result",
                ],
            ),
            // Save: wiped before the write, not after it.
            (
                "pub fn save_vault(",
                &["encode_vault(", "drop(carried)", "write_vault_bytes("],
            ),
            // Password change: wiped as soon as the encode is done.
            (
                "pub fn change_master_password(",
                &["encode_vault_fresh(", "drop(carried)"],
            ),
        ];

        // Searched forward from the previous match, not by first occurrence:
        // `enable_tpm_on_vault` wipes the supplement on the seal-failure path
        // too, which is *before* the encode and entirely correct, so a scan
        // that took the first `supplement.zeroize()` would read that early
        // wipe as the late one and fail on sound code.
        for (signature, needles) in order {
            let body = body_of(source, signature);
            let mut cursor = 0;
            let mut previous_needle = "the start of the function";
            for needle in needles {
                let at = body[cursor..].find(needle).unwrap_or_else(|| {
                    panic!(
                        "T-05: {signature} has no {needle:?} after \
                         {previous_needle:?}. The supplement's lifetime is read \
                         off this order, so a change here is a change to the \
                         property rather than to the test."
                    )
                });
                cursor += at + needle.len();
                previous_needle = needle;
            }
        }

        // Disable has no supplement to hold: it rewrites the container unbound.
        let disable = body_of(source, "pub fn disable_tpm_on_vault(");
        assert!(
            disable.contains("tpm: Tpm::None"),
            "T-05: disable_tpm_on_vault no longer writes an unbound container"
        );
        assert!(
            !disable.contains("supplement"),
            "T-05: disable_tpm_on_vault now handles a supplement. It did not \
             have one to wipe, which is why it is the one path with nothing to \
             check; if it has one now it needs a row above."
        );

        // And the one holder that is not a local — the struct a save lifts the
        // binding into — wipes itself on drop, which is what `drop(carried)`
        // above relies on.
        let carried = body_of(source, "impl Drop for CarriedProtections {");
        assert!(
            carried.contains("supplement.zeroize()"),
            "T-05: CarriedProtections::drop no longer zeroizes the supplement, \
             so dropping it early buys nothing"
        );
    }

    /// A save refuses a TPM-bound vault it cannot unseal, and refuses it as a
    /// **binding failure** rather than as some error.
    ///
    /// The property is the one §5.4 tells the user to rely on: a vault bound to
    /// another machine's chip does not open on this one. `CarriedProtections`
    /// is where that property is load-bearing for *writing* — every ordinary
    /// save reads the binding back off the file — and the alternative to this
    /// refusal is a save that reads a bound vault as unbound and then writes
    /// the binding away, which is the one failure here that costs the user the
    /// vault rather than the save.
    ///
    /// # `P-09` — this asserted nothing on the platform the product ships to
    ///
    /// The only unconditional assertion was under
    /// `#[cfg(not(target_os = "windows"))]`, and the `if let Ok(..)` beside it
    /// is not taken on the ordinary Windows outcome, which is a refusal. So on
    /// **Windows** — the one platform this product ships to — a failed unseal
    /// executed no assertion at all, and the test's name promised a check it
    /// was not making. Both branches of the result now assert, on both
    /// platforms.
    ///
    /// # The error branch is strict, which is the owner's decision (option A)
    ///
    /// Not `is_err()`, and not `Hardware(_)`: the variant. `read_from` can fail
    /// three ways — `Malformed` or `Legacy` from `parse_header`, and
    /// `Hardware(..)` from the unseal — and only the third is this property. A
    /// `Malformed` here would mean the encoder wrote a header its own parser
    /// refuses, which is a different defect entirely and must not read as this
    /// test passing.
    ///
    /// Within `Hardware`, the admissible variants are **exactly what
    /// `tpm::unseal_supplement` can return on the platform the test is running
    /// on**, which is what makes this an assertion rather than a shrug:
    ///
    /// * **Windows** — `KeyNotFound` on a machine with a working TPM:
    ///   [`TPM_KEY_NAME`] is a fixed fake UUID nothing ever sealed anything
    ///   under. `Unavailable` on a machine with no TPM, or one that cannot be
    ///   used just now, since `BUG-32`; `is_tpm_available` says which of the two
    ///   this runner is. `NotThisMachine` is **not** admitted: it needs a key of
    ///   that name to exist, and it was what a machine with no TPM used to be
    ///   told.
    /// * **Not Windows** — `Unavailable`, and only that: there is no platform
    ///   provider at all and the stub returns `TpmError::NotAvailable`.
    ///
    /// What is still **not** observed anywhere is a real unseal: that needs
    /// hardware, and §15 says so. What is observed is the refusal, which is the
    /// half that decides whether a save destroys a binding.
    ///
    /// The `Ok` branch keeps its assertion, for a machine that *can* unseal
    /// this blob: it must then carry the binding forward as `Tpm::Bound`, never
    /// silently as `Tpm::None`.
    ///
    /// [`a_vault_bound_to_absent_hardware_reports_hardware_not_auth`] is the
    /// neighbouring pin, and the division of labour is deliberate: that one
    /// drives `decode_vault` and holds the *category* against the throttle and
    /// the message a user is shown; this one drives the save path and holds the
    /// *variant*.
    #[test]
    fn carried_protections_refuse_a_tpm_vault_they_cannot_unseal() {
        let bytes = encode_vault_with_password(PASS, &sample_payload(), &opts_tpm()).unwrap();
        let result = CarriedProtections::read_from(&bytes);
        #[cfg(not(target_os = "windows"))]
        assert!(
            result.is_err(),
            "a TPM binding was read as absent on a machine with no TPM"
        );

        match result {
            // Something unsealed the blob. The binding must then be carried
            // forward: a save that read it as absent would write it away.
            Ok(carried) => assert!(
                matches!(carried.tpm(), Tpm::Bound { .. }),
                "a TPM-bound vault was read as carrying no binding, so the next \
                 save would write an unbound container over it"
            ),
            // The ordinary outcome, and the one this test is named for.
            Err(failure) => {
                #[cfg(target_os = "windows")]
                assert!(
                    match &failure {
                        UnlockFailure::Hardware(HardwareFailure::KeyNotFound) =>
                            crate::security::tpm::is_tpm_available(),
                        UnlockFailure::Hardware(HardwareFailure::Unavailable(_)) => true,
                        _ => false,
                    },
                    "`P-09`: a TPM-bound vault this machine cannot unseal must \
                     be refused as a binding failure \u{2014} `KeyNotFound` where \
                     there is a TPM to ask, `Unavailable` where there is not \
                     \u{2014} and this was {failure:?}. Any other class means the \
                     refusal came from somewhere other than the binding, and the \
                     property \u{00a7}5.4 tells the user to rely on is not the \
                     one being observed here."
                );
                #[cfg(not(target_os = "windows"))]
                assert!(
                    matches!(
                        failure,
                        UnlockFailure::Hardware(HardwareFailure::Unavailable(_))
                    ),
                    "`P-09`: off Windows there is no platform provider, so the \
                     refusal must be `Hardware(Unavailable)` from the \
                     `tpm::unseal_supplement` stub, and this was {failure:?}"
                );
            }
        }
    }

    // ── Rejection and tamper resistance ──────────────────────────────────────

    #[test]
    fn wrong_password_rejected() {
        let bytes = encode_vault_with_password(PASS, &sample_payload(), &opts_plain()).unwrap();
        assert!(decode_vault(b"WrongPassword99!", &bytes).is_err());
    }

    #[test]
    fn empty_password_cannot_decrypt_vault() {
        let bytes = encode_vault_with_password(PASS, &sample_payload(), &opts_plain()).unwrap();
        assert!(decode_vault(b"", &bytes).is_err());
    }

    #[test]
    fn tampering_with_the_header_is_rejected() {
        let base = encode_vault_with_password(PASS, &sample_payload(), &opts_plain()).unwrap();
        // One flipped byte in each header region the HMAC covers.
        for offset in [9, 25, 46, 110, 158, 194, 300, 708] {
            let mut bytes = base.clone();
            bytes[offset] ^= 0x01;
            assert!(
                decode_vault(PASS, &bytes).is_err(),
                "a flipped byte at offset {offset} was accepted"
            );
        }
    }

    /// **The header MAC proves the password.** The whole of G-08's fix rests on
    /// this, so it is stated as a test rather than as a comment.
    ///
    /// What the check is: `verify_header_hmac` over the first `HEADER_LEN` bytes,
    /// keyed by the MAC subkey of `SessionKey::for_salt(password, header.salt)` —
    /// Argon2id over the password and that salt, then one HMAC-SHA256 to split
    /// the subkeys. Nothing else is an input: not the body, not the TPM, not any
    /// secret the file carries. So:
    ///
    /// * The key the real header verifies under is exactly the key derived from
    ///   the real password and the salt the header carries — asserted by deriving
    ///   it here, independently of the decoder, and verifying with it.
    /// * No other password produces a key that verifies it, and no edit to the
    ///   header survives (`tampering_with_the_header_is_rejected` and
    ///   `integrity::a_flipped_bit_anywhere_in_the_header_breaks_the_hmac` cover
    ///   every region byte by byte).
    /// * Forging one needs the key, which needs the password. The salt is
    ///   plaintext and an attacker may choose it, but choosing it only lets them
    ///   tag a header under a password *they* know — which tells them nothing
    ///   they did not have, and cannot make a header verify under a password they
    ///   do not.
    ///
    /// Therefore a header that verifies under the typed password was written by
    /// someone holding that password, and everything after it in
    /// `open_with_session` — the TPM unseal, the body's AEAD tag, and so
    /// `Hardware` and `DamagedBody` — happens with the password already proved.
    #[test]
    fn the_header_mac_verifies_only_under_the_password() {
        let bytes = encode_vault_with_password(PASS, &sample_payload(), &opts_plain()).unwrap();
        let header = format::parse_header(&bytes).unwrap();

        // Derived here from the password and the header's own salt, by the same
        // two steps the decoder takes and nothing more.
        let session = kdf::SessionKey::for_salt(PASS, header.real_salt, &header.kdf).unwrap();
        let (_, mac_key) = session.subkeys().unwrap();
        assert!(
            integrity::verify_header_hmac(&bytes[..format::HEADER_LEN], &mac_key[..]).is_ok(),
            "the header does not verify under the key derived from the password and its salt"
        );

        // …and under nothing else. Another password, the same salt.
        let wrong =
            kdf::SessionKey::for_salt(b"WrongPass1!xyz", header.real_salt, &header.kdf).unwrap();
        let (_, wrong_mac) = wrong.subkeys().unwrap();
        assert!(
            integrity::verify_header_hmac(&bytes[..format::HEADER_LEN], &wrong_mac[..]).is_err(),
            "a wrong password produced a key that verifies this header"
        );
        // The right password, another salt: the salt is part of the derivation,
        // so a key for a different salt is a different key.
        let other_salt =
            kdf::SessionKey::for_salt(PASS, [0x7Eu8; 32], &kdf::KdfParams::DEFAULT).unwrap();
        let (_, other_mac) = other_salt.subkeys().unwrap();
        assert!(
            integrity::verify_header_hmac(&bytes[..format::HEADER_LEN], &other_mac[..]).is_err(),
            "the salt is not an input to the header MAC"
        );
        // The MAC subkey is not the encryption subkey, so the body's key cannot
        // stand in for the header's.
        let (enc_subkey, mac_subkey) = session.subkeys().unwrap();
        assert_ne!(enc_subkey[..], mac_subkey[..]);
        assert!(
            integrity::verify_header_hmac(&bytes[..format::HEADER_LEN], &enc_subkey[..]).is_err()
        );

        // And the fact the fix rests on, through the decoder: with the body
        // destroyed and the header untouched, the answer is `DamagedBody` — the
        // password proved — while a wrong password over the same bytes is `Auth`.
        let mut torn = bytes.clone();
        torn[format::HEADER_LEN..].fill(0);
        assert_eq!(
            expect_failure(decode_vault(PASS, &torn)),
            UnlockFailure::DamagedBody
        );
        assert_eq!(
            expect_failure(decode_vault(b"WrongPass1!xyz", &torn)),
            UnlockFailure::Auth
        );
    }

    #[test]
    fn tampering_with_the_header_hmac_is_rejected() {
        let mut bytes = encode_vault_with_password(PASS, &sample_payload(), &opts_plain()).unwrap();
        let last = format::HEADER_LEN - 1;
        bytes[last] ^= 0xFF;
        assert!(decode_vault(PASS, &bytes).is_err());
    }

    #[test]
    fn tampering_with_the_ciphertext_is_rejected() {
        let mut bytes = encode_vault_with_password(PASS, &sample_payload(), &opts_plain()).unwrap();
        let pos = format::HEADER_LEN + 5;
        bytes[pos] ^= 0x01;
        assert!(decode_vault(PASS, &bytes).is_err());
    }

    #[test]
    fn tampering_with_the_poly1305_tag_is_rejected() {
        let mut bytes = encode_vault_with_password(PASS, &sample_payload(), &opts_plain()).unwrap();
        let last = bytes.len() - 1;
        bytes[last] ^= 0x01;
        assert!(decode_vault(PASS, &bytes).is_err());
    }

    #[test]
    fn tampering_with_the_tpm_blob_is_rejected() {
        let mut bytes = encode_vault_with_password(PASS, &sample_payload(), &opts_tpm()).unwrap();
        bytes[200] ^= 0x01;
        assert!(decode_mock(PASS, &bytes).is_err());
    }

    #[test]
    fn truncated_and_malformed_inputs_are_rejected() {
        let good = encode_vault_with_password(PASS, &sample_payload(), &opts_plain()).unwrap();
        let cases: Vec<Vec<u8>> = vec![
            Vec::new(),
            vec![0u8; 10],
            vec![0u8; format::HEADER_LEN],
            good[..format::HEADER_LEN].to_vec(),
            good[..format::HEADER_LEN / 2].to_vec(),
            good[..good.len() - 1].to_vec(),
            (0u8..=255).cycle().take(2000).collect(),
        ];
        for (i, bytes) in cases.iter().enumerate() {
            assert!(
                decode_vault(PASS, bytes).is_err(),
                "malformed input {i} was accepted"
            );
        }
    }

    #[test]
    fn a_wrong_magic_or_version_is_rejected() {
        let mut wrong_magic =
            encode_vault_with_password(PASS, &sample_payload(), &opts_plain()).unwrap();
        wrong_magic[0] = b'X';
        assert!(decode_vault(PASS, &wrong_magic).is_err());
        assert!(!format::is_vault_container(&wrong_magic));

        let mut wrong_version =
            encode_vault_with_password(PASS, &sample_payload(), &opts_plain()).unwrap();
        wrong_version[8] = 0x02; // one of the versions that used to exist
        assert!(decode_vault(PASS, &wrong_version).is_err());
        assert!(!format::is_vault_container(&wrong_version));
    }

    /// Every container that used to be a supported version is now just a file
    /// this build does not read. There is no fallback path to find.
    #[test]
    fn containers_from_the_removed_versions_are_not_accepted() {
        let mut bytes = encode_vault_with_password(PASS, &sample_payload(), &opts_plain()).unwrap();
        for legacy_version in [0x01u8, 0x02, 0x03, 0x04, 0x05] {
            bytes[8] = legacy_version;
            assert!(
                format::parse_header(&bytes).is_err(),
                "version {legacy_version:#04x} still parses"
            );
            assert!(decode_vault(PASS, &bytes).is_err());
        }
    }

    #[test]
    fn decode_rejects_bytes_larger_than_the_file_ceiling() {
        let oversized =
            vec![0u8; usize::try_from(format::MAX_VAULT_FILE_BYTES + 1).expect("64-bit test host")];
        // Malformed, not Auth — and that distinction is not cosmetic. Only an
        // authentication failure charges the failed-attempt throttle, so
        // reporting a size check as one cost the user an attempt for a file
        // whose length alone disqualifies it, with no password involved.
        assert_eq!(
            expect_failure(decode_vault(PASS, &oversized)),
            UnlockFailure::Malformed
        );
        assert!(!UnlockFailure::Malformed.charges_attempt());
    }

    /// Every way a container can be refused lands in the right category, and
    /// only the password case costs the user an attempt.
    ///
    /// The categories replaced one `String` that every caller re-derived
    /// meaning from by substring search, so the mapping is what has to be
    /// pinned — not the sentences it produces.
    #[test]
    fn each_refusal_lands_in_its_own_category() {
        let payload = sample_payload();
        let bytes =
            encode_vault_with_password(PASS, &payload, &EncodeOptions::plain(UUID, Some("V")))
                .unwrap();

        // A wrong password: the one chargeable outcome.
        let wrong = expect_failure(decode_vault(b"WrongPass1!xyz", &bytes));
        assert_eq!(wrong, UnlockFailure::Auth);
        assert!(wrong.charges_attempt());

        // A tampered body under the **right** password: the header HMAC verified,
        // so the password is proved and what is left to report is the body —
        // `DamagedBody`, which costs no attempt. This used to be `Auth` on the
        // argument that saying more would say which byte moved. It says nothing
        // of the kind: it says "the tag did not verify", to a reader who has just
        // proved they hold the password, and charging them for it is what G-08
        // was (`STRESS_REPORT_02.md`, removed in #222).
        let mut tampered = bytes.clone();
        let last = tampered.len() - 1;
        tampered[last] ^= 0x01;
        let damaged = expect_failure(decode_vault(PASS, &tampered));
        assert_eq!(damaged, UnlockFailure::DamagedBody);
        assert!(!damaged.charges_attempt());
        // The same file under a **wrong** password is `Auth`, exactly as an
        // undamaged one is: the header is checked first and the body is never
        // looked at, so damaging a body tells a guesser nothing.
        let guess = expect_failure(decode_vault(b"WrongPass1!xyz", &tampered));
        assert_eq!(guess, UnlockFailure::Auth);
        assert!(guess.charges_attempt());

        // A tampered *header* stays `Auth` and stays charged. The distinction is
        // the header verifying, not damage in general.
        let mut header_tampered = bytes.clone();
        header_tampered[format::HEADER_LEN - 1] ^= 0x01;
        assert_eq!(
            expect_failure(decode_vault(PASS, &header_tampered)),
            UnlockFailure::Auth
        );

        // Not a container at all.
        assert_eq!(
            expect_failure(decode_vault(PASS, b"not a vault")),
            UnlockFailure::Malformed
        );

        // A container from a dropped format version.
        let mut old = bytes.clone();
        old[format::off::VERSION] = format::LAST_LEGACY_FORMAT_VERSION;
        assert_eq!(
            expect_failure(decode_vault(PASS, &old)),
            UnlockFailure::Legacy
        );

        // Truncated below the header.
        assert_eq!(
            expect_failure(decode_vault(PASS, &bytes[..format::HEADER_LEN - 1])),
            UnlockFailure::Malformed
        );

        // Nothing but the wrong password charges.
        for failure in [
            expect_failure(decode_vault(PASS, b"not a vault")),
            expect_failure(decode_vault(PASS, &old)),
            expect_failure(decode_vault(PASS, &bytes[..format::HEADER_LEN - 1])),
        ] {
            assert!(
                !failure.charges_attempt(),
                "{failure:?} must not cost the user an attempt"
            );
        }
    }

    /// A hardware-bound vault this machine cannot unseal reports the hardware
    /// category — never an authentication failure — and so costs nothing.
    ///
    /// This is the case the Restore and Import dialogs used to render as "Wrong
    /// password." while charging the throttle for it, which walked a user
    /// restoring a bound backup on a new machine to an eight-hour lockout for
    /// seven correct passwords.
    ///
    /// Driven through `decode_vault` rather than the mock injector, so the real
    /// unseal is attempted: off Windows there is no platform provider at all,
    /// and on a Windows machine with no such key in the store the lookup fails.
    /// Either way the answer must be `Hardware`.
    #[test]
    fn a_vault_bound_to_absent_hardware_reports_hardware_not_auth() {
        let payload = sample_payload();
        let bytes = encode_vault_with_password(
            PASS,
            &payload,
            &EncodeOptions {
                vault_uuid: UUID,
                vault_name: Some("Bound"),
                tpm: Tpm::Bound {
                    key_name: TPM_KEY_NAME,
                    blob: TPM_BLOB,
                    supplement: &SUPPLEMENT,
                },
            },
        )
        .unwrap();

        // The correct password, and hardware that cannot produce the supplement.
        let failure = expect_failure(decode_vault(PASS, &bytes));
        assert!(
            matches!(failure, UnlockFailure::Hardware(_)),
            "expected a hardware refusal, got {failure:?}"
        );
        assert!(
            !failure.charges_attempt(),
            "a correct password refused by hardware must not cost an attempt"
        );
        assert!(
            failure.prompt_message().contains("TPM")
                || failure.prompt_message().contains("hardware-bound")
        );

        // A *wrong* password on the same file never reaches the hardware: the
        // header HMAC fails first, so it is an ordinary chargeable guess.
        let wrong = expect_failure(decode_vault(b"WrongPass1!xyz", &bytes));
        assert_eq!(wrong, UnlockFailure::Auth);
        assert!(wrong.charges_attempt());
    }

    #[test]
    fn decode_rejects_a_payload_that_breaks_the_model_limits() {
        // A payload built past the model's limits must not survive a round trip:
        // the container authenticates, then `validate_payload` refuses it.
        let mut payload = VaultPayload::new(0);
        for i in 0..=crate::notes::model::MAX_NOTES {
            let mut id = [0u8; 16];
            id[..8].copy_from_slice(&i.to_le_bytes());
            payload.notes.push(
                Note::new(id, &format!("N{i}"), "x", 0).expect("the note itself is well formed"),
            );
        }
        // `encode_vault` would not write it, so it is encoded past that check.
        let key = kdf::SessionKey::fresh(PASS).unwrap();
        assert!(encode_vault(&key, &payload, &opts_plain()).is_err());
        let bytes = encode_checked_payload(&key, &payload, &opts_plain()).unwrap();
        assert_eq!(
            expect_failure(decode_vault(PASS, &bytes)),
            UnlockFailure::Malformed
        );
    }

    #[test]
    fn decode_accepts_a_vault_at_exactly_the_limits() {
        let mut payload = VaultPayload::new(0);
        payload
            .add_note(
                [7u8; 16],
                &"T".repeat(crate::notes::model::MAX_TITLE_LEN),
                &"c".repeat(crate::notes::model::MAX_CONTENT_LEN),
                0,
            )
            .unwrap();
        let bytes = encode_vault_with_password(PASS, &payload, &opts_plain()).unwrap();
        let decoded = expect_real(decode_vault(PASS, &bytes));
        assert_eq!(
            decoded.notes[0].content.chars().count(),
            crate::notes::model::MAX_CONTENT_LEN
        );
    }

    // ── Identity and freshness ───────────────────────────────────────────────

    #[test]
    fn the_uuid_and_name_survive_a_round_trip() {
        let bytes = encode_vault_with_password(PASS, &sample_payload(), &opts_plain()).unwrap();
        let h = format::parse_header(&bytes).unwrap();
        assert_eq!(h.vault_uuid, UUID);
        assert_eq!(h.vault_name.as_deref(), Some("Vault"));
    }

    #[test]
    fn a_vault_with_no_name_round_trips() {
        let bytes =
            encode_vault_with_password(PASS, &sample_payload(), &EncodeOptions::plain(UUID, None))
                .unwrap();
        assert!(format::parse_header(&bytes).unwrap().vault_name.is_none());
        assert_eq!(expect_real(decode_vault(PASS, &bytes)).notes.len(), 2);
    }

    #[test]
    fn every_save_uses_a_fresh_salt_and_nonce() {
        let payload = sample_payload();
        let first = encode_vault_with_password(PASS, &payload, &opts_plain()).unwrap();
        let second = encode_vault_with_password(PASS, &payload, &opts_plain()).unwrap();

        let a = format::parse_header(&first).unwrap();
        let b = format::parse_header(&second).unwrap();
        assert_ne!(a.real_salt, b.real_salt);
        assert_ne!(a.real_nonce, b.real_nonce);
        // Same UUID though: the attempt counter is keyed to it.
        assert_eq!(a.vault_uuid, b.vault_uuid);
    }

    #[test]
    fn an_empty_vault_round_trips() {
        let payload = VaultPayload::new(0);
        let bytes = encode_vault_with_password(PASS, &payload, &opts_plain()).unwrap();
        assert!(expect_real(decode_vault(PASS, &bytes)).notes.is_empty());
    }

    // ── Save latency, measured by hand ────────────────────────────────────────

    /// Measures what a full save costs at three vault sizes, split into the
    /// part that is this application's work and the part that is the disk's.
    ///
    /// `#[ignore]`d, and run by hand: `cargo test --release -- --ignored
    /// --nocapture measure_save_latency`. A wall-clock assertion on a shared CI
    /// runner is a flake generator — the runner's neighbours decide the number,
    /// not the code — so nothing here asserts a duration. What CI asserts
    /// instead is the thing that *is* stable: that the serialised payload at the
    /// note limit stays inside the declared ceiling, which is a statement about
    /// bytes and cannot flake. See
    /// `notes::model::tests::payload_999_full_notes_fits_in_max_payload_bytes`.
    ///
    /// The split matters because the two halves have different remedies. The
    /// serialise-and-encrypt half is CPU and scales with the payload; the write
    /// half is `atomic_write` — a temp file, an fsync, a zero-overwrite of the
    /// outgoing vault, and a rename — and is dominated by two fsyncs whatever
    /// the payload size.
    ///
    /// Deliberately **not** an optimisation exercise. The numbers go into the
    /// documentation as a recorded measurement.
    #[test]
    #[ignore = "measurement, not a check: run by hand with --nocapture"]
    fn measure_save_latency() {
        use std::time::Instant;

        let dir = tmp_dir("save_latency");
        let key = kdf::SessionKey::fresh(PASS).unwrap();
        // One representative note body. Real notes vary; this keeps the three
        // sizes comparable to each other, which is what the split is for.
        let content = "x".repeat(2048);

        println!();
        println!("save latency — {} ", std::env::consts::ARCH);
        println!("  notes |  serialise+encrypt |   write to disk |    total");

        for count in [100usize, 500, 999] {
            let mut payload = VaultPayload::new(1_700_000_000);
            for i in 0..count {
                let mut id = [0u8; 16];
                id[..8].copy_from_slice(&i.to_le_bytes());
                payload
                    .add_note(id, &format!("Note {i}"), &content, 1_700_000_000)
                    .expect("a note within the model limits");
            }

            // Best of three, so one scheduling hiccup does not decide the
            // figure that ends up in the documentation.
            let mut best_encode = std::time::Duration::MAX;
            let mut best_write = std::time::Duration::MAX;
            let mut bytes = Vec::new();
            for _ in 0..3 {
                let t0 = Instant::now();
                bytes = encode_vault(&key, &payload, &EncodeOptions::plain(UUID, Some("Bench")))
                    .expect("encode");
                let encode = t0.elapsed();

                let t1 = Instant::now();
                atomic_write(&dir, &bytes).expect("write");
                let write = t1.elapsed();

                best_encode = best_encode.min(encode);
                best_write = best_write.min(write);
            }

            println!(
                "  {count:>5} | {:>15.1} ms | {:>12.1} ms | {:>6.1} ms   ({} KiB on disk)",
                best_encode.as_secs_f64() * 1000.0,
                best_write.as_secs_f64() * 1000.0,
                (best_encode + best_write).as_secs_f64() * 1000.0,
                bytes.len() / 1024,
            );
        }
        println!();
        println!("  No Argon2id here: an open session carries its key, so an");
        println!("  ordinary save derives nothing. Unlock is the derivation.");

        let _ = std::fs::remove_dir_all(&dir);
    }

    // ── The TPM keep-set survey ───────────────────────────────────────────────

    /// A directory holding a bound file yields that file's key name, so the
    /// sweep cannot delete the key it needs.
    ///
    /// This is the bug the keep-set exists for: "Enable TPM" swept with an
    /// empty active name, on the reasoning that an unbound vault means every
    /// key is an orphan. A `vault-safety-*.agamemlock` left by an earlier
    /// restore is a complete, *bound* vault sitting in the same directory, and
    /// one click made it permanently undecryptable.
    #[test]
    fn a_bound_file_in_the_directory_keeps_its_key() {
        let dir = tmp_dir("keepset_bound");
        let payload = sample_payload();

        // The live vault: unbound, as it is at the moment Enable TPM sweeps.
        std::fs::write(
            dir.join(VAULT_FILE),
            encode_vault_with_password(PASS, &payload, &EncodeOptions::plain(UUID, Some("V")))
                .unwrap(),
        )
        .unwrap();

        // A safety copy beside it that is still bound to a key.
        let bound = encode_vault_with_password(
            PASS,
            &payload,
            &EncodeOptions {
                vault_uuid: UUID,
                vault_name: Some("V"),
                tpm: Tpm::Bound {
                    key_name: TPM_KEY_NAME,
                    blob: TPM_BLOB,
                    supplement: &SUPPLEMENT,
                },
            },
        )
        .unwrap();
        std::fs::write(dir.join("vault-safety-2026-01-01-000000.agamemlock"), bound).unwrap();

        let keep = tpm_keys_in_use_in(&dir);
        assert_eq!(
            keep,
            tpm::KeepSet::Surveyed([TPM_KEY_NAME.to_string()].into_iter().collect()),
            "the safety copy's key must be protected"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// TRAP 1 — **the keep-set and the sweep's candidates are one namespace**,
    /// starting from a real encoded header.
    ///
    /// SECURITY: the keep-set is built here, from vault headers, so it holds
    /// vault key ids — bare UUIDs. The sweep's candidates come from
    /// `tpm::list_agamemlock_tpm_keys`, which reads the NCrypt store, where the
    /// same key is called `AgamemLock-<id>`. If those two namespaces ever come
    /// apart, `protects` matches nothing: every key a live vault depends on is
    /// classified as an orphan and deleted, and every TPM-bound vault on the
    /// machine becomes permanently unopenable.
    ///
    /// So this goes the whole way round. Encode a bound vault, survey the
    /// directory for the keep-set, derive the store name its key carries, and
    /// run that store name back through the conversion the enumeration applies.
    /// What comes out must be what the keep-set protects.
    ///
    /// `security::tpm::tests::the_keep_set_and_the_sweep_candidates_share_one_namespace`
    /// pins the same fact from the other side, and
    /// `…::the_sweep_asks_the_keep_set_in_the_keep_sets_namespace` pins that the
    /// Windows sweep loop converts in that order.
    #[test]
    fn the_keep_set_is_in_the_sweeps_namespace() {
        let dir = tmp_dir("keepset_namespace");
        std::fs::write(
            dir.join(VAULT_FILE),
            encode_vault_with_password(
                PASS,
                &sample_payload(),
                &EncodeOptions {
                    vault_uuid: UUID,
                    vault_name: None,
                    tpm: Tpm::Bound {
                        key_name: TPM_KEY_NAME,
                        blob: TPM_BLOB,
                        supplement: &SUPPLEMENT,
                    },
                },
            )
            .unwrap(),
        )
        .unwrap();

        let keep = tpm_keys_in_use_in(&dir);

        // What the NCrypt store calls that vault's key…
        let in_store = tpm::store_name(TPM_KEY_NAME);
        assert!(
            in_store.starts_with(tpm::STORE_NAME_PREFIX),
            "the store name must carry the prefix, or there is nothing to strip"
        );
        // …and what the enumeration hands the sweep for it.
        let as_enumerated = tpm::vault_key_id_from_store_name(&in_store)
            .expect("the enumeration must recognise a name seal_supplement created");

        assert!(
            keep.protects(as_enumerated),
            "TRAP 1: a live vault's key would be swept as an orphan"
        );
        assert!(
            !keep.protects(&in_store),
            "the keep-set holds vault key ids; a sweep that compared store \
             names would match nothing and delete every key in use"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A directory of unbound vaults yields an empty keep-set, so the sweep is
    /// still able to do its job.
    #[test]
    fn an_unbound_directory_protects_nothing() {
        let dir = tmp_dir("keepset_unbound");
        let bytes =
            encode_vault_with_password(PASS, &sample_payload(), &EncodeOptions::plain(UUID, None))
                .unwrap();
        std::fs::write(dir.join(VAULT_FILE), &bytes).unwrap();
        std::fs::write(
            dir.join("vault-safety-2026-01-01-000000.agamemlock"),
            &bytes,
        )
        .unwrap();

        assert_eq!(
            tpm_keys_in_use_in(&dir),
            tpm::KeepSet::Surveyed(std::collections::BTreeSet::new())
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The temp file counts. It does not end in `.agamemlock`, and whenever it
    /// exists it is a complete vault — which may be a bound one.
    #[test]
    fn the_temp_file_is_surveyed_too() {
        let dir = tmp_dir("keepset_tmp");
        std::fs::write(
            dir.join(VAULT_FILE),
            encode_vault_with_password(PASS, &sample_payload(), &EncodeOptions::plain(UUID, None))
                .unwrap(),
        )
        .unwrap();
        std::fs::write(
            dir.join(VAULT_TMP),
            encode_vault_with_password(
                PASS,
                &sample_payload(),
                &EncodeOptions {
                    vault_uuid: UUID,
                    vault_name: None,
                    tpm: Tpm::Bound {
                        key_name: TPM_KEY_NAME,
                        blob: TPM_BLOB,
                        supplement: &SUPPLEMENT,
                    },
                },
            )
            .unwrap(),
        )
        .unwrap();

        assert!(tpm_keys_in_use_in(&dir).protects(TPM_KEY_NAME));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The boundary, stated as a test because getting it wrong in either
    /// direction is a real failure.
    ///
    /// * A file that does not claim to be a vault is skipped. If it blocked the
    ///   sweep, one stray download in the vault folder would suppress orphan
    ///   cleanup for good and let the key store grow without limit.
    /// * A file that *does* claim to be a vault and will not parse blocks the
    ///   sweep. It may be a damaged bound vault, and its key name is precisely
    ///   what could not be read.
    #[test]
    fn the_survey_boundary_is_the_filename_then_the_header() {
        let dir = tmp_dir("keepset_boundary");
        std::fs::write(
            dir.join(VAULT_FILE),
            encode_vault_with_password(PASS, &sample_payload(), &EncodeOptions::plain(UUID, None))
                .unwrap(),
        )
        .unwrap();

        // Files that are not ours: skipped, sweep still runs.
        std::fs::write(dir.join("notes.txt"), b"nothing to do with vaults").unwrap();
        std::fs::write(dir.join("agamemlock-exchange.agasec"), b"AGAMSEC1...").unwrap();
        std::fs::write(dir.join("vault.agamemlock.bak"), b"whatever").unwrap();
        std::fs::create_dir(dir.join("subdir.agamemlock")).unwrap();
        assert!(
            matches!(tpm_keys_in_use_in(&dir), tpm::KeepSet::Surveyed(_)),
            "an unrecognised file must not suppress the sweep"
        );

        // A file that claims to be ours and is not readable as one: blocks.
        let damaged = dir.join("vault-safety-2026-01-01-000000.agamemlock");
        std::fs::write(&damaged, b"truncated garbage").unwrap();
        assert!(
            matches!(tpm_keys_in_use_in(&dir), tpm::KeepSet::Incomplete(_)),
            "an unparseable .agamemlock must suppress the sweep"
        );

        // …and clearing it — which is exactly what the Settings row offers —
        // lets the sweep run again. The block is not permanent.
        std::fs::remove_file(&damaged).unwrap();
        assert!(matches!(
            tpm_keys_in_use_in(&dir),
            tpm::KeepSet::Surveyed(_)
        ));

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A directory that cannot be listed at all blocks the sweep.
    #[test]
    fn an_unlistable_directory_blocks_the_sweep() {
        let missing = std::env::temp_dir().join("agamemlock_keepset_does_not_exist");
        let _ = std::fs::remove_dir_all(&missing);
        assert!(matches!(
            tpm_keys_in_use_in(&missing),
            tpm::KeepSet::Incomplete(_)
        ));
    }

    /// Nothing the survey reports names a file or a key.
    ///
    /// SECURITY: these strings are printed to stderr by both sweep call sites,
    /// which is not screen-capture protected. A key name ties a vault to an
    /// entry in this machine's key store, and a path says where the vault is.
    #[test]
    fn the_survey_reason_names_no_file_and_no_key() {
        let dir = tmp_dir("keepset_quiet");
        let damaged = dir.join("vault-safety-2026-01-01-000000.agamemlock");
        std::fs::write(&damaged, b"truncated garbage").unwrap();

        let tpm::KeepSet::Incomplete(why) = tpm_keys_in_use_in(&dir) else {
            panic!("a damaged vault-format file must block the sweep");
        };
        assert!(!why.contains("vault-safety"), "{why}");
        assert!(!why.contains(TPM_KEY_NAME), "{why}");
        assert!(
            !why.contains(&dir.to_string_lossy().to_string()),
            "the reason must not carry a filesystem path: {why}"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    // ── reject_oversized_file ────────────────────────────────────────────────

    // ── F-10: a copy never writes over an existing file ─────────────────────

    #[test]
    fn a_copy_never_writes_over_an_existing_file() {
        let dir = std::env::temp_dir().join("agamemlock_copy_unclaimed");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("source");
        std::fs::write(&src, b"the new copy").unwrap();
        let name = dir.join("vault-unreadable-2026-01-01-000000.bak");
        std::fs::write(&name, b"an earlier copy").unwrap();

        let second = copy_to_unclaimed_name(&src, &name).unwrap();
        let third = copy_to_unclaimed_name(&src, &name).unwrap();

        assert_eq!(std::fs::read(&name).unwrap(), b"an earlier copy");
        assert_eq!(second, dir.join("vault-unreadable-2026-01-01-000000-2.bak"));
        assert_eq!(third, dir.join("vault-unreadable-2026-01-01-000000-3.bak"));
        assert_eq!(std::fs::read(&second).unwrap(), b"the new copy");
        assert_eq!(std::fs::read(&third).unwrap(), b"the new copy");

        // A free name is used as it is: nothing changes for the common case.
        let fresh = dir.join("vault-safety-2026-01-01-000001.agamemlock");
        assert_eq!(copy_to_unclaimed_name(&src, &fresh).unwrap(), fresh);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Every candidate taken: an error, after a bounded number of tries, and no
    /// candidate written over.
    #[test]
    fn a_copy_with_every_name_taken_ends_in_an_error() {
        let dir = std::env::temp_dir().join("agamemlock_copy_all_taken");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("source");
        std::fs::write(&src, b"the new copy").unwrap();
        let name = dir.join("vault-safety-2026-01-01-000000.agamemlock");
        std::fs::write(&name, b"taken").unwrap();
        for n in 2..=MAX_COPY_NAME_ATTEMPTS {
            std::fs::write(
                dir.join(format!("vault-safety-2026-01-01-000000-{n}.agamemlock")),
                b"taken",
            )
            .unwrap();
        }

        let err = copy_to_unclaimed_name(&src, &name).unwrap_err();
        assert!(err.contains("taken"), "{err}");
        for entry in std::fs::read_dir(&dir).unwrap().flatten() {
            if entry.path() != src {
                assert_eq!(std::fs::read(entry.path()).unwrap(), b"taken");
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A copy that cannot be made leaves no file holding the name.
    #[test]
    fn a_failed_copy_leaves_no_partial_file() {
        let dir = std::env::temp_dir().join("agamemlock_copy_failed");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let name = dir.join("vault-safety-2026-01-01-000000.agamemlock");
        assert!(copy_to_unclaimed_name(&dir.join("no such source"), &name).is_err());
        assert!(!name.exists(), "a failed copy must not keep the name");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reject_oversized_file_passes_a_normal_vault() {
        let dir = std::env::temp_dir().join(format!("agam_sz_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("small.agamemlock");
        std::fs::write(
            &path,
            encode_vault_with_password(PASS, &sample_payload(), &opts_plain()).unwrap(),
        )
        .unwrap();
        assert!(reject_oversized_file(&path).is_ok());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reject_oversized_file_is_ok_for_a_missing_file() {
        let path = std::env::temp_dir().join("agam_definitely_missing.agamemlock");
        let _ = std::fs::remove_file(&path);
        assert!(reject_oversized_file(&path).is_ok());
    }

    // ── File IO ──────────────────────────────────────────────────────────────

    #[test]
    fn file_write_read_roundtrip() {
        use std::env;

        let dir = env::temp_dir().join("agamemlock_test_rw");
        let _ = std::fs::remove_dir_all(&dir);

        let payload = sample_payload();
        let encoded = encode_vault_with_password(PASS, &payload, &opts_plain()).unwrap();

        atomic_write(&dir, &encoded).unwrap();

        let read_back = read_vault_bytes_at(&dir.join(VAULT_FILE)).unwrap();
        assert_eq!(encoded, read_back);

        let decoded = expect_real(decode_vault(PASS, &read_back));
        assert_eq!(decoded.notes.len(), 2);
        assert_eq!(decoded.notes[0].title, "Secret Key");

        let _ = std::fs::remove_dir_all(&dir);
    }

    // ── F12: secure delete (zero-overwrite) ───────────────────────────────────

    #[test]
    fn overwrite_with_zeros_scrubs_file_contents() {
        let path = std::env::temp_dir().join("agamemlock_test_zero_scrub.bin");
        let original = b"super-secret-ciphertext-bytes".to_vec();
        std::fs::write(&path, &original).unwrap();

        overwrite_with_zeros(&path).unwrap();

        let after = std::fs::read(&path).unwrap();
        assert_eq!(after.len(), original.len(), "size must be preserved");
        assert!(after.iter().all(|b| *b == 0), "every byte must be zeroed");

        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn overwrite_with_zeros_on_missing_file_is_ok() {
        let path = std::env::temp_dir().join("agamemlock_test_zero_missing.bin");
        let _ = std::fs::remove_file(&path);
        assert!(overwrite_with_zeros(&path).is_ok());
    }

    #[test]
    fn overwrite_with_zeros_on_empty_file_is_ok() {
        let path = std::env::temp_dir().join("agamemlock_test_zero_empty.bin");
        std::fs::write(&path, b"").unwrap();
        assert!(overwrite_with_zeros(&path).is_ok());
        assert_eq!(std::fs::read(&path).unwrap().len(), 0);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn atomic_write_scrubs_previous_vault_ciphertext() {
        let dir = std::env::temp_dir().join("agamemlock_test_scrub_on_save");
        let _ = std::fs::remove_dir_all(&dir);

        let first = encode_vault_with_password(PASS, &sample_payload(), &opts_plain()).unwrap();
        atomic_write(&dir, &first).unwrap();

        // Snapshot the old ciphertext body, then save a replacement vault.
        let old_body = first[format::HEADER_LEN..].to_vec();
        let second =
            encode_vault_with_password(PASS, &VaultPayload::new(42), &opts_plain()).unwrap();
        atomic_write(&dir, &second).unwrap();

        let on_disk = read_vault_bytes_at(&dir.join(VAULT_FILE)).unwrap();
        assert_eq!(on_disk, second, "new vault must be in place after rename");
        assert!(
            !on_disk.windows(old_body.len()).any(|w| w == old_body),
            "previous ciphertext must not survive the rewrite"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn atomic_write_replaces_existing() {
        use std::env;

        let dir = env::temp_dir().join("agamemlock_test_replace");
        let _ = std::fs::remove_dir_all(&dir);

        let first = encode_vault_with_password(PASS, &sample_payload(), &opts_plain()).unwrap();
        atomic_write(&dir, &first).unwrap();

        let second_payload = VaultPayload {
            version: 1,
            created_at: 9_999_999,
            modified_at: 9_999_999,
            notes: vec![],
            autolock_minutes: 15,
            identity: None,
            contacts: Vec::new(),
            imported_message_ids: Vec::new(),
            section_names: crate::notes::model::SectionNames::default(),
            screen_capture_protection: false,
        };
        let second = encode_vault_with_password(PASS, &second_payload, &opts_plain()).unwrap();
        atomic_write(&dir, &second).unwrap();

        let read_back = read_vault_bytes_at(&dir.join(VAULT_FILE)).unwrap();
        let decoded = expect_real(decode_vault(PASS, &read_back));
        assert_eq!(decoded.notes.len(), 0);
        assert_eq!(decoded.created_at, 9_999_999);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn atomic_write_leaves_no_temp_file_behind() {
        // The temp file is a *complete* vault between its fsync and the rename,
        // which is why the panic wipe now destroys `VAULT_TMP` too. A successful
        // write must not leave one lying around in the first place.
        let dir = std::env::temp_dir().join("agamemlock_test_no_tmp_left");
        let _ = std::fs::remove_dir_all(&dir);

        atomic_write(
            &dir,
            &encode_vault_with_password(PASS, &sample_payload(), &opts_plain()).unwrap(),
        )
        .unwrap();
        assert!(dir.join(VAULT_FILE).exists());
        assert!(
            !dir.join(VAULT_TMP).exists(),
            "the temp file must be renamed away, not left on disk"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The live vault's temp name and the shared suffix are one convention, not
    /// two spellings of it.
    ///
    /// `security::wipe` derives the path it destroys from [`VAULT_TMP`], and
    /// [`write_bytes_to`] builds every other temp path from [`TMP_SUFFIX`]. The
    /// module header claims those are the same convention; this is what makes
    /// the claim fail rather than drift if one of them is ever changed alone.
    #[test]
    fn vault_tmp_is_the_vault_file_plus_the_shared_suffix() {
        assert_eq!(TMP_SUFFIX, ".tmp");
        assert_eq!(VAULT_TMP, format!("{VAULT_FILE}{TMP_SUFFIX}"));
    }

    /// `P-07` — the panic-wipe gate survived the move, at all three documented
    /// positions, and so did `R-04`'s rename and `R-05`'s directory sync.
    ///
    /// The companion to [`atomic_write_checks_the_gate_on_both_sides_of_the_rename`],
    /// on the same reading and for the same reason: the interleaving the third
    /// position exists for — the gate armed while `rename` is running — cannot be
    /// forced from a test without a hook inside the function. What can be pinned
    /// is that each check is there and in the right place.
    ///
    /// This matters more for [`write_bytes_to`] than for a function that has sat
    /// still: it was lifted out of `backup::restore` under `P-07`, and the one
    /// thing a move of this kind loses quietly is a position. Nothing in the
    /// behaviour of the two callers would go red if a check came out, because
    /// neither of them arms a wipe.
    #[test]
    fn write_bytes_to_checks_the_gate_at_its_three_positions() {
        let source = include_str!("storage.rs");
        let lines: Vec<&str> = source.lines().collect();
        let start = lines
            .iter()
            .position(|l| l.starts_with("pub fn write_bytes_to("))
            .expect("write_bytes_to must exist");
        let len = lines[start..].iter().position(|l| *l == "}").unwrap();
        let body = &lines[start..start + len];
        let at = |needle: &str| {
            body.iter()
                .position(|l| l.contains(needle) && !l.trim_start().starts_with("//"))
                .unwrap_or_else(|| panic!("write_bytes_to no longer contains {needle:?}"))
        };
        let before_tmp = at("refuse_if_destroyed(parent)?;");
        let open_tmp = at(".open(&tmp)");
        let before_rename = at("if refuse_if_destroyed(parent).is_err()");
        let rename = at("rename_into_place(&tmp, dest)");
        let dir_sync = at("sync_directory(parent)");
        let undo = at("if vault_dir_destroyed(parent)");
        assert!(
            before_tmp < open_tmp,
            "position 1: the temp file is created before the gate is consulted"
        );
        assert!(
            before_rename < rename,
            "position 2: the rename happens before the gate is consulted"
        );
        assert!(rename < undo, "position 3: the undo must follow the rename");
        assert!(
            rename < dir_sync,
            "R-05: the directory is synced before the rename it is supposed to \
             make durable"
        );
        // The refusal before the rename must not leave the temp file, which
        // holds the same complete bytes.
        assert!(
            body[before_rename..rename]
                .iter()
                .any(|l| l.contains("scrub_and_remove(&tmp)")),
            "a refusal before the rename leaves the complete bytes at the temp path"
        );
        // `P-07`'s own half: the outgoing file at a path the user chose is
        // never scrubbed on the way, which is what separates this from
        // `atomic_write`. The undo after the rename does reach `dest`, and that
        // is the one case where the bytes there are this write's own.
        assert!(
            !body[..rename].iter().any(|l| l.contains("overwrite_with_zeros")
                || l.contains("scrub_and_remove(dest)")),
            "P-07: the file previously at the destination is scrubbed before \
             the rename. That file belongs to the user; destroying it is the \
             finding, not the fix."
        );
    }

    #[test]
    fn crash_during_save_vault_remains_valid() {
        let dir = std::env::temp_dir().join("agamemlock_test_crash_save");
        let _ = std::fs::remove_dir_all(&dir);

        let valid_bytes =
            encode_vault_with_password(PASS, &sample_payload(), &opts_plain()).unwrap();
        atomic_write(&dir, &valid_bytes).unwrap();

        // A half-written temp file left behind by a killed process must not
        // touch the vault that is actually in place.
        std::fs::write(dir.join(VAULT_TMP), b"incomplete-write-garbage").unwrap();

        let bytes = read_vault_bytes_at(&dir.join(VAULT_FILE)).unwrap();
        let loaded = expect_real(decode_vault(PASS, &bytes));
        assert_eq!(
            loaded.notes.len(),
            2,
            "vault must survive a crash during save"
        );
        assert_eq!(loaded.notes[0].title, "Secret Key");

        let recovery = VaultPayload::new(8_888_888);
        let recovery_bytes = encode_vault_with_password(PASS, &recovery, &opts_plain()).unwrap();
        atomic_write(&dir, &recovery_bytes).unwrap();

        let recovered = expect_real(decode_vault(
            PASS,
            &read_vault_bytes_at(&dir.join(VAULT_FILE)).unwrap(),
        ));
        assert_eq!(recovered.created_at, 8_888_888);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reject_oversized_file_rejects_a_huge_file_without_reading_it() {
        let dir = std::env::temp_dir().join("agamemlock_test_size_guard_reject");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let path = dir.join("huge.agamemlock");
        // The length is set without writing the bytes, so the test stays fast:
        // `reject_oversized_file` is supposed to decide on the metadata alone,
        // and if it ever starts reading, this is the test that takes a visible
        // amount of time rather than the one that quietly passes.
        //
        // **It is not a sparse file on Windows, and this comment used to say it
        // was.** On NTFS a file becomes sparse only once it is marked with
        // `FSCTL_SET_SPARSE`; `set_len` reserves the allocation. So the fixture
        // really does need `MAX_VAULT_FILE_BYTES + 1` — 128 MiB — of free
        // space, which is free on an ordinary runner and impossible on the
        // 64 MiB volume the hand-run full-disk check builds, so that run
        // skips this one test on the volume; nothing skips it anywhere else.
        let file = std::fs::File::create(&path).unwrap();
        file.set_len(format::MAX_VAULT_FILE_BYTES + 1).unwrap();
        drop(file);

        assert!(
            reject_oversized_file(&path).is_err(),
            "a file above the ceiling must be rejected by metadata alone"
        );
        assert!(
            read_vault_bytes_at(&path).is_err(),
            "read_vault_bytes_at must not attempt to load an oversized file"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    // ── Fuzzing: no input may panic ──────────────────────────────────────────
    //
    // The vault file is the one input that arrives from outside the process.
    // Every one of these must come back as an error, never as a panic and never
    // as a decode.

    #[cfg(test)]
    mod fuzz {
        use super::*;
        use proptest::prelude::*;

        fn base_vault() -> Vec<u8> {
            encode_vault_with_password(PASS, &sample_payload(), &opts_plain()).unwrap()
        }

        proptest! {
            #![proptest_config(ProptestConfig::with_cases(24))]

            #[test]
            fn random_bytes_no_panic(bytes in prop::collection::vec(any::<u8>(), 0..2048)) {
                let _ = decode_vault(PASS, &bytes);
                let _ = format::parse_header(&bytes);
                let _ = format::is_vault_container(&bytes);
            }

            #[test]
            fn truncated_vault_no_panic(cut in 0usize..2000) {
                let vault = base_vault();
                let end = cut.min(vault.len());
                let _ = decode_vault(PASS, &vault[..end]);
                let _ = format::parse_header(&vault[..end]);
            }

            #[test]
            fn single_byte_mutation_no_panic(
                idx in 0usize..900,
                xor in 1u8..=255,
            ) {
                let mut vault = base_vault();
                if idx < vault.len() {
                    vault[idx] ^= xor;
                }
                let _ = decode_vault(PASS, &vault);
                let _ = format::parse_header(&vault);
            }

            #[test]
            fn arbitrary_header_no_panic(
                header in prop::collection::vec(any::<u8>(), format::HEADER_LEN..=format::HEADER_LEN)
            ) {
                let _ = format::parse_header(&header);
                let _ = crate::vault::integrity::verify_header_hmac(&header, b"key");
            }

            #[test]
            fn arbitrary_lengths_in_a_valid_header_no_panic(real_len in any::<u32>()) {
                // The ciphertext length is what every body slice is taken from,
                // so a header claiming nonsense must be refused before anything
                // indexes with it.
                //
                // Addressed through `format::off` rather than a literal. These
                // offsets were hardcoded, and when the layout moved to `0x07`
                // they went on mutating the *previous* format's byte positions —
                // still passing, no longer testing anything.
                let mut vault = base_vault();
                vault[format::off::REAL_CT_LEN..format::off::KDF_ALGORITHM]
                    .copy_from_slice(&real_len.to_le_bytes());
                let _ = format::parse_header(&vault);
                let _ = decode_vault(PASS, &vault);
            }

            #[test]
            fn arbitrary_tpm_blob_len_no_panic(blob_len in any::<u16>()) {
                let mut vault = base_vault();
                vault[format::off::TPM_BLOB_LEN..format::off::TPM_BLOB]
                    .copy_from_slice(&blob_len.to_le_bytes());
                let _ = format::parse_header(&vault);
                let _ = decode_vault(PASS, &vault);
            }

            #[test]
            fn arbitrary_name_len_no_panic(name_len in any::<u8>()) {
                let mut vault = base_vault();
                vault[25] = name_len;
                let _ = format::parse_header(&vault);
                let _ = decode_vault(PASS, &vault);
            }
        }

        // ── Stress run 01, S3: the cheap layer ───────────────────────────────
        //
        // Everything above pays one Argon2id derivation per case, which is why
        // it runs 24. The properties below never derive a key: they drive the
        // header parser, the container predicates and the header HMAC with
        // thousands of structure-aware cases each, from a fixed seed. Declared
        // here rather than in `crate::stress` because this module is also
        // compiled into
        // `agamemlock-decrypt`, which parses the same headers.

        /// A container with a real, HMAC'd header and a body of `body_len`
        /// bytes, built without a key derivation: the header is keyed with a
        /// fixed test key instead of one derived from a password.
        fn cheap_container(body_len: usize, tpm: bool, name: Option<&str>) -> Vec<u8> {
            let blob = [0xABu8; 256];
            let header = format::build_header(
                &format::HeaderFields {
                    vault_uuid: &[7u8; 16],
                    vault_name: name,
                    real_salt: &[1u8; 32],
                    real_nonce: &[2u8; 24],
                    real_ct_len: body_len,
                    kdf: kdf::KdfParams::DEFAULT,
                    recovery_code_required: false,
                    tpm: tpm.then_some(format::TpmHeaderFields {
                        key_name: "12345678-1234-1234-1234-123456789abc",
                        blob: &blob,
                    }),
                },
                CHEAP_HMAC_KEY,
            )
            .unwrap();
            let mut v = header.to_vec();
            v.extend(std::iter::repeat_n(0x5Au8, body_len));
            v
        }

        const CHEAP_HMAC_KEY: &[u8] = b"stress-01-cheap-layer-hmac-key";

        fn cheap_config(cases: u32, salt: u64) -> ProptestConfig {
            ProptestConfig {
                cases,
                rng_seed: proptest::test_runner::RngSeed::Fixed(0x5EED_0003_0000_0000 ^ salt),
                ..ProptestConfig::default()
            }
        }

        /// Which header field a cheap-layer case overwrites, and with what.
        #[derive(Clone, Debug)]
        enum HeaderEdit {
            Magic([u8; 8]),
            Version(u8),
            NameLen(u8),
            NameBytes(Vec<u8>),
            TpmKeyName(Vec<u8>),
            TpmBlobLen(u16),
            RealCtLen(u32),
            Hmac(Vec<u8>),
            Anywhere(usize, u8),
            Truncate(usize),
            Extend(Vec<u8>),
        }

        fn header_edit() -> impl Strategy<Value = HeaderEdit> {
            prop_oneof![
                any::<[u8; 8]>().prop_map(HeaderEdit::Magic),
                prop_oneof![Just(0u8), Just(7), Just(8), Just(9), any::<u8>()]
                    .prop_map(HeaderEdit::Version),
                prop_oneof![Just(0u8), Just(20), Just(21), Just(255), any::<u8>()]
                    .prop_map(HeaderEdit::NameLen),
                prop::collection::vec(any::<u8>(), 20..=20).prop_map(HeaderEdit::NameBytes),
                prop::collection::vec(any::<u8>(), 36..=36).prop_map(HeaderEdit::TpmKeyName),
                prop_oneof![
                    Just(0u16),
                    Just(1),
                    Just(512),
                    Just(513),
                    Just(u16::MAX),
                    any::<u16>()
                ]
                .prop_map(HeaderEdit::TpmBlobLen),
                prop_oneof![
                    Just(0u32),
                    Just(15),
                    Just(16),
                    Just(17),
                    Just(u32::MAX),
                    Just(u32::MAX - 1),
                    any::<u32>()
                ]
                .prop_map(HeaderEdit::RealCtLen),
                prop::collection::vec(any::<u8>(), 32..=32).prop_map(HeaderEdit::Hmac),
                (0usize..format::HEADER_LEN, any::<u8>())
                    .prop_map(|(i, b)| HeaderEdit::Anywhere(i, b)),
                (0usize..3_000).prop_map(HeaderEdit::Truncate),
                prop::collection::vec(any::<u8>(), 0..300).prop_map(HeaderEdit::Extend),
            ]
        }

        fn apply(bytes: &mut Vec<u8>, edit: &HeaderEdit) {
            // A field edit after a truncation may find the buffer too short to
            // hold the field; it is skipped, because the truncation is the
            // edit being tested in that case.
            let put = |b: &mut Vec<u8>, at: usize, v: &[u8]| {
                if let Some(slot) = b.get_mut(at..at + v.len()) {
                    slot.copy_from_slice(v);
                }
            };
            match edit {
                HeaderEdit::Magic(m) => put(bytes, format::off::MAGIC, m),
                HeaderEdit::Version(v) => put(bytes, format::off::VERSION, &[*v]),
                HeaderEdit::NameLen(n) => put(bytes, format::off::NAME_LEN, &[*n]),
                HeaderEdit::NameBytes(v) => put(bytes, format::off::NAME, v),
                HeaderEdit::TpmKeyName(v) => put(bytes, format::off::TPM_KEY_NAME, v),
                HeaderEdit::TpmBlobLen(n) => {
                    put(bytes, format::off::TPM_BLOB_LEN, &n.to_le_bytes());
                }
                HeaderEdit::RealCtLen(n) => put(bytes, format::off::REAL_CT_LEN, &n.to_le_bytes()),
                HeaderEdit::Hmac(v) => put(bytes, format::off::HMAC, v),
                HeaderEdit::Anywhere(i, b) => put(bytes, *i, &[*b]),
                HeaderEdit::Truncate(n) => bytes.truncate(*n),
                HeaderEdit::Extend(v) => bytes.extend_from_slice(v),
            }
        }

        /// The invariants of the cheap layer, checked on one edited container.
        fn check_cheap(body_len: usize, tpm: bool, named: bool, edits: &[HeaderEdit]) {
            let original = cheap_container(body_len, tpm, named.then_some("Stress-01"));
            let mut bytes = original.clone();
            for edit in edits {
                apply(&mut bytes, edit);
            }

            // The header parser: total, and everything it returns is in bounds.
            if let Ok(h) = format::parse_header(&bytes) {
                assert!(
                    h.real_ct_range().end <= bytes.len(),
                    "body range past the buffer"
                );
                assert!(h.body_len() >= 16, "a body shorter than a Poly1305 tag");
                assert!(
                    format::is_vault_container(&bytes),
                    "parsed but not a container"
                );
                if let Some(name) = &h.vault_name {
                    assert!(
                        format::validate_vault_name(name),
                        "an invalid name parsed: {name:?}"
                    );
                }
                if let Some(t) = &h.tpm {
                    assert!(!t.blob.is_empty() && t.blob.len() <= format::TPM_BLOB_SLOT_LEN);
                    assert_eq!(t.key_name.len(), format::TPM_KEY_NAME_LEN);
                }
            }
            // The container predicates: total and mutually exclusive.
            assert!(
                !(format::is_vault_container(&bytes) && format::is_legacy_container(&bytes)),
                "a file cannot be both the current format and a legacy one"
            );

            // The header HMAC: total on any length, and any change to the
            // authenticated bytes is detected.
            let head = &bytes[..bytes.len().min(format::HEADER_LEN)];
            let verified =
                crate::vault::integrity::verify_header_hmac(head, CHEAP_HMAC_KEY).is_ok();
            let header_unchanged = bytes.len() >= format::HEADER_LEN
                && bytes[..format::HEADER_LEN] == original[..format::HEADER_LEN];
            assert_eq!(
                verified, header_unchanged,
                "the HMAC verdict disagrees with whether the header changed"
            );
        }

        proptest! {
            #![proptest_config(cheap_config(4_096, 1))]

            #[test]
            fn cheap_structured_header_edits_are_parsed_safely(
                body_len in prop_oneof![Just(16usize), Just(17), 16usize..2_048],
                tpm in any::<bool>(),
                named in any::<bool>(),
                edits in prop::collection::vec(header_edit(), 1..4),
            ) {
                check_cheap(body_len, tpm, named, &edits);
            }

            #[test]
            fn cheap_header_hmac_is_total_on_any_length_and_key(
                header in prop::collection::vec(any::<u8>(), 0..2_048),
                key in prop::collection::vec(any::<u8>(), 0..160),
            ) {
                let result = crate::vault::integrity::verify_header_hmac(&header, &key);
                if header.len() < 33 {
                    prop_assert!(result.is_err());
                }
            }

            #[test]
            fn cheap_predicates_are_total_on_raw_bytes(
                bytes in prop::collection::vec(any::<u8>(), 0..1_500),
                magic in any::<bool>(),
                version in any::<u8>(),
            ) {
                let mut bytes = bytes;
                if magic && bytes.len() > format::off::VERSION {
                    bytes[..8].copy_from_slice(format::MAGIC);
                    bytes[format::off::VERSION] = version;
                }
                let parsed = format::parse_header(&bytes);
                prop_assert!(!(format::is_vault_container(&bytes) && format::is_legacy_container(&bytes)));
                if parsed.is_ok() {
                    prop_assert!(format::is_vault_container(&bytes));
                }
                if matches!(parsed, Err(crate::vault::error::HeaderError::Legacy)) {
                    prop_assert!(format::is_legacy_container(&bytes));
                }
            }
        }

        proptest! {
            #![proptest_config(cheap_config(
                std::env::var("AGAMEMLOCK_STRESS_HEAVY_CASES")
                    .ok()
                    .and_then(|s| s.trim().parse().ok())
                    .unwrap_or(500_000),
                1,
            ))]

            #[test]
            #[ignore = "heavy tier: ~500k headers, a few minutes; run by hand with --ignored heavy_"]
            fn heavy_cheap_structured_header_edits_are_parsed_safely(
                body_len in prop_oneof![Just(16usize), Just(17), 16usize..2_048],
                tpm in any::<bool>(),
                named in any::<bool>(),
                edits in prop::collection::vec(header_edit(), 1..6),
            ) {
                check_cheap(body_len, tpm, named, &edits);
            }
        }

        /// Sanity for the cheap layer: an unedited container verifies, so the
        /// HMAC property above is measuring edits rather than a broken fixture.
        #[test]
        fn cheap_container_is_a_valid_container() {
            for (tpm, named) in [(false, false), (true, false), (false, true), (true, true)] {
                let c = cheap_container(64, tpm, named.then_some("Stress-01"));
                let h = format::parse_header(&c).unwrap();
                assert_eq!(h.body_len(), 64);
                assert_eq!(h.tpm.is_some(), tpm);
                assert!(crate::vault::integrity::verify_header_hmac(
                    &c[..format::HEADER_LEN],
                    CHEAP_HMAC_KEY
                )
                .is_ok());
            }
        }
    }
    /// Every site that releases the vault file lock says how long it stays
    /// released.
    ///
    /// The handle used to be released for exactly one rename everywhere, so
    /// "briefly" was true without anyone having to write it down. It is not
    /// uniformly true any more: the three key-derivation jobs and a restore
    /// hold it open for the length of a job — seconds rather than milliseconds
    /// — and that is a deliberate widening of a barrier, which is the kind of
    /// change that has to be argued at the point it is made rather than
    /// discovered later by someone reading a stack trace.
    ///
    /// So the rule this test enforces is not a wording preference: a new
    /// release site must state its own window before it compiles past here.
    /// `vault::storage::acquire_vault_file_lock` says what the handle is and is
    /// not; `ui::main_window::apply_password_change` carries the argument for
    /// why a job-length window is acceptable.
    #[test]
    fn every_release_of_the_vault_file_lock_states_its_window() {
        // Concatenated so the needle does not match this test's own source.
        let call = concat!("take_vault_file", "_lock()");
        let claim = concat!("unlocked ", "for");

        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut sites = 0usize;
        for rel in ["ui/main_window.rs", "ui/identity_dialog.rs"] {
            let source = std::fs::read_to_string(root.join(rel))
                .unwrap_or_else(|e| panic!("cannot read {rel}: {e}"));
            let lines: Vec<&str> = source.lines().collect();
            for (i, line) in lines.iter().enumerate() {
                // The call, not prose about it.
                if !line.contains(call) || line.trim_start().starts_with("//") {
                    continue;
                }
                sites += 1;
                let preamble = lines[i.saturating_sub(24)..i].join(" ").to_lowercase();
                assert!(
                    preamble.contains(claim),
                    "{rel}:{} releases the vault file lock without saying how \
                     long for. State the window and why it is acceptable — see \
                     `vault::storage::acquire_vault_file_lock`.",
                    i + 1
                );
            }
        }
        // A scanner that finds nothing proves nothing: if the calls move to a
        // file not listed above, this must fail rather than pass vacuously.
        // Five since `IMP-01` (2026-12-08) removed the Import dialog's charge,
        // which released the lock for one trailer write.
        assert_eq!(
            sites, 5,
            "the number of places that release the vault file lock changed. \
             Every one of them must state its window; update this count once \
             the new site does."
        );
    }

    // ── G-01: the panic wipe's gate on every vault-directory write ───────────

    /// A vault the gate tests write and then look for.
    fn gate_vault() -> Vec<u8> {
        encode_vault_with_password(PASS, &sample_payload(), &opts_plain()).unwrap()
    }

    /// Once a panic wipe has begun destroying a directory, nothing puts vault
    /// content back into it: not a save, not the copy a restore keeps beside
    /// the vault, not a backup or an `.agasec` export the user pointed at that
    /// folder, and not the temp file any of them would have left.
    ///
    /// This is the mechanism behind G-01. `execute_vault_wipe` does not wait
    /// for the job that is rewriting the vault — it is the duress feature — so
    /// the write is what has to give way.
    ///
    /// [`write_bytes_to`] is in the list because the destination it takes is
    /// whatever the user chose in a file picker, and the vault directory is
    /// somewhere they can choose. It was a `backup::restore` private when the
    /// list was written and reached the same gate from there; `P-07` moved it
    /// here and gave it a second caller, so it is exercised here by name.
    #[test]
    fn nothing_writes_vault_content_into_a_directory_a_wipe_has_begun_destroying() {
        let dir = crate::platform::redirect_vault_dir("gate_refuses");
        let vault = gate_vault();

        // Before the wipe, all four write paths work.
        atomic_write(&dir, &vault).unwrap();
        let earlier = copy_to_unclaimed_name(
            &dir.join(VAULT_FILE),
            &dir.join("vault-safety-2026-01-01-000000.agamemlock"),
        )
        .unwrap();
        assert!(earlier.exists());
        let exported = dir.join("agamemlock-exchange.agasec");
        write_bytes_to(&exported, &vault).unwrap();
        assert!(exported.exists());
        for path in [dir.join(VAULT_FILE), earlier, exported] {
            std::fs::remove_file(path).unwrap();
        }

        begin_vault_destruction();

        for refused in [
            atomic_write(&dir, &vault),
            write_vault_bytes(&vault),
            copy_to_unclaimed_name(&dir.join(VAULT_FILE), &dir.join("safety.agamemlock"))
                .map(|_| ()),
            write_bytes_to(&dir.join("agamemlock-exchange.agasec"), &vault),
        ] {
            assert_eq!(
                refused.unwrap_err(),
                ERR_VAULT_DESTROYED,
                "a write into a destroyed vault directory was not refused"
            );
        }
        // Not even the temp file, which between the fsync and the rename is a
        // complete vault of its own.
        let left: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().collect();
        assert!(left.is_empty(), "the refused writes left {left:?}");

        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    /// `BUG-22`: the vault in use is never a destination for a backup or an
    /// export, under its own name or another name for the same file, and a
    /// refusal leaves no temp file. Any other name beside it is still allowed.
    #[test]
    fn write_bytes_to_refuses_the_live_vault() {
        let dir = crate::platform::redirect_vault_dir("write_bytes_to_live_vault");
        let vault = gate_vault();
        atomic_write(&dir, &vault).unwrap();
        let live = dir.join(VAULT_FILE);
        let other_name = dir.join("linked.agamemlock");
        std::fs::hard_link(&live, &other_name).unwrap();

        for dest in [&live, &dir.join(".").join(VAULT_FILE), &other_name] {
            assert_eq!(
                write_bytes_to(dest, b"not a vault").unwrap_err(),
                ERR_DESTINATION_IS_THE_VAULT,
                "{}",
                dest.display()
            );
        }
        assert_eq!(std::fs::read(&live).unwrap(), vault);
        assert!(!dir.join(VAULT_TMP).exists());

        write_bytes_to(&dir.join("backup.agamemlock"), b"a backup").unwrap();
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    /// The gate is keyed by directory, so arming it for one vault directory
    /// leaves every other one alone.
    ///
    /// Not a convenience: it is what makes the test above safe to run beside
    /// the rest of the suite in the same process, without the gate ever
    /// needing a way to be disarmed. See [`begin_vault_destruction`].
    #[test]
    fn arming_one_vault_directory_does_not_close_another() {
        let armed = crate::platform::redirect_vault_dir("gate_keyed_armed");
        begin_vault_destruction();
        assert!(vault_dir_destroyed(&armed));

        let other = tmp_dir("gate_keyed_other");
        assert!(!vault_dir_destroyed(&other));
        atomic_write(&other, &gate_vault()).expect("another directory is untouched");
        assert!(other.join(VAULT_FILE).exists());

        let _ = std::fs::remove_dir_all(&other);
        let _ = std::fs::remove_dir_all(armed.parent().unwrap());
    }

    /// A directory reached by another spelling is the same directory.
    ///
    /// The one path a user can write themselves is a vault backup's
    /// destination, and a picker can hand back the vault directory by a route
    /// that is not byte-for-byte the one `vault_dir` returns.
    #[test]
    fn the_gate_recognises_the_same_directory_under_another_spelling() {
        let dir = crate::platform::redirect_vault_dir("gate_spelling");
        begin_vault_destruction();

        let roundabout = dir.join("..").join(dir.file_name().unwrap());
        assert_ne!(roundabout, dir);
        assert!(
            vault_dir_destroyed(&roundabout),
            "the same directory by another route was not recognised"
        );

        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    /// The undo: a complete vault that reached the filesystem is scrubbed and
    /// removed, not merely unlinked.
    ///
    /// This is the half of the gate a flag cannot do. A write already inside
    /// the filesystem call when the wipe armed the gate has nothing to refuse,
    /// so the writer undoes it when the call returns.
    #[test]
    fn a_write_that_got_through_is_scrubbed_and_removed() {
        let dir = tmp_dir("gate_undo");
        let path = dir.join(VAULT_FILE);
        std::fs::write(&path, gate_vault()).unwrap();
        assert_eq!(
            expect_real(decode_vault(PASS, &std::fs::read(&path).unwrap()))
                .notes
                .len(),
            2
        );

        scrub_and_remove(&path);

        assert!(!path.exists(), "the undo left the file behind");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `R-05` — the directory sync **succeeds** on the platform running this.
    ///
    /// The companion to the ordering pin below, and it exists because that one
    /// cannot answer the question that matters. A refused directory sync is
    /// deliberately non-fatal: by the time it runs the rename has succeeded and
    /// the vault is at its name, so failing the save there would tell the user
    /// their work did not land when it did. The consequence is that a platform
    /// which refuses the sync outright produces an `eprintln!` and a **green**
    /// test suite — and `cargo test` captures the output of passing tests, so on
    /// CI that line is not even printed. R-05 would be silently not holding.
    ///
    /// This asserts the call returns `Ok`, which turns that invisible condition
    /// into a failing check. It is the only way the guarantee gets observed on
    /// Windows at all: `FlushFileBuffers` — what `sync_all` calls there — needs
    /// write access to its handle, and whether it accepts a *directory* handle
    /// opened with `FILE_FLAG_BACKUP_SEMANTICS` cannot be established from a
    /// Linux container. If this ever goes red on `windows-latest`, the fix is not
    /// to delete it: it is to narrow the claim in this module's header and in
    /// ARCHITECTURE.md §7.3 to what the platform actually provides.
    ///
    /// It does **not** prove durability. No test can: `fsync` returning says
    /// nothing a later read can distinguish, and the FAT32 power-loss case stays
    /// out of reach (§15). What it proves is that the call this product relies on
    /// is accepted rather than refused.
    #[test]
    fn the_directory_sync_succeeds_on_this_platform() {
        let dir = tmp_dir("directory_sync");

        // An empty directory, and one that has just had a rename made in it —
        // the state the production call is always made in.
        assert!(
            sync_directory(&dir).is_ok(),
            "R-05: the directory sync was refused on an empty directory"
        );
        atomic_write(&dir, &gate_vault()).expect("a save into the scratch directory");
        let synced = sync_directory(&dir);
        assert!(
            synced.is_ok(),
            "R-05: the directory sync was refused after a rename, so the \
             atomicity claim in this module's header and in ARCHITECTURE.md \
             §7.3 does not hold on this platform and must be narrowed rather \
             than this test deleted: {synced:?}"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The undo stands **after** the rename, not only before it, and the
    /// refusal before the rename takes the temp file with it.
    ///
    /// Read off the source, because the interleaving it exists for — the gate
    /// armed while `rename` is running — cannot be forced from a test without
    /// a hook inside `atomic_write`. What can be pinned is that the check is
    /// there and in the right place; that it destroys what it finds is the
    /// test above.
    ///
    /// `R-05` is pinned here too, on the same reading: the directory fsync must
    /// stand **after** the rename, because a directory synced before the rename
    /// synced the wrong state. There is no way to observe the sync itself from a
    /// test — `fsync` returning says nothing a later read can distinguish — so
    /// what is asserted is that the call is made and where it is. This is the
    /// gap the plan recorded as "no test for the directory fsync".
    #[test]
    fn atomic_write_checks_the_gate_on_both_sides_of_the_rename() {
        let source = include_str!("storage.rs");
        let lines: Vec<&str> = source.lines().collect();
        let start = lines
            .iter()
            .position(|l| l.starts_with("pub fn atomic_write("))
            .expect("atomic_write must exist");
        let len = lines[start..].iter().position(|l| *l == "}").unwrap();
        let body = &lines[start..start + len];
        let at = |needle: &str| {
            body.iter()
                .position(|l| l.contains(needle) && !l.trim_start().starts_with("//"))
                .unwrap_or_else(|| panic!("atomic_write no longer contains {needle:?}"))
        };
        let before_tmp = at("refuse_if_destroyed(dir)?;");
        let open_tmp = at(".open(&tmp_path)");
        let before_rename = at("if let Err(refused) = refuse_if_destroyed(dir)");
        let rename = at("rename_into_place(&tmp_path, &vault_path)");
        let dir_sync = at("sync_directory(dir)");
        let undo = at("if vault_dir_destroyed(dir)");
        assert!(
            before_tmp < open_tmp,
            "the temp file is created before the gate is consulted"
        );
        assert!(
            before_rename < rename,
            "the rename happens before the gate is consulted"
        );
        assert!(rename < undo, "the undo must follow the rename");
        // `R-05`: the directory fsync is what makes the rename durable rather
        // than merely visible, so it has to be after the rename it is about.
        assert!(
            rename < dir_sync,
            "R-05: the directory is synced before the rename it is supposed to make durable"
        );
        // The refusal before the rename must not leave the temp file, which
        // holds the same complete vault.
        assert!(
            body[before_rename..rename]
                .iter()
                .any(|l| l.contains("scrub_and_remove(&tmp_path)")),
            "a refusal before the rename leaves a complete vault at the temp path"
        );
    }

    /// While no wipe has been confirmed the gate is one atomic load and
    /// nothing else: it returns before the lock, and it never reaches
    /// `same_directory` and the `canonicalize` inside it.
    ///
    /// Asserted from the shape of the code, and deliberately not from a
    /// stopwatch. Two reasons, and the second is the one that matters. A
    /// wall-clock assertion on a shared CI runner is a flake generator, which
    /// is `measure_save_latency`'s stated policy for saves. And a timing loop
    /// here would not be measuring the ordinary path at all: `ANY_DESTROYED`
    /// is process-wide, the gate tests above arm it for their own directories,
    /// and once any test has, every later check in the binary falls through to
    /// the lock and to `canonicalize` — which is correct, and is nothing like
    /// production, where the one directory that is ever armed belongs to a
    /// wipe that exits milliseconds later. So the loop at the end runs only
    /// when nothing has armed the gate yet — measuring the ordinary path or
    /// saying it could not — and nothing is asserted about what it prints.
    #[test]
    fn the_gate_costs_nothing_while_no_wipe_has_begun() {
        /// How many checks the number below is averaged over.
        const ROUNDS: u32 = 100_000;

        let source = include_str!("storage.rs");
        let lines: Vec<&str> = source.lines().collect();
        let start = lines
            .iter()
            .position(|l| l.starts_with("pub fn vault_dir_destroyed("))
            .expect("vault_dir_destroyed must exist");
        let len = lines[start..].iter().position(|l| *l == "}").unwrap();
        let body = &lines[start..start + len];
        let at = |needle: &str| {
            body.iter()
                .position(|l| l.contains(needle) && !l.trim_start().starts_with("//"))
                .unwrap_or_else(|| panic!("vault_dir_destroyed no longer contains {needle:?}"))
        };
        assert!(
            at("ANY_DESTROYED.load(") < at("return false;"),
            "the ordinary path must return on the atomic alone"
        );
        assert!(
            at("return false;") < at("DESTROYED_DIRS"),
            "the ordinary path must not reach the lock"
        );
        assert!(
            !body.iter().any(|l| l.contains("canonicalize")),
            "the ordinary path must not reach the filesystem"
        );

        // Reported, never asserted — and only when this run has an unarmed
        // gate to report on, which depends on whether one of the tests above
        // has run yet.
        if ANY_DESTROYED.load(std::sync::atomic::Ordering::Acquire) {
            eprintln!(
                "[g01] the gate was already armed for another test's directory; \
                 the unarmed cost is not measured in this run"
            );
            return;
        }
        let dir = tmp_dir("gate_cost");
        let started = std::time::Instant::now();
        for _ in 0..ROUNDS {
            std::hint::black_box(vault_dir_destroyed(std::hint::black_box(&dir)));
        }
        eprintln!(
            "[g01] the gate, unarmed: {:?} per check over {ROUNDS} rounds",
            started.elapsed() / ROUNDS
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ── The 2026-12-01 review (`BUG-`/`OPT-` IDs) ──────────────────────────────

    /// The body of the production function whose definition line starts with
    /// `signature`, up to the first line that is a lone `}`. Lines, never a
    /// newline needle, so a CRLF checkout reads the same (ARCHITECTURE.md §15).
    fn production_fn_body(signature: &str) -> Vec<&'static str> {
        let lines: Vec<&'static str> = include_str!("storage.rs").lines().collect();
        let start = lines
            .iter()
            .position(|l| l.starts_with(signature))
            .unwrap_or_else(|| panic!("{signature:?} must exist in vault/storage.rs"));
        let len = lines[start..]
            .iter()
            .position(|l| *l == "}")
            .unwrap_or_else(|| panic!("{signature:?} must end"));
        lines[start..start + len]
            .iter()
            .copied()
            .filter(|l| !l.trim_start().starts_with("//"))
            .collect()
    }

    /// `BUG-05` — a seal that fails deletes the key it may have created.
    ///
    /// `tpm::seal_supplement` creates and finalises a persisted NCrypt key
    /// before it encrypts the supplement, so a failure after that point leaves
    /// a key nothing references. The encode-failure branch already deleted the
    /// key; the seal-failure branch returned without doing so. No seal can run
    /// on this platform (ARCHITECTURE.md §15), so the branch is read off the
    /// source: between the `Err` arm of the seal and its `return`, the key is
    /// deleted.
    #[test]
    fn bug_05_a_failed_seal_deletes_the_key_it_may_have_created() {
        let body = production_fn_body("pub fn enable_tpm_on_vault(");
        let seal = body
            .iter()
            .position(|l| l.contains("tpm::seal_supplement(&key_name, &supplement)"))
            .expect("BUG-05: enable_tpm_on_vault no longer seals through tpm::seal_supplement");
        let err_arm = seal
            + body[seal..]
                .iter()
                .position(|l| l.trim_start().starts_with("Err(e) =>"))
                .expect("BUG-05: the seal's failure arm is gone");
        let ret = err_arm
            + body[err_arm..]
                .iter()
                .position(|l| l.contains("return Err("))
                .expect("BUG-05: the seal's failure arm no longer returns");
        assert!(
            body[err_arm..ret]
                .iter()
                .any(|l| l.contains("tpm::delete_tpm_key(&key_name)")),
            "BUG-05: a failed seal returns without deleting the key \
             `seal_supplement` may already have created and finalised"
        );
    }

    /// `BUG-04` — a temp write that fails leaves no temp file behind.
    ///
    /// The failure is arranged without filling a disk: `vault.agamemlock.tmp`
    /// is a symbolic link to `/dev/full`, so `atomic_write` opens the device,
    /// and its `write_all` fails with `ENOSPC` exactly as a full volume would
    /// make it fail. Before the fix the function returned that error and left
    /// the name in the directory; the live vault, which the failed write never
    /// reaches, must be byte for byte what it was.
    ///
    /// Linux only, because `/dev/full` is. The hand-run Windows full-disk
    /// check (`stress::hostile_fs`) exercises the same branch on a real
    /// volume.
    #[cfg(target_os = "linux")]
    #[test]
    fn bug_04_a_failed_temp_write_leaves_no_temp_file() {
        let dir = std::env::temp_dir().join(format!("agamemlock_bug_04_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let live = encode_vault_with_password(PASS, &sample_payload(), &opts_plain()).unwrap();
        std::fs::write(dir.join(VAULT_FILE), &live).unwrap();
        std::os::unix::fs::symlink("/dev/full", dir.join(VAULT_TMP)).unwrap();

        let result = atomic_write(&dir, &live);

        assert!(
            result
                .as_ref()
                .is_err_and(|e| e.contains("cannot write temp file")),
            "the arrangement did not hold: the write to /dev/full did not fail \
             as a full disk does ({result:?})"
        );
        assert!(
            std::fs::symlink_metadata(dir.join(VAULT_TMP)).is_err(),
            "BUG-04: a temp write that failed left {VAULT_TMP} in the vault directory"
        );
        assert_eq!(
            std::fs::read(dir.join(VAULT_FILE)).unwrap(),
            live,
            "the live vault changed although the write never reached it"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `BUG-01` — no production code hands a path to an ANSI (`…A`) Win32 file
    /// API.
    ///
    /// `acquire_vault_file_lock` called `CreateFileA` with UTF-8 bytes; the `A`
    /// entry points read their argument in the ANSI code page, so on a vault
    /// path with any non-ASCII character the lock was silently never taken.
    /// The executable declares no UTF-8 `activeCodePage`, so no `A` call taking
    /// a path is safe in this program. Every production file under `src/` is
    /// read — the shapes below are the Win32 functions that take a path — and
    /// a hit fails here before it fails on somebody's Cyrillic user name. The
    /// half that executes is
    /// `bug_01_the_vault_file_lock_is_taken_on_a_non_ascii_path`, on Windows.
    #[test]
    fn bug_01_no_production_code_calls_an_ansi_file_api() {
        const ANSI_PATH_APIS: [&str; 10] = [
            "CreateFileA",
            "DeleteFileA",
            "MoveFileA",
            "MoveFileExA",
            "CopyFileA",
            "GetFileAttributesA",
            "SetFileAttributesA",
            "FindFirstFileA",
            "CreateDirectoryA",
            "RemoveDirectoryA",
        ];
        fn rust_files(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            for entry in std::fs::read_dir(dir).unwrap().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    rust_files(&path, out);
                } else if path.extension().is_some_and(|e| e == "rs") {
                    out.push(path);
                }
            }
        }
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = Vec::new();
        rust_files(&src, &mut files);
        assert!(files.len() > 20, "the scan is not reading src/: {files:?}");
        let mut hits = Vec::new();
        for file in &files {
            let text = std::fs::read_to_string(file).unwrap();
            for line in text.lines().take_while(|l| l.trim() != "mod tests {") {
                let code = line.trim_start();
                if code.starts_with("//") {
                    continue;
                }
                for api in ANSI_PATH_APIS {
                    if code.contains(api) {
                        hits.push(format!("{}: {code}", file.display()));
                    }
                }
            }
        }
        assert!(
            hits.is_empty(),
            "BUG-01: production code calls an ANSI Win32 file API, which reads its \
             path in the ANSI code page and fails on a non-ASCII vault path: {hits:#?}"
        );
    }

    /// `BUG-01` — the vault file lock is taken when the vault directory's path
    /// is not ASCII, and it does what it is for: the file cannot be deleted
    /// while the handle is open.
    ///
    /// Windows only, so it executes on `windows-latest` and nowhere here. The
    /// directory name carries Cyrillic and a Latin letter outside ASCII, the
    /// shape of a profile path under a Ukrainian user name.
    #[cfg(target_os = "windows")]
    #[test]
    fn bug_01_the_vault_file_lock_is_taken_on_a_non_ascii_path() {
        let dir = crate::platform::redirect_vault_dir("bug_01_Роман_ü");
        assert!(dir.to_string_lossy().contains("Роман"));
        let live = encode_vault_with_password(PASS, &sample_payload(), &opts_plain()).unwrap();
        std::fs::write(dir.join(VAULT_FILE), &live).unwrap();

        let lock = acquire_vault_file_lock();
        assert!(
            lock.is_some(),
            "BUG-01: the vault file lock was not taken on a non-ASCII path"
        );
        assert!(
            std::fs::remove_file(dir.join(VAULT_FILE)).is_err(),
            "the lock was taken but does not block deletion"
        );
        drop(lock);
        std::fs::remove_file(dir.join(VAULT_FILE)).expect("deletable once released");
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }
}
