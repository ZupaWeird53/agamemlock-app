//! Work that is too slow for the UI thread, and the one way it is run.
//!
//! # Why
//!
//! Argon2id at the default profile's m=256 MiB costs roughly 0.6 s on the
//! machine the last audit used, and several seconds on a low-end laptop or an
//! ARM64 tablet — both of which the Store reaches, and for both of which the
//! release pipeline builds. Every one of those seconds used to be spent on the
//! UI thread: no repaint, no progress, the button not even changing state, and
//! Windows painting "Not Responding" over a password box. It happened at
//! unlock, at vault creation, at both restore steps, at a password
//! change, at both TPM toggles and at backup.
//!
//! # One mechanism
//!
//! There is one [`Job`] enum, one [`run`] that executes it, one [`spawn`] that
//! puts it on a thread, and one [`Pending`] the UI holds while it is out. Nine
//! variations of this would have been nine chances to get the wiping or the
//! ordering wrong.
//!
//! [`run`] takes only the data in its `Job` and returns only an [`Outcome`]. It
//! cannot see `App`, cannot touch the UI, and holds no reference to anything the
//! UI thread owns — which is what makes it safe to leave running when the thing
//! that asked for it has gone away.
//!
//! # What moved, beyond the derivation
//!
//! Worth naming rather than leaving to be discovered. A password change and the
//! two TPM toggles each perform **three** derivations with file and hardware
//! work between them, and the user is entitled to one uninterrupted operation
//! from submit to outcome rather than three separate freezes. So those jobs run
//! end to end on the worker, and that carries two things with them:
//!
//! * **File writes.** `write_vault_bytes`, `atomic_write` and the restore's
//!   safety copy now happen on the worker. The UI thread releases the Windows
//!   vault-file lock *before* spawning and re-acquires it when the outcome
//!   lands, so the handle never crosses a thread — but the vault file is
//!   unlocked for the duration of the job (seconds) rather than for the
//!   duration of a rename (milliseconds). That lock is a best-effort barrier
//!   against deletion by another process, and this widens its gap.
//! * **NCrypt calls.** Sealing, deleting and sweeping TPM keys now happen on the
//!   worker. Each of those functions opens its own provider handle and frees it
//!   before returning, sharing no state with any other call, so moving them off
//!   the UI thread changes which thread makes the call and nothing else.
//!
//! # Secrets
//!
//! Every password in a `Job` is a [`Zeroizing<String>`], so it is wiped when the
//! job is dropped — on the success path, on every failure path, and on the path
//! where nobody is listening any more. Derived keys travel inside
//! [`kdf::SessionKey`], whose bytes live in the memory-locked, zeroize-on-drop
//! `DerivedKey` guard.
//!
//! **An in-flight result nobody is waiting for** is the case worth stating
//! plainly, because it is reachable: the user closes the window, or locks the
//! vault, while a derivation is running. The UI drops [`Pending`], which drops
//! the `Receiver`. The worker then finishes and calls `send`, which fails and
//! hands the `Outcome` back inside the `SendError`; that value is dropped
//! immediately, running the same `Drop` impls. A value already queued when the
//! receiver was dropped is destroyed by the channel itself, which also runs
//! `Drop`. Either way the secret is wiped by the type rather than by anybody
//! remembering to wipe it.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender};

use zeroize::Zeroizing;

use crate::crypto::kdf::SessionKey;
use crate::crypto::recovery_code::RecoveryCode;
use crate::notes::model::VaultPayload;
use crate::security::attempts::ChargedAttempt;
use crate::vault::error::UnlockFailure;
use crate::vault::storage::{self, EncodeOptions, UnlockResult};

// ── What can be asked for ────────────────────────────────────────────────────

/// A unit of work for the background thread.
///
/// Every variant owns everything it needs. Nothing borrows from `App`, and no
/// variant carries a handle — the vault file lock in particular stays on the UI
/// thread, released before the job starts and re-acquired after it ends.
pub enum Job {
    /// Open the live vault with a password the user typed.
    ///
    /// `interrupted_save` is the complete temp file an interrupted save left
    /// beside the vault, when there is one to decide about — see
    /// `vault::recovery`. `None` on every ordinary unlock, which then derives
    /// exactly once.
    Unlock {
        password: Zeroizing<String>,
        vault_bytes: Vec<u8>,
        interrupted_save: Option<Vec<u8>>,
    },
    /// Derive a key for a brand-new vault, encode it and write it.
    CreateVault {
        password: Zeroizing<String>,
        vault_name: String,
        vault_uuid: [u8; 16],
        created_at: i64,
    },
    /// Open a backup file the user picked, to read its payload out.
    ///
    /// `recovery_code` is `Some` exactly when the file's header says it needs
    /// one — the restore flow reads that flag and only then asks. The code is
    /// already parsed: `RecoveryCode` can only be built by
    /// `RecoveryCode::parse`, so a mistyped one never reaches this job and
    /// therefore never reaches a derivation.
    OpenBackup {
        password: Zeroizing<String>,
        /// Self-wiping by type, like every other secret in this enum. `Option`
        /// rather than a flag plus a value, so there is no state in which a
        /// code is expected and absent.
        recovery_code: Option<RecoveryCode>,
        backup_bytes: Vec<u8>,
    },
    /// Re-encrypt an opened backup under a new device password and put it in
    /// place, keeping the vault it replaced as a safety copy.
    RestoreVault {
        payload: Box<VaultPayload>,
        vault_uuid: [u8; 16],
        vault_name: Option<String>,
        new_password: Zeroizing<String>,
    },
    /// Re-encrypt the open vault into a file of the user's choosing.
    ///
    /// Two secrets, both required to open what this writes: `password`, and
    /// `recovery_code` — drawn fresh for this one file and never reused. See
    /// `backup::restore::backup_vault`.
    Backup {
        payload: Box<VaultPayload>,
        vault_uuid: [u8; 16],
        vault_name: Option<String>,
        password: Zeroizing<String>,
        /// Self-wiping by type: `RecoveryCode` zeroizes and unlocks its pages on
        /// drop, so it needs no `Zeroizing` around it and must not be put in a
        /// plain `String`.
        recovery_code: RecoveryCode,
        dest: PathBuf,
    },
    /// Re-encrypt the vault under a new master password and adopt the result.
    /// Two derivations (`OPT-01`), one job.
    ChangePassword {
        current: Zeroizing<String>,
        new: Zeroizing<String>,
        vault_bytes: Vec<u8>,
    },
    /// Bind the vault to this machine's TPM. Two derivations, one job.
    EnableTpm {
        password: Zeroizing<String>,
        vault_bytes: Vec<u8>,
    },
    /// Remove the binding. Two derivations, one job.
    DisableTpm {
        password: Zeroizing<String>,
        vault_bytes: Vec<u8>,
    },
    /// Verify the master password before screen-capture protection is turned
    /// on (`REL-04`). One derivation, through the same decoder the TPM toggles
    /// verify with; the setting itself is written by the UI thread once the
    /// password has been proved, through the save every other setting uses.
    EnableCapture {
        password: Zeroizing<String>,
        vault_bytes: Vec<u8>,
    },
    /// The same, before it is turned off.
    DisableCapture {
        password: Zeroizing<String>,
        vault_bytes: Vec<u8>,
    },
}

/// Which operation a [`Pending`] is waiting on.
///
/// Carried separately from the `Job` because the job is moved onto the worker
/// and the UI still has to know what it asked for — which dialog is busy, and
/// what its button should say while it waits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Unlock,
    CreateVault,
    OpenBackup,
    RestoreVault,
    Backup,
    ChangePassword,
    EnableTpm,
    DisableTpm,
    EnableCapture,
    DisableCapture,
}

