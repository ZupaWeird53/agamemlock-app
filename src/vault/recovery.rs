//! Recovering the vault after a save was interrupted.
//!
//! ## The state this exists for
//!
//! [`crate::vault::storage::atomic_write`] writes the replacement to
//! `vault.agamemlock.tmp`, fsyncs it, zero-overwrites the outgoing
//! `vault.agamemlock`, and then renames. Between the scrub and the rename the
//! live vault is a file full of zeros while the complete vault sits in the temp
//! file beside it. A power loss, a forced shutdown or a crash in that window
//! leaves exactly that on disk.
//!
//! Nothing used to look at the temp file. The only documented remedy was for
//! the user to rename it by hand — an instruction that lived in a Markdown file
//! in a private repository, which a Store user will never see. What they saw
//! instead was a vault that would not open and, before the failure categories
//! existed, a message telling them to restore write access to the file.
//!
//! ## The rule
//!
//! Two files can be candidates for "the vault": the live file,
//! `vault.agamemlock`, and a temp file, `vault.agamemlock.tmp`. The temp file
//! counts only when it is **complete** — its header parses and its length is
//! exactly what that header describes — and, once a password is involved, only
//! when it carries the **same vault UUID** as the live file. A temp file that
//! is short, has anything appended, will not parse, or belongs to a different
//! vault is not a candidate at any point: it is left exactly where it is, as it
//! always was, and the next save replaces it.
//!
//! The decision is made in two places, and the split is the point of the rule.
//! Nothing can tell two parsable vaults apart without the password, so any
//! choice between them waits for the one moment a password exists.
//!
//! **With no password — at startup, and whenever the lock screen finds no vault it
//! can read.** [`recover_interrupted_save_in`]:
//!
//! | Live file | Complete temp file | Result |
//! |---|---|---|
//! | absent | present | The temp file is renamed into place. Nothing to preserve. The lock screen says a save was recovered. |
//! | header will not parse | present | The live file is copied aside to `vault-unreadable-<ts>.bak`, then the temp file is renamed over it. The lock screen says so. |
//! | header parses | present | **Nothing happens here.** The choice is deferred to the first unlock. |
//! | anything | not a candidate | Nothing happens. |
//!
//! Not at startup alone, because a save can be interrupted without the process
//! ending (`BUG-28`): a program holding the file refuses the rename, and then the
//! recovery the save itself asks for (`storage::write_vault_bytes`). The lock
//! screen applies this table before it tries a password and before it takes a
//! missing file for a vault that was deleted. The two operations that replace a
//! vault on purpose honour it as well: a new vault is refused while the only copy
//! of the old one is the temp file, and a restore keeps a copy of the temp file as
//! it does of the live one.
//!
//! **At the first unlock — the password in hand.** The attempt is charged once,
//! before any derivation, against the live file's trailer, whatever follows.
//! The password is then tried against the live file and, when there is one,
//! the candidate temp file. "Opens" means the password opens it; "fails" means
//! it does not, for whatever reason — a wrong password, a torn body, a refused
//! TPM:
//!
//! | Live file | Temp file | What opens | What moves | What the user is told |
//! |---|---|---|---|---|
//! | opens | no candidate | the live file | nothing | nothing — an ordinary unlock |
//! | opens | opens, **newer or the same age** | the temp file | the live file is copied aside to `vault-safety-<ts>.agamemlock`, then the temp file is renamed over it | a save that was interrupted was recovered, and where the file it replaced was kept |
//! | opens | opens, newer, **and that move cannot be made** | the live file | nothing: the copy the move had already made is undone | the interrupted save could not be put in place, the vault opened as it stands, and a save before the next unlock replaces it |
//! | opens | opens, **older** | the live file | the temp file is copied aside to `vault-safety-<ts>.agamemlock`, then removed | an older copy left by an interrupted save was kept, and where |
//! | opens | fails | the live file | the temp file is copied aside to `vault-safety-<ts>.agamemlock`, then removed | a copy left by an interrupted save did not open, and where it was kept |
//! | opens | either of those two, **and the move cannot be made** | the live file | nothing: the copy the move had already made is undone | an interrupted save was found beside the vault and could not be set aside, and the next save will replace it |
//! | fails | opens | the temp file, **once the user confirms** | nothing until then; on confirming, as the second row: the live file is kept aside, the temp file takes its place | first the confirmation below; then, on confirming, as the second row |
//! | fails | opens, **and the user declines** | nothing | nothing | nothing was changed, and the way in is the password the vault in place opens with |
//! | fails | opens, confirmed, **and that move cannot be made** | nothing | nothing: the copy the move had already made is undone | the password opens a save that could not be put in place, and the attempt was counted |
//! | fails | fails | nothing | nothing | the live file's own failure, exactly as today |
//! | fails | no candidate | nothing | nothing | the live file's own failure, exactly as today |
//! | absent, or header will not parse | — | as the table above leaves it: a complete temp file has become the live file, and the attempt is made and charged against that | as the table above says | the lock screen says a save was recovered, whatever the password then does |
//!
//! **Newer** is decided by the payload's own `modified_at`, which a save
//! carries inside the encrypted body, and never by filesystem timestamps, which
//! a copy, a restore or a sync tool rewrites. A tie goes to the temp file: the
//! only way a complete temp file sits beside a live one is a save that stopped
//! between its fsync and its rename, so the temp file is the later write, and
//! `modified_at` moves only when a note changes — a save of a setting leaves it
//! equal.
//!
//! **A promotion that would replace a vault the password does not open is
//! confirmed first.** The two rows above where the live file *fails* and the temp
//! file *opens* are the only ones in which a file this unlock has proved nothing
//! about is replaced by one it has. That is the state a crash during a password
//! change leaves — the live file under the old password, the temp file under the
//! new one — and it is also the state anyone who can write the vault folder can
//! build: a complete container carrying the live vault's UUID, under a password
//! of their choosing. Nothing in either file tells the two apart; a legitimate
//! interrupted save after a password change has a fresh salt and a new password,
//! exactly like a planted one. So the answer is not to refuse it but to stop
//! being silent about it. The unlock asks, **before any file moves**, in the words
//! of `ui::dialogs::show_promote_interrupted_save_dialog`, and names where the
//! vault now in place will be kept. Confirmed, the promotion proceeds exactly as
//! this table has always said. Declined, not one byte in the directory changes,
//! the vault stays locked, and the user can try another password. When the
//! password opens the live file **as well**, nothing is asked: the live vault is
//! a vault this password has proved, the rule may choose freely between two files
//! it has both opened, and that is the case every other promotion row covers.
//!
//! **A move that cannot be made leaves the directory as it was.** The copy is
//! made before the rename or the removal that needs it, so that the bytes exist
//! twice at the one instant either could be interrupted. When that step then
//! fails, the file the copy was of has not moved — so the copy duplicates
//! something still on disk, buys nothing, and would be made again by the next
//! unlock, one complete vault copy at a time for as long as the obstruction
//! lasts. It is therefore undone, after the file it was copied from is read back
//! and found to hold exactly those bytes. Nothing is remembered between unlocks
//! to make this work, so nothing has to survive a restart.
//!
//! **Nothing is deleted.** Whichever file loses is copied aside, byte for byte,
//! under a name that is claimed without overwriting anything — the same copy
//! `storage::copy_to_unclaimed_name` makes for a startup recovery. The name is
//! `vault-safety-<ts>.agamemlock` rather than `vault-unreadable-<ts>.bak`
//! because the file set aside at unlock has a header that parses: it is a
//! complete vault, or a vault whose header survived, and naming it `.agamemlock`
//! keeps any TPM key it names in the orphan sweep's keep-set. It is counted by
//! Settings, and the panic wipe destroys it, under the name restore's safety
//! copies already use.
//!
//! **After a successful unlock, no temp file remains.** The next save would
//! otherwise replace it — which is exactly how an interrupted save used to be
//! lost.
//!
//! **The counter.** The charge is taken against the live file before either
//! derivation, once. When the live file opens, it is refunded — the trailer is
//! truncated — exactly as for any successful unlock. When the temp file opens
//! and is put in place, the live file is copied aside **with its trailer as it
//! stands**, this attempt's charge included, and the file that becomes the vault
//! carries no trailer at all, which is the zero state a correct password earns.
//! So the vault the user is left with has no charge on it, and no count is
//! created or destroyed: the count the old file held stays with the old file.
//! Resetting that file's trailer before copying it would have been a refund
//! paid for a password that opened a *different* file — a temp file anyone who
//! can write the vault directory can plant.
//!
//! When neither opens, the failure reported is the live file's alone. A temp
//! file cannot turn a charged failure into a refunded one — nor take a refund
//! away: a live file whose header verified under the password and whose body did
//! not is `UnlockFailure::DamagedBody` here as it is with no temp file in sight,
//! and that attempt is not charged, whatever the temp file did (§3.4 step 10).
//!
//! **A declined confirmation is not a guess and is not charged.** The attempt was
//! charged before either derivation, as always; declining refunds it, by the one
//! refund this application has — the trailer is truncated — exactly as every
//! other outcome that is not a guess does. So declining once costs nothing and
//! declining ten times costs nothing, and the directory is left byte for byte as
//! it was before the attempt. What that hands someone who planted the temp file
//! is worked out in `ui::lock_screen::decline_the_promotion`: reaching this
//! branch at all needs read access to the live vault and write access to its
//! folder, and with those the 44-byte trailer can be cut off the end of the file
//! with no password and no unlock, so the refund grants nothing the counter was
//! protecting. Confirming is an ordinary successful unlock and is refunded for
//! the ordinary reason.
//!
//! **A move that cannot be made does not charge a password the live vault
//! accepted.** "When the live file opens, it is refunded" is the whole rule, and
//! it holds whether or not the move the rule asked for went through: a promotion
//! that fails is answered by opening the live vault — exactly the
//! `LiveOverOlderSave` outcome, with the decision postponed to the next unlock —
//! and that is a successful unlock, so the trailer is truncated as for any other.
//! The charge stays only where the live file did **not** open and the temp file
//! was the sole way in: there the password is proven against nothing but a file
//! anyone who can write the directory could have put there, and refunding it
//! would pay a planted file's guess into the live vault's count.
//!
//! ## What recovery does, and what it refuses to do
//!
//! * It **reads headers only**. No decryption is attempted, no password is
//!   required or accepted, and there is no call to the vault decryptor here —
//!   which is why this module is absent from the authorized decode call sites
//!   in `security::attempts`' tests. Whether the recovered file is really the
//!   user's vault is decided by their password on the very next unlock, which
//!   is the only check that can decide it.
//! * It **destroys nothing**. Whatever is at the live vault path is copied to a
//!   distinct name in the same directory before the temp file replaces it. The
//!   user loses no bytes, whatever the outcome.
//! * It is **not gated behind a question**. At the moment it runs the user has
//!   no information with which to answer one — they have not typed a password
//!   and cannot be shown anything about either file. The alternative to
//!   recovering is a screen showing an unreadable vault, so recovery happens
//!   and the user is told afterwards.
//! * **A parsable live vault is never replaced here.** The two cannot be told
//!   apart without the password, so when the live file parses, nothing is
//!   renamed, deleted or touched at startup — however new the temp file looks.
//!   That used to be the end of it, and the interrupted save was then lost to
//!   the next save, or a torn live file charged the correct password as a wrong
//!   one (F-07). The choice is now made at the first unlock, by the table above;
//!   the file moves it needs are [`promote_interrupted_save_in`] and
//!   [`set_aside_interrupted_save_in`], and they are header-only as well — the
//!   decryption that decides between the files happens on the unlock worker, in
//!   `storage::decode_live_or_interrupted_save`.

