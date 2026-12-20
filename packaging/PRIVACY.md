# AgamemLock — privacy policy and support contact

**AgamemLock privacy policy**

AgamemLock is an offline encrypted notepad for Windows. It contains no network
code: it makes no internet connection, has no account and no sign-in, and sends
nothing to its author or to anyone else. It does not collect personal
information. AgamemLock is open-source software, so every statement here can be
checked against its public source code.

**Who is responsible.** AgamemLock is published by Roman Ivat, an individual,
who is responsible for this policy and for the support address below.

**What the app stores, and where.** Everything AgamemLock keeps stays on your
computer:

- Your notes, contacts, keys and settings — including the auto-lock time and
  whether screen capture is blocked — are in one encrypted vault file in the
  app's own folder. Two things in that file are not encrypted: the vault name
  you chose, and the count of failed unlock attempts with the time of the last
  one (protected against tampering, not hidden).
- The interface language is in a small plain-text file in the same folder.
- When you restore a backup, the vault it replaces is kept in the same folder as
  a safety copy, unless you delete it. If a save is interrupted, the folder can
  also hold a copy of the vault file. Each copy is no more readable than the
  vault itself.
- When a password is tried on a backup and fails, a counter of those attempts is
  kept in your own Windows user registry
  (HKEY_CURRENT_USER\Software\AgamemLock), protected with Windows Data
  Protection, until the backup is opened.
- If you turn on TPM protection, Windows creates a key in this computer's TPM,
  named "AgamemLock-" followed by a random identifier.
- Backups and exchange files are written only where you choose to save them.
- Text you copy goes to the Windows clipboard. AgamemLock asks Windows to keep
  it out of clipboard history and the cloud clipboard, as far as Windows lets it
  (if another program is holding the clipboard at that moment, the copy is made
  without that request), and clears it after 30 seconds or when the vault locks,
  unless you have copied something else since.

**Uninstalling** the app deletes its folder — the vault, the language file and
any copies included — and Windows removes the registry entry with it. Backups
and exchange files you saved elsewhere are not touched. A TPM key is not
removed by uninstalling: turn TPM protection off in Settings first.

**Microsoft.** Microsoft distributes AgamemLock through the Microsoft Store and
processes data about its acquisition, download, installation and updates under
the Microsoft Privacy Statement.

**Crash reports.** If the app crashes, Windows may send an error report to
Microsoft, as your Windows diagnostic-data settings allow. AgamemLock asks
Windows to leave the app's heap memory out of such reports, and to leave out
the memory that holds its encryption keys. When the crash is an error in the
app's own code, the app also erases the open vault, its keys and any passwords
you typed from its memory before it closes. It cannot guarantee that a report
holds none of your data: Windows decides what a report collects, some data can
be in memory these measures do not reach, and an administrator, a debugger or
other software can still record the app's memory. Microsoft gives every Store
publisher reports in Partner Center, such as download counts and crash
statistics. The author uses only these aggregate statistics and does not
download or open crash dump (CAB) files. AgamemLock itself sends nothing.

**Support and privacy questions:** ivatroman@protonmail.com. If you write, your
e-mail address and your message are used only to answer you, and are deleted
once they are no longer needed for that. You can ask at any time for them to be
deleted.

---

## For the owner: what this file is, and how every sentence was checked

**The text above the rule is what goes into Partner Center**, pasted whole into
*Properties → Privacy policy*. Microsoft's
"Support info section" page (learn.microsoft.com,
`windows/apps/publish/publish-your-app/msix/support-info`, checked
2026-12-06) says a privacy policy can be given as a link **or** as text
("you can also provide the privacy policy text directly"), and names **no
length limit** for it. It is **required** for this app: Store Policy 10.5.1
(`windows/apps/publish/store-policies`, updated 2026-09-15) says "Product types
that inherently have access to Personal Information must always have privacy
policies. These include … Desktop Bridge and Win32 products" — and an MSIX
package with `runFullTrust` is one. The same support-info page says "your app
is not covered by any Microsoft privacy policy", which is why the Microsoft
paragraph says only what Microsoft does, under its own statement. The support
address goes into *Support contact info* as well.

**One discrepancy to know before pasting.** The newer "Enter app properties for
your MSIX app" page (`…/msix/enter-app-properties`, updated 2026-12-02) speaks
only of "a valid privacy policy URL", and links to the support-info page above
"for more details" — which is the page that allows text. If the form offers no
text box, host this same text at a public address (where is the owner's
choice) and give its URL; the text does not change.

Each claim, and what it rests on:

