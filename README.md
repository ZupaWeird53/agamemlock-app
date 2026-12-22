# AgamemLock

**Windows 10/11 · x86-64 and ARM64 · Offline · 599 × 414 fixed window · v4.0.1**

AgamemLock is an offline encrypted notepad for Windows. It keeps passwords, keys,
recovery phrases and anything else you would rather not put in a cloud notes app
in a single encrypted file on your own machine. There is no account, no sync, no
server and no network code anywhere in the binary. By design, the vault is
decrypted only while the application is open, only in memory, and only with a
password you chose (where Windows can still move memory to disk is in
ARCHITECTURE.md §6.4). One encrypted note can also be sent to a specific person
with no shared password.

**If you lose the master password, nobody can recover the vault.** What the
product is not — a password manager, a TOTP generator, an attachment store,
anything with network code, anything deniable — is listed, each as an absence
verified in the code, in [ARCHITECTURE.md](ARCHITECTURE.md) §1.

> **This file is the entry point, not the behaviour reference.** It says *what*
> is used and *where* it lives in this repository. For *how it works, why, and
> what it does not protect*, read **[ARCHITECTURE.md](ARCHITECTURE.md)** — that
> is the single reference for current behaviour, and a behaviour fact lives
> there and nowhere else.

---

## Which document answers which question

| Your question | Document |
|---|---|
| How does the container format / throttle / backup recovery code / panic wipe actually work? What is the threat model? What does it *not* protect? | **[ARCHITECTURE.md](ARCHITECTURE.md)** |
| Where is a given file, which crate does what, what is the Store identity? | this file |
| What licence is it under, and what may I do with the name and the logo? | **[LICENSE](LICENSE)** (GPL-3.0) and **[COPYRIGHT](COPYRIGHT)** (the notice and the additional terms) |
| What changed in a release? | The repository's tags and commit history. A tag's GitHub Release is a draft build record for the owner and is never published (§14 of ARCHITECTURE.md) |
| What does the Store submission say about privacy? | **[packaging/PRIVACY.md](packaging/PRIVACY.md)** |
| What does the Store listing say, in each language? | **[packaging/STORE_LISTING.md](packaging/STORE_LISTING.md)** |

---

## How to read this repository

### Top level

| Path | What it is |
|---|---|
| `src/` | All Rust source. Two binaries, one source tree — see below |
| `vendor/` | Every transitive dependency's source, committed. `.cargo/config.toml` replaces the crates-io source with it, so a checkout alone rebuilds the shipped binary |
| `assets/fonts/` | IBM Plex Sans (Regular, Medium) and IBM Plex Mono (Regular), compiled in; AgamemLock Sans JP (Regular, Medium), the subset of IBM Plex Sans JP that draws the Japanese catalogue (+~148 KB) |
| `assets/icons/` | `agamemlock.ico` and PNGs at 16–512 px; the MSIX build generates Store assets from `agamemlock_512.png`. Roman Ivat's own work, like `Logo_Agam.png` |
| `assets/fonts/OFL.txt` | The SIL Open Font License 1.1 with the bundled fonts' copyright and Reserved Font Name lines; generated, packaged in the MSIX |
| `packaging/msix/` | `AppxManifest.xml` and `build-msix.ps1` — the Microsoft Store package |
| `packaging/check-runtime.ps1` | Refuses an executable that needs a DLL Windows does not have (`BUG-42`) |
| `packaging/PRIVACY.md` | The Partner Center privacy statement: the English text to paste, above a rule, and below it every claim with the code it rests on |
| `packaging/STORE_LISTING.md` | The Store listing in the six interface languages — description, short description, features, keywords, copyright line — each within Partner Center's field limits, with Microsoft's sources |
| `packaging/translation-review/` | One file per translated language: the reviewer's notes, then every catalogue key and the Store listing beside the English, generated from the catalogues and held to them by a test |
| `.github/workflows/` | `ci.yml` (the gate, on every push to `main` and every pull request), `release.yml` (tag → a draft build record: the two unsigned MSIX packages, the plain `agamemlock.exe` for x64 and ARM64, and the emergency decryptor; never published as a release), `store-package.yml` (by hand, or the `store-package` label on a pull request: both MSIX packages plus the Windows App Certification Kit report). Nothing runs on a schedule |
| `.cargo/config.toml` | Vendored-source replacement, and the procedure for adding or bumping a dependency |
| `.cargo/audit.toml` | The dated `cargo audit` debt register — every acknowledged advisory with its rationale, the date it was analysed and its way out |
| `rust-toolchain.toml` | The pinned compiler (1.97.1), required components, and both Windows targets |
| `Cargo.toml` | The one place a version number is written; dependency tables; profile overrides |
| `build.rs` | `winres`: attaches the Windows icon and version resource |
| `Logo_Agam.png` | The logo embedded in the lock screen — Roman Ivat's own work, as are the icons in `assets/icons/` |
| `THIRD-PARTY-NOTICES.txt` | Every crate and font compiled into the shipped binaries: version, licence, copyright lines and full licence text. Generated (below), packaged in the MSIX, and shown in About → **Licences** as one continuous scroll |
| `LICENSE` | The GNU General Public License, version 3 — AgamemLock is GPL-3.0-only |
| `COPYRIGHT` | The copyright notice and the section 7 additional terms (the name and the logo are not licensed as marks) |

