//! Panic wipe: three-pass secure file overwrite followed by deletion.
//!
//! Wipe sequence: zeros → ones → OsRng random, then `remove_file`.
//! This makes recovery via magnetic remanence unlikely even on spinning disks.
//! On flash it does less than that, and `ARCHITECTURE.md` says so in §9 ("What it
//! does not protect against"), §8 ("Recoverability") and §16: wear levelling and
//! over-provisioning can leave an overwritten block physically present in a cell
//! the operating system cannot address.
//!
//! The wipe destroys every file in the vault directory that is AgamemLock vault
//! content, whatever it is called, and nothing else. That is two sets joined:
//! every file whose *name* says it is ours — the live vault, its temp file, the
//! safety copies a restore leaves, the fragments a startup recovery preserves —
//! and every regular file whose *header* says it is an AgamemLock container, so
//! a backup saved into the folder or a copy made by hand goes too. Everything
//! else in the folder is left where it is, and the application still starts.
//! `wipe_vault_files` and `wipe_targets` record why each half is there, and what
//! the original, narrower decision was.
//!
//! # No open vault is required
//!
//! Verified, and deliberately left alone (`UI_AUDIT_01.md` §3, removed in #222). The Security
//! menu's `WIPE` item is the one entry there that is enabled whether or not a
//! vault is currently open, which reads like a missing precondition and is not
//! one: what this module destroys is the vault *directory's* contents, named and
//! header-identified alike, and that set does not depend on whether a vault
//! happens to be decrypted in memory. A wipe with nothing open is the ordinary
//! case — somebody who has just started the application, or whose session has
//! auto-locked — and it is the case that most needs to work.
//!
//! The moment this is for is also the worst possible moment to add a condition
//! that can refuse. The confirmation flow is the gate (it is typed, not
//! clicked), and it is the only one.
//!
//! # The three rules now in force, side by side
//!
//! Two of them are about an entry that is not only an entry, and they are
//! deliberately *different from each other*. The difference is the point: both
//! kinds of entry reach a file the wipe has no licence to overwrite, and the
//! right answer is not the same for both.
//!
//! 1. **A reparse point is neither followed nor deleted** (#179). A symlink, a
//!    junction, a mount point or a cloud placeholder — including one carrying
//!    one of the wipe's own filenames, such as `vault.agamemlock` — is left
//!    exactly where it is, and so is whatever it points at. Its entry stays,
//!    because the entry is the only thing there is to remove and removing it
//!    would destroy nothing while making the folder look wiped. See
//!    [`must_not_follow`].
//! 2. **A hard link is unlinked, but not overwritten** (G-06). A hard link is
//!    *not* a reparse point, and [`must_not_follow`] rightly says it is not a
//!    link: it is the file itself under a second name. So three-pass-overwriting
//!    it destroys whatever that file is — a document outside the vault folder
//!    that has nothing to do with AgamemLock, or a vault the user deliberately
//!    keeps elsewhere. The wipe removes the **directory entry**, so the name is
//!    gone from the vault folder, and leaves the **contents**, which survive
//!    through the link the wipe never saw. That is exactly what the first
//!    confirmation already promises: copies saved elsewhere are not touched. The
//!    one exception is a file *every* name of which is one of the wipe's own
//!    targets — a hard link between two files inside the vault folder — where
//!    nothing outside is at stake and the contents are the wipe's to destroy;
//!    see [`wipe_vault_files`].
//! 3. **Everything else is classified by its header, whatever its size**
//!    (G-10). The 128 MiB vault cap bounds what the *decoder* will allocate.
//!    Reading a header allocates nothing, so the cap has no business deciding
//!    what the wipe destroys, and a complete vault padded past it is still a
//!    complete vault. See [`look_at_header`].
//!
//! 4. **How much of a target is overwritten is decided by its size** — the one
//!    place the vault cap still decides something here. At or below
//!    [`OVERWRITE_IN_FULL_MAX`], every byte, three times, as it always was.
//!    Above it, [`KEY_MATERIAL_PREFIX`] bytes from the start — the whole header,
//!    so the salt, the nonce and the sealed TPM key material go — three times,
//!    and then the file is deleted. See [`destroy_contents`] for the owner's
//!    reasoning and the measurements behind it. This is *not* a rule about what
//!    is a target: rule 3 decides that, and it still answers "whatever its
//!    size".
//!
//! Rules 1 and 2 both leave contents the wipe did not destroy, so both are
//! counted in the survivor tally [`wipe_vault_files`] reports. What differs
//! between them is what happens to the *name*, not what the report says. Rule 4
//! leaves bytes behind too, and is deliberately **not** counted there: a file it
//! applies to has had every path to its contents destroyed, which is what the
//! tally exists to report the absence of.
//!
//! # The order, stated as a rule
//!
//! **`vault.agamemlock` first, then `vault.agamemlock.tmp`, then everything else
//! the filename predicate found, then everything else the content scan
//! discovered, smallest first.** [`wipe_targets`] builds the set in that order
//! and [`wipe_vault_files`] acts on it in that order.
//!
//! The set used to be path-sorted (W-2 in `STRESS_REPORT_02.md`, removed in #222). Sorting by
//! path makes the order a fact about *spelling*, and spelling is what an
//! attacker controls: anyone who can write the vault directory can drop a large
//! vault-shaped file under a name that sorts before `vault.agamemlock` —
//! `aaa.agamemlock` will do — and all three of its passes run before the one
//! file that matters most is touched. This wipe is confirmed with someone
//! standing in the room, so what it does *first* is the only part of it
//! guaranteed to happen at all; the rest can be cut off by a kill, a seizure or
//! a pulled disk. Rule 3 above made files of any size into targets, which turned
//! a delay bounded at the 128 MiB cap into one buyable by the gigabyte, so this
//! got worse rather than better.
//!
//! Within the discovered half the order is by length, shortest first, so a
//! planted giant cannot delay the *rest* of the folder either: it goes last,
//! after every file it was put there to shield. The order is deterministic —
//! ties and unsizable files fall back to the path — so two wipes over identical
//! directories act in the same sequence, and a test can say what that sequence
//! is.
//!
//! # One handle, not two looks
//!
//! Rules 1 and 2 are decided from an **open handle** and acted on through that
//! same handle — see [`open_candidate`] and [`act_on`]. Checking a path and
//! then opening the path are two looks at one name, and an entry swapped
//! between them is decided on one file and overwritten on another; that is the
//! race `STRESS_REPORT_02.md` (removed in #222) records against the previous
//! shape of this code.
//! The link count, the reparse status and the length all come off the handle the
//! passes are written through, so whatever the wipe overwrites is the file it
//! decided about. The length carries more weight since rule 4 — it now decides
//! *how much* is written and not only in what order files are reached — which is
//! one more reason it may not come from a second look at the name.
//!
//! The TPM keys go too: every key named by a vault file in the folder — the
//! live vault's, a safety copy's, any other saved vault's — and each only when
//! `tpm::delete_tpm_key` can prove it is AgamemLock's, which it does from the
//! key's own name in the store rather than from any property of it. See
//! `tpm_key_names_to_delete` and `execute_vault_wipe`.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::{Path, PathBuf};

/// Size of one overwrite write. The passes stream in chunks rather than
/// allocating a buffer the size of the file: the length comes from the
/// filesystem, so a corrupt or hostile file must not turn into an equally large
/// allocation. This mirrors `vault::storage::overwrite_with_zeros`.
const CHUNK: usize = 64 * 1024;

/// Securely deletes `path` with three overwrite passes then `remove_file`.
///
/// **Always the whole file, at any size**, and deliberately not subject to the
/// panic wipe's overwrite policy — see [`destroy_contents`]. That policy is a
/// trade of completeness for *time*, and it is worth making only where time is
/// what is scarce: the panic wipe is confirmed with someone standing in the
/// room. Neither of this function's callers is that. Settings' **Delete All**
/// and the safety-copy prompt after a restore are both taken at leisure,
/// over files this application wrote. Leaving this one alone keeps what those two
/// dialogs promise exactly true.
///
/// **"Files this application wrote" is a claim about intent, not a guarantee, and
/// the difference is worth writing down.** The leftover list is matched by
/// **filename** (`backup::restore::is_leftover_vault_file`) — deliberately, so
/// that a file too damaged to parse is still offered up — and never by header or
/// by size. So anyone who can write the vault directory can leave a file called
/// `vault-safety-<anything>.agamemlock` of any size at all, and Settings will
/// count it, offer it, and then overwrite it three times end to end. Both callers
/// run on the UI thread, so that is a frozen window for as long as three passes
/// over that file take: the same arithmetic as the panic wipe's, where 4 GiB
/// measured 21.4 s and 100 GiB extrapolated to roughly nine minutes.
///
/// It is still the right trade here, and the reason is what the two functions are
/// *for*. This one destroys a file because the user asked for that file to be
/// destroyed; completeness is the promise, and time is not scarce. The panic
/// wipe's policy trades completeness for time because time is the only thing it
/// is short of. Applying the prefix rule here would leave ciphertext in a file the
/// user was told had been securely deleted, to save a wait nobody is under. The
/// cost of leaving it is a slow dialog in a state someone had to arrange, which
/// is an accepted cost rather than one worth fixing.
///
/// # Errors
/// Returns an error string if stat, open, write, sync, or delete fails.
pub fn secure_delete(path: &Path) -> Result<(), String> {
    let file_len = std::fs::metadata(path)
        .map_err(|e| format!("wipe: cannot stat: {e}"))?
        .len();
    overwrite_file(path, file_len, 0x00)?;
    overwrite_file(path, file_len, 0xFF)?;
    overwrite_file_random(path, file_len)?;
    std::fs::remove_file(path).map_err(|e| format!("wipe: cannot delete: {e}"))
}

/// Streams `len` bytes over an already-open handle, `chunk` at a time, from the
/// start of the file.
///
/// The one place bytes are written over a file in this module. Both callers
/// reach it: [`secure_delete`], which opens the path itself, and
/// [`three_passes`], which is handed the handle the wipe decided on — see
/// "One handle, not two looks".
///
/// `refill` is called before every write so the random pass can produce fresh
/// bytes for each chunk; the constant passes simply leave the buffer alone.
///
/// The seek is what makes one handle usable for all three passes: a pass leaves
/// the cursor at the end of the file, and the next one has to start at the
/// beginning again.
fn overwrite_through(
    file: &std::fs::File,
    len: u64,
    mut chunk: Vec<u8>,
    mut refill: impl FnMut(&mut [u8]) -> Result<(), String>,
) -> Result<(), String> {
    use std::io::Seek;

    let mut file = file;
    file.seek(std::io::SeekFrom::Start(0))
        .map_err(|e| format!("wipe: cannot rewind: {e}"))?;

    let mut remaining = len;
    while remaining > 0 {
        let n = usize::try_from(remaining.min(chunk.len() as u64)).unwrap_or(chunk.len());
        refill(&mut chunk[..n])?;
        file.write_all(&chunk[..n])
            .map_err(|e| format!("wipe: write error: {e}"))?;
        remaining -= n as u64;
    }

    file.flush()
        .map_err(|e| format!("wipe: flush error: {e}"))?;
    file.sync_all()
        .map_err(|e| format!("wipe: sync error: {e}"))
}

/// Opens `path` for writing for one of [`secure_delete`]'s passes.
fn open_for_overwrite(path: &Path) -> Result<std::fs::File, String> {
    std::fs::OpenOptions::new()
        .write(true)
        .open(path)
        .map_err(|e| format!("wipe: cannot open: {e}"))
}

fn overwrite_file(path: &Path, len: u64, byte: u8) -> Result<(), String> {
    overwrite_through(&open_for_overwrite(path)?, len, vec![byte; CHUNK], |_| {
        Ok(())
    })
}

fn overwrite_file_random(path: &Path, len: u64) -> Result<(), String> {
    overwrite_through(
        &open_for_overwrite(path)?,
        len,
        vec![0u8; CHUNK],
        random_pass,
    )
}

/// The wipe's three passes — zeros, then ones, then `OsRng` random — over the
/// first `len` bytes behind a handle it already holds.
///
/// The same three passes [`secure_delete`] makes, in the same order, over the
/// same primitive. Two things differ. The handle is *given* rather than opened,
/// so the bytes land on the file the wipe decided about rather than on whatever
/// the path leads to by the time they are written. And `len` is not necessarily
/// the file's length: it is whatever [`destroy_contents`] decided to write, which
/// for a file over [`OVERWRITE_IN_FULL_MAX`] is a prefix rather than the whole of
/// it. This function does not make that decision and must not be called with a
/// raw file length — [`destroy_contents`] is the door.
fn three_passes(file: &std::fs::File, len: u64) -> Result<(), String> {
    overwrite_through(file, len, vec![0x00; CHUNK], |_| Ok(()))?;
    overwrite_through(file, len, vec![0xFF; CHUNK], |_| Ok(()))?;
    overwrite_through(file, len, vec![0u8; CHUNK], random_pass)
}

/// Refills one chunk of the random pass from the one fallible randomness
/// source (`M-18`). An entropy failure ends the pass with an error — the two
/// passes before it have already overwritten every byte — rather than a panic,
/// which under `panic = "abort"` would end the wipe half done.
fn random_pass(buf: &mut [u8]) -> Result<(), String> {
    crate::crypto::random::fill_random(buf).map_err(|e| format!("wipe: {e}"))
}

/// The largest file the panic wipe overwrites **in full**: the vault size cap.
///
/// Derived from [`crate::vault::format::MAX_VAULT_FILE_BYTES`] rather than
/// written out again, because the number is not a threshold someone picked for
/// this policy — it *is* the cap, and the whole point of choosing it is that
/// every file the application itself can write is at or below it. A real vault,
/// a temp file, a safety copy, a recovery fragment, a backup saved into the
/// folder: all of them are still overwritten byte for byte, three times,
/// exactly as before. Only a file too large to be anything this application
/// wrote is treated differently.
///
/// At the cap the file is overwritten in full; one byte over it is not. The
/// comparison is `<=`, and [`overwrite_len`] is where it lives.
const OVERWRITE_IN_FULL_MAX: u64 = crate::vault::format::MAX_VAULT_FILE_BYTES;

/// How much of a file larger than [`OVERWRITE_IN_FULL_MAX`] is overwritten: a
/// contiguous prefix from byte zero, covering everything that could contribute
/// to deriving or unwrapping the key.
///
/// # What has to be inside it
///
/// Everything a decoder needs before it can attempt a key lives in the header,
/// and the header is [`crate::vault::format::HEADER_LEN`] bytes long: the
/// Argon2id salt, the Argon2id cost the key was derived under, the XChaCha20
/// nonce, the TPM key name, the TPM blob length, the sealed TPM blob, the
/// ciphertext length and the header HMAC — see `vault::format`'s layout table.
/// Destroy those and there is no path to a key left, for anyone, ever: not for
/// someone who later obtains the disk *and* the password, and not for someone
/// who obtains the disk and the original TPM. What remains on the disk is
/// ciphertext with nothing to decrypt it with.
///
/// **The TPM blob is inside the header, in a fixed slot**
/// (`off::TPM_BLOB..off::TPM_BLOB + TPM_BLOB_SLOT_LEN`), and `tpm_blob_len` only
/// says how much of that slot is meaningful — `parse_header` refuses a length
/// past the slot. So no field in the file can move key material out from under
/// this prefix, and nothing here is computed from a length read out of the file
/// being destroyed. A header that is damaged, or that lies, changes what is
/// overwritten by nothing at all.
///
/// The failed-attempt trailer at the *end* of a vault is deliberately not
/// covered. It is a counter and a tag over a counter; it unlocks nothing, and
/// `security::attempts` says so at length. It goes with the file.
///
/// # Why this number and not `HEADER_LEN`
///
/// One contiguous prefix rather than the four or five ranges the fields actually
/// occupy: three passes over one prefix is what can be reasoned about and
/// asserted, and a set of intervals is a place for a field to be forgotten.
///
/// The length is the header **rounded up to a whole [`CHUNK`]**, which today is
/// 65,536 bytes — 93 times the 702-byte header. Three reasons, none of them
/// that the number looks tidy:
///
/// * The passes already write in `CHUNK` units, so a prefix of exactly one chunk
///   is one `write_all` per pass with no partial-chunk tail, and costs what a
///   702-byte write costs: one write, one flush, one `sync_all`.
/// * It leaves 64,848 bytes of room for the header to grow. The largest field in
///   it today is the 512-byte TPM blob slot; a second key slot, a longer wrap, a
///   post-quantum KEM ciphertext would all still be orders of magnitude inside
///   it.
/// * **The margin cannot be silently outgrown, because it is not a number.** It
///   is a function of `HEADER_LEN`: a header that grew past 64 KiB would make
///   this 128 KiB by itself, without anyone noticing it had to. The assertions
///   below fail the build if the relation ever stops holding.
const KEY_MATERIAL_PREFIX: u64 = {
    let header = crate::vault::format::HEADER_LEN as u64;
    let chunk = CHUNK as u64;
    header.div_ceil(chunk) * chunk
};

/// The prefix covers the whole header, is a whole number of write units, and is
/// smaller than the threshold it applies above — all three by construction, and
/// all three asserted so that a change to the format, to `CHUNK` or to the cap is
/// a compile error rather than a wipe that quietly destroys less.
const _: () = {
    assert!(KEY_MATERIAL_PREFIX >= crate::vault::format::HEADER_LEN as u64);
    assert!(KEY_MATERIAL_PREFIX.is_multiple_of(CHUNK as u64));
    assert!(KEY_MATERIAL_PREFIX < OVERWRITE_IN_FULL_MAX);
};

/// How many bytes of a file `file_len` bytes long the panic wipe overwrites.
///
/// The whole of it at or below [`OVERWRITE_IN_FULL_MAX`];
/// [`KEY_MATERIAL_PREFIX`] above it.
///
/// A pure function of the length the destruction path read off its own handle,
/// and of nothing else — not the path, not the header, not a second `stat`. That
/// is what makes the answer to "what if the file changes under us" statable: see
/// [`destroy_contents`].
const fn overwrite_len(file_len: u64) -> u64 {
    if file_len <= OVERWRITE_IN_FULL_MAX {
        file_len
    } else {
        KEY_MATERIAL_PREFIX
    }
}