use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};

use crate::vault::format;
use crate::vault::storage::{
    copy_handle_to_unclaimed_name, copy_to_unclaimed_name, read_vault_bytes_at,
    read_vault_bytes_from, scrub_and_remove, vault_dir, write_to_unclaimed_name, Candidate,
    VAULT_FILE, VAULT_TMP,
};

/// Filename prefix for the copy recovery takes of the file it replaced.
pub const UNREADABLE_PREFIX: &str = "vault-unreadable-";

/// Filename extension for that copy.
///
/// **Deliberately not `.agamemlock`, and this has to be read together with
/// [`crate::vault::storage::is_vault_format_filename`].**
///
/// That function decides which files the TPM orphan sweep must account for, and
/// it fails closed: a file that *claims* to be a vault and will not parse
/// suppresses the sweep entirely, because it might be a damaged bound vault
/// whose key name is precisely what could not be read.
///
/// The file recovery preserves here is, by definition, one that would not
/// parse — that is why it was replaced. Giving it a `.agamemlock` name would
/// therefore mean the recovery *itself* permanently suppressed orphan cleanup,
/// and the key store would grow without limit from then on. A file this
/// application wrote must never be the thing that blocks its own housekeeping.
///
/// Excluding it costs nothing, and the reason is worth stating rather than
/// assuming: the sweep protects keys that a file still *names*. **No key name
/// can be read out of this one**, because the key name lives in the header and
/// the header is the part that would not parse, so there is no name for the
/// keep-set to hold whatever the rest of the file contains. That is the whole
/// argument, and it is the one to keep. This used to argue instead that the file
/// "cannot be decrypted — no build can read it", which claimed more than the
/// diagnosis establishes: what failed was the header, and a body behind a damaged
/// header can be perfectly intact (G-09 in `STRESS_REPORT_02.md`, removed in #222,
/// recorded the
/// documents overstating this). The exclusion does not rest on that claim and is
/// unchanged.
///
/// It is still counted and offered for secure deletion: see
/// `backup::restore::leftover_vault_files_in`, which matches this pair by name.
pub const UNREADABLE_SUFFIX: &str = ".bak";

/// What an interrupted save left behind, once it has been put right.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recovered {
    /// When the recovered copy was last written, formatted as the lock screen
    /// shows it. Empty when the filesystem would not say.
    pub saved_at: String,
    /// Where the replaced file was kept, if there was one to keep.
    pub preserved: Option<PathBuf>,
}

/// Recovers an interrupted save in the vault directory this process uses.
///
/// `None` when there was nothing to recover, or when recovery was diagnosed but
/// could not be completed — in which case the directory is left in a state a
/// later startup can make sense of. See [`recover_interrupted_save_in`].
#[must_use]
pub fn recover_interrupted_save() -> Option<Recovered> {
    recover_interrupted_save_in(&vault_dir().ok()?)
}