### `src/` — modules and their entry points

| Path | Purpose | Main types / entry points |
|---|---|---|
| `main.rs` | GUI binary entry point; startup order; the pinned Direct3D 12 renderer | `main`, `verify_crypto_or_exit`, `wgpu_options` |
| `app.rs` | Application state, fonts, status messages, clipboard observation | `App`, `SECURITY_NOTICE_SECS`, `DEFAULT_STATUS_SECS`, `build_font_definitions` |
| `jobs.rs` | The worker thread that owns every key derivation | `Job`, `Kind`, `run`, `spawn`, `Pending`, `disable_tpm` |
| `i18n/mod.rs`, `i18n/en.rs` | The interface languages: one compiled-in catalogue per language, the language in use, composition (named placeholders, plural rules), and the translation of the shared modules' English messages where they are shown | `Catalogue`, `Lang`, `t`, `set`, `fill`, `plural`, `core_message` |
| `i18n/es.rs`, `uk.rs`, `de.rs`, `it.rs`, `ja.rs` | The five translations: each catalogue, with its register and glossary in the module documentation | `ES`, `UK`, `DE`, `IT`, `JA` |
| `i18n/pref.rs` | The saved interface language: one `language` file beside the vault | `FILE`, `load`, `save` |
| `i18n/tests.rs` | Catalogue-wide checks: completeness, placeholders, plural forms, glyph coverage of the Japanese subset, strings that must state what a field accepts | — |
| `bin/decrypt.rs` | The emergency read-only decryptor — built from this source and by the release workflow, not part of the Store package | `exit_code_for`, the `EXIT_*` constants |
| `bin/decrypt_security/` | The shim letting the decryptor reuse `security` submodules | — |
| `crypto/kdf.rs` | Argon2id, subkey separation, TPM and recovery-code mixing, the KATs | `SessionKey`, `KdfParams`, `derive_subkeys`, `selftest` |
| `crypto/cipher.rs` | XChaCha20-Poly1305 and its KAT | `encrypt`, `decrypt`, `selftest` |
| `crypto/random.rs` | The only randomness source | `random_salt`, `random_nonce` |
| `crypto/recovery_code.rs` | The 128-bit backup recovery code and its check character | `RecoveryCode` |
| `crypto/ecdh.rs`, `crypto/identity.rs` | X25519 agreement; Ed25519 identity | `IdentityKeypair` |
| `vault/format.rs` | Header layout, parsing, payload (de)serialisation | `HEADER_LEN`, `FORMAT_VERSION`, `LAST_LEGACY_FORMAT_VERSION`, `off`, `VaultHeader` |
| `vault/storage.rs` | Atomic save, the one arbitrary-path atomic write, decode, file locking, the destruction gate | `VAULT_FILE`, `VAULT_TMP`, `TMP_SUFFIX`, `save_vault`, `write_bytes_to`, `decode_vault`, `refuse_if_destroyed` |
| `vault/recovery.rs` | Interrupted-save recovery and its decision table | `UNREADABLE_PREFIX`, `recover_interrupted_save` |
| `vault/integrity.rs`, `vault/error.rs` | Payload integrity; the typed failure enums | `UnlockFailure`, `HeaderError`, `PayloadError` |
| `backup/restore.rs` | Full-vault backup and re-encrypt restore | `SAFETY_PREFIX`, `backup_vault`, `default_vault_backup_name` |
| `backup/secure_exchange.rs` | The `.agasec` point-to-point note exchange and its own wire type | `secure_export`, `secure_import`, `ExchangeNote`, `MAX_EXCHANGE_FILE_BYTES` |
| `security/attempts.rs` | The failed-attempt throttle: trailer and machine-local record | `delay_secs`, `TrailerKey`, `Charge`, `initial_trailer` |
| `security/tpm.rs` | NCrypt hardware binding and the orphan-key sweep | `seal_supplement`, `unseal_supplement`, `KeepSet`, `cleanup_orphan_tpm_keys` |
| `security/wipe.rs` | The panic wipe | `execute_vault_wipe`, `begin_vault_destruction` |
| `security/password.rs` | The password policy, and the one input rule every password goes through (GUI and decryptor) | `MIN_PASSWORD_LEN`, `MIN_LONG_PASSWORD_LEN`, `MAX_RUN`, `validate`, `check`, `normalize_input`, `MAX_PASSWORD_INPUT` |
| `security/clipboard.rs` | Copy channel and auto-clear, and the recovery code's direct, fail-closed write | `CLIPBOARD_CLEAR_AFTER`, `write_recovery_code` |
| `security/autolock.rs` | The auto-lock countdown | `AutoLockTimer` (the choices offered are `ui::dialogs::AUTOLOCK_OPTIONS`) |
| `security/memlock.rs` | `VirtualLock` / `VirtualUnlock` | `lock_memory`, `unlock_memory` |
| `security/crash_guard.rs` | `PRIV-01`: crash reports without secrets — the panic-path wipe, the registered key buffers excluded from Windows Error Reporting, and no heap in a report | `install`, `register_owner`, `turn`, `register_secret`, `CrashWipe` |
| `security/crash_drill.rs` | Development builds only (feature `crash-drill`, refuses a release build): crashes on purpose for the manual WER dump check | `tick`, `Mode` |
| `security/screenshot.rs` | Capture exclusion, applied while a vault whose setting is on is shown (`REL-04`) | `SetWindowDisplayAffinity` call site |
| `security/single_instance.rs` | The SID-derived named mutex | `acquire`, `Acquisition` |
| `security/session_lock.rs` | `M-16`, `BUG-27`: a Windows session lock (`Win+L`) seals the vault, and the end of the session saves, seals and closes — the triggers only. `SEC-05`: keeps the clock going while the window's menu is open | `watch_session_state`, `take_session_lock_signal`, `take_session_end_signal` |
| `security/app_window.rs` | `BUG-34`: which native window is the application's own, for the two modules that have to ask Windows about it | `remember`, `get` |
| `platform/windows.rs` | Vault directory resolution, package detection | `GetCurrentPackageFamilyName` call site |
| `platform/machine_store.rs` | DPAPI + registry for the machine-local counter | `RESTORE_ATTEMPTS_SUBKEY` |
| `notes/model.rs`, `notes/mod.rs` | The note, contact and tag ("section") model, its limits and the payload version | `Note`, `Contact`, `Section`, `SectionNames`, `PAYLOAD_VERSION`, `MAX_NOTES`, `MAX_TITLE_LEN`, `MAX_CONTENT_LEN`, `MAX_CONTACTS`, `MAX_SECTION_NAME_LEN`, `validate_payload`, `validate_note` |
| `ui/main_window.rs` | Top bar, note list, dispatch, the shortcut table | `shortcuts`, `render_topbar`, `TopbarAction` |
| `ui/lock_screen.rs` | The lock screen and the unlock charge | `attempt_unlock` |
| `ui/window.rs` | The one full-area rectangle, its shared `Area`, colours, type scale, chrome (tab strip included), steps and pages every in-scope window uses | `full_area_rect`, `area_id`, `show`, `show_tabbed`, `BODY_FONT`, `Step`, `Pages`, `Tabs` |
| `ui/file_window.rs` | `SEC-03`: the four Windows file windows, each on a thread of its own, so that the locks behind them go on working | `Purpose`, `ask`, `take_answer` |
| `ui/input_order.rs` | `BUG-47`, `BUG-54`: what was typed is in its field before a shortcut or a click acts on it, and a click acts where it was made | `WaitingInput` |
| `ui/frame.rs` | Frame stability: a pass that changed what the screen shows is never presented | `settle_pass`, `LayoutState`, `MAX_PASSES` |
| `ui/frame_trace.rs` | The development-only frame trace (cargo feature `frame-trace`; refuses a release build) | `FrameTrace`, `AGAMEMLOCK_FRAME_TRACE`, `AGAMEMLOCK_FRAME_SCRIPT` |
| `ui/dialogs.rs` | Every dialog and the Settings window | `show_settings_dialog`, `Leave`, `SubDialogAction` |
| `ui/info_screen.rs` | Settings' three help pages and its Vault Info block | `show_help_page`, `vault_info_block`, `VaultInfo`, `wiki`, `WIKI_PAGES` |
| `ui/note_editor.rs`, `ui/note_list.rs`, `ui/identity_dialog.rs`, `ui/theme.rs` | Editor, list (with the tag filter), identity, styling (with the tag colours) | `section_color` |
| `release.rs` | Release invariants | `no_cargo_feature_can_switch_test_code_on`, `the_frame_trace_is_absent_from_every_release_artefact`, `the_crash_drill_is_absent_from_every_release_artefact` |
| `docs.rs` | **`cfg(test)`-only.** The documentation contract | `ROOT_MARKDOWN` |
| `ui/device_loss.rs` | **`cfg(test)`-only.** `BUG-26`: a real window that loses its graphics device and goes on | — |
| `stress/` | Adversarial harnesses and the test-only allocator probe | `alloc_probe`, `hostile_fs`, `vault_decode`, `machine_counter` |