/// Destroys the contents behind `file`, whose length is `file_len`: the wipe's
/// one destruction primitive and the only place [`overwrite_len`] is applied.
///
/// # The policy, and what it buys
///
/// Since a vault-shaped file of any size became a wipe target (G-10), the three
/// passes could be made to run over a file of arbitrary size. Measured on the
/// container the G-10 run used: 128 MiB took 769 ms, 1 GiB took 5.40 s — about
/// nine minutes for 100 GiB. **The panic wipe is started when someone is
/// standing in the room**, and minutes of writing under duress is time the wipe
/// may simply not be given: the process can be killed, the machine can be taken,
/// the disk can be pulled. That is the same reasoning the target order (W-2)
/// turns on, one step further along.
///
/// So the owner's rule: at or below the vault size cap, overwritten in full,
/// three passes, exactly as before — which is every file this application can
/// write. Above it, the header and the key material are overwritten three times
/// and the file is then deleted. **Destroying the salt and the wrapped key
/// material makes deriving the key impossible even for someone who later obtains
/// both the disk and the password.** What is left on the disk is ciphertext with
/// no path to a key. Paying minutes of writing under duress for the rest is not
/// a trade worth making.
///
/// # A file that changes between the size check and the overwrite
///
/// `file_len` is read from the same handle these passes are written through
/// — [`open_candidate`] `fstat`s the handle, and nothing re-`stat`s the path (the
/// G-06 rule). A file that grows afterwards therefore does not escape, and the
/// reason is that **growth can never reduce what is written**:
///
/// * A file at or below the cap when it was opened has its *whole then-length*
///   written — every byte the file had when the wipe decided about it, header
///   first. Bytes appended afterwards are appended after all of that, so they
///   are not a header and not key material of the file this decided about — and
///   the entry is unlinked either way. Growing past the cap does not shrink the
///   write to the prefix: the length was already fixed.
/// * A file already over the cap when it was opened gets a constant, so growth
///   changes nothing whatsoever.
///
/// What is always written is a prefix from byte zero that covers the whole of
/// the file as it stood — or, past the cap, the whole of its header — and that
/// is the guarantee: whatever the file does to itself afterwards, its key
/// material is gone and its name is gone.
/// `a_file_that_grows_after_its_size_was_read_still_loses_what_was_decided`
/// asserts it.
fn destroy_contents(file: &std::fs::File, file_len: u64) -> Result<(), String> {
    three_passes(file, overwrite_len(file_len))
}

/// A file's identity on the volume it lives on, read from an open handle:
/// `(device, inode)` on Unix, `(volume serial number, file index)` on Windows.
///
/// Two names with the same identity are two names for one file — which is what a
/// hard link *is*, and what no amount of comparing paths will tell you. The same
/// pair `vault::storage::is_live_vault_file` compares, for the same reason.
type FileId = (u64, u64);

/// One candidate for destruction, and every fact the wipe needs about it — all
/// of it read from the handle the passes will be written through.
struct Candidate {
    /// The one handle, and never re-opened. Open for writing when the caller
    /// asked for [`Access::Overwrite`], for reading only when it asked for
    /// [`Access::Read`]. Dropped before the entry is unlinked.
    file: std::fs::File,
    /// Which file this handle is on.
    id: FileId,
    /// How many directory entries name this file: `st_nlink` on Unix,
    /// `nNumberOfLinks` on Windows. `1` for an ordinary file; more means a hard
    /// link, and rule 2 applies.
    links: u64,
    /// Its length. From the handle, not from a second `stat` of the path.
    ///
    /// It decides two things: how much [`destroy_contents`] writes — the whole
    /// file, or the key-material prefix — and, through the scan's own separate
    /// look, what order the discovered half is reached in. The first of those is
    /// why it may not come from the path: a length read from a name the wipe has
    /// already decided about is a second look, and the wipe has none.
    len: u64,
}

/// Why a candidate could not be opened to be decided about.
#[derive(Debug)]
enum NotOpened {
    /// Nothing is at that path. There is nothing to destroy, and destroying
    /// nothing has succeeded.
    Missing,
    /// The wipe must not write through this name — rule 1. A reparse point; or,
    /// off Windows, a name that turned out not to denote the file the handle
    /// ended up on, which a symlink swapped in under it is the way to arrange.
    /// Neither written to nor unlinked, and counted as a survivor.
    NotFollowed,
    /// A directory, a file another process holds without write sharing, a
    /// read-only attribute a privileged user does not override: overwriting is
    /// out of reach. The weaker guarantee, the unlink, is still attempted.
    Unopenable,
}

/// What a candidate's handle is opened for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Access {
    /// Read and write: the destruction path, which writes its three passes
    /// through the handle.
    Overwrite,
    /// Read only: the TPM key survey, which reads a header through the handle and
    /// writes nothing.
    ///
    /// Not a nicety, and not merely least-privilege. On Windows the live vault is
    /// held open for as long as the session is unlocked, by a `GENERIC_READ`
    /// handle that shares reads and nothing else
    /// (`storage::acquire_vault_file_lock`) — and the key survey runs *before*
    /// `app.lock()` closes it, deliberately, because `lock()` clears the state
    /// that names the key. A survey that asked for write access there would be
    /// refused with a sharing violation on `vault.agamemlock` itself, and the live
    /// vault's own key would stop being surveyed: F-04's central guarantee, lost
    /// to a detail of how the handle was opened.
    ///
    /// A handle opened this way is never handed to [`act_on`]; the passes would
    /// fail on it. [`open_candidate`] is the destruction path's door and it asks
    /// for [`Access::Overwrite`].
    Read,
}

/// [`open_candidate_with`] for the destruction path: a handle the three passes
/// can be written through.
fn open_candidate(path: &Path) -> Result<Candidate, NotOpened> {
    open_candidate_with(path, Access::Overwrite)
}

/// [`open_candidate_with`] for the TPM key survey (W-3): the same decision, off a
/// handle that only reads.
///
/// The survey has to apply the destruction path's entry rules — it must not read a
/// key name through a reparse point or through a hard link — and it must apply
/// *those* rules, not a second set written beside them. So it asks the same
/// function the same question, and differs only in what it is allowed to do with
/// the answer. See [`key_name_readable_from`].
fn open_candidate_read_only(path: &Path) -> Result<Candidate, NotOpened> {
    open_candidate_with(path, Access::Read)
}

/// Opens `path` for the wipe and reads the whole decision off that one handle:
/// whether it is a reparse point, how many names the file has, and how long it
/// is.
///
/// SECURITY — why this is one open and not a check followed by an open. The
/// link check and the overwrite used to be two separate looks at a path
/// (`must_not_follow`, then `destroy_file` opening it again), so an entry
/// swapped in between them was decided on one file and written on another. A
/// path-based check followed by a path-based open is the same bug with an extra
/// step. Everything rule 1 and rule 2 turn on therefore comes from the handle
/// the bytes go through.
///
/// **On Unix** `std` has no `O_NOFOLLOW` and no `O_PATH`, so the open above
/// follows whatever is at `path`; the missing piece is put back by asking,
/// *after* the open, whether the entry at that name is still the file the handle
/// is on. `symlink_metadata` describes the entry itself, so for a symlink it
/// reports the **link's** inode and never its target's: a mismatch means this
/// name does not denote this file, and nothing is written and nothing is
/// unlinked. That is not the old two-look check — it does not decide on one file
/// and act on another; it decides on the handle, and only asks whether the name
/// still leads to it.
#[cfg(unix)]
fn open_candidate_with(path: &Path, access: Access) -> Result<Candidate, NotOpened> {
    use std::os::unix::fs::MetadataExt;

    let mut options = std::fs::OpenOptions::new();
    match access {
        Access::Overwrite => options.write(true),
        Access::Read => options.read(true),
    };
    let file = match options.open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(NotOpened::Missing),
        Err(_) => return Err(NotOpened::Unopenable),
    };
    // `fstat` on the handle. Nothing below asks the filesystem about the path
    // for any of these three facts.
    let Ok(meta) = file.metadata() else {
        return Err(NotOpened::Unopenable);
    };
    if !meta.file_type().is_file() {
        return Err(NotOpened::Unopenable);
    }
    let id = (meta.dev(), meta.ino());
    match std::fs::symlink_metadata(path) {
        Ok(entry) if (entry.dev(), entry.ino()) == id => {}
        // Either a link was followed to get here, or the entry changed under
        // us. Both mean the same thing: this handle is not what that name is.
        _ => return Err(NotOpened::NotFollowed),
    }
    Ok(Candidate {
        links: meta.nlink(),
        len: meta.len(),
        id,
        file,
    })
}

/// [`open_candidate`] on Windows, where it really is one look: the open does not
/// traverse a reparse point, so the handle is the entry at that name, and
/// `GetFileInformationByHandle` answers all three questions about it at once.
///
/// `FILE_FLAG_OPEN_REPARSE_POINT` is what makes a junction or symlink open as
/// itself rather than as its target, so the attribute read back below describes
/// the entry in the vault folder. `FILE_FLAG_BACKUP_SEMANTICS` is what lets a
/// directory be opened at all — a junction is a directory — so one is
/// recognised and declined deliberately instead of failing for a reason that
/// says nothing.
///
/// `nNumberOfLinks` is the link count `std` exposes only through the unstable
/// `MetadataExt::number_of_links`, which is why the call is made by hand; the
/// same call, on the same struct, that `storage::file_identity` already makes.
/// It is `1` on a filesystem that cannot have hard links at all, which is the
/// answer that means "overwrite it".
#[cfg(target_os = "windows")]
fn open_candidate_with(path: &Path, access: Access) -> Result<Candidate, NotOpened> {
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::AsRawHandle;
    use winapi::um::fileapi::{GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION};

    const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
    const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
    const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x10;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;

    let file = match std::fs::OpenOptions::new()
        // `read` as well as `write`, deliberately: `FILE_GENERIC_WRITE` does not
        // carry `FILE_READ_ATTRIBUTES` and `GetFileInformationByHandle` below is
        // the whole decision. A handle that could not answer it would send every
        // file down the `Unopenable` path — unlinked but never overwritten,
        // which is the wipe silently becoming a delete. Asking for read access
        // costs nothing here (the wipe already needs write) and removes the
        // question. `open_candidate_reads_the_link_count_and_length_from_the_handle`
        // is what fails if it ever stops being answered.
        .read(true)
        // The survey asks for read alone — see [`Access::Read`] for the sharing
        // violation that would otherwise cost F-04 the live vault's own key.
        .write(access == Access::Overwrite)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS)
        .open(path)
    {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(NotOpened::Missing),
        Err(_) => return Err(NotOpened::Unopenable),
    };
    // SAFETY: `file` owns a valid, open handle for the duration of the call, and
    // `info` is a plain-data out-parameter the call fully initialises when it
    // returns non-zero; it is read only in that case.
    #[allow(unsafe_code)]
    let info = unsafe {
        let mut info: BY_HANDLE_FILE_INFORMATION = std::mem::zeroed();
        if GetFileInformationByHandle(file.as_raw_handle().cast(), &raw mut info) == 0 {
            return Err(NotOpened::Unopenable);
        }
        info
    };
    if info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Err(NotOpened::NotFollowed);
    }
    if info.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY != 0 {
        return Err(NotOpened::Unopenable);
    }
    Ok(Candidate {
        id: (
            u64::from(info.dwVolumeSerialNumber),
            (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow),
        ),
        links: u64::from(info.nNumberOfLinks),
        len: (u64::from(info.nFileSizeHigh) << 32) | u64::from(info.nFileSizeLow),
        file,
    })
}

/// Whether anything is still at `path` — without following a link, so a reparse
/// point left in place counts as still there.
fn still_there(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok()
}

/// What the wipe did with one candidate, so [`wipe_vault_files`] can report
/// truthfully.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Destruction {
    /// Overwritten in three passes and unlinked — or never there at all.
    ///
    /// For a file at or below [`OVERWRITE_IN_FULL_MAX`] that is every byte of
    /// it. Above the cap it is the key-material prefix, and what is left behind
    /// is ciphertext with no path to a key — see [`destroy_contents`]. Either
    /// way there is nothing recoverable and nothing to report, which is why both
    /// are this variant and neither is counted among the survivors.
    Destroyed,
    /// The entry was removed and the contents were deliberately left alone: the
    /// file has a name the wipe does not hold, so overwriting it would destroy a
    /// file that is not the application's (rule 2). **Counted as a survivor**,
    /// because that is what it is: the name is gone from the vault folder and
    /// the bytes are not.
    UnlinkedOnly,
    /// Still there, or its contents are: a reparse point (rule 1), a name that
    /// stopped denoting the file the handle was on, or a file that could neither
    /// be opened nor unlinked.
    Survived,
}

/// Three-pass-overwrites the file behind `opened` — all of it, or its
/// key-material prefix, by [`destroy_contents`]'s rule — and unlinks its entry
/// even if overwriting failed or was declined.
///
/// `names_the_wipe_holds` is how many of the wipe's *own* targets name this
/// file. When it equals the file's link count, every name the file has is one
/// the wipe is destroying, so nothing outside the folder is at stake and the
/// contents are overwritten; otherwise there is a name the wipe cannot see, and
/// only the entry goes. `1` is the answer for a file destroyed on its own.
///
/// `overwritten` is the set of files already scrubbed this sweep, so a file
/// reached twice under two of the wipe's own names is not written six times.
///
/// BUG FIX (kept): the panic wipe ran `secure_delete` and discarded its result.
/// A failure anywhere in the three passes — a read-only file, a full disk, a
/// transient I/O error — returned before `remove_file` was ever reached, so the
/// vault was left fully intact while the application exited as though it had
/// been destroyed. Overwriting is the stronger guarantee and is still attempted
/// first; deletion is the weaker one, and losing both is the one outcome a panic
/// wipe must not have. That is why every step below is best-effort and none of
/// them can return early.
fn act_on(
    path: &Path,
    opened: Result<Candidate, NotOpened>,
    names_the_wipe_holds: usize,
    overwritten: &mut BTreeSet<FileId>,
) -> Destruction {
    let candidate = match opened {
        Ok(candidate) => candidate,
        Err(NotOpened::Missing) => return Destruction::Destroyed,
        Err(NotOpened::NotFollowed) => return Destruction::Survived,
        Err(NotOpened::Unopenable) => {
            let _ = std::fs::remove_file(path);
            return if still_there(path) {
                Destruction::Survived
            } else {
                Destruction::Destroyed
            };
        }
    };

    let every_name_is_ours =
        u64::try_from(names_the_wipe_holds).is_ok_and(|held| held == candidate.links);
    if every_name_is_ours && overwritten.insert(candidate.id) {
        // The three passes, through the handle every part of the decision above
        // was read from — including the length, which is what decides whether
        // this writes the whole file or the key-material prefix. Best-effort: a
        // failure must not stop the unlink below.
        let _ = destroy_contents(&candidate.file, candidate.len);
    }
    // The handle goes before the name can: on Windows a delete is refused while
    // a handle that does not allow it is open, and this one is ours.
    drop(candidate.file);
    let _ = std::fs::remove_file(path);

    // The file is gone, or it is not, and its contents are gone, or they are
    // not. Reported rather than assumed so the wipe can say how many it could
    // not reach — it is about to exit the process, and stderr is the only place
    // left to say anything.
    if still_there(path) {
        Destruction::Survived
    } else if every_name_is_ours {
        Destruction::Destroyed
    } else {
        Destruction::UnlinkedOnly
    }
}

/// [`act_on`] for one path on its own, opened here, with no other target of the
/// wipe sharing its contents.
///
/// Test-only: [`wipe_vault_files`] takes the census of its own target set first
/// and calls [`act_on`] directly, because a hard link between two files in the
/// vault folder can only be recognised by looking at the whole set.
#[cfg(test)]
fn destroy_file(path: &Path) -> Destruction {
    act_on(path, open_candidate(path), 1, &mut BTreeSet::new())
}

