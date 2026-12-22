//! Top-level application state and the eframe `App` implementation.
//!
//! Holds the current `AppScreen` (lock screen vs. main window), owns the
//! auto-lock countdown — which runs from the unlock and is *not* an inactivity
//! timer, see `security::autolock` — and routes GUI rendering to the correct
//! sub-module in `ui/`.

use std::time::Instant;

use eframe::egui;

use crate::notes::model::VaultPayload;
use crate::security::autolock::AutoLockTimer;

/// How long a status toast stays on screen by default, in seconds.
pub const DEFAULT_STATUS_SECS: f32 = 2.0;

/// How long the F12 secure-delete security notice stays on screen, in seconds.
pub const SECURITY_NOTICE_SECS: f32 = 5.0;

/// How long the UI waits before re-checking an outstanding job by itself.
///
/// A backstop, not the mechanism — see [`App::poll_pending_job`].
const JOB_POLL_BACKSTOP: std::time::Duration = std::time::Duration::from_secs(1);

/// A condition the status bar shows for as long as it holds, and no longer.
///
/// **This is one mechanism with two consumers, and it is deliberately not two.**
/// `M-04` option B and `R-03` option B were raised separately and ask for the
/// same thing: a signal that is cleared by a **state change** rather than by a
/// timer, because both are about an absence — of a protection, or of a write —
/// that lasts until something ends it. `status_message` cannot express that: it
/// is a toast with a deadline ([`App::status_message_secs`]), and the whole of
/// `R-03` is that a deadline is the wrong shape for "your work is not on disk".
///
/// **It is an addition beside the timer, not a replacement of it.** Every
/// message that *is* an event — "Saved", "Note deleted", a security notice —
/// still goes through [`App::set_status_for`] and still expires. The two are
/// drawn in the same bar, by `ui::main_window::render_status_row`, with the
/// indicator above the message: a condition outranks an event.
///
/// **Neither variant owns a flag of its own.** Each is a *question asked of
/// state that already exists* — see [`App::indicator_holds`], which is the one
/// place the question is answered and the reason a third consumer cannot quietly
/// grow a third mechanism.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Indicator {
    /// `R-03` option B — a write that did not reach the disk, cleared only by
    /// one that does.
    ///
    /// Reads [`App::unsaved_on_disk`], which `R-01` introduced and
    /// `ui::main_window::persist_vault` is the only thing that sets or clears.
    /// There is deliberately no second flag for the same fact: a flag the
    /// indicator maintained itself could disagree with the one every guard
    /// already consults, and the disagreement would be invisible.
    NotSavedToDisk,
    /// `M-04` option B — the screen-capture exclusion is not in effect.
    ///
    /// Reads [`crate::security::screenshot::ExclusionWatch`], which is where the
    /// anti-flicker threshold lives. Never a refusal: the vault is open and
    /// stays open (§6.9's fail-open rule).
    CaptureNotExcluded,
}

impl Indicator {
    /// Every indicator there is, in the order they are shown.
    ///
    /// An array rather than a derive, so that adding one is a visible edit in
    /// the same file as [`App::indicator_holds`]'s exhaustive match, which will
    /// not compile until the new condition has been given a predicate.
    pub const ALL: [Self; 2] = [Self::NotSavedToDisk, Self::CaptureNotExcluded];

    /// What the status bar says while this condition holds.
    ///
    /// Short, because two of them may be on the bar at once in a 599 px window,
    /// and in the present tense, because that is what distinguishes a condition
    /// from the event messages beside it.
    #[must_use]
    pub fn text(self) -> &'static str {
        match self {
            Self::NotSavedToDisk => crate::i18n::t().indicator_not_saved,
            Self::CaptureNotExcluded => crate::i18n::t().indicator_capture,
        }
    }
}

/// Which screen the application is currently displaying.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum AppScreen {
    /// Password entry / lock screen.
    #[default]
    Lock,
    /// Main vault window (note list + editor).
    Main,
    /// Lock was pressed while a background job was rewriting the vault: nothing
    /// from the vault is drawn and nothing can be started, and the teardown
    /// runs the moment the job's outcome has been applied. See
    /// [`App::request_lock`].
    Locking,
}

/// The job a deferred lock is waiting for, and what that job reported.
///
/// A lock the user asks for while an operation is running has to say how *that
/// operation* ended, and the answer has to come from the operation itself. It
/// used to be inferred from "one of seven dialog error fields is non-empty",
/// and a dialog replaced from the top bar leaves its error behind in its field:
/// so a password change that had completed was reported on the lock screen as
/// an operation that did not complete, in the words of an unrelated dialog the
/// user had abandoned minutes earlier (G-02 in `STRESS_REPORT_02.md`, removed in #222). A user
/// told their password change failed retypes the old password, and is charged
/// for it.
///
/// See [`App::request_lock`], which records this, and
/// [`App::complete_deferred_lock`], which reports it.
pub(crate) struct AwaitedJob {
    /// Which job the lock was requested over: the kind that was in the slot at
    /// that moment.
    ///
    /// **Why the kind identifies it.** One job is out at a time
    /// ([`App::pending`]), and from the request onwards the only screen that
    /// runs is the Locking one — which draws no dialog, handles no shortcut and
    /// so reaches no spawn site (`ui::main_window::stop_drawing_for_a_deferred_lock`).
    /// The one remaining way the slot could be refilled before this job is
    /// collected is an outcome handler starting a second job, and none does.
    /// So exactly one outcome can arrive between the request and the teardown,
    /// and its [`crate::jobs::Kind`] tells whether it is this job's. If a second
    /// job ever could be out at once, a kind would no longer be enough and
    /// `jobs::spawn` would have to hand out a per-job token for `Pending` and
    /// this field to carry.
    pub(crate) kind: crate::jobs::Kind,
    /// What that job reported, recorded as its outcome was applied: `Ok` with
    /// the notice its own screen showed (empty when it showed none), `Err` with
    /// its own failure. `None` until the outcome lands.
    pub(crate) report: Option<Result<String, String>>,
}

/// How a collected job ended, as far as a deferred lock is concerned.
///
/// Not a general-purpose summary of an [`crate::jobs::Outcome`]: the three
/// values are exactly the three ways [`App::poll_pending_job`] can leave the
/// job slot empty.
#[derive(Clone, Copy)]
enum JobEnd {
    /// An outcome that carried `Ok`.
    Succeeded,
    /// An outcome that carried `Err`.
    Failed,
    /// No outcome: the worker went away, which means `jobs::run` panicked.
    Lost,
}

/// The window capture affinity Windows last accepted (`REL-04`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CaptureAffinity {
    /// Nothing accepted yet: the first request has not succeeded.
    Unknown,
    /// `WDA_EXCLUDEFROMCAPTURE`: hidden from capture and screen sharing.
    Excluded,
    /// `WDA_NONE`: captured like any other window.
    Normal,
}

/// Frames that must be painted after protection stops being wanted before it
/// is taken away (`REL-04`): the frame in which the vault closed may still have
/// shown it, and the next one may be the first that does not.
pub(crate) const CAPTURE_RELEASE_FRAMES: u64 = 2;

/// Dialog state: which modal (if any) is open.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub enum ActiveDialog {
    #[default]
    None,
    NewNote,
    DeleteConfirm,
    /// Panic wipe confirmation, step 1 — user must type "WIPE".
    WipeConfirm,
    /// Panic wipe confirmation, step 2 — the last chance to back out.
    WipeFinalConfirm,
    /// Ctrl+Shift+R step 2/3: enter backup file password (re-encrypt restore).
    RestorePassword,
    /// Ctrl+Shift+R step 4: enter new device password after backup is decrypted.
    RestoreNewPassword,
    /// Backup: show the recovery code the backup was written under.
    ///
    /// The second half of what opens the file, generated for that one file and
    /// stored nowhere. This is the only moment it is ever on screen, which is
    /// why it is a dialog of its own rather than a status line: Phase 3 adds the
    /// wording and the confirmation step, and this phase only has to put it in
    /// front of the user.
    BackupRecoveryCode,
    /// Backup: choose the password the backup file will be encrypted under.
    ///
    /// A backup is re-encrypted rather than copied, and under its own password
    /// rather than the master one — the session no longer holds the master
    /// password at all, only the key derived from it. So the user has to supply
    /// one, and this is where.
    BackupPassword,
    /// Settings → Shortcuts, Features Wiki or About: one of the three help
    /// pages, inside the Settings window's rectangle, with `← Back` to Settings
    /// and `✕` (D3). [`App::help_page`] says which.
    ///
    /// This replaced the separate Info window (`ActiveDialog::Info`) and its
    /// top-bar trigger: the help pages are reached from the help row in
    /// Settings, and the vault's facts are the last block of Settings itself.
    /// A help page belongs to the Settings flow ([`WindowFlow::Settings`]), so
    /// moving between Settings and a page wipes nothing and re-reads nothing.
    Help,
    /// Migration dialog shown once after opening a v1 vault to collect vault name.
    NameMigration,
    /// Settings (Ctrl+P): auto-lock, and the entry points to the password,
    /// TPM sub-dialog.
    Settings,
    /// F15: change the master password (opened from Settings).
    ChangePassword,
    /// Enable TPM 2.0 hardware binding.
    EnableTpm,
    /// Disable TPM 2.0 hardware binding.
    DisableTpm,
    /// Turn screen-capture protection on for the open vault (`REL-04`).
    EnableCapture,
    /// Turn it off.
    DisableCapture,
    /// Rename the seven tags (opened from Settings).
    ///
    /// Edits [`App::section_names_buf`]; Save commits all seven through
    /// `VaultPayload::rename_sections`, or none of them.
    SectionNames,
    /// Identity & contacts management dialog.
    IdentityDialog,
    /// Secure send: choose contact and send a note as AGAMSEC1.
    SecureSend,
    /// Shown when auto-save before manual lock failed.
    SaveFailedLockConfirm,
    /// Preview an incoming AGAMSEC1 (`.agasec`) file before importing.
    SecureImportPreview,
    /// Offered straight after a successful Ctrl+Shift+R restore: the safety
    /// copy the restore just wrote is a complete vault under the *old*
    /// password, and nothing else in the application would ever mention it
    /// again.
    ///
    /// Opened from the restore's success path, which locks the vault first — so
    /// it renders over the lock screen, through the same shared
    /// `main_window::render_restore_dialogs` the two restore steps use.
    RestoreSafetyCopy,
    /// Asked before an unlock puts an interrupted save in place of a live vault
    /// the typed password does **not** open.
    ///
    /// The one dialog on the locked side of the boundary that is about the vault
    /// itself: it is opened from `ui::lock_screen::finish_unlock` and rendered
    /// over the lock screen, the vault stays locked and nothing from it is drawn
    /// while it is up. The unlock it belongs to is held in
    /// [`App::held_unlock`] until it is answered. See `vault::recovery`'s module
    /// docs for the rule.
    PromoteInterruptedSave,
    /// Asked before leaving a note whose editor holds unsaved changes.
    ///
    /// Carries the note the user asked to move to, so the dialog's Save and
    /// Discard buttons both know where they are going once they have dealt with
    /// the edit that is in the way.
    UnsavedChangesConfirm {
        /// Note to select once the pending edit is saved or discarded.
        pending_note_id: [u8; 16],
    },
    /// Settings → Delete leftover files: the leftover-files explanation, the
    /// files found, and the acknowledgement that arms [Delete All].
    ///
    /// It used to be a row of Settings itself; the panel is a menu
    /// now, and this is the row's sub-window. The acknowledgement still resets
    /// on every open ([`App::delete_leftovers_confirmed`]).
    DeleteLeftovers,
}

/// Which flow an in-scope window belongs to.
///
/// A *flow* is everything one entry point opens: the backup password and the
/// recovery code that follows it are one flow, Settings is another. It is what
/// [`App::open_dialog`] compares to decide whether the window being replaced is
/// being *left* — and so has to be cleaned up — or is handing over to the next
/// window of its own flow, which still needs what it holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowFlow {
    /// Settings and its three help pages.
    Settings,
    Identity,
    TagNames,
    ChangePassword,
    Tpm,
    /// Enable or Disable Screen Capture Protection (`REL-04`).
    Capture,
    Backup,
    Restore,
    Wipe,
    DeleteLeftovers,
}

/// The top-bar trigger an in-scope window belongs to (decision 30): clicking a
/// window's own trigger closes it, clicking another replaces it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowFamily {
    /// Exchange: Identity & Contacts, Send and Get.
    Exchange,
    /// Settings: the Settings window, its help pages and everything it opens.
    Settings,
}

impl WindowFlow {
    /// The trigger this flow's windows belong to.
    #[must_use]
    pub fn family(self) -> WindowFamily {
        match self {
            Self::Identity => WindowFamily::Exchange,
            Self::Settings
            | Self::TagNames
            | Self::ChangePassword
            | Self::Tpm
            | Self::Capture
            | Self::Backup
            | Self::Restore
            | Self::Wipe
            | Self::DeleteLeftovers => WindowFamily::Settings,
        }
    }

    /// The flow whose window shows `kind` running — the one window a running
    /// job may hold open (decision 33).
    #[must_use]
    pub fn of_job(kind: crate::jobs::Kind) -> Option<Self> {
        use crate::jobs::Kind;
        match kind {
            Kind::ChangePassword => Some(Self::ChangePassword),
            Kind::EnableTpm | Kind::DisableTpm => Some(Self::Tpm),
            Kind::EnableCapture | Kind::DisableCapture => Some(Self::Capture),
            Kind::Backup => Some(Self::Backup),
            Kind::OpenBackup | Kind::RestoreVault => Some(Self::Restore),
            Kind::Unlock | Kind::CreateVault => None,
        }
    }
}

impl ActiveDialog {
    /// The flow this dialog belongs to, or `None` for a dialog that is not one
    /// of the in-scope windows (`ui::window`) — the small confirmations, the
    /// exchange dialogs and the lock screen's own.
    #[must_use]
    pub fn flow(&self) -> Option<WindowFlow> {
        Some(match self {
            Self::Settings | Self::Help => WindowFlow::Settings,
            Self::IdentityDialog => WindowFlow::Identity,
            Self::SectionNames => WindowFlow::TagNames,
            Self::ChangePassword => WindowFlow::ChangePassword,
            Self::EnableTpm | Self::DisableTpm => WindowFlow::Tpm,
            Self::EnableCapture | Self::DisableCapture => WindowFlow::Capture,
            Self::BackupPassword | Self::BackupRecoveryCode => WindowFlow::Backup,
            Self::RestorePassword | Self::RestoreNewPassword | Self::RestoreSafetyCopy => {
                WindowFlow::Restore
            }
            Self::WipeConfirm | Self::WipeFinalConfirm => WindowFlow::Wipe,
            Self::DeleteLeftovers => WindowFlow::DeleteLeftovers,
            Self::None
            | Self::NewNote
            | Self::DeleteConfirm
            | Self::NameMigration
            | Self::SecureSend
            | Self::SaveFailedLockConfirm
            | Self::SecureImportPreview
            | Self::PromoteInterruptedSave
            | Self::UnsavedChangesConfirm { .. } => return None,
        })
    }

    /// Whether this is one of the in-scope windows drawn by `ui::window`.
    #[must_use]
    pub fn is_window(&self) -> bool {
        self.flow().is_some()
    }
}

/// Which tab the Identity & Contacts dialog opens on.
///
/// Set by the Exchange menu just before the dialog is opened, and taken (reset
/// to `None`) by the dialog on its first frame so the user can still switch
/// tabs by hand afterwards. Holds no sensitive data, so it is not zeroized.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdentityTab {
    MyIdentity,
    Contacts,
    /// The add-contact form. Its own tab rather than a panel that unfolds under
    /// the contact list — see `ui::identity_dialog::show_add_contact_tab`.
    AddContact,
}

impl IdentityTab {
    /// The tab's position in the bar, which is what `App::identity_dialog_tab`
    /// stores.
    #[must_use]
    pub fn index(self) -> u8 {
        match self {
            Self::MyIdentity => 0,
            Self::Contacts => 1,
            Self::AddContact => 2,
        }
    }

    /// The tab a stored index names.
    ///
    /// Anything outside the range falls back to the first tab rather than
    /// panicking: the index is a plain `u8` in `App`, and a dialog that refuses
    /// to render is worse than one that opens on My Identity.
    #[must_use]
    pub fn from_index(index: u8) -> Self {
        match index {
            1 => Self::Contacts,
            2 => Self::AddContact,
            _ => Self::MyIdentity,
        }
    }

    /// The label painted on the tab.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::MyIdentity => crate::i18n::t().exchange_my_identity,
            Self::Contacts => crate::i18n::t().exchange_contacts,
            Self::AddContact => crate::i18n::t().exchange_add_contact,
        }
    }
}

/// Which help page Settings' help row opened (D3).
///
/// Set by the row's three buttons just before [`ActiveDialog::Help`] opens. The
/// label lives on the enum itself, the way [`IdentityTab`]'s does, so a page
/// cannot be added to the row and forgotten in the window.
///
/// Holds no sensitive data, so it is not zeroized — but it *is* reset on lock,
/// because which page the user was last reading is session state like any other.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum HelpPage {
    /// The keyboard shortcut table.
    #[default]
    Shortcuts,
    /// The reference for every feature and control in the application.
    Features,
    /// The manifesto, and what the application is built on.
    About,
    /// The third-party licence notices, opened from About's **Licences**
    /// button (`LIC-02`). Not in the help row: `← Back` returns to About.
    Licences,
}

impl HelpPage {
    /// Every page the help row has a button for, in the order it draws them.
    /// [`HelpPage::Licences`] is reached from About instead.
    pub const ALL: [Self; 3] = [Self::Shortcuts, Self::Features, Self::About];

    /// The label on the page's button, and the title of its window.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Shortcuts => crate::i18n::t().help_shortcuts,
            Self::Features => crate::i18n::t().help_features,
            Self::About => crate::i18n::t().help_about,
            Self::Licences => crate::i18n::t().help_licences,
        }
    }
}

/// Everything a backup needs, held between the recovery-code dialog and the job.
///
/// `start_backup` fills it, the code dialog goes up, and `start_staged_backup`
/// hands it to the worker — so the user sees the code before the file exists,
/// and nothing has to be re-read or re-typed between the two dialogs.
///
/// SECURITY: every field that holds a secret is wiped by its own type.
/// `VaultPayload` zeroizes on drop and `Zeroizing<String>` wipes the password,
/// so dropping this — which `App::lock` and `cancel_staged_backup` both do — is
/// the wipe. The recovery code is deliberately **not** in here: it lives in
/// `App::backup_recovery_code`, because the dialog needs to render it while this
/// is still waiting.
pub struct StagedBackup {
    pub payload: Box<crate::notes::model::VaultPayload>,
    pub vault_uuid: [u8; 16],
    pub vault_name: Option<String>,
    pub password: zeroize::Zeroizing<String>,
    pub dest: std::path::PathBuf,
}

/// How far startup has got, and the gate `R-06` option A rests on.
///
/// The cryptographic self-test (§6.8) is a full Argon2id derivation at
/// production cost — roughly 0.6 s on the machine ARCHITECTURE.md §17 names and
/// several seconds on the weakest ARM64 tablet the Store reaches. It used to run
/// in `main`, before `eframe::run_native`, so that whole wait was spent with no
/// window on the screen and nothing to say why. It now runs behind a window that
/// is already up and already says what it is doing.
///
/// **The self-test is not weakened, shortened or made conditional by this.** It
/// is the same six primitives against the same vectors, and a build that fails
/// it still exits non-zero without touching a vault. What moved is *when* it
/// runs relative to the first frame, which is a presentation decision and
/// nothing else. Running it at cheaper parameters was rejected outright: the
/// second Argon2id vector exists precisely to catch a build that derives at
/// parameters other than the ones it was handed, and substituting the
/// self-test's own parameters reproduces that bug class.
///
/// # Why three states and not a `bool`
///
/// Because the frame has to reach the screen *first*. `eframe` calls
/// [`eframe::App::logic`] before [`eframe::App::ui`] in the same pass, so a
/// self-test run on the first `logic` call would still finish before anything
/// was ever painted — which is the behaviour being fixed, moved one function
/// along. [`Startup::Painted`] is what distinguishes "no frame has been laid
/// out" from "one has, and the next `logic` pass may spend 0.6 s".
///
/// # What must not happen before [`Startup::Ready`]
///
/// **No vault is read and no vault is written.** That is the invariant the
/// finding's own acceptance criterion names, and it does **not** hold
/// structurally — `App::verifying`'s predecessor read the vault twice before
/// returning. Both of those reads are now in [`App::finish_startup`], which this
/// gate runs after the self-test and never before. The full enumeration of the
/// paths, and which of them this had to move, is on [`App::finish_startup`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Startup {
    /// Nothing has been laid out yet. The lock screen draws itself disabled
    /// with [`crate::ui::lock_screen::verifying_notice`] on it, its vault-presence
    /// poll does not run, and no vault file has been opened.
    Verifying,
    /// A frame carrying that notice has been laid out, so it is on its way to
    /// the screen. The next `logic` pass runs the self-test.
    Painted,
    /// The self-test passed and [`App::finish_startup`] has run. From here on
    /// this is an ordinary lock screen.
    Ready,
}

/// Central application state passed to eframe.
#[allow(clippy::struct_excessive_bools)]
pub struct App {
    pub screen: AppScreen,

    /// How far startup has got — see [`Startup`], and `R-06`.
    pub(crate) startup: Startup,

    // ── Lock screen ───────────────────────────────────────────────────────────
    /// Raw text in the password field (zeroized on unlock/lock).
    pub password_input: String,
    /// Number of consecutive failed password attempts at the live vault.
    ///
    /// The in-memory mirror of the counter trailer inside `vault.agamemlock`,
    /// seeded from it in [`App::new`] and refreshed by the lock screen. The
    /// backup-restore dialog (Ctrl+Shift+R) counts guesses at the backup's own
    /// vault in [`App::restore_failed_attempts`].
    ///
    /// When no vault file exists yet this is the only record there is; once one
    /// does, the trailer is the authority and this field follows it.
    pub failed_attempts: u32,
    /// When Some, the time at which the current delay expires.
    ///
    /// One delay for the whole application, for the same reason: switching to a
    /// different password-entry dialog must not be a way out of a running wait.
    pub delay_until: Option<Instant>,
    /// Last error message shown on the lock screen.
    pub lock_error: String,
    /// The background job this screen is waiting on, if any.
    ///
    /// At most one at a time. Every screen that can start one disables its own
    /// submit control while it is out, so a second cannot be started, and
    /// nothing else in the application needs to reason about concurrent jobs.
    pub pending: Option<crate::jobs::Pending>,
    /// The file window an operation is waiting on, if any: where a backup or an
    /// exchange file goes, or which one to open (`SEC-03`).
    ///
    /// Windows draws it, on a thread of its own, so everything else here goes on
    /// while it is open. See [`crate::ui::file_window`].
    pub(crate) file_window: Option<crate::ui::file_window::FileWindow>,
    /// `BUG-47`: input that came too close behind other input to share its frame.
    /// See [`crate::ui::input_order`].
    pub(crate) waiting_input: crate::ui::input_order::WaitingInput,
    /// `BUG-48`: when a field was last typed in or clicked, on egui's clock.
    /// See [`App::rest_the_caret`].
    caret_used_at: f64,
    /// Whether the deferred lock should save unsaved edits before it tears the
    /// session down — set by [`App::request_lock`], read once when it completes.
    pub(crate) lock_saves_edits: bool,
    /// Set by [`App::lock`]: the next frame drops every `TextEdit` state egui
    /// holds — see [`crate::ui::forget_every_text_edit_state`] (`SEC-01`).
    /// `lock` itself has no `egui::Context` to do it with.
    pub(crate) forget_text_edit_state: bool,
    /// When the final wipe confirmation was opened, for its arming delay
    /// (`BUG-10`, `ui::dialogs::WIPE_FINAL_ARM_DELAY`). Set by
    /// [`App::open_dialog`] every time that dialog is opened.
    pub(crate) wipe_final_shown_at: Option<Instant>,
    /// The job a deferred lock is waiting for, and what it reported — set by
    /// [`App::request_lock`], filled in by [`App::poll_pending_job`], and read
    /// once by [`App::complete_deferred_lock`]. `None` whenever no lock is
    /// deferred. See [`AwaitedJob`].
    pub(crate) lock_awaited_job: Option<AwaitedJob>,
    /// A report of something that happened before the user got here — today,
    /// only that an interrupted save was recovered.
    ///
    /// Separate from [`App::lock_error`] on purpose, and not because there was
    /// nowhere else to put it. It is a report of *success*, so it is not
    /// painted in the failure colour; and it has to survive a failed unlock,
    /// because the moment a user most needs to be told "this vault was
    /// recovered from an interrupted save" is the moment their password did not
    /// work and they are deciding whether this is even their vault. Sharing one
    /// slot would have meant the first wrong password replaced the explanation
    /// with "Wrong password." and nothing else.
    ///
    /// The unlock screen has the room: its tallest current state paints down to
    /// 227 px of the 414 px window, so both lines fit with a wide margin. This
    /// was measured, not assumed.
    pub lock_notice: String,
    /// An unlock that has decoded a vault and is waiting for the user to answer
    /// [`ActiveDialog::PromoteInterruptedSave`].
    ///
    /// `None` on every other unlock, and on every unlock that needs no
    /// confirmation: it is set only between the moment `finish_unlock` decides to
    /// ask and the moment the answer comes back, and either answer takes it.
    ///
    /// SECURITY: it holds a decrypted payload and the key it opened under, which
    /// is why it is on [`App::zeroize_secrets`]' list rather than merely cleared
    /// — so a lock, a quit and a `Drop` all wipe it, as they do the open vault.
    /// It is no new class of exposure: the same payload is in this process's heap
    /// for every frame the unlock job is in flight, and `VaultPayload` zeroizes
    /// on drop, which is what declining does to it. Nothing reads it but
    /// `ui::lock_screen`, and while it is set the screen is the locked one.
    pub(crate) held_unlock: Option<Box<crate::ui::lock_screen::HeldUnlock>>,

    // ── Vault / notes ─────────────────────────────────────────────────────────
    /// Decrypted vault payload (None when locked).
    pub vault: Option<VaultPayload>,
    /// The Argon2id key the open vault was unlocked with, held so that edits
    /// can be re-encrypted and persisted without deriving again.
    ///
    /// SECURITY: this replaced a `String` holding the master password itself
    /// for the whole session. Two things improved at once. The password is now
    /// wiped the moment the vault opens, so a memory dump taken mid-session no
    /// longer contains the one secret that opens every backup the user has ever
    /// written — only a key that opens this vault. And the bytes that remain
    /// live inside [`DerivedKey`](crate::crypto::kdf::DerivedKey), whose pages
    /// are pinned with `VirtualLock` and therefore never reach the pagefile,
    /// which a heap `String` never was.
    ///
    /// `None` whenever the vault is locked. Dropped — and so zeroized and
    /// unlocked — by [`App::lock`] and by [`App`]'s own `Drop`.
    pub session_key: Option<crate::crypto::kdf::SessionKey>,
    /// The unlocked vault's UUID (from its header), reused on every re-save
    /// so the vault's identity — and anything keyed to it, like the
    /// failed-attempt counter — stays stable across edits.
    pub vault_uuid: Option<[u8; 16]>,
    /// The vault's display name, from the container header. `None` for a vault
    /// whose name field is empty, until the migration dialog sets one.
    pub vault_name: Option<String>,
    /// True after opening a v1 vault — triggers the one-time name-migration dialog.
    pub needs_name_migration: bool,
    /// Id bytes of the currently selected note.
    pub selected_note_id: Option<[u8; 16]>,
    /// Whether the right panel is in edit mode.
    pub edit_mode: bool,
    /// How many times this session has entered edit mode.
    ///
    /// Folded into the note editor's widget id — see
    /// `ui::note_editor::editor_id` — so every entry into edit mode addresses a
    /// `TextEdit` egui has never seen before, and therefore starts with an empty
    /// `TextEditState`.
    ///
    /// BUG FIX: without it, the undo history of an edit session outlived the
    /// session. Edit a note, save, reopen it and press Ctrl+Z and egui replayed
    /// the edits of the *previous* session — steps the user had already
    /// committed and had no reason to expect to be undone — because the widget
    /// id, and so the stored history behind it, was the same one.
    ///
    /// Counted rather than reset on lock: resetting would hand the first edit
    /// of the next session the id the first edit of this one used, which is the
    /// one case a fresh id is there to prevent. It wraps, at which point a
    /// four-billionth edit session in one process reuses an id no vault still
    /// open could have written.
    pub edit_session_generation: u32,
    /// Edit buffer for the right panel (zeroized on lock).
    pub edit_buffer: String,
    /// The note editor's single-level undo/redo history.
    ///
    /// One step back and one step forward, and no more. See
    /// [`crate::ui::note_editor::EditHistory`] for what that means and why the
    /// editor keeps its own history rather than using the one egui's
    /// `TextEdit` builds.
    ///
    /// SECURITY: it holds note plaintext, so it is wiped by
    /// [`Self::zeroize_secrets`] alongside [`Self::edit_buffer`] and is reset
    /// whenever an edit session begins.
    pub(crate) edit_history: crate::ui::note_editor::EditHistory,
    /// When Some, the instant until which the `[Edit]` button is highlighted.
    ///
    /// Set when the user types into the read-only editor: the note *looks*
    /// editable — the caret lands, text can be selected — but keystrokes go
    /// nowhere, because view mode binds the widget to a throwaway copy. Rather
    /// than leave the user typing into a void, the button that would let them
    /// through lights up. Cleared on lock; holds no secret.
    pub edit_hint_until: Option<Instant>,
    /// Until when the open window's `✕` is lit (I1): something blocked behind
    /// the window was clicked or pressed — see [`App::refuse_behind_window`].
    /// Lit for [`App::EDIT_HINT`], exactly as the `[Edit]` hint is; a repeated
    /// refusal restarts it rather than stacking. Cleared on lock; holds no
    /// secret.
    pub close_hint_until: Option<Instant>,
    /// Note-list sort direction: `true` (the default) puts the most recently
    /// modified note first, `false` the oldest. Toggled by the left panel's
    /// `[⇅]` button and reset to `true` on lock.
    pub note_sort_newest_first: bool,
    /// Title buffer for the note titlebar's editor (zeroized on lock).
    ///
    /// Loaded from the selected note when edit mode is entered and written back
    /// through `VaultPayload::rename_note` on save. It holds a decrypted note
    /// title, so it is wiped on exactly the same paths as [`App::edit_buffer`].
    pub edit_title_buffer: String,
    /// Inline error from the last rename attempt, shown in the titlebar.
    ///
    /// Empty when the title is fine. A non-empty value keeps the editor in edit
    /// mode: a title the model refuses must not be left half-applied with the
    /// content saved around it.
    pub edit_title_error: String,
    /// The section the note open for editing will be in once it is saved —
    /// the titlebar's tag, staged.
    ///
    /// Loaded from the selected note when an edit session begins and written
    /// back by Save, exactly as [`App::edit_title_buffer`] is: through
    /// `main_window::apply_and_persist` / `cmd_save`, between the rename and the
    /// content write, inside the same `note_snapshot` / `restore_note` bracket,
    /// so a save that reaches no disk puts the old section back with the old
    /// title and body. It is part of [`App::has_unsaved_changes`] for the same
    /// reason the title is.
    ///
    /// Vault content: reset on lock.
    pub edit_section: Option<crate::notes::model::Section>,
    /// What Copy in the menu of the editor's text will put on the clipboard.
    ///
    /// Snapped at the moment the secondary pointer button, or a finger, goes down on
    /// the note editor, because that press is what destroys the answer: egui's
    /// `TextCursorState::pointer_interaction` collapses the selection to a caret
    /// on `pointer.any_pressed()`, which is *any* button, so by the time the
    /// `context_menu` closure runs — a frame later, on the release — the
    /// selection the user right-clicked on is gone and Copy took the whole note
    /// instead of the line they had picked out.
    ///
    /// SECURITY: this is decrypted note content, so it is `Zeroizing` and is
    /// wiped when the menu closes or none came of the press, when the selection moves
    /// to another note, and on lock.
    pub context_menu_selection: zeroize::Zeroizing<String>,

    // ── Search ────────────────────────────────────────────────────────────────
    pub search_visible: bool,
    pub search_query: String,
    /// Search scope: `false` (default) matches titles only, `true` also matches
    /// note content. Reset to `false` every time the search bar closes.
    pub search_content: bool,
    /// The search bar's tag filter: `Some` shows only that section's notes.
    /// Reset to `None` every time the search bar closes, on the same terms as
    /// the query and [`App::search_content`] — see [`App::close_search`].
    pub search_section: Option<crate::notes::model::Section>,
    /// `OPT-02`: the lowercased note bodies a content search reads, kept between
    /// frames and checked against each body before reuse — see
    /// [`crate::ui::note_list::ContentIndex`].
    ///
    /// SECURITY: decrypted note content. Emptied by [`App::close_search`], by
    /// `zeroize_secrets` (lock and drop), and on every frame that is not a typed
    /// content search.
    pub search_index: crate::ui::note_list::ContentIndex,

    // ── Dialogs ───────────────────────────────────────────────────────────────
    /// The dialog on screen.
    ///
    /// Written by [`App::open_dialog`], [`App::close_dialog`] and [`App::lock`]
    /// and by nothing else in production code — which is what makes "no window
    /// is ever dropped without its cleanup" a property of three functions
    /// rather than of every call site (decision 35, and
    /// `every_assignment_to_active_dialog_goes_through_the_lifecycle`).
    pub active_dialog: ActiveDialog,
    /// The step a multi-step window is on, zero-based. Reset to the first step
    /// whenever a window is opened — including when a failure reopens the one
    /// already on screen, which is how a final-submit failure returns to step 1.
    pub(crate) dialog_step: usize,
    /// The state the previous pass ended in — see `ui::frame::settle_pass`.
    pub(crate) last_pass_state: Option<crate::ui::frame::LayoutState>,
    /// The page paged content is on, zero-based. Reset to the first page when a
    /// window opens and when a tab changes.
    pub(crate) dialog_page: usize,
    /// An incoming secure note waiting for the open window to close
    /// (decision 34). Its content is already in the `secure_import_*` fields;
    /// the preview opens the first frame no dialog is open.
    pub(crate) incoming_note_waiting: bool,
    /// Title typed in the new-note dialog.
    pub new_note_title: String,
    /// Inline error shown inside dialogs.
    pub dialog_error: String,
    /// The seven names being edited in the Tag Names dialog, in
    /// `Section::ALL` order. Loaded from the vault when the dialog opens.
    ///
    /// SECURITY: owner-chosen names are vault content — wiped by
    /// `zeroize_secrets`, and when the dialog is left.
    pub section_names_buf: [String; crate::notes::model::SECTION_COUNT],

    // ── Wipe confirm dialog ───────────────────────────────────────────────────
    pub wipe_confirm_input: String,

    // ── Auto-lock setting (from the Settings dialog) ──────────────────────────
    /// Autolock minutes staging value while the Settings dialog is open;
    /// committed to the vault only by that row's own inline [Save].
    pub settings_autolock: u16,

    // ── Identity dialog ───────────────────────────────────────────────────────
    pub identity_dialog_tab: u8,
    /// Tab to pre-select the next time the Identity dialog opens.
    pub identity_initial_tab: Option<IdentityTab>,
    pub add_contact_name: String,
    /// The last edit of the Add Contact name field had characters the field
    /// does not accept, and they were dropped (`sanitize_contact_name`): the
    /// tab says which characters it takes under the field until an edit is
    /// accepted whole, the form is cleared, or the dialog closes.
    pub add_contact_name_rejected: bool,
    pub add_contact_key: String,
    pub add_contact_key_error: String,
    pub add_contact_verified: bool,

    // ── Settings: the help pages and the vault's facts ────────────────────────
    /// Which help page [`ActiveDialog::Help`] shows. Set by Settings' help row;
    /// reset on lock.
    pub help_page: HelpPage,
    /// The directory the vault file lives in, sampled when Settings opens, for
    /// the Vault folder button in its Vault Info block.
    ///
    /// Resolved through [`crate::platform::vault_dir`], which answers correctly
    /// for a packaged (MSIX / Microsoft Store) build as well as for an
    /// unpackaged one — the two write to different places, and a user looking
    /// for their vault has no way to know which of them they are running.
    ///
    /// Sampled on open rather than per frame: the answer cannot change while the
    /// window is on screen. `None` when the directory does not resolve at all,
    /// in which case the button is disabled.
    pub vault_folder: Option<String>,