### Where the tests live, and which kind

There is **no `tests/` directory**. Tests are `#[cfg(test)]` child modules beside
the code they test.

| Kind | Where |
|---|---|
| Unit | every module |
| Property (`proptest`) | e.g. `vault::storage::tests::fuzz` |
| Stress / adversarial | `src/stress/*`, and the `*_stress.rs` files beside their subjects |
| Allocator-bounded decode proofs | `stress::alloc_probe` |
| Scanner / pin tests tying a document or table to a constant | `src/docs.rs`, `src/release.rs`, `main_window`'s shortcut tests, `the_exit_code_map_is_a_stable_contract` |

The gate and heavy stress tiers, the measured baseline and what cannot be
verified off Windows are in **[ARCHITECTURE.md](ARCHITECTURE.md)** §15.

---

## Technology and cryptography inventory — current

Versions are the resolved ones from `Cargo.lock`. "Where" names the module or
symbol the call sites are in; the last column links to the section of
**[ARCHITECTURE.md](ARCHITECTURE.md)** that explains the mechanism.

### Cryptography

| Primitive | Crate · version | Features | Purpose | Where | Explained in |
|---|---|---|---|---|---|
| Argon2id | `argon2` 0.5.3 | `zeroize` | Key derivation; cost read from the vault file | `crypto::kdf::SessionKey` | §5.1 |
| XChaCha20-Poly1305 | `chacha20poly1305` 0.10.1 | default | Vault and payload AEAD | `crypto::cipher` | §5 |
| HMAC-SHA256 | `hmac` 0.12.1 + `sha2` 0.10.9 | default | Subkey separation, header auth, counter trailer | `crypto::kdf::derive_subkeys`, `vault::format`, `security::attempts` | §5.1, §6.1 |
| HKDF-SHA256 | `hkdf` 0.12.4 | default | TPM supplement mixing; recovery-code mixing; `.agasec` key derivation | `crypto::kdf`, `backup::secure_exchange` | §5.3, §5.4, §5.5 |
| Ed25519 | `ed25519-dalek` 2.2.0 | `rand_core` | Exchange header signatures and identity | `crypto::identity` | §5.5 |
| X25519 | `x25519-dalek` 2.0.1 | `static_secrets` | Exchange key agreement | `crypto::ecdh` | §5.5 |
| CSPRNG | `rand` 0.8.8 | `getrandom` | `OsRng` — the only randomness source | `crypto::random` | §5 |
| Zeroization | `zeroize` 1.9.0 | `derive` | `Drop` → wipe on every secret-bearing type | throughout | §6.4 |
| Base58 | `bs58` 0.5.1 | default | Identity public-key encoding (`agamem1…`); the recovery code's Crockford base32 is the module's own code | `crypto::identity` | §5.5 |
| Hex | `hex` 0.4.3 | default | Hex renderings: the machine-local counter's entry name, the single-instance mutex name, key fingerprints, the vault ID in Settings | `security::attempts`, `security::single_instance`, `crypto::identity`, `ui::info_screen` | §6.2 |