/// [`recover_interrupted_save`], against an explicit directory.
///
/// ## The order of operations, and why
///
/// 1. **Diagnose.** The temp file must be a complete, well-formed container of
///    the current format, and the live vault must be missing or unparseable.
/// 2. **Copy the file that was diagnosed** to `vault-unreadable-<ts>.bak`.
/// 3. **Rename** the temp file over the live path.
///
/// **Step 2 copies the file step 1 decided about, not whatever the live path
/// leads to by then**, and the difference is a whole vault. The two used to be
/// two looks at one path: the diagnosis read the live path, the copy opened it
/// again, and nothing was read in between. Another instance recovering the same
/// interrupted save at the same moment promotes in that window — it renames the
/// complete temp file over the live path — and the copy then preserved **the
/// recovered vault** under a name that says the file will not open at all (G-09
/// in `STRESS_REPORT_02.md`, removed in #222). Nothing was lost by it, and that
/// is the whole of
/// what was right about it: someone deciding what to keep and what to delete was
/// shown a complete, decryptable vault labelled as unreadable debris.
///
/// So the live file is opened **once**, by [`diagnose_live_file`], and everything
/// after that comes from that one handle — the same rule
/// `security::wipe::open_candidate` follows for the wipe's own two looks at a
/// path. What the copy holds is the file that was found unreadable, whatever has
/// happened to the live path since; when something has, the rename in step 3
/// fails (the temp file is gone, the other instance moved it) and recovery
/// reports nothing recovered, leaving the promoted vault at the live path and one
/// copy of the damaged file beside it.
///
/// Copy-then-rename rather than rename-then-rename, and the difference is the
/// whole of the crash safety. Moving the damaged file away first would leave an
/// instant with *nothing* at the live vault path; if step 3 then failed — a
/// denied ACL, a full disk — recovery would end having removed the only file
/// the user had at the place they expect it. Copying first means the live path
/// is occupied at every instant: by the damaged file until the rename replaces
/// it, and by the recovered vault afterwards.
///
/// The failure modes that remain are all inert:
///
/// * **The live file cannot be opened at all** — a directory at that name on
///   Windows, another process holding it without read sharing, an ACL that
///   refuses. Nothing has changed, and nothing is renamed: a file that cannot be
///   preserved is not one to replace. This was already the outcome, reached one
///   step later — the copy opened the same path with the same call and failed for
///   the same reason — and it is now the reason recovery declines rather than a
///   thing it discovers halfway through.
/// * **The copy fails.** Nothing has changed. The live vault and the temp file
///   are both exactly as they were, and the next startup diagnoses the same
///   state and tries again.
/// * **The rename fails.** The live vault and the temp file are both still
///   there, plus one preserved copy of the damaged file. The next startup tries
///   again and, if it succeeds, leaves a second preserved copy — wasted bytes,
///   counted by Settings and securely deletable, and a great deal better than
///   the alternative of having deleted something.
///
/// ## What this does to the failed-attempt counter
///
/// The recovered file carries no counter trailer, so whatever failure count the
/// damaged file held is gone. That is acceptable, and the reason is not "it is
/// a small thing":
///
/// * **Nothing legible is lost.** The trailer's position is derived from the
///   header — `HEADER_LEN + body_len()` — so a file whose header will not parse
///   has no readable trailer at all. `security::attempts` already reports the
///   zero state for such a file. The count was lost when the file was damaged,
///   not here.
/// * **Nobody gains by inducing this state.** To reach it an attacker must be
///   able to write the vault directory, and must put a *valid current-format
///   container* at the temp path. Someone who can write that directory can
///   already reset the throttle completely by deleting `vault.agamemlock` —
///   which `security::attempts` documents as the boundary of what the trailer
///   defends ("resetting the throttle now means deleting the file the attacker
///   came for"). Inducing a recovery is strictly more work for the same effect,
///   and it requires them to supply a container they cannot produce without a
///   password. If they substitute a vault of their own, unlocking it gives them
///   their own notes; it tells them nothing about the victim's, whose file is
///   preserved beside it untouched.
/// * **A throttled attacker cannot reach it.** A valid temp file only exists
///   because a save was interrupted, and a save only happens inside an unlocked
///   session. Someone stuck on the lock screen has no way to produce one.
#[must_use]
pub fn recover_interrupted_save_in(dir: &Path) -> Option<Recovered> {
    let tmp = dir.join(VAULT_TMP);
    let live = dir.join(VAULT_FILE);

    // 1 — diagnose. Both halves are header-only questions, and they ask
    // deliberately *different* questions about length.
    if !is_complete_temp_file(&tmp) {
        return None;
    }
    let diagnosed = match diagnose_live_file(&live) {
        // Nothing to preserve. The rename below simply puts a vault where the
        // user expects one.
        LiveFile::Absent => None,
        LiveFile::Readable => {
            // The live vault parses. The two files cannot be told apart without
            // the password, and there is none here, so nothing is decided and
            // nothing moves: the choice is the first unlock's, by the rule in the
            // module docs. Replacing a readable vault with a guess is the one
            // outcome that could lose data; keeping it silently is the other
            // (F-07).
            return None;
        }
        LiveFile::Unreadable(diagnosed) => Some(diagnosed),
        LiveFile::Unopenable(e) => {
            // Something is at the live path and this process cannot read it, so
            // it cannot be preserved either — and a file that cannot be
            // preserved is not one to rename over. Nothing has been changed.
            eprintln!("[debug] interrupted-save recovery: cannot open the live vault: {e}");
            return None;
        }
    };

    // The date the user is shown comes off the file that is about to move, so
    // it has to be read before the rename.
    let saved_at = last_written_label(&tmp);

    // 2 — preserve the file step 1 diagnosed, from the handle it was diagnosed
    // through. Never over an earlier fragment of the same name — see
    // `storage::copy_to_unclaimed_name`.
    let preserved = match diagnosed {
        Some(diagnosed) => {
            let kept = match diagnosed.preserve_in(dir) {
                Ok(path) => path,
                Err(e) => {
                    // Nothing has been changed, so there is nothing to undo.
                    eprintln!(
                        "[debug] interrupted-save recovery: cannot preserve the live vault: {e}"
                    );
                    return None;
                }
            };
            // The handle goes before the name it was opened from can be
            // replaced, as the wipe drops its own handle before it unlinks: on
            // Windows a rename over an open file depends on every holder having
            // allowed it, and this holder is us.
            drop(diagnosed);
            Some(kept)
        }
        None => None,
    };

    // 3 — put the recovered vault in place.
    if let Err(e) = std::fs::rename(&tmp, &live) {
        eprintln!("[debug] interrupted-save recovery: cannot move the recovered vault: {e}");
        return None;
    }

    Some(Recovered {
        saved_at,
        preserved,
    })
}

/// What one open of the live vault path found there.
enum LiveFile {
    /// Nothing is at that path. There is nothing to preserve.
    Absent,
    /// A vault this build can read the header of. Nothing at startup may touch
    /// it: only a password can choose between it and the temp file.
    Readable,
    /// There, and not a vault this build can make sense of — the state recovery
    /// exists for. Carries the one handle it was decided through, so the copy is
    /// of this file and not of whatever the path leads to later.
    Unreadable(DiagnosedLiveFile),
    /// Something is there that this process could not open at all: a directory
    /// on Windows, a file another process holds without read sharing, an ACL
    /// that refuses. Recovery declines — it cannot preserve what it cannot read,
    /// and the copy that used to be attempted here opened the same path with the
    /// same call and failed for the same reason.
    Unopenable(std::io::Error),
}

/// The live file as one open of it found it, and the only thing
/// [`recover_interrupted_save_in`] will preserve.
struct DiagnosedLiveFile {
    /// The handle the verdict was read from, and the handle the copy is made
    /// from. Never re-opened, and dropped before the rename that replaces the
    /// name it came from.
    file: std::fs::File,
    /// Its bytes, when the size gate let them be read whole. `None` when they
    /// could not be read at all — past the 128 MiB vault cap, or an I/O error
    /// such as a directory at the live path — in which case the copy streams
    /// through `file` instead.
    bytes: Option<Vec<u8>>,
}

impl DiagnosedLiveFile {
    /// Keeps what was diagnosed, as `vault-unreadable-<ts>.bak` in `dir`.
    ///
    /// Two sources, one open. When the diagnosis has the bytes, they *are* what
    /// was diagnosed and the copy is written from them — the strongest form of
    /// "the file that was found unreadable", since not even an in-place rewrite
    /// of the same file can change what lands in the copy. When it does not, the
    /// copy streams from the same handle, because the one reason the bytes are
    /// missing is that reading them whole is refused: a file past the vault cap
    /// must not be read whole here any more than anywhere else, and it is still
    /// copied whole, exactly as it was before.
    ///
    /// # Errors
    /// As `storage::copy_to_unclaimed_name`: every name taken, a name that
    /// cannot be claimed, or a copy that fails.
    fn preserve_in(&self, dir: &Path) -> Result<PathBuf, String> {
        match &self.bytes {
            Some(bytes) => write_to_unclaimed_name(bytes, &unreadable_copy_path(dir)),
            None => copy_handle_to_unclaimed_name(&self.file, &unreadable_copy_path(dir)),
        }
    }
}