impl Kind {
    /// What the submit button says while the job is out.
    ///
    /// A word and an ellipsis, in the place the button's own label was. There
    /// is deliberately no overlay and no spinner: the change the user needs to
    /// see is that the control they pressed is busy, and moving it is the whole
    /// of that.
    #[must_use]
    pub fn busy_label(self) -> &'static str {
        match self {
            Self::Unlock | Self::OpenBackup => crate::i18n::t().busy_opening,
            Self::CreateVault => crate::i18n::t().busy_creating,
            Self::RestoreVault => crate::i18n::t().busy_restoring,
            Self::Backup => crate::i18n::t().busy_encrypting,
            Self::ChangePassword => crate::i18n::t().busy_changing,
            Self::EnableTpm | Self::EnableCapture => crate::i18n::t().busy_enabling,
            Self::DisableTpm | Self::DisableCapture => crate::i18n::t().busy_disabling,
        }
    }

    /// Whether this operation may be part-way through changing durable state.
    ///
    /// **`M-10`'s hard guard.** The auto-lock may be deferred behind a job, and
    /// since `M-10` that deferral is bounded — but only for a job this answers
    /// `false` for. **No operation that writes may ever be interrupted by a
    /// lock**: §6.7 and §7.3 are built on a save that either lands whole or
    /// leaves the previous file byte for byte, and a teardown dropped into the
    /// middle of one is exactly the corruption those sections exist to prevent.
    /// So an operation that writes defers the lock for as long as it takes, and
    /// that is the right answer rather than a gap.
    ///
    /// **The question is about the operation, not about the body of
    /// [`run`].** This is where the obvious reading goes wrong, and `Unlock` is
    /// the case that makes the point: its body is a key derivation and a decode,
    /// which touch no file at all — and it is still a writing operation, because
    /// `security::attempts::charge` writes the counter trailer into the vault
    /// file **before** the job is spawned (`ChargedAttempt::state` is documented
    /// as *the state the charge wrote*) and the outcome puts it back
    /// afterwards. A lock landing between those two points leaves the counter
    /// charged for an attempt that was in fact succeeding, which is
    /// security-state corruption of precisely the kind this project forbids.
    /// `OpenBackup` is the same shape one layer over, against the machine-local
    /// Restore counter. Read each variant as "what is written anywhere between
    /// the decision to start it and the application of its outcome".
    ///
    /// **Anything not explicitly answered here is a compile error, not a
    /// default.** One arm per variant, and they stay one arm per variant: the
    /// point of the match is that a new `Kind` does not compile until somebody
    /// has decided, and merging the arms into a pattern list would make the next
    /// variant's answer a default instead of a decision. Same shape, same
    /// reason, as [`Outcome::failed`] below — and the reason this is not a
    /// `bool` field on the job, a `Default` impl or a trait with a blanket impl,
    /// each of which would answer for the next variant without being asked.
    #[must_use]
    #[allow(clippy::match_same_arms)]
    pub fn writes(self) -> bool {
        match self {
            // Writes. The counter trailer is charged into the vault file before
            // the job starts and restored after it — see the note above. The
            // derivation in the middle is not what makes the answer.
            Self::Unlock => true,
            // Writes: `storage::write_vault_bytes` creates the vault file.
            Self::CreateVault => true,
            // Writes. The body only decodes a backup the user picked — but
            // `ui::main_window`'s restore dialog charges the machine-local
            // Restore counter (DPAPI + registry) before the spawn and refunds or
            // clears it when the outcome lands. Same bracket as `Unlock`.
            Self::OpenBackup => true,
            // Writes: the new vault, and the safety copy of the one it replaces.
            Self::RestoreVault => true,
            // Writes: the backup file, through a temp file and a rename.
            Self::Backup => true,
            // Writes: the vault, re-encrypted under the new password.
            Self::ChangePassword => true,
            // Writes: the vault, and creates a TPM key before it.
            Self::EnableTpm => true,
            // Writes: the vault, then deletes a TPM key and sweeps orphans.
            Self::DisableTpm => true,
            // **Does not write.** The reason is the whole bracket rather than
            // the body alone: the job only decodes the vault bytes it was
            // handed to prove the password, touches no file and no key store,
            // nothing is charged before it is spawned, and the setting is saved
            // on the UI thread *after* the outcome
            // (`ui::main_window::finish_capture_toggle`). An outcome abandoned
            // by a lock costs the toggle, which the user can ask for again.
            Self::EnableCapture => false,
            // The same.
            Self::DisableCapture => false,
        }
    }
}

impl Job {
    /// The [`Kind`] this job will be remembered by.
    #[must_use]
    pub fn kind(&self) -> Kind {
        match self {
            Self::Unlock { .. } => Kind::Unlock,
            Self::CreateVault { .. } => Kind::CreateVault,
            Self::OpenBackup { .. } => Kind::OpenBackup,
            Self::RestoreVault { .. } => Kind::RestoreVault,
            Self::Backup { .. } => Kind::Backup,
            Self::ChangePassword { .. } => Kind::ChangePassword,
            Self::EnableTpm { .. } => Kind::EnableTpm,
            Self::DisableTpm { .. } => Kind::DisableTpm,
            Self::EnableCapture { .. } => Kind::EnableCapture,
            Self::DisableCapture { .. } => Kind::DisableCapture,
        }
    }

    /// What a job that never reached a worker comes back as: its own failure
    /// (`BUG-31`).
    ///
    /// An outcome rather than silence, so that it goes through the handler every
    /// other failure of this operation goes through — the screen that asked says
    /// so, an attempt charged for a password nothing has tested is given back by
    /// the rule for [`UnlockFailure::Internal`], and a restore gets its decrypted
    /// backup back to try again with (`BUG-02`).
    fn not_run(self) -> Outcome {
        let why = crate::i18n::t().job_lost.to_owned();
        match self {
            Self::Unlock { .. } => Outcome::Unlock(Err(UnlockFailure::Internal(why))),
            Self::CreateVault { .. } => Outcome::CreateVault(Err(why)),
            Self::OpenBackup { .. } => Outcome::OpenBackup(Err(UnlockFailure::Internal(why))),
            Self::RestoreVault { payload, .. } => Outcome::RestoreVault(Err(RestoreFailed {
                message: why,
                payload,
            })),
            Self::Backup { .. } => Outcome::Backup(Err(why)),
            Self::ChangePassword { .. } => {
                Outcome::ChangePassword(Err(UnlockFailure::Internal(why)))
            }
            Self::EnableTpm { .. } => Outcome::EnableTpm(Err(UnlockFailure::Internal(why))),
            Self::DisableTpm { .. } => Outcome::DisableTpm(Err(UnlockFailure::Internal(why))),
            Self::EnableCapture { .. } => Outcome::EnableCapture(Err(UnlockFailure::Internal(why))),
            Self::DisableCapture { .. } => {
                Outcome::DisableCapture(Err(UnlockFailure::Internal(why)))
            }
        }
    }
}

// ── What comes back ──────────────────────────────────────────────────────────

/// A vault that opened, and the key it opened under.
///
/// Carries the header facts as well as the payload. They are plaintext and the
/// worker has already parsed the header to decode the body, so reading them
/// here costs nothing — and it keeps the UI thread from having to stash three
/// values across the frames the job is out, which is three more things to
/// forget to clear.
pub struct Opened {
    pub payload: Box<VaultPayload>,
    pub key: SessionKey,
    pub vault_uuid: Option<[u8; 16]>,
    pub vault_name: Option<String>,
    pub tpm_key_name: Option<String>,
    /// When an interrupted save was a second candidate: which file opened, and
    /// the temp file's bytes as the worker read them. The UI thread moves the
    /// files — promoting the temp file or setting it aside — only after
    /// checking the file on disk is still exactly these bytes.
    pub interrupted_save: Option<(storage::Candidate, Vec<u8>)>,
    /// The live vault, when this same password opened it too and the rule still
    /// chose the interrupted save.
    ///
    /// What the UI thread opens when the promotion cannot be carried out, rather
    /// than refusing a password that is right — see
    /// `ui::lock_screen::finish_unlock`. `None` on every other unlock, including
    /// every one where the live file did not open.
    pub live_fallback: Option<LiveFallback>,
}

/// The live vault as [`Opened`] would have carried it, for the unlock that has
/// to fall back to it.
///
/// Every field of `Opened` that describes *which file opened* has a counterpart
/// here, and [`Opened::open_the_live_vault_instead`] is the one place they are
/// swapped in: a field added to `Opened` that answers "which file is this?"
/// belongs here and in that method too.
pub struct LiveFallback {
    pub payload: Box<VaultPayload>,
    /// The live file's key, when it is not the one [`Opened::key`] already holds
    /// — see `storage::LiveAlsoOpened::key`.
    pub key: Option<SessionKey>,
    pub vault_uuid: Option<[u8; 16]>,
    pub vault_name: Option<String>,
    pub tpm_key_name: Option<String>,
}

