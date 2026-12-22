//! The English catalogue, which also declares what a catalogue is.
//!
//! Every entry is `key: Type = value;`, with its documentation above it where
//! the wording carries a decision (a claim that must stay honest, a slot it has
//! to fit, a word the user types). The macro below turns the list into the
//! [`Catalogue`] struct and [`EN`], its English instance, so the struct and the
//! English text cannot drift apart; every other language is a
//! `Catalogue { … }` literal, which the compiler holds to the same field list.
//!
//! The groups follow the screens, in the order a user meets them.

use super::{Plural, Text};

macro_rules! catalogue {
    ($( $(#[$meta:meta])* $key:ident : $ty:ty = $value:expr ; )*) => {
        /// Every user-visible string of the interface, in one language. See
        /// the module documentation of `i18n`.
        pub struct Catalogue {
            $( $(#[$meta])* pub $key: $ty, )*
        }

        /// The English catalogue: the source every other language translates.
        pub static EN: Catalogue = Catalogue {
            $( $key: $value, )*
        };

        #[cfg(test)]
        impl Catalogue {
            /// Every entry, by key, with each of its strings (a plural's
            /// forms in the order one, few, many, other).
            pub fn entries(&self) -> Vec<(&'static str, Vec<Text>)> {
                vec![ $( (stringify!($key), Entry::strings(&self.$key)) ),* ]
            }

            /// A copy of this catalogue with every string passed through `f`:
            /// how the fit test's pseudo-locale is made from English.
            pub fn mapped(&self, f: &dyn Fn(Text) -> Text) -> Self {
                Self { $( $key: Entry::map(&self.$key, f), )* }
            }
        }
    };
}

/// What the tests can do with a catalogue entry of either type.
#[cfg(test)]
trait Entry: Sized {
    fn strings(&self) -> Vec<Text>;
    fn map(&self, f: &dyn Fn(Text) -> Text) -> Self;
}

#[cfg(test)]
impl Entry for Text {
    fn strings(&self) -> Vec<Text> {
        vec![self]
    }
    fn map(&self, f: &dyn Fn(Text) -> Text) -> Self {
        f(self)
    }
}

#[cfg(test)]
impl Entry for Plural {
    fn strings(&self) -> Vec<Text> {
        vec![self.one, self.few, self.many, self.other]
    }
    fn map(&self, f: &dyn Fn(Text) -> Text) -> Self {
        let g = |s: Text| if s.is_empty() { s } else { f(s) };
        Self {
            one: g(self.one),
            few: g(self.few),
            many: g(self.many),
            other: g(self.other),
        }
    }
}

catalogue! {
    // ── Lock screen: unlock ──────────────────────────────────────────────────

    lock_password_hint: Text = "Password";
    lock_open_vault: Text = "Open vault";
    /// What the notice slot says while the cryptographic self-test is still to
    /// run (`R-06`). **It names no primitive, and that is deliberate**: the
    /// gate covers six since `M-05`, so naming one would describe a gate the
    /// product stopped having. It does not say how long, because that is the
    /// machine's property, not the product's.
    lock_verifying_notice: Text = "Verifying this build's cryptography before anything is opened.";
    /// The primary button's label on those frames — the control the user is
    /// about to press is where the reason it does nothing belongs.
    lock_verifying_button: Text = "Verifying cryptography\u{2026}";
    lock_restore_from_backup: Text = "Restore from Backup";
    lock_create_new_vault: Text = "Create New Vault";
    lock_enter_password: Text = "Enter password";
    lock_vault_not_found: Text = "Vault not found: {error}";
    lock_quit: Text = "Quit";
    /// The heading of the screen a lock shows while it waits for a job.
    locking_title: Text = "Locking\u{2026}";
    /// What the lock is waiting on, and no promise about when.
    locking_detail: Text = "Waiting for an operation on the vault to finish. The vault locks as soon as it has.";

    // ── Lock screen: replace an existing vault ───────────────────────────────

    replace_title: Text = "Replace existing vault";
    replace_exists: Text = "\u{26A0} A vault already exists.";
    replace_body: Text = "Creating a new vault will REPLACE the current vault. The old vault will be overwritten with zeros and deleted.";
    replace_back_up_first: Text = "Back it up first if you still need its contents.";
    /// `{word}` is the word to type, `CONFIRM`, which is never translated.
    replace_type_word: Text = "Type {word} to proceed:";
    replace_delete_and_create: Text = "Delete and Create New";
    replace_could_not_remove: Text = "Could not remove vault: {error}";
    replace_no_vault_folder: Text = "vault directory not found";
    replace_overwrite_failed: Text = "secure overwrite failed: {error}";

    // ── Lock screen: create a vault ──────────────────────────────────────────

    create_heading: Text = "New vault";
    create_name_hint: Text = "Vault name (a\u{2013}z, A\u{2013}Z, 0\u{2013}9, hyphen)";
    create_password_hint: Text = "New password";
    create_confirm_hint: Text = "Confirm password";
    /// SECURITY: the master password has no recovery; this must keep saying so,
    /// and that nobody can open the vault without it (`WARN-02`, decided
    /// 2026-12-07; "not even the author" taken out on 2026-12-17).
    create_warning: Text = "\u{26A0} Your password CANNOT be recovered. Write it down in a safe place. Nobody can open the vault without it.";
    /// The acknowledgement the create screen's [Create vault] waits for
    /// (disclaimer 1, 2026-12-07): ticked by hand on every visit, never stored.
    /// `lock_screen::tests::the_create_acknowledgement_gates_creation_and_is_never_kept`
    /// holds the behaviour.
    create_understand: Text = "I understand that nobody can recover this vault without the master password.";
    create_vault_button: Text = "Create vault";
    create_back_to_sign_in: Text = "\u{2190} Back to sign in";
    create_name_required: Text = "Vault name is required";
    create_name_invalid: Text = "Vault name: a\u{2013}z, A\u{2013}Z, 0\u{2013}9, hyphen only (max 20 chars)";
    create_mismatch: Text = "Passwords do not match";
    create_exists: Text = "Vault already exists. Unlock it with your password.";
    create_failed: Text = "Failed to create vault: {error}";
    status_vault_created: Text = "Vault created";

    // ── After an unlock ──────────────────────────────────────────────────────

    status_outdated_contacts: Text = "\u{26A0} Some contacts have outdated keys. Re-add them in Identity \u{2192} Contacts.";
    status_cannot_open_file: Text = "Cannot open file: {error}";
    status_identity_first: Text = "Set up an identity first to open .agasec files.";

    // ── Busy labels: a button while its operation runs ───────────────────────

    busy_opening: Text = "Opening\u{2026}";
    busy_creating: Text = "Creating\u{2026}";
    busy_restoring: Text = "Restoring\u{2026}";
    busy_encrypting: Text = "Encrypting\u{2026}";
    busy_changing: Text = "Changing\u{2026}";
    busy_enabling: Text = "Enabling\u{2026}";
    busy_disabling: Text = "Disabling\u{2026}";

    // ── Dialogs (named strings) ──

    /// Advice shown under the strength meter wherever a new password is chosen.
    ///
    /// Not a rule and never rendered as one: the policy's floor is twelve
    /// characters across four classes, and this says what a *good* password looks
    /// like above that floor. Drawn in [`GRAY`], below the meter, away from the
    /// inline validation errors.
    password_recommendation: Text = "Recommended: a passphrase of 16+ characters you can remember.";
    /// The title of the Settings panel.
    settings_title: Text = "Settings";
    /// The label of the Settings row that opens the Delete-leftover-files window,
    /// and that window's title.
    delete_leftovers_label: Text = "Delete leftover files";
    /// The wipe control's accessible name. Never painted: the control is the
    /// flame alone (1.2).
    wipe_name: Text = "Wipe";
    /// The acknowledgement the user has to tick before [Secure Delete All] arms.
    ///
    /// A constant rather than a literal in the layout, so the test that checks the
    /// button is dead until this is ticked is checking the same sentence the user
    /// reads.
    delete_confirm_label: Text = "Yes, I understand \u{2014} this vault will be permanently deleted and cannot be recovered.";
    /// The title of the change-password dialog.
    change_password_title: Text = "Change Master Password";
    /// The warning under the confirmation field: the same two facts as
    /// `create_warning` (`WARN-02`).
    change_pw_warning: Text = "\u{26A0} The new password cannot be recovered. Write it down somewhere safe. Nobody can open the vault without it.";
    /// The inline error [Create] or Enter shows over an empty or whitespace-only
    /// title. The dialog stays open, the field keeps the focus, and typing clears
    /// it.
    new_note_empty_title: Text = "Enter a title first.";
    /// The title of the first wipe confirmation.
    wipe_title: Text = "\u{26A0} Panic Wipe";
    /// The title of the second.
    wipe_final_title: Text = "\u{26A0} Final Confirmation";
    /// The title of the Tag Names dialog.
    tag_names_title: Text = "Tag Names";
    /// The title of the restore flow's first window.
    restore_password_title: Text = "Restoring vault";
    /// What [Restore] or Enter says over an empty password field. Nothing is
    /// charged and nothing is derived (1.2).
    restore_empty_password: Text = "Enter the backup's password first.";
    /// The line under the REPLACE warning.
    restore_safety_note: Text = "   A safety backup will be created automatically.";
    /// The title of the restore flow's second window.
    restore_new_password_title: Text = "Set new vault password";
    /// The line under "Backup opened": what the password is for, and that reusing
    /// one is allowed.
    restore_new_pw_intro: Text = "Set the password this device opens the vault with. Reusing the old one is fine.";
    /// The warning under the confirmation field.
    restore_new_pw_warning: Text = "\u{26A0}  This password cannot be recovered. Write it down.";
    /// The acknowledgement on Restore's last step (`L4`, 2026-12-14): the
    /// restore sets a new master password, so it carries the create screen's
    /// box — unticked on every entry, kept nowhere, gating [Restore].
    restore_understand: Text = "I understand that nobody can recover this password.";
    /// The title of the backup flow's first window.
    backup_password_title: Text = "Back up vault";
    /// The paragraph Back up vault opens with: where the file opens, what it opens
    /// with, and that reusing the master password is allowed.
    ///
    /// SECURITY: a backup is re-encrypted under a password of its own — see
    /// `backup::restore::backup_vault` — and the application cannot check whether
    /// the user reused the master password, because it no longer holds it. So the
    /// dialog says, in as many words, that reuse is allowed, or a careful user
    /// invents a second secret and forgets it. It names both secrets: since the
    /// recovery code, the password is not the whole of what defends a backup.
    backup_intro: Text = "A backup opens on any computer, so it has no hardware protection: someone with a copy still needs its own password and the recovery code shown next. Reusing your master password is allowed, but anyone who learns it could open your vault as well.";
    /// The warning under Back up vault's confirmation field.
    backup_warning: Text = "\u{26A0}  This password cannot be recovered. Write it down.";
    /// The label of screen 1's button, which opens the native save dialog.
    backup_continue_label: Text = "Choose location\u{2026}";
    /// The title of the recovery-code window.
    recovery_code_title: Text = "Backup recovery code";
    /// What screen 2 says above the code. Never "us": the product is one
    /// individual's (`WARN-02`).
    recovery_code_intro: Text = "The backup is encrypted with its password and this code. Lose either and nobody can open it.";
    /// What screen 2 says under the intro (`WARN-01`, disclaimer 3,
    /// 2026-12-07): the only place in the app that says uninstalling deletes
    /// the vault. On the recovery-code step because the password step has no
    /// height left for it.
    backup_uninstall_warning: Text = "Uninstalling AgamemLock deletes the vault, so the vault should not be the only copy of data you cannot replace: keep a backup somewhere else.";
    /// What screen 2 says under the code, in the danger colour.
    recovery_code_keep_apart: Text = "Keep the code away from the backup file: stored together, the code protects nothing.";
    /// The mandatory checkbox (D7).
    recovery_code_ack: Text = "I have saved this recovery code somewhere safe, away from the backup file.";
    /// The Copy button's label.
    recovery_code_copy_label: Text = "Copy";
    /// The button that writes the backup.
    create_backup_label: Text = "Create backup";
    /// The title of the Safety copy notice.
    safety_copy_title: Text = "Safety copy";
    /// The label of the Safety copy notice's copy control.
    copy_path_label: Text = "Copy path";
    /// The title of the enable-TPM dialog.
    enable_tpm_title: Text = "Enable TPM Protection";
    /// The title of the disable-TPM dialog.
    disable_tpm_title: Text = "Disable TPM Protection";
    /// The warning the Settings TPM row used to carry while the vault was
    /// bound. It is the TPM sub-window's now (decision 22).
    ///
    /// `T-10` option A: **uninstalling is the case with no way back** — nothing
    /// removes the key once the application is gone — so the sentence names it
    /// beside moving and reinstalling.
    tpm_unrecoverable_warning: Text = "\u{26A0}  Disable TPM before moving this vault to a different machine, reinstalling Windows or uninstalling. If the TPM key is lost, the vault cannot be recovered.";
    /// The title of the confirmation, and the name `dialog_frame` finds it by.
    promote_save_title: Text = "Replace the vault?";
    /// What is true of the vault currently in place.
    ///
    /// First, because it is the fact the user did not know and the one that makes
    /// the rest of the window worth reading.
    promote_save_live_shut: Text = "The vault file now in place does not open with the password you typed.";
    /// What is true of the other file.
    ///
    /// No account of how it got there. The common way is a save interrupted after a
    /// password change, and a window that guessed at any other would be an alarm —
    /// which the people who most need to read this are exactly the people who click
    /// through alarms.
    promote_save_other_opens: Text = "A file left beside it by a save that was interrupted does open with it.";
    /// What pressing the button does, in one line and in the present tense.
    promote_save_what_happens: Text = "Continuing puts that file in place as your vault.";
    /// Where the vault now in place will be, and how to open it.
    ///
    /// The whole safety of confirming rests on this, so it names the file rather
    /// than promising in general terms that nothing is lost. `<date-time>` is
    /// literal: the name is claimed when the copy is made and cannot be known here.
    promote_save_kept: Text = "The vault now in place is not deleted. It is kept in the same folder as vault-safety-<date-time>.agamemlock, and Restore from Backup (Ctrl+Shift+R) opens it with the password it already had.";
    /// The way out, said plainly, because the user may have expected an ordinary
    /// unlock and be reading this for the first time.
    promote_save_way_out: Text = "If you did not expect this, choose Cancel. Nothing is changed and you can try another password.";
    /// The confirm button. Says what it does, not "OK" or "Yes".
    promote_save_confirm: Text = "Replace the vault";
    /// The way out.
    promote_save_cancel: Text = "Cancel";

    // ── Dialogs ──

    strength_very_weak: Text = "Very weak";
    strength_weak: Text = "Weak";
    strength_fair: Text = "Fair";
    strength_good: Text = "Good";
    strength_strong: Text = "Strong";
    strength_too_short: Text = "Too short";
    strength_medium: Text = "Medium";
    settings_autolock: Text = "Auto-lock timeout:";
    common_save: Text = "Save";
    settings_master_password: Text = "Master Password";
    settings_tpm: Text = "TPM Protection";
    settings_disable_tpm: Text = "Disable TPM";
    settings_enable_tpm: Text = "Enable TPM";
    settings_no_tpm: Text = "TPM 2.0 not detected on this machine.";
    settings_tag_names: Text = "Tag Names";
    /// The Settings row under Tag Names; the picker beside it lists each
    /// language by its own name, which is not translated.
    settings_language: Text = "Language:";
    /// What the language picker is, under the pointer — the create screen's
    /// picker has no label beside it.
    language_hover: Text = "Interface language";
    settings_backup: Text = "Backup vault";
    settings_restore: Text = "Restore vault";
    leftovers_none: Text = "Leftover vault files: none beside your vault.";
    leftovers_restore: Text = "Complete copies open with Restore.";
    leftovers_delete_all: Text = "Delete All";
    chpw_current: Text = "Current password:";
    chpw_current_hint: Text = "Current password\u{2026}";
    common_new_password: Text = "New password:";
    common_new_password_hint: Text = "New password\u{2026}";
    chpw_confirm: Text = "Confirm new password:";
    chpw_confirm_hint: Text = "Confirm new password\u{2026}";
    chpw_button: Text = "Change Password";
    delete_title: Text = "Confirmation";
    delete_question: Text = "Delete permanently?";
    delete_cannot_undo: Text = "This action cannot be undone.";
    delete_button: Text = "Delete";
    unsaved_title: Text = "Unsaved Changes";
    unsaved_question: Text = "Save this note before switching?";
    unsaved_detail: Text = "This note has changes that are not in the vault yet.";
    unsaved_discard: Text = "Discard";
    new_note_title: Text = "New note";
    new_note_hint: Text = "Title\u{2026}";
    new_note_create: Text = "Create";
    wipe_destroys: Text = "This will permanently destroy the vault.";
    wipe_what: Text = "Every vault file in the vault folder is destroyed and deleted, whatever its name: the vault, its safety copies, partly written files, and backups saved there. Each is overwritten three times \u{2014} a very large file, in the part that unlocks it. Other files in the folder are left alone. This cannot be undone: your notes will be gone forever.";
    wipe_not_copies: Text = "\u{26A0}  Copies you saved elsewhere \u{2014} another folder, a USB stick, cloud storage \u{2014} are NOT reached.";
    wipe_forever: Text = "Wipe Forever";
    wipe_sure: Text = "Are you absolutely sure?";
    wipe_all_notes: Text = "This will permanently destroy ALL notes in this vault.";
    wipe_cannot_undo: Text = "This action CANNOT be undone.";
    wipe_permanently: Text = "\u{26A0} Permanently Wipe";
    name_title: Text = "Name your vault";
    name_without: Text = "Your vault was created without a name.";
    name_give: Text = "Give it a name (a–z, A–Z, 0–9, hyphen, max 20 chars):";
    name_hint: Text = "Vault name\u{2026}";
    name_save: Text = "Save name";
    name_skip: Text = "Skip";
    restore_replaces: Text = "\u{26A0}  This will REPLACE your current vault.";
    common_backup_password: Text = "Backup password:";
    common_backup_password_hint: Text = "Backup password\u{2026}";
    restore_code: Text = "Recovery code:";
    restore_code_hint: Text = "Recovery code\u{2026}";
    restore_button: Text = "Restore";
    common_confirm_password: Text = "Confirm password:";
    common_confirm_password_hint: Text = "Confirm password\u{2026}";
    safety_kept_here: Text = "The vault you replaced was kept here:";
    safety_complete: Text = "\u{26A0}  It is a complete encrypted vault, openable with the old password \u{2014} including one you have just changed away from.";
    safety_keep_until: Text = "Keep it until you have confirmed the restored vault opens and holds what you expect, then delete it.";
    safety_to_open: Text = "To open one: Restore from Backup and pick this file.";
    safety_secure_delete: Text = "Delete";
    safety_keep: Text = "Keep";
    tpm_binds: Text = "TPM Protection binds this vault to this computer's TPM security chip.";
    tpm_must_disable: Text = "\u{26A0}  You MUST disable TPM Protection before moving this vault to another computer. If you do not, you will be locked out permanently.";
    tpm_cleared: Text = "\u{26A0}  If the TPM chip is cleared or replaced, the vault cannot be recovered by any means.";
    tpm_backup_first: Text = "\u{26A0}  Make a backup BEFORE you enable this. It is the only way back if the chip is lost or enabling is interrupted.";
    tpm_account: Text = "The TPM key is tied to your Windows account and to this chip. It does NOT survive reinstalling Windows or moving to a new Windows account. Disable TPM Protection before either.";
    tpm_not_second_factor: Text = "Unlocking asks for nothing extra: the binding limits where the vault opens, it is not a second factor, and any program running under this Windows account can use it.";
    tpm_backups_unaffected: Text = "Backups are not affected: every backup is re-encrypted under its own password and its own recovery code, and opens on any computer.";
    tpm_enter_enable: Text = "Enter master password to enable:";
    common_master_password_hint: Text = "Master password\u{2026}";
    tpm_enabled_state: Text = "Enabled \u{2014} hardware-bound to this device";
    tpm_disabling_allows: Text = "Disabling TPM Protection allows this vault to be opened on any machine with the correct master password.";
    tpm_always: Text = "Always do this before transferring the vault to a new laptop.";
    tpm_enter_disable: Text = "Enter master password to disable:";
    save_failed_title: Text = "Save Failed";
    save_failed_could_not: Text = "Could not save unsaved changes.";
    save_failed_lock_anyway: Text = "Lock anyway? Unsaved changes will be lost.";
    save_failed_lock_button: Text = "Lock Anyway";
    common_cancel: Text = "Cancel";

    // ── Counts and durations ──

    /// The countdown on a button while a delay runs; rounded up, never "0".
    wait_seconds: Text = "Wait {s} s\u{2026}";
    wait_minutes: Text = "Wait {m} min\u{2026}";
    wait_hours: Text = "Wait {h} h {m} min\u{2026}";
    /// Shown when one or two attempts are left before the eight-hour tier.
    lockout_remaining: Plural = Plural {
        one: "{n} attempt remaining before 8-hour lockout.",
        other: "{n} attempts remaining before 8-hour lockout.",
        ..Plural::EMPTY
    };
    /// The password rule in one sentence: `{short}` and `{long}` are the two
    /// minimum lengths (`security::password`). The rule itself is not
    /// translated away: ASCII only, on both routes.
    password_hint: Text = "Either {short} characters with an uppercase letter, a lowercase letter, a digit and a special character, or {long} characters with none of those. ASCII only.";
    autolock_off: Text = "off";
    autolock_hours: Text = "{h} h";
    autolock_minutes: Text = "{m} min";

    // ── Dialogs (composed) ──

    leftovers_found: Plural = Plural {
        one: "Leftover vault files: {n} file found.",
        other: "Leftover vault files: {n} files found.",
        ..Plural::EMPTY
    };
    status_leftovers_deleted: Plural = Plural {
        one: "{n} leftover file deleted.",
        other: "{n} leftover files deleted.",
        ..Plural::EMPTY
    };
    /// `{max}` is `notes::model::MAX_TITLE_LEN`.
    new_note_label: Text = "Note title (max {max} characters):";
    /// `{word}` is `WIPE`, which is never translated.
    wipe_type_word: Text = "Type {word} to confirm:";
    /// `{max}` is `notes::model::MAX_SECTION_NAME_LEN`. One row: it must fit
    /// the window's width on one line.
    tag_names_instruction: Text = "Up to {max} characters each, no two the same; an empty one uses its default.";
    restore_vault_in_file: Text = "Vault in file: {name}";
    restore_file_date: Text = "File date: {date}";
    restore_backup_opened: Text = "\u{2713} Backup opened. Vault: {name}";
    /// `{name}` is one of the `symbol_*` names below.
    code_last_character: Text = "The last character is {name}. It is part of the code.";
    symbol_asterisk: Text = "asterisk";
    symbol_tilde: Text = "tilde";
    symbol_dollar: Text = "dollar sign";
    symbol_equals: Text = "equals sign";
    symbol_letter_u: Text = "the letter U";

    // ── Main window (named strings) ──

    /// What the titlebar shows, in edit mode, for a note with no tag.
    section_add_label: Text = "+ Tag";
    /// What the status bar says when the file picked for Restore is the live vault.
    err_restore_from_live_vault: Text = "That file is your current vault, not a backup. Choose a backup file to restore from.";
    /// Why the backup-password dialog refuses while another operation is running.
    ///
    /// Rendered by `apply_backup_password` after its own "Backup error: " prefix, so
    /// it begins in lower case and reads as the rest of that sentence.
    err_backup_job_out: Text = "another operation is still running. Wait for it to finish, then start the backup again.";
    /// What the status bar says once a backup has been written.
    ///
    /// Names both secrets, because both are needed and a sentence naming only the
    /// password would be telling the user the file is openable with less than it is.
    ///
    /// # The second sentence is `B-07` option A, and it is here because this is the
    /// only thing the user sees after a backup is created
    ///
    /// The finding is that backups **accumulate without bound**, each an independent
    /// offline target under whatever secrets it was made with, so the weakest
    /// password ever chosen sets the strength of the weakest copy — and nothing told
    /// the user that taking a new backup does not retire the old ones. The scenario
    /// is a user who keeps ten of them over several years and does not know the
    /// oldest is still openable under a password they long ago stopped trusting.
    ///
    /// Option B — a register of backups inside the vault — was **rejected by
    /// default** and stays rejected: it is new product functionality that puts a
    /// list of filesystem paths inside the vault, which is a new disclosure surface,
    /// in exchange for a `Low` finding. That is the wrong direction by this
    /// project's own order of priorities.
    ///
    /// So it is one sentence, and the plan's own "test the UI line in `ui::dialogs`"
    /// is **where it is not**: there is no post-backup dialog to put it in. The
    /// backup flow's last dialog is the recovery code, which is shown *before* the
    /// file is written, and the only thing the user sees *after* is this notice. It
    /// is therefore a five-second notice rather than something that cannot be
    /// missed, and that is the size of the answer a `Low` finding of this shape
    /// gets — the standing version of the same fact is ARCHITECTURE.md §7.4.
    ///
    /// "Their own password and code", not "their own secrets": a backup takes two
    /// and §16's honest-claims list forbids describing one as defended by a password
    /// alone, so the plural has to name what the two are.
    ///
    /// # One line, because that is what the bar holds
    ///
    /// This is the state the length is set by, and it is not the obvious one: an
    /// indicator shares the status bar's one line (§12), and
    /// `security::screenshot::ExclusionWatch`'s can be up for a whole session on a
    /// display that refuses the affinity — so the notice has what the indicator
    /// leaves of **one** line of `STATUS_FONT`, and `render_status_row` cuts what
    /// does not fit with "…" rather than growing. A sentence half of which is clipped reads as a sentence
    /// all of which is there, which is worse than the finding.
    ///
    /// So "on any machine" went, to pay for `B-07`'s clause in the room that
    /// exists. It is a real fact and it is not lost: it is in the enable-TPM dialog
    /// (the one place a user is deciding anything on it), in the Restore flow, and
    /// in ARCHITECTURE.md §5.4 and §7.4. What could not go is either secret, which
    /// §16 forbids, or the clause this finding is about.
    /// `the_backup_notice_says_older_backups_still_open_and_all_of_it_fits`
    /// measures it in that state rather than trusting the arithmetic.
    backup_created_notice: Text = "Backup created. It and older ones each open with their own password and code.";
    /// The same refusal for the status bar, where it is a sentence of its own —
    /// `cmd_backup` turns the Backup flow away before the dialog opens.
    err_backup_job_out_status: Text = "Another operation is running. When it finishes, back the vault up.";
    /// The same refusal for the Master Password flow (D-18).
    ///
    /// Each of the three ends with what the user was trying to do, because the
    /// status bar is the only thing they will see: the dialog they asked for never
    /// opens, so nothing else on screen says which door was shut.
    err_change_password_job_out_status: Text = "Another operation is running. When it finishes, change the master password.";
    /// The same refusal for Enable TPM (D-18).
    err_enable_tpm_job_out_status: Text = "Another operation is running. When it finishes, turn TPM protection on.";
    /// The same refusal for Disable TPM (D-18).
    err_disable_tpm_job_out_status: Text = "Another operation is running. When it finishes, turn TPM protection off.";
    /// The same refusal for Block Screen Capture (`REL-04`).
    err_enable_capture_job_out_status: Text = "Another operation is running. When it finishes, block screen capture.";
    /// The same refusal for Allow Screen Capture (`REL-04`).
    err_disable_capture_job_out_status: Text = "Another operation is running. When it finishes, allow screen capture.";
    /// The status line after a note is deleted (F12), on one line (D10).
    ///
    /// The delete overwrote what this application controls; on an SSD or NVMe
    /// drive only full-disk encryption keeps the drive's own older copies
    /// unreadable. No "guarantee" and no "erasure": the app gives neither
    /// (`CLM-01`, decided 2026-12-07). "(BitLocker)" was dropped by the owner's
    /// decision of the same date, because no translation fits the one line with
    /// it.
    note_deleted_notice: Text = "Note deleted. On SSD/NVMe, only full-disk encryption keeps old copies unreadable.";
    /// The status line for a picked file an older AgamemLock wrote — the one-line
    /// form of `vault::error::ERR_LEGACY_FORMAT`, which the lock screen and the
    /// dialogs show in full (D10).
    status_legacy_file: Text = "This file was made by an older AgamemLock version and cannot be opened.";
    /// The status line for a picked file that is not a readable vault — the
    /// one-line form of `vault::error::ERR_MALFORMED` (D10).
    status_malformed_file: Text = "Not a readable AgamemLock file: damaged, incomplete, or another kind of file.";
    /// The status line for a vault-format file picked in Get, which takes only
    /// `.agasec` (`IMP-01`): it says what the file is and where a backup opens.
    status_get_vault_file: Text = "This is a vault file, not an .agasec exchange file. To open a backup, use Restore vault.";
    /// The status line after Settings' Vault folder button copied the path.
    vault_folder_copied: Text = "Vault folder path copied.";

    // ── Main window ──

    tag_change_or_remove: Text = "Change or remove the tag";
    tag_add: Text = "Add a tag";
    tag_none: Text = "No tag";
    undo_tooltip: Text = "Undo (Ctrl+Z)";
    redo_tooltip: Text = "Redo (Ctrl+Y)";
    topbar_exchange: Text = "Exchange";
    exchange_send: Text = "Send";
    exchange_get: Text = "Get";
    exchange_my_identity: Text = "My Identity";
    exchange_contacts: Text = "Contacts";
    exchange_add_contact: Text = "Add Contact";
    save_session_incomplete: Text = "Save failed: the vault session is incomplete. Lock, unlock and retry.";
    status_saved: Text = "Saved";
    status_tag_names_saved: Text = "Tag names saved.";
    status_unsaved_before_backup: Text = "Unsaved changes: save with Ctrl+S first, or the backup will not include them.";
    status_unsaved_before_send: Text = "Unsaved changes: save with Ctrl+S first, or the file will not include them.";
    status_unsaved_before_restore: Text = "Unsaved changes: save with Ctrl+S first, or the restore will discard them.";
    common_passwords_mismatch: Text = "Passwords do not match.";
    restore_done_enter_new: Text = "Vault restored. Enter your new password.";
    vault_file_filter: Text = "AgamemLock vault";
    err_no_vault_open: Text = "No vault is open.";
    err_no_identity: Text = "The open vault has no identity.";
    common_unknown: Text = "Unknown";
    chpw_must_differ: Text = "New password must differ from the current password.";
    tpm_state_on: Text = "TPM Protection is on: this vault is bound to this PC.";
    tpm_state_off: Text = "TPM Protection is off: this vault is not bound to this PC.";
    status_password_changed: Text = "Password changed.";
    chpw_wrong_current: Text = "Wrong current password.";
    status_no_identity_found: Text = "No identity found. Open the Identity dialog to generate one.";
    note_name_exists: Text = "A note with this name already exists.";
    status_note_created: Text = "Note created";
    common_password_empty: Text = "Password cannot be empty.";
    status_settings_saved: Text = "Settings saved.";
    name_empty: Text = "Name must not be empty";
    name_invalid: Text = "Use a–z, A–Z, 0–9 or hyphen, max 20 chars.";
    status_unsaved_quit: Text = "Unsaved changes. Press Ctrl+S to save, or Ctrl+Q again to quit and discard them.";
    status_safety_path_copied: Text = "Safety copy path copied.";
    status_safety_deleted: Text = "Safety copy overwritten and deleted.";

    // ── Change password failures ──

    /// The sentence every change-password failure has to end with.
    ///
    /// [`clear_change_password_fields`](Self::clear_change_password_fields)
    /// wipes **all three** fields — current, new and confirm — and the dialog
    /// calls it the moment the job is spawned, because leaving three plaintext
    /// passwords in UI buffers for the seconds a job takes is the thing the
    /// worker hand-off was supposed to stop. So a wrong *current* password
    /// costs the user all three fields, not one.
    ///
    /// That is a real cost, and it is paid deliberately: the alternative is
    /// holding the new password and its confirmation in memory across a
    /// derivation to save one retype. What is not acceptable is paying it
    /// silently. A user who sees "Wrong current password." over three empty
    /// boxes concludes the dialog ate their input, and a dialog that seems to
    /// eat input is a dialog people stop giving long passwords to. So the
    /// message says what happened, on every failure — not only the one the user
    /// can fix by retyping.
    cleared_on_failure: Text = "All three fields were cleared \u{2014} please retype them.";

    // ── Main window (composed) ──

    /// Two whole sentences shown as one message, in this language's order and
    /// spacing (Japanese joins them with no space). Used where two separately
    /// complete messages meet; never to build a sentence out of fragments.
    two_sentences: Text = "{first} {second}";
    autolock_countdown_min: Text = "auto-lock: {m} min";
    autolock_countdown_sec: Text = "auto-lock: {s} sec";
    status_save_error: Text = "Save error: {error}";
    status_content_limit: Text = "Content limit: {max} characters";
    status_error: Text = "Error: {error}";
    status_delete_failed: Text = "Delete failed: {error}";
    restore_error: Text = "Restore error: {error}";
    status_cannot_read_backup: Text = "Cannot read backup file: {error}";
    status_leftovers_not_all: Text = "Could not delete every leftover file \u{2014} {error}";
    /// `{reason}` is the password validator's message.
    chpw_rejected: Text = "Password rejected: {reason}.";
    err_cannot_read_vault: Text = "Cannot read vault: {error}";
    err_failed_read_vault: Text = "Failed to read vault: {error}";
    tpm_state_on_unchanged: Text = "TPM Protection is on: this vault is bound to this PC. It was not changed.";
    tpm_state_off_unchanged: Text = "TPM Protection is off: this vault is not bound to this PC. It was not changed.";
    /// SECURITY: says the state is unknown and is not assumed — never that it
    /// is on or off.
    tpm_state_unreadable: Text = "Vault file unreadable; TPM state unknown, not assumed: {error}. Lock and unlock.";
    status_vault_full_import: Text = "Vault is full ({max}/{max}). Delete a note before importing.";
    status_cannot_read_file: Text = "Cannot read file: {error}";
    status_secure_import_failed: Text = "Secure import failed: {error}";
    status_vault_named: Text = "Vault named \"{name}\"";
    status_safety_not_deleted: Text = "Safety copy not deleted: {error}";
    /// "Backup error: " and why — an operating-system reason, or
    /// [`Catalogue::err_backup_job_out`], which is written to follow it.
    backup_error: Text = "Backup error: {error}";

    // ── Keyboard shortcuts (what each does; the keys are not translated) ──

    shortcut_new_note: Text = "New note";
    shortcut_edit_note: Text = "Edit note";
    shortcut_save_note: Text = "Save note";
    shortcut_delete_note: Text = "Delete note";
    shortcut_search: Text = "Search notes";
    shortcut_backup: Text = "Back up the whole vault to a file";
    shortcut_import: Text = "Exchange \u{2192} Get (import)";
    shortcut_restore: Text = "Restore from backup";
    shortcut_settings: Text = "Settings";
    shortcut_lock: Text = "Lock the vault";
    shortcut_quit: Text = "Quit";
    shortcut_escape: Text = "Cancel dialog / close search";

    // ── Identity & Contacts (named strings) ──

    /// The title of the Identity & Contacts window.
    identity_title: Text = "Identity & Contacts";
    /// The Verify button's label.
    verify_label: Text = "Verify";
    /// The Verify popup's confirming button.
    verify_yes: Text = "Yes, matches";
    /// The Verify popup's declining button.
    verify_no: Text = "No";
    /// Shown when an `.agasec` file is offered to a vault that has already imported
    /// it.
    ///
    /// A status message and nothing else: this is not a failed password guess, so
    /// it charges no attempt counter, and it is not an error the user has to
    /// dismiss — the file is simply already in the vault.
    already_imported: Text = "This note was already imported.";

    // ── Window chrome ──

    /// The text of the Back control.
    back_label: Text = "\u{2190} Back";
    /// The label of a step's forward button.
    next_label: Text = "Next \u{2192}";
    /// The status-bar hint for a header control pressed while a window is open.
    close_window_first: Text = "Close this window first.";

    // ── Note list (named strings) ──

    /// What the filter says when no tag is picked.
    filter_all_label: Text = "All tags";

    // ── Application (named strings) ──

    /// What everything behind Back up vault's recovery-code screen answers while
    /// its checkbox is unticked (D7): the top-bar triggers, the note list, its
    /// header, the search bar, every shortcut but `Ctrl+L`, and the window's own
    /// `✕`, `← Back` and Escape.
    save_the_code_first: Text = "Save the recovery code and tick the box first.";
    /// The status line after [Copy] put the recovery code on the clipboard (D8).
    recovery_code_copied: Text = "Recovery code copied. Clipboard clears in 30 s.";
    /// The status line when [Copy] could not put the recovery code on the
    /// clipboard with its exclusion formats (D8) — nothing was left on it.
    recovery_code_not_copied: Text = "Could not copy the code. Write it down instead.";
    /// What the user is told when a background job's worker went away without
    /// answering — only reachable if it panicked.
    job_lost: Text = "That operation failed unexpectedly. Please try again.";

    // ── Settings help pages (named strings) ──

    /// The block's heading.
    vault_info_heading: Text = "Vault Info";
    /// Label of the Vault folder button.
    vault_folder_label: Text = "Vault folder";
    /// What the Vault folder button's tooltip says.
    vault_folder_tip: Text = "Copies the vault folder path. Paste it into File Explorer's address bar or a terminal.";
    /// The line under the shortcut table.
    ///
    /// Every binding is matched on `Event::Key::physical_key` — the position on the
    /// board — and `egui-winit 0.36` resolves a key a layout cannot name to its
    /// scancode, so the claim holds on any layout, Cyrillic and Greek included. See
    /// `main_window::consume_physical`.
    shortcuts_footnote: Text = "Shortcuts follow physical key positions, so they work on any keyboard layout \u{2014} Cyrillic and Greek included.";

    // ── Vault Info ──

    info_notes_used: Text = "Notes used";
    info_contacts: Text = "Contacts";
    info_vault_id: Text = "Vault ID";
    info_created: Text = "Created";
    info_tpm: Text = "TPM Protection";

    // ── Identity & Contacts, exchange ──

    id_public_key_label: Text = "Your public key (share this with contacts):";
    id_public_key_copied: Text = "Public key copied.";
    id_no_contacts: Text = "No contacts yet.";
    id_readd: Text = "\u{26A0} Re-add";
    id_contact_removed_session: Text = "Contact removed in this session only";
    id_verification_not_saved: Text = "Verification not saved";
    id_name_label: Text = "Name:";
    id_contact_name_hint: Text = "Contact name (a\u{2013}z, A\u{2013}Z, 0\u{2013}9)";
    /// Under the name field when the last edit lost characters the field does
    /// not accept (`identity_dialog::sanitize_contact_name`): the placeholder
    /// that names the rule is gone once the field holds text (2026-12-19).
    id_contact_name_rejected: Text = "Only English letters and digits: a\u{2013}z, A\u{2013}Z, 0\u{2013}9.";
    id_their_key_label: Text = "Their public key (agamem1\u{2026}):";
    id_key_hint: Text = "agamem1\u{2026}";
    id_add: Text = "Add";
    id_clear: Text = "Clear";
    id_contact_not_saved: Text = "Contact not saved";
    send_title: Text = "Send Note";
    send_independent_of_tpm: Text = "Exchange files use recipient's identity key — independent of TPM binding.";
    send_no_contacts: Text = "No contacts yet. Add a contact in Identity → Contacts.";
    send_to: Text = "Send to:";
    send_not_verified_warning: Text = "⚠ Selected contact fingerprint not verified.\nVerify in Identity → Contacts before sending.";
    send_open_within: Text = "The contact must open the file within 7 days. After that it will not open.";
    common_close: Text = "Close";
    send_button: Text = "Send (save file)";
    send_no_identity: Text = "No identity — generate one in the Identity dialog.";
    send_no_contact: Text = "No contact selected.";
    send_verify_first: Text = "Cannot send: verify the contact fingerprint first.";
    send_outdated_key: Text = "Not sent: the contact's key is outdated. Re-add the contact in Identity \u{2192} Contacts.";
    exchange_file_filter: Text = "AgamemLock Secure Exchange";
    incoming_unknown_fp: Text = "(unknown)";
    incoming_unknown_sender: Text = "Unknown sender";
    incoming_title: Text = "Incoming Secure Note";
    incoming_verified: Text = "\u{2713} Signature verified";
    incoming_verified_unknown: Text = "\u{26A0} Signature verified (unknown sender)";
    incoming_import: Text = "Import Note";
    err_session_incomplete: Text = "the vault session is incomplete";
    err_vault_not_open: Text = "the vault is not open";

    // ── Identity & Contacts, exchange (composed) ──

    id_identity_not_saved: Text = "Identity not saved: {error}";
    /// `{fp}` is a fingerprint, which is never translated.
    fingerprint_line: Text = "Fingerprint: {fp}";
    id_delete_contact: Text = "Delete {name}?";
    /// The [Verify] popup: the question, then how to check. Only "Yes,
    /// matches" marks a contact verified.
    verify_question: Text = "Verify {name}?";
    verify_instruction: Text = "Same as in {name}'s My Identity? Check by call or in person.";
    id_max_contacts: Text = "Maximum {max} contacts reached.";
    id_invalid_key: Text = "Invalid key: {error}";
    id_key_exists: Text = "This key is already saved as \"{name}\".";
    send_sending: Text = "Sending: \"{title}\"";
    send_contact_unverified: Text = "? {name} (not verified)";
    send_export_failed: Text = "Export failed: {error}";
    send_sent: Text = "Sent to {name} \u{2014} file saved.";
    send_failed_save: Text = "Failed to save: {error}";
    /// SECURITY (P-07): the export is written atomically, so a failure leaves
    /// the file at that path as it was, and this says so.
    send_failed_nothing_written: Text = "Failed to save: {error} Nothing was written \u{2014} any file already at that path is unchanged.";
    incoming_from: Text = "From: {name}";
    incoming_sent: Text = "Sent: {date}";
    incoming_note: Text = "Note: \"{title}\"";
    incoming_imported: Text = "Note \"{title}\" imported.";
    incoming_imported_session_only: Text = "Note \"{title}\" imported into this session only \u{2014} the vault was not saved: {error}";
    incoming_import_failed: Text = "Import failed: {error}";
    /// What failed, and why: `{context}` is one of the `*_not_saved` /
    /// `*_session_only` entries, `{reason}` an error.
    context_with_reason: Text = "{context}: {reason}";

    // ── Application: indicators, tabs, help pages, lock reasons ──

    indicator_not_saved: Text = "\u{26A0} not saved to disk";
    indicator_capture: Text = "\u{26A0} screen capture not blocked";
    help_shortcuts: Text = "Shortcuts";
    help_features: Text = "Features Wiki";
    help_about: Text = "About";
    /// About's button to the third-party licence notices, and the title of
    /// their pages. The notices themselves stay in their original English.
    help_licences: Text = "Licences";
    lock_job_incomplete: Text = "The vault was locked. The operation it waited for did not complete.";
    /// `SEC-03`. Windows' own window for choosing a file is still on screen.
    lock_file_window_open: Text = "The vault was locked while a file window was open. No file was saved or opened.";

    // ── Application (composed) ──

    /// `{reason}` is the status line the failed save left, a whole sentence.
    lock_unsaved_not_saved: Text = "Your unsaved changes could not be saved before the vault locked. {reason}";
    /// `BUG-35`. `{reason}` is why the title was refused, a whole sentence.
    lock_title_not_saved: Text = "Your text was saved, but the new title was not. {reason}";
    lock_job_incomplete_why: Text = "The vault was locked. The operation it waited for did not complete: {reason}";

    // ── Features Wiki and About (keys by section and position) ──

    wiki_1_title: Text = "Note list";
    wiki_1_1_label: Text = "[+]  New note";
    wiki_1_1_text: Text = "Creates a note; greyed out at 999 notes.";
    wiki_1_2_label: Text = "[\u{1F50D}]  Search";
    wiki_1_2_text: Text = "Opens the search bar, which filters the list.";
    wiki_1_3_label: Text = "[\u{21C5}]  Sort";
    wiki_1_3_text: Text = "Newest or oldest first, by most recently changed.";
    wiki_1_4_label: Text = "[Edit] / [Save]";
    wiki_1_4_text: Text = "Edit the selected note, then save it.";
    wiki_1_5_label: Text = "[\u{1F5D1}]  Delete";
    wiki_1_5_text: Text = "Deletes the selected note after a confirmation.";
    wiki_1_6_label: Text = "Search: titles or content";
    wiki_1_6_text: Text = "Content reads every note on each keystroke.";
    wiki_2_title: Text = "Editing";
    wiki_2_1_label: Text = "Viewing";
    wiki_2_1_text: Text = "A note opens read-only; you can select and copy.";
    wiki_2_2_label: Text = "Editing";
    wiki_2_2_text: Text = "Opens the note to edit; one Save writes title and text.";
    wiki_2_3_label: Text = "[\u{21A9}] [\u{21AA}]  Undo and Redo";
    wiki_2_3_text: Text = "Takes back or redoes a change, while editing.";
    wiki_2_4_label: Text = "Right-click menu";
    wiki_2_4_text: Text = "Copy; Paste too while editing.";
    wiki_2_5_label: Text = "Unsaved Changes";
    wiki_2_5_text: Text = "Asked before leaving an edited note: save or discard.";
    wiki_3_title: Text = "Exchange";
    wiki_3_1_label: Text = "Send";
    wiki_3_1_text: Text = "Writes the note to a file encrypted for one contact.";
    wiki_3_2_label: Text = "Get";
    wiki_3_2_text: Text = "Opens an .agasec exchange file.";
    wiki_3_3_label: Text = "My Identity";
    wiki_3_3_text: Text = "Your public key, to share; [Copy] copies it.";
    wiki_3_4_label: Text = "Contacts";
    wiki_3_4_text: Text = "[Verify] asks you to confirm the fingerprint you checked.";
    wiki_3_5_label: Text = "Add Contact";
    wiki_3_5_text: Text = "A name and their agamem1\u{2026} key.";
    /// The Exchange section's last line, under no term (disclaimer 5,
    /// 2026-12-07).
    wiki_3_note: Text = "AgamemLock never sends files; you pass them on and verify each contact yourself.";
    wiki_4_title: Text = "Settings";
    wiki_4_1_label: Text = "Auto-lock";
    wiki_4_1_text: Text = "A countdown from unlock, not an idle timer.";
    wiki_4_2_label: Text = "Master Password";
    wiki_4_2_text: Text = "Changes the password the vault opens with.";
    wiki_4_3_label: Text = "TPM Protection";
    wiki_4_3_text: Text = "Ties the vault to this computer's chip.";
    wiki_4_4_label: Text = "Backup vault";
    wiki_4_4_text: Text = "A copy that needs its password and recovery code.";
    wiki_4_5_label: Text = "Restore vault";
    wiki_4_5_text: Text = "Replaces the vault with a backup.";
    wiki_4_6_label: Text = "The flame";
    wiki_4_6_text: Text = "Bottom-right; destroys the vault after two confirmations.";
    wiki_4_7_label: Text = "Help row";
    wiki_4_7_text: Text = "Shortcuts, this wiki, and About.";
    wiki_4_8_label: Text = "Vault Info";
    wiki_4_8_text: Text = "Usage, vault ID, creation date; copies the folder path.";
    wiki_4_9_label: Text = "Screenshot prevention";
    wiki_4_9_text: Text = "On by default, can be turned off in Settings; left out of captures.";
    wiki_5_title: Text = "Passwords";
    wiki_5_1_label: Text = "Every new password";
    wiki_5_1_text: Text = "12+ with A-Z, a-z, 0-9 and a symbol, or 20+ of anything.";
    wiki_5_2_label: Text = "Never";
    wiki_5_2_text: Text = "One character 3 times in a row, or a non-ASCII character.";
    wiki_6_title: Text = "Status bar and always on";
    wiki_6_1_label: Text = "[\u{1F512}]  Lock";
    wiki_6_1_text: Text = "Locks now and clears the clipboard.";
    wiki_6_2_label: Text = "auto-lock countdown";
    wiki_6_2_text: Text = "Time left before the vault locks itself.";
    wiki_6_3_label: Text = "Clipboard clears itself";
    wiki_6_3_text: Text = "30 seconds after a copy, or at once on lock.";
    wiki_6_5_label: Text = "Wrong-password delay";
    wiki_6_5_text: Text = "Up to eight hours; the count is in the vault.";
    wiki_6_6_label: Text = "Auto-lock countdown";
    wiki_6_6_text: Text = "Turns red in its last minute.";
    about_1_title: Text = "What it is";
    about_1_text: Text = "An encrypted notepad: your notes in one encrypted file on this computer. Forget the master password and nobody can recover them \u{2014} not you, not the author.";
    about_2_title: Text = "Offline";
    about_2_text: Text = "No network code: no internet access, account, cloud or telemetry.";
    about_3_title: Text = "Vault and backups";
    about_3_text: Text = "Argon2id (256 MiB per guess) and XChaCha20-Poly1305. A backup needs its own password and a recovery code; neither opens it alone.";
    about_4_title: Text = "TPM binding";
    about_4_text: Text = "Optional; ties the vault to this computer's TPM 2.0. It limits where the vault opens and is not a second factor.";
    about_5_title: Text = "Secure exchange";
    about_5_text: Text = "One note to one contact as an .agasec file: X25519 key agreement, signed with Ed25519, encrypted for their key alone.";
    info_on: Text = "On";
    info_off: Text = "Off";
    /// `{version}` and `{licence}` are the package's own; the platform line is a
    /// fact and the author's name is a name.
    about_footer: Text = "Windows 10/11, x86-64 and ARM64 \u{00B7} Version {version} \u{00B7} Licence: {licence} \u{00B7} Author: Roman Ivat";
    /// About's legal line under the footer (`L1`, 2026-12-14): the GPL's
    /// appropriate legal notice — free to share and change, no warranty — the
    /// audit disclaimer, and the user's responsibility for use.
    about_legal: Text = "Free software: you may share and change it under GPL-3.0-only. It comes without any warranty and has not been independently audited; how you use it is your responsibility.";

    // ── Window chrome and note list (composed) ──

    /// "Step X of N" in a stepped window's navigation row.
    step_label: Text = "Step {x} of {n}";
    /// The note-list header's `[Edit]` button, and with [`note_save`] its
    /// `[Save]`: a 40 px button at 11 px, painted in the heavier medium cut
    /// under the pointer, with 1 px each side for the hint ring — 38 px of
    /// label. A language whose word is wider uses its short form with a
    /// period ("Редаг."), the short form in its glossary; prose names the
    /// button by its full word. `note_list::tests` measures every state.
    ///
    /// [`note_save`]: Catalogue::note_save
    note_edit: Text = "Edit";
    /// The `[Save]` that replaces `[Edit]` in edit mode; see [`note_edit`].
    /// Not [`common_save`], which labels the dialogs' wider buttons in full.
    ///
    /// [`note_edit`]: Catalogue::note_edit
    /// [`common_save`]: Catalogue::common_save
    note_save: Text = "Save";
    /// The editor pane when no note is selected.
    editor_select_note: Text = "Select a note from the list";
    /// The empty editor's hint; "Save" names the button.
    editor_hint: Text = "Edit your note, then press Save.";
    /// The editor's and the viewer's right-click menu.
    menu_copy: Text = "Copy";
    menu_paste: Text = "Paste";
    /// The search bar's checkbox that widens the search to note bodies. It
    /// has about 52 px at 9.5 px (`note_list::CONTENT_W`): one short word.
    search_content: Text = "Content";
    /// The search box's placeholder, shown while it is empty.
    search_hint: Text = "Search\u{2026}";
    filter_tag_tooltip: Text = "Show only the notes with one tag";
    filter_clear_tooltip: Text = "Show every tag";
    /// SECURITY: the cost of ticking "Content", stated on the frame it is
    /// ticked. Must keep both facts: a copy of every note, held in memory.
    content_search_notice: Text =
        "\u{26A0} Content search active \u{2014} a copy of every note is held in memory while enabled.";
    /// The status bar's answer to something refused while an operation runs:
    /// one whole sentence per operation.
    wait_until_unlock: Text = "Wait until the unlock finishes.";
    wait_until_create: Text = "Wait until the new vault finishes.";
    wait_until_open_backup: Text = "Wait until opening the backup finishes.";
    wait_until_restore: Text = "Wait until the restore finishes.";
    wait_until_backup: Text = "Wait until the backup finishes.";
    wait_until_change_password: Text = "Wait until the password change finishes.";
    wait_until_enable_tpm: Text = "Wait until enabling TPM protection finishes.";
    wait_until_disable_tpm: Text = "Wait until disabling TPM protection finishes.";
    /// The Settings row that turns screen-capture protection on (`REL-04`); it
    /// names the direction it would take, like the TPM row, and its tick box
    /// says whether protection is on.
    settings_enable_capture: Text = "Block Screen Capture";
    settings_disable_capture: Text = "Allow Screen Capture";
    enable_capture_title: Text = "Block Screen Capture";
    disable_capture_title: Text = "Allow Screen Capture";
    capture_blocks: Text = "While this vault is open, Windows hides the AgamemLock window from screenshots, screen recording and screen sharing.";
    /// Honest-claims: capture exclusion is best-effort and does not stop a
    /// camera (ARCHITECTURE.md §6.6, §16).
    capture_limits: Text = "It cannot stop a camera or a phone pointed at the screen. Some systems refuse it \u{2014} remote desktop, some virtual machines and drivers; the status bar then says so.";
    /// Where the setting lives, and the lock-screen rule (`REL-04`).
    capture_stored: Text = "The setting is kept inside the encrypted vault, so it travels with backups. With no vault open, nothing is hidden.";
    capture_enter_enable: Text = "Enter master password to block screen capture:";
    capture_on_state: Text = "On \u{2014} this window is hidden from screen capture";
    capture_allowing: Text = "Allowing screen capture lets screenshots, recordings and screen sharing show this window, notes included.";
    capture_enter_disable: Text = "Enter master password to allow screen capture:";
    capture_state_on: Text = "Screen capture is blocked while this vault is open.";
    capture_state_off: Text = "Screen capture is allowed.";
    capture_not_saved: Text = "Not saved: the setting is unchanged.";
    wait_until_enable_capture: Text = "Wait until blocking screen capture finishes.";
    wait_until_disable_capture: Text = "Wait until allowing screen capture finishes.";

    /// The message box a second start shows (Windows only). "AgamemLock" is
    /// the product's name and stays as it is.
    #[cfg_attr(not(target_os = "windows"), allow(dead_code))]
    already_running: Text = "AgamemLock is already running.";
    #[cfg_attr(not(target_os = "windows"), allow(dead_code))]
    already_running_with_file: Text =
        "AgamemLock is already running. Please open the file from inside AgamemLock.";
    /// The message box a failed startup self-test shows before the process
    /// exits (Windows only; `verify_crypto_or_exit`). It names no primitive:
    /// stderr carries those for a developer.
    #[cfg_attr(not(target_os = "windows"), allow(dead_code))]
    selftest_failed: Text = "AgamemLock cannot start: this copy failed its cryptographic self-test, so it could not read or write vaults correctly. Your vault file has not been touched. Reinstall AgamemLock from the Microsoft Store.";
    /// The message box shown when the window cannot be created (Windows only;
    /// `main`, `BUG-21`). `error` is the renderer's own reason, in English.
    #[cfg_attr(not(target_os = "windows"), allow(dead_code))]
    window_failed: Text = "AgamemLock could not open its window and has to close. Restart the computer, install the updates for Windows and for the graphics driver, and try again. Reason: {error}";

    // ── Messages of the modules the decryptor shares, and of the security and
    //    backup modules ────────────────────────────────────────────────────────
    //
    // Each English text is, character for character, the message its module
    // writes, with every runtime part as a named placeholder: `core_message`
    // recognises a message by matching it against these, and a test holds
    // every message those modules can produce to having one.

    /// Where a vault, file or note label is shown with the reason it failed:
    /// the file's name first, then the reason.
    file_and_error: Text = "{name}: {error}";
    core_err_auth: Text = "Vault integrity verification failed.";
    core_err_malformed: Text =
        "This file is not a readable AgamemLock vault. It may be damaged, incomplete, or not an AgamemLock file at all.";
    core_err_recovery_code_required: Text =
        "This backup needs its recovery code as well as the password.";
    core_err_legacy_format: Text =
        "This vault was created with an older version of AgamemLock and cannot be opened. Please create a new vault.";
    core_err_damaged_body: Text = "The password is correct; this vault's contents are damaged.";
    core_err_vault_damaged: Text =
        "The password is correct; this vault file's contents are damaged. Recover from an interrupted save or vault-safety copy in the vault folder, or from a backup.";
    core_err_wrong_password: Text = "Wrong password.";
    /// Says only that one of the two is wrong: the two are checked together, so nothing knows which.
    core_err_wrong_password_or_code: Text = "The password or the recovery code is wrong.";
    core_tpm_key_not_found: Text =
        "TPM key not found. If the TPM was cleared, this vault cannot be recovered.";
    core_hardware_bound: Text = "This vault is hardware-bound to a different machine.";
    core_appdata_not_set: Text = "APPDATA / LOCALAPPDATA environment variable not set";
    core_cannot_read_vault: Text = "cannot read vault: {error}";
    core_vault_destroyed: Text = "Not written: a panic wipe has destroyed this vault directory.";
    core_destination_is_vault: Text =
        "Not saved: this file is the vault in use. Choose another name or folder.";
    core_copy_needs_name: Text = "a copy needs a file name";
    core_cannot_create_copy: Text = "cannot create the copy: {error}";
    core_cannot_copy: Text = "cannot copy: {error}";
    core_copy_names_taken: Text = "every name for a copy made this second is taken ({n} tried)";
    core_atomic_rename_failed: Text = "atomic rename failed: {error}";
    core_cannot_create_vault_dir: Text = "cannot create vault directory: {error}";
    core_cannot_set_dir_permissions: Text = "cannot set directory permissions: {error}";
    core_cannot_create_temp: Text = "cannot create temp file: {error}";
    core_cannot_write_temp: Text = "cannot write temp file: {error}";
    core_fsync_failed: Text = "fsync failed: {error}";
    core_cannot_create_dir: Text = "cannot create directory: {error}";
    core_destination_needs_name: Text = "a destination needs a file name";
    core_cannot_create_file: Text = "cannot create file: {error}";
    core_cannot_write_file: Text = "cannot write file: {error}";
    core_vault_dir_unresolved: Text = "the vault directory did not resolve: {error}";
    core_vault_file_unreadable: Text =
        "a vault-format file in the vault directory could not be read";
    core_vault_dir_unlisted: Text = "the vault directory could not be listed: {error}";
    core_vault_dir_entry_unreadable: Text = "a vault directory entry could not be read: {error}";
    core_vault_file_bad_header: Text =
        "a vault-format file in the vault directory has an unreadable header";
    core_vault_rewritten: Text =
        "Not saved: the vault file was changed after this session opened it (a new password, a TPM change or a restore). Lock and unlock again to continue.";
    core_not_tpm_protected: Text = "This vault is not TPM-protected.";
    core_invalid_vault_name: Text = "Invalid vault name";
    core_invalid_tpm_key_name: Text = "Invalid TPM key name";
    core_code_and_hardware: Text =
        "a container cannot require a recovery code and be hardware-bound";
    core_cannot_move_recovered: Text = "cannot move the recovered save: {error}";
    core_cannot_remove_temp: Text = "cannot remove the temp file: {error}";
    core_temp_changed: Text = "the temp file changed after it was read";
    core_copy_not_read_back: Text = "{why}; the copy at {path} could not be read back";
    core_copy_kept: Text =
        "{why}; the copy at {path} was kept: it is the only file holding those bytes";
    core_interrupted_save_not_moved: Text =
        "Your password opens a save that was interrupted, but it could not be put in place, so nothing was changed and this attempt was counted. Check that the vault folder can be written, then try again.";
    core_interrupted_save_not_promoted: Text =
        "A save that was interrupted could not be put in place, so your vault was opened as it stands. The interrupted save is still beside it: the next unlock tries again, and a save before then replaces it.";
    core_promotion_declined: Text =
        "Nothing was changed: the vault in place was not replaced and the interrupted save was left where it is. Try the password the vault in place opens with.";
    core_interrupted_save_left: Text =
        "An interrupted save beside your vault could not be moved. Your next save replaces it.";
    core_recovered_old_kept: Text = "Interrupted save recovered. Old vault kept as {name}.";
    core_older_save_kept: Text = "An older interrupted save was found; kept as {name}.";
    core_unreadable_save_kept: Text = "An unreadable interrupted save was kept as {name}.";
    core_save_restored: Text =
        "A save was interrupted. The complete copy left beside your vault has been restored — enter your password to check it.";
    /// {date} is a UTC time stamp, e.g. 2026-12-05 14:30 UTC.
    core_save_restored_from: Text =
        "A save was interrupted. The complete copy from {date} has been restored — enter your password to check it.";
    core_invalid_public_key: Text = "invalid public key: {error}";
    core_signature_failed: Text = "signature verification failed";
    /// agamem1 is the key format's prefix: not translated.
    core_key_prefix: Text = "Key must start with 'agamem1'";
    core_invalid_base58: Text = "invalid base58: {error}";
    core_key_length: Text = "expected 64 bytes, got {n}";
    /// Before a key is derived: the memory the derivation needs is not free.
    /// {mib} is a number of mebibytes.
    core_not_enough_memory: Text = "Not enough memory to unlock. AgamemLock needs about {mib} MiB free to derive the vault key. Close some applications and try again.";
    core_clipboard_access_failed: Text = "clipboard access failed: {error}";
    core_clipboard_read_failed: Text = "clipboard read failed: {error}";
    core_clipboard_clear_failed: Text = "clipboard clear failed: {error}";
    core_vault_file_gone: Text =
        "a vault-format file in the vault directory was gone before it could be read";
    core_vault_file_unopened: Text =
        "a vault-format file in the vault directory could not be opened";
    core_encryption_failed: Text = "encryption failed";
    core_tag_mismatch: Text = "decryption failed: authentication tag mismatch";
    core_code_length: Text = "A recovery code has {chars} characters; this one has {found}.";
    core_code_symbol: Text = "That is not a recovery code: it contains a character no code uses.";
    core_code_not_canonical: Text =
        "That is not a recovery code this application could have produced.";
    core_code_check: Text =
        "That recovery code has a typing mistake in it. Check it and try again.";
    core_vault_full: Text = "Vault is full (max {max} notes).";
    core_title_too_long: Text = "Title must be {max} characters or fewer.";
    core_title_empty: Text = "Title must not be empty.";
    core_content_too_long: Text = "Content must be {max} characters or fewer.";
    core_note_not_found: Text = "Note not found.";
    core_duplicate_title: Text = "A note with this name already exists.";
    core_contacts_full: Text = "Contact book is full (max {max} contacts).";
    core_contact_name_too_long: Text = "Contact name must be {max} characters or fewer.";
    core_tag_name_too_long: Text = "A tag name must be {max} characters or fewer.";
    core_duplicate_tag: Text = "Two tags cannot have the same name.";
    core_vault_implausibly_large: Text = "vault file is implausibly large";
    core_cannot_read_vault_file: Text = "cannot read vault file: {error}";
    core_not_a_container: Text = "the vault file is not a readable container";
    core_cannot_open_vault_file: Text = "cannot open vault file: {error}";
    core_cannot_seek_vault_file: Text = "cannot seek vault file: {error}";
    core_cannot_write_trailer: Text = "cannot write counter trailer: {error}";
    core_cannot_truncate_vault_file: Text = "cannot truncate vault file: {error}";
    core_fsync_vault_file_failed: Text = "fsync vault file failed: {error}";
    core_cannot_stat_vault_file: Text = "cannot stat vault file: {error}";
    core_unchargeable: Text =
        "The vault file cannot be written, so this attempt cannot be recorded. Restore write access to the vault file, then try again.";
    core_not_a_container_long: Text =
        "The vault file is damaged: it is not a readable AgamemLock vault. Restore from a backup to recover it.";
    core_no_machine_id: Text = "this machine has no stable identifier to key the counter with";
    core_pw_ascii_note: Text =
        "ASCII only, because a password typed under a different keyboard layout would not match when you need it most.";
    /// The numbers are the policy's two floors; they do not change per language.
    core_pw_too_short: Text = "Minimum 12 characters, or 20 with no other rules";
    core_pw_not_ascii: Text = "ASCII only (English letters, digits, symbols)";
    core_pw_no_upper: Text = "Needs an uppercase letter (A-Z)";
    core_pw_no_lower: Text = "Needs a lowercase letter (a-z)";
    core_pw_no_digit: Text = "Needs a digit (0-9)";
    core_pw_no_special: Text = "Needs a special character (!@# ...)";
    core_pw_repeated: Text = "No character 3 times in a row (aaa, 111)";
    /// The password checklist, one line per rule.
    core_pw_rule_length: Text = "At least 12 characters, or 20 with no other rules";
    core_pw_rule_upper: Text = "One uppercase letter (A-Z)";
    core_pw_rule_lower: Text = "One lowercase letter (a-z)";
    core_pw_rule_digit: Text = "One digit (0-9)";
    core_pw_rule_special: Text = "One special character  (!@# ...)";
    core_pw_rule_repeat: Text = "No character 3 times in a row";
    /// Must keep both halves: what is lost (capture) and what still holds (the vault is open, nothing else changed).
    core_capture_warning: Text =
        "Screen capture is not blocked: this window can be captured or shared. Vault still open.";
    core_tpm_not_available: Text = "TPM 2.0 is not available on this machine";
    core_tpm_seal_failed: Text = "TPM seal failed: {error}";
    core_hardware_bound_detail: Text =
        "This vault is hardware-bound to a different machine. ({error})";
    core_tpm_delete_failed: Text = "TPM key deletion failed: {error}";
    core_tpm_not_owned: Text =
        "TPM key left in place: it could not be shown to be one AgamemLock created";
    core_tpm_unseal_failed: Text = "Decryption failed — wrong machine or TPM cleared";
    core_wipe_stat: Text = "wipe: cannot stat: {error}";
    core_wipe_delete: Text = "wipe: cannot delete: {error}";
    core_wipe_rewind: Text = "wipe: cannot rewind: {error}";
    core_wipe_write: Text = "wipe: write error: {error}";
    core_wipe_flush: Text = "wipe: flush error: {error}";
    core_wipe_sync: Text = "wipe: sync error: {error}";
    core_wipe_open: Text = "wipe: cannot open: {error}";
    core_cannot_create_safety: Text = "cannot create safety backup: {error}";
    core_exchange_too_large: Text =
        "This exchange file is too large: a single-note .agasec file is at most 1 MiB.";
    core_exchange_decrypt_failed: Text = "decryption failed — wrong key or tampered file";
    core_exchange_payload_too_large: Text = "exchange payload too large for a single note";
    core_exchange_invalid_note: Text = "invalid note: {error}";
    /// ZELDASEC is a format name: not translated.
    core_exchange_old_format: Text =
        "This file uses the old ZELDASEC format which is no longer supported. Ask the sender to re-send using the updated AgamemLock.";
    core_exchange_too_short: Text = "file too short";
    core_exchange_file_too_large: Text = "file too large for a single-note exchange file";
    core_exchange_not_agasec: Text = "not an AGASEC file";
    core_exchange_version: Text = "unsupported AGASEC version: {version}";
    core_exchange_not_addressed: Text = "this file is not addressed to you";
    core_exchange_replay_window: Text = "message timestamp outside the ±7-day replay window";
}

/// The templates [`super::core_message`] recognises: every message the
/// decryptor's shared modules and the security and backup modules can put in
/// front of the user, read from the English catalogue as the pattern and from
/// the language in use as the result.
pub(super) static CORE: [fn(&Catalogue) -> Text; 131] = [
    |c| c.core_err_auth,
    |c| c.core_err_malformed,
    |c| c.core_err_recovery_code_required,
    |c| c.core_err_legacy_format,
    |c| c.core_err_damaged_body,
    |c| c.core_err_vault_damaged,
    |c| c.core_err_wrong_password,
    |c| c.core_err_wrong_password_or_code,
    |c| c.core_tpm_key_not_found,
    |c| c.core_hardware_bound,
    |c| c.core_appdata_not_set,
    |c| c.core_cannot_read_vault,
    |c| c.core_vault_destroyed,
    |c| c.core_destination_is_vault,
    |c| c.core_copy_needs_name,
    |c| c.core_cannot_create_copy,
    |c| c.core_cannot_copy,
    |c| c.core_copy_names_taken,
    |c| c.core_atomic_rename_failed,
    |c| c.core_cannot_create_vault_dir,
    |c| c.core_cannot_set_dir_permissions,
    |c| c.core_cannot_create_temp,
    |c| c.core_cannot_write_temp,
    |c| c.core_fsync_failed,
    |c| c.core_cannot_create_dir,
    |c| c.core_destination_needs_name,
    |c| c.core_cannot_create_file,
    |c| c.core_cannot_write_file,
    |c| c.core_vault_dir_unresolved,
    |c| c.core_vault_file_unreadable,
    |c| c.core_vault_dir_unlisted,
    |c| c.core_vault_dir_entry_unreadable,
    |c| c.core_vault_file_bad_header,
    |c| c.core_vault_rewritten,
    |c| c.core_not_tpm_protected,
    |c| c.core_invalid_vault_name,
    |c| c.core_invalid_tpm_key_name,
    |c| c.core_code_and_hardware,
    |c| c.core_cannot_move_recovered,
    |c| c.core_cannot_remove_temp,
    |c| c.core_temp_changed,
    |c| c.core_copy_not_read_back,
    |c| c.core_copy_kept,
    |c| c.core_interrupted_save_not_moved,
    |c| c.core_interrupted_save_not_promoted,
    |c| c.core_promotion_declined,
    |c| c.core_interrupted_save_left,
    |c| c.core_recovered_old_kept,
    |c| c.core_older_save_kept,
    |c| c.core_unreadable_save_kept,
    |c| c.core_save_restored,
    |c| c.core_save_restored_from,
    |c| c.core_invalid_public_key,
    |c| c.core_signature_failed,
    |c| c.core_key_prefix,
    |c| c.core_invalid_base58,
    |c| c.core_key_length,
    |c| c.core_not_enough_memory,
    |c| c.core_clipboard_access_failed,
    |c| c.core_clipboard_read_failed,
    |c| c.core_clipboard_clear_failed,
    |c| c.core_vault_file_gone,
    |c| c.core_vault_file_unopened,
    |c| c.core_encryption_failed,
    |c| c.core_tag_mismatch,
    |c| c.core_code_length,
    |c| c.core_code_symbol,
    |c| c.core_code_not_canonical,
    |c| c.core_code_check,
    |c| c.core_vault_full,
    |c| c.core_title_too_long,
    |c| c.core_title_empty,
    |c| c.core_content_too_long,
    |c| c.core_note_not_found,
    |c| c.core_duplicate_title,
    |c| c.core_contacts_full,
    |c| c.core_contact_name_too_long,
    |c| c.core_tag_name_too_long,
    |c| c.core_duplicate_tag,
    |c| c.core_vault_implausibly_large,
    |c| c.core_cannot_read_vault_file,
    |c| c.core_not_a_container,
    |c| c.core_cannot_open_vault_file,
    |c| c.core_cannot_seek_vault_file,
    |c| c.core_cannot_write_trailer,
    |c| c.core_cannot_truncate_vault_file,
    |c| c.core_fsync_vault_file_failed,
    |c| c.core_cannot_stat_vault_file,
    |c| c.core_unchargeable,
    |c| c.core_not_a_container_long,
    |c| c.core_no_machine_id,
    |c| c.core_pw_ascii_note,
    |c| c.core_pw_too_short,
    |c| c.core_pw_not_ascii,
    |c| c.core_pw_no_upper,
    |c| c.core_pw_no_lower,
    |c| c.core_pw_no_digit,
    |c| c.core_pw_no_special,
    |c| c.core_pw_repeated,
    |c| c.core_pw_rule_length,
    |c| c.core_pw_rule_upper,
    |c| c.core_pw_rule_lower,
    |c| c.core_pw_rule_digit,
    |c| c.core_pw_rule_special,
    |c| c.core_pw_rule_repeat,
    |c| c.core_capture_warning,
    |c| c.core_tpm_not_available,
    |c| c.core_tpm_seal_failed,
    |c| c.core_hardware_bound_detail,
    |c| c.core_tpm_delete_failed,
    |c| c.core_tpm_not_owned,
    |c| c.core_tpm_unseal_failed,
    |c| c.core_wipe_stat,
    |c| c.core_wipe_delete,
    |c| c.core_wipe_rewind,
    |c| c.core_wipe_write,
    |c| c.core_wipe_flush,
    |c| c.core_wipe_sync,
    |c| c.core_wipe_open,
    |c| c.core_cannot_create_safety,
    |c| c.core_exchange_too_large,
    |c| c.core_exchange_decrypt_failed,
    |c| c.core_exchange_payload_too_large,
    |c| c.core_exchange_invalid_note,
    |c| c.core_exchange_old_format,
    |c| c.core_exchange_too_short,
    |c| c.core_exchange_file_too_large,
    |c| c.core_exchange_not_agasec,
    |c| c.core_exchange_version,
    |c| c.core_exchange_not_addressed,
    |c| c.core_exchange_replay_window,
];