/// Opens the live vault path once and answers the only question startup can ask
/// about it: is this a vault this build can read the header of?
///
/// **Deliberately does not check the length**, and getting this wrong is the one
/// way this module could destroy data rather than save it. A healthy live vault
/// is `HEADER_LEN + body_len()` bytes *plus* a 44-byte counter trailer whenever
/// the user has a failed attempt on record — which is to say, whenever they have
/// recently mistyped their password. Requiring an exact length here would
/// classify that perfectly good vault as damaged and replace it with whatever was
/// in the temp file. The question is the only one that matters for the live file:
/// can this build make sense of it at all? If it can, the user's password decides
/// the rest, and nothing here may touch it.
///
/// **One open, because the copy that follows is of this file.** The verdict and
/// the bytes both come off the handle this returns, which is what closes G-09 —
/// see [`recover_interrupted_save_in`]. On Unix `std` cannot open a path without
/// following a symlink at it, exactly as `security::wipe::open_candidate`
/// records; that costs this function nothing, because unlike the wipe it writes
/// nothing through the live name and compares nothing against it. The handle is
/// whatever the path resolved to at the moment of the open, the copy is of that
/// file, and the identity check the wipe needs after its own open has nothing
/// left to decide here.
fn diagnose_live_file(live: &Path) -> LiveFile {
    let file = match std::fs::File::open(live) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return LiveFile::Absent,
        Err(e) => return LiveFile::Unopenable(e),
    };
    // The size gate, then the whole file, off this handle — `read_vault_bytes_at`
    // for a file already open. A read that fails leaves no bytes and the file is
    // no vault: `None` is the copy's instruction to stream instead.
    let bytes = read_vault_bytes_from(&file).ok();
    if bytes
        .as_deref()
        .is_some_and(|bytes| format::parse_header(bytes).is_ok())
    {
        return LiveFile::Readable;
    }
    LiveFile::Unreadable(DiagnosedLiveFile { file, bytes })
}

/// Whether the file at `path` is a temp file a finished
/// [`crate::vault::storage::atomic_write`] would have produced.
///
/// The length has to be exact — `HEADER_LEN + body_len()` and nothing more —
/// and that is stricter than what [`diagnose_live_file`] asks of the live file,
/// on purpose. `parse_header`
/// accepts a buffer *at least* that long, because it has to: a live vault may
/// carry the 44-byte counter trailer. A temp file never does; `atomic_write`
/// writes the encoded container and closes the file. So a temp file that is
/// short, or that has anything at all appended, is not one this application
/// finished writing, and is not something to move on top of a user's vault.
fn is_complete_temp_file(path: &Path) -> bool {
    let Ok(bytes) = read_vault_bytes_at(path) else {
        return false;
    };
    let Ok(header) = format::parse_header(&bytes) else {
        return false;
    };
    bytes.len() == format::HEADER_LEN + header.body_len()
}

/// Whether `dir` holds a complete interrupted save: a whole vault at the temp
/// file's path, which whatever writes the vault next would write over.
///
/// `BUG-28`. Asked by the two operations that replace a vault on purpose —
/// creating one and restoring one — because "nothing is deleted" has to hold for
/// them as well.
#[must_use]
pub fn holds_an_interrupted_save_in(dir: &Path) -> bool {
    is_complete_temp_file(&dir.join(VAULT_TMP))
}

/// The name for the file recovery is about to replace: `vault-unreadable-`,
/// the time to the second, `.bak`.
///
/// This is the name the copy is *given*, not necessarily the one it gets. A
/// fragment preserved earlier in the same second already holds it, and
/// `std::fs::copy` used to write straight over that (F-10). The name is claimed
/// by `storage::claim_a_name_and_write`, under whichever of its two copies
/// [`DiagnosedLiveFile::preserve_in`] makes, and it never overwrites: a taken
/// name becomes `vault-unreadable-<ts>-2.bak`, `-3`, … up to a bound, and past
/// the bound recovery declines to run rather than destroy anything. Copying from
/// a handle rather than from a path changed what the copy is *of* and nothing
/// about how its name is taken.
///
/// **What the file under this name is**, since the name is the one thing a user
/// deciding what to delete has to go on: a copy of the file that was at the live
/// vault path and whose header this build could not parse. That is *not* the same
/// as "holds nothing". A header damaged in its first bytes leaves the encrypted
/// body behind it whole, and such a file may still hold the user's notes — which
/// is exactly why it is kept rather than deleted. What it does not have is a
/// header this build can read, so no password can open it as it stands and the
/// TPM orphan sweep can read no key name out of it ([`UNREADABLE_SUFFIX`]). It is
/// counted by Settings, offered there for secure deletion, and destroyed by the
/// panic wipe.
fn unreadable_copy_path(dir: &Path) -> PathBuf {
    let ts = Utc::now().format("%Y-%m-%d-%H%M%S").to_string();
    dir.join(format!("{UNREADABLE_PREFIX}{ts}{UNREADABLE_SUFFIX}"))
}

/// When `path` was last written, as `"2026-09-15 11:42 UTC"`.
///
/// Empty when the filesystem will not say. UTC because the vault is not open:
/// the user's display-timezone preference lives inside it, and nothing has been
/// decrypted at the point this string is built.
fn last_written_label(path: &Path) -> String {
    let Ok(modified) = std::fs::metadata(path).and_then(|m| m.modified()) else {
        return String::new();
    };
    let Ok(since_epoch) = modified.duration_since(std::time::UNIX_EPOCH) else {
        return String::new();
    };
    let Ok(secs) = i64::try_from(since_epoch.as_secs()) else {
        return String::new();
    };
    DateTime::<Utc>::from_timestamp(secs, 0)
        .map(|dt| dt.format("%Y-%m-%d %H:%M UTC").to_string())
        .unwrap_or_default()
}

// ── The unlock half of the rule ─────────────────────────────────────────────

/// Filename prefix for a vault an unlock set aside.
///
/// The prefix restore's safety copies carry, so the file is counted by Settings
/// and destroyed by the panic wipe under a name both already know — see the
/// module docs for why it is `.agamemlock` and not `.bak`.
pub const SET_ASIDE_PREFIX: &str = "vault-safety-";

/// Filename extension for that copy.
pub const SET_ASIDE_SUFFIX: &str = ".agamemlock";

/// The complete temp file beside the vault in `dir`, when an unlock of
/// `live_bytes` should try it as a second candidate — see the module docs.
///
/// Header-only. `Some` exactly when the temp file is complete, `live_bytes`
/// parses, and the two carry the same vault UUID. Every other case is `None`,
/// and `None` is what almost every unlock gets: then the unlock is an ordinary
/// one, with one derivation.
#[must_use]
pub fn interrupted_save_candidate_in(dir: &Path, live_bytes: &[u8]) -> Option<Vec<u8>> {
    let tmp = dir.join(VAULT_TMP);
    if !tmp.exists() {
        return None;
    }
    let live = format::parse_header(live_bytes).ok()?;
    let bytes = read_vault_bytes_at(&tmp).ok()?;
    let header = format::parse_header(&bytes).ok()?;
    let complete = bytes.len() == format::HEADER_LEN + header.body_len();
    (complete && header.vault_uuid == live.vault_uuid).then_some(bytes)
}

/// [`interrupted_save_candidate_in`], in the vault directory this process uses.
#[must_use]
pub fn interrupted_save_candidate(live_bytes: &[u8]) -> Option<Vec<u8>> {
    interrupted_save_candidate_in(&vault_dir().ok()?, live_bytes)
}