### Platform, UI and data

| Technology | Crate · version | Features | Purpose | Where | Explained in |
|---|---|---|---|---|---|
| UI framework | `eframe` 0.36.2, `egui` 0.36.2 | default | The single 599 × 414 viewport and every window inside it | `ui::*`, `main.rs` | §12 |
| Serialisation | `serde` 1.0.230, `bincode` 1.3.3 | `derive` | The vault payload's on-disk byte layout | `vault::format` | §4 |
| UUIDs | `uuid` 1.26.1 | `v4` | Vault identity and TPM key names, built from `OsRng` bytes by `random_uuid_v4` | `crypto::random` (called from `ui::lock_screen`, `vault::storage`) | §4 |
| Time | `chrono` 0.4.45 | `std`, `now`, `clock` (no default) | Note timestamps in local time, backup filename dates, replay window | `ui::*`, `backup::*`, `vault::recovery`, `security::attempts` | §5.5, §7.4 |
| Clipboard | `arboard` 3.6.1 | default | The copy channel behind the 30-second auto-clear | `security::clipboard` | §6.5 |
| PNG decode | `image` 0.24.9 | `png` (no default) | The embedded logo and the window icon; a decode failure degrades, it does not abort | `ui::lock_screen`, `main.rs` | §12 |
| File dialogs | `rfd` 0.14.1, patched (`.cargo/config.toml`, "LOCAL PATCHES") | default | Backup / restore / import / export pickers | `ui::file_window` | §6.6 |
| Renderer | `egui-wgpu` 0.36.2, on `wgpu` 30.0.1; it and `wgpu-hal` 30.0.1 patched (`.cargo/config.toml`, "LOCAL PATCHES") | through `eframe` | Drawing with Direct3D 12, and replacing a graphics device that was lost | `main.rs` | §12 |
| Hidden console prompt | `rpassword` 7.5.4 | default | Reads both secrets with echo disabled in the decryptor | `bin/decrypt.rs` | §11 |
| Font check | `skrifa` 0.44.0 | `std` (no default) | Whether egui can read a Windows font, asked before egui is given it, and where a Japanese one has to be placed; the same copy of the crate `epaint` parses with | `app.rs` | §12 |
| Windows resources | `winres` 0.1.12 | *(build dependency)* | Icon and version resource | `build.rs` | §14 |
| Property testing | `proptest` 1.11.0 | *(dev dependency)* | Structured mutation suites | `vault::storage::tests::fuzz`, `stress::*` | §15 |
| Window and input | `winit` 0.30.13, patched (`.cargo/config.toml`, "LOCAL PATCHES") | through `eframe`; *(dev dependency)* | The window, the keyboard and the mouse; named in `Cargo.toml` only for the window test, which opens a window off the main thread | `ui::device_loss` | §12, §15 |
| Window test | `windows` 0.62.2 (named `direct3d`) | *(dev dependency)* | Removing the graphics device of that window; the version `wgpu-hal` uses | `ui::device_loss` | §15 |