| Claim | Basis |
|---|---|
| No network code, nothing sent | `release::nothing_in_the_application_can_network` (`TST-01`): `runFullTrust` only, no networking crate outside the documented allow-list, no socket or HTTP API in the source; ARCHITECTURE.md §14 |
| Notes, contacts, keys, settings in one encrypted file | `VaultPayload` (`notes::model`), every field inside the AEAD; ARCHITECTURE.md §4–§5 |
| Auto-lock and screen capture among them | `VaultPayload::autolock_minutes`, `VaultPayload::screen_capture_protection` (`REL-04`, §6.6) |
| The app's own folder | The package family's `LocalState` (`platform::windows`, ARCHITECTURE.md §4 "Where the vault directory is") |
| Language file beside it | `i18n::pref::FILE` in the vault directory (§4 "Files on disk") |
| Copies after an interrupted save or restore | `vault-safety-<ts>.agamemlock` (a complete vault under the old password) and `vault-unreadable-<ts>.bak` (a copy of a file that would not open) — §4 "Files on disk" |
| Restore counter in HKCU, DPAPI | `platform::machine_store` (`RESTORE_ATTEMPTS_SUBKEY`, `CryptProtectData` at user scope); §4 "Registry state", §6.2 |
| TPM key named `AgamemLock-<uuid>` | `security::tpm::STORE_NAME_PREFIX`, Microsoft Platform Crypto Provider; §5.4 |
| Backups and `.agasec` only where chosen | Every user-chosen path goes through the native picker and `storage::write_bytes_to` (`P-07`) |
| Clipboard: history and cloud excluded, cleared after 30 s or on lock, only our own copy | `security::clipboard` (`M-03` formats `CanIncludeInClipboardHistory`, `CanUploadToCloudClipboard`, `ExcludeClipboardContentFromMonitorProcessing`; `ARCH-03`); §6.5. "Asks Windows" because honouring the formats is Windows' job (a manual check on Windows) |
| Uninstall deletes the folder and the registry entry | ARCHITECTURE.md §8; Microsoft, "Understanding how packaged desktop apps run on Windows" (`windows/msix/desktop/desktop-to-uwp-behind-the-scenes`, updated 2026-09-30): "All writes under HKCU are copied on write to a private per-user, per-app location", and on uninstall "any redirected writes to AppData or the registry" are removed. The manifest opts out of no virtualization |
| A TPM key survives uninstall | `T-10`, ARCHITECTURE.md §8: MSIX has no uninstall hook; `cleanup_orphan_tpm_keys` runs only from the live app |
| Microsoft's role: acquisition, not purchase | The app is free in every market (`REL-06`); "acquisition" is the word Microsoft's market-selection page uses ("your selections here apply only to new acquisitions") |
| Crash reports reach Windows' own error reporting | `panic = "abort"` in the release profile, so a crash ends in Windows Error Reporting; the app has no reporting of its own |
| Heap left out; key memory left out | `security::crash_guard::install` calls `WerSetFlags(WER_FAULT_REPORTING_FLAG_NOHEAP)`; every page-locked key buffer and the Argon2id working set are passed to `WerRegisterExcludedMemoryBlock` (`PRIV-01`, ARCHITECTURE.md §6.4). "Asks Windows" because whether Windows honours them is a manual check on Windows (ARCHITECTURE.md §15) |
| Erased before closing, on an error in the app's own code | The panic hook (release builds only, `cfg(panic = "abort")`) runs `App`'s crash wipe — the vault, the session key, every password and editor buffer — and zeroes the registered key buffers before the abort; `app::tests::the_crash_wipe_clears_the_vault_and_every_secret_buffer`. A crash that is not a Rust panic (an access violation, a fault in Windows or a driver) does not run it, hence "when the crash is an error in the app's own code" |
| No guarantee | ARCHITECTURE.md §6.4, "Residual risk": stack temporaries, egui's text cache, a worker's half-finished job, `LocalDumps`, debuggers, Task Manager, hibernation and the page file |
| Aggregate statistics only; no CAB files | The owner's decision of 2026-12-06 (`PRIV-01`). Partner Center's Health report (`partner-center/insights/health-report`, updated 2025-01-31) offers publishers crash data, "stack traces and/or CAB files" where applicable; this sentence is a commitment about what the author does with them, which no code can check |
| Publisher named as the one responsible | `L3` (2026-12-14): the controller of the only personal data the project ever handles — a support e-mail — is named, as data-protection law asks of whoever answers it |
| Support mail used only to answer, deleted when no longer needed, deletable on request | The owner's decisions (2026-12-06; deletion `L3`, 2026-12-14); no fixed period is promised, because none was decided |
| Open source | The source is public under GPL-3.0-only (`LICENSE`, `COPYRIGHT`), decided 2026-12-14 |

**What it deliberately does not say.** It does not name the emergency decryptor
(an owner-only tool, `REL-01`), and it promises no protection the app does not
give: screen-capture blocking is described as a stored setting, not as a
guarantee.

Why the file lives here rather than in the repository root: it is submission
material for one directory, beside `packaging/msix/AppxManifest.xml` (as the
release guide and the manual test plan were, before they moved to the owner's
private repository on 2026-12-14), so `ROOT_MARKDOWN` in `src/docs.rs` gains
nothing. The repository has been public since 2026-12-14, so this file
could be linked; the text is still pasted, because Partner Center accepts it
(above) and a pasted policy does not depend on a file path or a repository
staying where it is. The address is the one `README.md` already carries for
security reports; there is one address, not a second to keep in step.