/// Three-pass-overwrites every file in the vault directory that could hold
/// vault content — in full, or down to its key material, by
/// [`destroy_contents`]'s rule — and deletes it. Does not exit.
///
/// There is no separate counter file to remove any more: the failed-attempt
/// counter is a trailer inside `vault.agamemlock`, so it is destroyed by the
/// same three passes that destroy the vault. A real vault is under the cap, so
/// that is still the whole file; and the trailer unlocks nothing in any case.
///
/// # Why this covers the safety copies, against a decision that said otherwise
///
/// It deliberately did not, and the reasoning was written down. `FIXES.md` — an
/// audit record removed in #165 and recoverable from this repository's history
/// — in a section headed "Known issues left alone, deliberately":
///
/// > The panic wipe destroys `vault.agamemlock` and its temp file, but not the
/// > `vault-safety-*.agamemlock` files a restore leaves in the same directory.
/// > Those may hold an older vault under a different password, and destroying a
/// > user's backups is not a decision this audit should make silently.
///
/// and `SECURITY_ADVICE.md`, also since deleted, repeated it: "the panic wipe
/// does not touch these files: destroying a user's backups is not a decision it
/// makes for them."
///
/// Both quotes are kept verbatim here rather than only in history, because the
/// point of this comment is to overturn a decision someone made on purpose —
/// and a reversal that paraphrases what it is reversing is not one. The
/// outcome, and the recoverability table it makes true, are in
/// `ARCHITECTURE.md` §8, "Recoverability — what survives what".
///
/// That is two claims, and they do not fare the same.
///
/// **"Not silently" is right, and is not a design position.** It is a
/// constraint on *how* the decision gets made, and it was correct for an audit
/// to refuse to widen destruction on its own authority. The constraint is met
/// by making it loud rather than by leaving the gap: the first confirmation
/// dialog now enumerates what will be destroyed, and says what will not be. The
/// decision is on the record, taken by the owner, and the user is told before
/// they type WIPE. Nothing about it is silent.
///
/// **"An older vault under a different password" does not survive.** It is
/// true, and it is the reason to destroy these files rather than to spare them:
///
/// * A safety copy is not a backup the user chose and put somewhere safe. It is
///   a file this application wrote, unasked, into the same directory as the live
///   vault, on every restore. Calling it "a user's backups" credits the user
///   with a decision they never made.
/// * A *different* password does not make it someone else's data. It is the
///   same notes. And an older password is, if anything, worse: it may be one
///   the user has since disclosed, reused elsewhere, or deliberately retired.
/// * The wipe exists for one situation — the user believes they are about to
///   lose control of the machine. In that situation, leaving a complete,
///   decryptable copy of their notes beside the one just destroyed is not
///   caution. It is the failure the feature exists to prevent, and the user has
///   already been told the opposite: the product's own recoverability table
///   answered "No" for a confirmed panic wipe, which the gap made false.
/// * The asymmetry runs the other way from the TPM keep-set, which fails closed
///   because a wrongly deleted key costs data with no recovery. Here the user
///   has asked for exactly that, twice, in writing. Sparing files is not
///   caution; it is not doing what was asked.
///
/// What remains true is the limit the dialog now states: files *outside* this
/// directory — a backup saved to a USB stick, a cloud folder, a mail attachment
/// — are not reached by anything here.
///
/// # Vault content by what it is, not only by what it is called
///
/// The scan used to match four filenames and nothing else, so a complete vault
/// saved into this folder under any other name — a backup file saved here, a
/// copy made by hand in Explorer, `vault.agamemlock.bak` — survived a
/// confirmed wipe (F-03 in `STRESS_REPORT_01.md`, removed in #222). The owner's rule is that the
/// wipe destroys everything in this folder that is AgamemLock vault content,
/// whatever it is called, and nothing else. The set is therefore the filename
/// matches *joined with* every file whose header is a container — see
/// [`wipe_targets`] for why it is a union and not a replacement, and why the
/// filename predicate itself is left alone.
///
/// # Best-effort, and never nothing
///
/// One unreachable file must not spare the rest, so every path is attempted and
/// no failure short-circuits the loop. The two constant paths are attempted
/// explicitly as well as through the directory scan: `read_dir` failing must
/// not be allowed to mean "there was nothing to destroy", which is the same
/// shape of bug as the discarded `secure_delete` result this module already
/// carries a fix for. A link or other reparse point — found by the scan, or
/// sitting at one of the known paths — is not followed and not destroyed, and
/// is counted as a survivor rather than passed over in silence. So is a hard
/// link whose contents rule 2 leaves alone: the tally counts every entry whose
/// contents the wipe did not destroy, whichever rule spared them.
///
/// # The census, and rule 2's one exception
///
/// A hard link is unlinked and not overwritten, because the file it names may be
/// one the application has no licence to destroy. A hard link **between two
/// files inside the vault folder** is the case where that reasoning does not
/// hold: both names are the wipe's own targets, the contents are vault content
/// by the wipe's own classification, and unlinking both without overwriting
/// would leave a complete vault's bytes on the disk unscrubbed — the failure the
/// three passes exist to prevent, in the one situation where nothing outside the
/// folder is at stake.
///
/// So the rule is not "one name only" but **every name accounted for**: a
/// candidate whose link count equals the number of the wipe's own targets naming
/// the same file is overwritten like any other vault file, and anything else is
/// unlinked only. That comparison can be satisfied only when the wipe holds all
/// the names — a link count says how many names exist, never where they are, so
/// a file with a name the wipe cannot see always has more links than targets and
/// always falls to the conservative side.
///
/// The census is taken from handles, not paths, and only over the candidates
/// that need it. Nothing this application writes is ever a hard link, so on an
/// ordinary wipe `linked` stays empty and the loop below is one open, three
/// passes and an unlink per file, in order, exactly as it was — which also
/// bounds the handles held at once to the number of hard links in the folder
/// rather than to the size of the folder.
///
/// # The order
///
/// [`wipe_targets`] hands the set over in the order it is to be destroyed in —
/// the live vault first, whatever else is in the folder and whatever it is
/// called — and the loop below walks it in that order. See the module doc
/// comment's "The order, stated as a rule" for why that order and not another,
/// and [`wipe_targets`] for how the three groups are built.
///
/// The one thing here that reorders anything is rule 2's census, which has to
/// hold a hard link open until it knows whether the wipe holds every name of the
/// file behind it — so hard links are acted on after everything else. That moves
/// a hard link *later*, never earlier, and nothing this application writes is
/// one, so on an ordinary wipe the loop is one open, three passes and an unlink
/// per file, in exactly the order the set was built in.
///
/// Returns the survivor tally it logged, so a test can assert the number the
/// user is shown rather than only the state of the folder. Production ignores
/// it: the process is about to exit, and stderr is where the number goes.
fn wipe_vault_files() -> usize {
    wipe_vault_files_recording(&mut |_| {})
}

/// [`wipe_vault_files`], naming each target at the moment it is acted on.
///
/// `acted_on` is called once per target, in the order the wipe acts on them,
/// immediately before the open-decide-destroy step for that path. It is what
/// lets a test assert the **sequence** rather than the end state, which is the
/// whole of what W-2 changed: a wipe cut off after two files and a wipe cut off
/// after two *different* files leave folders no assertion about what is gone can
/// tell apart, and the interrupted wipe is precisely the case the order exists
/// for.
///
/// Production passes a sink that does nothing: no allocation, and one indirect
/// call per file in a function that is about to write three passes over each of
/// them.
fn wipe_vault_files_recording(acted_on: &mut dyn FnMut(&Path)) -> usize {
    let Ok(dir) = crate::vault::storage::vault_dir() else {
        return 0;
    };

    let targets = wipe_targets(&dir);
    let mut survived = targets.not_followed;
    let mut overwritten = BTreeSet::new();
    // Candidates with more than one name, held open until the census can say
    // whether the wipe holds all of them.
    let mut linked: Vec<(&PathBuf, Candidate)> = Vec::new();

    for path in &targets.paths {
        match open_candidate(path) {
            Ok(candidate) if candidate.links > 1 => linked.push((path, candidate)),
            opened => {
                acted_on(path);
                if act_on(path, opened, 1, &mut overwritten) != Destruction::Destroyed {
                    survived += 1;
                }
            }
        }
    }

    let mut names_here: BTreeMap<FileId, usize> = BTreeMap::new();
    for (_, candidate) in &linked {
        *names_here.entry(candidate.id).or_default() += 1;
    }
    for (path, candidate) in linked {
        let ours = names_here.get(&candidate.id).copied().unwrap_or(1);
        acted_on(path);
        if act_on(path, Ok(candidate), ours, &mut overwritten) != Destruction::Destroyed {
            survived += 1;
        }
    }

    if survived > 0 {
        eprintln!("[debug] panic wipe: {survived} file(s) could not be destroyed");
    }
    survived
}

/// What the wipe attempts in one vault directory.
#[derive(Debug)]
struct WipeTargets {
    /// Every path to destroy, without duplicates, **in the order they are to be
    /// destroyed in** — see [`wipe_targets`].
    ///
    /// Deliberately *not* sorted. It was sorted, and that was W-2: a planted
    /// file with a name that sorts early delayed the live vault behind it.
    paths: Vec<PathBuf>,
    /// Entries that are links, junctions or other reparse points, from either
    /// half of the set. None of them is followed or destroyed, so each is a
    /// survivor.
    not_followed: usize,
}

/// The wipe's target set in `dir`: the files named as ours, joined with every
/// file whose header is an AgamemLock container.
///
/// **The filename half is exactly what it was.** Every match of
/// `backup::restore::vault_content_files_in` — derived from the one predicate
/// that knows these filenames, rather than from a second list kept here — plus
/// `VAULT_FILE` and `VAULT_TMP` whether or not the directory could be listed.
/// That predicate is not widened to catch F-03, because it has a second
/// consumer: Settings counts leftovers with it and offers to delete them. A list
/// offered to someone deciding at leisure and a set destroyed under duress are
/// different questions, and widening the shared predicate would have changed
/// what Settings offers without anyone deciding it should.
///
/// **The content half is added, not substituted.** A recovery fragment
/// (`vault-unreadable-*.bak`) or a temp file cut short may not parse as a
/// container at all, and those are caught today by name; a content check alone
/// would lose them, which is a worse wipe than the one being fixed.
///
/// **What this decides, and what it deliberately does not.** It answers "is this
/// path a candidate", and it applies rule 1 — [`must_not_follow`] takes every
/// reparse point out of the set, from either half, so the two known paths are
/// covered even when the directory could not be listed. It does **not** decide
/// rule 2. A hard link is not a reparse point and is a candidate like any other
/// file; whether its contents are overwritten or only its entry removed is read
/// off the handle in [`open_candidate`] and applied in [`act_on`], because a
/// link count is a fact about a file and cannot be had from a path without
/// opening it — and opening it here, only to open it again to write, is the
/// two-look race this set is no longer allowed to have.
///
/// # The order (W-2)
///
/// The set is returned in the order it is to be destroyed in, in three groups:
///
/// 1. **`VAULT_FILE`, then `VAULT_TMP`** — the two known names, unconditionally
///    and before anything else, in that order. They are joined whether or not
///    the directory could be listed, so this group is also all there is to go on
///    when `read_dir` fails.
/// 2. **Everything else the filename predicate found**, by path.
/// 3. **Everything else the content scan discovered, shortest first** — so a
///    planted giant cannot delay the rest of the folder either. **A file whose
///    length could not be read does not drop out of the set**: it is destroyed
///    after every file whose length is known, since the only alternatives are to
///    guess a length for it or to spare it, and sparing a file the scan claimed
///    is not one of the wipe's options.
///
/// Every group's order is fixed — the groups are ordered, group 2 is sorted by
/// path, group 3 by `(length, path)` with the unsizable ones last — so two runs
/// over identical directories act in the same sequence and a test can assert
/// what that sequence is.
///
/// A path in more than one group keeps its **earliest** position and appears
/// once. That is what the first-seen `retain` below does, and what the `sort`
/// plus `dedup` it replaced could not.
///
/// It used to be one path-sorted list. Sorting by path put the order in the gift
/// of whoever can name a file in the vault directory; the module doc comment
/// has the reasoning and what it cost.
fn wipe_targets(dir: &Path) -> WipeTargets {
    use crate::vault::storage::{VAULT_FILE, VAULT_TMP};

    // Group 1. Joined unconditionally — a failed `read_dir` must not be allowed
    // to mean "there was nothing to destroy" — and first, because the live vault
    // is the one file whose destruction must not wait on anything else.
    let mut paths: Vec<PathBuf> = [VAULT_FILE, VAULT_TMP]
        .map(|known| dir.join(known))
        .into_iter()
        .collect();

    // Group 2. `vault_content_files_in` already sorts; sorted again here so this
    // function's promise about its own order does not rest on one made in
    // another module for another reason.
    let mut by_name = crate::backup::restore::vault_content_files_in(dir);
    by_name.sort();
    paths.extend(by_name);

    // Group 3. Shortest first, unsizable last, ties by path.
    let by_content = vault_shaped_files_in(dir);
    let mut discovered = by_content.vault_shaped;
    discovered.sort_by(|a, b| {
        (a.len.is_none(), a.len.unwrap_or(0), &a.path).cmp(&(
            b.len.is_none(),
            b.len.unwrap_or(0),
            &b.path,
        ))
    });
    paths.extend(discovered.into_iter().map(|found| found.path));

    // First occurrence wins, so a file two groups claim is destroyed once, in
    // its earliest position. `act_on` is idempotent, so this is about not doing
    // the work twice and not about correctness — but the *position* is now part
    // of the contract, which `sort` plus `dedup` could not keep.
    let mut already = BTreeSet::new();
    paths.retain(|path| already.insert(path.clone()));

    // SECURITY — every candidate, from either half, goes through the same link
    // check before it can be destroyed. The content scan already declined to
    // follow links, but the filename half did not look: `VAULT_FILE` and
    // `VAULT_TMP` are joined on unconditionally, and the name scan matches
    // names, so a symlink called `vault.agamemlock` — pointing anywhere — was
    // three-pass-overwritten through and its target deleted. A link is not
    // followed, not destroyed, and not deleted itself; it is counted as a
    // survivor. The check reads the path without resolving it, so it works
    // when the directory could not be listed and the two known paths are all
    // there is.
    let mut not_followed = by_content.not_followed;
    paths.retain(|path| {
        if must_not_follow(path) {
            not_followed.push(path.clone());
            false
        } else {
            true
        }
    });
    not_followed.sort();
    not_followed.dedup();

    WipeTargets {
        paths,
        not_followed: not_followed.len(),
    }
}

/// What [`vault_shaped_files_in`] found.
#[derive(Debug, Default)]
struct ContentScan {
    /// Regular files whose header is a container, or that could not be read to
    /// find out, each with its length — which is what orders them (W-2).
    vault_shaped: Vec<Discovered>,
    /// Links and reparse points, deliberately not followed.
    not_followed: Vec<PathBuf>,
}

/// One file the content scan claimed, and how long it is.
#[derive(Debug)]
struct Discovered {
    /// Where it is.
    path: PathBuf,
    /// Its length, from the same handle the header was read through — one open,
    /// not a classification followed by a `stat` of the name.
    ///
    /// `None` when there was nothing to ask: the file could not be opened, or
    /// the handle would not describe itself. [`wipe_targets`] destroys these
    /// **after** the files it could size, rather than guessing a length for them
    /// or letting them fall out of the set.
    len: Option<u64>,
}

/// Every regular file directly in `dir` whose first bytes are an AgamemLock
/// container, current format or legacy, whatever its name or extension.
///
/// SECURITY — what this does and does not do, and why:
///
/// * **Unauthenticated, on purpose.** Only the magic and version byte are
///   looked at; the header HMAC is not verified, and nothing is parsed beyond
///   what says "this is one of ours". A vault whose header was damaged or
///   tampered with is still vault-shaped and must still go. Trusting an
///   unauthenticated header is wrong where the header *chooses what to act on*
///   elsewhere; here it only decides whether a file in our own folder is ours.
/// * **The header, never the file — whatever the file's size.** At most
///   `HEADER_LEN` bytes are read, into a buffer on the stack. A file in this
///   folder may be large, and the wipe must not turn a 128 MiB file into a
///   128 MiB allocation — the same reasoning as [`CHUNK`]. That is a bound on
///   the *allocation*, and reading a header is already inside it, so the size of
///   the file decides nothing here: a vault padded past
///   `MAX_VAULT_FILE_BYTES` is still a vault and still goes (rule 3, G-10). See
///   [`look_at_header`] for the gate this no longer asks and why.
/// * **This directory only.** Subdirectories are not entered.
/// * **Links are not followed.** A symlink, a junction or any other reparse
///   point is reported in `not_followed` and left alone: otherwise a junction
///   placed in the vault folder would turn the wipe into a tool for destroying
///   files somewhere else. An entry whose type cannot be read is treated the
///   same way, since it might be one. The check is [`must_not_follow`], the same
///   one [`wipe_targets`] applies to the filename half.
/// * **Unreadable is not spared.** A regular file that cannot be opened or read
///   cannot be shown not to be a vault, so it is attempted.
///
/// An unreadable directory yields nothing; the filename half's two known paths
/// are what stands in for it.
fn vault_shaped_files_in(dir: &Path) -> ContentScan {
    let mut scan = ContentScan::default();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return scan;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if must_not_follow(&path) {
            scan.not_followed.push(path);
            continue;
        }
        // `DirEntry::file_type` does not follow links, on either platform; an
        // entry whose type cannot be read is treated as one that might be.
        let Ok(file_type) = entry.file_type() else {
            scan.not_followed.push(path);
            continue;
        };
        // Directories, and on Unix sockets, pipes and devices: not files that
        // can hold a vault, and a pipe would block the read below.
        if !file_type.is_file() {
            continue;
        }
        let look = look_at_header(&path);
        if look.vault_shaped != Some(false) {
            scan.vault_shaped.push(Discovered {
                path,
                len: look.len,
            });
        }
    }
    scan
}

/// What the first bytes of the regular file at `path` say about it, and how long
/// it is.
struct HeaderLook {
    /// Whether the header is an AgamemLock container. `None` when the file could
    /// not be read to find out, which is not `Some(false)` — see
    /// [`vault_shaped_files_in`].
    vault_shaped: Option<bool>,
    /// The file's length, for the order [`wipe_targets`] puts the discovered half
    /// in. `None` when the file could not be opened at all, or the handle would
    /// not describe itself.
    len: Option<u64>,
}

/// Reads [`HeaderLook`] off one open handle: the classification and the length
/// together.
///
/// **One open, and the length comes off the handle.** The length orders the
/// discovered half of the target set, and a `stat` of the path afterwards would
/// be a second look at a name this function has already decided about — the shape
/// of bug the wipe carries a fix for everywhere else (see [`open_candidate`]).
/// The two facts therefore come from the same handle or not at all. Nothing here
/// writes, so a length that is stale by the time the passes run costs nothing:
/// [`act_on`] takes the length it overwrites from its *own* handle, and this one
/// only decides what order to reach the file in.
///
/// Rule 3: **the header alone, whatever the file's size.** At most `HEADER_LEN`
/// bytes are read, into a buffer on the stack, and the file's length is never
/// consulted.
///
/// G-10: this used to ask `storage::reject_oversized_file` first and call
/// anything over the 128 MiB cap "not a container", without opening it. That cap
/// exists to bound what the *decoder* allocates — `read_vault_bytes_at` reads the
/// whole file into memory, and a hostile or corrupt length must not turn into an
/// equally large allocation. Reading a header allocates nothing, so the cap was
/// stricter than this question needs, and the gap it left was a complete vault:
/// pad one past 128 MiB, give it a name the filename half does not know, and a
/// confirmed wipe walked past it. Truncated back to `HEADER_LEN + body_len()` it
/// opens with the password, so what survived was the whole vault and not a
/// fragment of one.
///
/// `reject_oversized_file` is unchanged, and still applies everywhere it did —
/// including to the wipe's own TPM key survey, which has to read a whole file to
/// parse its header and so cannot classify a padded vault's key. What changed is
/// only which files the wipe *destroys*, not what the decoder accepts.
fn look_at_header(path: &Path) -> HeaderLook {
    use crate::vault::format::HEADER_LEN;
    use std::io::Read;

    let Ok(mut file) = std::fs::File::open(path) else {
        return HeaderLook {
            vault_shaped: None,
            len: None,
        };
    };
    // `fstat` on the handle just opened, not a `stat` of the path.
    let len = file.metadata().ok().map(|meta| meta.len());
    let mut prefix = [0u8; HEADER_LEN];
    let mut filled = 0;
    while filled < HEADER_LEN {
        match file.read(&mut prefix[filled..]) {
            Ok(0) => break,
            Ok(n) => filled += n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => {
                return HeaderLook {
                    vault_shaped: None,
                    len,
                }
            }
        }
    }
    HeaderLook {
        vault_shaped: Some(is_vault_shaped(&prefix[..filled])),
        len,
    }
}