/// Puts the interrupted save in place of the live vault in `dir`, after an
/// unlock opened it and chose it.
///
/// `opened` is the temp file as the unlock read it. The file on disk must still
/// be byte-for-byte that — the password opened *those* bytes, and nothing else
/// may be moved into place on the strength of it.
///
/// The same order as [`recover_interrupted_save_in`], for the same reason:
/// **copy** the live file aside, then **rename** the temp file over it, so the
/// live path is never empty. The copy is of the live file as it stands,
/// counter trailer included — see the module docs.
///
/// Returns where the replaced file was kept.
///
/// # Errors
/// When the temp file changed since it was read, or the copy or the rename
/// fails. Nothing has been renamed in any of those cases.
///
/// A **failed rename** also undoes the copy it had already made, by
/// [`undo_a_copy_the_move_did_not_need`]. The live file is still at the live
/// path — a rename that fails replaces nothing — so the copy holds a second
/// duplicate of a file that is still there, and the next unlock decides the same
/// way and makes another. That is what made a held temp file cost one complete
/// vault copy per unlock attempt (G-05 in `STRESS_REPORT_02.md`, removed in #222). The copy is
/// kept, as it always was, when the live file is gone or no longer holds those
/// bytes — another instance promoting between the copy and the rename — because
/// then it is the only place those bytes are.
pub fn promote_interrupted_save_in(dir: &Path, opened: &[u8]) -> Result<PathBuf, String> {
    let tmp = dir.join(VAULT_TMP);
    let live = dir.join(VAULT_FILE);
    still_the_file_that_opened(&tmp, opened)?;
    let kept = copy_to_unclaimed_name(&live, &set_aside_copy_path(dir))?;
    if let Err(e) = std::fs::rename(&tmp, &live) {
        return Err(undo_a_copy_the_move_did_not_need(
            &kept,
            &live,
            format!("cannot move the recovered save: {e}"),
        ));
    }
    Ok(kept)
}

/// [`promote_interrupted_save_in`], in the vault directory this process uses.
///
/// # Errors
/// As [`promote_interrupted_save_in`], or when the directory does not resolve.
pub fn promote_interrupted_save(opened: &[u8]) -> Result<PathBuf, String> {
    promote_interrupted_save_in(&vault_dir()?, opened)
}

/// Moves the interrupted save in `dir` out of the temp file's path, after an
/// unlock opened the live vault instead.
///
/// `seen` is the temp file as the unlock read it; the file on disk must still
/// be exactly that. It is **copied** aside first and only then removed, so the
/// bytes exist at every instant. Removed at all because the next save would
/// otherwise write over it.
///
/// Returns where it was kept.
///
/// # Errors
/// When the temp file changed since it was read, or the copy or the removal
/// fails.
///
/// A **failed removal** undoes the copy, by
/// [`undo_a_copy_the_move_did_not_need`]. The temp file is still at its own path
/// holding the same bytes — that is what a failed removal means — so the copy is a
/// second duplicate of a file that has not gone anywhere, and the next unlock
/// finds the temp file again, decides the same way and copies it again. That is
/// how the folder grew by one complete vault copy per unlock for as long as
/// something held the temp file open (G-07 in `STRESS_REPORT_02.md`, removed in #222). Undoing it
/// needs nothing remembered between unlocks, which is why it is undone rather
/// than skipped: there is no state to survive a restart, and the directory is
/// simply left as it was.
///
/// The copy is kept, and the error says so, in the one case where the temp file
/// is no longer there or no longer holds those bytes — another instance moving
/// files in the same moment — because then it is the only file that has them.
pub fn set_aside_interrupted_save_in(dir: &Path, seen: &[u8]) -> Result<PathBuf, String> {
    let tmp = dir.join(VAULT_TMP);
    still_the_file_that_opened(&tmp, seen)?;
    let kept = copy_to_unclaimed_name(&tmp, &set_aside_copy_path(dir))?;
    if let Err(e) = std::fs::remove_file(&tmp) {
        return Err(undo_a_copy_the_move_did_not_need(
            &kept,
            &tmp,
            format!("cannot remove the temp file: {e}"),
        ));
    }
    Ok(kept)
}

/// [`set_aside_interrupted_save_in`], in the vault directory this process uses.
///
/// # Errors
/// As [`set_aside_interrupted_save_in`], or when the directory does not resolve.
pub fn set_aside_interrupted_save(seen: &[u8]) -> Result<PathBuf, String> {
    set_aside_interrupted_save_in(&vault_dir()?, seen)
}

fn still_the_file_that_opened(tmp: &Path, bytes: &[u8]) -> Result<(), String> {
    if read_vault_bytes_at(tmp)? == bytes {
        Ok(())
    } else {
        Err("the temp file changed after it was read".to_string())
    }
}

/// Undoes the safety copy of a move that then failed, and returns `why` — said
/// in full when the copy had to be kept after all.
///
/// The copy exists so that no file's contents are lost while another file takes
/// its place. When the move fails, nothing took anything's place: `source` is
/// still where it was, holding what it held, and the copy is a second complete
/// vault that buys nothing. Leaving it there is what grew the vault folder by one
/// copy per unlock for as long as a sync client, indexer or antivirus held the
/// temp file open (G-05 and G-07 in `STRESS_REPORT_02.md`, removed in #222).
///
/// **It is removed only when `source` is read back and still holds exactly the
/// copy's bytes.** That check is the whole safety of undoing: if `source` has
/// gone or changed — another instance promoted between the copy and the failure —
/// the copy is the last file holding those bytes and is kept, and the caller's
/// error says so. There is no interleaving in which this leaves the contents in
/// no file at all.
///
/// Zero-overwritten before it is unlinked, as `copy_to_unclaimed_name` overwrites
/// the copy it undoes itself: a complete vault this process created and then
/// decided against does not get to stay in free space.
fn undo_a_copy_the_move_did_not_need(copy: &Path, source: &Path, why: String) -> String {
    let Ok(copied) = read_vault_bytes_at(copy) else {
        return format!(
            "{why}; the copy at {} could not be read back",
            copy.display()
        );
    };
    if read_vault_bytes_at(source).ok().as_deref() != Some(copied.as_slice()) {
        return format!(
            "{why}; the copy at {} was kept: it is the only file holding those bytes",
            copy.display()
        );
    }
    scrub_and_remove(copy);
    why
}

/// `vault-safety-`, the time to the second, `.agamemlock` — the name given,
/// not necessarily the one taken: `storage::copy_to_unclaimed_name` never
/// overwrites, and moves to `-2`, `-3`, … when it is taken.
fn set_aside_copy_path(dir: &Path) -> PathBuf {
    let ts = Utc::now().format("%Y-%m-%d-%H%M%S").to_string();
    dir.join(format!("{SET_ASIDE_PREFIX}{ts}{SET_ASIDE_SUFFIX}"))
}

/// What the lock screen says when the password opened an interrupted save that
/// then could not be put in place, **and did not open the live vault**.
///
/// The narrower case of the two this used to cover. Here the interrupted save is
/// the only file this password opens, so putting it in place is the only way into
/// a vault — there is nothing to fall back to, nothing was moved, and the vault
/// stays locked. The attempt stays counted; `ui::lock_screen::finish_unlock`
/// holds the argument for why, and the message says so rather than letting a
/// right password read as a wrong one.
///
/// When the password opens the live vault as well, the unlock opens that and says
/// [`NOTICE_INTERRUPTED_SAVE_NOT_PROMOTED`] instead.
pub const ERR_INTERRUPTED_SAVE_NOT_MOVED: &str = "Your password opens a save that was \
     interrupted, but it could not be put in place, so nothing was changed and this attempt \
     was counted. Check that the vault folder can be written, then try again.";

/// What the main window says when the password opened **both** files, the rule
/// chose the interrupted save, and it could not be put in place — so the live
/// vault was opened instead.
///
/// The outcome this exists for is not a wrong password and must not read like
/// one: the vault is fine, the filesystem is not. Nothing is lost — both files
/// are still on disk, and the decision is postponed rather than cancelled, so the
/// next unlock makes it again. What the user has to know is that a save before
/// then writes over the file that was waiting, because `atomic_write` stages
/// every save at that same temp path.
pub const NOTICE_INTERRUPTED_SAVE_NOT_PROMOTED: &str = "A save that was interrupted could not \
be put in place, so your vault was opened as it stands. The interrupted save is still beside \
it: the next unlock tries again, and a save before then replaces it.";