impl Opened {
    /// Whether settling this unlock would put an interrupted save in place of a
    /// live vault that the typed password does **not** open.
    ///
    /// The one question `ui::lock_screen::finish_unlock` has to ask before it
    /// moves a file, and it is answered by two facts this outcome already
    /// carries: the rule chose the interrupted save, and there is no live
    /// fallback. The second is the load-bearing half —
    /// `storage::Decoded::live_also_opened` is `Some` only where the live file's
    /// own header HMAC verified under the typed password, so `None` here means
    /// this password proved nothing whatever about the file the promotion would
    /// replace. See `vault::recovery`'s module docs for the rule and for why the
    /// answer is a confirmation rather than a refusal.
    ///
    /// It is decided here, beside the fields, rather than at the call site: the
    /// mirror operation [`Self::open_the_live_vault_instead`] lives here for the
    /// same reason, and a future field that changes which file is which must be
    /// answered in both places.
    #[must_use]
    pub fn a_promotion_would_replace_an_unopened_vault(&self) -> bool {
        matches!(
            self.interrupted_save,
            Some((storage::Candidate::InterruptedSave, _))
        ) && self.live_fallback.is_none()
    }

    /// Replaces the vault this outcome opened with the live vault it also
    /// opened, and says what is now at the live path is that file.
    ///
    /// The interrupted save's payload is dropped — and so zeroized — here, at
    /// the moment the unlock stops being about it.
    pub fn open_the_live_vault_instead(&mut self, live: LiveFallback) {
        self.payload = live.payload;
        if let Some(key) = live.key {
            self.key = key;
        }
        self.vault_uuid = live.vault_uuid;
        self.vault_name = live.vault_name;
        self.tpm_key_name = live.tpm_key_name;
        // The decision this outcome carried was about a file that has not
        // moved; nothing after this point may act on it again.
        self.interrupted_save = None;
        self.live_fallback = None;
    }
}

/// A vault that was rewritten in place under a key the session should adopt.
pub struct Rewritten {
    pub key: SessionKey,
    /// The TPM key name this rewrite created, for `EnableTpm`.
    pub tpm_key_name: Option<String>,
}

/// A restore that did not land, and the backup it was restoring.
///
/// `BUG-02` — the job takes the session's only decrypted copy of the backup
/// (`App::restore_payload`), and the dialog that reopens after a failure offers
/// to try again. When the failure kept the copy, the retry found nothing to
/// restore and the button did nothing, silently; the way out was to open the
/// backup again — its password, its recovery code, and an attempt charged
/// against it. The copy comes back here instead. It is the same allocation, not
/// a second one, and `VaultPayload` wipes itself when it is dropped, so an
/// outcome nobody collects (a lock that abandoned the job) still wipes it.
pub struct RestoreFailed {
    /// Why the restore did not land, for the dialog.
    pub message: String,
    /// The decrypted backup the job was handed, returned unchanged.
    pub payload: Box<VaultPayload>,
}

/// The result of one [`Job`].
///
/// One variant per `Job` variant, so the UI's dispatcher is an exhaustive match
/// and an outcome cannot be handled by the wrong screen.
pub enum Outcome {
    Unlock(Result<Opened, UnlockFailure>),
    CreateVault(Result<Opened, String>),
    OpenBackup(Result<Box<VaultPayload>, UnlockFailure>),
    /// The path of the safety copy the restore wrote.
    /// `Ok` is where the replaced vault was kept. `Err` hands the decrypted
    /// backup back with the reason (`BUG-02`), so the dialog that reopens can
    /// retry without the backup being opened again.
    RestoreVault(Result<PathBuf, RestoreFailed>),
    Backup(Result<(), String>),
    ChangePassword(Result<Rewritten, UnlockFailure>),
    EnableTpm(Result<Rewritten, UnlockFailure>),
    DisableTpm(Result<Rewritten, UnlockFailure>),
    /// `Ok` when the master password was proved.
    EnableCapture(Result<(), UnlockFailure>),
    DisableCapture(Result<(), UnlockFailure>),
}

impl Outcome {
    /// Whether this outcome is a failure — the discriminant of the `Result` it
    /// carries, and nothing else.
    ///
    /// This is what a deferred lock reports on: whether the operation it waited
    /// for completed is a fact about that operation's own outcome, never about
    /// which of the UI's error fields happens to be non-empty (G-02 in
    /// `STRESS_REPORT_02.md`, removed in #222). See
    /// [`crate::app::App::request_lock`].
    ///
    /// Exhaustive on purpose, like `App::apply_job_outcome`: a new variant is a
    /// compile error here until somebody says whether it can fail.
    #[must_use]
    // One arm per variant, and they stay one arm per variant: the point of the
    // match is that a new `Outcome` does not compile until somebody has said
    // whether it can fail, and merging the arms into a pattern list would make
    // the next variant's answer a default instead of a decision.
    #[allow(clippy::match_same_arms)]
    pub fn failed(&self) -> bool {
        match self {
            Self::Unlock(r) => r.is_err(),
            Self::CreateVault(r) => r.is_err(),
            Self::OpenBackup(r) => r.is_err(),
            Self::RestoreVault(r) => r.is_err(),
            Self::Backup(r) => r.is_err(),
            Self::ChangePassword(r) => r.is_err(),
            Self::EnableTpm(r) => r.is_err(),
            Self::DisableTpm(r) => r.is_err(),
            Self::EnableCapture(r) => r.is_err(),
            Self::DisableCapture(r) => r.is_err(),
        }
    }
}

// ── Running one ──────────────────────────────────────────────────────────────