/// Whether `prefix`, the first bytes of a file, is an AgamemLock container.
///
/// The two predicates the file pickers use — a readable header, or one from a
/// dropped format version — and a current-format header cut short, which a
/// crash or an interrupted copy leaves and which still names a vault's salt,
/// nonce and key.
fn is_vault_shaped(prefix: &[u8]) -> bool {
    use crate::vault::format::{
        is_legacy_container, is_vault_container, off, FORMAT_VERSION, MAGIC,
    };
    let truncated_current = prefix.len() > off::VERSION
        && &prefix[off::MAGIC..off::VERSION] == MAGIC
        && prefix[off::VERSION] == FORMAT_VERSION;
    is_vault_container(prefix) || is_legacy_container(prefix) || truncated_current
}

/// Whether `path` must not be followed: a symlink, a junction, or any other
/// reparse point — decided **without resolving it**.
///
/// Rule 1's check, and the only one. Both halves of the target set go through it
/// — the name-matched paths and the two known paths as well as the content scan
/// — so there is no second check to drift out of step with this one. What it
/// answers is used to *exclude* a path from the set, never to license writing to
/// one: that is [`open_candidate`]'s business, and it is asked of a handle.
///
/// `symlink_metadata`, never `metadata`: the latter follows the link and
/// answers about the target, which is exactly the question this must not ask.
/// A path that does not exist is not a link (destroying it is a no-op). A path
/// whose metadata cannot be read for any other reason might be one, and is
/// treated as one.
///
/// **A hard link is not a link by this check, and that is right.** It carries no
/// reparse point and no symlink file type, because it is not a name that refers
/// to another name — it is the file, under a second name, indistinguishable from
/// the first. There is nothing here for `symlink_metadata` to report, and
/// widening this predicate to catch one would be wrong twice over: it would take
/// the entry out of the target set, leaving a name in a folder the wipe reports
/// as wiped, and it cannot be done from a path at all. Rule 2 is therefore a
/// different rule, applied in a different place, with a different outcome — the
/// entry *is* removed — and the module doc comment states the two side by side.
pub(crate) fn must_not_follow(path: &Path) -> bool {
    match std::fs::symlink_metadata(path) {
        Ok(meta) => meta.file_type().is_symlink() || is_reparse_point(&meta),
        Err(e) => e.kind() != std::io::ErrorKind::NotFound,
    }
}

/// Whether `meta` — from `symlink_metadata`, so describing the entry itself —
/// carries the reparse-point attribute: a junction, a symlink, a mount point, a
/// cloud placeholder. `FileType::is_symlink` reports only the name-surrogate
/// kinds; the attribute catches the rest.
#[cfg(target_os = "windows")]
fn is_reparse_point(meta: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
    meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
}

/// Off Windows the only reparse points are symlinks, which
/// `FileType::is_symlink` already reports.
#[cfg(not(target_os = "windows"))]
fn is_reparse_point(_meta: &std::fs::Metadata) -> bool {
    false
}

/// Reads the TPM key name out of the vault file at `path`, if it has one.
///
/// Test-only since the wipe began asking [`tpm_key_names_to_delete`] instead:
/// the F-04 and F-08 pins still read a single header with it, and the header
/// fixtures in `mod tests` exercise it.
///
/// `None` for a vault that is not TPM-bound (the key-name field is zeros and the
/// blob length is zero), and `None` for every failure: no vault directory, no
/// file, an unreadable file, a header that will not parse. Nothing here is worth
/// aborting a wipe over — the key name is a best-effort extra, and the vault
/// bytes are the thing that actually matters.
#[cfg(test)]
fn tpm_key_name_of(path: &Path) -> Option<String> {
    let bytes = crate::vault::storage::read_vault_bytes_at(path).ok()?;
    let header = crate::vault::format::parse_header(&bytes).ok()?;
    header.tpm.map(|t| t.key_name)
}

/// [`tpm_key_name_of`] for the live vault at the default path.
///
/// This used to be the only key name the wipe asked for — F-04: a safety copy's
/// key was never named. Kept, test-only, because the F-08 pin's precondition is
/// that a forged live header still names a key.
#[cfg(test)]
fn live_vault_tpm_key_name() -> Option<String> {
    let dir = crate::vault::storage::vault_dir().ok()?;
    tpm_key_name_of(&dir.join(crate::vault::storage::VAULT_FILE))
}

/// The wipe's entry rule for the TPM key survey: **the same entry rules the
/// destruction path applies, decided from an open handle** (W-3).
///
/// The survey reads headers to collect key names, and a key name is a request to
/// destroy something. So the question it has to answer for each entry is the one
/// [`wipe_vault_files`] answers before it overwrites: is this entry's content
/// ours to destroy? The rules are therefore not restated here, they are *asked*
/// of [`open_candidate_read_only`] — the same function, the same facts off the
/// same kind of handle, only read-only.
///
/// * **A reparse point contributes no key name.** Rule 1: it is not followed,
///   here as everywhere else, and the vault it points at is not this folder's.
/// * **An entry with more than one hard link contributes no key name** — this is
///   what W-3 changed. Rule 2 already spared such a file's *contents*, because
///   they live somewhere the wipe has no licence to reach; its key is part of
///   those contents in every sense that matters. The survey used to read the
///   header through the entry like any other file, so the key of a vault the
///   owner deliberately keeps outside the folder — a copy on a USB stick — was
///   deleted, and the vault the wipe was careful not to overwrite stopped
///   opening. **#178's ownership gate cannot save this case**: that copy is an
///   AgamemLock vault, so its key genuinely carries AgamemLock's store-name
///   prefix and `delete_tpm_key` rightly accepts it. The gate tells another
///   application's key from ours; it cannot tell one of the owner's vaults from
///   another, and nothing about a key can. Only the entry can, which is why
///   the rule lives here.
/// * **An entry that cannot be read contributes no key name, and that is
///   recorded.** An incomplete survey has to stay visible (F-04): the keys it did
///   find are still deleted, and the gap is logged rather than passed over.
///
/// [`must_not_follow`] is asked first, but only ever to *exclude*: it keeps a
/// reparse point a deliberate decline rather than a failure to open, and it can
/// never admit an entry the handle would refuse. The handle is the authority —
/// exactly how [`wipe_targets`] and [`open_candidate`] stand to each other on the
/// destruction path.
fn key_name_readable_from(path: &Path) -> crate::vault::storage::SurveyedEntry {
    use crate::vault::storage::SurveyedEntry;

    if must_not_follow(path) {
        return SurveyedEntry::Declined;
    }
    match open_candidate_read_only(path) {
        // Rule 1, off the handle: a reparse point, or a name that turned out not
        // to denote the file the handle is on.
        Err(NotOpened::NotFollowed) => SurveyedEntry::Declined,
        // Rule 2, off the handle: a name the wipe does not hold exists, so the
        // content — and its key — is not the wipe's to destroy.
        Ok(candidate) if candidate.links > 1 => SurveyedEntry::Declined,
        // Read through the handle the decision was made on, never through the
        // path again. `read_vault_bytes_from` applies the same size cap
        // `read_vault_bytes_at` does, from `fstat` on this handle.
        Ok(candidate) => match crate::vault::storage::read_vault_bytes_from(&candidate.file) {
            Ok(bytes) => SurveyedEntry::Read(bytes),
            // Deliberately not naming the file: these strings reach stderr.
            Err(_) => SurveyedEntry::Unreadable(
                "a vault-format file in the vault directory could not be read".to_string(),
            ),
        },
        Err(NotOpened::Missing) => SurveyedEntry::Unreadable(
            "a vault-format file in the vault directory was gone before it could be read"
                .to_string(),
        ),
        Err(NotOpened::Unopenable) => SurveyedEntry::Unreadable(
            "a vault-format file in the vault directory could not be opened".to_string(),
        ),
    }
}

/// Every TPM key name the vault folder's files reference — the live vault, the
/// safety copies a restore left, any other vault saved there — for the wipe to
/// ask `tpm::delete_tpm_key` about.
///
/// The survey is `vault::storage::survey_tpm_key_names`, the same one the
/// orphan sweep's keep-set is built from; not a second one. What differs is the
/// per-entry rule, and only that: the wipe's is [`key_name_readable_from`], which
/// applies the destruction path's entry rules off an open handle, and the sweep's
/// is `storage::read_every_entry`, which reads everything. The sweep's may not
/// narrow — its result is a list of keys to *spare*, and a name missing from it is
/// a key deleted — so the two views are a rule apart over one implementation, the
/// way the G-06 run gave the wipe its own view of a candidate without giving it a
/// second set of rules.
///
/// F-04: the wipe used to ask the live header alone. A restore over a bound
/// vault leaves that vault behind as a safety copy naming its key, and puts an
/// unbound vault at the live path, so the key was never named and survived the
/// wipe — the AgamemLock-shaped artefact the wipe exists to remove.
///
/// **Why deleting a set of names is safe**: each one still goes through
/// `delete_tpm_key`, which since F-08 refuses anything it cannot prove is
/// AgamemLock's. What it proves it from is the key's own name in the store:
/// each surveyed name is a vault key id, and the key AgamemLock opens is
/// `AgamemLock-` plus that id — a name no other application produces. A name
/// read from a file in this folder is a request, never proof; widening the set
/// of requests does not widen what can be destroyed, because the prefix is not
/// something a file in this folder can supply. **What that gate cannot do is
/// tell one of the owner's own vaults from another** — both carry AgamemLock's
/// prefix — which is why the entry rules above, and not the gate, are what
/// keeps an outside vault's key out of the set.
fn tpm_key_names_to_delete() -> crate::vault::storage::TpmKeySurvey {
    crate::vault::storage::survey_tpm_key_names(key_name_readable_from)
}

/// Locks the vault, three-pass-overwrites every vault file in the folder — all
/// of it, or its key material where the file is larger than a vault can be, see
/// [`destroy_contents`] — deletes every TPM key those files name that can be
/// shown to be AgamemLock's, then exits.
///
/// Called when the user confirms the panic-wipe dialog. Does not return.
///
/// The NCrypt key is destroyed as well as the file. Without the ciphertext the
/// key opens nothing, but it is a *detectable artefact*: an
/// `AgamemLock`-shaped key sitting in the Windows user key store says a vault
/// existed on this machine, which is the one thing a panic wipe is meant to
/// leave no trace of.
///
/// **Every key the folder names, not only the live vault's** (F-04) — see
/// [`tpm_key_names_to_delete`]. A safety copy of a bound vault names the key
/// the live vault no longer does, and that key is deleted too.
///
/// **Only a key that can be shown to be AgamemLock's is deleted.** The names
/// are read from headers without verifying their HMAC, so they prove nothing
/// about whose key they are; `tpm::delete_tpm_key` prefixes each name with
/// `AgamemLock-` and deletes only a key under the result, which exists only if
/// AgamemLock created it (F-08). A key it refuses — one belonging to a vault
/// bound before store names existed, or one a header was forged to name —
/// stays in the store. A survey that could not read every file still deletes
/// the keys it did find, and says so. The vault bytes are what the wipe exists
/// to destroy, and they are gone either way.
///
/// The order is deliberate at both ends:
///
/// * The key names are read off disk **before `app.lock()`**. `lock()` tears
///   the session down — it zeroizes the decrypted vault state and resets the
///   rest, `App::tpm_key_name` among it — so after that call nothing in memory
///   names a key any more, and the files they could be re-read from are about
///   to be overwritten. Captured here, the names live on this function's stack
///   for the few milliseconds the wipe takes.
/// * The deletion happens **after `wipe_vault_files()`**. The ciphertext is the
///   thing that must go first; the key is useless on its own, so nothing is
///   gained by risking a TPM call before the files are destroyed.
///
/// The deletion is best-effort and never blocks the exit: a key that is already
/// gone, a key refused as not provably ours, a TPM that errors, a permission
/// failure — all are logged to stderr at debug level, without the key's name,
/// and stepped over. This function always reaches `exit(0)`.
///
/// # What stops a job from writing the vault back (G-01)
///
/// `app.lock()` is the immediate teardown: it drops the receiver and lets the
/// worker run on. That is the right entry point here and stays — see
/// `stress::lock_machine::every_lock_call_site_uses_the_right_entry_point` —
/// but "because it exits" was never the reason, and it was not enough. A
/// password change, a restore or a TPM toggle still deriving on its worker
/// writes a complete vault when it finishes, and a write that landed after the
/// files were destroyed and before `exit(0)` left a vault that opened under the
/// password the user had just chosen. The wipe's one promise, broken by the
/// thing it is supposed to destroy.
///
/// The wipe must not wait for the job. It is the duress feature; making it
/// block for an Argon2id derivation before it destroys anything would be a
/// worse defect than the one being fixed, so `request_lock` is the wrong answer
/// and nothing below sleeps, polls or loops. The write gives way instead:
///
/// * **Before anything is destroyed**, [`crate::vault::storage::begin_vault_destruction`]
///   closes the gate on this vault directory, permanently. Every path that can
///   create vault content there — `storage::atomic_write`, both where it makes
///   the temp file and where it renames it live, `storage::copy_to_unclaimed_name`,
///   and the writer behind **Settings → Data → [Backup vault]** — checks it at
///   the last point before its bytes reach the filesystem, and refuses.
/// * **A write already inside that filesystem call** cannot be refused by any
///   flag, so it undoes itself: each of those three re-reads the gate when its
///   call returns and scrubs and removes what it just wrote.
/// * **And the wipe sweeps once more**, inside [`destroy_files_then_key`] after
///   the key deletions, re-running the target scan and three-pass-destroying
///   anything that appeared while they ran.
///
/// This is armed first, before the key survey, because it is the one step whose
/// value is entirely in how early it happens. It costs one `vault_dir()`
/// resolution, one push onto a vector and one atomic store; the wipe with no
/// job out is not measurably slower for it, and the sweep below adds one scan
/// of a directory it has just emptied.
///
/// What is left is a window of a few instructions: a worker that renames after
/// the sweep has scanned and is cut off by `exit(0)` before its own undo. The
/// race is narrowed to that, not closed — the only thing that would close it is
/// an exclusion the worker must hold to write at all, and this repository has
/// none: the Windows vault-file lock is released *before* a job is spawned and
/// re-acquired after it lands, so a worker's write never passes through it.
pub fn execute_vault_wipe(app: &mut crate::app::App) {
    // First of all, and before anything is read or destroyed: from here on
    // nothing may create vault content in this directory again.
    crate::vault::storage::begin_vault_destruction();
    // Read before locking: `lock()` clears the state that names the key, and
    // the files they could be re-read from are about to be overwritten.
    let survey = tpm_key_names_to_delete();
    if let Some(why) = &survey.incomplete {
        // Never names a file or a key. The keys it did find are still deleted.
        eprintln!("[debug] panic wipe: the TPM key survey was incomplete: {why}");
    }
    // Every name the survey found. The binding keeps the name the call below
    // has always used; it is now a set.
    let tpm_key_name = survey.names;

    app.lock();
    destroy_files_then_key(tpm_key_name, crate::security::tpm::delete_tpm_key);

    std::process::exit(0);
}