/// What the lock screen says after a promotion the user declined.
///
/// It lands in the line the failures use, because that is the only line the
/// unlock screen has — but it is not a failure and must not read like one.
/// Nothing was wrong with the password and nothing was wrong with the files: the
/// user was asked whether to put an interrupted save in place of a vault this
/// password does not open, and said no. So it says what was **not** done, and
/// where that leaves them: both files are exactly as they were, and the way in is
/// the password the vault in place opens with.
///
/// The attempt is not charged — see `ui::lock_screen::decline_the_promotion`.
pub const NOTICE_PROMOTION_DECLINED: &str = "Nothing was changed: the vault in place was not \
     replaced and the interrupted save was left where it is. Try the password the vault in \
     place opens with.";

/// What the main window says when the live vault opened and the interrupted
/// save beside it could not be set aside.
///
/// One sentence about the state and one about the consequence, in the status
/// area, once per unlock — the whole of what the user can act on. There is
/// deliberately nothing to dismiss and nothing repeated within a session: what
/// used to accumulate while a holder persisted was not this notice but a complete
/// vault copy per unlock (G-07 in `STRESS_REPORT_02.md`, removed in #222), and that is what the
/// undone copy removes.
pub const NOTICE_INTERRUPTED_SAVE_LEFT: &str =
    "An interrupted save beside your vault could not be moved. Your next save replaces it.";

/// What the main window says after an unlock that had two candidates.
///
/// `kept` is where the file that did not become the vault was put. Like
/// [`recovery_notice`], a report and not an error: the user has lost nothing.
#[must_use]
pub fn unlock_recovery_notice(chosen: Candidate, kept: &Path) -> String {
    let name = kept
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    match chosen {
        // One line of the status bar each, the file name included (D10).
        Candidate::InterruptedSave => {
            format!("Interrupted save recovered. Old vault kept as {name}.")
        }
        Candidate::LiveOverOlderSave => {
            format!("An older interrupted save was found; kept as {name}.")
        }
        Candidate::LiveOverUnopenedSave | Candidate::LiveOnly => {
            format!("An unreadable interrupted save was kept as {name}.")
        }
    }
}