/// Executes `job`. Pure with respect to the application: no `App`, no UI, no
/// global state beyond the filesystem and the platform key store the job's own
/// operation touches.
///
/// Every path through this function consumes the job, so the passwords it
/// carries are wiped when it returns whatever the outcome.
#[must_use]
#[allow(clippy::too_many_lines)] // one match arm per job; splitting hides the set
pub fn run(job: Job) -> Outcome {
    match job {
        Job::Unlock {
            password,
            vault_bytes,
            interrupted_save,
        } => Outcome::Unlock(
            storage::decode_live_or_interrupted_save(
                password.as_bytes(),
                &vault_bytes,
                interrupted_save.as_deref(),
            )
            .map(|decoded| {
                let storage::Decoded {
                    opened,
                    chosen,
                    live_also_opened,
                } = decoded;
                let UnlockResult::Real { payload, key } = opened;
                // The header facts come off the file that opened. The header
                // parsed once already inside the decoder; this is a second pass
                // over plaintext bytes, not a second decryption.
                let opened_bytes = match (chosen, &interrupted_save) {
                    (storage::Candidate::InterruptedSave, Some(save)) => save.as_slice(),
                    _ => vault_bytes.as_slice(),
                };
                let header = crate::vault::format::parse_header(opened_bytes).ok();
                // The fallback's facts come off the live file, which is a
                // different file from the one that opened whenever there is one:
                // an interrupted TPM toggle or rename carries a different key
                // name or vault name in its header.
                let live_fallback = live_also_opened.map(|live| {
                    let live_header = crate::vault::format::parse_header(&vault_bytes).ok();
                    LiveFallback {
                        payload: Box::new(live.payload),
                        key: live.key,
                        vault_uuid: live_header.as_ref().map(|h| h.vault_uuid),
                        vault_name: live_header.as_ref().and_then(|h| h.vault_name.clone()),
                        tpm_key_name: live_header
                            .as_ref()
                            .and_then(|h| h.tpm.as_ref().map(|t| t.key_name.clone())),
                    }
                });
                Opened {
                    payload: Box::new(payload),
                    key,
                    vault_uuid: header.as_ref().map(|h| h.vault_uuid),
                    vault_name: header.as_ref().and_then(|h| h.vault_name.clone()),
                    tpm_key_name: header
                        .as_ref()
                        .and_then(|h| h.tpm.as_ref().map(|t| t.key_name.clone())),
                    interrupted_save: interrupted_save.map(|bytes| (chosen, bytes)),
                    live_fallback,
                }
            }),
        ),

        Job::CreateVault {
            password,
            vault_name,
            vault_uuid,
            created_at,
        } => Outcome::CreateVault(create_vault(&password, &vault_name, vault_uuid, created_at)),

        Job::OpenBackup {
            password,
            recovery_code,
            backup_bytes,
        } => Outcome::OpenBackup(
            // One call per shape, and the shape is decided by what the caller
            // was given — which the restore flow took from the file's own
            // header flag. The decoder checks that against the header again and
            // refuses a mismatch before deriving anything.
            match &recovery_code {
                Some(code) => storage::decode_vault_real_with_recovery_code(
                    password.as_bytes(),
                    code,
                    &backup_bytes,
                ),
                None => storage::decode_vault_real(password.as_bytes(), &backup_bytes),
            }
            .map(Box::new),
        ),

        Job::RestoreVault {
            payload,
            vault_uuid,
            vault_name,
            new_password,
        } => {
            let restored = crate::backup::restore::restore_vault_re_encrypt(
                &payload,
                vault_uuid,
                vault_name.as_deref(),
                new_password.as_bytes(),
            );
            Outcome::RestoreVault(restored.map_err(|message| RestoreFailed { message, payload }))
        }

        Job::Backup {
            payload,
            vault_uuid,
            vault_name,
            password,
            recovery_code,
            dest,
        } => Outcome::Backup(crate::backup::restore::backup_vault(
            &dest,
            &payload,
            vault_uuid,
            vault_name.as_deref(),
            password.as_bytes(),
            &recovery_code,
        )),

        Job::ChangePassword {
            current,
            new,
            vault_bytes,
        } => Outcome::ChangePassword(change_password(&current, &new, &vault_bytes)),

        Job::EnableTpm {
            password,
            vault_bytes,
        } => Outcome::EnableTpm(enable_tpm(&password, &vault_bytes)),

        Job::DisableTpm {
            password,
            vault_bytes,
        } => Outcome::DisableTpm(disable_tpm(&password, &vault_bytes)),

        Job::EnableCapture {
            password,
            vault_bytes,
        } => Outcome::EnableCapture(storage::verify_master_password(
            password.as_bytes(),
            &vault_bytes,
        )),

        Job::DisableCapture {
            password,
            vault_bytes,
        } => Outcome::DisableCapture(storage::verify_master_password(
            password.as_bytes(),
            &vault_bytes,
        )),
    }
}

/// Derives a key for a new vault, encodes an empty payload under it and writes
/// it.
///
/// The key is derived here rather than left to `encode_vault_with_password` so
/// that the very first save does not immediately pay for a second Argon2id run
/// over a password the user has only just chosen.
fn create_vault(
    password: &str,
    vault_name: &str,
    vault_uuid: [u8; 16],
    created_at: i64,
) -> Result<Opened, String> {
    // Every new-vault default comes from `VaultPayload::new`, screen-capture
    // protection on included (`N3`): the file written below holds it, so the
    // vault is excluded from capture from its first frame.
    let payload = VaultPayload::new(created_at);
    let key = SessionKey::fresh(password.as_bytes())?;
    // A new vault has no optional protection; the binding is turned on later,
    // in place, without the container changing shape.
    let bytes = storage::encode_vault(
        &key,
        &payload,
        &EncodeOptions::plain(vault_uuid, Some(vault_name)),
    )?;
    // SECURITY (`BUG-09`): asked again here, immediately before the write, and
    // not only on the form. The form's answer is a derivation — seconds — old by
    // now, and the write below zero-overwrites and replaces whatever stands at
    // the vault's path: a vault copied back into the folder while the key was
    // derived would be destroyed with no CONFIRM and no safety copy. What is
    // left between this check and the rename is the write itself.
    match storage::vault_file_exists() {
        Ok(false) => {}
        Ok(true) => return Err(crate::i18n::t().create_exists.to_owned()),
        // Shown inside `create_failed`, as the form's own check shows it.
        Err(e) => return Err(e.to_string()),
    }
    storage::write_vault_bytes(&bytes)?;
    Ok(Opened {
        payload: Box::new(payload),
        key,
        vault_uuid: Some(vault_uuid),
        vault_name: Some(vault_name.to_string()),
        tpm_key_name: None,
        interrupted_save: None,
        live_fallback: None,
    })
}

/// Re-encrypts the vault under `new`, writes it, and derives the key the
/// session must carry afterwards.
///
/// Two derivations — decode under `current`, encode under `new` — and the key
/// the bytes were encoded under is the one adopted (`OPT-01`); they stay
/// together so the user sees one operation rather than two.
///
/// SECURITY: adopting is not housekeeping. The session key is what every later
/// save encrypts with, so a session left holding the key derived from the
/// *previous* password would silently re-encrypt the vault under that previous
/// password on the very next note save, undoing the change the user just made.
fn change_password(
    current: &str,
    new: &str,
    vault_bytes: &[u8],
) -> Result<Rewritten, UnlockFailure> {
    let rewrite = storage::change_master_password(current.as_bytes(), new.as_bytes(), vault_bytes)?;
    storage::write_vault_bytes(&rewrite.bytes).map_err(UnlockFailure::Internal)?;
    // `OPT-01`: the key the bytes were encoded under, not a second derivation
    // of it from their header.
    Ok(Rewritten {
        key: rewrite.key,
        tpm_key_name: None,
    })
}

/// Binds the vault to a freshly created TPM key and writes it.
///
/// The key is created before the write and is only load-bearing once the bytes
/// are on disk, which is why the caller records the name from the outcome
/// rather than beforehand.
fn enable_tpm(password: &str, vault_bytes: &[u8]) -> Result<Rewritten, UnlockFailure> {
    let (rewrite, key_name) = storage::enable_tpm_on_vault(password.as_bytes(), vault_bytes)?;
    storage::write_vault_bytes(&rewrite.bytes).map_err(UnlockFailure::Internal)?;
    Ok(Rewritten {
        key: rewrite.key,
        tpm_key_name: Some(key_name),
    })
}

/// Removes the binding, writes the vault, and only then destroys the key.
///
/// The order is the point and is unchanged by moving here: the key is deleted
/// **after** the rewritten vault is safely on disk, or a failed write would
/// leave a bound vault whose key is gone. The orphan sweep runs after that
/// deletion, when the live vault is unbound and the keep-set read off the
/// directory says which keys other files still need.
fn disable_tpm(password: &str, vault_bytes: &[u8]) -> Result<Rewritten, UnlockFailure> {
    let (rewrite, tpm_key_name) = storage::disable_tpm_on_vault(password.as_bytes(), vault_bytes)?;
    storage::write_vault_bytes(&rewrite.bytes).map_err(UnlockFailure::Internal)?;
    let key = rewrite.key;

    // Non-fatal whatever it says. The unbound vault is already on disk, so the
    // disable has succeeded; a key left behind — or a provider error — is an
    // unreferenced entry in the key store, and is reported the way the sweep's
    // errors are, without its name.
    //
    // `Ok(())` does not mean a key was deleted. Since ownership is proved by
    // the key's name, `delete_tpm_key` only ever addresses
    // `AgamemLock-<key id>`, so a vault bound before store names existed — whose
    // key is a bare UUID — reports `Ok(())` with its key untouched and nothing
    // on stderr. That key cannot be shown to be AgamemLock's and is deliberately
    // left alone; see `security::tpm::delete_tpm_key`.
    if let Err(e) = crate::security::tpm::delete_tpm_key(&tpm_key_name) {
        eprintln!("[debug] Post-disable TPM key deletion: {e}");
    }
    let keep = storage::tpm_keys_in_use();
    let (deleted, errors) = crate::security::tpm::cleanup_orphan_tpm_keys(&keep);
    if deleted > 0 || !errors.is_empty() {
        eprintln!(
            "[debug] Post-disable TPM cleanup: {deleted} removed, {} error(s)",
            errors.len()
        );
        for err in &errors {
            eprintln!("[debug] Post-disable TPM cleanup: {err}");
        }
    }

    Ok(Rewritten {
        key,
        tpm_key_name: None,
    })
}