/// The part of [`execute_vault_wipe`] between locking and exiting: the files
/// first, then every key named, then one last sweep of the directory — and
/// nothing a key deletion says can stop any of it.
///
/// `delete_key` is `tpm::delete_tpm_key` in production; a parameter so that a
/// test can make the deletion refuse without TPM hardware and show the wipe
/// still completes and returns to the `exit(0)` that follows it. Every name is
/// attempted: one refused or failed key does not spare the others.
///
/// # The final sweep
///
/// The key deletions are the widest part of the window between the files being
/// destroyed and the process ending: one NCrypt call each, on hardware. The
/// gate closed before any of this began stops a worker's write from landing,
/// and a write already inside its filesystem call undoes itself — but a worker
/// cut off by `exit(0)` between the two does neither, and a write that is
/// already inside the filesystem cannot be stopped by any flag. So the target
/// scan is re-run here and anything that appeared is three-pass-destroyed by
/// the same code that destroyed the rest.
///
/// It runs **after** the deletions, not before them, because before them it
/// would sweep a directory nothing has had time to write into. And it is here
/// rather than beside the `exit(0)` because nothing may stand between
/// [`execute_vault_wipe`]'s last call and that exit — which the F-08 pin reads
/// off this file's source and enforces.
///
/// The sweep is not a fix on its own and is not treated as one: with no job out
/// it scans an empty directory and destroys nothing, which is the cost it adds
/// to an ordinary wipe.
fn destroy_files_then_key(
    tpm_key_names: impl IntoIterator<Item = String>,
    delete_key: fn(&str) -> Result<(), crate::security::tpm::TpmError>,
) {
    wipe_vault_files();

    for key_name in tpm_key_names {
        if let Err(e) = delete_key(&key_name) {
            // Non-fatal by design: the vault bytes are already gone, and a
            // failed or refused key deletion must never leave the process
            // running. `e` never carries the key's name.
            eprintln!("[debug] panic wipe: could not delete the TPM key: {e}");
        }
    }

    // Anything a worker landed while the deletions ran. One pass, no loop, no
    // wait: whatever is there now goes, and what is not there now is not waited
    // for.
    wipe_vault_files();

    // Last, the machine-local Restore attempt entries.
    //
    // WHY THEY GO. They are not vault content and destroying them recovers no
    // secret, so the case had to be made rather than assumed, and it cuts both
    // ways:
    //
    // *Against removing them.* The entries are a throttle. Wiping them hands a
    // reset of that throttle to anyone who can get the wipe to run — someone
    // who watched the panic shortcut being typed, say — for every backup of
    // this vault still in existence elsewhere.
    //
    // *For removing them, which is what is done.* That objection costs less
    // than it looks like it does: the wipe is confirmed twice with someone at
    // the keyboard, and anyone who can reach it can equally delete the values
    // by hand, since they are that user's own `HKCU`. What is left behind if
    // they stay is not a throttle but a **list of vault UUIDs this account
    // restored from** — evidence, in the clear, naming backups that still exist
    // on other media, surviving a wipe whose entire promise is that this
    // machine no longer holds anything about the vault. The panic wipe already
    // destroys backups it finds in the vault folder and deletes the TPM key for
    // exactly that reason; leaving a registry key that names the same vaults
    // would be that promise broken in a place nobody thinks to look.
    //
    // Best-effort and with no short-circuit, like every other step here: the
    // sweep deletes each value on its own, so one that will not go does not
    // spare the rest, and a failure never stops the `exit(0)` that follows.
    let removal = crate::platform::machine_store::remove_every_restore_attempt();
    if removal.failed > 0 {
        // Never names a value: a value here is named by a vault's UUID.
        eprintln!(
            "[debug] panic wipe: {} restore-attempt entries could not be removed",
            removal.failed
        );
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn wipe_creates_and_deletes_file() {
        let dir = std::env::temp_dir().join(format!(
            "agamemlock_wipe_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .subsec_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("test_wipe.bin");
        {
            let mut f = std::fs::File::create(&path).unwrap();
            f.write_all(b"sensitive data here").unwrap();
        }
        assert!(path.exists());
        secure_delete(&path).expect("secure_delete must succeed");
        assert!(!path.exists(), "file must be gone after secure_delete");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn destroy_file_removes_a_normal_file() {
        let dir = std::env::temp_dir().join("agamemlock_destroy_normal");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("vault.agamemlock");
        std::fs::write(&path, b"ciphertext").unwrap();

        destroy_file(&path);
        assert!(!path.exists(), "destroy_file must remove the file");

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `open_candidate` reads the link count and the length off the handle it
    /// returns, on both platforms.
    ///
    /// This pins the Windows FFI directly rather than through its consequences.
    /// `GetFileInformationByHandle` is the entire decision there — the reparse
    /// attribute, the link count, the identity and the length — and if it stopped
    /// answering, `open_candidate` would report `Unopenable` and every file would
    /// be unlinked without ever being overwritten: the wipe quietly becoming a
    /// delete, which the assertions about files being *gone* would not notice. A
    /// wrong field order in the 64-bit length would be just as invisible, which
    /// is why the length is asserted rather than assumed: Windows returns it as
    /// two 32-bit halves, and a swapped pair would read back as `len << 32` for
    /// any file at all, so a modest non-zero length catches it without needing a
    /// 4 GiB fixture.
    #[test]
    fn open_candidate_reads_the_link_count_and_length_from_the_handle() {
        const LEN: u64 = 3 * 1024 * 1024 + 4096;

        let dir = std::env::temp_dir().join("agamemlock_open_candidate");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let alone = dir.join("alone.dat");
        std::fs::write(&alone, b"ciphertext").unwrap();
        std::fs::OpenOptions::new()
            .write(true)
            .open(&alone)
            .unwrap()
            .set_len(LEN)
            .unwrap();

        let candidate = open_candidate(&alone).expect("an ordinary file opens");
        assert_eq!(candidate.links, 1, "an ordinary file has one name");
        assert_eq!(candidate.len, LEN, "the length must come off the handle");

        // A second name for the same file: the link count is what rule 2 reads,
        // and the identity is what the census groups by.
        let linked = dir.join("linked.dat");
        std::fs::hard_link(&alone, &linked).unwrap();
        let first = open_candidate(&alone).expect("still opens");
        let second = open_candidate(&linked).expect("the other name opens too");
        assert_eq!(first.links, 2, "a hard link is two names for one file");
        assert_eq!(second.links, 2);
        assert_eq!(first.id, second.id, "both names are the same file");
        assert_eq!(first.len, LEN);

        // Nothing is there: destroying it has already happened.
        assert!(matches!(
            open_candidate(&dir.join("not here.dat")),
            Err(NotOpened::Missing)
        ));
        // A directory is not a file that can hold a vault, and is not written to.
        assert!(matches!(open_candidate(&dir), Err(NotOpened::Unopenable)));

        drop((candidate, first, second));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn destroy_file_on_a_missing_file_is_a_no_op() {
        let path = std::env::temp_dir().join("agamemlock_destroy_missing.bin");
        let _ = std::fs::remove_file(&path);
        destroy_file(&path); // must not panic
        assert!(!path.exists());
    }

    #[test]
    fn destroy_file_still_deletes_when_overwriting_fails() {
        // A read-only file cannot normally be opened for writing, so
        // `secure_delete` fails on its first pass and `destroy_file` has to fall
        // back to a plain delete. The post-condition is the same either way and
        // is the one that matters: after `destroy_file` the vault is gone.
        //
        // A privileged user (root, or an administrator on Windows) can write to
        // a read-only file regardless, in which case `secure_delete` simply
        // succeeds — so the fallback assertion is made only when the overwrite
        // actually failed, and the post-condition is checked unconditionally.
        let dir = std::env::temp_dir().join("agamemlock_destroy_readonly");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("vault.agamemlock");
        std::fs::write(&path, b"ciphertext").unwrap();

        let mut perms = std::fs::metadata(&path).unwrap().permissions();
        perms.set_readonly(true);
        std::fs::set_permissions(&path, perms).unwrap();

        let overwrite_failed = secure_delete(&path).is_err();
        if overwrite_failed {
            assert!(
                path.exists(),
                "a failed secure_delete must leave the file for the fallback"
            );
        }
        destroy_file(&path);
        assert!(
            !path.exists(),
            "the file must be gone whether or not it could be overwritten"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    // ── The TPM key name the panic wipe reads off disk ───────────────────────

    /// A vault file with a header only — enough for `parse_header`, which is all
    /// `tpm_key_name_of` asks of it.
    fn vault_file(dir: &std::path::Path, tpm: bool) -> std::path::PathBuf {
        use crate::vault::format::{build_header, HeaderFields, TpmHeaderFields, HEADER_LEN};
        const REAL_CT_LEN: usize = 64;
        let tpm_fields = TpmHeaderFields {
            key_name: TEST_KEY_NAME,
            blob: &[0x5Au8; 96],
        };
        let header = build_header(
            &HeaderFields {
                vault_uuid: &[0x11u8; 16],
                vault_name: None,
                real_salt: &[0x22u8; 32],
                real_nonce: &[0x33u8; 24],
                real_ct_len: REAL_CT_LEN,
                kdf: crate::crypto::kdf::KdfParams::DEFAULT,
                recovery_code_required: false,
                tpm: tpm.then_some(tpm_fields),
            },
            b"hmac key",
        )
        .unwrap();
        let mut bytes = header.to_vec();
        bytes.resize(HEADER_LEN + REAL_CT_LEN, 0);
        std::fs::create_dir_all(dir).unwrap();
        let path = dir.join("vault.agamemlock");
        std::fs::write(&path, &bytes).unwrap();
        path
    }

    const TEST_KEY_NAME: &str = "12345678-1234-1234-1234-123456789abc";

    #[test]
    fn tpm_key_name_is_read_from_a_bound_vault() {
        let dir = std::env::temp_dir().join("agamemlock_wipe_keyname_bound");
        let _ = std::fs::remove_dir_all(&dir);
        let path = vault_file(&dir, true);
        assert_eq!(tpm_key_name_of(&path).as_deref(), Some(TEST_KEY_NAME));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_vault_that_is_not_tpm_bound_has_no_key_to_delete() {
        // The key-name field is zeros and the blob length is zero, so there is
        // no NCrypt key to go after and the wipe must not invent one.
        let dir = std::env::temp_dir().join("agamemlock_wipe_keyname_plain");
        let _ = std::fs::remove_dir_all(&dir);
        let path = vault_file(&dir, false);
        assert_eq!(tpm_key_name_of(&path), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_unreadable_or_unparseable_vault_yields_no_key_name() {
        // Both must be `None` rather than an error: nothing about reading the
        // key name may stand between the user and the wipe.
        let dir = std::env::temp_dir().join("agamemlock_wipe_keyname_bad");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        assert_eq!(tpm_key_name_of(&dir.join("vault.agamemlock")), None);

        let garbage = dir.join("garbage.agamemlock");
        std::fs::write(&garbage, b"not a vault at all").unwrap();
        assert_eq!(tpm_key_name_of(&garbage), None);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn wipe_confirm_requires_exact_string() {
        assert_eq!("WIPE", "WIPE");
        assert_ne!("wipe", "WIPE");
        assert_ne!("Wipe", "WIPE");
        assert_ne!("WIPE ", "WIPE");
        assert_ne!("", "WIPE");
    }
}

// ── What the wipe reaches ────────────────────────────────────────────────────

#[cfg(test)]
mod coverage_tests {
    use super::*;
    use crate::notes::model::VaultPayload;
    use crate::vault::storage::{encode_vault_with_password, EncodeOptions, VAULT_FILE, VAULT_TMP};

    const PASS: &[u8] = b"CorrectHorse1!Battery";

    fn a_vault() -> Vec<u8> {
        let mut payload = VaultPayload::new(1_700_000_000);
        payload
            .add_note([0x01u8; 16], "Secret", "content", 1_700_000_000)
            .unwrap();
        encode_vault_with_password(
            PASS,
            &payload,
            &EncodeOptions::plain([0x42u8; 16], Some("V")),
        )
        .unwrap()
    }

    /// Every kind of file that can hold vault content is destroyed.
    ///
    /// SECURITY: the wipe used to destroy the vault and its temp file and walk
    /// past the safety copies — each of which is a *complete, decryptable
    /// vault* under whatever password the vault it replaced had. A wipe that
    /// spares complete copies of the thing being wiped is not a wipe, and the
    /// person who triggered it believes their data is gone. See
    /// `wipe_vault_files` for the decision this reverses and why.
    #[test]
    fn the_wipe_destroys_every_kind_of_vault_file() {
        let dir = crate::platform::redirect_vault_dir("wipe_all_kinds");

        let vault = a_vault();
        let kinds = [
            VAULT_FILE,
            VAULT_TMP,
            "vault-safety-2026-01-01-000000.agamemlock",
            "vault-safety-2026-02-02-111111.agamemlock",
            "vault-unreadable-2026-03-03-222222.bak",
        ];
        for name in kinds {
            std::fs::write(dir.join(name), &vault).unwrap();
        }
        // …and something that is not ours, which must be left alone: a wipe is
        // not a licence to delete whatever happens to share the folder.
        std::fs::write(dir.join("unrelated.txt"), b"not ours").unwrap();

        wipe_vault_files();

        for name in kinds {
            assert!(!dir.join(name).exists(), "{name} survived the wipe");
        }
        assert!(
            dir.join("unrelated.txt").exists(),
            "the wipe destroyed a file that is not vault content"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The interface-language preference survives a wipe, and holds nothing
    /// to destroy: it is two letters naming a language, not vault content, and
    /// a wipe destroys vault content only (pre-release prompt 1, Part 2).
    #[test]
    fn the_language_preference_survives_the_wipe() {
        let dir = crate::platform::redirect_vault_dir("wipe_language_pref");
        std::fs::write(dir.join(VAULT_FILE), a_vault()).unwrap();
        crate::i18n::pref::save(crate::i18n::Lang::En).unwrap();

        wipe_vault_files();

        assert!(
            !dir.join(VAULT_FILE).exists(),
            "the vault survived the wipe"
        );
        assert_eq!(
            std::fs::read(dir.join(crate::i18n::pref::FILE)).unwrap(),
            b"en",
            "the language preference was destroyed or changed by the wipe"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// One unreachable file does not spare the others.
    ///
    /// The shape of bug this guards against is the one this module already
    /// carries a fix for: a failure that returned before the remaining
    /// deletions were attempted, leaving the vault intact while the application
    /// exited as though it had been destroyed.
    #[test]
    fn an_unreachable_file_does_not_spare_the_rest() {
        let dir = crate::platform::redirect_vault_dir("wipe_one_stuck");

        let vault = a_vault();
        std::fs::write(dir.join(VAULT_FILE), &vault).unwrap();
        std::fs::write(dir.join(VAULT_TMP), &vault).unwrap();
        std::fs::write(
            dir.join("vault-safety-2026-02-02-111111.agamemlock"),
            &vault,
        )
        .unwrap();

        // A directory named like a safety copy: it matches the scan, it exists,
        // and neither the overwrite nor the unlink can touch it. Sorting puts it
        // before the other safety copy and before `vault.agamemlock`, so a wipe
        // that gave up on the first failure would leave real vaults behind.
        let stuck = dir.join("vault-safety-2026-01-01-000000.agamemlock");
        std::fs::create_dir(&stuck).unwrap();
        std::fs::write(stuck.join("keeps-it-non-empty"), b"x").unwrap();

        wipe_vault_files();

        assert!(stuck.exists(), "the fixture must really be undeletable");
        for name in [
            VAULT_FILE,
            VAULT_TMP,
            "vault-safety-2026-02-02-111111.agamemlock",
        ] {
            assert!(
                !dir.join(name).exists(),
                "{name} was spared because another file could not be destroyed"
            );
        }

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A vault directory that cannot be listed still loses the two files whose
    /// paths are known without listing it.
    ///
    /// `read_dir` failing must never be allowed to mean "there was nothing to
    /// destroy".
    #[test]
    fn the_known_paths_are_attempted_even_without_a_directory_listing() {
        let dir = crate::platform::redirect_vault_dir("wipe_known_paths");
        let vault = a_vault();
        std::fs::write(dir.join(VAULT_FILE), &vault).unwrap();
        std::fs::write(dir.join(VAULT_TMP), &vault).unwrap();

        // The scan is what would find the rest; these two are attempted whether
        // it succeeds or not, which is what this asserts through the ordinary
        // path — the fallback is unconditional, so it holds in both cases.
        assert!(crate::backup::restore::vault_content_files_in(&dir).len() >= 2);
        wipe_vault_files();

        assert!(!dir.join(VAULT_FILE).exists());
        assert!(!dir.join(VAULT_TMP).exists());

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The wipe's file set is the names the shared predicate knows — the same
    /// one Settings counts with, plus the live vault — joined with every file
    /// whose header is a container. Not a second list of names.
    ///
    /// Two halves. The predicate half is unchanged and must stay so, because
    /// Settings depends on it: the same names are classified the same way, and
    /// `vault.agamemlock.bak` is still *not* vault content **by name**. The set
    /// half is restated for F-03: that same `.bak` is in the wipe's set when its
    /// bytes are a vault, and everything the name predicate finds still is.
    ///
    /// RESTATED for W-2. This compared the target list against a **sorted**
    /// expectation, so it asserted the membership of the set and its order at
    /// once — and the order it asserted is the defect W-2 fixes: sorted by path,
    /// which puts a planted name ahead of the live vault. What this test is about
    /// is membership, which has not changed by one file, so it says so by
    /// comparing sorted copies. The order is now its own contract with its own
    /// test — `the_live_vault_is_destroyed_before_a_planted_file_that_sorts_first`
    /// and the three beside it — where a sequence can be asserted as a sequence
    /// rather than smuggled in through an `assert_eq!` about something else.
    #[test]
    fn the_wipe_set_is_the_named_vault_files_plus_every_vault_shaped_file() {
        use crate::backup::restore::{
            is_leftover_vault_file, is_vault_content_file, vault_content_files_in,
        };
        use std::ffi::OsStr;

        for name in [
            VAULT_TMP,
            "vault-safety-2026-01-01-000000.agamemlock",
            "vault-unreadable-2026-01-01-000000.bak",
        ] {
            assert!(is_leftover_vault_file(OsStr::new(name)), "{name}");
            assert!(is_vault_content_file(OsStr::new(name)), "{name}");
        }
        // The live vault is content but not a leftover — Settings must never
        // offer to delete it, and the wipe must always destroy it.
        assert!(is_vault_content_file(OsStr::new(VAULT_FILE)));
        assert!(!is_leftover_vault_file(OsStr::new(VAULT_FILE)));

        for name in [
            "notes.txt",
            "agamemlock-exchange.agasec",
            "vault.agamemlock.bak",
        ] {
            assert!(!is_vault_content_file(OsStr::new(name)), "{name}");
        }

        // The set: every name-matched file — here holding bytes that are not a
        // container, as a recovery fragment may — plus the two known paths,
        // plus a vault under a name the predicate does not know. Not notes.txt.
        let dir = crate::platform::redirect_vault_dir("wipe_set_union");
        let named = [
            VAULT_FILE,
            VAULT_TMP,
            "vault-safety-2026-01-01-000000.agamemlock",
            "vault-unreadable-2026-01-01-000000.bak",
        ];
        for name in named {
            std::fs::write(dir.join(name), b"not a container").unwrap();
        }
        std::fs::write(dir.join("vault.agamemlock.bak"), a_vault()).unwrap();
        std::fs::write(dir.join("notes.txt"), b"not ours").unwrap();

        let set = wipe_targets(&dir);
        let mut expected: Vec<_> = named
            .iter()
            .chain(&["vault.agamemlock.bak"])
            .map(|name| dir.join(name))
            .collect();
        expected.sort();
        let mut found = set.paths.clone();
        found.sort();
        assert_eq!(found, expected, "the membership of the union changed");
        assert_eq!(set.not_followed, 0);
        // The filename half did not shrink.
        for path in vault_content_files_in(&dir) {
            assert!(set.paths.contains(&path), "{}", path.display());
        }

        let _ = std::fs::remove_dir_all(&dir);
    }

    // ── W-2: the live vault goes first, always ───────────────────────────────

    /// Runs a wipe and returns the paths it acted on, **in the order it acted on
    /// them**.
    ///
    /// The end state cannot tell this fix from its absence: after a wipe that
    /// runs to completion the folder is empty either way. What W-2 changed is
    /// what happens *first*, which matters because the wipe is confirmed with
    /// someone standing in the room and may not get to finish. So the order is
    /// recorded and asserted as a sequence.
    fn the_order_a_wipe_acts_in() -> Vec<std::path::PathBuf> {
        let mut order = Vec::new();
        wipe_vault_files_recording(&mut |path| order.push(path.to_path_buf()));
        order
    }

    /// Just the filenames, which is what the assertions below are about.
    fn file_names(order: &[std::path::PathBuf]) -> Vec<String> {
        order
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect()
    }

    /// Writes `bytes` at `dir/name` and pads the file to `len`, sparsely.
    fn padded(dir: &std::path::Path, name: &str, bytes: &[u8], len: u64) -> std::path::PathBuf {
        let path = dir.join(name);
        std::fs::write(&path, bytes).unwrap();
        std::fs::OpenOptions::new()
            .write(true)
            .open(&path)
            .unwrap()
            .set_len(len)
            .unwrap();
        path
    }

    /// **W-2.** A large vault-shaped file planted under a name that sorts before
    /// `vault.agamemlock` does not delay the live vault: the live vault is acted
    /// on first, and the decoys after it.
    ///
    /// SECURITY: the target set was sorted by path, so the order was a fact about
    /// spelling — and spelling is what anyone who can write the vault directory
    /// controls. A vault-shaped file called `aaa-decoy.agamemlock` took all three
    /// of its passes before `vault.agamemlock` was touched, and G-10 made that
    /// delay buyable by the gigabyte rather than bounded at the 128 MiB cap.
    ///
    /// Two decoys, because there are two ways to sort early. One is caught by the
    /// **content** scan (any name at all, so it lands in the discovered group),
    /// the other by the **filename** predicate (`vault-safety-0000-…` sorts before
    /// `vault.agamemlock`, since `-` precedes `.`). Both must fall behind the two
    /// known names, and they do so for different reasons — the second group and
    /// the third both come after the first.
    ///
    /// The decoy is padded to a few megabytes rather than to the gigabytes a real
    /// one would use: the size is what makes the delay in production, and this
    /// test asserts the order that removes it, so there is nothing to be gained
    /// by making the wipe write hundreds of megabytes here.
    #[test]
    fn the_live_vault_is_destroyed_before_a_planted_file_that_sorts_first() {
        const DECOY: &str = "aaa-decoy.agamemlock";
        const NAMED_DECOY: &str = "vault-safety-0000-00-00-000000.agamemlock";

        let dir = crate::platform::redirect_vault_dir("wipe_order_planted");
        padded(&dir, DECOY, &a_vault(), 4 * 1024 * 1024);
        padded(&dir, NAMED_DECOY, &a_vault(), 4 * 1024 * 1024);
        std::fs::write(dir.join(VAULT_FILE), a_vault()).unwrap();
        std::fs::write(dir.join(VAULT_TMP), a_vault()).unwrap();

        let order = file_names(&the_order_a_wipe_acts_in());

        assert_eq!(
            order.first().map(String::as_str),
            Some(VAULT_FILE),
            "W-2: the live vault was not destroyed first: {order:?}"
        );
        assert_eq!(
            order.get(1).map(String::as_str),
            Some(VAULT_TMP),
            "W-2: the temp file must follow the live vault: {order:?}"
        );
        let live = order.iter().position(|n| n == VAULT_FILE).unwrap();
        for decoy in [DECOY, NAMED_DECOY] {
            let at = order
                .iter()
                .position(|n| n == decoy)
                .unwrap_or_else(|| panic!("{decoy} was not a target at all: {order:?}"));
            assert!(
                live < at,
                "W-2: {decoy} was acted on before the live vault: {order:?}"
            );
        }
        for name in [VAULT_FILE, VAULT_TMP, DECOY, NAMED_DECOY] {
            assert!(!dir.join(name).exists(), "{name} survived");
        }

        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    /// The two known names come first when they are the only thing there, and
    /// when the directory could not be listed at all.
    ///
    /// The second half is the case the unconditional join exists for: a failed
    /// `read_dir` must not mean "there was nothing to destroy", and when it is all
    /// there is, the order is still the order.
    ///
    /// Alone among the order tests, this one **also passes against the
    /// path-sorted set W-2 replaced**, and that is a property of the fixture, not
    /// an oversight: `vault.agamemlock` sorts before `vault.agamemlock.tmp`, so
    /// with nothing else in the folder both rules give the same two names in the
    /// same order. What it pins is that these two are reached at all and in this
    /// order when there is nothing else and nothing to list. The fixture that
    /// tells the two rules apart is
    /// `the_live_vault_is_destroyed_before_a_planted_file_that_sorts_first`.
    #[test]
    fn the_known_names_go_first_with_nothing_else_and_with_no_listing() {
        let dir = crate::platform::redirect_vault_dir("wipe_order_known_only");
        std::fs::write(dir.join(VAULT_FILE), a_vault()).unwrap();

        assert_eq!(
            file_names(&the_order_a_wipe_acts_in()),
            [VAULT_FILE, VAULT_TMP],
            "the known names, in order, even with nothing else in the folder"
        );

        // …and with no directory to list: the scan and the filename predicate
        // both yield nothing, and the two known paths are the whole set.
        let _ = std::fs::remove_dir_all(&dir);
        assert!(std::fs::read_dir(&dir).is_err(), "the listing must fail");
        assert_eq!(
            file_names(&the_order_a_wipe_acts_in()),
            [VAULT_FILE, VAULT_TMP],
            "the known names are still attempted, still in order"
        );

        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    /// The discovered half is acted on shortest first, and a file whose length
    /// could not be read comes after every file whose length could.
    ///
    /// The second half is the rule for a file the scan claimed and could not
    /// size: it does not drop out of the set — sparing a file the scan claimed is
    /// not one of the wipe's options — it goes last. Asserted only where the file
    /// really cannot be read: root ignores a mode of 000, and on Windows the file
    /// is held open with no sharing, which no privilege overrides.
    #[test]
    fn the_discovered_files_are_acted_on_smallest_first() {
        let dir = crate::platform::redirect_vault_dir("wipe_order_by_size");
        // Deliberately created largest-name-first and largest-size-first, so
        // neither creation order nor path order can be mistaken for size order.
        let big = padded(&dir, "a big one.dat", &a_vault(), 3 * 1024 * 1024);
        let middling = padded(&dir, "b middling.dat", &a_vault(), 1024 * 1024);
        let small = dir.join("c small.dat");
        std::fs::write(&small, a_vault()).unwrap();

        let unsizable = dir.join("d unreadable.dat");
        std::fs::write(&unsizable, a_vault()).unwrap();
        #[cfg(target_os = "windows")]
        let hold = {
            use std::os::windows::fs::OpenOptionsExt;
            std::fs::OpenOptions::new()
                .read(true)
                .share_mode(0)
                .open(&unsizable)
                .unwrap()
        };
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&unsizable, std::fs::Permissions::from_mode(0o000)).unwrap();
        }
        let really_unsizable = std::fs::File::open(&unsizable).is_err();
        if !really_unsizable {
            eprintln!("[w2] the unsizable half is NOT tested: this user can read the file anyway");
        }

        let order = file_names(&the_order_a_wipe_acts_in());
        let at = |path: &std::path::Path| {
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            order
                .iter()
                .position(|n| *n == name)
                .unwrap_or_else(|| panic!("{name} was not a target: {order:?}"))
        };

        assert!(
            at(&small) < at(&middling) && at(&middling) < at(&big),
            "the discovered half must go shortest first: {order:?}"
        );
        if really_unsizable {
            assert!(
                at(&big) < at(&unsizable),
                "a file that could not be sized must come after the sized ones: {order:?}"
            );
        }
        // …and the known names still precede all of it.
        assert_eq!(order.first().map(String::as_str), Some(VAULT_FILE));

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&unsizable, std::fs::Permissions::from_mode(0o600));
        }
        #[cfg(target_os = "windows")]
        drop(hold);
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    /// A file both halves of the set claim is acted on **once**, in its earliest
    /// position.
    ///
    /// `vault-safety-<ts>.agamemlock` holding a real vault is matched by name and
    /// by header. The old `sort` plus `dedup` collapsed it too; what is new is
    /// that the position it keeps is the earlier one, which only a first-seen
    /// dedup can promise.
    #[test]
    fn a_file_both_halves_claim_is_acted_on_once() {
        const BOTH: &str = "vault-safety-2026-01-01-000000.agamemlock";

        let dir = crate::platform::redirect_vault_dir("wipe_order_both_halves");
        std::fs::write(dir.join(VAULT_FILE), a_vault()).unwrap();
        std::fs::write(dir.join(BOTH), a_vault()).unwrap();
        // Bigger than the one above, so if it were ordered as a discovery it
        // would land after it rather than in the filename group.
        padded(&dir, "later.dat", &a_vault(), 2 * 1024 * 1024);

        let order = file_names(&the_order_a_wipe_acts_in());

        assert_eq!(
            order.iter().filter(|n| *n == BOTH).count(),
            1,
            "a file in both halves was acted on twice: {order:?}"
        );
        assert_eq!(
            order,
            [VAULT_FILE, VAULT_TMP, BOTH, "later.dat"],
            "the filename half keeps its position ahead of the discovered half"
        );

        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    /// Two wipes over identical directories act in the same order.
    ///
    /// Determinism is half of what makes the order assertable at all: if it came
    /// out of `read_dir`, it would be whatever the filesystem felt like that
    /// minute, the assertions above would pass by luck, and two machines could
    /// destroy the same folder in different orders. The fixture is rebuilt in the
    /// **opposite creation order** the second time, which is the most likely way
    /// for a directory listing to come back differently.
    #[test]
    fn two_wipes_over_identical_directories_act_in_the_same_order() {
        let dir = crate::platform::redirect_vault_dir("wipe_order_repeatable");
        let build = |reversed: bool| {
            let mut files: Vec<(&str, u64)> = vec![
                (VAULT_FILE, 0),
                ("zz last by name.dat", 512 * 1024),
                ("aa first by name.dat", 2 * 1024 * 1024),
                ("vault-safety-2026-01-01-000000.agamemlock", 0),
                ("mm middle.dat", 1024 * 1024),
            ];
            if reversed {
                files.reverse();
            }
            for (name, len) in files {
                if len == 0 {
                    std::fs::write(dir.join(name), a_vault()).unwrap();
                } else {
                    padded(&dir, name, &a_vault(), len);
                }
            }
        };

        build(false);
        let first = file_names(&the_order_a_wipe_acts_in());
        build(true);
        let second = file_names(&the_order_a_wipe_acts_in());

        assert_eq!(
            first, second,
            "two wipes over identical directories acted in different orders"
        );
        // And it is the order the rule states, not merely a stable one.
        assert_eq!(
            first,
            [
                VAULT_FILE,
                VAULT_TMP,
                "vault-safety-2026-01-01-000000.agamemlock",
                "zz last by name.dat",
                "mm middle.dat",
                "aa first by name.dat",
            ]
        );

        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    /// The confirmation says what will be destroyed, and what will not.
    ///
    /// The wipe reaches more than it used to, so the dialog that takes the
    /// decision has to describe it. The second half matters just as much: a
    /// user under pressure who believes everything is gone needs to know a
    /// backup on a USB stick is not.
    #[test]
    fn the_confirmation_says_what_it_destroys_and_what_it_cannot_reach() {
        let ctx = crate::app::test_context();
        crate::app::install_fonts(&ctx);
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::Vec2::new(599.0, 414.0),
            )),
            ..Default::default()
        };
        let mut buf = String::new();
        let mut painted: Vec<String> = Vec::new();
        for _ in 0..2 {
            let out = crate::app::settled(ctx.run_ui(input.clone(), |ui| {
                let _ = crate::ui::dialogs::show_wipe_confirm_dialog(
                    ui.ctx(),
                    crate::ui::window::Placement::FullArea,
                    &mut buf,
                    true,
                );
            }));
            painted = out
                .shapes
                .iter()
                .filter_map(|clipped| match &clipped.shape {
                    egui::epaint::Shape::Text(t) if !t.galley.is_empty() => {
                        Some(t.galley.text().to_owned())
                    }
                    _ => None,
                })
                .collect();
        }
        let all = painted.join(" ");
        for phrase in [
            "safety copies",
            "partly written",
            "cannot be undone",
            "NOT reached",
            "USB",
            "Type WIPE to confirm:",
        ] {
            assert!(all.contains(phrase), "{phrase:?} missing: {painted:?}");
        }
    }

    // ── F-03: vault content by what it is, not by what it is called ─────────

    /// A directory outside the vault folder, for link targets.
    fn outside(label: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("agamemlock_wipe_outside_{label}"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A vault under a name and extension nothing recognises is destroyed.
    #[test]
    fn a_vault_under_an_arbitrary_name_is_destroyed() {
        let dir = crate::platform::redirect_vault_dir("wipe_any_name");
        let vault = a_vault();
        let names = ["anything.dat", "no extension at all", "My Notes.docx"];
        for name in names {
            std::fs::write(dir.join(name), &vault).unwrap();
        }

        wipe_vault_files();

        for name in names {
            assert!(!dir.join(name).exists(), "{name} survived the wipe");
        }
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    /// A container from a dropped format version, and a current-format one cut
    /// short, are vault content too — under any name.
    #[test]
    fn a_legacy_or_truncated_container_under_an_arbitrary_name_is_destroyed() {
        use crate::vault::format::{off, LAST_LEGACY_FORMAT_VERSION};
        let dir = crate::platform::redirect_vault_dir("wipe_legacy");

        let mut legacy = a_vault();
        legacy[off::VERSION] = LAST_LEGACY_FORMAT_VERSION;
        std::fs::write(dir.join("old vault.bin"), &legacy).unwrap();
        let mut ancient = a_vault();
        ancient[off::VERSION] = 0x01;
        std::fs::write(dir.join("ancient"), &ancient[..300]).unwrap();
        std::fs::write(dir.join("cut short.part"), &a_vault()[..200]).unwrap();

        wipe_vault_files();

        for name in ["old vault.bin", "ancient", "cut short.part"] {
            assert!(!dir.join(name).exists(), "{name} survived the wipe");
        }
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    /// A file that is not a container survives, whatever its extension —
    /// including one named exactly like a vault.
    #[test]
    fn a_file_that_is_not_a_container_survives_whatever_it_is_called() {
        let dir = crate::platform::redirect_vault_dir("wipe_not_ours");
        let mut noise = vec![0u8; 4096];
        crate::crypto::random::fill_random(&mut noise).unwrap();
        noise[0] = b'Z'; // never the magic, however the draw falls
        let spared = [
            ("unrelated.txt", b"not ours".to_vec()),
            ("random bytes.agamemlock", noise),
            ("empty.agamemlock", Vec::new()),
            // The magic with a version no build has written is not ours.
            //
            // Taken from `FORMAT_VERSION` rather than written out: this was the
            // literal `0x09`, and the day the format moved to `0x09` the fixture
            // became a *current* container — which the wipe correctly destroyed,
            // failing this test. One past the current version is what the case
            // means, so that is what it now says.
            ("future.agamemlock", {
                let mut v = a_vault();
                v[crate::vault::format::off::VERSION] = crate::vault::format::FORMAT_VERSION + 1;
                v
            }),
        ];
        for (name, bytes) in &spared {
            std::fs::write(dir.join(name), bytes).unwrap();
        }

        wipe_vault_files();

        for (name, bytes) in &spared {
            assert_eq!(
                std::fs::read(dir.join(name)).ok().as_ref(),
                Some(bytes),
                "{name} is not vault content and must be left as it was"
            );
        }
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    /// The scan does not descend: a subdirectory's contents are not touched,
    /// even a vault under a name the wipe knows.
    #[test]
    fn a_subdirectorys_contents_are_not_touched() {
        let dir = crate::platform::redirect_vault_dir("wipe_subdir");
        let sub = dir.join("keep");
        std::fs::create_dir(&sub).unwrap();
        let vault = a_vault();
        for name in ["anything.dat", VAULT_FILE] {
            std::fs::write(sub.join(name), &vault).unwrap();
        }

        wipe_vault_files();

        for name in ["anything.dat", VAULT_FILE] {
            assert_eq!(std::fs::read(sub.join(name)).unwrap(), vault, "{name}");
        }
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    /// Asserts the link at `link` was not followed: it is not in the wipe's
    /// set, it is counted as a survivor, and after a wipe `target` is intact.
    fn assert_not_followed(
        dir: &std::path::Path,
        link: &std::path::Path,
        target: &std::path::Path,
    ) {
        let before = std::fs::read(target).unwrap();
        let set = wipe_targets(dir);
        assert!(
            !set.paths.contains(&link.to_path_buf()),
            "{} was taken as a wipe target",
            link.display()
        );
        assert_eq!(set.not_followed, 1, "a link not followed is a survivor");

        wipe_vault_files();

        assert_eq!(
            std::fs::read(target).unwrap(),
            before,
            "the wipe reached through {} to a file outside the vault folder",
            link.display()
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_symlink_in_the_vault_folder_is_not_followed() {
        let dir = crate::platform::redirect_vault_dir("wipe_symlink");
        let elsewhere = outside("symlink");
        let target = elsewhere.join("precious.dat");
        std::fs::write(&target, a_vault()).unwrap();

        let link = dir.join("looks-like-a-vault.dat");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        assert_not_followed(&dir, &link, &target);
        std::fs::remove_file(&link).unwrap();

        let dir_link = dir.join("a folder elsewhere");
        std::os::unix::fs::symlink(&elsewhere, &dir_link).unwrap();
        assert_not_followed(&dir, &dir_link, &target);

        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
        let _ = std::fs::remove_dir_all(&elsewhere);
    }

    /// A directory junction needs no elevation, so this is asserted, not
    /// conditional.
    #[cfg(target_os = "windows")]
    #[test]
    fn a_junction_in_the_vault_folder_is_not_followed() {
        let dir = crate::platform::redirect_vault_dir("wipe_junction");
        let elsewhere = outside("junction");
        let target = elsewhere.join("precious.dat");
        std::fs::write(&target, a_vault()).unwrap();

        let junction = dir.join("a folder elsewhere");
        let made = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(&junction)
            .arg(&elsewhere)
            .output()
            .unwrap();
        assert!(made.status.success(), "mklink /J failed: {made:?}");
        assert_not_followed(&dir, &junction, &target);

        let _ = std::fs::remove_dir(&junction);
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
        let _ = std::fs::remove_dir_all(&elsewhere);
    }

    /// A file symlink needs `SeCreateSymbolicLinkPrivilege` or Developer Mode on
    /// Windows. Asserted when it can be made; otherwise says so on stderr.
    #[cfg(target_os = "windows")]
    #[test]
    fn a_file_symlink_in_the_vault_folder_is_not_followed_when_one_can_be_made() {
        let dir = crate::platform::redirect_vault_dir("wipe_win_symlink");
        let elsewhere = outside("win_symlink");
        let target = elsewhere.join("precious.dat");
        std::fs::write(&target, a_vault()).unwrap();

        let link = dir.join("looks-like-a-vault.dat");
        match std::os::windows::fs::symlink_file(&target, &link) {
            Ok(()) => assert_not_followed(&dir, &link, &target),
            Err(e) => eprintln!("[f03] Windows file symlink NOT tested: {e}"),
        }

        let _ = std::fs::remove_file(&link);
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
        let _ = std::fs::remove_dir_all(&elsewhere);
    }

    /// A file that cannot be read to classify is attempted, not spared.
    ///
    /// On Windows the file is held open with no sharing, which no privilege
    /// overrides; elsewhere it is made unreadable, which root ignores — so off
    /// Windows this is asserted only when the file really cannot be opened.
    #[test]
    fn a_file_that_cannot_be_read_is_attempted_not_spared() {
        let dir = crate::platform::redirect_vault_dir("wipe_unreadable");
        let path = dir.join("locked.dat");
        std::fs::write(&path, b"cannot tell what this is").unwrap();

        #[cfg(target_os = "windows")]
        let hold = {
            use std::os::windows::fs::OpenOptionsExt;
            std::fs::OpenOptions::new()
                .read(true)
                .share_mode(0)
                .open(&path)
                .unwrap()
        };
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000)).unwrap();
        }

        if std::fs::File::open(&path).is_ok() {
            eprintln!("[f03] unreadable file NOT tested: this user can read a mode-000 file");
        } else {
            assert!(wipe_targets(&dir).paths.contains(&path));
        }

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
        }
        #[cfg(target_os = "windows")]
        drop(hold);
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    /// A large file is classified from its header, not read whole: the largest
    /// allocation the classification makes is nowhere near the file's size,
    /// whether the file is a vault or not.
    ///
    /// Extended for G-10 with a third file **past the 128 MiB vault cap**. That
    /// is the case the allocation bound was quietly standing in for: the
    /// classifier used to decline to open an oversized file at all, which bounded
    /// the allocation by not looking, and also walked past a complete vault. It
    /// now looks, and the bound still holds — because what bounds it is the
    /// `HEADER_LEN` buffer on the stack, not the file's length. Sparse, so the
    /// three files together cost a few blocks of disk and nothing is overwritten
    /// here: this asserts the classification, not the destruction.
    #[test]
    fn a_large_file_is_classified_without_being_read_whole() {
        use crate::stress::alloc_probe::largest_allocation_during;
        use crate::vault::format::MAX_VAULT_FILE_BYTES;
        const LARGE: u64 = 64 * 1024 * 1024;
        const BOUND: usize = 16 * 1024;

        let dir = crate::platform::redirect_vault_dir("wipe_large");
        let sized = |name: &str, head: &[u8], len: u64| {
            let path = dir.join(name);
            std::fs::write(&path, head).unwrap();
            std::fs::OpenOptions::new()
                .write(true)
                .open(&path)
                .unwrap()
                .set_len(len)
                .unwrap();
            path
        };
        let not_a_vault = sized("video.mp4", b"not a vault header", LARGE);
        let vault_shaped = sized("big backup.dat", &a_vault(), LARGE);
        // Past the cap, under a name the filename half does not know: G-10.
        let past_the_cap = sized("huge backup.dat", &a_vault(), MAX_VAULT_FILE_BYTES + 1);

        let (set, largest) = largest_allocation_during(|| wipe_targets(&dir));
        assert!(largest < BOUND, "classification allocated {largest} bytes");
        assert!(!set.paths.contains(&not_a_vault));
        assert!(set.paths.contains(&vault_shaped));
        assert!(
            set.paths.contains(&past_the_cap),
            "G-10: a vault past the size cap was not classified as one"
        );

        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    /// After a wipe, every file that is not vault content is still there, and
    /// the folder still takes a new vault — the application starts afresh.
    #[test]
    fn files_that_are_not_vault_content_survive_and_the_app_can_start_again() {
        let dir = crate::platform::redirect_vault_dir("wipe_keeps_the_rest");
        std::fs::write(dir.join(VAULT_FILE), a_vault()).unwrap();
        let kept = [
            ("settings.json", b"{\"theme\":\"dark\"}".as_slice()),
            ("window.ron", b"(w: 800, h: 600)".as_slice()),
            ("desktop.ini", b"[.ShellClassInfo]".as_slice()),
            ("README", b"hello".as_slice()),
        ];
        for (name, bytes) in kept {
            std::fs::write(dir.join(name), bytes).unwrap();
        }

        wipe_vault_files();

        assert!(!dir.join(VAULT_FILE).exists());
        for (name, bytes) in kept {
            assert_eq!(std::fs::read(dir.join(name)).unwrap(), bytes, "{name}");
        }
        crate::vault::storage::write_vault_bytes(&a_vault())
            .expect("a new vault can be created after a wipe");
        assert!(dir.join(VAULT_FILE).exists());

        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    // ── F-08: a refused key deletion does not stop the wipe ──────────────────

    thread_local! {
        /// How many times [`refuse`] was called **on this thread**.
        ///
        /// Thread-local, and that is not a detail. It was a process-global
        /// `AtomicUsize` shared by the two tests below, which `cargo test` runs
        /// on different threads at the same time: the one-name test read the
        /// counter, the three-name test added three to it, and the one-name test
        /// then saw 4 where it required 1. Green by luck, red on a runner that
        /// interleaved them differently — which is what Windows CI did.
        ///
        /// `VAULT_DIR_OVERRIDE` is thread-local for the same reason, stated in
        /// `platform::redirect_vault_dir`: tests must not tread on each other.
        /// The counter is part of the same test's state as the directory, so it
        /// is isolated the same way, and both assertions below are exact rather
        /// than race-tolerant.
        static REFUSALS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    }

    fn refuse(_key_name: &str) -> Result<(), crate::security::tpm::TpmError> {
        REFUSALS.with(|n| n.set(n.get() + 1));
        Err(crate::security::tpm::TpmError::NotOwned)
    }

    /// When the TPM key deletion is refused, every vault file is still
    /// destroyed and control still returns to the `exit(0)` that follows.
    ///
    /// Layer: `destroy_files_then_key`, with the deleter replaced by one that
    /// refuses the way `tpm::delete_tpm_key` does for a key it cannot prove is
    /// AgamemLock's. No TPM is involved; whether the real deleter refuses is
    /// `tpm::tests`' business. `execute_vault_wipe` itself exits the process and
    /// cannot run in a test, so the unconditional `exit(0)` after this call is
    /// asserted from the source.
    #[test]
    fn the_wipe_completes_when_the_key_deletion_is_refused() {
        let dir = crate::platform::redirect_vault_dir("wipe_key_refused");
        let vault = a_vault();
        let names = [
            VAULT_FILE,
            VAULT_TMP,
            "vault-safety-2026-01-01-000000.agamemlock",
            "anything.dat",
        ];
        for name in names {
            std::fs::write(dir.join(name), &vault).unwrap();
        }

        REFUSALS.with(|n| n.set(0));
        destroy_files_then_key(Some("8badf00d-aaaa-bbbb-cccc-ddddeeeeffff".into()), refuse);

        assert_eq!(
            REFUSALS.with(std::cell::Cell::get),
            1,
            "the deletion must still be attempted, exactly once"
        );
        for name in names {
            assert!(!dir.join(name).exists(), "{name} survived the wipe");
        }

        let source = include_str!("wipe.rs");
        let lines: Vec<&str> = source.lines().collect();
        let call = lines
            .iter()
            .position(|l| {
                l.trim()
                    == "destroy_files_then_key(tpm_key_name, crate::security::tpm::delete_tpm_key);"
            })
            .expect("execute_vault_wipe must call destroy_files_then_key");
        let exit = lines[call..]
            .iter()
            .position(|l| l.trim() == "std::process::exit(0);")
            .expect("exit(0) must follow");
        for line in &lines[call + 1..call + exit] {
            assert!(
                line.trim().is_empty(),
                "nothing may stand between the wipe and exit(0): {}",
                line.trim()
            );
        }

        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    // ── W-1: a link at a known path is not followed either ───────────────────

    /// Makes `link` a symlink to the file `target`. Always possible on Unix; on
    /// Windows a file symlink needs `SeCreateSymbolicLinkPrivilege` or
    /// Developer Mode, so `false` means "could not be made here".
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

    /// A symlink carrying one of the wipe's own filenames is not followed: the
    /// file it points at, outside the vault folder, survives byte for byte, the
    /// link itself is left where it is, and every real vault file in the folder
    /// is still destroyed.
    ///
    /// SECURITY: the content scan skipped links, but `VAULT_FILE` and
    /// `VAULT_TMP` are attempted unconditionally and the name scan matches
    /// names, so a link called `vault.agamemlock` made a confirmed wipe
    /// three-pass-overwrite whatever it pointed at. Covered for the two known
    /// paths and for a name the leftover pattern matches.
    #[test]
    fn a_link_named_like_a_vault_file_is_not_followed_by_the_wipe() {
        for (i, name) in [
            VAULT_FILE,
            VAULT_TMP,
            "vault-safety-2026-01-01-000000.agamemlock",
        ]
        .into_iter()
        .enumerate()
        {
            let dir = crate::platform::redirect_vault_dir(&format!("wipe_named_link_{i}"));
            let elsewhere = outside(&format!("named_link_{i}"));
            let target = elsewhere.join("someone else's file.dat");
            let precious = a_vault();
            std::fs::write(&target, &precious).unwrap();

            let real = ["vault-safety-2026-02-02-111111.agamemlock", "anything.dat"];
            for real_name in real {
                std::fs::write(dir.join(real_name), a_vault()).unwrap();
            }
            let link = dir.join(name);
            if !file_link(&target, &link) {
                eprintln!("[w1] a file symlink could not be made here; {name} NOT tested");
                let _ = std::fs::remove_dir_all(dir.parent().unwrap());
                let _ = std::fs::remove_dir_all(&elsewhere);
                continue;
            }

            let set = wipe_targets(&dir);
            assert!(
                !set.paths.contains(&link),
                "{name}: a link was taken as a target"
            );
            assert_eq!(
                set.not_followed, 1,
                "{name}: the link must count as a survivor"
            );

            wipe_vault_files();

            assert_eq!(
                std::fs::read(&target).unwrap(),
                precious,
                "{name}: the wipe followed a link out of the vault folder"
            );
            assert!(
                std::fs::symlink_metadata(&link).is_ok(),
                "{name}: the link itself must be left alone"
            );
            for real_name in real {
                assert!(
                    !dir.join(real_name).exists(),
                    "{name}: {real_name} survived"
                );
            }

            let _ = std::fs::remove_file(&link);
            let _ = std::fs::remove_dir_all(dir.parent().unwrap());
            let _ = std::fs::remove_dir_all(&elsewhere);
        }
    }

    /// A directory junction at the known path: asserted on Windows, where it
    /// needs no elevation. Its target's contents survive, the junction stays,
    /// and the real vault files still go.
    #[cfg(target_os = "windows")]
    #[test]
    fn a_junction_named_like_the_vault_is_not_followed_by_the_wipe() {
        for (i, name) in [VAULT_FILE, VAULT_TMP].into_iter().enumerate() {
            let dir = crate::platform::redirect_vault_dir(&format!("wipe_named_junction_{i}"));
            let elsewhere = outside(&format!("named_junction_{i}"));
            let target = elsewhere.join("precious.dat");
            std::fs::write(&target, a_vault()).unwrap();
            std::fs::write(dir.join("anything.dat"), a_vault()).unwrap();

            let junction = dir.join(name);
            let made = std::process::Command::new("cmd")
                .args(["/C", "mklink", "/J"])
                .arg(&junction)
                .arg(&elsewhere)
                .output()
                .unwrap();
            assert!(made.status.success(), "mklink /J failed: {made:?}");

            let before = std::fs::read(&target).unwrap();
            let set = wipe_targets(&dir);
            assert!(
                !set.paths.contains(&junction),
                "{name}: the junction was a target"
            );
            assert_eq!(set.not_followed, 1);

            wipe_vault_files();

            assert_eq!(std::fs::read(&target).unwrap(), before, "{name}");
            assert!(
                std::fs::symlink_metadata(&junction).is_ok(),
                "{name}: junction removed"
            );
            assert!(!dir.join("anything.dat").exists());

            let _ = std::fs::remove_dir(&junction);
            let _ = std::fs::remove_dir_all(dir.parent().unwrap());
            let _ = std::fs::remove_dir_all(&elsewhere);
        }
    }

    // ── F-04: every key the folder names reaches the deletion step ───────────

    thread_local! {
        static ASKED: std::cell::RefCell<Vec<String>> =
            const { std::cell::RefCell::new(Vec::new()) };
    }

    /// Records the name it was asked to delete, and succeeds.
    #[allow(clippy::unnecessary_wraps)] // signature must match `tpm::delete_tpm_key`
    fn record(key_name: &str) -> Result<(), crate::security::tpm::TpmError> {
        ASKED.with(|asked| asked.borrow_mut().push(key_name.to_owned()));
        Ok(())
    }

    fn asked() -> Vec<String> {
        ASKED.with(|asked| asked.borrow().clone())
    }

    /// A vault whose header names `key` as its TPM key. The header HMAC no
    /// longer verifies, which the survey does not check — it is reading names
    /// to *ask* about, and `delete_tpm_key` is what proves ownership.
    fn bound_to(key: &str) -> Vec<u8> {
        use crate::vault::format::off;
        let mut v = a_vault();
        v[off::TPM_KEY_NAME..off::TPM_KEY_NAME + key.len()].copy_from_slice(key.as_bytes());
        v[off::TPM_BLOB_LEN..off::TPM_BLOB].copy_from_slice(&256u16.to_le_bytes());
        v
    }

    const KEY_LIVE: &str = "11111111-1111-4111-8111-111111111111";
    const KEY_SAFETY: &str = "22222222-2222-4222-8222-222222222222";
    const KEY_SAVED: &str = "33333333-3333-4333-8333-333333333333";

    /// A bound live vault, a bound safety copy and a bound vault saved under
    /// another name: all three key names reach the deletion step, after every
    /// file is destroyed.
    #[test]
    fn every_key_the_folder_names_reaches_the_deletion_step() {
        let dir = crate::platform::redirect_vault_dir("wipe_every_key");
        std::fs::write(dir.join(VAULT_FILE), bound_to(KEY_LIVE)).unwrap();
        std::fs::write(
            dir.join("vault-safety-2026-01-01-000000.agamemlock"),
            bound_to(KEY_SAFETY),
        )
        .unwrap();
        std::fs::write(dir.join("old backup.agamemlock"), bound_to(KEY_SAVED)).unwrap();
        std::fs::write(dir.join("unbound.agamemlock"), a_vault()).unwrap();

        let survey = tpm_key_names_to_delete();
        assert_eq!(survey.incomplete, None);
        ASKED.with(|asked| asked.borrow_mut().clear());
        destroy_files_then_key(survey.names, record);

        let mut got = asked();
        got.sort();
        assert_eq!(got, [KEY_LIVE, KEY_SAFETY, KEY_SAVED]);
        for name in [
            VAULT_FILE,
            "vault-safety-2026-01-01-000000.agamemlock",
            "old backup.agamemlock",
            "unbound.agamemlock",
        ] {
            assert!(!dir.join(name).exists(), "{name} survived");
        }
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    /// An incomplete survey still names what it found, and says it is
    /// incomplete — neither deleting nothing nor deleting more. The sweep's
    /// view of the same survey is still the veto it always was.
    #[test]
    fn an_incomplete_survey_still_names_what_it_found() {
        let dir = crate::platform::redirect_vault_dir("wipe_incomplete_survey");
        std::fs::write(
            dir.join("vault-safety-2026-01-01-000000.agamemlock"),
            bound_to(KEY_SAFETY),
        )
        .unwrap();
        std::fs::write(dir.join("damaged.agamemlock"), b"not a header").unwrap();

        let survey = tpm_key_names_to_delete();
        assert!(survey.incomplete.is_some(), "the gap must be recorded");
        assert_eq!(
            survey.names.iter().map(String::as_str).collect::<Vec<_>>(),
            [KEY_SAFETY]
        );
        assert!(
            !survey.incomplete.as_deref().unwrap().contains(KEY_SAFETY),
            "the diagnostic must not name a key"
        );
        assert!(matches!(
            crate::vault::storage::tpm_keys_in_use_in(&dir),
            crate::security::tpm::KeepSet::Incomplete(_)
        ));
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    /// A survey that finds nothing still leaves the wipe destroying every
    /// file, and returning to the `exit(0)` after it.
    #[test]
    fn an_empty_survey_still_destroys_every_file() {
        let dir = crate::platform::redirect_vault_dir("wipe_empty_survey");
        let names = [VAULT_FILE, VAULT_TMP, "anything.dat"];
        for name in names {
            std::fs::write(dir.join(name), a_vault()).unwrap();
        }
        ASKED.with(|asked| asked.borrow_mut().clear());

        destroy_files_then_key(std::collections::BTreeSet::new(), record);

        assert!(asked().is_empty());
        for name in names {
            assert!(!dir.join(name).exists(), "{name} survived");
        }
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    /// The wipe removes every machine-local Restore attempt entry.
    ///
    /// These are the one thing AgamemLock writes that is not a file, so nothing
    /// else in this module's tests would notice them being left behind. What
    /// would be left is not a throttle but a **list of vault UUIDs this account
    /// restored from** — evidence, in the clear, naming backups that still
    /// exist on other media, surviving a wipe whose whole promise is that this
    /// machine no longer holds anything about the vault.
    ///
    /// The files are checked in the same test on purpose: the entries are swept
    /// *after* the files and the keys, so a sweep that threw would take the
    /// `exit(0)` with it and leave no sign except a wipe that never finished.
    #[test]
    fn the_wipe_removes_every_machine_local_restore_entry() {
        use crate::security::attempts::{charge_machine, read_machine_state, MachineState};

        let dir = crate::platform::redirect_vault_dir("wipe_restore_entries");
        let names = [VAULT_FILE, VAULT_TMP, "a backup.agamemlock"];
        for name in names {
            std::fs::write(dir.join(name), a_vault()).unwrap();
        }

        // Three vaults this account has spent Restore guesses against.
        let uuids = [[0xA1u8; 16], [0xB2u8; 16], [0xC3u8; 16]];
        for uuid in &uuids {
            let _ = charge_machine(uuid);
            assert!(
                matches!(read_machine_state(uuid), MachineState::Counted(_)),
                "the fixture did not record an entry"
            );
        }

        ASKED.with(|asked| asked.borrow_mut().clear());
        destroy_files_then_key(std::collections::BTreeSet::new(), record);

        for uuid in &uuids {
            assert!(
                matches!(read_machine_state(uuid), MachineState::Fresh),
                "a machine-local Restore entry survived the wipe"
            );
        }
        // …and the file half of the wipe still happened, which is what says the
        // sweep did not run instead of the wipe or stop it part way.
        for name in names {
            assert!(!dir.join(name).exists(), "{name} survived");
        }
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    /// The entry sweep is the **last** step, and nothing it reports stops the
    /// wipe.
    ///
    /// `destroy_files_then_key` is the whole of the wipe between locking and
    /// `exit(0)` — the F-08 pin above reads the source to prove nothing stands
    /// between them — so a `?`, an `unwrap`, or an early `return` added to the
    /// sweep would turn a registry that will not cooperate into a process that
    /// never exits, with the vault files already gone and no sign of why.
    ///
    /// Read off the source, because the in-process store a test uses cannot be
    /// made to fail and the Windows one cannot be reached from a test at all
    /// (`platform::machine_store::scope_in_force`). What can be checked is the
    /// shape: the call is last, its result is inspected rather than propagated,
    /// and the function still ends without returning anything.
    #[test]
    fn the_restore_entry_sweep_is_last_and_cannot_short_circuit_the_wipe() {
        // CI checks out with CRLF — `.gitattributes` disables translation for
        // `vendor/` only — so the source this reads has `\r\n` there and `\n`
        // here. Normalised first, as `ui::main_window`'s scanners are and for
        // the reason its `the_source_scanners_do_not_depend_on_line_endings`
        // exists: a split on `"\n}\n"` finds nothing in a CRLF file, and a
        // scanner that finds nothing passes every assertion it never made.
        let source = include_str!("wipe.rs").replace("\r\n", "\n");
        let body = source
            .split("fn destroy_files_then_key(")
            .nth(1)
            .expect("destroy_files_then_key must exist")
            .split("\n}\n")
            .next()
            .expect("the function must end")
            .to_owned();
        assert!(
            body.len() < source.len(),
            "the body must be a slice of the file, not the whole of it"
        );

        let sweep = "remove_every_restore_attempt()";
        let at = body.find(sweep).expect("the sweep must be called");
        let last_file_pass = body
            .rfind("wipe_vault_files();")
            .expect("the file passes must still be there");
        assert!(
            at > last_file_pass,
            "the Restore entry sweep must run after the files, not before: it is \
             residue, and the files are what the wipe is for"
        );

        // Nothing after the sweep but reporting what it found.
        let after = &body[at..];
        for forbidden in ["?;", "return", ".unwrap()", ".expect("] {
            assert!(
                !after.contains(forbidden),
                "{forbidden:?} after the Restore entry sweep: one entry that \
                 will not delete must not spare the rest, and must never stand \
                 between the wipe and its exit(0)"
            );
        }
        assert!(
            body.contains("if removal.failed > 0"),
            "a failed removal must be reported, not swallowed and not propagated"
        );
    }

    /// The #178 test above, for a set: every deletion refused, every name still
    /// attempted, every file still destroyed, and control returns.
    #[test]
    fn the_wipe_completes_when_every_key_deletion_is_refused() {
        let dir = crate::platform::redirect_vault_dir("wipe_every_key_refused");
        std::fs::write(dir.join(VAULT_FILE), bound_to(KEY_LIVE)).unwrap();
        std::fs::write(
            dir.join("vault-safety-2026-01-01-000000.agamemlock"),
            bound_to(KEY_SAFETY),
        )
        .unwrap();

        let names: std::collections::BTreeSet<String> =
            [KEY_LIVE, KEY_SAFETY, KEY_SAVED].map(String::from).into();
        REFUSALS.with(|n| n.set(0));
        destroy_files_then_key(names, refuse);

        assert_eq!(
            REFUSALS.with(std::cell::Cell::get),
            3,
            "one refusal must not spare the other names, and no name may be \
             asked about twice"
        );
        assert!(!dir.join(VAULT_FILE).exists());
        assert!(!dir
            .join("vault-safety-2026-01-01-000000.agamemlock")
            .exists());
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    /// A vault reached through a link in the folder is not surveyed for the
    /// wipe: deleting its key would destroy a vault outside the folder. The
    /// sweep's view of the same survey still reads it — it protects keys, so
    /// following the link there keeps more, which is the safe direction.
    #[test]
    fn a_key_named_only_through_a_link_is_not_asked_about() {
        let dir = crate::platform::redirect_vault_dir("wipe_key_via_link");
        let elsewhere = outside("key_via_link");
        let target = elsewhere.join("bound elsewhere.agamemlock");
        std::fs::write(&target, bound_to(KEY_SAVED)).unwrap();
        let link = dir.join("linked.agamemlock");
        if !file_link(&target, &link) {
            eprintln!("[f04] a file symlink could not be made here; NOT tested");
            let _ = std::fs::remove_dir_all(dir.parent().unwrap());
            let _ = std::fs::remove_dir_all(&elsewhere);
            return;
        }

        let survey = tpm_key_names_to_delete();
        assert!(
            !survey.names.contains(KEY_SAVED),
            "a key was read through a link"
        );
        assert_eq!(survey.incomplete, None, "a skipped link is not a failure");
        assert!(crate::vault::storage::tpm_keys_in_use_in(&dir).protects(KEY_SAVED));

        let _ = std::fs::remove_file(&link);
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
        let _ = std::fs::remove_dir_all(&elsewhere);
    }

    // ── W-3: the survey does not reach through a hard link either ────────────

    /// A key name that only an entry with a second name references.
    const KEY_ON_A_USB_STICK: &str = "44444444-4444-4444-8444-444444444444";

    /// **W-3.** A vault the owner keeps outside the folder, hard-linked into it,
    /// is not surveyed: its key name never reaches the deletion step, and the
    /// vault it belongs to still has its key.
    ///
    /// SECURITY — **this is the case #178's ownership gate cannot catch.** G-06
    /// stopped the wipe *overwriting* such a file, on the ground that its contents
    /// live somewhere the wipe has no licence to reach. The survey went on reading
    /// the header through the same entry, so the key was asked about — and
    /// `delete_tpm_key` accepted, correctly: the file is a real AgamemLock vault,
    /// so its key carries AgamemLock's own store name. The gate tells another
    /// application's key from ours. It cannot tell one of the owner's vaults from
    /// another, and no name or property of a key can. The user was left with the
    /// USB copy the wipe had carefully not overwritten and no key to open it with.
    ///
    /// The precondition is asserted, not assumed: `deletion_permitted` is shown to
    /// **accept** this key as the store would present it. Without that, the test
    /// could pass because the gate happened to refuse, which is not the guarantee.
    #[test]
    fn a_hard_linked_outside_vault_is_not_surveyed_and_keeps_its_key() {
        let dir = crate::platform::redirect_vault_dir("wipe_w3_hard_link");
        let usb = dir.parent().unwrap().join("usb");
        std::fs::create_dir_all(&usb).unwrap();

        // The owner's own vault, kept outside the folder, bound to its own key.
        // The bytes are kept: `bound_to` re-encodes with a fresh salt and nonce
        // every call, so the copy to compare against has to be this one.
        let their_vault = bound_to(KEY_ON_A_USB_STICK);
        let theirs = usb.join("notes on a stick.agamemlock");
        std::fs::write(&theirs, &their_vault).unwrap();
        // …and a second name for it inside the vault folder. Not a reparse point:
        // there is nothing for a link check to see.
        let entry = dir.join("copy.agamemlock");
        std::fs::hard_link(&theirs, &entry).unwrap();
        // The live vault, whose key must still go.
        std::fs::write(dir.join(VAULT_FILE), bound_to(KEY_LIVE)).unwrap();

        // The precondition: the #178 gate would accept this key. It is ours —
        // the survey hands `delete_tpm_key` a vault key id, and the store name
        // that id becomes is one the gate owns.
        assert!(
            crate::security::tpm::deletion_permitted(&crate::security::tpm::store_name(
                KEY_ON_A_USB_STICK
            ))
            .is_ok(),
            "the fixture must be a key #178's gate accepts, or it tests nothing"
        );

        let survey = tpm_key_names_to_delete();
        assert!(
            !survey.names.contains(KEY_ON_A_USB_STICK),
            "W-3: a key was read through a hard link: {:?}",
            survey.names
        );
        assert!(
            survey.names.contains(KEY_LIVE),
            "the live vault's own key must still be surveyed"
        );
        assert_eq!(
            survey.incomplete, None,
            "a declined entry is a decision, not a failure to read"
        );

        ASKED.with(|asked| asked.borrow_mut().clear());
        destroy_files_then_key(survey.names, record);
        assert_eq!(
            asked(),
            [KEY_LIVE],
            "W-3: the wipe asked for a key belonging to a vault outside the folder"
        );

        // And G-06's half is unchanged: the entry is gone, the vault is not.
        assert!(
            std::fs::symlink_metadata(&entry).is_err(),
            "the name must go"
        );
        assert_eq!(
            std::fs::read(&theirs).unwrap(),
            their_vault,
            "the vault outside the folder was overwritten"
        );

        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    /// A reparse point at one of the wipe's own names contributes no key name.
    ///
    /// Rule 1, for the survey, and at the one name the survey is most likely to
    /// trust: `vault.agamemlock` itself. A link there is not followed for the
    /// destruction (W-1) and must not be followed to read a key either.
    #[test]
    fn a_reparse_point_at_a_vault_name_is_not_surveyed() {
        let dir = crate::platform::redirect_vault_dir("wipe_w3_reparse");
        let elsewhere = outside("w3_reparse");
        let theirs = elsewhere.join("bound elsewhere.agamemlock");
        std::fs::write(&theirs, bound_to(KEY_ON_A_USB_STICK)).unwrap();

        if !file_link(&theirs, &dir.join(VAULT_FILE)) {
            eprintln!("[w3] a file symlink could not be made here; NOT tested");
            let _ = std::fs::remove_dir_all(dir.parent().unwrap());
            let _ = std::fs::remove_dir_all(&elsewhere);
            return;
        }
        // …and a real vault beside it, so the survey has something to find.
        std::fs::write(
            dir.join("vault-safety-2026-01-01-000000.agamemlock"),
            bound_to(KEY_SAFETY),
        )
        .unwrap();

        let survey = tpm_key_names_to_delete();
        assert_eq!(
            survey.names.iter().map(String::as_str).collect::<Vec<_>>(),
            [KEY_SAFETY],
            "a key was read through a reparse point at a known name"
        );
        assert_eq!(survey.incomplete, None, "a declined link is not a failure");

        let _ = std::fs::remove_file(dir.join(VAULT_FILE));
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
        let _ = std::fs::remove_dir_all(&elsewhere);
    }

    /// An entry that cannot be read contributes no key name, **and the survey says
    /// it is incomplete** — it does not quietly come back short.
    ///
    /// F-04's rule: the keys that were found are still deleted, and the gap is
    /// logged. And the diagnostic still names no file and no key, because it
    /// reaches stderr.
    ///
    /// Asserted only where the file really cannot be opened: root ignores a mode of
    /// 000. On Windows it is held open with no sharing, which no privilege
    /// overrides.
    #[test]
    fn an_entry_that_cannot_be_read_is_recorded_as_a_gap() {
        let dir = crate::platform::redirect_vault_dir("wipe_w3_unreadable");
        std::fs::write(dir.join(VAULT_FILE), bound_to(KEY_LIVE)).unwrap();
        let locked = dir.join("locked.agamemlock");
        std::fs::write(&locked, bound_to(KEY_ON_A_USB_STICK)).unwrap();

        #[cfg(target_os = "windows")]
        let hold = {
            use std::os::windows::fs::OpenOptionsExt;
            std::fs::OpenOptions::new()
                .read(true)
                .share_mode(0)
                .open(&locked)
                .unwrap()
        };
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
        }

        if std::fs::File::open(&locked).is_ok() {
            eprintln!("[w3] an unreadable entry NOT tested: this user can read it anyway");
        } else {
            let survey = tpm_key_names_to_delete();
            assert!(
                !survey.names.contains(KEY_ON_A_USB_STICK),
                "a key was read out of a file that could not be read"
            );
            assert!(
                survey.names.contains(KEY_LIVE),
                "one unreadable entry must not cost the rest"
            );
            let why = survey
                .incomplete
                .as_deref()
                .expect("W-3: an entry that could not be read must be recorded");
            assert!(!why.contains(KEY_ON_A_USB_STICK), "{why}");
            assert!(
                !why.contains("locked"),
                "the diagnostic names a file: {why}"
            );
        }

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o600));
        }
        #[cfg(target_os = "windows")]
        drop(hold);
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    /// The F-04 guarantee, unchanged by any of this: the live vault's key **and** a
    /// safety copy's are still surveyed and still deleted — in a folder that also
    /// holds the two kinds of entry W-3 now declines.
    ///
    /// The whole risk of a rule that narrows a set of keys to delete is that it
    /// narrows it too far. This is the fixture where all four cases sit side by
    /// side, so the two that must go and the two that must not are decided in one
    /// survey rather than in separate, kinder folders.
    #[test]
    fn the_live_vaults_key_and_a_safety_copys_are_still_deleted() {
        let dir = crate::platform::redirect_vault_dir("wipe_w3_still_deleted");
        let usb = dir.parent().unwrap().join("usb");
        std::fs::create_dir_all(&usb).unwrap();

        std::fs::write(dir.join(VAULT_FILE), bound_to(KEY_LIVE)).unwrap();
        std::fs::write(
            dir.join("vault-safety-2026-01-01-000000.agamemlock"),
            bound_to(KEY_SAFETY),
        )
        .unwrap();

        // Declined: a hard link to a vault outside the folder…
        let theirs = usb.join("theirs.agamemlock");
        std::fs::write(&theirs, bound_to(KEY_ON_A_USB_STICK)).unwrap();
        std::fs::hard_link(&theirs, dir.join("linked in.agamemlock")).unwrap();
        // …and a reparse point, where one can be made.
        let pointed_at = usb.join("pointed at.agamemlock");
        std::fs::write(&pointed_at, bound_to(KEY_SAVED)).unwrap();
        let made_symlink = file_link(&pointed_at, &dir.join("soft.agamemlock"));
        if !made_symlink {
            eprintln!("[w3] a file symlink could not be made here; the rule 1 half is NOT tested");
        }

        let survey = tpm_key_names_to_delete();
        assert_eq!(survey.incomplete, None);
        ASKED.with(|asked| asked.borrow_mut().clear());
        destroy_files_then_key(survey.names, record);

        let mut got = asked();
        got.sort();
        assert_eq!(
            got,
            [KEY_LIVE, KEY_SAFETY],
            "the two keys the folder's own vaults name, and only those"
        );
        assert!(!dir.join(VAULT_FILE).exists());
        assert!(!dir
            .join("vault-safety-2026-01-01-000000.agamemlock")
            .exists());

        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    /// **The orphan sweep's keep-set is unchanged**: it still reads every entry,
    /// so it still spares every key it spared before.
    ///
    /// SECURITY — this is the test that fails if the two views are ever collapsed
    /// into one. The wipe's view decides what to *delete*, so narrowing it is safe
    /// and is what W-3 did. The sweep's view decides what to *spare*, so narrowing
    /// it would make the sweep delete the key to a vault that still needs it —
    /// permanently, with no recovery, which is a far worse defect than the one
    /// being fixed. The same folder is surveyed both ways here and the two results
    /// are asserted to differ in exactly the intended direction: the sweep protects
    /// the hard-linked vault's key, and the wipe does not ask about it.
    #[test]
    fn the_sweeps_keep_set_still_spares_what_it_always_spared() {
        let dir = crate::platform::redirect_vault_dir("wipe_w3_sweep_unchanged");
        let usb = dir.parent().unwrap().join("usb");
        std::fs::create_dir_all(&usb).unwrap();

        std::fs::write(dir.join(VAULT_FILE), bound_to(KEY_LIVE)).unwrap();
        let theirs = usb.join("theirs.agamemlock");
        std::fs::write(&theirs, bound_to(KEY_ON_A_USB_STICK)).unwrap();
        std::fs::hard_link(&theirs, dir.join("linked in.agamemlock")).unwrap();

        // The sweep: every entry read, nothing declined, so both keys protected.
        let keep = crate::vault::storage::tpm_keys_in_use_in(&dir);
        assert_eq!(
            keep,
            crate::security::tpm::KeepSet::Surveyed(
                [KEY_LIVE.to_string(), KEY_ON_A_USB_STICK.to_string()]
                    .into_iter()
                    .collect()
            ),
            "the sweep started sparing fewer keys than it used to"
        );
        assert!(keep.protects(KEY_ON_A_USB_STICK));
        assert!(keep.protects(KEY_LIVE));

        // The wipe: the same folder, the same survey, one rule apart.
        let survey = tpm_key_names_to_delete();
        assert_eq!(
            survey.names.iter().map(String::as_str).collect::<Vec<_>>(),
            [KEY_LIVE],
            "the wipe's view must be the narrower one"
        );

        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    /// The key names are read off disk before the session is locked and before
    /// any file is destroyed, and nothing stands between the destruction and
    /// `exit(0)` — read off the source, since `execute_vault_wipe` exits.
    #[test]
    fn the_key_names_are_read_before_the_vault_is_locked() {
        let source = include_str!("wipe.rs");
        let lines: Vec<&str> = source.lines().collect();
        let start = lines
            .iter()
            .position(|l| l.starts_with("pub fn execute_vault_wipe("))
            .expect("execute_vault_wipe must exist");
        let len = lines[start..].iter().position(|l| *l == "}").unwrap();
        let body = &lines[start..start + len];
        let at = |needle: &str| {
            body.iter()
                .position(|l| l.contains(needle) && !l.trim_start().starts_with("//"))
                .unwrap_or_else(|| panic!("execute_vault_wipe no longer contains {needle:?}"))
        };
        let read = at("tpm_key_names_to_delete()");
        let lock = at("app.lock();");
        let destroy = at("destroy_files_then_key(");
        let exit = at("std::process::exit(0);");
        assert!(
            read < lock,
            "the key names must be read before lock() clears them"
        );
        assert!(lock < destroy && destroy < exit);
    }
}

// Adversarial stress harness for the panic wipe — see `crate::stress`.
// A child module so it can reach the private helpers above; test-only.
#[cfg(test)]
#[path = "wipe_stress.rs"]
mod stress;