### Windows API surface

`winapi` 0.3.9 — features `winuser`, `memoryapi`, `synchapi`, `handleapi`,
`errhandlingapi`, `processthreadsapi`, `securitybaseapi`, `fileapi`, `winnt`,
`dwmapi`, `winbase`, `wtsapi32`:

| API | Purpose | Where | Explained in |
|---|---|---|---|
| `SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE)` | Screen-capture exclusion | `security::screenshot` | §6.6 |
| `EnumWindows`, `GetCurrentProcessId`, `GetWindowThreadProcessId` | Finding this process's top-level windows | `security::screenshot` | §6.6 |
| `GetWindowDisplayAffinity`, `GetWindowRect`, `IsIconic`, `SetWindowPos` | Moving the window a pixel and back when the exclusion has changed; Windows 10 draws it out of its place otherwise (`BUG-51`) | `security::screenshot` | §6.6 |
| `VirtualLock` / `VirtualUnlock` | Pinning the session key out of the pagefile | `security::memlock` | §6.4 |
| `CreateMutex` + `handleapi`/`errhandlingapi` | The single-instance mutex | `security::single_instance` | §6.9 |
| `GetTokenInformation`, `GetLengthSid` | Reading this account's SID, hashed into the mutex name | `security::single_instance` | §6.9 |
| `MessageBoxW` | What has to be said before there is a window to say it in: a second start, a start that failed (`BUG-43`) | `security::single_instance` | §3, §6.9 |
| `DwmSetWindowAttribute` | Turning off the compositor's window transition animation once at start-up | `security::screenshot` | §12 |
| `fileapi` / `winnt` share modes | The vault file lock and the wipe's share-mode handling | `vault::storage`, `security::wipe` | §4, §6.7 |
| `GlobalAlloc` / `GlobalLock` / `GlobalUnlock` / `GlobalFree` | The clipboard blocks that carry the history and cloud exclusion formats | `security::clipboard` | §6.5 |
| `WTSRegisterSessionNotification`, `SetWindowLongPtrW`, `SetTimer` | The Windows session lock (`Win+L`) and the end of the session seal the vault; both are seen by a hook on the window procedure. The timer runs only while the window's menu is open or the window is being moved | `security::session_lock` | §6.3 |

`windows` 0.57.0 — features `Win32_Security_Cryptography`,
`Win32_Storage_Packaging_Appx`, `Win32_System_ErrorReporting`,
`Win32_System_Registry`:

| API | Purpose | Where | Explained in |
|---|---|---|---|
| NCrypt (MS Platform Crypto Provider, RSA-2048-OAEP-SHA256) | TPM 2.0 sealing of the 32-byte supplement | `security::tpm` | §5.4 |
| DPAPI — `CryptProtectData` / `CryptUnprotectData` | Protecting the machine-local Restore counter, current-user scope | `platform::windows` (for `platform::machine_store`) | §6.2 |
| `Win32_System_Registry` | `HKCU\Software\AgamemLock\RestoreAttempts`, and reading `HKLM\SOFTWARE\Microsoft\Cryptography\MachineGuid`, which keys that counter | `platform::windows` (for `platform::machine_store`) | §6.2 |
| `GetCurrentPackageFamilyName` | Detecting a packaged (Store) run, to resolve the vault directory | `platform::windows` | §4 |
| `WerSetFlags`, `WerRegisterExcludedMemoryBlock` | Crash reports without heap or key buffers (`PRIV-01`) | `security::crash_guard` | §6.4 |

### Toolchain, build and packaging