    // ── Settings dialog ───────────────────────────────────────────────────────
    /// The `vault-safety-*.agamemlock` files beside the vault, scanned when the
    /// Settings dialog opens.
    ///
    /// Read once on open and again after [Delete All], never per frame —
    /// exactly as [`App::vault_folder`] is, and for the
    /// same reason: this is a `read_dir` of the vault directory, and Settings is
    /// redrawn sixty times a second.
    ///
    /// `cmd_open_settings` is the one way in and always refills this, so what is
    /// on screen is never a stale count. It is cleared when Settings closes
    /// through the `✕` in its title bar or Escape (and by Backup and Restore,
    /// which leave for a file picker), and by [`App::lock`]; a value left behind
    /// by cancelling out of a sub-dialog is inert, because nothing reads it
    /// until the next open has replaced it.
    pub leftover_files: Option<Vec<std::path::PathBuf>>,
    /// Whether the Settings acknowledgement that arms [Delete All] is
    /// currently ticked.
    ///
    /// Local to that one flow and deliberately not a preference: it is `false`
    /// on every entry to Settings (`cmd_open_settings`), `false` again whenever
    /// Settings is left by any route — the two rows that leave for a file
    /// picker, Escape, the title bar's `✕` — and `false` after the delete
    /// it armed has run. The button is disabled while it is `false`, so
    /// clearing it *is* re-disabling the button.
    ///
    /// Kept beside [`Self::leftover_files`] because the two are cleared
    /// together, by the same lines, every time.
    pub delete_leftovers_confirmed: bool,

    /// Whether the dialog flow now open was reached from Settings.
    ///
    /// It decides one thing: whether that dialog draws `← Back`. Back returns
    /// to Settings, so it may only be offered where the panel is
    /// where the user came from — Backup and Restore are also reachable from
    /// `Ctrl+Shift+B` / `Ctrl+Shift+R`, and Restore from the unlock screen,
    /// where there is no open vault and no panel to go back to.
    ///
    /// # Why one flag is enough, and what keeps it from going stale
    ///
    /// Exactly one modal is open at a time ([`Self::active_dialog`] is one
    /// value), so there is only ever one flow to describe. What makes that
    /// safe is that **every entry point into a flow writes this field**, rather
    /// than only the ones that set it: `cmd_backup`, `cmd_restore`,
    /// `cmd_change_password`, `cmd_tpm_protection` and `cmd_wipe_prompt` each
    /// clear it as their first act, and the Settings handler sets it
    /// again after the command it ran has opened the dialog. A flag left behind
    /// by a previous visit therefore cannot survive the next entry, whichever
    /// door it comes through.
    ///
    /// What deliberately does **not** clear it is a *step* inside a flow: the
    /// backup password dialog handing over to the recovery code, or the restore
    /// password dialog to the new-password one. Those are the same flow, and
    /// Back has to go on meaning "the panel I came from" across them.
    ///
    /// Cleared by [`Self::lock`] as well, with the rest of the dialog state.
    pub(crate) opened_from_settings: bool,

    // ── Secure send dialog ────────────────────────────────────────────────────
    pub secure_send_contact_idx: usize,

    // ── Secure import preview dialog ──────────────────────────────────────────
    pub secure_import_note: Option<crate::notes::model::Note>,
    pub secure_import_sender_name: Option<String>,
    pub secure_import_sender_fp: String,
    pub secure_import_is_verified: bool,
    pub secure_import_timestamp: i64,
    /// The 16-byte `message_id` of the `.agasec` file being previewed.
    ///
    /// SECURITY: the vault records every id it has imported, and an id it
    /// already holds is refused — which is what makes one exchange file
    /// importable once per vault instead of once a day for a week. The id is
    /// kept from the moment the preview opens, because the file's bytes are gone
    /// by the time the user presses [Import Note]. Cleared with the rest of the
    /// preview state.
    pub secure_import_message_id: Option<[u8; 16]>,

    // ── Ctrl+Shift+R Restore (re-encrypt) ─────────────────────────────────────
    /// Path of the file chosen by the restore file dialog.
    pub restore_backup_path: String,
    /// Vault name extracted from the backup file header (shown in dialog).
    pub restore_vault_name: String,
    /// Formatted modification date of the backup file.
    pub restore_file_date: String,
    /// Raw encrypted bytes of the selected backup file.
    pub restore_bytes: Vec<u8>,
    /// Vault UUID extracted from the backup file header.
    pub restore_backup_uuid: [u8; 16],
    /// The TPM supplement the picked file's counter trailer is tagged with, if
    /// its header is bound and this machine can unseal it; `None` otherwise —
    /// which is every real backup, because backups are written unbound.
    ///
    /// SECURITY: read from the picked file's own header by the same helper the
    /// lock screen uses (`storage::counter_trailer_supplement`), so a file's
    /// trailer is keyed the same way whichever flow touches it. When the two
    /// flows keyed one trailer differently, each failed the other's tag and both
    /// failed open (F-02). `Zeroizing`, and cleared with the rest of the restore
    /// state.
    pub restore_tpm_supplement: Option<zeroize::Zeroizing<[u8; 32]>>,
    /// Consecutive wrong backup passwords for the vault being restored.
    ///
    /// SECURITY: **not** [`Self::failed_attempts`], and the difference is the
    /// whole of what makes the restore throttle correct. That field is the live
    /// vault's count, read out of the trailer inside `vault.agamemlock`; this
    /// one belongs to the backup the user picked, and is read out of the
    /// trailer inside **that** file — the same 44-byte structure, tagged with
    /// the backup's own vault UUID.
    ///
    /// Keeping it in the backup rather than in a file beside the vault is what
    /// makes it inseparable from what it protects: copy the backup and the
    /// count goes with it, and there is nothing to delete that would reset the
    /// throttle without destroying the backup itself.
    ///
    /// Seeded from that file every time the Restore flow opens a backup
    /// (`main_window::cmd_restore`), so it survives cancelling the restore and
    /// survives relaunching the application. A wrong password here never moves
    /// the live vault's trailer, and a wrong password on the lock screen never
    /// moves this.
    pub restore_failed_attempts: u32,
    /// When the restore's own mandatory delay runs out.
    ///
    /// The counterpart of [`Self::delay_until`] for the restore counter, and
    /// independent of it for the same reason. Seeded from the persisted
    /// `last_fail_at` on every entry to the flow, so the wait survives a
    /// relaunch exactly as the lock screen's does.
    pub restore_delay_until: Option<Instant>,
    /// Password typed for the backup file (sensitive — zeroized on close/lock).
    pub restore_password_buf: String,
    /// Error shown inside the backup-password dialog.
    pub restore_password_error: String,
    /// Decrypted vault payload from the backup file (held until re-encrypt step).
    pub restore_payload: Option<crate::notes::model::VaultPayload>,
    /// New device password (sensitive — zeroized on close/lock).
    pub restore_new_pw_buf: String,
    /// Confirm field for the new device password (sensitive — zeroized on close/lock).
    pub restore_new_pw_confirm: String,
    /// Error shown inside the new-password dialog.
    pub restore_new_pw_error: String,
    /// Restore's acknowledgement box (`L4`): nobody can recover the new
    /// password. Unticked whenever the step opens or is left,
    /// held here only, written nowhere; [Restore] is disabled until it is ticked.
    pub restore_new_pw_confirmed: bool,
    /// Password the next backup will be encrypted under (sensitive — zeroized
    /// on close/lock).
    pub backup_pw_buf: String,
    /// Confirm field for the backup password (sensitive — zeroized on
    /// close/lock).
    pub backup_pw_confirm: String,
    /// Error shown inside the backup-password dialog.
    pub backup_pw_error: String,
    /// The recovery code generated for the backup the user is part-way through
    /// taking: drawn once the destination is chosen, shown to them, and handed
    /// to the job when they dismiss the dialog.
    ///
    /// SECURITY: the code itself, not a rendering of it. The dialog renders it
    /// afresh on each frame into a buffer that is wiped when that frame ends, so
    /// no rendered copy outlives the moment it is on screen — and nothing here
    /// holds a `String` that could be reallocated, logged or carried into a
    /// panic message. [`crate::crypto::recovery_code::RecoveryCode`] zeroizes
    /// its bytes and releases its locked pages on drop, so setting this to
    /// `None` — which [`App::lock`] does — is the wipe.
    ///
    /// It is `Some` only between the destination picker and the backup job
    /// starting. Nothing writes it to disk: see
    /// [`crate::crypto::recovery_code`].
    pub backup_recovery_code: Option<crate::crypto::recovery_code::RecoveryCode>,
    /// The backup waiting on the recovery-code dialog. See [`StagedBackup`].
    pub backup_staged: Option<Box<StagedBackup>>,
    /// The recovery-code screen's mandatory checkbox: "I have saved this
    /// recovery code somewhere safe, away from the backup file." (D7).
    ///
    /// SECURITY: the gate. [Create backup] is enabled only while this is set,
    /// and while it is not — with the recovery-code screen open — the window is
    /// held and everything behind it refused
    /// ([`App::backup_code_unacknowledged`]). False on every new code, and on
    /// every exit from the flow. Replaced typing the code back, which held a
    /// second plaintext copy of the code in a `String`. See
    /// `ui::dialogs::show_backup_recovery_code_dialog`.
    pub backup_code_saved: bool,
    /// The recovery code typed into the restore dialog, when the backup needs
    /// one (sensitive — zeroized on close/lock).
    ///
    /// Held as typed, normalised and check-summed by
    /// [`crate::crypto::recovery_code::RecoveryCode::parse`] when the dialog is
    /// submitted — which is before any job is spawned, so a mistyped code never
    /// reaches a derivation and never charges an attempt.
    pub restore_recovery_code_buf: String,
    /// Whether the backup the restore flow is opening declares that it needs a
    /// recovery code.
    ///
    /// Read from the file's own header by `begin_restore_from`, which is the
    /// whole point of the header flag: the file says what it needs, so the user
    /// does not have to remember what kind of backup they took.
    pub restore_needs_recovery_code: bool,
    /// Path of the safety copy the last successful restore wrote.
    ///
    /// Set immediately *after* the restore locks the vault — `lock()` clears it
    /// like every other transient dialog field — so the safety-copy dialog can
    /// name the file it is offering to delete. `None` whenever that dialog is
    /// not open.
    pub restore_safety_path: Option<std::path::PathBuf>,

    // ── F15 Change master password ────────────────────────────────────────────
    /// Current master password typed for verification (zeroized on close/lock).
    pub change_pwd_current: String,
    /// New master password (zeroized on close/lock).
    pub change_pwd_new: String,
    /// Confirm field for the new master password (zeroized on close/lock).
    pub change_pwd_confirm: String,
    /// Error shown inside the change-password dialog.
    pub change_pwd_error: Option<String>,

    // ── TPM 2.0 hardware binding ──────────────────────────────────────────────
    /// True when the open vault carries TPM fields in its header (hardware-bound).
    pub tpm_enabled: bool,
    /// The TPM key name (UUID v4 string) for the current vault.
    pub tpm_key_name: Option<String>,
    /// Password typed in the Enable/Disable TPM dialog (zeroized on close/lock).
    pub tpm_dialog_password: String,
    /// Error shown inside the TPM dialog.
    pub tpm_dialog_error: String,

    // ── Screen-capture protection setting (`REL-04`) ──────────────────────────
    /// Password typed in the Enable/Disable Screen Capture Protection dialog
    /// (zeroized on close/lock, exactly like [`Self::tpm_dialog_password`]).
    pub capture_dialog_password: String,
    /// Error shown inside that dialog.
    pub capture_dialog_error: String,

    // ── Lock screen: create-vault mode ────────────────────────────────────────
    /// True when the lock screen is in "create new vault" mode.
    pub lock_create_mode: bool,
    pub create_password_confirm: String,
    pub create_password_error: String,
    /// Checkbox: user acknowledges the password cannot be recovered.
    pub create_vault_confirmed: bool,

    // ── Lock screen: replace-existing-vault confirmation (B10) ────────────────
    /// True while the "a vault already exists" confirmation dialog is open.
    pub show_replace_vault_confirm: bool,
    /// Text typed into that dialog; must equal `CONFIRM` exactly to proceed.
    pub replace_vault_input: String,
    /// Inline error shown inside the replace-vault dialog.
    pub replace_vault_error: String,

    // ── Vault name (shared: create mode + migration dialog) ───────────────────
    /// Vault name input buffer used in create-vault mode and name-migration dialog.
    pub vault_name_input: String,
    /// Inline error for vault name validation.
    pub vault_name_error: String,

    // ── Status bar ────────────────────────────────────────────────────────────
    /// Transient status message (e.g. "Saved", "Backup created").
    pub status_message: String,
    /// When the status message was last set; used for the auto-clear timer.
    pub status_message_at: Option<Instant>,
    /// How long the current status message stays on screen, in seconds.
    /// Defaults to 2.0; security notices (F12) use 5.0.
    pub status_message_secs: f32,

    // ── Security timers ───────────────────────────────────────────────────────
    pub autolock: AutoLockTimer,
    /// The armed clipboard auto-clear: when the last copy occurred and, as a
    /// salted digest, what it was (`ARCH-03`). `None` when nothing is armed.
    pub clipboard_clear: Option<crate::security::clipboard::PendingClear>,

    // ── Lock screen: vault-file poll ─────────────────────────────────────────
    /// When the lock screen last asked the filesystem whether the vault file
    /// still exists.
    ///
    /// The check is a `stat` on a path that is almost always in the OS cache,
    /// but the lock screen repaints continuously while a countdown is running,
    /// so it is rate-limited to [`crate::ui::lock_screen::VAULT_POLL_INTERVAL`]
    /// rather than run on every frame.
    pub vault_presence_checked_at: Option<Instant>,

    // ── Quit guard ────────────────────────────────────────────────────────────
    /// The question a first `✕` or Ctrl+Q has asked over unsaved edits.
    pub(crate) quit_question: Option<crate::ui::main_window::QuitQuestion>,
    /// Set by the press that answers it: the user has been told about the unsaved
    /// edits and is leaving without them.
    ///
    /// The window does not close in the frame of that press. Ctrl+Q asks egui to
    /// close it, and that arrives a frame later as the request a `✕` makes, at
    /// the same guard. With only the arming to go by, which the press had just
    /// spent, the guard took it for a first press and refused it, so Ctrl+Q never
    /// closed a window over unsaved edits however often it was pressed
    /// (`BUG-38`). [`App::on_exit`](eframe::App::on_exit) reads it too.
    pub quit_confirmed: bool,

    // ── The write that did not land ───────────────────────────────────────────
    /// True from the moment a save failed until one succeeds: the in-memory
    /// vault holds work that **never reached the disk**.
    ///
    /// `R-01`. Everything else [`App::has_unsaved_changes`] knows is a
    /// comparison of two buffers in memory, and a save mutates the payload
    /// *before* it writes — so the instant a write failed, those buffers agreed
    /// and the predicate said "nothing unsaved" about work that existed nowhere
    /// but in RAM. The six guards built on that predicate then waved through
    /// exactly the discards they exist to stop: the auto-lock that saves first,
    /// the window closing, the note switch, the backup.
    ///
    /// This is the session remembering the disk, which the buffers cannot do.
    /// Set in [`crate::ui::main_window::persist_vault`]'s failure path, cleared
    /// by a write that succeeded, and cleared by [`App::lock`] because a locked
    /// session has no in-memory work left to be unsaved.
    ///
    /// ## Why this is still here after `R-01` option B
    ///
    /// Option B landed: the **editor** save path is write-then-commit. The note
    /// is staged, the file is written from the staged payload, and a write that
    /// reached no disk is rolled back through
    /// `VaultPayload::note_snapshot`/`restore_note`, so the note in memory holds
    /// exactly what the file holds. For that path the buffer comparison in
    /// [`App::has_unsaved_changes`] can no longer disagree with the disk at all,
    /// and this flag adds nothing to it.
    ///
    /// **It is kept, deliberately, and it is not redundant.** The decision was
    /// taken explicitly rather than by leaving the field alone: the editor is
    /// not the only thing that mutates the payload before it writes. A note
    /// added, a note deleted, the auto-lock timeout changed, a contact or an
    /// identity through `ui::identity_dialog::persist_vault` — each mutates
    /// state the buffer comparison does **not** compare against anything, so
    /// after one of those saves fails there is no comparison that could notice.
    /// The predicate's own subject matter is editor work, so it was never going
    /// to see them structurally; what it can do is be told, and this is what
    /// tells it. Removing the flag on the strength of the editor path being
    /// fixed would reopen the finding for every other path at once.
    ///
    /// So: structural where the predicate's own comparison reaches, and this
    /// flag for everything beyond it. The ordering fault option B named is
    /// fixed; the flag is belt-and-braces for the paths option B does not
    /// reach, and it is cheap — one `bool` and one `OR`.
    pub unsaved_on_disk: bool,

    // ── Screen-capture protection ─────────────────────────────────────────────
    /// The window affinity Windows last *accepted*: what is in effect now, as
    /// far as this process can know. [`App::sync_capture_protection`] asks for
    /// another only when it differs from what is wanted, and retries a refused
    /// request once a frame.
    capture_affinity: CaptureAffinity,
    /// The frame number from which a protection no longer wanted may be taken
    /// away — see [`CAPTURE_RELEASE_FRAMES`]. `None` while nothing is pending.
    capture_release_at: Option<u64>,
    /// `M-04` — how long the exclusion has been missing **while it is wanted**,
    /// and whether the user has been told. See
    /// [`crate::security::screenshot::ExclusionWatch`].
    capture_watch: crate::security::screenshot::ExclusionWatch,

    // ── Branding ──────────────────────────────────────────────────────────────
    /// The lock screen's wordmark, decoded at most once and never zeroized.
    ///
    /// `M-19` — a three-state type rather than an `Option`, because a PNG that
    /// will not decode has to be *remembered* as having failed. See
    /// [`crate::ui::lock_screen::LogoState`] for why that is not an abort.
    pub logo: crate::ui::lock_screen::LogoState,

    // ── Vault file lock (Windows) ─────────────────────────────────────────────
    /// Open handle preventing deletion of the vault file while unlocked.
    /// NOT zeroizable (File doesn't impl Zeroize); taken before atomic rename.
    vault_file_lock: Option<std::fs::File>,

    // ── CLI / file association ────────────────────────────────────────────────
    /// Path of an .agasec file passed on the command line; consumed once
    /// the vault is unlocked.
    pub pending_file: Option<std::path::PathBuf>,
}

/// Name the system fallback face is registered under, when one is found.
pub(crate) const SYSTEM_FALLBACK_FONT: &str = "SystemFallback";

/// Name Windows' own Japanese face is registered under, when one is found.
const SYSTEM_JAPANESE_FONT: &str = "SystemJapanese";

/// Names the bundled Japanese faces are registered under (see
/// [`build_font_definitions`]).
pub(crate) const JAPANESE_FONT: &str = "AgamemLockSansJP";
pub(crate) const JAPANESE_FONT_MEDIUM: &str = "AgamemLockSansJP-Medium";

/// The regular one of them.
const JAPANESE_FACE: &[u8] = include_bytes!("../assets/fonts/AgamemLockSansJP-Regular.ttf");

/// Windows system fonts that carry the symbol ranges IBM Plex does not, best
/// first.
///
/// Segoe UI Symbol (`seguisym.ttf`) is the one to want on Windows 10/11: it
/// covers the arrow blocks, dingbats and geometric shapes a UI reaches for.
/// The rest are there so a stripped install still gets *something* — Segoe UI
/// itself carries the common arrows, and Arial is on every Windows there has
/// ever been.
///
/// Empty off Windows: `WINDIR` is not set, and there is nothing at these paths
/// to read.
fn system_fallback_font_paths() -> Vec<std::path::PathBuf> {
    windows_fonts(&["seguisym.ttf", "seguiemj.ttf", "segoeui.ttf", "arial.ttf"])
}

/// Windows' own Japanese fonts, the closest in weight to the bundled face first.
///
/// Yu Gothic and MS Gothic are on every Windows 10 and 11, whatever its language
/// ("Windows 10 font list" and "Windows 11 font list" on learn.microsoft.com).
/// Meiryo comes with the Japanese language, and stands in should a later Windows
/// make the other two optional as well.
fn japanese_font_paths() -> Vec<std::path::PathBuf> {
    windows_fonts(&["YuGothM.ttc", "YuGothR.ttc", "meiryo.ttc", "msgothic.ttc"])
}

/// Where the Windows fonts of these `names` are. None off Windows.
fn windows_fonts(names: &[&str]) -> Vec<std::path::PathBuf> {
    let Some(windir) = std::env::var_os("WINDIR").map(std::path::PathBuf::from) else {
        return Vec::new();
    };
    let fonts = windir.join("Fonts");
    names.iter().map(|name| fonts.join(name)).collect()
}

/// Reads the first system fallback font that can be used, or `None`.
///
/// Read at runtime rather than compiled in: these are Microsoft's fonts, they
/// are not ours to redistribute inside the binary, and a machine that is missing
/// them still has to start.
pub(crate) fn system_fallback_font() -> Option<Vec<u8>> {
    first_usable_font(system_fallback_font_paths())
}

/// The bytes of the first of `paths` that can be read **and is a font**.
///
/// `BUG-25`: "exists" used to be enough, and it is not. egui panics on a
/// registered font its parser refuses, `panic = "abort"` turns that into a
/// process that is gone before its window is drawn, and the file is Windows'
/// own: one damaged by a disk error or replaced by a "font changer" would have
/// stopped AgamemLock from starting at all, for as long as it stayed damaged.
/// So a file is asked the question egui will ask, with the parser egui will ask
/// it with, and one that is not a font is passed over like one that is missing.
fn first_usable_font(paths: Vec<std::path::PathBuf>) -> Option<Vec<u8>> {
    paths
        .into_iter()
        .filter_map(|path| std::fs::read(path).ok())
        .find(|bytes| is_a_font(bytes))
}

/// Whether egui can load `bytes` as a font.
///
/// `epaint`'s `FontFace::new` fails on exactly one thing, `skrifa`'s
/// `FontRef::from_index` for face 0, and that failure is the panic. Everything
/// after it — a missing table, a broken glyph — reads as an absent glyph.
/// `tests::every_font_the_check_accepts_is_one_egui_loads` holds the two to one
/// answer.
fn is_a_font(bytes: &[u8]) -> bool {
    skrifa::FontRef::from_index(bytes, 0).is_ok()
}

/// Registers the bundled IBM Plex faces on `ctx`, plus a system fallback face.
///
/// Split out of [`App::new`] so it can be exercised without a window: the
/// top bar asks for the medium cut by family name, and an unregistered family
/// is a panic inside egui's layout, not a fallback.
///
/// Built for the interface language in use (see [`build_font_definitions`])
/// and recorded on `ctx`, so [`sync_fonts`] can tell when a language change
/// needs them rebuilt.
pub(crate) fn install_fonts(ctx: &egui::Context) {
    let japanese = crate::i18n::current() == crate::i18n::Lang::Ja;
    ctx.set_fonts(fonts_of_an_interface(japanese));
    ctx.data_mut(|d| d.insert_temp(fonts_installed_for(), japanese));
}

/// Every face an interface draws with: the bundled ones, and Windows' own for
/// what those cannot draw.
///
/// `BUG-45`: the Japanese interface takes a Japanese face from Windows as well.
/// The bundled one is a subset with the characters of the interface and no
/// others. A third of the kana are missing from it, so a *note* in Japanese was
/// broken up by empty boxes until it could not be read. It stays in front: the
/// interface looks the same with or without Windows' face.
fn fonts_of_an_interface(japanese: bool) -> egui::FontDefinitions {
    let mut fonts = build_font_definitions(system_fallback_font(), japanese);
    if japanese {
        if let Some(face) = first_usable_font(japanese_font_paths()) {
            append_to_every_family(&mut fonts, SYSTEM_JAPANESE_FONT, japanese_face(face));
        }
    }
    fonts
}

/// `face`, lowered or raised so that its characters stand on the same line as
/// those of the bundled Japanese face beside them.
///
/// egui centres the row of a fallback face on the row of the family's first
/// (`epaint`'s `text_layout`), and counts the face's line gap as a part of its
/// row. Yu Gothic's is half an em, so left alone its characters would float
/// above their neighbours by almost a quarter of their size.
fn japanese_face(face: Vec<u8>) -> egui::FontData {
    // How far the baseline is below the middle of the face's row, in ems.
    let baseline = |font: &[u8]| {
        use skrifa::MetadataProvider as _;
        let font = skrifa::FontRef::from_index(font, 0).ok()?;
        let m = font.metrics(
            skrifa::instance::Size::new(1.0),
            skrifa::instance::LocationRef::default(),
        );
        Some((m.ascent + m.descent - m.leading) / 2.0)
    };
    let y_offset_factor = match (baseline(JAPANESE_FACE), baseline(&face)) {
        (Some(bundled), Some(system)) => bundled - system,
        _ => 0.0,
    };
    egui::FontData::from_owned(face).tweak(egui::FontTweak {
        y_offset_factor,
        ..Default::default()
    })
}

/// Registers `face` as `name` and puts it last in every family, where it is
/// reached only for a codepoint no face before it carries: no text they can draw
/// changes shape because it is there.
fn append_to_every_family(fonts: &mut egui::FontDefinitions, name: &str, face: egui::FontData) {
    fonts
        .font_data
        .insert(name.to_owned(), std::sync::Arc::new(face));
    for family in fonts.families.values_mut() {
        family.push(name.to_owned());
    }
}

/// Where [`install_fonts`] records whether the installed fonts are the
/// Japanese interface's.
fn fonts_installed_for() -> egui::Id {
    egui::Id::new("agamemlock_fonts_installed_for_japanese")
}

/// Rebuilds the fonts when the interface language has moved into or out of
/// Japanese since they were installed, and has the pass drawn again with them.
///
/// BUG FIX (2026-12-17, the owner's laptop): after the language was switched
/// from Japanese to any other on the lock screen, small black and grey specks
/// and dashes were drawn over the text — on the lock screen, and in the vault
/// window after signing in. Japanese puts several hundred new glyphs into
/// egui's glyph atlas at every size it is drawn in, and the atlas grows and
/// is uploaded to the GPU piece by piece; the text drawn afterwards sampled
/// pieces of that texture that did not hold what the atlas held. The atlas as egui builds it was checked against a copy
/// rebuilt from exactly the texture uploads an integration applies, at 100,
/// 125, 150 and 200 % scale, and the two were identical: what went wrong was in
/// the texture on the GPU, which no test here can see.
///
/// The cure does not depend on finding that fault. Different font definitions
/// make egui drop its fonts and atlas at the start of the next pass and build
/// new ones, which reach the GPU as one whole new texture; so the language
/// that is left takes its atlas with it, and the one that is entered starts
/// from a clean texture. The discard has the pass that noticed the change drawn
/// again at once with the new fonts, so no frame is presented with the old.
pub(crate) fn sync_fonts(ctx: &egui::Context) {
    let japanese = crate::i18n::current() == crate::i18n::Lang::Ja;
    let installed: Option<bool> = ctx.data(|d| d.get_temp(fonts_installed_for()));
    if installed != Some(japanese) {
        install_fonts(ctx);
        ctx.request_discard("the interface language changed the installed fonts");
    }
}