// ── Putting one on a thread ──────────────────────────────────────────────────

/// A job that has been handed to a worker and not yet collected.
pub struct Pending {
    /// What was asked for, so the UI knows which control is busy.
    pub kind: Kind,
    /// The attempt this operation was charged *before* it started, if any.
    ///
    /// Only the unlock path charges up front — see `ui::lock_screen`. Carried
    /// here rather than in a field of `App` because it belongs to this one
    /// in-flight operation, and a second operation cannot start while it is
    /// out.
    ///
    /// It carries the trailer the charge replaced as well as the state it wrote,
    /// because an outcome that turns out not to be a guess has to put the
    /// counter back as it stood — see
    /// [`crate::security::attempts::ChargedAttempt`].
    pub charged: Option<ChargedAttempt>,
    rx: Receiver<Outcome>,
}

impl Pending {
    /// A `Pending` with a receiver the test supplies, so the deferral rules can
    /// be exercised without spending a derivation on them.
    #[cfg(test)]
    #[must_use]
    pub(crate) fn for_test(kind: Kind, rx: Receiver<Outcome>) -> Self {
        Self {
            kind,
            charged: None,
            rx,
        }
    }

    /// The outcome, if the worker has finished.
    ///
    /// Never blocks. A worker that has died without sending — which would mean
    /// a panic inside `run` — reports as disconnected, and the caller treats
    /// that as the job being over rather than waiting for it forever.
    #[must_use]
    pub fn collect(&self) -> Collected {
        match self.rx.try_recv() {
            Ok(outcome) => Collected::Done(Box::new(outcome)),
            Err(std::sync::mpsc::TryRecvError::Empty) => Collected::Waiting,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => Collected::Lost,
        }
    }
}

/// What [`Pending::collect`] found.
pub enum Collected {
    /// Still running.
    Waiting,
    /// Finished, with this outcome.
    Done(Box<Outcome>),
    /// The worker went away without answering. Only reachable if `run` panicked.
    Lost,
}

/// Runs `job` on a new thread and returns the handle to collect it with.
///
/// `ctx` is woken when the result is ready, so an idle window repaints the
/// moment the job finishes rather than whenever something else happens to ask
/// for a frame.
///
/// `BUG-31`: when Windows will not start another thread — a machine out of
/// memory — the handle carries the job's failure instead, for the next frame to
/// collect like any other. `std::thread::spawn` panics there, and in a release
/// build that ends the program, with whatever the open vault had not saved.
#[must_use]
pub fn spawn(ctx: &egui::Context, job: Job, charged: Option<ChargedAttempt>) -> Pending {
    spawn_on(ctx, job, charged, |work| {
        std::thread::Builder::new().spawn(work).map(drop)
    })
}

/// What [`spawn_on`] asks for a thread to run.
type Work = Box<dyn FnOnce() + Send>;