| Item | Value | Where |
|---|---|---|
| Rust toolchain | **1.97.1**, pinned, `profile = "minimal"`, components `rustfmt` + `clippy` | `rust-toolchain.toml` |
| Targets | `x86_64-pc-windows-msvc`, `aarch64-pc-windows-msvc` | `rust-toolchain.toml` |
| Edition / MSRV | 2021 / `rust-version = "1.95"` | `Cargo.toml` |
| Release profile | `opt-level = 3`, `lto = true`, `codegen-units = 1`, `strip = true`, `panic = "abort"` | `Cargo.toml` |
| Dependency supply | Fully vendored under `vendor/`; `--frozen` everywhere | `.cargo/config.toml` |
| Advisory scanning | `cargo audit --deny warnings` on every push and pull request (no scheduled run), a dated register of acknowledged advisories | `.cargo/audit.toml`, `ci.yml` |
| Packaging | MSIX for the Microsoft Store — the only release channel (`REL-01`); one unsigned package per architecture (x64, ARM64). The plain executables and the decryptor are CI artefacts for the owner only | `packaging/msix/`, `release.yml`, `store-package.yml` |
| Signing | The Store signs every package it distributes with a Microsoft certificate; no code-signing certificate and no secret anywhere in CI (the WACK job signs a throwaway copy with a self-signed certificate it creates and discards in the same job) | `packaging/msix/`, ARCHITECTURE.md §14 |

### Security patterns in use

Named here so the inventory is complete; each is explained in
**[ARCHITECTURE.md](ARCHITECTURE.md)**.

| Pattern | Where | Explained in |
|---|---|---|
| Cost-in-the-header key derivation (the cost is a property of the file) | `vault::format`, `crypto::kdf` | §4 |
| Counter trailer inside the protected artefact | `security::attempts` | §6.1 |
| Machine-local counter that no file copy can carry | `platform::machine_store` | §6.2 |
| Two-secret backup (password + 128-bit recovery code, one key) | `backup::restore`, `crypto::recovery_code` | §5.3 |
| Confirm-before-create (the code is acknowledged before the file exists) | `ui::dialogs` | §5.3 |
| Typed decode errors, so a malformed file is never reported as a wrong password | `vault::error` | §6.1 |
| Worker-thread derivation with a single in-flight job slot | `jobs` | §2 |
| One sanctioned clipboard channel, plus the recovery code's one fail-closed direct write | `security::clipboard` | §5.3, §6.5 |
| Startup Known-Answer Tests, never regenerated to make a test pass | `crypto::kdf`, `crypto::cipher` | §6.8 |
| Atomic save with a salt check, plus interrupted-save recovery | `vault::storage`, `vault::recovery` | §7.3 |
| Panic wipe armed before any destruction, with a gate every writer consults | `security::wipe` | §6.7 |
| Physical-key-position shortcut dispatch (layout independence) | `ui::main_window` | §12 |
| Document invariants enforced by tests | `src/docs.rs` | §18 |

---

## Technology and cryptography inventory — previously used

Each row is sourced from the project's history before its source was opened;
"before 4.0.0" marks a change made in that history.