/// Builds the application's [`egui::FontDefinitions`].
///
/// `fallback` is the bytes of a system font appended *last* to every family, so
/// it is consulted only for codepoints none of the bundled faces carry. Taken as
/// an argument rather than read inside, so the wiring can be tested on a host
/// that has no Windows fonts on it.
///
/// BUG FIX: without this the note list's `[⇅]` sort button was blank. U+21C5 is
/// absent from IBM Plex Sans *and* from every face egui bundles by default, and
/// a codepoint no font in the family carries lays out as the replacement box —
/// which has a width, so the geometry test that only checked "the glyph laid out
/// to something" passed on an empty button.
///
/// `japanese` is whether the set is the Japanese interface's.
///
/// The Japanese faces are in every family only for the Japanese interface.
/// Every other interface has the regular face in the proportional family alone,
/// for the one thing it still writes in Japanese — the language's own name,
/// 日本語, in the language pickers — and nothing in a medium or monospace run
/// can reach a Japanese glyph. The two sets differ on purpose: a language
/// change across them is what makes egui rebuild its glyph atlas
/// ([`sync_fonts`]).
pub(crate) fn build_font_definitions(
    fallback: Option<Vec<u8>>,
    japanese: bool,
) -> egui::FontDefinitions {
    // ── Load and register IBM Plex Sans + IBM Plex Mono ──────────────────
    let plex_sans_regular = include_bytes!("../assets/fonts/IBMPlexSans-Regular.ttf");
    let plex_sans_medium = include_bytes!("../assets/fonts/IBMPlexSans-Medium.ttf");
    let plex_mono_regular = include_bytes!("../assets/fonts/IBMPlexMono-Regular.ttf");

    let mut fonts = egui::FontDefinitions::default();

    // egui 0.30 moved `FontDefinitions::font_data` to `Arc<FontData>`, so one
    // face registered under several names is shared rather than copied. The
    // bytes themselves are unchanged — `from_static` still borrows the
    // `include_bytes!` slice and allocates nothing.
    fonts.font_data.insert(
        "IBMPlexSans".to_owned(),
        std::sync::Arc::new(egui::FontData::from_static(plex_sans_regular)),
    );
    fonts.font_data.insert(
        "IBMPlexSans-Medium".to_owned(),
        std::sync::Arc::new(egui::FontData::from_static(plex_sans_medium)),
    );
    fonts.font_data.insert(
        "IBMPlexMono".to_owned(),
        std::sync::Arc::new(egui::FontData::from_static(plex_mono_regular)),
    );

    // Proportional: Regular як базовий, Medium як другий (egui не підтримує
    // автоматичний bold, тому Medium — fallback для .strong())
    fonts
        .families
        .entry(egui::FontFamily::Proportional)
        .or_default()
        .insert(0, "IBMPlexSans-Medium".to_owned());
    fonts
        .families
        .entry(egui::FontFamily::Proportional)
        .or_default()
        .insert(0, "IBMPlexSans".to_owned());

    // A named family for the medium weight, so a widget can ask for the
    // heavier cut explicitly. egui has no synthetic bold: `RichText::strong`
    // only changes colour, so the hovered top-bar triggers and the hovered
    // buttons in the note list's header row — which have to grow heavier, not
    // just darker — resolve their font through this.
    //
    // The family carries the proportional family's own fallbacks after the two
    // Plex faces. Without them it was Plex and nothing else, and Plex has no
    // emoji: the header row's glyph buttons (🔍 ⇅ 🗑) would have gone blank the
    // moment the pointer touched them, because their hovered label is laid out
    // in this family.
    let proportional_fallbacks: Vec<String> = fonts
        .families
        .get(&egui::FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let mut medium_family = vec!["IBMPlexSans-Medium".to_owned(), "IBMPlexSans".to_owned()];
    medium_family.extend(
        proportional_fallbacks
            .into_iter()
            .filter(|name| name != "IBMPlexSans-Medium" && name != "IBMPlexSans"),
    );
    fonts.families.insert(
        egui::FontFamily::Name(crate::ui::theme::FONT_MEDIUM.into()),
        medium_family,
    );

    // Monospace: Plex Mono для редактора нотаток
    fonts
        .families
        .entry(egui::FontFamily::Monospace)
        .or_default()
        .insert(0, "IBMPlexMono".to_owned());

    // The Japanese face (pre-release prompt 1, Part 3): a subset of IBM Plex
    // Sans JP, renamed because the OFL reserves the name "Plex" for unmodified
    // fonts. It carries only the codepoints the Japanese catalogue uses that no
    // bundled face and no other catalogue does — all of them at U+3000 or above
    // — and it comes after every bundled face, so it is reached only for a
    // codepoint nothing before it can draw: no other text changes shape because
    // it is installed (`the_japanese_face_draws_nothing_another_language_uses`).
    // Regular in the proportional and monospace families, Medium in the medium
    // family, so a hovered Japanese label grows heavier like a Latin one — for
    // the Japanese interface. Any other has the regular face in the
    // proportional family only, for the name 日本語 in the language pickers
    // (`build_font_definitions`).
    fonts.font_data.insert(
        JAPANESE_FONT.to_owned(),
        std::sync::Arc::new(egui::FontData::from_static(JAPANESE_FACE)),
    );
    fonts.font_data.insert(
        JAPANESE_FONT_MEDIUM.to_owned(),
        std::sync::Arc::new(egui::FontData::from_static(include_bytes!(
            "../assets/fonts/AgamemLockSansJP-Medium.ttf"
        ))),
    );
    for (family, faces) in &mut fonts.families {
        if !japanese && *family != egui::FontFamily::Proportional {
            continue;
        }
        let medium = *family == egui::FontFamily::Name(crate::ui::theme::FONT_MEDIUM.into());
        faces.push(
            if medium {
                JAPANESE_FONT_MEDIUM
            } else {
                JAPANESE_FONT
            }
            .to_owned(),
        );
    }

    if let Some(bytes) = fallback {
        append_to_every_family(
            &mut fonts,
            SYSTEM_FALLBACK_FONT,
            egui::FontData::from_owned(bytes),
        );
    }

    fonts
}

impl App {
    #[allow(clippy::too_many_lines)]
    pub fn new(cc: &eframe::CreationContext<'_>, pending_file: Option<std::path::PathBuf>) -> Self {
        // `BUG-34`: the native window exists by now, and everything that has to
        // ask Windows about this window asks for it by this handle.
        crate::security::app_window::remember(cc);
        let app = Self::verifying(&cc.egui_ctx, pending_file);
        // Development builds only: see `ui::frame_trace`. Installed after the
        // context is configured, so the pass limit it reports is the real one.
        #[cfg(feature = "frame-trace")]
        {
            let adapter = cc.wgpu_render_state.as_ref().map(|r| {
                let info = r.adapter.get_info();
                format!(
                    "{} ({:?}, {:?}, driver {} {})",
                    info.name, info.backend, info.device_type, info.driver, info.driver_info
                )
            });
            crate::ui::frame_trace::FrameTrace::install(
                &cc.egui_ctx,
                adapter.as_deref(),
                &format!("{:?}", crate::wgpu_options().surface),
            );
        }
        app
    }

    /// The application as it stands **before** the cryptographic self-test has
    /// run: everything [`App::with_context`] builds except the two steps that
    /// open the vault file, which wait for [`App::finish_startup`].
    ///
    /// This is the constructor the application itself uses (`R-06` option A).
    /// It touches no vault, so the window it populates can be shown and painted
    /// while the self-test is still to come — see [`Startup`].
    ///
    /// `eframe::CreationContext` cannot be built outside eframe, and nothing
    /// here needs the rest of it, so the body lives on this signature: a
    /// headless test can call it to render a whole screen and measure it.
    #[allow(clippy::too_many_lines)]
    pub(crate) fn verifying(
        egui_ctx: &egui::Context,
        pending_file: Option<std::path::PathBuf>,
    ) -> Self {
        install_fonts(egui_ctx);
        // Room for a pass that settles one more consequence of the pass before
        // it — see `ui::frame::MAX_PASSES`.
        egui_ctx.options_mut(|o| {
            o.max_passes = std::num::NonZeroUsize::new(crate::ui::frame::MAX_PASSES)
                .unwrap_or(std::num::NonZeroUsize::MIN);
        });

        // Global style: 15px font, white background, minimal rounding — and the
        // palette, set here **once** rather than on every frame.
        //
        // egui keeps a dark and a light `Style` side by side and picks between
        // them from the OS theme, so `Context::style`/`set_style` — which
        // addressed the one active style — are gone. `all_styles_mut` writes
        // into *both*, which is what keeps the type scale and the palette the
        // same whatever the desktop is set to.
        //
        // This used to be two jobs: the text styles here, and the palette
        // rebuilt and reapplied from `App::ui` on every frame. Reapplying it was
        // never what kept the window painted — nothing in egui treats a written
        // `Style` as a reason to repaint; `Options` is behind a plain lock and
        // the only writers of repaint state are `request_repaint`,
        // `request_repaint_after` and `begin_pass_repaint_logic`. What it did
        // cost was real: `set_visuals` goes through `Arc::make_mut` on the
        // theme's `Arc<Style>`, and every live `Ui` holds a clone of that `Arc`,
        // so the refcount is never 1 during a pass and every frame deep-cloned
        // a whole `Style` — twice, once more for the selection colour below.
        //
        // Setting both themes up front is also strictly safer than following
        // the active one each frame: `Ui::new` falls back to
        // `Context::global_style()`, so the palette is already in place for the
        // first root `Ui` ever built, and a desktop that flips between light and
        // dark mid-session lands on a style this application has already
        // written rather than on egui's default for the theme it flipped to.
        egui_ctx.all_styles_mut(|style| {
            use egui::{FontId, TextStyle};

            style.visuals = crate::ui::theme::build_visuals();
            // Nothing animates: a window, a popup or a scroll bar is drawn final
            // on its first frame rather than faded in over the next several.
            // See `ui::frame`.
            style.animation_time = crate::ui::theme::ANIMATION_TIME;
            // Belt and braces: `build_visuals` already sets this, but the
            // selection highlight is the one colour a widget could plausibly
            // override, and text the user cannot see they have selected is a
            // real usability bug.
            style.visuals.selection.bg_fill = crate::ui::theme::SELECTION_BG;

            style.text_styles = [
                (
                    TextStyle::Small,
                    FontId::new(12.0, egui::FontFamily::Proportional),
                ),
                (
                    TextStyle::Body,
                    FontId::new(15.0, egui::FontFamily::Proportional),
                ),
                (
                    TextStyle::Monospace,
                    FontId::new(15.0, egui::FontFamily::Monospace),
                ),
                (
                    TextStyle::Button,
                    FontId::new(15.0, egui::FontFamily::Proportional),
                ),
                (
                    TextStyle::Heading,
                    FontId::new(20.0, egui::FontFamily::Proportional),
                ),
            ]
            .into();
        });

        // Creates the vault *directory* if it is missing. It opens no file, so
        // it is not one of the two steps `Startup` holds back: the invariant is
        // about vault content, and an empty folder carries none. It stays here
        // because `vault_dir()` has to resolve before anything can report where
        // the vault would be.
        crate::platform::init();

        let initial_screen = AppScreen::Lock;

        Self {
            screen: initial_screen,
            startup: Startup::Verifying,
            password_input: String::new(),
            failed_attempts: 0,
            delay_until: None,
            lock_error: String::new(),
            lock_notice: String::new(),
            held_unlock: None,
            pending: None,
            file_window: None,
            waiting_input: crate::ui::input_order::WaitingInput::default(),
            caret_used_at: 0.0,
            vault: None,
            session_key: None,
            vault_uuid: None,
            vault_name: None,
            needs_name_migration: false,
            selected_note_id: None,
            edit_mode: false,
            edit_session_generation: 0,
            edit_buffer: String::new(),
            edit_history: crate::ui::note_editor::EditHistory::default(),
            edit_hint_until: None,
            close_hint_until: None,
            note_sort_newest_first: true,
            edit_title_buffer: String::new(),
            edit_title_error: String::new(),
            edit_section: None,
            context_menu_selection: zeroize::Zeroizing::new(String::new()),
            search_visible: false,
            search_query: String::new(),
            search_content: false,
            search_section: None,
            search_index: crate::ui::note_list::ContentIndex::default(),
            active_dialog: ActiveDialog::None,
            dialog_step: 0,
            last_pass_state: None,
            dialog_page: 0,
            incoming_note_waiting: false,
            new_note_title: String::new(),
            dialog_error: String::new(),
            section_names_buf: Default::default(),
            wipe_confirm_input: String::new(),
            settings_autolock: 15,
            identity_dialog_tab: 0,
            identity_initial_tab: None,
            add_contact_name: String::new(),
            add_contact_name_rejected: false,
            add_contact_key: String::new(),
            add_contact_key_error: String::new(),
            add_contact_verified: false,
            help_page: HelpPage::default(),
            vault_folder: None,
            leftover_files: None,
            delete_leftovers_confirmed: false,
            opened_from_settings: false,
            secure_send_contact_idx: 0,
            secure_import_note: None,
            secure_import_sender_name: None,
            secure_import_sender_fp: String::new(),
            secure_import_is_verified: false,
            secure_import_timestamp: 0,
            secure_import_message_id: None,
            restore_backup_path: String::new(),
            restore_vault_name: String::new(),
            restore_file_date: String::new(),
            restore_bytes: Vec::new(),
            restore_backup_uuid: [0u8; 16],
            restore_tpm_supplement: None,
            restore_failed_attempts: 0,
            restore_delay_until: None,
            restore_password_buf: String::new(),
            restore_password_error: String::new(),
            backup_recovery_code: None,
            backup_staged: None,
            backup_code_saved: false,
            restore_recovery_code_buf: String::new(),
            restore_needs_recovery_code: false,
            restore_payload: None,
            restore_new_pw_buf: String::new(),
            restore_new_pw_confirm: String::new(),
            restore_new_pw_confirmed: false,
            restore_new_pw_error: String::new(),
            backup_pw_buf: String::new(),
            backup_pw_confirm: String::new(),
            backup_pw_error: String::new(),
            restore_safety_path: None,
            change_pwd_current: String::new(),
            change_pwd_new: String::new(),
            change_pwd_confirm: String::new(),
            change_pwd_error: None,
            tpm_enabled: false,
            tpm_key_name: None,
            tpm_dialog_password: String::new(),
            tpm_dialog_error: String::new(),
            capture_dialog_password: String::new(),
            capture_dialog_error: String::new(),
            lock_create_mode: false,
            create_password_confirm: String::new(),
            create_password_error: String::new(),
            create_vault_confirmed: false,
            show_replace_vault_confirm: false,
            replace_vault_input: String::new(),
            replace_vault_error: String::new(),
            vault_name_input: String::new(),
            vault_name_error: String::new(),
            status_message: String::new(),
            status_message_at: None,
            status_message_secs: DEFAULT_STATUS_SECS,
            autolock: AutoLockTimer::new(),
            clipboard_clear: None,
            vault_presence_checked_at: None,
            quit_question: None,
            quit_confirmed: false,
            unsaved_on_disk: false,
            lock_saves_edits: false,
            forget_text_edit_state: false,
            wipe_final_shown_at: None,
            lock_awaited_job: None,
            // Nothing is open yet, so nothing is wanted: the first sync asks for
            // no affinity, and retries until the native window exists.
            capture_affinity: CaptureAffinity::Unknown,
            capture_release_at: None,
            capture_watch: crate::security::screenshot::ExclusionWatch::default(),
            logo: crate::ui::lock_screen::LogoState::Undecoded,
            vault_file_lock: None,
            pending_file,
        }
    }

    /// [`App::verifying`] plus the startup work that opens the vault file, in
    /// the order the application reaches them — the state a headless test
    /// starts from.
    ///
    /// Test-only since `R-06`: the application itself constructs with
    /// [`App::verifying`] and reaches [`App::finish_startup`] from the first
    /// `logic` pass after a frame has been painted, so that the window is up
    /// before the self-test is paid for. A test has no frames to wait for and
    /// no reason to render the verifying state unless that is what it is
    /// measuring, so it gets both halves at once — and because it gets them by
    /// calling the two production functions rather than a third one of its own,
    /// every test in this suite still exercises exactly what the application
    /// runs.
    #[cfg(test)]
    pub(crate) fn with_context(
        egui_ctx: &egui::Context,
        pending_file: Option<std::path::PathBuf>,
    ) -> Self {
        let mut app = Self::verifying(egui_ctx, pending_file);
        app.finish_startup();
        app
    }

    /// The two startup steps that open the vault file, run once the
    /// cryptographic self-test has passed.
    ///
    /// # The invariant, and why it is here rather than asserted
    ///
    /// `R-06`'s acceptance criterion is that **no vault is read and no vault is
    /// written before the self-test passes**. The finding's own option text said
    /// that holds structurally, "because nothing touches the vault until a
    /// password is entered". **That is wrong**, and it is wrong about this
    /// function: both steps below ran from the constructor, before
    /// `eframe::run_native` had painted anything, and one of them *renames
    /// files*. Moving the self-test behind the first frame without moving these
    /// would have broken the invariant in the same change that claimed to keep
    /// it.
    ///
    /// Every path that reaches vault content, enumerated rather than assumed:
    ///
    /// | Path | When | Before the self-test? |
    /// |---|---|---|
    /// | [`App::recover_interrupted_save`] | startup | **was yes** — moved here |
    /// | `storage::read_vault_bytes_at` for the counter trailer | startup | **was yes** — moved here |
    /// | `platform::init` | startup | no — it creates the *directory*, opens no file |
    /// | `lock_screen::poll_for_a_missing_vault` | every frame on the unlock screen | no — gated on [`Startup::Ready`]; it asks whether the path exists, and runs the recovery above when it does not |
    /// | `lock_screen::attempt_unlock` → `jobs::Job::Unlock` | a password was typed | no |
    /// | `main_window::render_restore_dialogs` → `Job::OpenBackup` | Restore was pressed | no |
    /// | `lock_screen`'s create-vault flow → `Job::CreateVault` | a password was typed | no |
    /// | every save, backup, password change and TPM toggle | a vault is open | no |
    /// | `main_window`'s Vault Info and leftover-file survey | a vault is open | no |
    ///
    /// The first two are the whole of what had to move. Everything under them
    /// needs either a password or an open vault, and neither exists on the
    /// frames this gate covers — the password field is disabled and the vault is
    /// `None` — so for those the invariant genuinely is structural. For the
    /// first two it is this function's position that holds it.
    ///
    /// # Ordering inside it
    ///
    /// Unchanged from the constructor, and it is load-bearing for the same three
    /// reasons it always was:
    ///
    /// * **The counter trailer** has to be read from the file that will actually
    ///   be unlocked. A damaged file has no readable trailer at all — the
    ///   trailer's offset is derived from the header — so seeding first would
    ///   read zero from the damaged file and then swap a different file in
    ///   underneath it. Same number, arrived at by accident.
    /// * **The Windows file lock** excludes sharing and would make recovery's
    ///   rename fail. It is not held here: `vault_file_lock` starts `None` and
    ///   is only acquired in `post_real_unlock`, after a successful unlock.
    /// * **The lock screen's presence poll** moves to the create-vault screen
    ///   when `vault.agamemlock` is absent. It does not run before
    ///   [`Startup::Ready`], so it cannot see a gap this opened and offer to
    ///   create a vault over a recovery in progress. Before `R-06` that rested
    ///   on the poll running "a frame or more after" the constructor; now it
    ///   rests on the gate, which is the stronger of the two.
    ///
    /// Nothing here derives a key, reads a password, or decrypts anything.
    pub(crate) fn finish_startup(&mut self) {
        // Put the vault back before anything else looks at it.
        self.recover_interrupted_save();

        // Seed the in-memory failure counter *and* the outstanding delay from
        // the counter trailer inside the vault file, so neither the schedule nor
        // the wait it imposes is cleared by relaunching the application.
        // The UUID comes straight out of the one header format; there is no
        // longer a family of parsers to pick the right one from, and so no way
        // for a TPM-protected vault to yield no UUID here and have
        // its persisted lockout silently dropped on relaunch.
        let attempt_state = crate::vault::storage::vault_dir()
            .ok()
            .map(|dir| dir.join(crate::vault::storage::VAULT_FILE))
            .and_then(|path| {
                let bytes = crate::vault::storage::read_vault_bytes_at(&path).ok()?;
                let header = crate::vault::format::parse_header(&bytes).ok()?;
                drop(bytes);
                // A TPM-bound vault's trailer is authenticated with the sealed
                // supplement; unsealing needs no password, only this machine and
                // this Windows account. When the hardware refuses, the tag will
                // not verify and the state falls back to the default — the same
                // graceful degradation a corrupt trailer gets.
                //
                // SECURITY: `Zeroizing`, so the supplement is wiped when this
                // closure returns, on every path.
                let supplement = crate::vault::storage::counter_trailer_supplement(&header);
                crate::security::attempts::read_state(
                    &path,
                    &crate::security::attempts::TrailerKey {
                        vault_uuid: &header.vault_uuid,
                        tpm_supplement: supplement.as_deref(),
                    },
                )
                .ok()
            })
            .unwrap_or_default();
        self.failed_attempts = attempt_state.count;
        self.delay_until = {
            let remaining = attempt_state.remaining_delay(chrono::Utc::now().timestamp());
            if remaining.is_zero() {
                None
            } else {
                Some(Instant::now() + remaining)
            }
        };

        self.startup = Startup::Ready;
    }

    /// Puts an interrupted save in place where that needs no password to decide
    /// — no live vault, or one whose header cannot be read — and says so on the
    /// lock screen. `true` when it did; see `vault::recovery`.
    ///
    /// Run at startup, and by the lock screen whenever it finds no vault it can
    /// read (`BUG-28`). A save can stop between its two steps without the
    /// application ending: the rename is refused by a program holding the file,
    /// and so is the recovery the save itself then tries. Once locked, the only
    /// other recovery was the next startup's, and until then the lock screen
    /// called the vault damaged and sent the user to a backup, or offered to
    /// create a new one, with the complete vault lying beside it.
    pub(crate) fn recover_interrupted_save(&mut self) -> bool {
        let Some(recovered) = crate::vault::recovery::recover_interrupted_save() else {
            return false;
        };
        self.lock_notice =
            crate::i18n::core_message(&crate::vault::recovery::recovery_notice(&recovered));
        true
    }

    /// Records that a frame carrying the verifying notice has been laid out, so
    /// the next `logic` pass may run the self-test (`R-06`).
    ///
    /// Called from [`eframe::App::ui`] **after** the screen, because the frame
    /// it reports on is the one that was just laid out. It is not in `logic`,
    /// where the self-test runs, because `logic` runs *before* `ui` in the same
    /// pass: a gate armed there would open on a frame nobody had drawn yet,
    /// which is the behaviour being fixed moved one function along.
    ///
    /// The repaint request is what makes that next pass arrive. egui repaints
    /// when something asks it to, and a disabled lock screen asks for nothing:
    /// the countdown is not running, the vault-presence poll is held back until
    /// [`Startup::Ready`], and there is no input to react to. Without this the
    /// application would sit on the verifying notice until the user moved the
    /// mouse over it.
    ///
    /// It is a one-way step and the `==` is what makes it one: a `Ready`
    /// application must not be taken back to [`Startup::Painted`], because that
    /// would be a full Argon2id derivation on every frame for the rest of the
    /// session.
    fn arm_self_test_after_paint(&mut self, ctx: &egui::Context) {
        if self.startup == Startup::Verifying {
            self.startup = Startup::Painted;
            ctx.request_repaint();
        }
    }

    /// Runs the cryptographic self-test once a frame has been painted, and then
    /// the startup work that needed it (`R-06`).
    ///
    /// Called from [`eframe::App::logic`]. It is in `logic` rather than in
    /// `main` so that the window exists and says what it is doing while the
    /// derivation runs.
    ///
    /// **This blocks the UI thread for as long as the derivation takes**, and
    /// nothing here pretends otherwise: the window neither repaints nor answers
    /// input while it does, so what the user sees is the verifying notice,
    /// held still. What changed is that there is a window carrying a sentence
    /// rather than no window at all. Moving the derivation onto the `jobs`
    /// worker would keep the window live, and was not done: it would be a tenth
    /// `jobs::Kind` — with the arm `Kind::writes` demands — for a derivation
    /// that must complete before the user can do anything anyway.
    ///
    /// [`App::startup`] says why there are three states; [`App::finish_startup`]
    /// says what may not run before this returns, and enumerates every path to
    /// the vault.
    fn run_self_test_if_armed(&mut self) {
        if self.startup != Startup::Painted {
            return;
        }
        crate::the_window_has_opened();
        // Exits the process on failure, after naming every primitive that
        // failed on stderr. No vault has been opened at this point — see
        // `App::finish_startup`.
        crate::verify_crypto_or_exit();
        self.finish_startup();
    }

    /// Which operation is running in the background, if any.
    ///
    /// Every dialog that can start a job asks this, disables itself when the
    /// answer is its own kind, and shows [`crate::jobs::Kind::busy_label`] on
    /// the button the user pressed.
    #[must_use]
    pub fn busy(&self) -> Option<crate::jobs::Kind> {
        self.pending.as_ref().map(|p| p.kind)
    }

    /// Whether `kind` is the operation currently running.
    #[must_use]
    pub fn busy_with(&self, kind: crate::jobs::Kind) -> bool {
        self.busy() == Some(kind)
    }

    /// Collects a finished job and applies it, on the UI thread.
    ///
    /// Called once per frame before anything is drawn, so a screen never
    /// renders a state the outcome is about to replace.
    ///
    /// **The wake is the mechanism, and this interval is only a backstop.**
    /// `jobs::spawn` gives the worker a clone of the context and the worker
    /// calls `request_repaint` on it once, immediately after sending its
    /// result — so the outcome is applied on the very next frame, which egui
    /// schedules the moment that call lands. Nothing here has to poll for it.
    ///
    /// The backstop used to run at 100 ms, ten frames a second for the whole
    /// length of an operation, repainting a window whose only moving part is a
    /// button label that does not move. It is a second now: on the one path
    /// where it could ever matter — a wake that never arrived — a second is the
    /// difference between noticing immediately and noticing immediately enough,
    /// and on every other path it costs one frame that the wake has already
    /// made unnecessary.
    pub(crate) fn poll_pending_job(&mut self, ctx: &egui::Context) {
        use crate::jobs::Collected;

        let Some(pending) = self.pending.as_ref() else {
            // No job — so a deferred lock, if there is one, has nothing left to
            // wait for.
            self.complete_deferred_lock();
            return;
        };
        // Which job this is, read before its outcome is applied: what a deferred
        // lock reports on is the job it waited for, and that has to be decided
        // here rather than guessed at afterwards. See [`AwaitedJob`].
        let kind = pending.kind;
        match pending.collect() {
            Collected::Waiting => {
                ctx.request_repaint_after(JOB_POLL_BACKSTOP);
            }
            Collected::Done(outcome) => {
                // Read off the outcome itself, before anything is applied: the
                // `Result` it carries is the only thing that says whether the
                // operation completed.
                let end = if outcome.failed() {
                    JobEnd::Failed
                } else {
                    JobEnd::Succeeded
                };
                // What the status bar said before the handler ran, so the notice
                // or failure the handler sets can be told apart from one left
                // over from something else. One allocation per collected job.
                let status_before = self.status_message.clone();
                // Taken before applying, so a handler that starts another job
                // replaces this one rather than being overwritten by its
                // removal.
                let pending = self.pending.take().expect("checked above");
                self.apply_job_outcome(*outcome, pending.charged);
                self.record_awaited_job(kind, end, &status_before);
            }
            Collected::Lost => {
                // Only reachable if `jobs::run` panicked, which would already
                // have printed the panic. Clearing the slot is what lets the
                // user try again instead of facing a permanently disabled
                // button.
                self.pending = None;
                self.set_status_for(crate::i18n::t().job_lost, SECURITY_NOTICE_SECS);
                self.record_awaited_job(kind, JobEnd::Lost, crate::i18n::t().job_lost);
            }
        }
        // Every way out of the match above that leaves no job — an outcome
        // applied, or a worker that went away without one — reaches the
        // deferred lock's teardown. A lock the user asked for must not depend
        // on the operation it waited for having succeeded.
        if self.pending.is_none() {
            self.complete_deferred_lock();
        }
    }

    /// The Lock the user asks for — the status bar's **padlock**, Ctrl+L, and
    /// "Lock anyway" after a failed save.
    ///
    /// The padlock is where the top bar's **Security → Lock** row went; the row
    /// is gone, the function it ran is this one, and `Ctrl+L` never moved.
    ///
    /// With no background job out, this is [`App::lock`], now.
    ///
    /// With one out, the vault is **not** torn down yet, and it used to be.
    /// `lock` dropped the job and let the worker finish unobserved — and a worker
    /// finishing a password change (or a restore) writes the vault under the new
    /// password *after* the lock screen may already have read the old bytes. An
    /// unlock with the old password then succeeded, and the first save of that
    /// session re-encrypted the vault under the old password: a password the
    /// user had changed, often because it had leaked, silently put back (F-01 in
    /// `STRESS_REPORT_01.md`, removed in #222). The fix is that a user-initiated
    /// lock waits for
    /// the job, as the auto-lock always has — see
    /// [`App::lock_if_countdown_elapsed`].
    ///
    /// But not in the way the auto-lock waits. Someone who presses Lock wants
    /// the vault off the screen *now*, so the two halves happen at different
    /// times:
    ///
    /// * **Immediately**, the screen becomes [`AppScreen::Locking`]: a plain
    ///   statement that the vault is locking and waiting on an operation. No
    ///   note, title or list is drawn from the next frame on, and no shortcut,
    ///   menu, dialog or save can be reached — the main window, which is where
    ///   all of those live, is not run at all. The window can still be closed.
    /// * **When the job lands**, its outcome is applied exactly as it would
    ///   have been, then the unsaved edits are saved if `save_edits` asks, then
    ///   [`App::lock`] runs unchanged. What the outcome or the save reported is
    ///   carried onto the lock screen, so nothing is left half-reported. A job
    ///   that fails, or a worker that dies without answering, reaches the same
    ///   teardown: see [`App::poll_pending_job`].
    pub(crate) fn request_lock(&mut self, save_edits: bool) {
        if self.pending.is_none() {
            self.lock();
            return;
        }
        // Which job is being waited for, recorded now, while the slot still
        // holds it. This is what the lock screen's report is made from — see
        // [`AwaitedJob`] for why the kind is enough to identify it, and
        // [`App::complete_deferred_lock`] for what is done with it.
        self.lock_awaited_job = Some(AwaitedJob {
            kind: self.pending.as_ref().expect("checked above").kind,
            report: None,
        });
        self.lock_saves_edits = save_edits;
        self.screen = AppScreen::Locking;
    }

    /// Records what the job a deferred lock is waiting for reported, as its
    /// outcome is applied.
    ///
    /// Does nothing unless a lock is waiting for a job **of this kind** whose
    /// report has not been recorded yet, so an outcome that is not the awaited
    /// job's cannot become its report.
    ///
    /// `status_before` is the status message as it stood before the outcome was
    /// applied: a status the outcome did not itself set belongs to something
    /// that happened earlier and is not this job's report.
    fn record_awaited_job(&mut self, kind: crate::jobs::Kind, end: JobEnd, status_before: &str) {
        if !self
            .lock_awaited_job
            .as_ref()
            .is_some_and(|awaited| awaited.kind == kind && awaited.report.is_none())
        {
            return;
        }
        let said = (self.status_message != status_before).then(|| self.status_message.clone());
        let report = match end {
            // Whatever notice the operation would have shown in the main window
            // had the lock not been requested — the G-01 rule that an abandoned
            // outcome is still applied, carried through to what is said about
            // it. Empty when it showed none.
            JobEnd::Succeeded => Ok(said.unwrap_or_default()),
            JobEnd::Failed => Err(self.job_failure_message(kind, said)),
            // The worker died without an outcome, so there is nothing of the
            // job's own to report; this is what happened to it.
            JobEnd::Lost => Err(crate::i18n::t().job_lost.to_owned()),
        };
        if let Some(awaited) = self.lock_awaited_job.as_mut() {
            awaited.report = Some(report);
        }
    }

    /// How the screen that owns `kind` reported the failure it has just applied.
    ///
    /// Called only for an outcome that carried `Err`, and only immediately after
    /// its handler ran — so the field read below holds *this* job's failure,
    /// written by its own handler moments ago, in the words the user would have
    /// been shown had the vault not been locking.
    ///
    /// The match is one arm per [`crate::jobs::Kind`] rather than a search for a
    /// non-empty field: which field carries an operation's failure is a property
    /// of the operation, and reading them in order is what made an abandoned
    /// dialog's error the report of an unrelated job (G-02). `Unlock` and
    /// `CreateVault` cannot be out while a lock is deferred — both run on the
    /// lock screen, with no vault open and no Lock to press — but they are
    /// mapped rather than left to a catch-all, so a new kind has to be placed
    /// deliberately.
    ///
    /// `said` is the status message the handler set, if it set one: the two
    /// import failures that close their dialog report through the status bar
    /// instead of an error field, and one of them clears the field as well.
    fn job_failure_message(&self, kind: crate::jobs::Kind, said: Option<String>) -> String {
        use crate::jobs::Kind;

        let own = match kind {
            Kind::Unlock => self.lock_error.as_str(),
            Kind::CreateVault => self.create_password_error.as_str(),
            Kind::OpenBackup => self.restore_password_error.as_str(),
            Kind::RestoreVault => self.restore_new_pw_error.as_str(),
            Kind::Backup => self.backup_pw_error.as_str(),
            Kind::ChangePassword => self.change_pwd_error.as_deref().unwrap_or_default(),
            Kind::EnableTpm | Kind::DisableTpm => self.tpm_dialog_error.as_str(),
            Kind::EnableCapture | Kind::DisableCapture => self.capture_dialog_error.as_str(),
        };
        // The change-password dialog's error ends with the sentence saying its
        // three fields were cleared and must be retyped. That is true of the
        // dialog; the lock screen has no such fields, so the sentence goes.
        let own = own
            .trim_end_matches(crate::i18n::t().cleared_on_failure)
            .trim_end();
        if !own.is_empty() {
            return own.to_owned();
        }
        // No field and no status of its own: the import path that takes a delay
        // deliberately says nothing beyond the countdown on a button this screen
        // is not showing. The operation still failed, and the caller still says
        // so — with no reason attached rather than a borrowed one.
        said.unwrap_or_default()
    }

    /// Finishes a lock [`App::request_lock`] deferred, once no job is out.
    ///
    /// Does nothing unless a deferred lock is waiting. An outcome handler that
    /// already locked — a completed restore does, to show its own next step on
    /// the lock screen — has done the teardown itself, and its report stands.
    ///
    /// **What the lock screen is told, and on the strength of what.** Exactly
    /// one thing: what the job this lock waited for reported, recorded from that
    /// job's own outcome as it was applied ([`App::record_awaited_job`]) and
    /// read here once. A job that succeeded is reported as succeeded, carrying
    /// whatever notice it would have shown in the main window; a job that failed
    /// is reported as failed, in its own handler's words; a worker that died
    /// without an outcome is reported as that. Nothing else in the session's
    /// state is consulted, and in particular no dialog error field is read: an
    /// error left in one by a dialog the user abandoned is not evidence about
    /// this job, and reading them in order is what reported a completed password
    /// change as a failure (G-02 in `STRESS_REPORT_02.md`, removed in #222).
    ///
    /// The one report that is not the job's own is the save this lock asked for:
    /// unsaved edits that could not be written are the user's work, and that
    /// replaces the job's report rather than being hidden behind it.
    fn complete_deferred_lock(&mut self) {
        if self.screen != AppScreen::Locking || self.pending.is_some() {
            return;
        }
        // Read once, and taken: the teardown below clears it too, but a report
        // must not be able to outlive the lock it was made for.
        let awaited = self.lock_awaited_job.take();
        let mut failure = Self::deferred_lock_failure(awaited.as_ref());
        if self.lock_saves_edits {
            if let Some(unsaved) = self.save_edits_before_locking() {
                failure = Some(unsaved);
            }
        }
        // The notice the job would have shown, and only when nothing failed: a
        // failure and a notice in the same breath would leave the user to guess
        // which of the two is about the operation they were watching.
        let notice = match awaited.as_ref().and_then(|awaited| awaited.report.as_ref()) {
            Some(Ok(notice)) if failure.is_none() && !notice.is_empty() => Some(notice.clone()),
            _ => None,
        };
        self.lock();
        if let Some(failure) = failure {
            self.lock_error = failure;
        }
        if let Some(notice) = notice {
            self.lock_notice = notice;
        }
    }

    /// Saves what the editor holds before the vault is sealed, and returns the
    /// sentence the lock screen is given when it could not be written.
    ///
    /// `None` when there was nothing to save, or when the save landed. Both
    /// locks that save first go through this — the one a job deferred
    /// ([`App::complete_deferred_lock`]) and the one the countdown fires
    /// ([`App::lock_if_countdown_elapsed`]) — so there is one sentence for the
    /// same event rather than two that can drift, and so neither can be the
    /// one that forgets to say it.
    ///
    /// **It must be called before [`App::lock`], and its answer carried across
    /// it.** The teardown wipes the status message and clears
    /// [`App::unsaved_on_disk`], so the only record of a save that did not land
    /// is the string returned here; the caller puts it in
    /// [`App::lock_error`] afterwards, which `lock` does not touch.
    ///
    /// `R-01`: this is the arm the auto-lock was missing. The countdown saved
    /// best-effort and threw the result away, so a save that failed under a
    /// full disk took the user's work down with the lock and said nothing — and
    /// the predicate that was supposed to notice had already been made to agree
    /// with it.
    fn save_edits_before_locking(&mut self) -> Option<String> {
        match self.save_edits_unattended() {
            Ok(said) => said,
            Err(why) => Some(crate::i18n::fill(
                crate::i18n::t().lock_unsaved_not_saved,
                &[("reason", &why)],
            )),
        }
    }

    /// Writes what the editor holds with nobody there to answer a question.
    ///
    /// * `Ok(None)` — everything is on disk, or there was nothing to write.
    /// * `Ok(Some(sentence))` — the text is on disk and the new title is not.
    /// * `Err(reason)` — nothing was written; the editor still holds it all.
    ///
    /// **A title the vault refuses does not take the text with it** (`BUG-35`).
    /// [Save] stops on an empty title, or on one another note already has, and
    /// that is right with the user looking at it: they correct it and save
    /// again. A save made by a countdown, by `Win+L` or by the end of the
    /// session has nobody to correct it, and it used to stop all the same — so
    /// an hour of text was thrown away because the title box happened to be
    /// empty at that moment. Here the note keeps the title it had, the text and
    /// the tag are written under it, and the sentence says what became of the
    /// title.
    fn save_edits_unattended(&mut self) -> Result<Option<String>, String> {
        use zeroize::Zeroize;

        if !self.has_unsaved_changes() || crate::ui::main_window::apply_and_persist(self) {
            return Ok(None);
        }
        // Set by the attempt above, and only for a refused title: a rename that
        // went through clears it.
        let refused = std::mem::take(&mut self.edit_title_error);
        if self.edit_mode && !refused.is_empty() {
            let title = self.selected_note_title().to_owned();
            self.edit_title_buffer.zeroize();
            self.edit_title_buffer = title;
            if !self.has_unsaved_changes() || crate::ui::main_window::apply_and_persist(self) {
                return Ok(Some(crate::i18n::fill(
                    crate::i18n::t().lock_title_not_saved,
                    &[("reason", &refused)],
                )));
            }
        }
        Err(std::mem::take(&mut self.status_message))
    }

    /// What the job a deferred lock waited on reported as a failure: the message
    /// its own screen showed, or that its worker went away without an outcome.
    ///
    /// `None` when that job succeeded — and `None` when there is no report to
    /// read, which means no lock was deferred over a job at all. It is decided
    /// entirely by [`AwaitedJob::report`], recorded from the outcome's own
    /// `Result` when it was applied: the question "did the operation the user
    /// was told about complete?" has exactly one honest source, and a field some
    /// other dialog wrote is not it (G-02).
    ///
    /// A failure with nothing to say — the one import path that reports through
    /// a button countdown this screen does not show — is still reported as a
    /// failure, with no reason attached rather than a borrowed one.
    fn deferred_lock_failure(awaited: Option<&AwaitedJob>) -> Option<String> {
        let why = match awaited?.report.as_ref()? {
            Ok(_) => return None,
            Err(why) => why.as_str(),
        };
        Some(if why.is_empty() {
            crate::i18n::t().lock_job_incomplete.to_owned()
        } else {
            crate::i18n::fill(
                crate::i18n::t().lock_job_incomplete_why,
                &[("reason", &crate::i18n::core_message(why))],
            )
        })
    }

    /// Drives the outstanding background job to completion and applies it.
    ///
    /// Tests only. The production path polls once per frame and returns; a test
    /// has no frame loop, so it pumps the same poll until the slot is empty.
    /// The deadline is generous — one Argon2id derivation is under a second in
    /// the test profile, and a job can carry three — but finite, because a test
    /// that hangs for ever is a test that reports nothing.
    #[cfg(test)]
    pub(crate) fn settle_pending_job(&mut self, ctx: &egui::Context) {
        let deadline = Instant::now() + std::time::Duration::from_mins(3);
        while self.pending.is_some() {
            assert!(Instant::now() < deadline, "a background job never finished");
            self.poll_pending_job(ctx);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    /// Routes one finished job to the screen that started it.
    ///
    /// Exhaustive on purpose: a new [`crate::jobs::Outcome`] variant is a
    /// compile error here until somebody decides which screen owns it.
    fn apply_job_outcome(
        &mut self,
        outcome: crate::jobs::Outcome,
        charged: Option<crate::security::attempts::ChargedAttempt>,
    ) {
        use crate::jobs::Outcome;

        match outcome {
            Outcome::Unlock(result) => {
                crate::ui::lock_screen::finish_unlock(self, result, charged);
            }
            Outcome::CreateVault(result) => {
                crate::ui::lock_screen::finish_create_vault(self, result);
            }
            Outcome::OpenBackup(result) => {
                crate::ui::main_window::finish_open_backup(self, result);
            }
            Outcome::RestoreVault(result) => {
                crate::ui::main_window::finish_restore_vault(self, result);
            }
            Outcome::Backup(result) => crate::ui::main_window::finish_backup(self, result),
            Outcome::ChangePassword(result) => {
                crate::ui::main_window::finish_change_password(self, result);
            }
            Outcome::EnableTpm(result) => crate::ui::main_window::finish_enable_tpm(self, result),
            Outcome::DisableTpm(result) => crate::ui::main_window::finish_disable_tpm(self, result),
            Outcome::EnableCapture(result) => {
                crate::ui::main_window::finish_capture_toggle(self, result, true);
            }
            Outcome::DisableCapture(result) => {
                crate::ui::main_window::finish_capture_toggle(self, result, false);
            }
        }
    }

    /// The teardown: zeroize sensitive data and return to the lock screen, now.
    ///
    /// Neither lock the user or the timer asks for reaches this while a job is
    /// out any more. The Lock button goes through [`App::request_lock`] and the
    /// timer through [`App::lock_if_countdown_elapsed`], and both wait for the
    /// job. What still calls this directly is code that has no job to wait for —
    /// a restore's own completion — or that is about to end the process, the
    /// panic wipe.
    pub fn lock(&mut self) {
        // Manual and automatic locking used to be deliberately opposite: the
        // timer waited for a job, and a Lock the user pressed dropped it on the
        // reasoning that "the machine deciding to lock mid-operation and the
        // user deciding to are different things". That was reversed (F-01): a
        // user-initiated lock that abandons a rewrite leaves the worker writing
        // the vault under the new password after the lock screen may already
        // have read the old bytes, and a session unlocked from those bytes
        // re-encrypted the vault under the old password on its first save. So
        // both waits now happen before this is called, and a job dropped here —
        // only by the panic wipe, which exits — is dropped the way it always
        // was: the receiver goes, and the worker's result is wiped when its
        // `send` fails.
        self.pending = None;
        self.lock_saves_edits = false;
        // `SEC-01`: egui's copies of what the text boxes held go on the next
        // frame, the first one that has a context to reach them through.
        self.forget_text_edit_state = true;
        // Read by `complete_deferred_lock` before it calls this, so nothing is
        // lost here. Cleared for the same reason as the flag above: a report
        // about a job from a session that has ended must not be waiting for the
        // next lock to pick up.
        self.lock_awaited_job = None;
        // Release the vault file lock before zeroizing — dropping the handle
        // allows the OS to permit writes/deletes on the vault file again.
        let _ = self.vault_file_lock.take();
        self.pending_file = None;
        // `SEC-03`: a file window still open belongs to the session that ends
        // here. The operation it was for goes with it — `zeroize_secrets` drops
        // the request — and whatever is chosen in it by then reaches nobody.
        // Said, because the window itself is still on screen: somebody who
        // comes back and presses [Save] in it would believe they had a backup.
        if self.file_window.is_some() {
            crate::i18n::t()
                .lock_file_window_open
                .clone_into(&mut self.lock_error);
        }
        // SECURITY: a copy from the note editor could still be inside its
        // 30-second auto-clear window when the vault locks (manually or via
        // auto-lock). The countdown alone would leave decrypted note content
        // sitting on the clipboard, readable by any other process, for up to
        // 30 more seconds after the vault is supposed to be sealed. Locking
        // is exactly the moment that content stops being trusted, so clear
        // it immediately instead of waiting the timer out. Best-effort: a
        // clipboard access failure here must not block the lock itself.
        //
        // But it must not drop the timer either. A failed clear used to leave
        // the timer disarmed, and so the content on the clipboard with nothing
        // left to ever clear it. It stays armed, already due, and `logic` —
        // which runs on the lock screen too — retries on its next pass.
        //
        // `ARCH-03`: "clear" means "clear if it is still ours" — something the
        // user has copied in another application since is left alone.
        if let Some(pending) = self.clipboard_clear.take() {
            if pending.clear_now().is_err() {
                self.clipboard_clear = Some(pending.due_now());
            }
        }
        // Every password buffer, the decrypted payload, and the note-derived
        // text fields are wiped by one shared routine — see `zeroize_secrets`.
        // The search query and the new-note title are typed from the vault's own
        // contents, and the lock screen's password field survives a lock/unlock
        // cycle, so both are on that list rather than merely cleared here.
        self.zeroize_secrets();
        self.vault = None;
        self.vault_uuid = None;
        self.vault_name = None;
        self.needs_name_migration = false;
        self.selected_note_id = None;
        self.edit_mode = false;
        self.note_sort_newest_first = true;
        self.edit_hint_until = None;
        self.close_hint_until = None;
        self.edit_title_error.clear();
        self.edit_section = None;
        self.search_visible = false;
        self.search_content = false;
        self.search_section = None;
        self.active_dialog = ActiveDialog::None;
        self.dialog_step = 0;
        self.dialog_page = 0;
        self.incoming_note_waiting = false;
        self.dialog_error.clear();
        self.wipe_confirm_input.clear();
        self.settings_autolock = 15;
        self.identity_dialog_tab = 0;
        self.identity_initial_tab = None;
        // `add_contact_name` is wiped by `zeroize_secrets` above, not here: a
        // contact's name is vault content and `clear()` would leave it readable.
        self.add_contact_name_rejected = false;
        self.add_contact_key.clear();
        self.add_contact_key_error.clear();
        self.add_contact_verified = false;
        self.help_page = HelpPage::default();
        self.vault_folder = None;
        self.leftover_files = None;
        self.delete_leftovers_confirmed = false;
        self.opened_from_settings = false;
        self.secure_send_contact_idx = 0;
        self.secure_import_note = None;
        self.secure_import_sender_name = None;
        self.secure_import_sender_fp.clear();
        self.secure_import_is_verified = false;
        self.secure_import_timestamp = 0;
        self.secure_import_message_id = None;
        self.restore_backup_path.clear();
        self.restore_vault_name.clear();
        self.restore_file_date.clear();
        self.restore_bytes.clear();
        self.restore_backup_uuid = [0u8; 16];
        self.restore_tpm_supplement = None;
        self.restore_needs_recovery_code = false;
        // The *count* is not reset — it is on disk, keyed by the backup's UUID,
        // and re-read whenever the flow opens that backup again. Only this
        // session's mirror of it goes.
        self.restore_failed_attempts = 0;
        self.restore_delay_until = None;
        self.restore_password_error.clear();
        self.restore_payload = None;
        self.restore_new_pw_error.clear();
        self.backup_pw_error.clear();
        self.restore_safety_path = None;
        self.change_pwd_error = None;
        self.tpm_enabled = false;
        self.tpm_key_name = None;
        self.tpm_dialog_error.clear();
        self.capture_dialog_error.clear();
        self.create_password_error.clear();
        self.lock_create_mode = false;
        self.create_vault_confirmed = false;
        self.show_replace_vault_confirm = false;
        self.replace_vault_input.clear();
        self.replace_vault_error.clear();
        self.vault_name_input.clear();
        self.vault_name_error.clear();
        self.status_message.clear();
        self.status_message_at = None;
        self.status_message_secs = DEFAULT_STATUS_SECS;
        self.quit_question = None;
        self.quit_confirmed = false;
        // `R-01`: the flag says "this session holds work the disk does not".
        // Everything that could have been that work has just been zeroized, so
        // the statement stops being true here — and it must, or the lock screen
        // would inherit a predicate that is permanently positive and refuse to
        // close the window over edits that no longer exist. The callers that
        // care report the loss *before* this runs: see
        // `complete_deferred_lock` and `lock_if_countdown_elapsed`.
        self.unsaved_on_disk = false;
        self.screen = AppScreen::Lock;
        self.autolock = AutoLockTimer::new();
    }

    /// Wipes every field that can hold a password or decrypted note content.
    ///
    /// Shared by [`App::lock`] and [`Drop`]: locking resets the whole session,
    /// while dropping only needs the secrets gone, but both need the same list —
    /// and one list means a new password field cannot be added to one path and
    /// forgotten in the other.
    fn zeroize_secrets(&mut self) {
        use zeroize::Zeroize;
        if let Some(ref mut payload) = self.vault {
            payload.zeroize();
        }
        // Dropping the key zeroizes its bytes and releases the `VirtualLock`
        // its guard took; there is no `zeroize()` to call on an `Option`.
        self.session_key = None;
        self.edit_buffer.zeroize();
        // Both saved copies of the note hold its plaintext.
        self.edit_history.zeroize();
        self.edit_title_buffer.zeroize();
        // A staged section and the search filter say which section a note is
        // in, or which one the user was looking at: vault content, wiped with
        // the buffers beside them.
        self.edit_section.zeroize();
        self.search_section.zeroize();
        self.section_names_buf.zeroize();
        self.context_menu_selection.zeroize();
        self.search_query.zeroize();
        self.search_index.clear();
        self.new_note_title.zeroize();
        // SECURITY: who the user corresponds with is vault content; the model
        // zeroizes `Contact::name` on drop and this half-typed copy must match.
        self.add_contact_name.zeroize();
        self.password_input.zeroize();
        if let Some(ref mut n) = self.secure_import_note {
            n.zeroize();
        }
        // An unlock waiting for the promotion confirmation holds a decrypted
        // payload and its key. Dropping it is the wipe: `VaultPayload` zeroizes
        // on drop and so does the key's page-locked buffer.
        self.held_unlock = None;
        self.restore_password_buf.zeroize();
        self.restore_recovery_code_buf.zeroize();
        // A recovery code is the second half of what opens a backup, so it goes
        // with the passwords rather than with the ordinary strings. Dropping it
        // *is* the wipe — `RecoveryCode` zeroizes and unlocks its pages on drop.
        self.backup_recovery_code = None;
        // …and the backup waiting behind it, whose payload and password are
        // wiped by their own types on the same drop.
        self.backup_staged = None;
        self.backup_code_saved = false;
        // A file window asked for on a backup's behalf holds its password, and
        // one for an exchange file the name of the contact it is for.
        self.file_window = None;
        // Letters on their way to any of the fields above.
        self.waiting_input.forget();
        if let Some(ref mut p) = self.restore_payload {
            p.zeroize();
        }
        self.restore_new_pw_buf.zeroize();
        self.restore_new_pw_confirm.zeroize();
        self.restore_new_pw_confirmed = false;
        self.backup_pw_buf.zeroize();
        self.backup_pw_confirm.zeroize();
        self.change_pwd_current.zeroize();
        self.change_pwd_new.zeroize();
        self.change_pwd_confirm.zeroize();
        self.tpm_dialog_password.zeroize();
        self.capture_dialog_password.zeroize();
        self.create_password_confirm.zeroize();
    }

    /// Opens an edit session on the selected note.
    ///
    /// The one place [`App::edit_session_generation`] moves, so the widget id
    /// the editor is bound to — and with it the undo history egui keeps behind
    /// that id — cannot be freshened on one path into edit mode and left stale
    /// on another. Both paths go through here: [Edit] (and Ctrl+E) through
    /// `main_window::cmd_edit`, and the new-note dialog, which opens the note it
    /// just created ready to type into.
    ///
    /// It does not touch the buffers: the two callers load them differently —
    /// one from the selected note, the other from the title the user has just
    /// typed — and that difference is the whole reason there are two of them.
    pub fn begin_edit_session(&mut self) {
        // `BUG-11`: a delete prompt left open behind [Edit] would delete the note
        // with its unsaved edits in it — the very thing [🗑] being disabled in
        // edit mode is there to prevent. Opening an edit session answers it "no".
        if self.active_dialog == ActiveDialog::DeleteConfirm {
            self.close_dialog();
        }
        self.edit_mode = true;
        self.edit_session_generation = self.edit_session_generation.wrapping_add(1);
        // A new session starts with nothing to undo. This used to fall out of
        // the widget id alone — a new id is a widget egui has never seen, and
        // so an empty `Undoer` — and now that the editor owns its history it
        // has to be said. Same guarantee either way: Ctrl+Z on a note just
        // opened must not reach back into the last one, and a save followed by
        // a reopen must not take the saved text back out.
        self.edit_history.reset();
    }

    /// Set the vault file lock handle (called from lock_screen after unlock).
    pub fn set_vault_file_lock(&mut self, lock: Option<std::fs::File>) {
        self.vault_file_lock = lock;
    }

    /// Take the vault file lock, releasing the OS handle.
    ///
    /// Call this immediately before any atomic rename/write of the vault file,
    /// then reacquire with `acquire_vault_file_lock` after the write completes.
    pub fn take_vault_file_lock(&mut self) -> Option<std::fs::File> {
        self.vault_file_lock.take()
    }

    /// F15: zeroize every field of the change-password dialog.
    ///
    /// `String::zeroize` wipes the buffer *and* truncates it, so no separate
    /// `clear()` is needed — and a bare `clear()` would only drop the length,
    /// leaving the password bytes readable in the still-allocated buffer.
    ///
    /// Wipes **all three** fields. Any failure reported after this has run must
    /// carry `t().cleared_on_failure`; see that entry
    /// for why.
    pub fn clear_change_password_fields(&mut self) {
        use zeroize::Zeroize;
        self.change_pwd_current.zeroize();
        self.change_pwd_new.zeroize();
        self.change_pwd_confirm.zeroize();
        self.change_pwd_error = None;
    }

    /// Clears the inline error of every dialog — all seven of them.
    ///
    /// One list, in one place, for the reason `zeroize_secrets` is one list: a
    /// dialog error added to a new dialog and to only some of the paths that
    /// have to forget it is a message that outlives what it was about.
    ///
    /// The seven are the fields the deferred lock's failure list named: the
    /// inline error of every dialog that can start a background job — the two
    /// restore steps', the backup-password dialog's, the change-password
    /// dialog's, the shared TPM dialog's and the capture dialog's — plus the
    /// new-note dialog's [`App::dialog_error`].
    ///
    /// Six more fields on `App` are named `*_error` and are deliberately **not**
    /// on this list. Four of them belong to a screen rather than to a dialog, so
    /// no dialog replaces them: [`App::lock_error`],
    /// [`App::create_password_error`] and [`App::replace_vault_error`] are the
    /// lock screen's, and [`App::edit_title_error`] is the note titlebar's. The
    /// other two *are* shown inside a dialog and are still left alone:
    /// [`App::vault_name_error`] belongs to the one-time name-migration dialog
    /// and is shared with the lock screen's create-vault mode, which clears it on
    /// its own entry, and [`App::add_contact_key_error`] belongs to a tab of the
    /// identity dialog, whose opener already wipes that whole form every time it
    /// is entered (`ui::main_window::apply_topbar_action`). Neither is read by
    /// anything but its own dialog, so neither could produce G-02, and clearing
    /// them would change what those two dialogs show — which is not what this
    /// fixes. [`App::lock`] resets all thirteen either way.
    pub(crate) fn clear_dialog_errors(&mut self) {
        self.dialog_error.clear();
        self.restore_password_error.clear();
        self.restore_new_pw_error.clear();
        self.backup_pw_error.clear();
        self.change_pwd_error = None;
        self.tpm_dialog_error.clear();
        self.capture_dialog_error.clear();
    }

    /// Opens `dialog`, taking the error of the dialog it replaces with it.
    ///
    /// **Why this exists.** The dialogs are plain windows, not modals: the top
    /// bar, the shortcuts and the Settings rows are all live behind an open one,
    /// so picking a menu item swaps the open dialog for another without the
    /// first being cancelled — and cancelling was the only path that cleared its
    /// error. An error from a dialog the user walked away from therefore sat in
    /// its field indefinitely, and was read back later as if it were current:
    /// the deferred lock did exactly that (G-02 in `STRESS_REPORT_02.md`, removed in #222). That
    /// reader has been fixed to ask the job instead
    /// ([`App::complete_deferred_lock`]), and this is the other half — the state
    /// itself does not accumulate, so the next thing that reads a dialog's error
    /// is not looking at an abandoned one.
    ///
    /// Every route that puts a *different* dialog on screen goes through here,
    /// including the outcome handlers that reopen their own dialog to show a
    /// failure: a backup that fails while the user has moved on to the
    /// change-password dialog is the same replacement as any other. Closing a
    /// dialog (`ActiveDialog::None`) is not: those paths each already wipe their
    /// own fields, along with the passwords beside them.
    ///
    /// **A dialog replaced by another leaves no error behind** — re-verified
    /// after the fact and deliberately left as it is (`UI_AUDIT_01.md` §3, removed in #222).
    /// [`App::clear_dialog_errors`] clears every one of the error fields, not a
    /// subset, and
    /// `main_window::stress::a_top_bar_item_that_replaces_a_dialog_leaves_no_error_behind`
    /// is what keeps that true rather than this sentence: it fills every error
    /// field before every top-bar action and expects every one empty afterwards,
    /// the backup flow through `cmd_backup` included, that being the route which
    /// replaced the removed Security-menu item.
    ///
    /// # Replacing an in-scope window runs its cleanup
    ///
    /// When the window on screen belongs to a different [`WindowFlow`] from
    /// `dialog`, it is being *left*, and [`App::clean_up_window`] runs first —
    /// exactly what its `✕` would have run. When it is the same flow (the backup
    /// password handing over to its recovery code, a failure reopening the
    /// window that failed) nothing is wiped, because the next window still
    /// needs it. Either way the step and the page start again from the first:
    /// a failure that reopens its own window returns it to step 1.
    pub(crate) fn open_dialog(&mut self, dialog: ActiveDialog) {
        let leaving = self.active_dialog.flow();
        if leaving.is_some() && leaving != dialog.flow() {
            self.clean_up_window();
        }
        if self.active_dialog != dialog {
            self.clear_dialog_errors();
        }
        self.dialog_step = 0;
        self.dialog_page = 0;
        if dialog == ActiveDialog::WipeFinalConfirm {
            self.wipe_final_shown_at = Some(Instant::now());
        }
        self.active_dialog = dialog;
    }

    /// Closes whatever dialog is open, running its window's cleanup first.
    ///
    /// The one way a dialog goes away other than [`App::lock`] and being
    /// replaced through [`App::open_dialog`] — the `✕`, Escape, a top-bar
    /// trigger, a note switch over unsaved edits, and every outcome handler
    /// that ends a flow all arrive here.
    pub(crate) fn close_dialog(&mut self) {
        self.clean_up_window();
        // Closing leaves no error behind either, for the reason `open_dialog`
        // clears them on a replacement (G-02): an error from a dialog the user
        // walked away from must not be read back later as current.
        self.clear_dialog_errors();
        self.active_dialog = ActiveDialog::None;
        self.dialog_step = 0;
        self.dialog_page = 0;
    }

    /// Closes the open dialog only if it belongs to `flow`.
    ///
    /// For the outcome handlers of background jobs: a job's result ends *its*
    /// flow, and must not close a window of another one that happens to be open
    /// when it lands.
    pub(crate) fn close_flow(&mut self, flow: WindowFlow) {
        if self.active_dialog.flow() == Some(flow) {
            self.close_dialog();
        }
    }

    /// Wipes everything the in-scope window on screen is holding — what its
    /// `✕` has always wiped, in one place.
    ///
    /// SECURITY: every password, recovery code, typed-back code, decrypted
    /// payload, half-typed contact name and tag name a window can hold is
    /// zeroized here, not cleared. Idempotent, so a path that wiped some of it
    /// by hand first loses nothing by arriving here as well. A dialog that is
    /// not an in-scope window holds nothing this routine owns.
    pub(crate) fn clean_up_window(&mut self) {
        use zeroize::Zeroize;
        let Some(flow) = self.active_dialog.flow() else {
            return;
        };
        match flow {
            WindowFlow::Settings | WindowFlow::DeleteLeftovers => {
                // The acknowledgement is spent with the visit, and the scan
                // and the folder are refilled by the next open.
                self.delete_leftovers_confirmed = false;
                self.leftover_files = None;
                self.vault_folder = None;
            }
            WindowFlow::Identity => {
                // A contact's name is vault content.
                self.add_contact_name.zeroize();
                self.add_contact_name_rejected = false;
                self.add_contact_key.clear();
                self.add_contact_key_error.clear();
                self.add_contact_verified = false;
                self.identity_initial_tab = None;
            }
            WindowFlow::TagNames => {
                self.section_names_buf.zeroize();
                self.dialog_error.clear();
            }
            WindowFlow::ChangePassword => self.clear_change_password_fields(),
            WindowFlow::Tpm => {
                self.tpm_dialog_password.zeroize();
                self.tpm_dialog_error.clear();
            }
            WindowFlow::Capture => {
                self.capture_dialog_password.zeroize();
                self.capture_dialog_error.clear();
            }
            WindowFlow::Backup => {
                // Dropping the code and the staged backup is their wipe.
                self.backup_recovery_code = None;
                self.backup_staged = None;
                self.backup_code_saved = false;
                self.backup_pw_buf.zeroize();
                self.backup_pw_confirm.zeroize();
                self.backup_pw_error.clear();
            }
            WindowFlow::Restore => {
                self.restore_password_buf.zeroize();
                self.restore_recovery_code_buf.zeroize();
                self.restore_needs_recovery_code = false;
                self.restore_bytes.clear();
                self.restore_vault_name.clear();
                self.restore_file_date.clear();
                self.restore_password_error.clear();
                if let Some(ref mut p) = self.restore_payload {
                    p.zeroize();
                }
                self.restore_payload = None;
                self.restore_new_pw_buf.zeroize();
                self.restore_new_pw_confirm.zeroize();
                self.restore_new_pw_error.clear();
                self.restore_new_pw_confirmed = false;
                // The safety copy is kept: closing its notice is "Keep".
                self.restore_safety_path = None;
            }
            WindowFlow::Wipe => self.wipe_confirm_input.clear(),
        }
    }

    /// Puts what an `.agasec` file held in front of the user — for both ways one
    /// arrives, Exchange → Get and a double click in Explorer.
    pub(crate) fn offer_received(&mut self, received: crate::backup::secure_exchange::Received) {
        self.secure_import_note = Some(received.note);
        self.secure_import_sender_name = received.sender_name;
        self.secure_import_sender_fp = received.sender_fingerprint.unwrap_or_default();
        self.secure_import_is_verified = received.sender_verified;
        self.secure_import_timestamp = received.sent_at;
        self.secure_import_message_id = Some(received.message_id);
        self.offer_incoming_note();
    }

    /// Puts an incoming secure note — its content already staged in the
    /// `secure_import_*` fields — in front of the user.
    ///
    /// Decision 34: it waits while a window is open, and appears the first
    /// frame nothing is (`main_window::render_dialogs`). It never replaces a
    /// window, so nothing a window holds is lost to it. [`App::lock`] drops a
    /// waiting note with the rest of the session.
    pub(crate) fn offer_incoming_note(&mut self) {
        if self.window_open() {
            self.incoming_note_waiting = true;
        } else {
            self.open_dialog(ActiveDialog::SecureImportPreview);
        }
    }

    /// Whether an in-scope window is on screen.
    #[must_use]
    pub fn window_open(&self) -> bool {
        self.active_dialog.is_window()
    }

    /// The job the open window is waiting on: a job is out and it is the open
    /// window's own (decision 33).
    #[must_use]
    pub fn window_busy(&self) -> Option<crate::jobs::Kind> {
        let kind = self.busy()?;
        let flow = self.active_dialog.flow()?;
        (WindowFlow::of_job(kind) == Some(flow)).then_some(kind)
    }

    /// Refuses, with the status-bar hint, anything that would close or replace
    /// the open window while its job runs. Returns `true` when it refused.
    pub(crate) fn refuse_while_busy(&mut self) -> bool {
        match self.window_busy() {
            Some(kind) => {
                self.set_status(crate::ui::window::wait_hint(kind));
                // The window cannot be closed yet, but its `✕` is still where
                // the way out will be (I2).
                self.flash_close_hint();
                true
            }
            None => false,
        }
    }

    /// Close the search bar, wipe the search query and reset its scope.
    ///
    /// The "Content" checkbox is deliberately not sticky: it widens the search
    /// to every note's decrypted body, so each time the bar is opened it starts
    /// from the cheaper, narrower title-only search again.
    ///
    /// The tag filter goes with them, on the same terms: closing the bar is what
    /// clears it, and the next opening starts unfiltered.
    pub fn close_search(&mut self) {
        use zeroize::Zeroize;
        self.search_visible = false;
        self.search_query.zeroize();
        self.search_content = false;
        self.search_section.zeroize();
        self.search_index.clear();
    }

    /// Return the char count of `edit_buffer`, clamped display helper.
    pub fn edit_char_count(&self) -> usize {
        self.edit_buffer.chars().count()
    }

    /// How long the `[Edit]` button stays highlighted after the user types into
    /// a read-only note.
    ///
    /// Long enough to catch the eye at the edge of vision, short enough that it
    /// has faded before a second keystroke would re-arm it.
    pub const EDIT_HINT: std::time::Duration = std::time::Duration::from_millis(600);

    /// Lights the `[Edit]` button for [`Self::EDIT_HINT`].
    pub fn flash_edit_hint(&mut self) {
        self.edit_hint_until = Some(Instant::now() + Self::EDIT_HINT);
    }

    /// Lights the open window's `✕` for [`Self::EDIT_HINT`] — the same time the
    /// `[Edit]` hint is lit for. A second call restarts it; highlights never
    /// stack.
    pub fn flash_close_hint(&mut self) {
        self.close_hint_until = Some(Instant::now() + Self::EDIT_HINT);
    }

    /// Whether the open window's `✕` should be drawn highlighted right now.
    #[must_use]
    pub fn close_hint_active(&self) -> bool {
        self.close_hint_until
            .is_some_and(|until| Instant::now() < until)
    }

    /// The answer to anything blocked while an in-scope window is open — a
    /// left-panel header control, the search bar, the inert note titlebar, a
    /// shortcut other than `Ctrl+L` (I1): "Close this window first." on the
    /// status bar, and the window's `✕` lit so the eye goes where the way out
    /// is. Neither moves or resizes anything (`ui::frame`).
    pub(crate) fn refuse_behind_window(&mut self) {
        // D7: on the recovery-code screen, before its box is ticked, the way
        // out is the box, not the `✕` — which is held — so the `✕` is not lit.
        if self.backup_code_unacknowledged() {
            self.set_status(crate::i18n::t().save_the_code_first);
            return;
        }
        self.set_status(crate::i18n::t().close_window_first);
        self.flash_close_hint();
    }

    /// Whether Back up vault's recovery-code screen is open with its checkbox
    /// unticked (D7) — the one state in which the window is held and every
    /// way of leaving it but lock and quit is refused with
    /// `t().save_the_code_first`.
    #[must_use]
    pub fn backup_code_unacknowledged(&self) -> bool {
        self.active_dialog == ActiveDialog::BackupRecoveryCode && !self.backup_code_saved
    }

    /// Puts the recovery code on screen on the clipboard, for the screen's
    /// [Copy] (D8), and says on the status bar whether it did.
    ///
    /// SECURITY: the one caller of
    /// [`crate::security::clipboard::write_recovery_code`] — the narrow
    /// exception to "clipboard writes go only through egui's copy channel",
    /// pinned by `the_clipboard_writers_are_exactly_these`. The write carries
    /// the clipboard-history and cloud-clipboard exclusion formats and fails
    /// closed without them. A successful write arms the same fingerprinted
    /// 30-second auto-clear every copy gets — which clears only if the
    /// clipboard still holds the code, and runs at once on lock and on exit.
    /// The rendered code is a `Zeroizing<String>` and dies here.
    pub(crate) fn copy_recovery_code(&mut self) {
        let Some(code) = self.backup_recovery_code.as_ref() else {
            return;
        };
        let rendered = code.render();
        if crate::security::clipboard::write_recovery_code(&rendered) {
            self.clipboard_clear = Some(crate::security::clipboard::PendingClear::for_text(
                &rendered,
            ));
            self.set_status(crate::i18n::t().recovery_code_copied);
        } else {
            self.set_status_for(
                crate::i18n::t().recovery_code_not_copied,
                SECURITY_NOTICE_SECS,
            );
        }
    }

    /// Whether the `[Edit]` button should be drawn highlighted right now.
    #[must_use]
    pub fn edit_hint_active(&self) -> bool {
        self.edit_hint_until
            .is_some_and(|until| Instant::now() < until)
    }

    /// Changes the interface language to `lang`, now, and remembers it for the
    /// next start — the create screen's picker and the Settings Language row
    /// both come here.
    ///
    /// Nothing is relocked, restarted, resized or moved: every string is read
    /// from the catalogue as it is painted, so the next frame is in `lang`.
    /// What was written in the previous language and is merely waiting to be
    /// read — a create-screen error, a status toast — is cleared rather than
    /// left in a language the user just left; a refusal held on the status
    /// bar until its job ends stays, because it is still true.
    ///
    /// A preference that cannot be written leaves `lang` in use for this run
    /// and the file as it was — the next start shows the language it holds.
    /// There is nothing the user could do about it here, so it goes to the
    /// diagnostics, like the other non-security file failures (`i18n::pref`).
    pub(crate) fn set_language(&mut self, lang: crate::i18n::Lang) {
        if lang == crate::i18n::current() {
            return;
        }
        crate::i18n::set(lang);
        self.create_password_error.clear();
        self.vault_name_error.clear();
        self.replace_vault_error.clear();
        if self.status_message_secs.is_finite() {
            self.status_message.clear();
            self.status_message_at = None;
            self.status_message_secs = DEFAULT_STATUS_SECS;
        }
        if let Err(why) = crate::i18n::pref::save(lang) {
            eprintln!("[debug] language preference not saved: {why}");
        }
    }

    /// Set a status message shown for the standard 2 seconds.
    pub fn set_status(&mut self, msg: impl Into<String>) {
        self.set_status_for(msg, DEFAULT_STATUS_SECS);
    }

    /// Set a status message shown for `secs` seconds.
    ///
    /// Used for the longer security notices required by F12, which carry more
    /// text than a two-second toast gives the user time to read.
    pub fn set_status_for(&mut self, msg: impl Into<String>, secs: f32) {
        self.status_message = msg.into();
        self.status_message_at = Some(Instant::now());
        self.status_message_secs = secs;
    }

    /// How long until [`Self::clear_status_if_expired`] would clear the
    /// message, or `None` when there is no message on a timer.
    ///
    /// The status bar is text that appears and then goes away again: it needs
    /// exactly **one** frame, at the moment it goes. The main window used to
    /// ask for one every 250 ms for as long as a message was up — four frames a
    /// second, for five seconds at a security notice's duration, to render the
    /// same unchanged string twenty times and then blank it.
    ///
    /// `None` also for a message that does not expire — `R-04`'s permanent save
    /// refusal sets [`App::status_message_secs`] to `f32::INFINITY`, and a
    /// message with no expiry has no moment to ask for a frame at. Checked
    /// rather than left to the arithmetic: `Duration::from_secs_f32` **panics**
    /// on a non-finite value, and this is called every frame the status bar has
    /// anything in it.
    #[must_use]
    pub fn status_expires_in(&self) -> Option<std::time::Duration> {
        let at = self.status_message_at?;
        if !self.status_message_secs.is_finite() {
            return None;
        }
        Some(
            std::time::Duration::from_secs_f32(self.status_message_secs)
                .saturating_sub(at.elapsed()),
        )
    }

    /// Clear the status message once its display duration has elapsed.
    ///
    /// A message whose duration is `f32::INFINITY` never elapses, which is how
    /// `R-04`'s permanent save refusal stays on screen: the comparison below is
    /// false for every `elapsed`, so nothing here clears it. It is replaced by
    /// the next message, or cleared by [`App::lock`] with the rest of the
    /// session — and both of those are the end of the condition it is about.
    pub fn clear_status_if_expired(&mut self) {
        if let Some(at) = self.status_message_at {
            if at.elapsed().as_secs_f32() >= self.status_message_secs {
                self.status_message.clear();
                self.status_message_at = None;
                self.status_message_secs = DEFAULT_STATUS_SECS;
            }
        }
    }

    // ── The persistent indicators ─────────────────────────────────────────────

    /// Whether `which` holds right now.
    ///
    /// **The one place an indicator's condition is decided**, and the reason
    /// [`Indicator`] is one mechanism rather than two. The match is exhaustive
    /// and has one arm per variant on purpose: a third condition does not
    /// compile until somebody has said what state answers it, and cannot
    /// therefore arrive with a flag and a clearing rule of its own.
    ///
    /// Every arm reads state that exists for another reason. Nothing here is
    /// written by the indicator machinery, so nothing here can disagree with
    /// what the rest of the application believes.
    #[must_use]
    pub fn indicator_holds(&self, which: Indicator) -> bool {
        match which {
            // `R-01`'s flag, unchanged and un-duplicated:
            // `ui::main_window::persist_vault` sets it on a write that reached
            // no disk and clears it on one that did, and that is the "state
            // change" `R-03` option B asks the indicator to be cleared by.
            Indicator::NotSavedToDisk => self.unsaved_on_disk,
            // The threshold lives in the watch, not here — see
            // `security::screenshot::ExclusionWatch`.
            Indicator::CaptureNotExcluded => self.capture_watch.not_in_effect(),
        }
    }

    /// The indicators that hold right now, in [`Indicator::ALL`]'s order.
    pub fn indicators(&self) -> impl Iterator<Item = Indicator> + '_ {
        Indicator::ALL
            .into_iter()
            .filter(|which| self.indicator_holds(*which))
    }

    /// The line the status bar paints above the message, or `None`.
    ///
    /// Allocates only when something is wrong, which is the state this is for.
    #[must_use]
    pub fn indicator_text(&self) -> Option<String> {
        let mut line = String::new();
        for which in self.indicators() {
            if !line.is_empty() {
                line.push_str("  \u{00B7}  ");
            }
            line.push_str(which.text());
        }
        (!line.is_empty()).then_some(line)
    }

    /// Whether the open vault asks for screen-capture protection (`REL-04`).
    ///
    /// No open vault, no protection: the lock and create screens show no vault
    /// content, and the setting lives inside the vault, so before an unlock
    /// there is nothing to read it from.
    #[must_use]
    pub(crate) fn capture_protection_wanted(&self) -> bool {
        self.vault
            .as_ref()
            .is_some_and(|v| v.screen_capture_protection)
    }

    /// Brings the window's capture affinity in line with what the open vault
    /// wants, and reports on it (`REL-04`, `M-04`).
    ///
    /// Called at the start of every `logic` and again at the end of every `ui`
    /// pass, after the screens are laid out and before the frame is presented —
    /// so a vault that opens during a pass, with the setting on, is protected
    /// before the first frame that shows any of it. Turning it on takes effect
    /// on the frame the setting changes.
    ///
    /// **Taking it away waits for the screen to change.** When protection
    /// stops being wanted — the vault locks, or the owner turns it off — the
    /// frame still on screen may be one that showed the vault. So the exclusion
    /// is kept until [`CAPTURE_RELEASE_FRAMES`] more frames have been painted,
    /// counted by `cumulative_frame_nr`, which only advances when a frame is
    /// actually painted: a hidden window keeps its protection until it is shown
    /// and repainted without the vault.
    ///
    /// The platform call is separate from the reporting
    /// ([`App::note_capture_exclusion`]) because off Windows the call always
    /// answers `true`, so a test could never reach the failure path through it.
    pub(crate) fn sync_capture_protection(&mut self, ctx: &egui::Context) {
        let wanted = self.capture_protection_wanted();
        let frame = ctx.cumulative_frame_nr();
        let exclude = if wanted {
            self.capture_release_at = None;
            true
        } else if self.capture_affinity == CaptureAffinity::Excluded {
            let at = *self
                .capture_release_at
                .get_or_insert(frame + CAPTURE_RELEASE_FRAMES);
            if frame < at {
                // Keep painting until the release is due, even on an idle
                // window.
                ctx.request_repaint();
            }
            frame < at
        } else {
            false
        };
        let target = if exclude {
            CaptureAffinity::Excluded
        } else {
            CaptureAffinity::Normal
        };
        if self.capture_affinity != target {
            let accepted = crate::security::screenshot::set_screenshot_protection(exclude);
            #[cfg(feature = "frame-trace")]
            crate::ui::frame_trace::note(match (exclude, accepted) {
                (true, true) => "SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE) applied",
                (true, false) => "SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE) refused",
                (false, true) => "SetWindowDisplayAffinity(WDA_NONE) applied",
                (false, false) => "SetWindowDisplayAffinity(WDA_NONE) refused",
            });
            if accepted {
                self.capture_affinity = target;
                if !exclude {
                    self.capture_release_at = None;
                }
            }
        }
        // `M-04`, only while it is wanted: with protection off there is nothing
        // missing to warn about, and the indicator goes out.
        let missing = wanted && self.capture_affinity != CaptureAffinity::Excluded;
        let shown = self.capture_watch.not_in_effect();
        self.note_capture_exclusion(!missing);
        // `BUG-36`: the watch counts frames, and an idle window paints none. It
        // used to count only the frames something else had asked for, so a user
        // who opened the vault and read, without moving the mouse, was not told
        // at all. Asked for until what is painted says what is so: while the
        // count runs, on the call that ends it (which may come after the status
        // bar was drawn), and once more when the condition goes away.
        if missing != shown {
            ctx.request_repaint();
        }
    }

    /// Decides what to say about one frame's screen-capture exclusion.
    ///
    /// **`M-04`.** `in_effect` is what the platform reported. The frames on
    /// which it was not in effect are counted, and a failure that outlasts any
    /// plausible start-up produces **one** sentence in the status bar plus an
    /// indicator that stays up for as long as the exclusion is missing. The
    /// threshold and the one-shot both live in
    /// [`crate::security::screenshot::ExclusionWatch`]; this is the wiring from
    /// them to the two things the user sees.
    ///
    /// **Fail-open, and it is load-bearing.** Nothing here can refuse anything,
    /// and nothing it sets is read as a permission anywhere. Option C of the
    /// finding — refusing to unlock without the exclusion — was rejected because
    /// it turns a cosmetic driver refusal into an inability to open your own
    /// notes, which contradicts the rule §6.9 states for the single-instance
    /// guard. The vault opens, and the user is told.
    pub(crate) fn note_capture_exclusion(&mut self, in_effect: bool) {
        if self.capture_watch.observe(in_effect) {
            self.set_status_for(
                crate::i18n::core_message(crate::security::screenshot::CAPTURE_WARNING),
                SECURITY_NOTICE_SECS,
            );
        }
    }

    /// True when the editor holds changes that are not yet in the vault.
    ///
    /// Used to guard the actions that would otherwise discard them silently:
    /// quitting, backing up (which reads the *saved* vault from disk), and
    /// switching to another note.
    ///
    /// The title counts as well as the body: the titlebar became editable in
    /// edit mode, so a rename the user has typed but not saved is exactly the
    /// same kind of pending change as an edited paragraph, and every guard that
    /// asks this question wants to know about both. Compared on the trimmed
    /// buffer, because that is what the save path submits.
    ///
    /// The staged tag counts for the same reason: it is staged in the edit
    /// session and committed by Save, so a tag picked and not saved is work the
    /// disk does not have.
    ///
    /// **A failed write counts too** — [`App::unsaved_on_disk`], `R-01`. The
    /// flag is `OR`ed rather than `AND`ed with edit mode, because a write that
    /// failed is still unwritten after the editor has been left.
    ///
    /// `R-01` option B changed what the comparison itself is worth. The editor
    /// save path is now write-then-commit, so a save that reached no disk leaves
    /// the note holding what the file holds — which makes the comparison
    /// genuinely "is there work the disk does not have" rather than "work the
    /// in-memory payload does not have", and those two questions were what
    /// diverged. The flag stays for the save paths that mutate state this
    /// comparison does not look at; [`App::unsaved_on_disk`] lists them and
    /// holds the decision.
    #[must_use]
    pub fn has_unsaved_changes(&self) -> bool {
        self.unsaved_on_disk
            || (self.edit_mode
                && (self.edit_buffer != self.selected_note_content()
                    || self.edit_title_buffer.trim() != self.selected_note_title()
                    || self.edit_section != self.selected_note_section()))
    }

    /// Seals the vault when the auto-lock countdown has run out.
    ///
    /// Returns `true` when it locked, in which case the caller must stop: every
    /// buffer the rest of the frame would read has just been zeroized.
    ///
    /// The countdown started at unlock and nothing extends it, so this is
    /// reached on an idle window as readily as on a busy one — which is why
    /// `update` asks for a repaint once a second while the vault is open.
    ///
    /// Split out of `update` so it can be exercised without an `eframe::Frame`,
    /// which cannot be constructed outside eframe.
    pub(crate) fn lock_if_countdown_elapsed(&mut self) -> bool {
        // A derivation can outlive a frame, so the countdown and a job in
        // flight can reach this point together. The rule is deterministic and
        // it is: **the job wins, and the lock waits.**
        //
        // The operation cannot be cancelled — the charge has been taken, the
        // worker will finish regardless — so locking here would tear down the
        // session while a password change or a TPM toggle was part-way through
        // writing the vault, and the user would be shown nothing about how it
        // ended. Deferring costs the length of one derivation: seconds, against
        // an auto-lock period of at least a minute. The countdown is not reset,
        // so the moment the outcome is applied the very next frame locks.
        //
        // This is the same rule the Lock button now follows, and for a reason
        // stronger than the one above: a lock that abandons a rewrite lets the
        // session that reopens the vault undo it (F-01, see `request_lock`).
        // The two used to be deliberately opposite — "the machine deciding to
        // lock mid-operation and the user deciding to are different things" —
        // and that argument did not survive the finding. What still differs is
        // only how the wait looks: the timer fires on an idle window, so it
        // waits with the vault on screen; a person pressing Lock does not, so
        // `request_lock` takes the vault off the screen first.
        //
        // `M-10` — **and the deferral is bounded, for the jobs that write nothing.**
        // The paragraph above is why it cannot be bounded in general: an
        // operation that is part-way through changing durable state must finish,
        // whatever the clock says. `jobs::Kind::writes` is the one place that
        // question is answered, variant by variant, and today it answers `false`
        // for two of the ten, `EnableCapture` and `DisableCapture` — see that
        // function for why `Unlock`, whose body derives a key and writes
        // nothing, is not among them. For those two the vault stops staying open
        // past its deadline indefinitely:
        // thirty seconds past it (`MAX_LOCK_DEFERRAL`, measured from the
        // deadline rather than from the start of the job, so the quantity bounded
        // is the one the user chose) the lock proceeds and the job is abandoned
        // the way a closed window abandons one — the receiver goes, the worker's
        // `send` fails and its outcome is dropped and wiped.
        if let Some(kind) = self.busy() {
            if kind.writes()
                || self.autolock.overdue_by() < crate::security::autolock::MAX_LOCK_DEFERRAL
            {
                return false;
            }
        }
        if !self.autolock.should_lock() {
            return false;
        }
        // A save before the lock, so no unsaved edits are lost. This goes
        // through the one `persist_vault` every other save path uses, rather
        // than an inlined copy: that copy had its own file-lock handling, which
        // drifted from this one. It also goes through the one save routine
        // [Save] uses rather than the content-only half of it — the titlebar is
        // editable, and a copy would have written the edited body under the old
        // title.
        //
        // **And it is no longer silent** (`R-01`). The result used to be
        // discarded, so this arm was the finding's own scenario start to finish:
        // a full disk or a file held open fails the write, the lock proceeds,
        // the teardown wipes the buffers and the status message with them, and
        // the user comes back to a lock screen that never mentioned it. The
        // answer is carried across the teardown and shown there — the same
        // sentence, from the same place, as the lock a job deferred.
        let unsaved = self.save_edits_before_locking();
        self.lock();
        if let Some(unsaved) = unsaved {
            self.lock_error = unsaved;
        }
        true
    }

    /// Seals the vault when Windows has locked the session (`M-16`).
    ///
    /// Returns `true` when it locked or started to, in which case the caller
    /// must stop: every buffer the rest of the frame would read has either just
    /// been zeroized or is about to be.
    ///
    /// **The trigger is new; nothing else is.** `security::session_lock` sets a
    /// flag from the window procedure and this reads it. The auto-lock countdown
    /// is not touched, not reset and not consulted — a session lock is an event,
    /// and the countdown is a ceiling.
    ///
    /// **There is one save path and this uses it.** The edits go through
    /// [`App::save_edits_before_locking`], the same function the countdown and
    /// the deferred lock call, so there is one sentence for "your work could not
    /// be written before the vault locked" rather than a third that can drift.
    ///
    /// **A job in flight defers it, through [`App::request_lock`].** Not through
    /// the countdown's shape: the countdown fires on an idle window and waits
    /// with the vault on screen, which is right for a timer and wrong here —
    /// somebody has pressed `Win+L` and walked away, and the vault must leave
    /// the screen at once. `request_lock` does exactly that, and completes the
    /// teardown (edits saved) when the outcome lands. No writing operation is
    /// interrupted, which is the rule §6.7 and §7.3 state and `M-10` is held to.
    ///
    /// **The signal is taken whatever follows.** It is one bit about an event
    /// that has already happened, so a session lock with no vault open has
    /// nothing to do and spends it; leaving it set would lock the next session
    /// the moment it opened.
    pub(crate) fn lock_if_session_locked(&mut self) -> bool {
        if !crate::security::session_lock::take_session_lock_signal() {
            return false;
        }
        // Nothing open, or a lock already under way: the event is spent.
        if self.vault.is_none() || self.screen == AppScreen::Locking {
            return false;
        }
        if self.pending.is_some() {
            self.request_lock(true);
            return true;
        }
        let unsaved = self.save_edits_before_locking();
        self.lock();
        if let Some(unsaved) = unsaved {
            self.lock_error = unsaved;
        }
        true
    }

    /// Saves and seals the vault and closes the window, because Windows is
    /// ending the session (`BUG-27`).
    ///
    /// Returns `true` when Windows had said so, in which case the caller must
    /// stop, as after [`App::lock_if_session_locked`].
    ///
    /// A shutdown, a restart and a sign-out never ask a window to close, so the
    /// question the `✕` asks over unsaved edits was never put and the edits went
    /// with the process, without a word. There is nobody to ask here either:
    /// Windows gives an application about five seconds and then ends it. So this
    /// does what the auto-lock does in the same position — writes the edits,
    /// through the same one save path, and seals the vault.
    ///
    /// **It runs while Windows waits for the answer.** The hook on the window
    /// procedure runs this frame before it answers `WM_ENDSESSION`
    /// (`security::session_lock`), and Windows ends no process that has not
    /// answered yet. That is also why a job in flight is waited for *here*,
    /// which nothing else on this thread does: it holds the vault until it
    /// reports, and the frames it would report in are not coming. The wait is
    /// bounded ([`SESSION_END_JOB_WAIT`]), and a job that outlasts it is left to
    /// finish or to be interrupted — what recovery is for (§7.3).
    ///
    /// **A save that fails leaves everything where it is.** Windows also sends
    /// this message to close one application for an update, and there the user is
    /// still at the machine: the vault stays open, the edits stay in the editor
    /// and the status line says why they could not be written. In a session that
    /// really ends the process ends with them, as it did before.
    pub(crate) fn close_if_session_ending(&mut self, ctx: &egui::Context) -> bool {
        if !crate::security::session_lock::take_session_end_signal() {
            return false;
        }
        if self.pending.is_some() && self.screen == AppScreen::Main {
            self.request_lock(true);
        }
        let deadline = Instant::now() + SESSION_END_JOB_WAIT;
        while self.pending.is_some() && Instant::now() < deadline {
            self.poll_pending_job(ctx);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        if self.pending.is_some() {
            return true;
        }
        if self.vault.is_some() {
            if let Err(why) = self.save_edits_unattended() {
                self.set_status_for(why, SECURITY_NOTICE_SECS);
                ctx.request_repaint();
                return true;
            }
            self.lock();
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        true
    }

    /// Copies the selected note's content into `edit_buffer` if it differs.
    ///
    /// Compares first so an unchanged selection performs no allocation — the
    /// read-only editor calls this every frame.
    pub fn sync_edit_buffer(&mut self) {
        use zeroize::Zeroize;
        let content = self.selected_note_content();
        if self.edit_buffer != content {
            let replacement = content.to_owned();
            // Wipe the outgoing buffer: it holds the previously selected note.
            self.edit_buffer.zeroize();
            self.edit_buffer = replacement;
        }
    }

    /// The selected note, or `None` when the vault is locked or nothing is
    /// selected.
    ///
    /// The one lookup every "what is open right now" question goes through —
    /// three copies of the same `notes.iter().find(..)` used to be spread across
    /// this file and `main_window`.
    #[must_use]
    pub fn selected_note(&self) -> Option<&crate::notes::model::Note> {
        self.vault
            .as_ref()?
            .get_note(self.selected_note_id.as_ref()?)
    }

    /// Returns the title of the selected note, or empty string.
    pub fn selected_note_title(&self) -> &str {
        self.selected_note().map_or("", |n| n.title.as_str())
    }

    /// The selected note's section, or `None` — for no note as for a note in
    /// no section.
    #[must_use]
    pub fn selected_note_section(&self) -> Option<crate::notes::model::Section> {
        self.selected_note().and_then(|n| n.section)
    }

    /// Returns the content of the selected note, or empty string.
    pub fn selected_note_content(&self) -> &str {
        self.selected_note().map_or("", |n| n.content.as_str())
    }
}

// SECURITY: closing the window with the vault unlocked drops `App` without ever
// going through `lock()`. `VaultPayload`'s own `Drop` wiped the notes, but every
// `String` field — the master password above all, plus the edit buffer, the
// search query and every dialog's password box — was freed with its bytes
// intact, at the one moment the process is about to hand its pages back to the
// OS. Wiping them here closes the exit path the same way `lock()` closes the
// in-session one.
//
// This is a `Drop`, not an `eframe::App::on_exit` override, and the eframe 0.36
// upgrade is a reason to say why rather than a reason to change it. `Drop` fires
// on strictly more paths — any drop of `App`, with or without eframe's
// cooperation — and it is the same `zeroize_secrets` `lock()` calls, so there is
// one list of secrets rather than two that can drift.
//
// Re-verified against eframe 0.36's shutdown path, because a framework that
// leaked the app instead of dropping it would silently switch this off:
// `native/run.rs` calls `save_and_destroy()` on `CloseRequested`, from
// `exiting()`, and again on the quit path *before* its `std::process::exit(0)`;
// `save_and_destroy` does `self.running.take()`, which moves the struct owning
// `app: Box<dyn App>` into a local that is dropped when it returns. So this runs
// before the process goes away. (`panic = "abort"` is still the exception, and
// is documented as such in the audit record.)
impl Drop for App {
    fn drop(&mut self) {
        // `PRIV-01`: inside the owner's turn, and out of the crash wipe's reach
        // before anything is dropped — a panic in the wipe below must not send
        // the crash wipe through fields this `Drop` is half-way through.
        let _turn = crate::security::crash_guard::turn(self);
        crate::security::crash_guard::forget_owner(self);
        // SECURITY: closing the application is the last moment anything can
        // clear a copy that is still inside its 30-second window. The timer
        // dies with this struct, and the Windows clipboard does not: its
        // contents outlive the process that put them there. Closing the window
        // within 30 seconds of a copy used to leave that content on the
        // clipboard indefinitely. Best-effort, like the clear in `lock`: there
        // is no later pass to retry from.
        if let Some(pending) = self.clipboard_clear.take() {
            let _ = pending.clear_now();
        }
        self.zeroize_secrets();
    }
}

// The auto-lock timer is a fixed countdown from the unlock, so there is no
// "is this event user activity?" filter here any more, and nothing in the frame
// loop can put time back on the clock — see `security::autolock`.

// ─────────────────────────────────────────────────────────────────────────────

// eframe 0.34 split `App::update` in two. `App::logic` is handed the
// `Context` and may show no ui at all; `App::ui` is handed the root `Ui` and
// paints. The split is not cosmetic here, and it matters most for the one thing
// in this application that must keep running when nobody is looking at it:
//
// **`logic` is called even while the window is hidden.** When the window is
// minimised or occluded, eframe runs no egui pass — `ui` is never called — and
// drives the app through `Context::run_logic` instead. So the auto-lock
// countdown, the clipboard auto-clear and the screenshot-protection retry live
// in `logic`, where a minimised window still reaches them. Under the old
// single `update` they would have stopped with the rendering.
//
// What stays in `ui` is what needs a `Ui`: the palette, the screens themselves,
// and the observation of egui's copy channel, which has to come after the
// widgets that write to it have run.
impl App {
    /// Applies any job outcome that has landed, then draws the screen the
    /// application is on.
    ///
    /// What `ui` does before the clipboard observation, split out because
    /// `eframe::Frame` cannot be constructed in a test and this is the part a
    /// test has to drive: which screen a frame paints, and so what a frame
    /// after **Lock** shows.
    pub(crate) fn show_current_screen(&mut self, ui: &mut egui::Ui) {
        // Before anything is drawn: a screen must never render a state the
        // outcome that has just landed is about to replace.
        let ctx = ui.ctx().clone();
        // The fonts of the language in use — see `sync_fonts`.
        sync_fonts(&ctx);
        self.poll_pending_job(&ctx);
        // …and the same for a file window that has been answered (`SEC-03`).
        crate::ui::file_window::take_answer(self);

        // SECURITY (`SEC-01`): the first frame after a lock — whichever path
        // locked, the job just polled included — forgets what every text box
        // held. Before anything is drawn, so the lock screen's own box starts
        // clean.
        if std::mem::take(&mut self.forget_text_edit_state) {
            crate::ui::forget_every_text_edit_state(&ctx);
        }

        // I1: whether the open window's `✕` is lit this pass, and one frame at
        // the moment it goes out — not a frame a second while it is up.
        crate::ui::window::set_close_hint(&ctx, self.close_hint_active());
        if let Some(left) = self
            .close_hint_until
            .and_then(|until| until.checked_duration_since(Instant::now()))
        {
            ctx.request_repaint_after(left);
        }

        crate::ui::window::begin_pass(&ctx);
        match self.screen {
            AppScreen::Lock => crate::ui::lock_screen::show(ui, self),
            AppScreen::Main => crate::ui::main_window::show(ui, self),
            AppScreen::Locking => crate::ui::lock_screen::show_locking(ui, self),
        }
        // The shared window `Area` stays a visible layer with no window open,
        // so opening one is not a layer appearing (`ui::window::area_id`).
        crate::ui::window::keep_alive(&ctx);

        // A pass that changed what the screen shows is never presented: egui
        // runs it again from the new state before anything is tessellated. See
        // `ui::frame`.
        crate::ui::frame::settle_pass(&ctx, self);
    }

    /// Arms the 30-second auto-clear from this frame's copies, and writes them.
    ///
    /// The second half of what [`eframe::App::ui`] does, split out for the same
    /// reason [`App::show_current_screen`] is: `eframe::Frame` cannot be
    /// constructed in a test, and this is the half a test has to drive to prove
    /// that a copy made by a screen reaches the exclusion-carrying write.
    ///
    /// **The order inside it is load-bearing.** The timer is armed first and the
    /// copy written second: a write that landed with no timer attached to it is
    /// the bug the copy-channel wiring fixed, and nothing here may reintroduce
    /// it by failing.
    pub(crate) fn observe_clipboard_writes(&mut self, ctx: &egui::Context) {
        if let Some(pending) = ctx.output(armed_clear_for) {
            self.clipboard_clear = Some(pending);
            // `M-03`.
            take_over_text_copies(ctx);
        }
    }

    /// Lets a caret that nobody types at stand still (`BUG-48`).
    ///
    /// egui blinks the caret for as long as its field has the focus, and each
    /// blink is a few frames of the whole window. A note left open in the editor
    /// kept the window drawing until the auto-lock, and on a Windows without a
    /// graphics driver, where the processor draws, that was most of the computer.
    /// A field that is used again blinks again.
    ///
    /// Both theme styles are written only when the answer changes: writing them
    /// copies them (see the note in [`App::with_context`]).
    fn rest_the_caret(&mut self, ctx: &egui::Context, input: &egui::RawInput) {
        use egui::Event;

        let now = input.time.unwrap_or(0.0);
        if input.events.iter().any(|event| {
            matches!(
                event,
                Event::Key { pressed: true, .. }
                    | Event::PointerButton { pressed: true, .. }
                    | Event::Text(_)
                    | Event::Paste(_)
                    | Event::Cut
                    | Event::Ime(_)
                    | Event::AccessKitActionRequest(_)
                    | Event::WindowFocused(true)
            )
        }) {
            self.caret_used_at = now;
        }
        let blinks = now - self.caret_used_at < crate::ui::theme::CARET_BLINKS_FOR;
        if ctx.global_style().visuals.text_cursor.blink != blinks {
            ctx.all_styles_mut(|style| style.visuals.text_cursor.blink = blinks);
        }
    }
}

/// How long the end of a Windows session waits for a job in flight.
///
/// Windows gives an application about five seconds to answer before it offers
/// the user to end it anyway. Three of them are more than any one job takes on
/// the machines this runs on — a password change is two derivations and a
/// write — and leave two for the save that follows.
const SESSION_END_JOB_WAIT: std::time::Duration = std::time::Duration::from_secs(3);

/// How often a clipboard clear that failed is retried.
const CLIPBOARD_RETRY: std::time::Duration = std::time::Duration::from_secs(1);

// `PRIV-01`: every call eframe makes into the registered `App` holds the
// owner's turn (`security::crash_guard::turn`), so a crash on the worker thread
// wipes the application state only between two of them — never part-way
// through a frame. For every `App` that is not the registered one (all of the
// test suite's) the guard is empty and costs one atomic load.
impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        let _turn = crate::security::crash_guard::turn(self);
        // `BUG-26`: eframe keeps a handle to the graphics device here for
        // applications that draw with it, which this one does not. Direct3D 12
        // makes no new device for an adapter while a lost one is still
        // referenced, so after a driver reset this handle would leave the window
        // with the software renderer.
        frame.wgpu_render_state = None;
        // Development builds with the crash drill only (the manual WER check,
        // `security::crash_drill`): crashes on purpose once a note titled
        // `crash-drill` is open.
        #[cfg(feature = "crash-drill")]
        crate::security::crash_drill::tick(ctx, self.vault.as_ref());
        // R-02: first, because a close the window manager has already started
        // ends the process at the end of this frame unless it is taken back
        // within it. Here rather than in `ui` for the same reason the auto-lock
        // countdown is here: `logic` runs on a hidden or occluded window, where
        // no egui pass happens, and `✕` on a taskbar thumbnail is exactly such
        // a close.
        crate::ui::main_window::handle_close_requested(ctx, self);

        // `REL-04` / `M-04`: the affinity the open vault asks for, retried until
        // Windows accepts it, and reported — see `App::sync_capture_protection`.
        self.sync_capture_protection(ctx);

        // `R-06` option A — see `App::run_self_test_if_armed`.
        self.run_self_test_if_armed();

        // `M-16`: asks Windows to report session state changes, once, retried
        // per frame until the native window exists. Idempotent and a no-op off
        // Windows — see `security::session_lock`.
        #[cfg(feature = "frame-trace")]
        let hooked = crate::security::session_lock::watching();
        crate::security::session_lock::watch_session_state();
        #[cfg(feature = "frame-trace")]
        if !hooked {
            crate::ui::frame_trace::note(if crate::security::session_lock::watching() {
                "session-change hook installed on the window procedure"
            } else {
                "session-change hook retried and not installed"
            });
        }

        // …and acts on one. Here rather than in `ui` for the same reason the
        // auto-lock countdown is here: `logic` runs on a hidden or occluded
        // window, and a session lock is exactly the moment a window stops being
        // looked at. Before the title, the clipboard and the countdown, because
        // every one of those reads state this may have just wiped. The end of
        // the session first: it closes the window as well (`BUG-27`).
        if self.close_if_session_ending(ctx) || self.lock_if_session_locked() {
            return;
        }

        // The window title is "AgamemLock" and nothing else, set once by
        // `main` (`N2`, 2026-12-14). It used to carry the vault's name, which
        // the taskbar, Alt+Tab, a screen share and any process reading window
        // titles then showed — even with screen-capture protection on, since
        // the taskbar is the shell's window, not this one.

        // SECURITY: the clipboard check runs on every screen, not only the
        // main window. Locking the vault (manually or by timeout) used to stop
        // the countdown dead, leaving whatever had been copied on the clipboard
        // indefinitely — the moment it mattered most.
        if let Some(pending) = &self.clipboard_clear {
            // A clipboard failure is non-fatal (headless, or another process
            // holding the clipboard); the next frame retries.
            //
            // BUG FIX: the timer used to be disarmed as soon as 30 seconds had
            // passed, whether or not the clear had worked — so one failed clear
            // at the deadline left the copied secret on the clipboard for good,
            // with nothing left to retry it. It is now disarmed only on
            // `Ok(true)`, a clear that was actually made.
            match pending.clear_if_due() {
                Ok(true) => self.clipboard_clear = None,
                // One frame at the deadline, so the clear fires on an idle
                // window — not one a second for the thirty seconds before it.
                Ok(false) => ctx.request_repaint_after(pending.due_in()),
                // A failed clear is retried once a second until it lands.
                Err(_) => ctx.request_repaint_after(CLIPBOARD_RETRY),
            }
        }

        // A lock the user asked for completes even while the window is hidden:
        // `ui` does not run then, and it is otherwise the only caller of the
        // poll that applies the outcome and runs the teardown.
        if self.screen == AppScreen::Locking {
            self.poll_pending_job(ctx);
        }

        // Auto-lock check (only when main screen is shown and vault is open)
        if self.screen == AppScreen::Main && self.vault.is_some() {
            if self.lock_if_countdown_elapsed() {
                return;
            }
            // F17: one frame when the countdown's label next changes — once a
            // minute, then once a second inside the last minute — so it ticks
            // down without user input and the lock itself fires on an idle
            // window. It used to be one frame every second whatever the label
            // said, fifty-nine of every sixty of them identical to the last.
            ctx.request_repaint_after(crate::ui::main_window::countdown_label_changes_in(
                self.autolock.time_until_lock(),
            ));

            // Trigger one-time name-migration dialog for v1 vaults
            if self.needs_name_migration && self.active_dialog == ActiveDialog::None {
                self.needs_name_migration = false;
                self.vault_name_input.clear();
                self.vault_name_error.clear();
                self.open_dialog(ActiveDialog::NameMigration);
            }
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let _turn = crate::security::crash_guard::turn(self);
        // Development builds only: eframe's CPU figure for the previous frame,
        // for the trace — see `ui::frame_trace`.
        #[cfg(feature = "frame-trace")]
        crate::ui::frame_trace::frame_cpu(frame.info().cpu_usage);

        // The palette is not touched here. It is written into both theme styles
        // once, in `App::with_context`, and egui keeps it: nothing resets
        // `Options::dark_style`/`light_style` between passes, the root `Ui` is
        // built from `Context::global_style()`, and every panel, `Window` and
        // popup inherits from there. See the note on that call for what the
        // per-frame rebuild this replaced actually cost. (Whether a caret blinks
        // is the one thing that changes: `App::rest_the_caret`.)

        self.waiting_input.drawn(ui.ctx());

        self.show_current_screen(ui);

        // `SEC-03`: the file window a screen has just asked for, if one did.
        crate::ui::file_window::open_if_asked(ui.ctx(), self, frame);

        // `REL-04`: after the screens, before the frame is presented — a vault
        // opened during this pass is protected before it is ever shown.
        self.sync_capture_protection(ui.ctx());

        // `R-06` option A — see `App::arm_self_test_after_paint`. After the
        // screen, because the frame it reports on is the one just laid out.
        self.arm_self_test_after_paint(ui.ctx());

        // SECURITY: this must run *after* the screens have been rendered — egui
        // stages a copy on its output channel during widget processing and
        // eframe drains it at the end of the frame.
        //
        // egui 0.29 replaced the single `PlatformOutput::copied_text` string
        // with `PlatformOutput::commands`, a queue of `OutputCommand`s of which
        // `CopyText` is one. The channel is the same channel — Ctrl+C, the
        // editor's context menu, the identity key and the vault path all still
        // go through it — so this is the same observation point it always was,
        // reading a queue instead of a field.
        //
        // The 30-second clipboard auto-clear existed but nothing ever armed it:
        // it was only wired to a `copy_to_clipboard` helper the UI never
        // called. Meanwhile Ctrl+C / right-click-copy inside the note editor
        // goes straight through egui, so the copies that actually put note
        // content on the clipboard were exactly the ones the timer never saw,
        // and decrypted secrets sat there until something else overwrote them.
        // Observing egui's own copy output covers every copy path.
        //
        // `CopyImage` is matched as well as `CopyText`. Nothing in this
        // application copies an image today, so the arm is dead code — but the
        // invariant it serves is "nothing reaches the OS clipboard without the
        // auto-clear armed", and an arm that is already there cannot be
        // forgotten by whoever adds the first image copy.
        self.observe_clipboard_writes(ui.ctx());
    }

    /// The last call into the application, whatever ended the window.
    ///
    /// `BUG-26`: a window can end without anybody closing it. When its graphics
    /// device is lost and no other can be made for half a minute, eframe gives the
    /// window up, and the edits in it used to go with it. Every other way out has
    /// settled them by now: a lock and the end of the session have saved them, and
    /// a second `✕` or Ctrl+Q was the decision to leave without them
    /// ([`App::quit_confirmed`]).
    ///
    /// There is no window left to say how the save went. `main` shows the error
    /// that ended it.
    fn on_exit(&mut self) {
        let _turn = crate::security::crash_guard::turn(self);
        if self.vault.is_some() && !self.quit_confirmed {
            let _ = self.save_edits_unattended();
        }
    }

    /// `SEC-03`: while a file window is open, the application behind it takes no
    /// keyboard and no mouse. `BUG-47`: and never a letter and the shortcut after
    /// it in one frame. `BUG-54`: nor a click and what comes after that, however
    /// long the click took. Runs before `logic` and before `ui`.
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        let _turn = crate::security::crash_guard::turn(self);
        self.waiting_input.put_back(raw_input);
        if self.file_window.is_some() {
            crate::ui::file_window::drop_input(raw_input);
        }
        self.waiting_input.hold_the_rest(raw_input);
        crate::ui::input_order::let_clicks_take_their_time(ctx, raw_input);
        self.rest_the_caret(ctx, raw_input);
    }

    /// The colour the render target is cleared to before egui's geometry is
    /// drawn over it.
    ///
    /// BUG FIX — the black flicker. `eframe::App::clear_color`'s default
    /// implementation ignores the visuals it is handed and returns
    /// `Color32::from_rgba_unmultiplied(12, 12, 12, 180)`, which `Color32`
    /// stores premultiplied and hands to the backend as roughly
    /// `[0.03, 0.03, 0.03, 0.71]`. That value is the `LoadOp::Clear` of the one
    /// render pass `egui-wgpu` submits, so every frame starts as a near-black
    /// image with AgamemLock's white page painted on top of it. The surface is
    /// configured `CompositeAlphaMode::Auto` (no transparent backbuffer was
    /// asked for), so the alpha is discarded on presentation and any pixel the
    /// page does not reach is shown as flat black.
    ///
    /// While the panels cover the whole surface that is invisible, which is why
    /// it survived this long. They stop covering it on any frame where the
    /// surface and the geometry disagree about the window's size — the surface
    /// is resized from the `WindowEvent::Resized` handler, the geometry comes
    /// from whatever `screen_rect` the egui pass ran with, and `Resized`,
    /// `ScaleFactorChanged` and the redraw they provoke do not have to arrive in
    /// that order. That is exactly the set of moments this was reported at:
    /// restoring from the taskbar, alt-tabbing back, and dragging between
    /// monitors of different DPI. A frame painted into a surface a few hundred
    /// pixels wider than the layout leaves the remainder black, and the next
    /// frame corrects it — a flash, not a state.
    ///
    /// So the fix is to clear to the page itself, which makes a mismatched
    /// frame merely under-drawn instead of black.
    /// [`crate::ui::theme::BACKGROUND`] is the same constant
    /// `theme::build_visuals` puts in `panel_fill` and `window_fill` (pinned by
    /// `theme::visuals_apply_the_palette`), and it is read from the palette
    /// rather than from the active `Visuals` so that it is still right on a
    /// pass where `App::ui` did not run to set them.
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        let _turn = crate::security::crash_guard::turn(self);
        crate::ui::theme::BACKGROUND.to_normalized_gamma_f32()
    }
}

/// `PRIV-01`, layer 1: what the panic hook wipes in the application state
/// before a release build aborts (`security::crash_guard`).
///
/// [`App::zeroize_secrets`] first — the one list of every password buffer and
/// every piece of decrypted content the interface holds, the same list `lock`
/// and `Drop` use, so a field added to it is covered here too. Then the values
/// `lock` drops by assignment rather than through that list, each of which
/// wipes itself on drop: the decrypted vault, an opened backup's payload and
/// its unsealed TPM supplement, an incoming note. Last, the in-flight job:
/// dropping [`App::pending`] drops the receiver, and a result already queued
/// in the channel — an unlocked payload and its key, a staged backup — is
/// destroyed with it, through the same `Drop` impls (`jobs`, "Secrets").
///
/// Nothing is written to disk, nothing is shown, and the lock-screen state is
/// not rebuilt: the process is about to end.
impl crate::security::crash_guard::CrashWipe for App {
    fn wipe_for_crash(&mut self) {
        self.zeroize_secrets();
        self.vault = None;
        self.restore_payload = None;
        self.restore_tpm_supplement = None;
        self.secure_import_note = None;
        self.pending = None;
    }
}

/// The auto-clear to arm for what this frame put on the system clipboard, or
/// `None` if it put nothing there.
///
/// SECURITY: the predicate behind the 30-second auto-clear — see [`App::ui`].
/// An empty `CopyText` is not a write worth arming a timer for: it is what the
/// clear itself puts there, and it matches the `!copied_text.is_empty()` test
/// this replaced.
///
/// `ARCH-03`: the **last** write of the frame is the one left on the
/// clipboard, so it is the one fingerprinted. An image copy — nothing in this
/// application makes one — has no text to recognise later and arms the old
/// unconditional clear.
fn armed_clear_for(
    output: &egui::PlatformOutput,
) -> Option<crate::security::clipboard::PendingClear> {
    use crate::security::clipboard::PendingClear;
    output
        .commands
        .iter()
        .rev()
        .find_map(|command| match command {
            egui::OutputCommand::CopyText(text) if !text.is_empty() => {
                Some(PendingClear::for_text(text))
            }
            egui::OutputCommand::CopyImage(_) => Some(PendingClear::unconditional()),
            egui::OutputCommand::CopyText(_) | egui::OutputCommand::OpenUrl(_) => None,
        })
}

/// Writes this frame's text copies through the path that carries the Windows
/// clipboard-history and cloud-clipboard exclusion formats, and takes each one
/// that landed off egui's output.
///
/// `M-03`. **Why the command is taken off the output.** `egui-winit` drains the
/// same queue after this function has run and writes every `CopyText` it finds
/// through `arboard`. A copy left in the queue would therefore be written twice:
/// once here with the exclusion formats, and once by the integration *without*
/// them — and the second write empties the clipboard first, so the markers from
/// the first would be gone. Removing the ones that landed is what makes "every
/// write through the copy channel carries the exclusion" true rather than
/// nearly true.
///
/// **This is not a second copy channel**, and the distinction is worth stating
/// because the finding's acceptance criterion depends on it. The channel is
/// `Context::copy_text`, it is the only one, and every copy in this application
/// still goes through it — `Ctrl+C` in the editor, the editor's context menu,
/// the identity key, the vault path, and egui's own selection copy inside a
/// `TextEdit` or a selectable label. What this changes is which code drains the
/// channel on Windows.
///
/// **Fail-open.** A copy [`crate::security::clipboard::write_excluded_from_history`]
/// could not make — any non-Windows target, or a clipboard another process is
/// holding — is left in the queue for the integration, so the user gets the copy
/// they asked for. What they do not get is the exclusion, and §6.5 says so.
fn take_over_text_copies(ctx: &egui::Context) {
    ctx.output_mut(|output| {
        output.commands.retain(|command| match command {
            egui::OutputCommand::CopyText(text) => {
                !crate::security::clipboard::write_excluded_from_history(text)
            }
            // An image copy has no text to mark and nothing in this application
            // makes one; it is left to the integration, as it always was.
            egui::OutputCommand::CopyImage(_) | egui::OutputCommand::OpenUrl(_) => true,
        });
    });
}

/// A [`egui::Context`] for the headless tests: this application's fonts, and
/// no animation.
///
/// **Fonts**, because every geometry assertion in the suite is measured against
/// the IBM Plex faces the application actually ships, not against egui's
/// defaults.
///
/// **No animation**, because egui 0.34 fades a newly shown `Area` in over
/// `Style::animation_time` — and every `egui::Window` and popup in this
/// application is an `Area`. A test that renders two frames and then reads the
/// colour of a button is reading it mid-fade: the shape is painted, but its
/// fill has been multiplied toward transparent, so an exact-palette assertion
/// fails on a dialog that is in fact drawn correctly. Setting the time to zero
/// makes the first frame the steady state, which is what these tests mean by
/// "one rendered frame".
#[cfg(test)]
pub(crate) fn test_context() -> egui::Context {
    let ctx = egui::Context::default();
    install_fonts(&ctx);
    ctx.all_styles_mut(|style| style.animation_time = 0.0);
    ctx
}

/// One rendered frame's output, with its texture deltas discharged.
///
/// epaint 0.36 panics if a `TexturesDelta` is dropped with deltas still in it —
/// the check exists so that an integration cannot silently fail to upload a
/// font atlas and then render garbage. The headless layout tests in this crate
/// have no renderer and never upload anything, so they discharge the deltas
/// explicitly, which is what that panic message asks for.
///
/// Every test that runs a frame goes through here rather than calling
/// `Context::run_ui` directly, so a new one cannot forget.
#[cfg(test)]
pub(crate) fn settled(mut output: egui::FullOutput) -> egui::FullOutput {
    output.textures_delta.clear();
    output
}

/// The rectangle egui laid out the window titled `title` in, or `None` if the
/// last pass did not draw it.
///
/// `egui::Window::new(title)` names its `Area` `Id::new(title.text())`, and
/// since egui 0.36 a window title is an `Atoms` whose `text()` is an
/// `Option<&str>` — so the id is the hash of `Some(title)`, not of `title`.
/// Every layout test asks this question, so the derivation is written down once
/// here instead of in each of them.
#[cfg(test)]
pub(crate) fn window_rect(ctx: &egui::Context, title: &str) -> Option<egui::Rect> {
    // An in-scope window: every one is drawn in the one shared `Area`, so it is
    // that `Area`'s rectangle when the last pass drew the window titled
    // `title` there.
    if crate::ui::window::drawn_title(ctx).as_deref() == Some(title) {
        return ctx.memory(|m| m.area_rect(crate::ui::window::area_id()));
    }
    // A dialog still drawn by `egui::Window`.
    ctx.memory(|m| m.area_rect(egui::Id::new(Some(title))))
}

/// The text a frame put on egui's copy channel, for the tests that assert on
/// what a copy produced.
///
/// Reads the same `OutputCommand::CopyText` commands [`armed_clear_for`]
/// counts, so a test cannot accidentally assert against a different channel
/// from the one the auto-clear watches. Several copies in one frame are joined
/// in the order they were made; in practice there is at most one.
#[cfg(test)]
pub(crate) fn copied_text_of(output: &egui::PlatformOutput) -> String {
    output
        .commands
        .iter()
        .filter_map(|command| match command {
            egui::OutputCommand::CopyText(text) => Some(text.as_str()),
            _ => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::main_window::{LEFT_PANEL_W, STATUS_BAR_OUTER_H, TOPBAR_H};

    /// The palette is installed once, into both theme styles, before any frame
    /// runs.
    ///
    /// REGRESSION: `App::ui` used to rebuild the `Visuals` and reapply them on
    /// every frame. That was not what kept the palette on screen — egui never
    /// resets `Options::dark_style`/`light_style` between passes — it just
    /// deep-cloned a `Style` twice a frame through `Arc::make_mut`. Moving it to
    /// construction is only safe while both halves below hold, so both are
    /// asserted: no frame is rendered here, and *each* theme is checked, since
    /// the desktop picks which one is live and can change its mind mid-session.
    #[test]
    fn the_palette_is_installed_for_both_themes_before_any_frame() {
        let ctx = test_context();
        let _app = App::with_context(&ctx, None);

        for theme in [egui::Theme::Dark, egui::Theme::Light] {
            let visuals = &ctx.style_of(theme).visuals;
            assert_eq!(
                visuals.panel_fill,
                crate::ui::theme::BACKGROUND,
                "{theme:?}: panel fill"
            );
            assert_eq!(
                visuals.override_text_color,
                Some(crate::ui::theme::TEXT_PRIMARY),
                "{theme:?}: text colour"
            );
            assert_eq!(
                visuals.selection.bg_fill,
                crate::ui::theme::SELECTION_BG,
                "{theme:?}: selection highlight"
            );
        }
    }

    /// The render target is cleared to the opaque page colour, not to eframe's
    /// near-black default.
    ///
    /// REGRESSION: `eframe::App::clear_color`'s default is
    /// `Color32::from_rgba_unmultiplied(12, 12, 12, 180)`, and it is the
    /// `LoadOp::Clear` of the render pass every frame is drawn into. Any pixel
    /// the panels do not cover on a given frame — which is what a surface that
    /// has been resized ahead of the layout leaves behind — showed that instead
    /// of the page, and that is the black flicker the override exists to stop.
    /// The alpha is asserted too: nothing in this application asks for a
    /// transparent backbuffer, so a clear colour that is not fully opaque is a
    /// clear colour whose behaviour depends on which `CompositeAlphaMode` the
    /// driver happens to pick.
    #[test]
    fn the_frame_is_cleared_to_the_opaque_page_colour() {
        use eframe::App as _;

        let ctx = test_context();
        let app = App::with_context(&ctx, None);
        let cleared = app.clear_color(&crate::ui::theme::build_visuals());

        let page = crate::ui::theme::BACKGROUND.to_normalized_gamma_f32();
        for (channel, (got, want)) in cleared.iter().zip(page.iter()).enumerate() {
            assert!(
                (got - want).abs() < f32::EPSILON,
                "channel {channel}: cleared to {got}, page is {want}"
            );
        }
        assert!(
            (cleared[3] - 1.0).abs() < f32::EPSILON,
            "the clear colour must be fully opaque, or what the uncovered \
             pixels show depends on the driver's alpha mode: {cleared:?}"
        );
    }

    /// The top bar lays its hovered trigger out in the medium family by name.
    /// egui panics on an unknown family rather than falling back, so this is a
    /// crash the moment the pointer touches "Exchange" — worth pinning down
    /// without a window.
    #[test]
    fn the_medium_font_family_is_registered() {
        let ctx = crate::app::test_context();
        install_fonts(&ctx);

        let mut width = 0.0_f32;
        let _ = crate::app::settled(ctx.run_ui(egui::RawInput::default(), |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                let font = egui::FontId::new(
                    12.5,
                    egui::FontFamily::Name(crate::ui::theme::FONT_MEDIUM.into()),
                );
                let galley = ui.fonts_mut(|f| {
                    f.layout_no_wrap("Exchange".to_owned(), font, egui::Color32::BLACK)
                });
                width = galley.size().x;
            });
        }));
        assert!(width > 0.0, "the medium family laid out nothing");
    }

    /// A face the bundled Plex fonts do not carry has to be reachable through
    /// the family, or every glyph outside their coverage paints as an empty box.
    ///
    /// Exercised with the bundled Plex Mono standing in for the system font, so
    /// the wiring is checked on a build host with no Windows fonts on it.
    #[test]
    fn the_system_fallback_face_is_appended_to_every_family() {
        let stand_in = include_bytes!("../assets/fonts/IBMPlexMono-Regular.ttf").to_vec();
        let fonts = build_font_definitions(Some(stand_in), true);

        assert!(fonts.font_data.contains_key(SYSTEM_FALLBACK_FONT));
        for (family, faces) in &fonts.families {
            assert_eq!(
                faces.last().map(String::as_str),
                Some(SYSTEM_FALLBACK_FONT),
                "{family:?} does not end with the system fallback face"
            );
        }
        // The medium family still leads with the medium cut: the fallback is
        // last, so nothing Plex can draw changes weight because it is there.
        let medium = &fonts.families[&egui::FontFamily::Name(crate::ui::theme::FONT_MEDIUM.into())];
        assert_eq!(
            medium.first().map(String::as_str),
            Some("IBMPlexSans-Medium")
        );
    }

    /// With no system font to fall back to, nothing extra is registered — and
    /// the application still starts, which is the whole point of reading the
    /// face at runtime instead of compiling one in.
    #[test]
    fn no_system_font_leaves_the_bundled_families_alone() {
        let fonts = build_font_definitions(None, true);
        assert!(!fonts.font_data.contains_key(SYSTEM_FALLBACK_FONT));
        for faces in fonts.families.values() {
            assert!(faces.iter().all(|name| name != SYSTEM_FALLBACK_FONT));
        }
    }

    /// The Japanese faces are in every family for the Japanese interface only;
    /// any other has the regular face in the proportional family alone, for the
    /// name 日本語 in the language pickers (`build_font_definitions`).
    #[test]
    fn the_japanese_faces_reach_every_family_only_in_the_japanese_interface() {
        let japanese = build_font_definitions(None, true);
        for (family, faces) in &japanese.families {
            assert!(
                faces
                    .iter()
                    .any(|f| f == JAPANESE_FONT || f == JAPANESE_FONT_MEDIUM),
                "{family:?} has no Japanese face in the Japanese interface"
            );
        }
        let other = build_font_definitions(None, false);
        for (family, faces) in &other.families {
            let has = faces
                .iter()
                .any(|f| f == JAPANESE_FONT || f == JAPANESE_FONT_MEDIUM);
            assert_eq!(
                has,
                *family == egui::FontFamily::Proportional,
                "{family:?}: {faces:?}"
            );
        }
        // The two must differ, or a language change across them would not make
        // egui rebuild its glyph atlas (`sync_fonts`).
        assert!(japanese != other);
    }

    /// Every language's own name, as the pickers write it, is drawable in every
    /// interface — 日本語 included where the Japanese faces are reduced to the
    /// proportional family.
    #[test]
    fn every_language_name_is_drawable_in_every_interface() {
        for interface in crate::i18n::Lang::ALL {
            let ctx = egui::Context::default();
            ctx.set_fonts(build_font_definitions(
                None,
                interface == crate::i18n::Lang::Ja,
            ));
            let _ = settled(ctx.run_ui(egui::RawInput::default(), |_| {}));
            for lang in crate::i18n::Lang::ALL {
                let name = lang.native_name();
                assert!(
                    ctx.fonts_mut(|f| f.has_glyphs(&egui::FontId::proportional(12.0), name)),
                    "{name} is not drawable in the {interface:?} interface"
                );
            }
        }
    }

    /// The fix for the specks drawn over the text after leaving Japanese
    /// (`sync_fonts`): a language change into or out of Japanese installs that
    /// interface's fonts and hands the GPU one whole new font texture, in the
    /// very frame the change is drawn in; a change between two other languages
    /// keeps the fonts it has (a whole upload can still happen there — egui
    /// grows its atlas by sending it whole — so only the fonts are compared);
    /// and through all of it the texture rebuilt from the uploads, exactly as
    /// an integration applies them, is egui's atlas texel for texel.
    #[test]
    fn moving_into_or_out_of_japanese_starts_a_new_font_texture() {
        use egui::epaint::{ImageData, TextureId};
        let ctx = test_context();
        let dir = crate::platform::redirect_vault_dir("japanese_font_texture");
        crate::i18n::set(crate::i18n::Lang::En);
        let mut app = App::with_context(&ctx, None);
        app.startup = Startup::Ready;
        let mut gpu: Option<egui::ColorImage> = None;
        // One frame; whether the font texture was replaced whole in it.
        let mut frame = |app: &mut App| -> bool {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::Vec2::new(599.0, 414.0),
                )),
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| app.show_current_screen(ui));
            let mut whole = false;
            for d in out
                .textures_delta
                .set
                .get(&TextureId::default())
                .into_iter()
                .flatten()
            {
                let ImageData::Color(img) = &d.image;
                match d.pos {
                    None => {
                        whole = true;
                        gpu = Some((**img).clone());
                    }
                    Some([x, y]) => {
                        let tex = gpu.as_mut().expect("a partial upload before a whole one");
                        for row in 0..img.size[1] {
                            for col in 0..img.size[0] {
                                tex[(x + col, y + row)] = img[(col, row)];
                            }
                        }
                    }
                }
            }
            out.textures_delta.clear();
            // A closure, not the method path clippy suggests: `FontsView` has a
            // lifetime of its own, and the path does not satisfy `fonts`' bound.
            #[allow(clippy::redundant_closure_for_method_calls)]
            let atlas = ctx.fonts(|f| f.image());
            let tex = gpu.as_ref().expect("no font texture uploaded");
            assert_eq!(
                tex.size, atlas.size,
                "the GPU texture is not the atlas's size"
            );
            assert!(
                tex.pixels == atlas.pixels,
                "the GPU texture is not the atlas"
            );
            whole
        };
        assert!(
            frame(&mut app),
            "the first frame uploaded no whole font texture"
        );
        let _ = frame(&mut app);
        for (lang, rebuilt) in [
            (crate::i18n::Lang::Ja, true),
            (crate::i18n::Lang::Ja, false),
            (crate::i18n::Lang::En, true),
            (crate::i18n::Lang::Uk, false),
            (crate::i18n::Lang::Ja, true),
            (crate::i18n::Lang::Uk, true),
            (crate::i18n::Lang::De, false),
        ] {
            // Compared with the set `install_fonts` builds, Windows' own faces
            // included where there are any.
            let before = ctx.fonts(|f| f.definitions().clone());
            crate::i18n::set(lang);
            let whole = frame(&mut app);
            let after = ctx.fonts(|f| f.definitions().clone());
            assert!(
                after == fonts_of_an_interface(lang == crate::i18n::Lang::Ja),
                "{lang:?}: the frame was drawn with another interface's fonts"
            );
            if rebuilt {
                assert!(before != after, "{lang:?}: the fonts were not rebuilt");
                assert!(whole, "{lang:?}: no whole new font texture was uploaded");
            } else {
                assert!(before == after, "{lang:?}: the fonts were rebuilt");
            }
            let _ = frame(&mut app);
        }
        crate::i18n::set(crate::i18n::Lang::En);
        let _ = std::fs::remove_dir_all(dir.parent().expect("a parent"));
    }
    /// Files that sit where a system font should be and are not one: what a disk
    /// error, an interrupted update or a "font changer" leaves behind.
    fn damaged_fonts() -> Vec<(&'static str, Vec<u8>)> {
        let real = include_bytes!("../assets/fonts/IBMPlexSans-Regular.ttf");
        let mut zeroed_head = real.to_vec();
        zeroed_head[..512].fill(0);
        vec![
            ("empty", Vec::new()),
            ("three bytes", vec![0, 1, 0]),
            ("cut inside the table directory", real[..40].to_vec()),
            ("cut in the middle", real[..real.len() / 2].to_vec()),
            ("all zero", vec![0; 64 * 1024]),
            ("first sector zeroed", zeroed_head),
            (
                "an HTML page",
                b"<!DOCTYPE html><title>404</title>".to_vec(),
            ),
            ("a web font", [b"wOF2".as_slice(), &[0u8; 128]].concat()),
            (
                "a collection of no fonts",
                [b"ttcf".as_slice(), &[0, 1, 0, 0, 0, 0, 0, 0]].concat(),
            ),
            (
                "a collection pointing past its end",
                [
                    b"ttcf".as_slice(),
                    &[0, 1, 0, 0, 0, 0, 0, 1, 0x7f, 0xff, 0xff, 0xff],
                ]
                .concat(),
            ),
        ]
    }

    /// Lays out one frame of text with `fallback` as the system font.
    fn draw_with_fallback(fallback: Vec<u8>) {
        let ctx = egui::Context::default();
        ctx.set_fonts(build_font_definitions(Some(fallback), false));
        let _ = settled(ctx.run_ui(egui::RawInput::default(), |ui| {
            ui.label(
                "Notes \u{21C5} \u{1F50D} \u{041D}\u{043E}\u{0442}\u{0430}\u{0442}\u{043A}\u{0438}",
            );
        }));
    }

    /// `BUG-25`: a system font file that is there and is not a font is passed
    /// over for the next candidate, and with none usable the application starts
    /// without a fallback face. The first damaged file used to be handed to
    /// egui, which panics on it, before the window was ever drawn.
    #[test]
    fn a_damaged_system_font_is_passed_over_for_the_next_one() {
        let real = include_bytes!("../assets/fonts/IBMPlexSans-Regular.ttf");
        let dir = std::env::temp_dir().join("agamemlock_bug25_fonts");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let sound = dir.join("segoeui.ttf");
        std::fs::write(&sound, real).unwrap();

        for (what, bytes) in damaged_fonts() {
            if is_a_font(&bytes) {
                continue; // loads: `every_font_the_check_accepts_is_one_egui_loads`
            }
            let damaged = dir.join("seguisym.ttf");
            std::fs::write(&damaged, &bytes).unwrap();
            assert_eq!(
                first_usable_font(vec![damaged.clone(), sound.clone()]).as_deref(),
                Some(real.as_slice()),
                "{what}: the sound font after it was not reached"
            );
            assert_eq!(
                first_usable_font(vec![dir.join("missing.ttf"), damaged]),
                None,
                "{what}: a file egui would panic on was accepted"
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `BUG-25`, the other half: whatever the check lets through, egui loads
    /// without a panic — so the check and the parser cannot come to disagree
    /// unseen. The refused ones are shown to be worth refusing the same way.
    #[test]
    fn every_font_the_check_accepts_is_one_egui_loads() {
        let real = include_bytes!("../assets/fonts/IBMPlexSans-Regular.ttf");
        assert!(is_a_font(real), "the bundled face itself is refused");
        draw_with_fallback(real.to_vec());

        let mut refused = 0;
        for (what, bytes) in damaged_fonts() {
            let accepted = is_a_font(&bytes);
            let drawn = std::panic::catch_unwind(|| draw_with_fallback(bytes)).is_ok();
            assert_eq!(accepted, drawn, "{what}: the check and egui disagree");
            refused += usize::from(!accepted);
        }
        assert!(refused >= 6, "only {refused} damaged files were refused");
    }

    /// `BUG-45`: the Japanese interface ends every family with Windows' Japanese
    /// face when there is one, after the bundled faces and the symbols, so it
    /// draws only what nothing else can. No other interface has it.
    #[test]
    fn only_the_japanese_interface_takes_a_japanese_face_from_windows() {
        let found = first_usable_font(japanese_font_paths()).is_some();
        for (japanese, expected) in [(true, found), (false, false)] {
            let fonts = fonts_of_an_interface(japanese);
            assert_eq!(fonts.font_data.contains_key(SYSTEM_JAPANESE_FONT), expected);
            for (family, faces) in &fonts.families {
                let last = faces.last().is_some_and(|f| f == SYSTEM_JAPANESE_FONT);
                assert_eq!(last, expected, "{family:?}: {faces:?}");
            }
        }
    }

    /// `BUG-45`: a face with Yu Gothic's row — 0.88 em up, 0.222 em down and a
    /// line gap of half an em — is lowered on to the line the bundled Japanese
    /// face stands on, and the bundled face itself is left where it is.
    #[test]
    fn a_face_with_a_line_gap_is_lowered_to_the_bundled_one() {
        let mut yu_gothic = include_bytes!("../assets/fonts/IBMPlexSans-Regular.ttf").to_vec();
        let entry = yu_gothic
            .windows(4)
            .position(|tag| tag == b"hhea")
            .expect("a table directory names `hhea`");
        let at = u32::from_be_bytes(yu_gothic[entry + 8..entry + 12].try_into().unwrap());
        let at = usize::try_from(at).unwrap() + 4;
        for (i, value) in [880_i16, -222, 500].into_iter().enumerate() {
            yu_gothic[at + 2 * i..at + 2 * i + 2].copy_from_slice(&value.to_be_bytes());
        }
        for (face, expected) in [(yu_gothic, 0.231), (JAPANESE_FACE.to_vec(), 0.0)] {
            let tweak = japanese_face(face).tweak;
            assert!(
                (tweak.y_offset_factor - expected).abs() < 1e-4,
                "{} instead of {expected}",
                tweak.y_offset_factor
            );
        }
    }

    /// `BUG-45`, with the font Windows really has: a note in Japanese has no
    /// empty boxes in it, and the characters Windows' face draws stand level with
    /// the bundled one's.
    #[cfg(target_os = "windows")]
    #[test]
    fn a_japanese_note_is_drawn_whole() {
        assert!(
            first_usable_font(japanese_font_paths()).is_some(),
            "no Japanese font where every Windows 10 and 11 has two"
        );
        let kana: String = ('\u{3041}'..='\u{3096}')
            .chain('\u{30A1}'..='\u{30FA}')
            .collect();
        let note = "\u{660E}\u{65E5}\u{306E}\u{4F1A}\u{8B70}\u{306F}\u{9280}\u{884C}\u{3067}\
                    \u{5348}\u{5F8C}\u{4E09}\u{6642}\u{304B}\u{3089}\u{3002}\u{6697}\u{8A3C}\
                    \u{756A}\u{53F7}\u{3092}\u{5FD8}\u{308C}\u{306A}\u{3044}\u{3053}\u{3068}\u{3002}";
        let ctx = egui::Context::default();
        ctx.set_fonts(fonts_of_an_interface(true));
        let _ = settled(ctx.run_ui(egui::RawInput::default(), |_| {}));
        for family in fonts_of_an_interface(true).families.into_keys() {
            let font = egui::FontId::new(14.5, family);
            for text in [kana.as_str(), note] {
                assert!(
                    ctx.fonts_mut(|f| f.has_glyphs(&font, text)),
                    "{font:?} draws boxes in {text}"
                );
            }
        }

        // The ink of one character, drawn by the first face that has it.
        let ink = |fonts: egui::FontDefinitions| {
            let ctx = egui::Context::default();
            ctx.set_fonts(fonts);
            let _ = settled(ctx.run_ui(egui::RawInput::default(), |_| {}));
            let font = egui::FontId::proportional(14.5);
            let galley = ctx
                .fonts_mut(|f| f.layout_no_wrap("\u{65E5}".to_owned(), font, egui::Color32::BLACK));
            let glyph = &galley.rows[0].glyphs[0];
            let top = glyph.pos.y + glyph.uv_rect.offset.y;
            (top, top + glyph.uv_rect.size.y)
        };
        let bundled = ink(fonts_of_an_interface(true));
        let mut without = fonts_of_an_interface(true);
        for faces in without.families.values_mut() {
            faces.retain(|name| name != JAPANESE_FONT && name != JAPANESE_FONT_MEDIUM);
        }
        let system = ink(without);
        assert!(
            (bundled.0 - system.0).abs() <= 1.0 && (bundled.1 - system.1).abs() <= 1.0,
            "bundled {bundled:?}, Windows' {system:?}"
        );
    }

    /// The candidate list is Windows-only and symbol-font-first.
    #[test]
    fn the_fallback_candidates_are_windows_system_fonts() {
        let paths = system_fallback_font_paths();
        if std::env::var_os("WINDIR").is_none() {
            assert!(
                paths.is_empty(),
                "there is nothing to read off Windows, so nothing should be tried"
            );
            return;
        }
        assert_eq!(
            paths.first().and_then(|p| p.file_name()),
            Some(std::ffi::OsStr::new("seguisym.ttf")),
            "Segoe UI Symbol is the face to want first on Windows 11"
        );
        assert!(paths.iter().all(|p| p.parent().is_some_and(|d| d
            .file_name()
            .is_some_and(|n| n.eq_ignore_ascii_case("Fonts")))));
    }

    // ── Layout: everything has to fit the fixed 599 × 414 window ────────────

    /// Window size the whole GUI is laid out for.
    const WIN: egui::Vec2 = egui::Vec2::new(599.0, 414.0);

    /// Renders one frame of `screen` at exactly 599 × 414 and returns the
    /// rectangle the widgets actually used.
    ///
    /// egui lays out on the CPU, so a real window is not needed to find out
    /// whether a screen overflows — which is the whole question for a window
    /// that cannot be resized.
    fn used_rect_of(app: &mut App, screen: fn(&mut egui::Ui, &mut App)) -> egui::Rect {
        let ctx = app_ctx();
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, WIN)),
            ..Default::default()
        };
        // Two frames: the first one loads the logo texture and settles the
        // scroll areas, the second is the steady state that gets measured.
        let _ = crate::app::settled(ctx.run_ui(input.clone(), |ui| screen(ui, app)));
        let _ = crate::app::settled(ctx.run_ui(input, |ui| screen(ui, app)));
        // `Context::used_rect` was renamed `globally_used_rect` in egui 0.33.
        // Same rectangle: the union of everything every area laid out.
        ctx.globally_used_rect()
    }

    /// A context carrying the application's fonts and style.
    fn app_ctx() -> egui::Context {
        let ctx = crate::app::test_context();
        // `with_context` installs both, and returns an App we throw away.
        let _ = App::with_context(&ctx, None);
        ctx
    }

    /// `SEC-01`: the first frame after a lock forgets every text box egui has
    /// state for — caret, selection and, above all, undo history — whatever the
    /// box was and whichever path locked.
    #[test]
    fn a_lock_forgets_every_text_box_egui_remembers() {
        let ctx = crate::app::test_context();
        let mut app = App::with_context(&ctx, None);
        // A box from the session that is ending: a note's title, say, with a
        // history behind it.
        let id = egui::Id::new("a box from the unlocked session");
        let mut state = egui::widgets::text_edit::TextEditState::default();
        let mut undoer = state.undoer();
        undoer.add_undo(&(
            egui::text::CCursorRange::default(),
            "Bank PIN 4411".to_owned(),
        ));
        state.set_undoer(undoer);
        state.store(&ctx, id);
        assert!(egui::widgets::text_edit::TextEditState::load(&ctx, id).is_some());

        app.lock();
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, WIN)),
            ..Default::default()
        };
        let _ = settled(ctx.run_ui(input, |ui| app.show_current_screen(ui)));

        assert!(
            egui::widgets::text_edit::TextEditState::load(&ctx, id).is_none(),
            "a text box's state outlived the lock"
        );
        assert!(
            !app.forget_text_edit_state,
            "the request was not consumed, so every frame would forget the lock screen's own box"
        );
    }

    #[test]
    fn the_lock_screen_fits_the_window() {
        let ctx = crate::app::test_context();
        let mut app = App::with_context(&ctx, None);
        let used = used_rect_of(&mut app, crate::ui::lock_screen::show);
        assert!(
            used.height() <= WIN.y,
            "the unlock screen needs {} px of the {} available",
            used.height(),
            WIN.y
        );
        assert!(
            used.width() <= WIN.x,
            "the unlock screen is {} px wide",
            used.width()
        );
    }

    #[test]
    fn the_create_vault_screen_fits_the_window() {
        let ctx = crate::app::test_context();
        let mut app = App::with_context(&ctx, None);
        app.lock_create_mode = true;
        let used = used_rect_of(&mut app, crate::ui::lock_screen::show);
        assert!(
            used.height() <= WIN.y,
            "create-vault mode needs {} px of the {} available",
            used.height(),
            WIN.y
        );
    }

    #[test]
    fn the_main_window_fits_the_window() {
        let ctx = crate::app::test_context();
        let mut app = App::with_context(&ctx, None);
        let mut vault = crate::notes::model::VaultPayload::new(0);
        for i in 0..12_usize {
            let mut id = [0u8; 16];
            id[..8].copy_from_slice(&i.to_le_bytes());
            vault
                .add_note(id, &format!("Note {i}"), "content", 0)
                .unwrap();
        }
        app.selected_note_id = Some(vault.notes[0].id);
        app.vault = Some(vault);
        app.screen = AppScreen::Main;
        app.search_visible = true;

        let used = used_rect_of(&mut app, crate::ui::main_window::show);
        assert!(
            used.height() <= WIN.y,
            "the main window needs {} px of the {} available",
            used.height(),
            WIN.y
        );
        assert!(
            used.width() <= WIN.x,
            "the main window is {} px wide",
            used.width()
        );
    }

    /// Every modal has to open inside the 599 × 414 window: one that is taller
    /// than the window has its buttons — or its title bar — somewhere no click
    /// can reach.
    ///
    /// Measured on the window's own rectangle, not on `Context::used_rect`:
    /// the latter reports the union of every area plus a fixed margin, which
    /// saturates at the screen edges whatever the dialog does.
    ///
    /// The dialogs left out are the ones that cannot be opened without state a
    /// file picker collects first (the two restore steps, the import password
    /// and the secure-exchange previews).
    #[test]
    fn every_modal_fits_the_window() {
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, WIN);
        for (dialog, title) in [
            (ActiveDialog::NewNote, "New note"),
            (ActiveDialog::DeleteConfirm, "Confirmation"),
            (ActiveDialog::WipeConfirm, "\u{26A0} Panic Wipe"),
            (
                ActiveDialog::WipeFinalConfirm,
                "\u{26A0} Final Confirmation",
            ),
            // The help pages, one of which is open at a time in the same
            // rectangle; About is the one this opens.
            (ActiveDialog::Help, "About"),
            (ActiveDialog::NameMigration, "Name your vault"),
            (ActiveDialog::Settings, "Settings"),
            (ActiveDialog::ChangePassword, "Change Master Password"),
            (ActiveDialog::EnableTpm, "Enable TPM Protection"),
            (ActiveDialog::DisableTpm, "Disable TPM Protection"),
            (ActiveDialog::EnableCapture, "Block Screen Capture"),
            (ActiveDialog::DisableCapture, "Allow Screen Capture"),
            (ActiveDialog::IdentityDialog, "Identity & Contacts"),
            (ActiveDialog::SaveFailedLockConfirm, "Save Failed"),
            // Opened by the restore's success path, which supplies the path
            // below; a Windows vault path is the longest thing it has to fit.
            (ActiveDialog::RestoreSafetyCopy, "Safety copy"),
            (ActiveDialog::BackupPassword, "Back up vault"),
            (
                ActiveDialog::UnsavedChangesConfirm {
                    pending_note_id: [2u8; 16],
                },
                "Unsaved Changes",
            ),
        ] {
            let ctx = crate::app::test_context();
            let mut app = App::with_context(&ctx, None);
            // The area rectangle a window reports is expanded by its shadow;
            // dropping the shadow makes it the frame itself, which is the
            // thing that has to fit.
            ctx.all_styles_mut(|s| s.visuals.window_shadow = egui::epaint::Shadow::NONE);
            let mut vault = crate::notes::model::VaultPayload::new(0);
            vault.add_note([1u8; 16], "Note", "content", 0).unwrap();
            app.selected_note_id = Some(vault.notes[0].id);
            app.vault = Some(vault);
            app.screen = AppScreen::Main;
            // Only the safety-copy dialog reads this, and it refuses to render
            // without one. Harmless everywhere else.
            app.restore_safety_path = Some(std::path::PathBuf::from(
                r"C:\Users\somebody\AppData\Roaming\AgamemLock\vault-safety-2025-06-30-235959.agamemlock",
            ));
            // Only Settings' Vault folder button reads this, and a packaged
            // build's `LocalState` path is the longest it copies. Harmless
            // everywhere else.
            app.vault_folder = Some(
                r"C:\Users\somebody\AppData\Local\Packages\AgamemLock_8wekyb3d8bbwe\LocalState\"
                    .to_owned(),
            );
            app.active_dialog = dialog;
            app.help_page = HelpPage::About;

            // Rendered on this context, not through `used_rect_of` — that
            // helper builds a context of its own.
            let input = egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            };
            let _ = crate::app::settled(ctx.run_ui(input.clone(), |ui| {
                crate::ui::main_window::show(ui, &mut app);
            }));
            let _ = crate::app::settled(ctx.run_ui(input, |ui| {
                crate::ui::main_window::show(ui, &mut app);
            }));

            let rect = window_rect(&ctx, title)
                .unwrap_or_else(|| panic!("the {title} window was never laid out"));
            assert!(
                screen.contains_rect(rect),
                "{title} is laid out at {rect:?}, outside the {} × {} window",
                WIN.x,
                WIN.y
            );
        }
    }

    /// The auto-lock timer does not fire while a job is in flight, and fires
    /// immediately afterwards if the countdown ran out meanwhile.
    ///
    /// A derivation can now outlive a frame, so the countdown and an
    /// outstanding job can reach the same moment. The rule is deterministic:
    /// **the job wins, and the lock waits.** The operation cannot be cancelled,
    /// so locking part-way through a password change or a TPM toggle would tear
    /// the session down while the vault was being rewritten and tell the user
    /// nothing about how it ended. The countdown is not reset, so the delay is
    /// bounded by the job — seconds, against an auto-lock period of at least a
    /// minute.
    #[test]
    fn a_job_in_flight_defers_the_auto_lock_and_does_not_cancel_it() {
        let ctx = crate::app::test_context();
        let mut app = App::with_context(&ctx, None);
        app.vault = Some(crate::notes::model::VaultPayload::new(0));
        app.screen = AppScreen::Main;
        // An expired countdown: without a job, this locks.
        app.autolock = crate::security::autolock::AutoLockTimer::expired_for_test();
        assert!(app.autolock.should_lock());

        // With one out, it does not.
        let (_tx, rx) = std::sync::mpsc::channel::<crate::jobs::Outcome>();
        app.pending = Some(crate::jobs::Pending::for_test(
            crate::jobs::Kind::ChangePassword,
            rx,
        ));
        assert!(
            !app.lock_if_countdown_elapsed(),
            "a job in flight must defer the auto-lock"
        );
        assert!(app.vault.is_some(), "the vault must still be open");

        // The countdown was not reset, so the moment the job is collected the
        // very next check locks.
        app.pending = None;
        assert!(
            app.lock_if_countdown_elapsed(),
            "the deferred lock must fire as soon as the job is gone"
        );
        assert!(app.vault.is_none());
    }

    /// Locking by hand waits for the job, as the auto-lock does — with the
    /// vault taken off the screen first.
    ///
    /// Restated from `locking_by_hand_abandons_an_outstanding_job`, which pinned
    /// the opposite and argued for it: "the machine deciding to lock
    /// mid-operation and the user deciding to are different things", so a Lock
    /// the user pressed dropped the job. That was the cause of F-01 — a worker
    /// left to finish a password change unobserved rewrote the vault under the
    /// new password after the lock screen could already have read the old
    /// bytes, and the session unlocked from them put the old password back on
    /// its first save. What the old test protected — pressing Lock takes the
    /// vault out of the user's hands *now* — still holds, and is asserted: the
    /// screen stops showing the vault at once. What changed is only what
    /// happens underneath: the job is not let go, and the vault is not torn down
    /// until its outcome has been applied.
    ///
    /// Driven through `App::request_lock`, the entry the Lock button and Ctrl+L
    /// use; `stress::jobs` drives the same thing through a real frame.
    #[test]
    fn locking_by_hand_waits_for_an_outstanding_job() {
        let ctx = crate::app::test_context();
        let mut app = App::with_context(&ctx, None);
        app.vault = Some(crate::notes::model::VaultPayload::new(0));
        app.screen = AppScreen::Main;

        let (tx, rx) = std::sync::mpsc::channel::<crate::jobs::Outcome>();
        app.pending = Some(crate::jobs::Pending::for_test(
            crate::jobs::Kind::Backup,
            rx,
        ));

        app.request_lock(true);

        assert!(app.pending.is_some(), "the job must not be let go");
        assert!(app.vault.is_some(), "the vault is not torn down yet");
        assert_eq!(
            app.screen,
            AppScreen::Locking,
            "the main screen must stop showing the vault at once"
        );

        // …and when the job lands, the lock completes.
        tx.send(crate::jobs::Outcome::Backup(Ok(()))).unwrap();
        app.poll_pending_job(&ctx);
        assert!(app.pending.is_none());
        assert!(app.vault.is_none());
        assert_eq!(app.screen, AppScreen::Lock);
    }

    /// An app with a vault open and a job of `kind` out, ready for a Lock.
    ///
    /// The dialog is deliberately left open at `dialog`: it is what stops
    /// `App::open_dialog` clearing the stale errors these tests put in, so what
    /// they exercise is the *reporting* half of G-02 on its own, with the
    /// replacement half neutralised.
    #[cfg(test)]
    fn app_with_a_job_out(
        ctx: &egui::Context,
        kind: crate::jobs::Kind,
        dialog: ActiveDialog,
    ) -> (App, std::sync::mpsc::Sender<crate::jobs::Outcome>) {
        let mut app = App::with_context(ctx, None);
        app.vault = Some(crate::notes::model::VaultPayload::new(0));
        app.screen = AppScreen::Main;
        app.active_dialog = dialog;
        let (tx, rx) = std::sync::mpsc::channel::<crate::jobs::Outcome>();
        app.pending = Some(crate::jobs::Pending::for_test(kind, rx));
        (app, tx)
    }

    /// The seven dialog error fields, each filled by its own closure so a test
    /// can put a stale error in one at a time.
    ///
    /// The same seven `App::clear_dialog_errors` lists. A new dialog error field
    /// added there and not here leaves a gap in these tests, and a field removed
    /// from there stops compiling here.
    #[cfg(test)]
    #[allow(clippy::type_complexity)] // a table of named setters; a struct would say less
    fn every_dialog_error_setter() -> Vec<(&'static str, fn(&mut App))> {
        vec![
            ("dialog_error", |app: &mut App| {
                "A note with this name already exists.".clone_into(&mut app.dialog_error);
            }),
            ("restore_password_error", |app: &mut App| {
                "Wrong backup password.".clone_into(&mut app.restore_password_error);
            }),
            ("restore_new_pw_error", |app: &mut App| {
                "Passwords do not match.".clone_into(&mut app.restore_new_pw_error);
            }),
            ("backup_pw_error", |app: &mut App| {
                "Passwords do not match.".clone_into(&mut app.backup_pw_error);
            }),
            ("change_pwd_error", |app: &mut App| {
                app.change_pwd_error = Some(format!(
                    "Wrong current password. {}",
                    crate::i18n::t().cleared_on_failure
                ));
            }),
            ("tpm_dialog_error", |app: &mut App| {
                "This vault is not bound to this machine.".clone_into(&mut app.tpm_dialog_error);
            }),
            ("capture_dialog_error", |app: &mut App| {
                "Wrong master password.".clone_into(&mut app.capture_dialog_error);
            }),
        ]
    }

    /// G-02: a deferred lock over a job that **succeeded** reports the success —
    /// with every one of the seven dialog error fields non-empty in turn.
    ///
    /// Each iteration leaves a stale error in exactly one field, the way an
    /// abandoned dialog does, and then completes a backup that worked. The lock
    /// screen shows that backup's own notice and no failure at all: what is
    /// reported comes from the job's outcome, not from a survey of fields. The
    /// failure the old code produced is the one from whichever field it reached
    /// first, which is why one field at a time is the right shape here.
    #[test]
    fn a_deferred_lock_over_a_job_that_succeeded_reports_the_success() {
        let ctx = crate::app::test_context();
        for (field, set_stale) in every_dialog_error_setter() {
            let (mut app, tx) = app_with_a_job_out(
                &ctx,
                crate::jobs::Kind::Backup,
                ActiveDialog::BackupPassword,
            );
            set_stale(&mut app);

            app.request_lock(true);
            assert_eq!(app.screen, AppScreen::Locking, "{field}");
            tx.send(crate::jobs::Outcome::Backup(Ok(()))).unwrap();
            app.poll_pending_job(&ctx);

            assert_eq!(app.screen, AppScreen::Lock, "{field}");
            assert!(
                app.lock_error.is_empty(),
                "{field}: a job that succeeded was reported as a failure: {:?}",
                app.lock_error
            );
            assert_eq!(
                app.lock_notice,
                crate::i18n::t().backup_created_notice,
                "{field}: the job's own notice was not carried onto the lock screen"
            );
        }
    }

    /// G-02: a deferred lock over a job that **failed** reports that job's own
    /// failure, in the words its own screen used — not another dialog's.
    ///
    /// Every other dialog error field is filled first, including the one the old
    /// survey read before this job's: what is reported is the backup's, because
    /// the backup is what the lock waited for.
    #[test]
    fn a_deferred_lock_over_a_job_that_failed_reports_its_own_failure() {
        let ctx = crate::app::test_context();
        let (mut app, tx) = app_with_a_job_out(
            &ctx,
            crate::jobs::Kind::Backup,
            ActiveDialog::BackupPassword,
        );
        for (field, set_stale) in every_dialog_error_setter() {
            if field != "backup_pw_error" {
                set_stale(&mut app);
            }
        }

        app.request_lock(true);
        tx.send(crate::jobs::Outcome::Backup(Err(
            "no space left on device".to_owned()
        )))
        .unwrap();
        app.poll_pending_job(&ctx);

        assert_eq!(app.screen, AppScreen::Lock);
        assert_eq!(
            app.lock_error,
            "The vault was locked. The operation it waited for did not complete: \
             Backup error: no space left on device"
        );
        assert!(app.lock_notice.is_empty(), "{:?}", app.lock_notice);
    }

    /// G-02: the change-password dialog's failure, reported by a deferred lock
    /// without the sentence about its three fields being cleared — the lock
    /// screen has no such fields — and without the stale error sitting in the
    /// backup dialog's field beside it.
    ///
    /// `finish_change_password` re-acquires the vault file lock, so this test
    /// gets a vault directory of its own.
    #[test]
    fn a_deferred_lock_over_a_failed_password_change_reports_the_change() {
        let dir = crate::platform::redirect_vault_dir("deferred_lock_change_failure");
        let ctx = crate::app::test_context();
        let (mut app, tx) = app_with_a_job_out(
            &ctx,
            crate::jobs::Kind::ChangePassword,
            ActiveDialog::ChangePassword,
        );
        "Passwords do not match.".clone_into(&mut app.backup_pw_error);

        app.request_lock(true);
        tx.send(crate::jobs::Outcome::ChangePassword(Err(
            crate::vault::error::UnlockFailure::Auth,
        )))
        .unwrap();
        app.poll_pending_job(&ctx);

        assert_eq!(app.screen, AppScreen::Lock);
        assert_eq!(
            app.lock_error,
            "The vault was locked. The operation it waited for did not complete: \
             Wrong current password."
        );
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    /// With no job out, locking by hand is the teardown, immediately — as it
    /// always was.
    #[test]
    fn locking_by_hand_with_no_job_out_locks_at_once() {
        let ctx = crate::app::test_context();
        let mut app = App::with_context(&ctx, None);
        app.vault = Some(crate::notes::model::VaultPayload::new(0));
        app.screen = AppScreen::Main;

        app.request_lock(true);

        assert!(app.vault.is_none());
        assert_eq!(app.screen, AppScreen::Lock);
    }

    /// `PRIV-01`: the crash wipe leaves nothing of the open vault in the
    /// application — the payload, every buffer `zeroize_secrets` lists, and
    /// the decrypted state a dialog or a job is holding — and is what the panic
    /// hook runs on the registered `App` before the process aborts.
    ///
    /// Called through the trait directly: the process-wide registration is
    /// shared by every test running in parallel, and `crash_guard`'s own tests
    /// cover the route from the hook to this method.
    #[test]
    fn the_crash_wipe_clears_the_vault_and_every_secret_buffer() {
        use crate::security::crash_guard::CrashWipe;
        const MARKER: &str = "PRIV-01 marker 7f3c";
        let ctx = crate::app::test_context();
        let mut app = app_with_note(&ctx, "Note", MARKER);
        MARKER.clone_into(&mut app.edit_buffer);
        MARKER.clone_into(&mut app.password_input);
        MARKER.clone_into(&mut app.search_query);
        app.restore_payload = Some(crate::notes::model::VaultPayload::new(0));
        app.restore_tpm_supplement = Some(zeroize::Zeroizing::new([9u8; 32]));
        let mut note = crate::notes::model::VaultPayload::new(0);
        note.add_note([2u8; 16], "Imported", MARKER, 0).unwrap();
        app.secure_import_note = note.notes.pop();
        let (_tx, rx) = std::sync::mpsc::channel::<crate::jobs::Outcome>();
        app.pending = Some(crate::jobs::Pending::for_test(
            crate::jobs::Kind::Backup,
            rx,
        ));

        app.wipe_for_crash();

        assert!(
            app.vault.is_none(),
            "the open vault survived the crash wipe"
        );
        assert!(app.session_key.is_none());
        assert!(app.edit_buffer.is_empty());
        assert!(app.password_input.is_empty());
        assert!(app.search_query.is_empty());
        assert!(app.restore_payload.is_none());
        assert!(app.restore_tpm_supplement.is_none());
        assert!(app.secure_import_note.is_none());
        assert!(
            app.pending.is_none(),
            "a job's outcome channel survived the crash wipe"
        );
    }

    /// Locking resets every transient dialog field, the new ones included.
    ///
    /// The safety-copy path is the awkward one: the restore that opens that
    /// dialog locks the vault first, so the field is set *after* `lock()` — this
    /// pins that `lock()` is still the thing that clears it, rather than the
    /// dialog being allowed to survive a lock by accident.
    #[test]
    fn locking_clears_the_transient_dialog_state() {
        let ctx = crate::app::test_context();
        let mut app = App::with_context(&ctx, None);
        app.vault = Some(crate::notes::model::VaultPayload::new(0));
        app.screen = AppScreen::Main;
        app.restore_safety_path = Some(std::path::PathBuf::from("/tmp/vault-safety-x.agamemlock"));
        app.leftover_files = Some(vec![std::path::PathBuf::from(
            "/tmp/vault-safety-x.agamemlock",
        )]);
        app.secure_import_message_id = Some([7u8; 16]);
        app.active_dialog = ActiveDialog::RestoreSafetyCopy;

        app.lock();

        assert!(app.restore_safety_path.is_none());
        assert!(app.leftover_files.is_none());
        assert!(app.secure_import_message_id.is_none());
        assert_eq!(app.active_dialog, ActiveDialog::None);
    }

    // ── Auto-lock: a fixed countdown, not an inactivity timer ───────────────

    /// Typing into the editor for a whole frame must not put time back on the
    /// auto-lock clock. This is the behaviour the fixed countdown exists to
    /// guarantee, and the one an inactivity timer got wrong: a session held open
    /// by a hand on the keyboard is exactly the session an attacker at an
    /// unattended machine is in.
    #[test]
    fn user_input_does_not_extend_the_auto_lock_countdown() {
        let ctx = crate::app::test_context();
        let mut app = app_with_note(&ctx, "Note", "body");
        app.autolock = AutoLockTimer::new_with_minutes(60);
        let before = app.autolock.time_until_lock();

        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, WIN);
        for _ in 0..3 {
            let input = egui::RawInput {
                screen_rect: Some(screen),
                events: vec![egui::Event::Text("x".to_owned())],
                ..Default::default()
            };
            let _ = crate::app::settled(
                ctx.run_ui(input, |ui| crate::ui::main_window::show(ui, &mut app)),
            );
        }

        assert!(
            app.autolock.time_until_lock() <= before,
            "the countdown grew while the user was typing"
        );
        // …and the vault is still open: a 60-minute countdown has not run out.
        assert_eq!(app.screen, AppScreen::Main);
    }

    /// An elapsed countdown seals the vault with no input at all — the whole
    /// reason `update` asks for a repaint once a second while it is open.
    #[test]
    fn an_elapsed_countdown_locks_the_vault_on_an_idle_frame() {
        let ctx = crate::app::test_context();
        let mut app = app_with_note(&ctx, "Note", "body");
        // Not in edit mode, so there is nothing pending and nothing is written:
        // the lock is the only thing under test here.
        assert!(!app.has_unsaved_changes());
        app.autolock = AutoLockTimer::new_with_minutes(0);

        assert!(app.autolock.should_lock());
        assert!(
            app.lock_if_countdown_elapsed(),
            "the vault should have locked"
        );

        assert_eq!(app.screen, AppScreen::Lock);
        assert!(app.vault.is_none(), "the vault payload must be gone");
    }

    // ── Switching notes with an edit in flight ──────────────────────────────

    /// Two notes in a vault, the first one selected and rendered ready.
    fn app_with_two_notes(ctx: &egui::Context) -> App {
        let mut app = App::with_context(ctx, None);
        let mut vault = crate::notes::model::VaultPayload::new(0);
        vault.add_note([1u8; 16], "First", "one", 0).unwrap();
        vault.add_note([2u8; 16], "Second", "two", 0).unwrap();
        app.selected_note_id = Some([1u8; 16]);
        app.vault = Some(vault);
        app.screen = AppScreen::Main;
        app
    }

    /// BUG FIX: clicking another note while editing used to overwrite the edit
    /// buffer on the spot, discarding unsaved work with nothing on screen to
    /// say so. The switch now stops and asks.
    #[test]
    fn switching_notes_with_an_unsaved_body_asks_first() {
        let ctx = crate::app::test_context();
        let mut app = app_with_two_notes(&ctx);
        crate::ui::main_window::cmd_edit(&mut app);
        app.edit_buffer.push_str(" and more");
        assert!(app.has_unsaved_changes());

        assert!(!crate::ui::main_window::switch_to_note(&mut app, [2u8; 16]));
        assert_eq!(
            app.active_dialog,
            ActiveDialog::UnsavedChangesConfirm {
                pending_note_id: [2u8; 16]
            }
        );
        // Nothing moved and nothing was lost.
        assert_eq!(app.selected_note_id, Some([1u8; 16]));
        assert_eq!(app.edit_buffer, "one and more");
        assert!(app.edit_mode);
    }

    /// The titlebar is editable in edit mode, so a pending rename is unsaved
    /// work too — the same guard has to catch it.
    #[test]
    fn switching_notes_with_an_unsaved_title_asks_first() {
        let ctx = crate::app::test_context();
        let mut app = app_with_two_notes(&ctx);
        crate::ui::main_window::cmd_edit(&mut app);
        app.edit_title_buffer = "Renamed".to_owned();
        assert!(app.has_unsaved_changes());

        assert!(!crate::ui::main_window::switch_to_note(&mut app, [2u8; 16]));
        assert_eq!(app.selected_note_id, Some([1u8; 16]));
    }

    /// With nothing pending, the click still switches straight away — the
    /// dialog is a guard, not a toll booth.
    #[test]
    fn switching_notes_without_changes_happens_immediately() {
        let ctx = crate::app::test_context();
        let mut app = app_with_two_notes(&ctx);
        crate::ui::main_window::cmd_edit(&mut app);
        assert!(!app.has_unsaved_changes());

        assert!(crate::ui::main_window::switch_to_note(&mut app, [2u8; 16]));
        assert_eq!(app.active_dialog, ActiveDialog::None);
        assert_eq!(app.selected_note_id, Some([2u8; 16]));
        // Switching always leaves edit mode and reloads both buffers.
        assert!(!app.edit_mode);
        assert_eq!(app.edit_buffer, "two");
        assert_eq!(app.edit_title_buffer, "Second");
    }

    /// Re-selecting the note already open is not a switch, so it never asks —
    /// which is what keeps a stray click on the current row from throwing a
    /// modal at the user mid-edit.
    #[test]
    fn reselecting_the_open_note_never_asks() {
        let ctx = crate::app::test_context();
        let mut app = app_with_two_notes(&ctx);
        crate::ui::main_window::cmd_edit(&mut app);
        app.edit_buffer.push_str(" and more");

        assert!(crate::ui::main_window::switch_to_note(&mut app, [1u8; 16]));
        assert_eq!(app.active_dialog, ActiveDialog::None);
        assert!(app.edit_mode);
        assert_eq!(app.edit_buffer, "one and more");
    }

    /// A security notice and the auto-lock countdown share the status bar, and
    /// the bar has a fixed height: if they stack instead of sitting side by
    /// side, the second one is pushed out of the window.
    #[test]
    fn the_status_bar_holds_a_notice_and_the_countdown_at_once() {
        let ctx = crate::app::test_context();
        let mut app = App::with_context(&ctx, None);
        let mut vault = crate::notes::model::VaultPayload::new(0);
        vault.add_note([1u8; 16], "Note", "content", 0).unwrap();
        app.selected_note_id = Some(vault.notes[0].id);
        app.vault = Some(vault);
        app.screen = AppScreen::Main;
        // The longest notice the application shows, at the height it reserves
        // for one — the case the old stacked layout clipped.
        app.set_status_for(crate::i18n::t().note_deleted_notice, SECURITY_NOTICE_SECS);

        let used = used_rect_of(&mut app, crate::ui::main_window::show);
        assert!(
            used.height() <= WIN.y,
            "the main window with a security notice needs {} px of the {} available",
            used.height(),
            WIN.y
        );
        assert!(
            used.width() <= WIN.x,
            "the main window with a security notice is {} px wide",
            used.width()
        );
    }

    /// Builds a main-window `App` holding one note, ready to render.
    fn app_with_note(ctx: &egui::Context, title: &str, content: &str) -> App {
        let mut app = App::with_context(ctx, None);
        let mut vault = crate::notes::model::VaultPayload::new(0);
        vault.add_note([1u8; 16], title, content, 0).unwrap();
        app.selected_note_id = Some(vault.notes[0].id);
        app.vault = Some(vault);
        app.screen = AppScreen::Main;
        app
    }

    /// Every piece of text one frame of the main window paints, as
    /// `(text, rect the user actually sees after clipping)`.
    ///
    /// The clip rectangle is the half of this that matters: a galley whose own
    /// bounds run off a panel is not a bug if the clip stops it, and one that
    /// paints where it should not is invisible in the geometry until the two
    /// are intersected.
    fn painted_text(ctx: &egui::Context, app: &mut App) -> Vec<(String, egui::Rect)> {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, WIN)),
            ..Default::default()
        };
        // Two frames: the first settles the scroll areas, the second is the
        // steady state that gets measured.
        let _ = crate::app::settled(
            ctx.run_ui(input.clone(), |ui| crate::ui::main_window::show(ui, app)),
        );
        let out =
            crate::app::settled(ctx.run_ui(input, |ui| crate::ui::main_window::show(ui, app)));

        out.shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::epaint::Shape::Text(text) if !text.galley.is_empty() => Some((
                    text.galley.text().to_owned(),
                    clipped
                        .shape
                        .visual_bounding_rect()
                        .intersect(clipped.clip_rect),
                )),
                _ => None,
            })
            .collect()
    }

    /// The note titlebar is a slim bar, and the editor starts directly under it.
    ///
    /// BUG FIX: the bar was laid out with a bare
    /// `with_layout(left_to_right(Align::Center), ..)`, which egui expands to
    /// the full height of whatever is available — all 342 px of the editor
    /// panel. The note content was pushed to the bottom of the window with a
    /// slab of panel grey above it. Measured on the painted text rather than on
    /// the constants, because the constants were never the thing that was
    /// wrong.
    #[test]
    fn the_editor_starts_directly_under_the_note_titlebar() {
        let ctx = crate::app::test_context();
        let mut app = app_with_note(&ctx, "Note one", "the note body");
        let painted = painted_text(&ctx, &mut app);

        let title = painted
            .iter()
            .find(|(text, rect)| text == "Note one" && rect.left() > LEFT_PANEL_W)
            .map(|(_, rect)| *rect)
            .expect("the note titlebar painted no title");
        let body = painted
            .iter()
            .find(|(text, _)| text == "the note body")
            .map(|(_, rect)| *rect)
            .expect("the editor painted no note content");

        // The titlebar sits in the top bar's shadow, not half-way down the panel.
        assert!(
            title.top() < TOPBAR_H + TITLEBAR_TOP_SLACK,
            "the note titlebar is painted at y = {}, {} px below the top of the \
             editor panel",
            title.top(),
            title.top() - TOPBAR_H
        );
        // And the note itself begins just under it.
        assert!(
            body.top() < title.bottom() + TITLEBAR_TOP_SLACK,
            "the note content starts at y = {} with the titlebar ending at {}",
            body.top(),
            title.bottom()
        );
    }

    /// How far below the top of the editor panel the titlebar, and then the
    /// note under it, may begin. The bar measures 26 px including its separator
    /// and the spacing around it; 30 leaves a little room without letting a
    /// regression through.
    const TITLEBAR_TOP_SLACK: f32 = 30.0;

    /// Clicking the editor has to put the caret in it and typing has to reach
    /// the buffer.
    ///
    /// BUG FIX: `note_editor` opened by narrowing the `Ui`'s clip rectangle to
    /// its max rect, and egui intersects a widget's interaction rectangle with
    /// that clip. Once the titlebar above had eaten the panel the max rect was
    /// zero-height, so the `TextEdit` was drawn — [Save] even showed green —
    /// but no click could reach it and no keystroke landed. A layout assertion
    /// would not have caught this; only pressing a key does.
    #[test]
    fn clicking_the_editor_places_the_caret_and_accepts_typing() {
        let ctx = crate::app::test_context();
        let mut app = app_with_note(&ctx, "Note one", "hello");
        app.edit_mode = true;

        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, WIN);
        let frame = |app: &mut App, events: Vec<egui::Event>| {
            let input = egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            };
            let _ =
                crate::app::settled(ctx.run_ui(input, |ui| crate::ui::main_window::show(ui, app)));
        };

        frame(&mut app, Vec::new());
        frame(&mut app, Vec::new());

        // A point well inside the editor panel, below the titlebar and above
        // the character counter.
        let pos = egui::pos2(300.0, 200.0);
        let button = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::default(),
        };
        frame(
            &mut app,
            vec![egui::Event::PointerMoved(pos), button(true), button(false)],
        );
        frame(&mut app, vec![egui::Event::Text("X".to_owned())]);

        assert!(
            app.edit_buffer.contains('X'),
            "typing after a click in the editor left the buffer as {:?}",
            app.edit_buffer
        );
    }

    /// No text drawn in the left panel may cross into the editor panel.
    ///
    /// A note title is capped at 20 characters, not at a width, so a title of
    /// twenty wide glyphs is longer than any row can show. What the row
    /// guarantees is that the painter clips it at the row's own edge instead of
    /// running it over the divider and into the editor.
    #[test]
    fn no_left_panel_text_crosses_the_divider() {
        let ctx = crate::app::test_context();
        let mut app = app_with_note(&ctx, "MMMMMMMMMMMMMMMMMMMM", "body");
        app.search_visible = true;
        let painted = painted_text(&ctx, &mut app);

        // Only the band between the top bar and the status bar: those two span
        // the window by design.
        let band = TOPBAR_H..(WIN.y - STATUS_BAR_OUTER_H);
        for (text, rect) in painted {
            if !band.contains(&rect.top()) || rect.left() >= LEFT_PANEL_W {
                continue;
            }
            assert!(
                rect.right() <= LEFT_PANEL_W,
                "{text:?} starts in the left panel and is painted out to \
                 x = {}, past the {LEFT_PANEL_W} px divider",
                rect.right()
            );
        }
    }

    /// The body of the method whose signature contains `signature`, by lines.
    ///
    /// **Why by lines, and why this is not a raw `split_once`.** Every source
    /// scanner in this repository reads a file that may be checked out with
    /// **CRLF** endings: `.gitattributes` disables end-of-line translation for
    /// `vendor/` only, so `src/` takes Git's default and a Windows checkout has
    /// `\r\n` everywhere. A needle like `"\n    }\n"` can never match that text —
    /// the `}` is followed by `\r`, not `\n` — so a scanner written with one
    /// finds no end to the function, `expect`s, and fails on `windows-latest`
    /// while passing here. (A needle *ending* in `}` matches either way, which
    /// is why the older scanners in this tree survive it; that is luck, not
    /// design.) `str::lines()` strips `\r\n` and `\n` alike, which is the
    /// convention `release.rs` already states and pins.
    ///
    /// The closing brace is matched at **method indentation**, four spaces, so a
    /// nested block's `        }` does not end the search early.
    fn body_of_method(source: &str, signature: &str) -> String {
        let lines: Vec<&str> = source.lines().collect();
        let start = lines
            .iter()
            .position(|line| line.contains(signature))
            .unwrap_or_else(|| panic!("{signature} must exist"));
        let len = lines[start + 1..]
            .iter()
            .position(|line| *line == "    }")
            .unwrap_or_else(|| panic!("{signature} must end"));
        lines[start + 1..start + 1 + len].join("\n")
    }

    // ── `M-04` / `R-03` option B: one persistent-indicator mechanism ─────────

    /// Drives the capture watch to the point where the exclusion counts as
    /// missing, through the production wiring.
    ///
    /// `note_capture_exclusion` rather than `sync_capture_protection`: the
    /// latter asks the platform, and off Windows the platform says the
    /// exclusion is in effect unless a test sets
    /// `screenshot::REFUSE_FOR_TEST`. See that function for the split.
    fn until_capture_is_reported_missing(app: &mut App) {
        for _ in 0..crate::security::screenshot::FRAMES_BEFORE_WARNING {
            app.note_capture_exclusion(false);
        }
    }

    /// **One mechanism, two consumers.** `M-04` option B and `R-03` option B
    /// are served by the same [`Indicator`] machinery, not by two systems that
    /// happen to draw in the same bar.
    ///
    /// Asserted the only way that is worth anything: each condition is raised
    /// through its own, unrelated production path — a screen-capture exclusion
    /// that will not take, and a save that reached no disk — and then both are
    /// read back through the *same* three functions
    /// ([`App::indicator_holds`], [`App::indicators`],
    /// [`App::indicator_text`]) and appear in the *same* rendered line. Two
    /// independent indicator systems would pass neither of the last two
    /// assertions.
    #[test]
    fn one_indicator_mechanism_serves_both_the_missing_exclusion_and_the_missing_write() {
        let ctx = test_context();
        let mut app = App::with_context(&ctx, None);

        assert!(
            app.indicator_text().is_none(),
            "a fresh session must have nothing to indicate: {:?}",
            app.indicator_text()
        );

        // Consumer one: `M-04`.
        until_capture_is_reported_missing(&mut app);
        assert!(app.indicator_holds(Indicator::CaptureNotExcluded));
        assert!(!app.indicator_holds(Indicator::NotSavedToDisk));

        // Consumer two: `R-03` option B, reading the flag `R-01` introduced.
        app.unsaved_on_disk = true;
        assert!(app.indicator_holds(Indicator::NotSavedToDisk));

        // Both, through the one iterator and the one line.
        let active: Vec<Indicator> = app.indicators().collect();
        assert_eq!(
            active,
            vec![Indicator::NotSavedToDisk, Indicator::CaptureNotExcluded],
            "both consumers must come out of the one mechanism, in ALL's order"
        );
        let line = app.indicator_text().expect("a line with two conditions up");
        for which in Indicator::ALL {
            assert!(
                line.contains(which.text()),
                "{which:?} is not on the one indicator line: {line:?}"
            );
        }
    }

    /// An indicator is cleared by a **state change**, never by the clock.
    ///
    /// This is the whole of `R-03` option B and half of `M-04` option B: the
    /// mechanism beside it — `status_message` plus `status_message_secs` — is
    /// timer-only, and a deadline is the wrong shape for "your work is not on
    /// disk". The test runs the status expiry that clears a toast and asserts
    /// that it leaves both indicators exactly where they were.
    #[test]
    fn no_amount_of_time_clears_an_indicator() {
        let ctx = test_context();
        let mut app = App::with_context(&ctx, None);
        until_capture_is_reported_missing(&mut app);
        app.unsaved_on_disk = true;

        // A toast with no time left on it, beside them.
        app.set_status_for("gone in a moment", 0.0);
        app.clear_status_if_expired();
        assert!(
            app.status_message.is_empty(),
            "the timer-based status must still expire: {}",
            app.status_message
        );

        // …and the conditions are untouched.
        assert!(app.indicator_holds(Indicator::NotSavedToDisk));
        assert!(app.indicator_holds(Indicator::CaptureNotExcluded));
        assert!(app.indicator_text().is_some());
    }

    /// The warning is said once; the indicator stays for as long as the
    /// condition does.
    ///
    /// The two halves of `M-04` option B have different lifetimes on purpose,
    /// and this is where that is pinned at the application level: a sentence
    /// repeated every two seconds is the flicker the finding is about, and an
    /// indicator that expired would be the silence it is about.
    #[test]
    fn the_capture_warning_is_said_once_and_the_indicator_does_not_flicker() {
        let ctx = test_context();
        let mut app = App::with_context(&ctx, None);

        until_capture_is_reported_missing(&mut app);
        assert_eq!(
            app.status_message,
            crate::security::screenshot::CAPTURE_WARNING,
            "the threshold frame must say it"
        );
        assert!(
            (app.status_message_secs - SECURITY_NOTICE_SECS).abs() < f32::EPSILON,
            "the warning must be readable for as long as the other security \
             notices: {}",
            app.status_message_secs
        );

        // The sentence is allowed to expire. Thousands of further failing
        // frames must not bring it back, and must not interrupt the indicator
        // for even one of them.
        app.set_status_for(String::new(), 0.0);
        app.clear_status_if_expired();
        for frame in 0..crate::security::screenshot::FRAMES_BEFORE_WARNING * 20 {
            app.note_capture_exclusion(false);
            assert!(
                app.status_message.is_empty(),
                "the warning came back on frame {frame}: {}",
                app.status_message
            );
            assert!(
                app.indicator_holds(Indicator::CaptureNotExcluded),
                "the indicator blinked on frame {frame}"
            );
        }
    }

    // ── `REL-04`: optional protection, applied and released by the vault ──
    //
    // Off Windows only: there `set_screenshot_protection` stands in for the
    // platform (it accepts, or refuses under `REFUSE_FOR_TEST`), so the state
    // machine is what is tested. A Windows unit test has no native window,
    // so the real call always answers "refused" there; the platform half is
    // a manual check on Windows (ARCHITECTURE.md §15).

    /// One pass as `eframe::App` runs it, as far as capture goes: the sync at
    /// the start of `logic`, the screens, and the sync at the end of `ui`,
    /// before the frame is presented. `between` runs inside the pass, where a
    /// job outcome would land.
    ///
    /// Returns whether the pass asked for another frame at once.
    #[cfg(not(target_os = "windows"))]
    fn capture_pass(ctx: &egui::Context, app: &mut App, between: impl FnOnce(&mut App)) -> bool {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(599.0, 414.0),
            )),
            ..Default::default()
        };
        app.sync_capture_protection(ctx);
        between(app);
        let out = ctx.run_ui(input, |ui| {
            app.show_current_screen(ui);
            app.sync_capture_protection(ui.ctx());
        });
        let again = out
            .viewport_output
            .get(&egui::ViewportId::ROOT)
            .is_some_and(|v| v.repaint_delay.is_zero());
        let _ = settled(out);
        again
    }

    /// Makes the platform refuse the exclusion for as long as it lives, as a
    /// remote desktop session or some drivers do.
    #[cfg(not(target_os = "windows"))]
    struct CaptureRefused;

    #[cfg(not(target_os = "windows"))]
    impl CaptureRefused {
        fn new() -> Self {
            crate::security::screenshot::REFUSE_FOR_TEST.with(|r| r.set(true));
            Self
        }
    }

    #[cfg(not(target_os = "windows"))]
    impl Drop for CaptureRefused {
        fn drop(&mut self) {
            crate::security::screenshot::REFUSE_FOR_TEST.with(|r| r.set(false));
        }
    }

    #[cfg(not(target_os = "windows"))]
    fn vault_with_capture(on: bool) -> crate::notes::model::VaultPayload {
        let mut vault = crate::notes::model::VaultPayload::new(0);
        vault
            .add_note([1u8; 16], "Note", "content", 0)
            .expect("a note");
        vault.screen_capture_protection = on;
        vault
    }

    /// `REL-04`: a vault opened with protection on is excluded from capture in
    /// the very pass that first paints it — the sync at the end of `ui` runs
    /// before the frame is presented — and nothing is excluded before that,
    /// on the lock screen.
    #[test]
    #[cfg(not(target_os = "windows"))]
    fn protection_is_applied_before_the_first_frame_that_shows_the_vault() {
        let ctx = test_context();
        let mut app = App::with_context(&ctx, None);
        capture_pass(&ctx, &mut app, |_| {});
        assert_eq!(app.screen, AppScreen::Lock);
        assert_eq!(
            app.capture_affinity,
            CaptureAffinity::Normal,
            "the lock screen is excluded from capture with no vault open"
        );

        capture_pass(&ctx, &mut app, |app| {
            let vault = vault_with_capture(true);
            app.selected_note_id = Some(vault.notes[0].id);
            app.vault = Some(vault);
            app.screen = AppScreen::Main;
        });
        assert_eq!(
            app.capture_affinity,
            CaptureAffinity::Excluded,
            "the first frame showing the vault was presented unprotected"
        );
    }

    /// `REL-04`: a vault with protection off is never excluded, open or not.
    ///
    /// Changed intentionally for `N3` (2026-12-15): this used to open
    /// `VaultPayload::new` as "a new vault — protection off". A new vault now
    /// starts with it on, so the vault here is one the owner turned off.
    #[test]
    #[cfg(not(target_os = "windows"))]
    fn a_vault_with_protection_off_is_never_excluded() {
        let ctx = test_context();
        let mut app = App::with_context(&ctx, None);
        app.vault = Some(vault_with_capture(false));
        app.screen = AppScreen::Main;
        assert!(!app.capture_protection_wanted());
        for _ in 0..5 {
            capture_pass(&ctx, &mut app, |_| {});
            assert_eq!(app.capture_affinity, CaptureAffinity::Normal);
        }
    }

    /// `N3` (2026-12-15): a new vault — `VaultPayload::new`, exactly what
    /// Create new vault writes — asks for protection with nothing set, and is
    /// excluded in the very pass that first shows it, with the create screen
    /// before it left capturable.
    #[test]
    #[cfg(not(target_os = "windows"))]
    fn a_new_vault_is_excluded_from_its_first_frame() {
        let ctx = test_context();
        let mut app = App::with_context(&ctx, None);
        app.lock_create_mode = true;
        capture_pass(&ctx, &mut app, |_| {});
        assert_eq!(
            app.capture_affinity,
            CaptureAffinity::Normal,
            "the create screen is excluded from capture"
        );

        capture_pass(&ctx, &mut app, |app| {
            app.lock_create_mode = false;
            app.vault = Some(crate::notes::model::VaultPayload::new(0));
            app.screen = AppScreen::Main;
        });
        assert!(app.capture_protection_wanted(), "a new vault asks for none");
        assert_eq!(
            app.capture_affinity,
            CaptureAffinity::Excluded,
            "the first frame showing a new vault was presented unprotected"
        );
    }

    /// `N3`: when Windows refuses the exclusion for a new vault — remote
    /// desktop, some virtual machines — the vault stays open and the user gets
    /// the existing one-time notice and the persistent indicator, exactly as
    /// for any vault with protection on (`M-04`).
    #[test]
    #[cfg(not(target_os = "windows"))]
    fn a_new_vault_that_windows_refuses_still_opens_and_says_so() {
        let _refused = CaptureRefused::new();
        let ctx = test_context();
        let mut app = App::with_context(&ctx, None);
        let mut vault = crate::notes::model::VaultPayload::new(0);
        vault
            .add_note([1u8; 16], "Note", "content", 0)
            .expect("a note");
        app.selected_note_id = Some(vault.notes[0].id);
        app.vault = Some(vault);
        app.screen = AppScreen::Main;
        for _ in 0..crate::security::screenshot::FRAMES_BEFORE_WARNING + 2 {
            capture_pass(&ctx, &mut app, |_| {});
        }
        assert_eq!(app.screen, AppScreen::Main, "the refusal shut the vault");
        assert!(app.vault.is_some());
        assert!(app.indicator_holds(Indicator::CaptureNotExcluded));
        assert_eq!(
            app.status_message,
            crate::i18n::core_message(crate::security::screenshot::CAPTURE_WARNING)
        );
        // Said once: cleared, and a further run of refused frames says nothing.
        app.status_message.clear();
        for _ in 0..crate::security::screenshot::FRAMES_BEFORE_WARNING + 2 {
            capture_pass(&ctx, &mut app, |_| {});
        }
        assert!(app.status_message.is_empty(), "{}", app.status_message);
        assert!(app.indicator_holds(Indicator::CaptureNotExcluded));
    }

    /// `REL-04`: turning protection off, or locking, keeps the exclusion for
    /// [`CAPTURE_RELEASE_FRAMES`] more painted frames — the frame already on
    /// its way to the screen still holds the vault — and then lets it go, so
    /// nothing flickers and nothing from the vault is captured on the way
    /// out. The lock screen ends unprotected: no open vault, no protection.
    #[test]
    #[cfg(not(target_os = "windows"))]
    fn protection_is_released_only_after_the_release_frames() {
        for (what, change) in [
            (
                "turned off",
                (|app: &mut App| {
                    app.vault.as_mut().unwrap().screen_capture_protection = false;
                }) as fn(&mut App),
            ),
            ("locked", |app: &mut App| app.lock()),
        ] {
            let ctx = test_context();
            let mut app = App::with_context(&ctx, None);
            app.vault = Some(vault_with_capture(true));
            app.screen = AppScreen::Main;
            capture_pass(&ctx, &mut app, |_| {});
            assert_eq!(app.capture_affinity, CaptureAffinity::Excluded, "{what}");

            // The pass that makes the change, then the ones after it: all
            // still excluded until CAPTURE_RELEASE_FRAMES have been painted.
            capture_pass(&ctx, &mut app, change);
            for held in 0..CAPTURE_RELEASE_FRAMES {
                assert_eq!(
                    app.capture_affinity,
                    CaptureAffinity::Excluded,
                    "{what}: released after {held} painted frame(s)"
                );
                capture_pass(&ctx, &mut app, |_| {});
            }
            assert_eq!(
                app.capture_affinity,
                CaptureAffinity::Normal,
                "{what}: still excluded after the release frames"
            );
            assert!(app.capture_release_at.is_none(), "{what}");
        }
    }

    /// `REL-04`: the status-bar warning and indicator mean "protection is on
    /// and Windows refused it" — never "protection is off".
    #[test]
    #[cfg(not(target_os = "windows"))]
    fn the_capture_warning_appears_only_when_protection_is_on_and_refused() {
        let _refused = CaptureRefused::new();
        let passes = crate::security::screenshot::FRAMES_BEFORE_WARNING + 2;

        // Off and refused: nothing to warn about.
        let ctx = test_context();
        let mut app = App::with_context(&ctx, None);
        app.vault = Some(vault_with_capture(false));
        app.screen = AppScreen::Main;
        for _ in 0..passes {
            capture_pass(&ctx, &mut app, |_| {});
        }
        assert!(!app.indicator_holds(Indicator::CaptureNotExcluded));
        assert!(app.status_message.is_empty(), "{}", app.status_message);

        // On and refused: said once, and the indicator stays.
        app.vault.as_mut().unwrap().screen_capture_protection = true;
        for _ in 0..passes {
            capture_pass(&ctx, &mut app, |_| {});
        }
        assert!(app.indicator_holds(Indicator::CaptureNotExcluded));
        assert_eq!(
            app.status_message,
            crate::i18n::core_message(crate::security::screenshot::CAPTURE_WARNING)
        );

        // Turned off again: the indicator goes out with the wish.
        app.vault.as_mut().unwrap().screen_capture_protection = false;
        capture_pass(&ctx, &mut app, |_| {});
        assert!(!app.indicator_holds(Indicator::CaptureNotExcluded));
    }

    /// `BUG-36`: a user who opens the vault and touches nothing is told as well.
    ///
    /// The frames are run as the integration runs them for an idle window: the
    /// next one only if the last one asked for it. The window must not go to
    /// rest on a frame painted without the indicator, and must go to rest once
    /// it is up — nothing is gained by repainting after that. The same in the
    /// other direction, when Windows accepts the exclusion after all.
    #[test]
    #[cfg(not(target_os = "windows"))]
    fn an_idle_window_is_told_that_capture_is_not_blocked() {
        /// Paints until no frame is asked for, and returns whether the last one
        /// was painted with the indicator up.
        fn until_idle(ctx: &egui::Context, app: &mut App) -> bool {
            for _ in 0..crate::security::screenshot::FRAMES_BEFORE_WARNING + 10 {
                let up = app.indicator_holds(Indicator::CaptureNotExcluded);
                if !capture_pass(ctx, app, |_| {}) {
                    return up;
                }
            }
            panic!("the window never went idle");
        }

        let refused = CaptureRefused::new();
        let ctx = test_context();
        let mut app = App::with_context(&ctx, None);
        assert!(!until_idle(&ctx, &mut app), "the lock screen warned");

        app.vault = Some(vault_with_capture(true));
        app.screen = AppScreen::Main;
        assert!(
            until_idle(&ctx, &mut app),
            "the window went to rest without saying that it can be captured"
        );
        assert_eq!(
            app.status_message,
            crate::i18n::core_message(crate::security::screenshot::CAPTURE_WARNING)
        );

        drop(refused);
        assert!(
            !until_idle(&ctx, &mut app),
            "the window went to rest on a frame with an indicator that is over"
        );
        assert_eq!(app.capture_affinity, CaptureAffinity::Excluded);
    }

    /// Fail-open: with the exclusion reported missing, the vault is still on
    /// screen.
    ///
    /// `M-04` option C — refusing to open a vault a display will not protect —
    /// was rejected, and this is that rejection written where it can fail. The
    /// frame is rendered through the same `show_current_screen` every other
    /// screen test drives, and what is asserted is that it is still the main
    /// window and that the notes are still reachable.
    #[test]
    fn a_missing_capture_exclusion_does_not_keep_the_vault_shut() {
        let ctx = test_context();
        let mut app = App::with_context(&ctx, None);
        let mut vault = crate::notes::model::VaultPayload::new(0);
        vault
            .add_note([1u8; 16], "Note", "content", 0)
            .expect("a note");
        app.selected_note_id = Some(vault.notes[0].id);
        app.vault = Some(vault);
        app.screen = AppScreen::Main;

        until_capture_is_reported_missing(&mut app);
        assert!(app.indicator_holds(Indicator::CaptureNotExcluded));

        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(599.0, 414.0),
            )),
            ..Default::default()
        };
        let _ = settled(ctx.run_ui(input, |ui| app.show_current_screen(ui)));

        assert_eq!(
            app.screen,
            AppScreen::Main,
            "a display that refuses the affinity must not shut the vault"
        );
        assert!(app.vault.is_some(), "the vault was torn down");
    }

    /// Every [`Indicator`] has an arm of its own in [`App::indicator_holds`].
    ///
    /// The structural half of "one mechanism": the match is what makes a third
    /// condition a compile error until somebody has said what state answers it,
    /// and this is what makes a *merged* arm — `A | B => …` — fail too. A
    /// merged arm would be the point at which the next consumer's answer became
    /// a default instead of a decision, which is the same argument
    /// `jobs::Outcome::failed` carries.
    ///
    /// Read off the source, because there is no runtime signal for the shape of
    /// a match.
    #[test]
    fn every_indicator_is_answered_by_its_own_arm() {
        let body = body_of_method(include_str!("app.rs"), "fn indicator_holds");

        let mut arms = 0;
        for line in body.lines() {
            let trimmed = line.trim_start();
            if trimmed.starts_with("//") || !trimmed.starts_with("Indicator::") {
                continue;
            }
            assert!(
                !trimmed.contains('|'),
                "two indicators share an arm, which makes the next one's answer \
                 a default instead of a decision: {trimmed}"
            );
            arms += 1;
        }
        assert_eq!(
            arms,
            Indicator::ALL.len(),
            "indicator_holds has {arms} arms for {} indicators",
            Indicator::ALL.len()
        );
    }

    // ── `M-10`: the deferral is bounded, and only where it is safe ───────────

    /// A job that writes defers the auto-lock for as long as it takes, however
    /// far past the deadline the countdown is.
    ///
    /// **The hard guard, and it is the important half of `M-10`.** A lock
    /// landing in the middle of a vault being rewritten is the corruption §6.7
    /// and §7.3 are built to prevent, so an upper bound on *this* case would be
    /// a defect with a green test beside it. The countdown here is an hour past
    /// its deadline — two orders of magnitude beyond the bound — and the lock
    /// still waits.
    #[test]
    fn a_writing_job_defers_the_auto_lock_without_any_bound() {
        use crate::security::autolock::{AutoLockTimer, MAX_LOCK_DEFERRAL};

        for kind in [
            crate::jobs::Kind::Unlock,
            crate::jobs::Kind::CreateVault,
            crate::jobs::Kind::OpenBackup,
            crate::jobs::Kind::RestoreVault,
            crate::jobs::Kind::Backup,
            crate::jobs::Kind::ChangePassword,
            crate::jobs::Kind::EnableTpm,
            crate::jobs::Kind::DisableTpm,
        ] {
            assert!(kind.writes(), "{kind:?} is not a writing job any more");

            let ctx = test_context();
            let mut app = App::with_context(&ctx, None);
            app.vault = Some(crate::notes::model::VaultPayload::new(0));
            app.screen = AppScreen::Main;
            app.autolock = AutoLockTimer::overdue_for_test(MAX_LOCK_DEFERRAL * 120);

            let (_tx, rx) = std::sync::mpsc::channel::<crate::jobs::Outcome>();
            app.pending = Some(crate::jobs::Pending::for_test(kind, rx));

            assert!(
                !app.lock_if_countdown_elapsed(),
                "{kind:?} writes, and the auto-lock interrupted it"
            );
            assert!(app.pending.is_some(), "{kind:?}: the job was abandoned");
            assert!(app.vault.is_some(), "{kind:?}: the vault was torn down");
        }
    }

    /// The jobs that do not write defer the auto-lock up to the bound, and no
    /// further.
    ///
    /// Both halves, because either alone would be the wrong finding: inside the
    /// bound the lock still waits — a derivation that is about to finish should
    /// finish — and past it the vault is sealed, which is the whole of what
    /// `M-10` asked for.
    #[test]
    fn a_non_writing_job_defers_the_auto_lock_only_up_to_the_bound() {
        // The two capture jobs (`REL-04`) only verify the password — the
        // setting is saved on the UI thread afterwards — and are the only
        // non-writing kinds since `IMP-01` removed the import job.
        for kind in [
            crate::jobs::Kind::EnableCapture,
            crate::jobs::Kind::DisableCapture,
        ] {
            a_non_writing_job_defers_only_up_to_the_bound(kind);
        }
    }

    fn a_non_writing_job_defers_only_up_to_the_bound(kind: crate::jobs::Kind) {
        use crate::security::autolock::{AutoLockTimer, MAX_LOCK_DEFERRAL};

        assert!(!kind.writes(), "the bound now applies to a writing job");

        // Inside the bound: the job wins and the lock waits, as it always has.
        let ctx = test_context();
        let mut app = App::with_context(&ctx, None);
        app.vault = Some(crate::notes::model::VaultPayload::new(0));
        app.screen = AppScreen::Main;
        app.autolock = AutoLockTimer::overdue_for_test(MAX_LOCK_DEFERRAL / 2);
        let (_tx, rx) = std::sync::mpsc::channel::<crate::jobs::Outcome>();
        app.pending = Some(crate::jobs::Pending::for_test(kind, rx));
        assert!(
            !app.lock_if_countdown_elapsed(),
            "the lock did not wait for a job that had not yet reached the bound"
        );
        assert!(app.vault.is_some());

        // Past it: the vault is sealed and the job is let go.
        app.autolock = AutoLockTimer::overdue_for_test(MAX_LOCK_DEFERRAL * 2);
        assert!(
            app.lock_if_countdown_elapsed(),
            "the auto-lock was deferred past its bound by a job that writes \
             nothing"
        );
        assert!(app.vault.is_none(), "the vault was not sealed");
        assert!(
            app.pending.is_none(),
            "the abandoned job was left in the slot"
        );
        assert_eq!(app.screen, AppScreen::Lock);
    }

    /// The bound is measured from the countdown's deadline, not from the start
    /// of the job.
    ///
    /// Which is what makes it a bound on the thing the user chose: "a vault
    /// opened at 09:00 with a 15-minute timeout" may be open until 09:15:30 and
    /// no longer, whatever time the job started. Measured from the job instead,
    /// a long operation begun at 09:14 would push the ceiling to 09:14:30 —
    /// earlier — and one begun at 09:20 would never be reached at all.
    #[test]
    fn the_bound_is_measured_from_the_deadline_the_user_chose() {
        use crate::security::autolock::{AutoLockTimer, MAX_LOCK_DEFERRAL};

        let timer = AutoLockTimer::overdue_for_test(MAX_LOCK_DEFERRAL * 2);
        assert!(timer.should_lock());
        assert!(
            timer.overdue_by() >= MAX_LOCK_DEFERRAL,
            "a countdown twice the bound past its deadline does not read as \
             overdue by the bound"
        );

        // A countdown with time left is not overdue at all, so the bound can
        // never fire before the deadline it is measured from.
        let running = AutoLockTimer::new_with_minutes(15);
        assert_eq!(running.overdue_by(), std::time::Duration::ZERO);
        assert!(!running.should_lock());
    }

    /// The bound does not reach the lock a person asks for.
    ///
    /// `M-10` is about the auto-lock, and the deferral it names is the one that
    /// keeps a vault **on screen** past the timeout the user chose.
    /// `App::request_lock` has a different shape and a different exposure: the
    /// vault leaves the screen on the frame the user presses Lock, and what is
    /// left waiting is a teardown nobody is looking at. Bounding that would mean
    /// abandoning a job to no benefit, so it is deliberately unbounded — for
    /// every kind, including the one the countdown may abandon.
    #[test]
    fn a_lock_the_user_asked_for_is_not_bounded() {
        use crate::security::autolock::{AutoLockTimer, MAX_LOCK_DEFERRAL};

        let ctx = test_context();
        let mut app = App::with_context(&ctx, None);
        app.vault = Some(crate::notes::model::VaultPayload::new(0));
        app.screen = AppScreen::Main;
        app.autolock = AutoLockTimer::overdue_for_test(MAX_LOCK_DEFERRAL * 120);

        let (_tx, rx) = std::sync::mpsc::channel::<crate::jobs::Outcome>();
        app.pending = Some(crate::jobs::Pending::for_test(
            crate::jobs::Kind::EnableCapture,
            rx,
        ));

        app.request_lock(true);
        assert!(
            app.pending.is_some(),
            "the Lock button abandoned a job because the countdown was overdue"
        );
        assert_eq!(
            app.screen,
            AppScreen::Locking,
            "the vault must leave the screen at once, as it always has"
        );
    }

    // ── `M-16`: a Windows session lock seals the vault ───────────────────────

    /// `Win+L` locks the vault.
    ///
    /// The half of `M-16` that can be driven on this platform, and it is the
    /// half that decides the outcome: everything between the Win32 notification
    /// and the flag is Windows-only, and everything after the flag is this. The
    /// flag is set through the test-only door and the application is then run
    /// through the production routing.
    #[test]
    fn a_windows_session_lock_seals_the_vault() {
        let ctx = test_context();
        let mut app = App::with_context(&ctx, None);
        app.vault = Some(crate::notes::model::VaultPayload::new(0));
        app.screen = AppScreen::Main;

        // Nothing to act on yet.
        assert!(
            !app.lock_if_session_locked(),
            "the vault was locked with no session lock reported"
        );
        assert!(app.vault.is_some());

        crate::security::session_lock::signal_session_lock_for_test();
        assert!(app.lock_if_session_locked(), "Win+L did not lock the vault");
        assert!(app.vault.is_none(), "the vault survived the session lock");
        assert_eq!(app.screen, AppScreen::Lock);

        // One session lock locks once: the signal was spent, so the next frame
        // does not tear down a session that has only just been opened.
        assert!(
            !app.lock_if_session_locked(),
            "the session-lock signal survived being acted on"
        );
    }

    /// The auto-lock is unchanged by it: the trigger neither reads the
    /// countdown nor writes it.
    ///
    /// `M-16`'s acceptance criterion is two clauses and this is the second —
    /// "`Win+L` locks the vault; auto-lock is unchanged". A session lock is an
    /// event and the countdown is a ceiling, so the trigger must not consult
    /// `should_lock` (a `Win+L` must seal a vault that has fifty-nine minutes
    /// left) and must not restart it (that would hand an attacker a way to
    /// extend a session by locking the screen).
    ///
    /// The first half is behavioural; the second is read off the body, because
    /// `App::lock` legitimately starts a fresh timer as part of every teardown
    /// — so the state after a lock cannot distinguish a trigger that touched
    /// the countdown from one that did not, and the only honest place to look
    /// is the source.
    #[test]
    fn a_session_lock_leaves_the_autolock_alone() {
        let ctx = test_context();
        let mut app = App::with_context(&ctx, None);
        app.vault = Some(crate::notes::model::VaultPayload::new(0));
        app.screen = AppScreen::Main;
        app.autolock = crate::security::autolock::AutoLockTimer::new_with_minutes(60);
        assert!(!app.autolock.should_lock(), "the countdown must not be due");

        crate::security::session_lock::signal_session_lock_for_test();
        assert!(
            app.lock_if_session_locked(),
            "a countdown with an hour left must not keep Win+L from locking"
        );
        assert!(app.vault.is_none());

        // And the trigger itself says nothing about the countdown.
        let body = body_of_method(include_str!("app.rs"), "fn lock_if_session_locked");
        assert!(
            !body.contains("autolock"),
            "the session-lock trigger reads or writes the auto-lock countdown: \
             {body}"
        );
    }

    /// A job in flight is not interrupted: the vault leaves the screen at once
    /// and the teardown waits for the outcome.
    ///
    /// The rule §6.7 and §7.3 state, and the one `M-10` is held to from the
    /// other side — no operation that writes may be interrupted by a lock. A
    /// session lock takes the deferred route rather than the countdown's,
    /// because somebody has pressed `Win+L` and walked away: waiting with the
    /// vault on display is right for a timer firing on an idle window and wrong
    /// here.
    #[test]
    fn a_session_lock_with_a_job_out_defers_the_teardown_and_clears_the_screen() {
        let ctx = test_context();
        let mut app = App::with_context(&ctx, None);
        app.vault = Some(crate::notes::model::VaultPayload::new(0));
        app.screen = AppScreen::Main;

        let (_tx, rx) = std::sync::mpsc::channel::<crate::jobs::Outcome>();
        app.pending = Some(crate::jobs::Pending::for_test(
            crate::jobs::Kind::ChangePassword,
            rx,
        ));

        crate::security::session_lock::signal_session_lock_for_test();
        assert!(app.lock_if_session_locked());

        assert!(app.pending.is_some(), "the write was abandoned mid-flight");
        assert!(app.vault.is_some(), "the vault is not torn down yet");
        assert_eq!(
            app.screen,
            AppScreen::Locking,
            "the vault must leave the screen at once"
        );

        // …and it completes when the job is gone, through the one deferred
        // completion every other deferred lock uses.
        app.pending = None;
        app.poll_pending_job(&ctx);
        assert_eq!(app.screen, AppScreen::Lock);
        assert!(app.vault.is_none());
    }

    /// A session lock with nothing open spends the signal and does nothing.
    ///
    /// Otherwise the flag would sit set until the next unlock and seal it on
    /// the first frame — a vault that could not be opened at all after one
    /// `Win+L` on the lock screen.
    #[test]
    fn a_session_lock_on_the_lock_screen_is_spent_not_stored() {
        let ctx = test_context();
        let mut app = App::with_context(&ctx, None);
        assert!(app.vault.is_none());
        assert_eq!(app.screen, AppScreen::Lock);

        crate::security::session_lock::signal_session_lock_for_test();
        assert!(
            !app.lock_if_session_locked(),
            "there was nothing to lock, so nothing should be reported"
        );

        // Now a vault opens, and is not torn down by an event that happened
        // before it existed.
        app.vault = Some(crate::notes::model::VaultPayload::new(0));
        app.screen = AppScreen::Main;
        assert!(
            !app.lock_if_session_locked(),
            "a stale session-lock signal sealed a freshly opened vault"
        );
        assert!(app.vault.is_some());
    }

    /// A save that cannot land before a session lock is reported on the lock
    /// screen, in the sentence the countdown's own failure uses.
    ///
    /// There is one save path and one sentence for "your work could not be
    /// written before the vault locked" — `App::save_edits_before_locking` —
    /// and this is what proves `M-16` did not grow a second one. The session is
    /// one that can reach the write and cannot complete it: a key, a vault and
    /// a UUID, pointed at a directory with no vault file in it.
    #[test]
    fn a_session_lock_reports_a_save_it_could_not_make() {
        use crate::crypto::kdf::{KdfAlgorithm, KdfParams, SessionKey};

        let ctx = test_context();
        let dir = crate::platform::redirect_vault_dir("session_lock_save_failure");
        let mut app = App::with_context(&ctx, None);
        let mut vault = crate::notes::model::VaultPayload::new(0);
        vault
            .add_note([1u8; 16], "Note", "saved content", 0)
            .expect("a note");
        app.selected_note_id = Some(vault.notes[0].id);
        app.vault = Some(vault);
        app.vault_uuid = Some([7u8; 16]);
        app.screen = AppScreen::Main;
        app.edit_mode = true;
        app.edit_buffer = "edited but not saved".to_owned();
        app.edit_title_buffer = "Note".to_owned();
        let kdf = KdfParams {
            algorithm: KdfAlgorithm::Argon2id,
            m_cost: KdfParams::MIN_M_COST,
            t_cost: KdfParams::MIN_T_COST,
            p_cost: KdfParams::MIN_P_COST,
        };
        app.session_key =
            Some(SessionKey::for_salt(b"session-lock-test", [0x5A; 32], &kdf).expect("a key"));
        assert!(app.has_unsaved_changes());

        crate::security::session_lock::signal_session_lock_for_test();
        assert!(app.lock_if_session_locked(), "the vault must still lock");

        assert!(
            app.vault.is_none(),
            "a failing disk must not refuse the lock"
        );
        assert!(
            app.lock_error
                .contains("could not be saved before the vault locked"),
            "the failed save was not reported on the lock screen: {:?}",
            app.lock_error
        );

        let _ = std::fs::remove_dir_all(dir.parent().expect("a parent"));
    }

    // ── `R-06`: the startup gate ─────────────────────────────────────────────

    /// **The invariant, proved on disk rather than asserted.**
    ///
    /// `R-06`'s acceptance criterion is that no vault is read and no vault is
    /// written before the cryptographic self-test passes, and its own option
    /// text said that held "structurally, because nothing touches the vault
    /// until a password is entered". It did not: interrupted-save recovery ran
    /// from the constructor, and recovery **renames files**.
    ///
    /// So the directory is set up in exactly the state recovery acts on — a
    /// complete container at `vault.agamemlock.tmp` and no live vault — and the
    /// test reads the directory back. Recovery not having run is visible: the
    /// temp file is still a temp file. That is a stronger statement than "no
    /// read happened", because a rename is the most destructive thing on this
    /// path and it is the one a flag could not have hidden.
    ///
    /// Then `finish_startup` runs, and the same directory shows the recovery
    /// taking place — so this is not a test that passes by the gate being shut
    /// forever.
    #[test]
    fn no_vault_is_touched_before_the_self_test() {
        use crate::vault::storage::{VAULT_FILE, VAULT_TMP};

        let ctx = test_context();
        let dir = crate::platform::redirect_vault_dir("startup_gate_no_vault_read");

        // The save an interrupted `atomic_write` leaves behind: a complete,
        // well-formed container under the temp name, with nothing at the live
        // path. This is the one state `vault::recovery` promotes without a
        // password.
        let payload = crate::notes::model::VaultPayload::new(0);
        let bytes = crate::vault::storage::encode_vault_with_password(
            b"Correct-Horse-9",
            &payload,
            &crate::vault::storage::EncodeOptions::plain([3u8; 16], Some("gate")),
        )
        .expect("a container");
        std::fs::write(dir.join(VAULT_TMP), &bytes).expect("the temp file");
        assert!(!dir.join(VAULT_FILE).exists());

        // The constructor the application itself uses.
        let mut app = App::verifying(&ctx, None);

        assert_eq!(app.startup, Startup::Verifying);
        assert!(
            dir.join(VAULT_TMP).exists(),
            "recovery ran before the self-test: the temp file was promoted"
        );
        assert!(
            !dir.join(VAULT_FILE).exists(),
            "a vault was written before the self-test passed"
        );
        assert!(
            app.lock_notice.is_empty(),
            "the recovery notice exists, so recovery ran: {:?}",
            app.lock_notice
        );
        // The other read: the counter trailer. Nothing seeded from it.
        assert_eq!(app.failed_attempts, 0);
        assert!(app.delay_until.is_none());

        // …and the gate is a gate, not a wall.
        app.finish_startup();
        assert_eq!(app.startup, Startup::Ready);
        assert!(
            dir.join(VAULT_FILE).exists(),
            "recovery did not run once the gate opened"
        );
        assert!(!dir.join(VAULT_TMP).exists());
        assert!(
            !app.lock_notice.is_empty(),
            "the recovery that happened was not reported"
        );

        let _ = std::fs::remove_dir_all(dir.parent().expect("a parent"));
    }

    /// The self-test runs on the `logic` pass **after** a frame has been laid
    /// out, and exactly once.
    ///
    /// This is the ordering `R-06` option A asks for, and the reason
    /// [`Startup`] has three states rather than two: `logic` runs before `ui`
    /// in the same pass, so a self-test on the first `logic` call would finish
    /// before anything had been painted — the old behaviour, moved one function
    /// along and no better.
    ///
    /// What this cannot show is that the painted frame has reached the glass,
    /// which is a property of the compositor, nor that eframe calls `logic`
    /// before `ui` — that is vendored code, and the contract is stated on
    /// `eframe::App::logic`. What it does show is the only thing in this
    /// repository's gift: the two halves of the gate, driven in the order
    /// eframe drives them, do not open before a frame has been laid out and do
    /// not open twice.
    #[test]
    fn the_self_test_waits_for_a_frame_and_then_runs_once() {
        let ctx = test_context();
        let dir = crate::platform::redirect_vault_dir("startup_gate_frame_order");
        let mut app = App::verifying(&ctx, None);

        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::Vec2::new(599.0, 414.0),
            )),
            ..Default::default()
        };

        // A `logic` pass with no frame behind it — which is what eframe runs on
        // a hidden or occluded window, through `Context::run_logic`. Nothing may
        // happen yet: there is no frame for the user to look at, which is the
        // whole point of the gate.
        app.run_self_test_if_armed();
        assert_eq!(
            app.startup,
            Startup::Verifying,
            "the self-test ran before any frame was laid out"
        );

        // A full pass: `logic` first (still nothing to do), then the screen,
        // then the arming step — exactly the order `eframe::App` specifies.
        app.run_self_test_if_armed();
        let _ = settled(ctx.run_ui(input.clone(), |ui| {
            app.show_current_screen(ui);
            app.arm_self_test_after_paint(ui.ctx());
        }));
        assert_eq!(
            app.startup,
            Startup::Painted,
            "the painted frame did not arm the gate"
        );

        // The next `logic` pass is the one that pays for the derivation.
        app.run_self_test_if_armed();
        assert_eq!(
            app.startup,
            Startup::Ready,
            "the self-test did not run on the pass after the painted frame"
        );

        // Once. A further pass must not re-run it, and
        // `arm_self_test_after_paint` must not take a `Ready` application back
        // to `Painted` — that would be a full Argon2id derivation on every
        // frame for the rest of the session, which is `M-04`'s shape at a far
        // worse price.
        let _ = settled(ctx.run_ui(input, |ui| {
            app.show_current_screen(ui);
            app.arm_self_test_after_paint(ui.ctx());
        }));
        app.run_self_test_if_armed();
        assert_eq!(app.startup, Startup::Ready);

        let _ = std::fs::remove_dir_all(dir.parent().expect("a parent"));
    }

    // ── `M-03`: the copy channel carries the exclusion ───────────────────────

    /// A copy a widget makes reaches the exclusion-carrying write.
    ///
    /// `M-03`'s acceptance criterion is "every write through the copy channel
    /// carries the exclusion formats", and this is the half of it that can be
    /// proved here. The copy is a real one — Ctrl+C from the physical C position
    /// with a selection in the note editor, which is the path that puts
    /// *decrypted note content* on the clipboard — and the frame runs the same
    /// pair `eframe::App::ui` runs: [`App::show_current_screen`] followed by
    /// [`App::observe_clipboard_writes`].
    ///
    /// What is asserted is the routing: the text reached
    /// `security::clipboard::write_excluded_from_history`, which is the only
    /// function in the tree that sets the three formats. **The formats
    /// themselves cannot be observed off Windows and are not claimed here** —
    /// there is no clipboard, no `Win+V` and no `SetClipboardData`. See §15 and
    /// the manual-check list.
    ///
    /// The second half of the test is the fail-open rule, and it **has two legal
    /// outcomes**, which is why it is asserted per platform rather than
    /// flatly. The invariant is that nothing loses the copy: either the
    /// exclusion-carrying write took it — and then the command is *gone*,
    /// because `take_over_text_copies` drops it only on a write that reported
    /// success — or it is still queued for the integration. Off Windows there
    /// is no exclusion path at all, so the second is the only legal answer and
    /// is asserted exactly. On Windows either is legal and the suite cannot see
    /// which happened without reading the system clipboard, which §15 says it
    /// must not: the routing is pinned by the counter above instead.
    ///
    /// Asserting `"beta"` on both was the first version of this test and it
    /// failed on `windows-latest` — where the Win32 write *succeeded*, so the
    /// command was correctly consumed and the output was correctly empty. The
    /// production behaviour was right on both platforms; the expectation was
    /// not.
    #[test]
    fn a_copy_from_the_editor_reaches_the_exclusion_write() {
        let ctx = test_context();
        let mut app = App::with_context(&ctx, None);
        let mut vault = crate::notes::model::VaultPayload::new(0);
        vault
            .add_note([1u8; 16], "Note", "alpha beta", 0)
            .expect("a note");
        app.selected_note_id = Some(vault.notes[0].id);
        app.vault = Some(vault);
        app.screen = AppScreen::Main;

        let win = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(599.0, 414.0));
        let frame = |app: &mut App, events: Vec<egui::Event>| {
            let input = egui::RawInput {
                screen_rect: Some(win),
                events,
                ..Default::default()
            };
            settled(ctx.run_ui(input, |ui| {
                app.show_current_screen(ui);
                app.observe_clipboard_writes(ui.ctx());
            }))
        };

        // Two frames to settle the editor, as the editor's own tests do.
        let _ = frame(&mut app, Vec::new());
        let _ = frame(&mut app, Vec::new());

        // A selection over "beta", and the focus a copy requires.
        let id = crate::ui::note_editor::editor_id_for_test(&app);
        ctx.memory_mut(|m| m.request_focus(id));
        let mut state = egui::widgets::text_edit::TextEditState::load(&ctx, id).unwrap_or_default();
        state
            .cursor
            .set_char_range(Some(egui::text::CCursorRange::two(
                egui::text::CCursor::new(6),
                egui::text::CCursor::new(10),
            )));
        state.store(&ctx, id);

        let before = crate::security::clipboard::exclusion_writes_on_this_thread();
        let out = frame(
            &mut app,
            vec![egui::Event::Key {
                key: egui::Key::Z,
                physical_key: Some(egui::Key::C),
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::CTRL,
            }],
        );
        let after = crate::security::clipboard::exclusion_writes_on_this_thread();

        assert_eq!(
            after - before,
            1,
            "the copy did not reach the exclusion-carrying write"
        );
        assert!(
            app.clipboard_clear.is_some(),
            "the 30-second auto-clear was not armed by the copy"
        );
        // The copy is never lost — see this test's own documentation for why
        // the two platforms are asserted differently.
        let left_for_the_integration = copied_text_of(&out.platform_output);
        #[cfg(not(target_os = "windows"))]
        assert_eq!(
            left_for_the_integration, "beta",
            "there is no exclusion path on this platform, so the copy had to be \
             left for the integration; a mechanism that swallowed it would be a \
             worse bug than the one `M-03` fixed"
        );
        #[cfg(target_os = "windows")]
        assert!(
            left_for_the_integration.is_empty() || left_for_the_integration == "beta",
            "the copy was neither taken by the exclusion write nor left for the \
             integration: {left_for_the_integration:?}"
        );
    }

    /// Nothing is handed to the exclusion write on a frame that copied nothing.
    ///
    /// The predicate is shared with the 30-second auto-clear, so this is the
    /// same statement as "an idle frame does not arm the timer" — and it is
    /// worth having because the exclusion path opens and empties the system
    /// clipboard, which is not something to do once a frame forever.
    #[test]
    fn an_idle_frame_writes_no_clipboard_at_all() {
        let ctx = test_context();
        let mut app = App::with_context(&ctx, None);

        let before = crate::security::clipboard::exclusion_writes_on_this_thread();
        for _ in 0..3 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(599.0, 414.0),
                )),
                ..Default::default()
            };
            let _ = settled(ctx.run_ui(input, |ui| {
                app.show_current_screen(ui);
                app.observe_clipboard_writes(ui.ctx());
            }));
        }
        assert_eq!(
            crate::security::clipboard::exclusion_writes_on_this_thread(),
            before,
            "an idle frame touched the system clipboard"
        );
        assert!(app.clipboard_clear.is_none());
    }

    /// The two top-bar triggers have to fit side by side in a 599 px window,
    /// measured in the heavier cut they switch to on hover.
    #[test]
    fn the_top_bar_triggers_fit_the_window_width() {
        let ctx = crate::app::test_context();
        install_fonts(&ctx);

        let mut total = 0.0_f32;
        let _ = crate::app::settled(ctx.run_ui(egui::RawInput::default(), |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                for label in ["Exchange", "Settings"] {
                    let font = egui::FontId::new(
                        12.5,
                        egui::FontFamily::Name(crate::ui::theme::FONT_MEDIUM.into()),
                    );
                    total += ui
                        .fonts_mut(|f| {
                            f.layout_no_wrap(label.to_owned(), font, egui::Color32::BLACK)
                        })
                        .size()
                        .x
                        // padding on both sides of each trigger
                        + 14.0;
                }
            });
        }));
        assert!(
            total < 300.0,
            "the triggers need {total} px of the 599 available"
        );
    }

    /// `RUSTSEC-2026-0592`'s exemption rests on this application never handing
    /// a URL to a parser, and here is the thing that checks it.
    ///
    /// `url 2.5.8` has a stack overflow in `Url::origin()`, and unlike the
    /// Unix-only crates `.cargo/audit.toml` excuses on "not compiled for either
    /// shipped target", this one **is** in the Windows binary: it arrives
    /// through `url -> webbrowser -> egui-winit -> eframe`. So the entry rests
    /// on reachability instead, and reachability is the claim that rots when
    /// the application grows a feature rather than when a dependency moves.
    ///
    /// The register has asserted this in prose since the eframe upgrade — "no
    /// `Hyperlink` widget and no `ctx.open_url` call anywhere in `src/`" — and
    /// nothing compared it against the code. One "open the manual" button, one
    /// hyperlink in an About screen, one update check, and the sentence becomes
    /// false silently, in a security product whose non-goals (section 1) say it
    /// has no network code at all.
    ///
    /// # Two shapes are allowed, and both are named rather than counted
    ///
    /// * a **match arm** mentioning `OpenUrl` — the arms in this file that
    ///   classify the command without performing it, which is how
    ///   `armed_clear_for` tells a clipboard write from anything
    ///   else;
    /// * `hyperlink_color` — a style value in `ui::theme`, not a call.
    ///
    /// Anything else mentioning a hyperlink, `open_url` or `OpenUrl` outside a
    /// match arm is a route to the parser and fails, naming the file and line.
    /// It also fails if the two allowed shapes have both vanished, because a
    /// scan that recognises nothing reports it by passing.
    ///
    /// Comment lines are skipped, and each file is cut at its first
    /// `#[cfg(test)]` at column 0 so that this test's own needles are not what
    /// it finds — the `production_half` convention `ui::main_window` and
    /// `notes::model` already use.
    #[test]
    fn nothing_in_this_application_opens_a_url() {
        /// Spellings that reach a URL parser, lowercased.
        const NEEDLES: [&str; 3] = ["hyperlink", "open_url", "openurl"];

        fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            for entry in std::fs::read_dir(dir).expect("src/ must be readable") {
                let path = entry.expect("a readable directory entry").path();
                if path.is_dir() {
                    walk(&path, out);
                } else if path.extension().is_some_and(|e| e == "rs") {
                    out.push(path);
                }
            }
        }

        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut files = Vec::new();
        walk(&root.join("src"), &mut files);
        files.sort();
        assert!(files.len() > 10, "the walk found almost no sources");

        let mut offending: Vec<String> = Vec::new();
        let mut allowed_arm = false;
        let mut allowed_style = false;

        for path in &files {
            let source = std::fs::read_to_string(path).expect("a readable source file");
            let shown = path
                .strip_prefix(root)
                .unwrap_or(path)
                .display()
                .to_string();
            for (n, line) in source.lines().enumerate() {
                // The production half ends at the first `#[cfg(test)]` at
                // column 0; everything from there is this file's own tests.
                if line == "#[cfg(test)]" {
                    break;
                }
                let trimmed = line.trim_start();
                if trimmed.starts_with("//")
                    || trimmed.starts_with("/*")
                    || trimmed.starts_with('*')
                {
                    continue;
                }
                let lower = line.to_lowercase();
                if !NEEDLES.iter().any(|needle| lower.contains(needle)) {
                    continue;
                }
                if lower.contains("hyperlink_color") {
                    allowed_style = true;
                } else if line.contains("=>") {
                    allowed_arm = true;
                } else {
                    offending.push(format!("{shown}:{}: {}", n + 1, trimmed));
                }
            }
        }

        assert!(
            offending.is_empty(),
            "something in this application now reaches a URL: {offending:#?}.              `.cargo/audit.toml` acknowledges RUSTSEC-2026-0592 (url 2.5.8,              stack overflow in `Url::origin()`) on the claim that no URL is              ever parsed here — the crate is compiled into the Windows binary              through webbrowser and egui-winit, so that claim is the whole of              the exemption. Re-review the entry in the same commit as this              change."
        );
        assert!(
            allowed_arm && allowed_style,
            "neither of the two allowed shapes was found (match arm:              {allowed_arm}, hyperlink_color: {allowed_style}), so this scan no              longer recognises what it reads and would report that by passing"
        );

        let register = std::fs::read_to_string(root.join(".cargo/audit.toml"))
            .expect(".cargo/audit.toml must be readable at test time");
        assert!(
            // The **quoted** form, which is the ignore-list entry itself. A bare
            // `contains` matched the ID in the comment above it too, so it passed
            // with the entry deleted — found by deleting it.
            register.contains("\"RUSTSEC-2026-0592\""),
            "the url advisory is no longer acknowledged in .cargo/audit.toml —              if it was closed by an upgrade, this test has nothing left to              guard and goes with it"
        );
    }
}