/// [`spawn`], with the starting of the thread left to `start`.
fn spawn_on(
    ctx: &egui::Context,
    job: Job,
    charged: Option<ChargedAttempt>,
    start: impl FnOnce(Work) -> std::io::Result<()>,
) -> Pending {
    let kind = job.kind();
    let (tx, rx): (Sender<Outcome>, Receiver<Outcome>) = std::sync::mpsc::channel();
    // The job follows the thread rather than travelling inside it: a thread that
    // does not start takes what it was given with it, and a restore's payload is
    // the only decrypted copy of the backup (`BUG-02`).
    let (hand_over, handed) = std::sync::mpsc::channel::<Job>();
    let not_run = tx.clone();
    let ctx = ctx.clone();
    // Tests only: the vault directory a test points at is thread-local, so the
    // worker has to be told. In production it comes from `%APPDATA%`, which is
    // process-global, and the worker resolves the same directory as the UI
    // thread with nothing passed. See `platform::vault_dir_override`.
    #[cfg(test)]
    let vault_dir_override = crate::platform::vault_dir_override();
    // The same, for the machine-local store the Restore attempt counter lives
    // in. No job touches it today — every Restore charge, refund and seed runs
    // on the UI thread, which is what keeps the charge ordering the one
    // `ui::main_window` documents — so this carries nothing at present. It is
    // here so that a worker which one day does touch it cannot silently write
    // to a different test's store, which would show up as a flake in a test
    // that looks unrelated.
    #[cfg(test)]
    let restore_attempts_override = crate::platform::machine_store::restore_attempts_override();

    let started = start(Box::new(move || {
        let Ok(job) = handed.recv() else { return };
        #[cfg(test)]
        crate::platform::adopt_vault_dir_override(vault_dir_override);
        #[cfg(test)]
        crate::platform::machine_store::adopt_restore_attempts_override(restore_attempts_override);

        let outcome = run(job);
        // A failed send means the receiver is gone — the window closed, or the
        // vault was locked, while this was running. The `Outcome` comes back
        // inside the `SendError` and is dropped here, which wipes every secret
        // it carries. See this module's documentation.
        let _ = tx.send(outcome);
        ctx.request_repaint();
    }));
    match started {
        // The worker is waiting for exactly this and does nothing before it.
        Ok(()) => drop(hand_over.send(job)),
        Err(e) => {
            eprintln!("[debug] no thread for a background job: {e}");
            let _ = not_run.send(job.not_run());
        }
    }

    Pending { kind, charged, rx }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every job kind has a busy label, and no two operations that can be
    /// confused share one.
    #[test]
    fn every_kind_says_what_it_is_doing() {
        let kinds = [
            Kind::Unlock,
            Kind::CreateVault,
            Kind::OpenBackup,
            Kind::RestoreVault,
            Kind::Backup,
            Kind::ChangePassword,
            Kind::EnableTpm,
            Kind::DisableTpm,
            Kind::EnableCapture,
            Kind::DisableCapture,
        ];
        for kind in kinds {
            let label = kind.busy_label();
            assert!(label.ends_with('\u{2026}'), "{kind:?}: {label}");
            assert!(label.len() > 4, "{kind:?}: {label}");
        }
        // Enabling and disabling must never read the same, or the one dialog
        // that can do both would lie about which it is doing.
        assert_ne!(Kind::EnableTpm.busy_label(), Kind::DisableTpm.busy_label());
        assert_ne!(
            Kind::EnableCapture.busy_label(),
            Kind::DisableCapture.busy_label()
        );
    }

    /// `BUG-09`: the job asks again, immediately before it writes, whether a
    /// vault stands at the path — the form's answer is a derivation old — and
    /// refuses rather than zero-overwrite and replace it.
    #[test]
    fn creating_a_vault_never_replaces_one_that_appeared_meanwhile() {
        let dir = crate::platform::redirect_vault_dir("bug09_create_job");
        let path = dir.join(storage::VAULT_FILE);
        let existing = b"a vault copied back while the key was being derived".to_vec();
        std::fs::write(&path, &existing).unwrap();

        let outcome = create_vault("Correct-Horse-9!", "test-1", [7u8; 16], 0);

        assert_eq!(
            outcome.err().as_deref(),
            Some(crate::i18n::t().create_exists),
            "the create did not refuse"
        );
        assert_eq!(
            std::fs::read(&path).unwrap(),
            existing,
            "the vault that was there is not byte for byte what it was"
        );
    }

    /// A `start` for [`spawn_on`] that refuses, as Windows does when it is out of
    /// memory for another thread.
    fn no_thread(work: Work) -> std::io::Result<()> {
        drop(work);
        Err(std::io::ErrorKind::OutOfMemory.into())
    }

    /// `BUG-31`: every operation whose thread cannot be started ends in its own
    /// failure, with the sentence that says so — and in nothing else: no panic,
    /// no slot left busy, no vault written.
    #[test]
    fn a_job_that_gets_no_thread_fails_as_that_job() {
        fn password() -> Zeroizing<String> {
            Zeroizing::new("Correct-Horse-9!".to_owned())
        }
        let dir = crate::platform::redirect_vault_dir("bug31_every_kind");
        let ctx = crate::app::test_context();
        let vault_bytes = Vec::new;
        let payload = || Box::new(VaultPayload::new(0));
        let jobs = [
            Job::Unlock {
                password: password(),
                vault_bytes: vault_bytes(),
                interrupted_save: None,
            },
            Job::CreateVault {
                password: password(),
                vault_name: "test-1".to_owned(),
                vault_uuid: [7u8; 16],
                created_at: 0,
            },
            Job::OpenBackup {
                password: password(),
                recovery_code: None,
                backup_bytes: vault_bytes(),
            },
            Job::RestoreVault {
                payload: payload(),
                vault_uuid: [7u8; 16],
                vault_name: None,
                new_password: password(),
            },
            Job::Backup {
                payload: payload(),
                vault_uuid: [7u8; 16],
                vault_name: None,
                password: password(),
                recovery_code: RecoveryCode::generate().unwrap(),
                dest: dir.join("backup.agamemlock"),
            },
            Job::ChangePassword {
                current: password(),
                new: password(),
                vault_bytes: vault_bytes(),
            },
            Job::EnableTpm {
                password: password(),
                vault_bytes: vault_bytes(),
            },
            Job::DisableTpm {
                password: password(),
                vault_bytes: vault_bytes(),
            },
            Job::EnableCapture {
                password: password(),
                vault_bytes: vault_bytes(),
            },
            Job::DisableCapture {
                password: password(),
                vault_bytes: vault_bytes(),
            },
        ];
        for job in jobs {
            let kind = job.kind();
            let pending = spawn_on(&ctx, job, None, no_thread);
            assert_eq!(pending.kind, kind);
            let Collected::Done(outcome) = pending.collect() else {
                panic!("{kind:?}: nothing to collect");
            };
            let why = match *outcome {
                Outcome::Unlock(Err(e)) if kind == Kind::Unlock => e.prompt_message(),
                Outcome::CreateVault(Err(e)) if kind == Kind::CreateVault => e,
                Outcome::OpenBackup(Err(e)) if kind == Kind::OpenBackup => e.prompt_message(),
                Outcome::RestoreVault(Err(e)) if kind == Kind::RestoreVault => e.message,
                Outcome::Backup(Err(e)) if kind == Kind::Backup => e,
                Outcome::ChangePassword(Err(e)) if kind == Kind::ChangePassword => {
                    e.prompt_message()
                }
                Outcome::EnableTpm(Err(e)) if kind == Kind::EnableTpm => e.prompt_message(),
                Outcome::DisableTpm(Err(e)) if kind == Kind::DisableTpm => e.prompt_message(),
                Outcome::EnableCapture(Err(e)) if kind == Kind::EnableCapture => e.prompt_message(),
                Outcome::DisableCapture(Err(e)) if kind == Kind::DisableCapture => {
                    e.prompt_message()
                }
                _ => panic!("{kind:?}: the outcome is another operation's, or a success"),
            };
            assert_eq!(why, crate::i18n::t().job_lost, "{kind:?}");
        }
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
    }

    /// `BUG-31`, on the screen it matters most on: an unlock whose thread cannot
    /// be started is not a wrong password. The user is told, the button comes
    /// back, and the attempt charged beforehand is given back — the file ends as
    /// it was, an earlier failure's count still in it.
    #[test]
    fn an_unlock_that_gets_no_thread_is_not_a_guess() {
        use crate::security::attempts::{charge, Charge, TrailerKey};

        let dir = crate::platform::redirect_vault_dir("bug31_unlock");
        let path = dir.join(storage::VAULT_FILE);
        let uuid = [1u8; 16];
        let key = TrailerKey {
            vault_uuid: &uuid,
            tpm_supplement: None,
        };
        let vault = storage::encode_vault_with_password(
            b"Correct-Horse-9!",
            &VaultPayload::new(0),
            &EncodeOptions::plain(uuid, Some("mine")),
        )
        .unwrap();
        std::fs::write(&path, &vault).unwrap();
        // One wrong password on record already.
        assert!(matches!(charge(&path, &key), Charge::Persisted(_)));
        let before = std::fs::read(&path).unwrap();
        let ctx = crate::app::test_context();
        let mut app = crate::app::App::with_context(&ctx, None);
        assert_eq!(app.failed_attempts, 1);

        let Charge::Persisted(state) = charge(&path, &key) else {
            panic!("the attempt could not be charged");
        };
        let job = Job::Unlock {
            password: Zeroizing::new("Correct-Horse-9!".to_owned()),
            vault_bytes: vault,
            interrupted_save: None,
        };
        let charged = ChargedAttempt::new(state, &before);
        app.pending = Some(spawn_on(&ctx, job, Some(charged), no_thread));
        app.poll_pending_job(&ctx);

        assert!(app.pending.is_none(), "the button never comes back");
        assert_eq!(app.lock_error, crate::i18n::t().job_lost);
        assert_eq!(app.failed_attempts, 1);
        assert!(
            std::fs::read(&path).unwrap() == before,
            "an attempt that tested no password was counted"
        );
    }

    /// `BUG-28`: a vault whose only copy is the complete temp file of an
    /// interrupted save is a vault too. A create writes its own temp file at that
    /// path, so it refuses — while a fragment, which nothing can open, does not
    /// stand in the way of a new vault.
    #[test]
    fn creating_a_vault_never_writes_over_an_interrupted_save() {
        let dir = crate::platform::redirect_vault_dir("bug28_create_job");
        let tmp = dir.join(storage::VAULT_TMP);
        let saved = storage::encode_vault_with_password(
            b"Correct-Horse-9!",
            &crate::notes::model::VaultPayload::new(0),
            &storage::EncodeOptions::plain([1u8; 16], Some("mine")),
        )
        .unwrap();
        std::fs::write(&tmp, &saved).unwrap();

        let refused = create_vault("Correct-Horse-9!", "test-1", [7u8; 16], 0);
        assert_eq!(
            refused.err().as_deref(),
            Some(crate::i18n::t().create_exists)
        );
        assert_eq!(std::fs::read(&tmp).unwrap(), saved);
        assert!(!dir.join(storage::VAULT_FILE).exists());

        std::fs::write(&tmp, &saved[..saved.len() - 1]).unwrap();
        assert!(create_vault("Correct-Horse-9!", "test-1", [7u8; 16], 0).is_ok());
    }

    // ── `M-10`: which operations write ───────────────────────────────────────

    /// Every `Kind` is classified, by name, and the classification is what the
    /// auto-lock's bound is gated on.
    ///
    /// The list is written out here rather than derived, because the whole
    /// point of `Kind::writes` is that each answer is a decision somebody took.
    /// A variant added and answered carelessly fails here with its own name in
    /// the message.
    #[test]
    fn every_job_kind_says_whether_it_writes() {
        for (kind, writes) in [
            // Bracketed by writes to the vault file: the counter trailer is
            // charged before the job and restored after it.
            (Kind::Unlock, true),
            (Kind::CreateVault, true),
            // Bracketed by writes to the machine-local Restore counter.
            (Kind::OpenBackup, true),
            (Kind::RestoreVault, true),
            // The ones that do not write, and the only ones the auto-lock may
            // therefore abandon: nothing is charged before them and what they
            // lead to is written after their outcome, on the UI thread.
            (Kind::Backup, true),
            (Kind::ChangePassword, true),
            (Kind::EnableTpm, true),
            (Kind::DisableTpm, true),
            (Kind::EnableCapture, false),
            (Kind::DisableCapture, false),
        ] {
            assert_eq!(
                kind.writes(),
                writes,
                "{kind:?} is classified {} and this test says {writes}",
                kind.writes()
            );
        }
    }

    /// A new `Kind` cannot reach the auto-lock's bound without an answer of its
    /// own.
    ///
    /// Two things, and the compiler only gives one of them. It gives
    /// exhaustiveness: a variant added to `Kind` does not compile until
    /// `writes` has an arm for it. It does **not** give the second, which is
    /// that the arm must be the new variant's *own* — `A | B => true` compiles,
    /// and makes the next variant's answer a default instead of a decision.
    /// That is what this reads off the source, together with the absence of a
    /// wildcard, and the arm count against the `Kind` enum itself so that a
    /// variant can neither be added without an arm nor removed leaving a stale
    /// one.
    ///
    /// `Outcome::failed` carries the same shape for the same reason and says so
    /// in its own comment; this is that argument applied to the question `M-10`
    /// turns on, where getting it wrong means a lock landing in the middle of a
    /// vault being rewritten.
    #[test]
    fn the_write_classification_cannot_answer_for_a_variant_nobody_looked_at() {
        let source = include_str!("jobs.rs");

        // Read by lines throughout, never by a needle containing `\n`: `src/`
        // takes Git's default end-of-line translation (`.gitattributes` exempts
        // `vendor/` only), so a Windows checkout is CRLF and a needle like
        // `"\n    }\n"` cannot match it — the `}` is followed by `\r`. A scanner
        // written that way passes here and fails on `windows-latest`.
        // `str::lines()` strips both endings, which is the convention
        // `release.rs` states and pins.
        let lines: Vec<&str> = source.lines().collect();
        let body_from = |signature: &str, close: &str| -> Vec<&str> {
            let start = lines
                .iter()
                .position(|line| line.contains(signature))
                .unwrap_or_else(|| panic!("{signature} must exist"));
            let len = lines[start + 1..]
                .iter()
                .position(|line| *line == close)
                .unwrap_or_else(|| panic!("{signature} must end"));
            lines[start + 1..start + 1 + len].to_vec()
        };

        // The variants, read off the enum. It is a top-level item, so its
        // closing brace is at column zero.
        let variants: Vec<&str> = body_from("pub enum Kind {", "}")
            .into_iter()
            .map(str::trim)
            .filter(|line| !line.is_empty() && !line.starts_with("//"))
            .map(|line| line.trim_end_matches(','))
            .collect();
        // Changed intentionally: `REL-04` (2026-12-06) added the two capture
        // toggles; `IMP-01` (2026-12-08) removed the single-note import.
        assert_eq!(
            variants.len(),
            10,
            "the set of job kinds moved: {variants:?}. Classify the new one in \
             `Kind::writes` and add it to the list in the test above."
        );

        // The arms, read off the match. A method, so four spaces — a nested
        // block's `        }` must not end the search early.
        let arms = body_from("pub fn writes(self) -> bool {", "    }");
        let body = arms.join("\n");

        let mut answered = Vec::new();
        for line in &arms {
            let trimmed = line.trim_start();
            if trimmed.starts_with("//") || !trimmed.starts_with("Self::") {
                continue;
            }
            assert!(
                !trimmed.contains('|'),
                "two job kinds share an arm, which makes the next one's answer a \
                 default instead of a decision: {trimmed}"
            );
            let name = trimmed
                .trim_start_matches("Self::")
                .split_whitespace()
                .next()
                .unwrap_or_default();
            answered.push(name.to_owned());
        }
        assert!(
            !body.contains("_ =>"),
            "`Kind::writes` has a wildcard arm. A wildcard is exactly the \
             default this must not have: it answers `writes` for a variant \
             nobody has looked at, and the wrong answer is a lock in the middle \
             of a vault being rewritten."
        );
        for variant in &variants {
            assert!(
                answered.iter().any(|name| name == variant),
                "{variant} has no arm of its own in `Kind::writes`: {answered:?}"
            );
        }
        assert_eq!(
            answered.len(),
            variants.len(),
            "`Kind::writes` has {} arms for {} kinds: {answered:?}",
            answered.len(),
            variants.len()
        );
    }

    /// Nothing is classified as non-writing by accident: the one that is, is
    /// the one whose spawn site charges nothing beforehand.
    ///
    /// The trap `M-10` is about is reading the classification off the body of
    /// [`run`] — which would make `Unlock` and `OpenBackup` non-writing, since
    /// both only derive and decode. What makes them writing is the **bracket
    /// around** the job, and this reads that bracket off the two screens: an
    /// attempt charged before the spawn is a write a lock would land in the
    /// middle of, because the outcome is what puts it back.
    ///
    /// Read over the lines immediately above each spawn rather than over the
    /// whole file: file order says nothing about execution order, and a
    /// whole-file search would answer the wrong question.
    #[test]
    fn the_jobs_bracketed_by_a_charge_are_classified_as_writing() {
        /// How far above a spawn to look for the charge that brackets it.
        ///
        /// Both charges are inside the same function as their spawn, a few
        /// dozen lines up — the unlock's is the furthest, with the
        /// interrupted-save candidate and its commentary in between. Loose
        /// enough to survive an edit, tight enough to stay inside the function.
        const WINDOW: usize = 60;

        let above = |source: &str, spawn: &str| -> String {
            let lines: Vec<&str> = source.lines().collect();
            let at = lines
                .iter()
                .position(|line| line.contains(spawn))
                .unwrap_or_else(|| panic!("no spawn site for {spawn}"));
            lines[at.saturating_sub(WINDOW)..at].join("\n")
        };

        // The two that are bracketed, and therefore write.
        let lock_screen = above(
            include_str!("ui/lock_screen.rs"),
            "crate::jobs::Job::Unlock {",
        );
        assert!(
            lock_screen.contains(concat!("attempts::", "charge(")),
            "the unlock no longer charges before its job is spawned, which is \
             the whole reason `Unlock` is classified as writing"
        );
        assert!(Kind::Unlock.writes());

        let restore = above(
            include_str!("ui/main_window.rs"),
            "crate::jobs::Job::OpenBackup {",
        );
        assert!(
            restore.contains("charge_failed_restore(app)"),
            "the restore no longer charges the machine-local counter before its \
             job is spawned, which is the whole reason `OpenBackup` is \
             classified as writing"
        );
        assert!(Kind::OpenBackup.writes());

        // …and the ones that are not. The capture toggle only proves the
        // password: nothing is charged above its spawn, and the spawn carries
        // no charged attempt.
        let capture = above(
            include_str!("ui/main_window.rs"),
            "    // SECURITY: as in `start_tpm_job`.",
        );
        assert!(
            capture.contains("crate::jobs::Job::EnableCapture {")
                && capture.contains("app.pending = Some(crate::jobs::spawn(ctx, job, None));")
                && !capture.contains(concat!("charge_failed_", "attempt(app)"))
                && !capture.contains(concat!("attempts::", "charge(")),
            "the capture toggle now charges before its job is spawned, which \
             makes it a bracketed write like `Unlock` \u{2014} reclassify it in \
             `Kind::writes` before the auto-lock abandons one half-done"
        );
        assert!(!Kind::EnableCapture.writes());
        assert!(!Kind::DisableCapture.writes());
    }

    /// A refused TPM key deletion does not turn a completed disable into a
    /// failure: the result is logged and the function goes on to the sweep and
    /// returns `Ok`.
    ///
    /// Layer: source only. The disable flow cannot run without TPM hardware —
    /// unbinding the vault unseals its supplement first — so what is asserted is
    /// the shape a refusal meets: the deletion's error is handled in place, not
    /// propagated with `?` or returned, and `Ok(Rewritten` follows. That the
    /// unbound vault is on disk before the deletion is pinned separately by
    /// `tpm::tests::the_disable_flow_sweeps_orphans_after_deleting_the_active_key`.
    #[test]
    fn a_refused_key_deletion_does_not_fail_the_disable() {
        let source = include_str!("jobs.rs");
        let lines: Vec<&str> = source.lines().collect();
        let start = lines
            .iter()
            .position(|l| l.starts_with("fn disable_tpm("))
            .expect("disable_tpm must exist");
        let len = lines[start..]
            .iter()
            .position(|l| *l == "}")
            .expect("disable_tpm must end");
        let body = &lines[start..start + len];

        let delete = body
            .iter()
            .position(|l| l.contains("delete_tpm_key(&tpm_key_name)"))
            .expect("the disable flow must delete the bound key");
        assert!(
            body[delete].contains("if let Err(e) ="),
            "the deletion's outcome must be handled in place: {}",
            body[delete].trim()
        );
        let handled = &body[delete..];
        let block_end = handled
            .iter()
            .position(|l| l.trim() == "}")
            .expect("the handling block must end");
        for line in &handled[..=block_end] {
            assert!(
                !line.contains('?') && !line.contains("return"),
                "a refused deletion must not fail the disable: {}",
                line.trim()
            );
        }
        assert!(
            handled
                .iter()
                .any(|l| l.trim_start().starts_with("Ok(Rewritten")),
            "the disable must still report success after the deletion"
        );
    }

    /// A job reports the kind it will be collected as.
    #[test]
    fn a_job_knows_its_own_kind() {
        let job = Job::Unlock {
            password: Zeroizing::new("x".to_string()),
            vault_bytes: Vec::new(),
            interrupted_save: None,
        };
        assert_eq!(job.kind(), Kind::Unlock);
    }

    /// A result nobody is waiting for is destroyed rather than leaked.
    ///
    /// SECURITY: the case is reachable — the user closes the window, or locks
    /// the vault, while a derivation is running. The receiver goes with
    /// `Pending`, the worker's `send` then fails, and the `Outcome` comes back
    /// inside the `SendError` and is dropped there. What this asserts is that
    /// the worker *survives* that (a panicking `send` would take the process
    /// with it in a `panic = "abort"` build) and that it still finished its
    /// work, which is what proves the drop path actually ran.
    ///
    /// The wipe itself is carried by the types — `Zeroizing<String>` for every
    /// password, `DerivedKey` for every key, `VaultPayload`'s own `Drop` for the
    /// payload — and is not observable from safe code. What is observable is
    /// that nothing here outlives the drop, and that is what is checked.
    #[test]
    fn a_dropped_receiver_does_not_take_the_worker_with_it() {
        let dir = crate::platform::redirect_vault_dir("dropped_receiver");
        let ctx = crate::app::test_context();

        let pending = spawn(
            &ctx,
            Job::CreateVault {
                password: Zeroizing::new("CorrectHorse1!Battery".to_string()),
                vault_name: "V".to_string(),
                vault_uuid: [0x42u8; 16],
                created_at: 1_700_000_000,
            },
            None,
        );
        // Nobody is listening from here on.
        drop(pending);

        // The work still completes: the worker reaches its `send`, finds the
        // receiver gone, drops the outcome and exits cleanly.
        let vault = dir.join(crate::vault::storage::VAULT_FILE);
        let deadline = std::time::Instant::now() + std::time::Duration::from_mins(2);
        while !vault.exists() {
            assert!(
                std::time::Instant::now() < deadline,
                "the worker did not finish after its receiver was dropped"
            );
            std::thread::sleep(std::time::Duration::from_millis(10));
        }

        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    /// Every password a job carries is a type that wipes itself.
    ///
    /// Read off the source because the guarantee is the *type*, and a future
    /// variant taking a bare `String` would compile, work, and quietly leave a
    /// master password in the heap of a thread nobody is watching.
    #[test]
    fn every_password_a_job_carries_wipes_itself() {
        let source = include_str!("jobs.rs");
        let body = source
            .split_once("pub enum Job {")
            .expect("the Job enum must exist")
            .1;
        let body = body.split_once("\n}").expect("the enum must end").0;

        for line in body.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with("//") || trimmed.starts_with("///") {
                continue;
            }
            // Any field whose name mentions a password must be wrapped.
            if trimmed.contains("password") || trimmed.starts_with("current:") {
                assert!(
                    trimmed.contains("Zeroizing<"),
                    "a job field holds a password unwrapped: {trimmed}"
                );
            }
            // A recovery code is the other secret a job carries, and it is held
            // to the same rule by a different mechanism: `RecoveryCode` zeroizes
            // its bytes and releases its locked pages on drop, so it needs no
            // `Zeroizing` around it — but it must not be smuggled through as a
            // `String`, which would be a secret with no wiping at all.
            if trimmed.contains("recovery_code") {
                assert!(
                    trimmed.contains("RecoveryCode"),
                    "a job field holds a recovery code as something other than \
                     the self-wiping type: {trimmed}"
                );
                assert!(
                    !trimmed.contains("String"),
                    "a recovery code must not be carried as a String: {trimmed}"
                );
            }
        }
        // …and the names actually checked are there, so this is not vacuous.
        assert!(body.contains("password: Zeroizing<String>"));
        assert!(body.contains("new_password: Zeroizing<String>"));
        assert!(body.contains("current: Zeroizing<String>"));
        // …and the recovery-code rule is not vacuous either: both shapes are
        // present, the backup's required one and the restore's optional one.
        assert!(body.contains("recovery_code: RecoveryCode"));
        assert!(body.contains("recovery_code: Option<RecoveryCode>"));
    }

    /// No key derivation is left on the UI thread.
    ///
    /// The whole point of the phase, stated where it can fail the build. Every
    /// way into Argon2id — the two `SessionKey` constructors, `derive_key`
    /// itself, and the encode/decode wrappers that call them — must appear in
    /// `jobs.rs` and in the vault layer, and in no screen.
    #[test]
    fn no_screen_derives_a_key() {
        let screens = [
            ("ui/lock_screen.rs", include_str!("ui/lock_screen.rs")),
            ("ui/main_window.rs", include_str!("ui/main_window.rs")),
            ("ui/dialogs.rs", include_str!("ui/dialogs.rs")),
            (
                "ui/identity_dialog.rs",
                include_str!("ui/identity_dialog.rs"),
            ),
            ("ui/note_editor.rs", include_str!("ui/note_editor.rs")),
            ("ui/note_list.rs", include_str!("ui/note_list.rs")),
            ("ui/info_screen.rs", include_str!("ui/info_screen.rs")),
        ];
        // Built by concatenation so this test does not find itself.
        let needles = [
            concat!("SessionKey::", "fresh("),
            concat!("SessionKey::", "for_salt("),
            concat!("kdf::", "derive_key("),
            concat!("encode_vault_with_", "password("),
            concat!("decode_", "vault("),
            concat!("decode_", "vault_real("),
            concat!("decode_", "vault_real_with_recovery_code("),
            concat!("change_master_", "password("),
            concat!("adopt_", "rewritten("),
        ];

        for (name, source) in screens {
            // Production code only: the prose explains where the work went.
            let code = source
                .lines()
                .take_while(|line| *line != "#[cfg(test)]")
                .filter(|line| {
                    let t = line.trim_start();
                    !(t.starts_with("//") || t.starts_with("/*") || t.starts_with('*'))
                })
                .collect::<Vec<_>>()
                .join("\n");
            for needle in needles {
                assert!(
                    !code.contains(needle),
                    "{name} still derives a key on the UI thread: {needle}"
                );
            }
        }
    }

    /// `OPT-01` — none of the three rewrites derives the new key a second time.
    ///
    /// `stress::jobs::opt_01_a_password_change_derives_each_key_once` counts the
    /// derivations a password change makes. The two TPM toggles cannot run on a
    /// machine without a TPM (ARCHITECTURE.md §15), so their bodies are read
    /// instead: each hands the session the key out of its `Rewrite`, and none
    /// derives one from the header it has just written.
    #[test]
    fn opt_01_no_rewrite_derives_the_new_key_a_second_time() {
        let source = include_str!("jobs.rs");
        let lines: Vec<&str> = source.lines().collect();
        for signature in ["fn change_password(", "fn enable_tpm(", "fn disable_tpm("] {
            let start = lines
                .iter()
                .position(|l| l.starts_with(signature))
                .unwrap_or_else(|| panic!("{signature:?} must exist in jobs.rs"));
            let len = lines[start..]
                .iter()
                .position(|l| *l == "}")
                .unwrap_or_else(|| panic!("{signature:?} must end"));
            let body: Vec<&str> = lines[start..start + len]
                .iter()
                .copied()
                .filter(|l| !l.trim_start().starts_with("//"))
                .collect();
            for forbidden in ["adopt_rewritten(", "for_salt(", "SessionKey::fresh("] {
                assert!(
                    !body.iter().any(|l| l.contains(forbidden)),
                    "OPT-01: {signature} calls {forbidden:?} — a second Argon2id run \
                     for the key its Rewrite already carries"
                );
            }
            assert!(
                body.iter().any(|l| l.contains("rewrite.key")),
                "OPT-01: {signature} does not hand the session the key its Rewrite carries"
            );
        }
    }
}