| What it was | Introduced | Removed | Why | Replaced by |
|---|---|---|---|---|
| Container formats `0x01`–`0x05` | 1.x–2.x | `0x06`+ | The lineage before the single-format design; a security feature lived in the *file version* | One format with feature flags in the header |
| **Duress password / decoy vault** (format `0x06`) | before 4.0.0 | before 4.0.0 | A decoy could answer "open it" but never "prove this is everything", and it required a write guard in every persist path forever — one forgotten `if` from discarding real work | Nothing. Removed by decision |
| **Destroy password** (format `0x07`) | before 4.0.0 | before 4.0.0 | Failed against the attacker it was for: anyone who can compel a password can copy the file first, so wiping the local copy destroys nothing they hold — while reliably destroying the owner's data on one mistyped password | Nothing. Removed by decision |
| Container format `0x08` | 3.x | 4.0.0 | Carried no key-derivation block, so a file could not declare the cost its key was derived under | `0x09`, with the algorithm and three Argon2id costs in the authenticated header |
| **External `.counter` file** | 2.x | before 4.0.0 | A separate file could be deleted on its own: resetting the throttle cost one `del` and left the vault untouched | The 44-byte counter trailer inside the vault file |
| **External `.app_secret` / `device_secret.rs`** | before 4.0.0 | before 4.0.0 | It was the `.counter` HMAC key; deleting it invalidated the tag, and it existed only to key a file that no longer exists | Trailer keyed by the vault UUID (plus the TPM supplement when bound) |
| **Licence / activation system** | pre-1.0 | before 4.0.0 | Removed in favour of a random 32-byte device secret; an offline product with no server has nothing to validate a licence against | A random device secret, itself later removed (above) |
| **Backup-file-keyed Restore counter** | before 4.0.0 | 4.0.0 | A count kept only inside the backup left copying wide open: ten copies made before the first guess meant ten independent attempt budgets | The machine-local DPAPI-protected registry record keyed on the vault UUID |
| **Byte-for-byte file-copy backups** | 1.x | before 4.0.0 | A copy of a hardware-bound vault is itself hardware-bound, so a user who turned TPM binding on and kept backups lost the vault *and every backup* to one dead motherboard | Always-unbound re-encrypted backups, which since 4.0.0 take two secrets |
| **Backups defended by a password alone** | 1.x | before 4.0.0 | A backup is unbound by design and opens on any machine, so a human-chosen password plus Argon2id was the whole defence against an attacker holding a copy | Password **and** a 128-bit recovery code, mixed into one key |
| **JetBrains Mono** | pre-1.0 | before 4.0.0 | Replaced as part of the typography pass | IBM Plex Sans + IBM Plex Mono |
| **`eframe` / `egui` 0.27** | 2.x | before 4.0.0 | Keyboard shortcuts did not work on non-Latin layouts; the fix needed 0.36, which requires Rust 1.95 | `eframe` / `egui` 0.36.2 |
| **`ab_glyph` / `ttf-parser` as egui's font parser** | ≤0.27 | before 4.0.0 | egui 0.36's `epaint` lays out and rasterises with `skrifa`, `harfrust` and `vello_cpu` instead | `skrifa` (no font this application supplies passes through `ttf-parser` any more) |
| **Window-mode / window-size preference** | before 4.0.0 | before 4.0.0 | Every screen is laid out for exactly 599 × 414; a resizable window meant layouts nothing verified | A fixed, non-resizable viewport |
| **Product name “ZeldaPapa”**, `.zeldasec` extension | pre-1.0 | before 4.0.0 | Rebranded to AgamemLock | `.agasec`, and it is the only extension the manifest declares. `.zeldasec` was declared for backward compatibility and never opened anything, because `main.rs` filters `argv[1]` to `.agasec`; the declaration was removed rather than implemented (`P-05`) |
| **Inno Setup installer, GPG-signed GitHub releases** (`packaging/windows/installer.iss`, `build-release.ps1`, `sign-release.ps1`, `roman_public.gpg`, the `setup.exe` and `SHA256SUMS` steps of `release.yml`) | pre-Store | 2026-12-06 (`REL-01`) | The Microsoft Store is the only release channel and signs every package; a second channel was a second thing to sign, verify and support, and a key to keep safe | The MSIX packages; the release workflow keeps a draft build record for the owner only |

---

## Microsoft Store / Partner Center identity

The first three values are verified byte for byte against
`packaging/msix/AppxManifest.xml` and are pinned by
`docs::the_readme_store_identity_matches_the_manifest`.

| Field | Value |
|---|---|
| Store listing name | `AgamemLock – Offline Encrypted Notes` *(owner-supplied, verify in Partner Center)* |
| `Package/Identity/Name` | `RomanIvat.AgamemLockOfflineEncryptedNotes` |
| `Package/Identity/Publisher` | `CN=65A56653-DAD9-481B-A0A7-75B5D60571F1` |
| `Package/Properties/PublisherDisplayName` | `Roman Ivat` |
| Store ID | `9N5JRJKPNG9W` *(owner-supplied, verify in Partner Center)* |
| Store URL | `https://apps.microsoft.com/detail/9N5JRJKPNG9W` *(owner-supplied, verify in Partner Center)* |

`Package/Identity/Version` and `ProcessorArchitecture` are placeholders the build
substitutes; `Cargo.toml`'s `[package] version` is the one source of truth for
the number.

---

## Quick start

Build and test as CI does — **always pass `--frozen`** (`--locked --offline`: it
fails the build if `Cargo.lock` would have to change, and forbids network access
outright). CI lints natively on Windows and on Linux; the `--target` clippy line
is how to lint the Windows-only code from another system:

```
cargo build --release --frozen
cargo build --frozen --bins

cargo fmt --check
cargo clippy --all-targets --frozen -- -D warnings
cargo clippy --all-targets --frozen --target x86_64-pc-windows-msvc -- -D warnings
cargo test --frozen --bin agamemlock
cargo test --frozen --bin agamemlock-decrypt -- \
  --skip crypto:: --skip notes:: --skip platform:: --skip security:: --skip vault::
cargo audit --deny warnings
```

Those are the commands in the order that finds a problem soonest; why the
Windows-target clippy run is not optional, and why `--all-features` is absent,
is in [ARCHITECTURE.md](ARCHITECTURE.md) §13–§14.

A release is a tag `v<version>` matching `Cargo.toml`; `release.yml` builds
the packages from it (ARCHITECTURE.md §14).

---

## Reporting a security vulnerability

Report privately, before public disclosure, to **ivatroman@protonmail.com** with
the subject `[AgamemLock Security] Brief description`. Please include steps to
reproduce and the potential impact. There is no bug bounty. Roman will
acknowledge receipt and work to address the issue before any public disclosure.

**Do not file public GitHub issues for security vulnerabilities.**