/// What the lock screen says after a recovery.
///
/// A report of success, not an error — see the lock screen, which paints it in
/// its own slot and its own colour rather than in the one the failures use.
#[must_use]
pub fn recovery_notice(recovered: &Recovered) -> String {
    if recovered.saved_at.is_empty() {
        "A save was interrupted. The complete copy left beside your vault has been \
         restored — enter your password to check it."
            .to_string()
    } else {
        format!(
            "A save was interrupted. The complete copy from {} has been restored — \
             enter your password to check it.",
            recovered.saved_at
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notes::model::VaultPayload;
    use crate::vault::storage::{
        encode_vault_with_password, is_vault_format_filename, EncodeOptions,
    };

    const PASS: &[u8] = b"CorrectHorse1!Battery";
    const UUID: [u8; 16] = [0x42u8; 16];

    /// Everything in `source` before the first `#[cfg(test)]` at column 0.
    ///
    /// Line-based, and that is not a style choice. `.gitattributes` exempts only
    /// `vendor/**` from end-of-line translation, so Git checks this file out
    /// with CRLF on Windows and `include_str!` hands a Windows build a string
    /// whose line endings are `\r\n`. A needle written with `\n` matches
    /// nothing there, and a scanner that then falls back to the whole file goes
    /// on to find its own needles in its own test module. Two scanners in this
    /// repository did exactly that: green here, red on Windows CI.
    ///
    /// The panic is the point. A scanner that cannot find its boundary must
    /// fail loudly rather than quietly search everything and pass.
    fn production_half(source: &str) -> Vec<&str> {
        let mut code = Vec::new();
        for line in source.lines() {
            if line == "#[cfg(test)]" {
                return code;
            }
            code.push(line);
        }
        panic!("no `#[cfg(test)]` at column 0: this scanner would have searched its own tests")
    }

    fn tmp_dir(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("agamemlock_recovery_test_{label}"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn a_vault(note: &str) -> Vec<u8> {
        let mut payload = VaultPayload::new(1_700_000_000);
        payload
            .add_note([0x01u8; 16], note, "content", 1_700_000_000)
            .unwrap();
        encode_vault_with_password(PASS, &payload, &EncodeOptions::plain(UUID, Some("V"))).unwrap()
    }

    /// The name recovery gives the file it preserves must not be one the TPM
    /// orphan sweep treats as a vault to account for.
    ///
    /// SECURITY — the two features have to be read together, which is why this
    /// test exists rather than a comment alone. The preserved file is by
    /// definition unparseable; `storage::is_vault_format_filename` fails closed
    /// on an unparseable `*.agamemlock`, so naming it that way would mean
    /// recovery permanently suppressed the orphan sweep and the key store grew
    /// without limit from then on.
    #[test]
    fn the_preserved_file_does_not_block_the_orphan_sweep() {
        let name = unreadable_copy_path(Path::new("/vaults"));
        let file_name = name.file_name().unwrap();
        assert!(
            !is_vault_format_filename(file_name),
            "{file_name:?} would put the TPM orphan sweep into its fail-closed state forever"
        );
        assert!(!UNREADABLE_SUFFIX.ends_with(".agamemlock"));
        assert_ne!(UNREADABLE_SUFFIX, ".agamemlock");
        // …and it is still recognisable as ours, so Settings can offer to
        // delete it.
        assert!(file_name.to_string_lossy().starts_with(UNREADABLE_PREFIX));
    }

    /// The whole point: a zero-filled vault beside a complete temp file is
    /// recovered, and the zeros are kept rather than destroyed.
    #[test]
    fn a_zeroed_vault_beside_a_complete_temp_file_is_recovered() {
        let dir = tmp_dir("zeroed");
        let complete = a_vault("Recovered note");
        std::fs::write(dir.join(VAULT_TMP), &complete).unwrap();
        // Exactly what `atomic_write` leaves when it is killed after the scrub.
        std::fs::write(dir.join(VAULT_FILE), vec![0u8; complete.len()]).unwrap();

        let recovered = recover_interrupted_save_in(&dir).expect("this state must be recovered");

        assert_eq!(std::fs::read(dir.join(VAULT_FILE)).unwrap(), complete);
        assert!(
            !dir.join(VAULT_TMP).exists(),
            "the temp file moved rather than being copied"
        );
        let preserved = recovered.preserved.expect("the zeros must have been kept");
        assert_eq!(
            std::fs::read(&preserved).unwrap(),
            vec![0u8; complete.len()]
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// G-09 — what recovery keeps is the file it diagnosed, not whatever has
    /// taken its place at the live path.
    ///
    /// The two steps in the order and through the structure the production
    /// function uses them — [`diagnose_live_file`], then
    /// [`DiagnosedLiveFile::preserve_in`] — with the live path replaced by a
    /// complete vault in between, which is exactly what another instance
    /// promoting an interrupted save does. The copy must hold the damaged file.
    ///
    /// Portable on purpose. The forced reproducer,
    /// `stress::lock_machine::a_recovery_copies_the_file_that_replaced_the_one_it_diagnosed`,
    /// needs a FIFO at the live path and so runs on Unix only; this drives the
    /// same window everywhere, by making the replacement itself deterministic
    /// rather than the pause that admits it.
    #[test]
    fn the_copy_holds_the_file_that_was_diagnosed_not_its_replacement() {
        let dir = tmp_dir("diagnosed_not_replacement");
        let live = dir.join(VAULT_FILE);
        // Exactly what an interrupted save leaves at the live path.
        let damaged = vec![0u8; a_vault("Note").len()];
        std::fs::write(&live, &damaged).unwrap();

        let LiveFile::Unreadable(diagnosed) = diagnose_live_file(&live) else {
            panic!("a file of zeros is not a vault this build can read");
        };

        // The other instance promotes, by the rename `recover_interrupted_save_in`
        // itself makes: a complete, decryptable vault is now at the live path.
        let promoted = a_vault("The recovered vault");
        std::fs::write(dir.join(VAULT_TMP), &promoted).unwrap();
        std::fs::rename(dir.join(VAULT_TMP), &live).unwrap();

        let kept = diagnosed
            .preserve_in(&dir)
            .expect("the diagnosed file is preserved");
        assert_eq!(
            std::fs::read(&kept).unwrap(),
            damaged,
            "G-09: the copy holds the file that replaced the one it diagnosed"
        );
        assert_ne!(std::fs::read(&kept).unwrap(), promoted);
        // …and the name is still the one Settings counts and the wipe destroys.
        let name = kept.file_name().unwrap().to_string_lossy().into_owned();
        assert!(name.starts_with(UNREADABLE_PREFIX) && name.ends_with(UNREADABLE_SUFFIX));
        // The promotion is untouched: preserving reads, and writes only its copy.
        assert_eq!(std::fs::read(&live).unwrap(), promoted);

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The copy still takes an unclaimed name, and still never overwrites, now
    /// that it is written from the diagnosis rather than copied from the path.
    ///
    /// #181's claim is the same claim: `create_new` for each of
    /// `vault-unreadable-<ts>.bak`, `…-2.bak`, … and a bound past which nothing
    /// is destroyed. Copying from a handle changed what the copy is *of* and had
    /// no business changing that, so both halves are asserted here over the new
    /// path — the taken name, and the bound.
    #[test]
    fn the_copy_claims_a_free_name_and_never_overwrites() {
        use crate::vault::storage::MAX_COPY_NAME_ATTEMPTS;

        let dir = tmp_dir("diagnosed_copy_name_claim");
        let live = dir.join(VAULT_FILE);
        let damaged = vec![0xAAu8; 200];
        std::fs::write(&live, &damaged).unwrap();

        // This second's name, and the next second's, are taken: whichever the
        // copy asks for, something is already there.
        let now = chrono::Utc::now();
        let mut taken = Vec::new();
        for ts in [now, now + chrono::Duration::seconds(1)] {
            let name = format!(
                "{UNREADABLE_PREFIX}{}{UNREADABLE_SUFFIX}",
                ts.format("%Y-%m-%d-%H%M%S")
            );
            std::fs::write(dir.join(&name), b"an earlier fragment").unwrap();
            taken.push(dir.join(name));
        }

        let LiveFile::Unreadable(diagnosed) = diagnose_live_file(&live) else {
            panic!("a file of 0xAA is not a vault this build can read");
        };
        let kept = diagnosed.preserve_in(&dir).expect("a free name is found");
        for path in &taken {
            assert_eq!(
                std::fs::read(path).unwrap(),
                b"an earlier fragment",
                "the copy wrote over a name that was taken"
            );
            assert_ne!(&kept, path);
        }
        assert_eq!(std::fs::read(&kept).unwrap(), damaged);

        // And the bound: every name taken means no copy, not a loop and not an
        // overwrite.
        for ts in [now, now + chrono::Duration::seconds(1)] {
            let stamp = ts.format("%Y-%m-%d-%H%M%S");
            for n in 1..=MAX_COPY_NAME_ATTEMPTS {
                let name = if n == 1 {
                    format!("{UNREADABLE_PREFIX}{stamp}{UNREADABLE_SUFFIX}")
                } else {
                    format!("{UNREADABLE_PREFIX}{stamp}-{n}{UNREADABLE_SUFFIX}")
                };
                let path = dir.join(name);
                if !path.exists() {
                    std::fs::write(path, b"taken").unwrap();
                }
            }
        }
        let LiveFile::Unreadable(diagnosed) = diagnose_live_file(&live) else {
            panic!("a file of 0xAA is not a vault this build can read");
        };
        assert!(
            diagnosed.preserve_in(&dir).is_err(),
            "with every name taken the copy must fail rather than overwrite"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A live file past the vault size cap is diagnosed without being read
    /// whole, and is still preserved whole.
    ///
    /// The gate is why the diagnosis cannot always hand the copy its bytes, and
    /// the reason the copy has a second source at all: the handle. Sparse, so no
    /// 128 MiB is spent producing it; the copy it makes is real, and its length is
    /// the assertion — the bytes are zeros either way.
    #[test]
    fn an_oversized_live_file_is_diagnosed_unread_and_still_preserved_whole() {
        let dir = tmp_dir("diagnosed_oversized");
        let live = dir.join(VAULT_FILE);
        let len = format::MAX_VAULT_FILE_BYTES + 1;
        std::fs::File::create(&live).unwrap().set_len(len).unwrap();

        let LiveFile::Unreadable(diagnosed) = diagnose_live_file(&live) else {
            panic!("a file past the cap cannot be read, so it is no readable vault");
        };
        assert!(
            diagnosed.bytes.is_none(),
            "the size gate no longer stops the live file being read whole"
        );

        let kept = diagnosed.preserve_in(&dir).expect("it is still preserved");
        assert_eq!(
            std::fs::metadata(&kept).unwrap().len(),
            len,
            "the copy must hold the whole file, as it did before"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A missing live vault with a complete temp file beside it is the same
    /// state, and needs nothing preserved.
    #[test]
    fn a_missing_vault_beside_a_complete_temp_file_is_recovered() {
        let dir = tmp_dir("missing");
        let complete = a_vault("Recovered note");
        std::fs::write(dir.join(VAULT_TMP), &complete).unwrap();

        let recovered = recover_interrupted_save_in(&dir).expect("this state must be recovered");
        assert_eq!(std::fs::read(dir.join(VAULT_FILE)).unwrap(), complete);
        assert_eq!(recovered.preserved, None);

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The undo a failed move makes, stated over its own contract: the copy goes
    /// only when the file it was copied from is still there holding exactly those
    /// bytes, and the error says so whenever it stays.
    ///
    /// This is what keeps the folder from growing by a complete vault copy per
    /// unlock while something holds the temp file open (G-05 and G-07 in
    /// `STRESS_REPORT_02.md`, removed in #222), and what keeps that undo from
    /// ever being the
    /// deletion of the last file holding those bytes.
    #[test]
    fn a_copy_is_undone_only_while_the_file_it_copied_still_holds_those_bytes() {
        let dir = tmp_dir("undo_copy");
        let bytes = a_vault("The moved file");
        let source = dir.join("source.agamemlock");
        let copy = dir.join("copy.agamemlock");

        // Still there, byte for byte: the copy buys nothing and goes.
        std::fs::write(&source, &bytes).unwrap();
        std::fs::write(&copy, &bytes).unwrap();
        let why = undo_a_copy_the_move_did_not_need(&copy, &source, "the move failed".to_string());
        assert_eq!(why, "the move failed", "the undo must not pad the reason");
        assert!(!copy.exists(), "the copy was left behind");
        assert_eq!(std::fs::read(&source).unwrap(), bytes, "the source went");

        // Changed under it — another instance moved files in the same moment.
        // The copy is the only file holding the old bytes, so it stays.
        std::fs::write(&copy, &bytes).unwrap();
        std::fs::write(&source, a_vault("Something else")).unwrap();
        let why = undo_a_copy_the_move_did_not_need(&copy, &source, "the move failed".to_string());
        assert!(
            copy.exists(),
            "the last file holding those bytes was deleted"
        );
        assert!(why.contains("was kept"), "{why}");

        // Gone under it: the same, and for the same reason.
        std::fs::remove_file(&source).unwrap();
        let why = undo_a_copy_the_move_did_not_need(&copy, &source, "the move failed".to_string());
        assert!(
            copy.exists(),
            "the last file holding those bytes was deleted"
        );
        assert!(why.contains("was kept"), "{why}");
        assert_eq!(std::fs::read(&copy).unwrap(), bytes);

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A healthy vault wins, whatever is in the temp file.
    #[test]
    fn a_healthy_vault_is_never_replaced() {
        let dir = tmp_dir("healthy");
        let live = a_vault("The real vault");
        let stray = a_vault("A stray temp file");
        std::fs::write(dir.join(VAULT_FILE), &live).unwrap();
        std::fs::write(dir.join(VAULT_TMP), &stray).unwrap();

        assert_eq!(recover_interrupted_save_in(&dir), None);

        // Nothing moved, nothing was deleted, nothing was renamed.
        assert_eq!(std::fs::read(dir.join(VAULT_FILE)).unwrap(), live);
        assert_eq!(std::fs::read(dir.join(VAULT_TMP)).unwrap(), stray);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A live vault carrying a counter trailer is healthy, and must not be
    /// mistaken for a damaged one because it is 44 bytes longer than the body
    /// its header describes.
    #[test]
    fn a_vault_with_a_counter_trailer_is_healthy() {
        let dir = tmp_dir("trailer");
        let mut live = a_vault("The real vault");
        live.extend_from_slice(&[0u8; crate::vault::format::COUNTER_TRAILER_LEN]);
        std::fs::write(dir.join(VAULT_FILE), &live).unwrap();
        std::fs::write(dir.join(VAULT_TMP), a_vault("A stray temp file")).unwrap();

        assert_eq!(recover_interrupted_save_in(&dir), None);
        assert_eq!(std::fs::read(dir.join(VAULT_FILE)).unwrap(), live);

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A temp file that is not a complete container is left alone, whatever the
    /// live vault looks like.
    #[test]
    fn an_incomplete_temp_file_is_never_moved_into_place() {
        let complete = a_vault("Note");

        for (label, tmp_bytes) in [
            ("garbage", b"incomplete-write-garbage".to_vec()),
            ("empty", Vec::new()),
            ("truncated", complete[..complete.len() - 1].to_vec()),
            ("header_only", complete[..format::HEADER_LEN].to_vec()),
            ("trailing_bytes", {
                let mut b = complete.clone();
                b.extend_from_slice(b"extra");
                b
            }),
        ] {
            let dir = tmp_dir(&format!("incomplete_{label}"));
            std::fs::write(dir.join(VAULT_TMP), &tmp_bytes).unwrap();
            std::fs::write(dir.join(VAULT_FILE), vec![0u8; 64]).unwrap();

            assert_eq!(
                recover_interrupted_save_in(&dir),
                None,
                "a {label} temp file must not be moved into place"
            );
            // And the damaged live vault is still exactly where it was, because
            // recovery that declines must change nothing at all.
            assert_eq!(std::fs::read(dir.join(VAULT_FILE)).unwrap(), vec![0u8; 64]);
            assert_eq!(std::fs::read(dir.join(VAULT_TMP)).unwrap(), tmp_bytes);

            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    /// No temp file at all is the ordinary case and must be cheap and silent.
    #[test]
    fn a_directory_with_no_temp_file_is_left_alone() {
        let dir = tmp_dir("notmp");
        let live = a_vault("The real vault");
        std::fs::write(dir.join(VAULT_FILE), &live).unwrap();

        assert_eq!(recover_interrupted_save_in(&dir), None);
        assert_eq!(std::fs::read(dir.join(VAULT_FILE)).unwrap(), live);

        // …and so is an empty directory, and one that does not exist.
        let empty = tmp_dir("empty");
        assert_eq!(recover_interrupted_save_in(&empty), None);
        let gone = std::env::temp_dir().join("agamemlock_recovery_test_absent");
        let _ = std::fs::remove_dir_all(&gone);
        assert_eq!(recover_interrupted_save_in(&gone), None);

        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&empty);
    }

    /// Recovery never ends with nothing at the live vault path.
    ///
    /// Asserted over every outcome rather than over the happy one: whether
    /// recovery succeeds, declines or fails, a user who looks in that directory
    /// afterwards must find a vault where they expect one — or, if there was
    /// none to begin with, must still have the complete copy beside it.
    #[test]
    fn the_live_path_is_never_left_empty() {
        let complete = a_vault("Note");

        // Success.
        let dir = tmp_dir("never_empty_ok");
        std::fs::write(dir.join(VAULT_TMP), &complete).unwrap();
        std::fs::write(dir.join(VAULT_FILE), vec![0u8; 32]).unwrap();
        assert!(recover_interrupted_save_in(&dir).is_some());
        assert!(dir.join(VAULT_FILE).exists());
        let _ = std::fs::remove_dir_all(&dir);

        // Declined, because the temp file is not complete.
        let dir = tmp_dir("never_empty_declined");
        std::fs::write(dir.join(VAULT_TMP), b"garbage").unwrap();
        std::fs::write(dir.join(VAULT_FILE), vec![0u8; 32]).unwrap();
        assert!(recover_interrupted_save_in(&dir).is_none());
        assert!(dir.join(VAULT_FILE).exists());
        let _ = std::fs::remove_dir_all(&dir);

        // Failed at the copy: the live path is a directory, so `fs::copy`
        // refuses it. Nothing is changed and the temp file survives for the
        // next startup to try again.
        let dir = tmp_dir("never_empty_copy_fails");
        std::fs::write(dir.join(VAULT_TMP), &complete).unwrap();
        std::fs::create_dir(dir.join(VAULT_FILE)).unwrap();
        assert!(recover_interrupted_save_in(&dir).is_none());
        assert!(dir.join(VAULT_FILE).exists());
        assert_eq!(
            std::fs::read(dir.join(VAULT_TMP)).unwrap(),
            complete,
            "a failed recovery must leave the complete copy where it was"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A second attempt after a failed one still recovers, and does not lose
    /// the first attempt's preserved copy.
    #[test]
    fn a_retry_after_a_failure_still_recovers() {
        let dir = tmp_dir("retry");
        let complete = a_vault("Note");
        std::fs::write(dir.join(VAULT_TMP), &complete).unwrap();
        std::fs::write(dir.join(VAULT_FILE), vec![0u8; 32]).unwrap();

        // Stage the debris a failed rename would leave: a preserved copy that
        // is already there when recovery runs again.
        let stale = dir.join(format!(
            "{UNREADABLE_PREFIX}2026-01-01-000000{UNREADABLE_SUFFIX}"
        ));
        std::fs::write(&stale, vec![0u8; 32]).unwrap();

        assert!(recover_interrupted_save_in(&dir).is_some());
        assert_eq!(std::fs::read(dir.join(VAULT_FILE)).unwrap(), complete);
        assert!(stale.exists(), "an earlier preserved copy is not destroyed");

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The notice reads as a report of success and names when the recovered
    /// copy was written.
    #[test]
    fn the_notice_says_what_happened_and_when() {
        let with_date = Recovered {
            saved_at: "2026-09-15 11:42 UTC".to_string(),
            preserved: None,
        };
        let notice = recovery_notice(&with_date);
        assert!(notice.contains("2026-09-15 11:42 UTC"), "{notice}");
        assert!(notice.contains("restored"), "{notice}");
        // Never the vocabulary of a failure: the user has lost nothing.
        for alarming in ["error", "failed", "damaged", "corrupt", "wrong"] {
            assert!(
                !notice.to_lowercase().contains(alarming),
                "the notice reads as an error: {notice}"
            );
        }

        // A filesystem that will not give a date still produces a usable line.
        let undated = Recovered {
            saved_at: String::new(),
            preserved: None,
        };
        let notice = recovery_notice(&undated);
        assert!(notice.contains("restored"), "{notice}");
        assert!(!notice.contains("from  "), "{notice}");
    }

    /// Recovery reads headers and nothing else: no password is taken, and no
    /// call to the vault decryptor appears in this file.
    ///
    /// The second half is the same machine check `security::attempts` applies
    /// across `src/`, asserted here as well so that this module's own promise
    /// is testable where the promise is made.
    #[test]
    fn recovery_never_decrypts_anything() {
        let source = include_str!("recovery.rs");
        let call = concat!("decode_", "vault(");
        let call_real = concat!("decode_", "vault_real(");
        for line in production_half(source) {
            let trimmed = line.trim_start();
            if trimmed.starts_with("//") || trimmed.starts_with('*') {
                continue;
            }
            assert!(
                !line.contains(call) && !line.contains(call_real),
                "recovery must not decrypt: {}",
                line.trim()
            );
        }
        // …and no function in the production half takes a password. The
        // module's own prose says "password" many times; what must not exist is
        // a parameter.
        for line in production_half(source) {
            if line.trim_start().starts_with("fn ") || line.trim_start().starts_with("pub fn ") {
                assert!(
                    !line.contains("password"),
                    "recovery must take no password: {}",
                    line.trim()
                );
            }
        }
    }
}