Official builds of AgamemLock are distributed through the Microsoft Store only,
and the Store signs every package with a Microsoft certificate
(**[ARCHITECTURE.md](ARCHITECTURE.md)** §14).

---

## Contributing

Issues are welcome. Pull requests are reviewed case by case; a contribution is
accepted under GPL-3.0-only, like the rest of the code, and each commit must be
signed off (`git commit -s`, the Developer Certificate of Origin). Every change
passes the gate in [Quick start](#quick-start).

---

## Documentation discipline

Two root documents, declared in `docs::ROOT_MARKDOWN` and enforced by
`src/docs.rs`; **no new root `.md` without adding it there with a reason.** The
rules — one home per behaviour fact, a fix plus a pin per finding — are in
**[ARCHITECTURE.md](ARCHITECTURE.md)** §18.

---

## Licence

Free software under the GNU General Public License, version 3 only
(GPL-3.0-only). See [LICENSE](LICENSE) and [COPYRIGHT](COPYRIGHT).

© 2026 Roman Ivat. You may use, study, share and modify AgamemLock under the
terms of the GPL; it comes **without any warranty** (GPL sections 15 and 16).
Official builds are published only through the Microsoft Store, where the same
licence is given in the listing's *Additional license terms*
(`packaging/STORE_LISTING.md`).

**Name and logo.** Under GPL section 7, `COPYRIGHT` adds two terms: the name
"AgamemLock" and its logo and icons are not licensed for use as a trade name or
mark, and a modified version you distribute must be marked as different and must
not be presented as AgamemLock. A fork is welcome under its own name.

Author: Roman Ivat. The logo (`Logo_Agam.png`) and the icons (`assets/icons/`)
are Roman Ivat's own work.

### Third-party licences

**`THIRD-PARTY-NOTICES.txt` is generated, never typed.** The generator
(`src/notices/generate.rs`, test-only) runs `cargo tree --frozen -e normal
--target <triple>` for both shipped targets (`x86_64-pc-windows-msvc`,
`aarch64-pc-windows-msvc`), reads every crate's licence and copyright files in
`vendor/` and the name tables of the font files, and writes every crate and font
in either binary — version, licence, copyright lines, each distinct licence text
once — together with `assets/fonts/OFL.txt`. Procedural macros and build-time
crates run during the build and are in neither binary, so they are not listed.
The Rust standard library, which no `cargo tree` names, is listed after the
crates with the version of the pinned compiler (`LIC-04`).

```
cargo test --frozen --bin agamemlock -- --ignored regenerate_third_party_notices
```

`notices::generate::tests::the_committed_notices_are_what_the_generator_writes`
runs it on every test run, so a change to `Cargo.lock`, `vendor/`, the pinned
compiler or the font set that is not followed by that command fails the suite. Commit both files.

**What the licences ask** (re-checked against `vendor/` on 2026-12-06,
`LIC-01`, `LIC-02`). Every crate is under a permissive licence; `self_cell`
offers `Apache-2.0 OR GPL-2.0-only` and is used under Apache-2.0, so the notices
omit the GPL-2.0 text. **Every one of them is compatible with GPL-3.0-only**:
MIT, BSD, ISC, Zlib, BSL-1.0, Unicode-3.0 and Apache-2.0 may be combined with
GPL-3.0 code (Apache-2.0 with version 3, not with version 2, which is one
reason this is GPL-3.0), and the OFL and the Ubuntu Font Licence let the fonts
be bundled with a program under any licence. Their one condition on a binary
distribution is that the copyright notices and
licence texts travel with it, which `THIRD-PARTY-NOTICES.txt` in the MSIX and
About → **Licences** satisfy; no crate in either binary ships an Apache-2.0
`NOTICE` file, and the notices carry the BSL-1.0 text although it is not
required for object code.

**Fonts.** The five files in `assets/fonts/` are under the SIL Open Font
License 1.1 (© 2017–2018 IBM Corp., Reserved Font Name "Plex"): IBM Plex Sans, IBM
Plex Mono, and AgamemLock Sans JP, a subset of IBM Plex Sans JP 1.1.0 renamed as
the licence requires of a modified font — its family, full and PostScript names
(name IDs 1, 4, 6, 16) carry no "Plex", and IBM's copyright and trademark lines
(IDs 0, 7) are kept. Through egui's `default_fonts` feature,
`app::build_font_definitions` keeps four fallbacks from `epaint_default_fonts`
after the bundled faces: **Ubuntu Light** (Ubuntu Font Licence 1.0, compiled
from `vendor/` unmodified), **Hack** (MIT, with the Bitstream Vera licence for
its Vera-derived glyphs), **Noto Emoji** (OFL 1.1) and **emoji-icon-font**
(MIT). OFL-1.1 and the Vera terms forbid only selling a font on its own;
`assets/fonts/OFL.txt` carries the licence with the copyright and Reserved Font
Name lines, and the MSIX carries that file.
