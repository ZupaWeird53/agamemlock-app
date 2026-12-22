# AgamemLock — Architecture

**Windows 10/11 · x86-64 and ARM64 · Offline · 599 × 414 fixed window**

This is **the** reference for how AgamemLock currently behaves. Everything about
mechanism, reasoning and limits is here. `README.md` is the entry point: it says
*what* is used and *where* it lives in the repository, and links here for *how it
works, why, and what it does not protect*. A behaviour fact lives in exactly one
document, and that document is this one.

Version `4.0.1`. Every figure below is read out of a named symbol, and the
tests in `src/docs.rs` and `src/release.rs` hold the ones that restate the code.
Where something cannot be observed on a Linux CI container — Windows-only code
paths, TPM hardware, a real display — this document says so rather than implying
it was tested. Finding IDs (`R-01`, `M-03`, `ARCH-03` …) name the pins that hold
each decision.

---

## 1. Philosophy and non-goals

Simplicity first. Reliability always. Security by design. The product is an
offline encrypted notepad: it keeps passwords, keys, recovery phrases and
anything else you would rather not put in a cloud notes app in a single
encrypted file on your own machine.

**The trade, stated plainly: if you lose the master password, nobody can recover
the vault.** Not you, not the author. There is no reset, no recovery key and no
back door. Write the password down, keep it somewhere physically safe, and keep
a backup of the vault.

### What it is not

Each of these is an absence verified in the code, not a roadmap item:

* **Not a password manager.** There is no credential model, no URL field, no
  autofill and no browser integration. A note is a title and a body
  (`notes::model::Note`).
* **No TOTP / 2FA code generation.** No OTP crate in `Cargo.toml`, no HOTP or
  TOTP implementation anywhere in `src/`.
* **No attachments.** A note's content is a `String` bounded by
  `MAX_CONTENT_LEN`; there is no binary payload type and no file embedding.
* **No network code.** No HTTP client, no socket, no DNS, no telemetry crate in
  the dependency graph. The MSIX package declares `runFullTrust` and **nothing
  else** — no `internetClient`, no `broadFileSystemAccess`
  (`packaging/msix/AppxManifest.xml`), and that capability list is the one part
  of the package a suspicious user can read for themselves.
* **No plausible deniability.** No duress password, no decoy vault, no destroy
  password, no hidden vault. Two such schemes were built and both were removed;
  see §9 and `vault::format`'s module docs.
* **No cloud, no account, no sync, no server.**

### Capacity limits

From `notes::model`: a vault holds up to **999** notes (`MAX_NOTES`), each with a
title of up to **20** characters (`MAX_TITLE_LEN`) and content of up to **9999**
characters (`MAX_CONTENT_LEN`), plus up to **50** exchange contacts
(`MAX_CONTACTS`). Titles are unique within a vault, compared
case-insensitively.

A note may be in one of **seven** sections — **Tags** to the user — or in none.
The seven are fixed in code (`notes::model::Section`): their count, their order
and their colours are not settings, and only their display names are. The order
is the rainbow, and the default names are the mnemonic that states it —
**Richard, Of, York, Gave, Battle, In, Vain** — so an untouched vault names them
identically on every machine. A name is at most **12** characters
(`MAX_SECTION_NAME_LEN`); an emptied one shows its default; and names are
**unique within a vault, compared case-insensitively on the name as shown**,
defaults included — blue, indigo and violet are near-indistinguishable at the
sizes the UI draws them, so the name is what tells two tags apart. The type is
`Section`, not `Tag`, because "tag" already means the Poly1305 and HMAC tags
throughout this codebase.

---

## 2. System overview and component map

Two binaries are built from one source tree.

| Binary | Path | Purpose |
|---|---|---|
| `agamemlock` | `src/main.rs` | The GUI application |
| `agamemlock-decrypt` | `src/bin/decrypt.rs` | Emergency read-only decryptor — not in the Store package (§11) |

The decryptor re-declares the `crypto`, `notes`, `platform`, `vault` and four
`security` submodules (`crash_guard`, `memlock`, `password`, `tpm`) by `#[path]` rather than going through a shared library,
so no UI crate is anywhere in its dependency graph and no UI breakage can stop
it compiling. It is therefore **the same source text**, with no second
decryption implementation.

### Module map

| Module | Responsibility |
|---|---|
| `crypto::kdf` | Argon2id, subkey separation, TPM and recovery-code mixing, `SessionKey`, the KATs |
| `crypto::cipher` | XChaCha20-Poly1305 encrypt/decrypt and its KAT |
| `crypto::random` | The only randomness source: `OsRng` |
| `crypto::recovery_code` | The 128-bit backup recovery code, its Crockford base32 encoding and check character |
| `crypto::ecdh`, `crypto::identity` | X25519 agreement and Ed25519 identity for `.agasec` |
| `vault::format` | Container header layout, parsing, payload (de)serialisation |
| `vault::storage` | Atomic save, the one arbitrary-path atomic write, decode, file locking, the destruction gate |
| `vault::recovery` | Interrupted-save recovery and its decision table |
| `vault::integrity`, `vault::error` | Payload integrity; the typed failure enum |
| `backup::restore` | Full-vault backup and re-encrypt restore |
| `backup::secure_exchange` | The `.agasec` point-to-point note exchange |
| `security::attempts` | The failed-attempt throttle: trailer and machine-local record |
| `security::tpm` | NCrypt hardware binding and the orphan-key sweep |
| `security::wipe` | The panic wipe |
| `security::clipboard`, `autolock`, `memlock`, `screenshot`, `session_lock`, `single_instance` | The session protections — always on, except screen-capture exclusion, which is a per-vault setting, on for every new vault (§6.6) |
| `security::crash_guard` | Crash reports without secrets (`PRIV-01`): the panic-path wipe, WER exclusion of the key buffers, no heap in a report (§6.4); `security::crash_drill` is its development-only test crash |
| `security::password` | The password policy |
| `platform::windows`, `platform::machine_store` | Vault directory resolution, package detection, DPAPI + registry |
| `notes::model`, `notes` | The note and contact model and its limits |
| `ui::*` | Every window, panel, dialog and control |
| `i18n`, `i18n::pref` | The interface languages: compiled-in catalogues, the language in use, and the saved preference (§12, "Languages") |
| `jobs` | The worker thread that owns every long derivation |
| `release` | Release-invariant tests (version single-sourcing, changelog notes) |
| `docs` | `cfg(test)`-only: the documentation contract (§15) |
| `stress::*` | Adversarial test harnesses and the test-only allocator probe |

### Process and thread model

One process, one window, one viewport. Every dialog in this application is an
egui window *inside* that single viewport — there is no second OS window.

* **The UI thread** owns all state and renders every frame.
* **The `jobs` worker** owns every operation that derives a key. Argon2id at
  256 MiB takes roughly 0.6 s on the machine measured in §17 and several seconds
  on a low-end laptop or an ARM64 tablet, so running it on the UI thread would
  freeze the window. Exactly one job may be in flight: `App::pending` is a
  single slot, and every spawn site checks it before writing it.
* **Repaint is reactive**, not a busy loop: the UI requests a repaint when it
  has a reason to (a timer due, a job finished).

`#![deny(unsafe_code)]` at the crate root. Every `unsafe` sits under a narrowly
scoped `#[allow(unsafe_code)]` — the list is the grep, not a number written down
here. Almost all of them are Win32 FFI call sites. The exceptions are in
`security::crash_guard`, compiled into every build: `zero_region` writes through
`ptr::write_volatile` to registered raw addresses, and `wipe_trampoline` turns a
registered address back into `&mut T` — the aliasing §6.4 calls formally
undefined behaviour. The development-only crash drill (`security::crash_drill`,
feature `crash-drill`) dereferences null on purpose and is kept out of every
release artefact. Windows-only APIs
sit behind `#[cfg(target_os = "windows")]`, so the crate builds and its tests run
on Linux and macOS with those features as no-ops, which is what makes the GUI
geometry tests runnable in CI.

---

## 3. Startup and shutdown

### Startup, in order (`src/main.rs`, then `src/app.rs`)

1. **File-association argument.** `argv[1]` is taken as a path only when its
   extension is `agasec`, the only extension the packaging manifest declares
   (§14), in upper or lower case, as Windows matches it (`BUG-39`). It is read
   first only because the error box in step 2 is worded differently when a file
   was double-clicked.
2. **Single-instance mutex** (`security::single_instance::acquire`). Three
   answers, not two: first instance (hold the guard), already running (show an
   error box and exit 1), or *unavailable* — Windows refused to create the mutex,
   which says nothing about whether this process is alone, so the application
   starts **without** the guarantee rather than recording itself as the first
   instance.
3. **Interface language** (`i18n::pref::load`) — the saved language, or English
   (§12, "Languages"). After the mutex, so `R-06` holds: nothing is read before
   it but `argv`; a second instance reads it only on its way out, to word its
   error box.
4. **Viewport** — 599 × 414, not resizable, no maximise button, so no fullscreen
   toggle either. Every screen is laid out for exactly those dimensions.
5. **`App::verifying`** — fonts, palette, the vault *directory*. It opens no
   vault file, and asks for no capture exclusion: with no vault open there is
   nothing to protect (§6.6).
6. **The first frame.** The lock screen is drawn **inert**: the password field
   and all three buttons are disabled, the primary button reads "Verifying
   cryptography…", and the reserved notice slot says why.
7. **`verify_crypto_or_exit()`** — the cryptographic self-test (§6.8), on the
   first `App::logic` pass after that frame. Exits non-zero on failure, naming
   every primitive that failed, or saying that the machine is short of memory.
8. **`App::finish_startup`** — interrupted-save recovery, then the attempt
   counter and its outstanding delay read out of the vault file's trailer. These
   are the only two startup steps that open a vault file, and they are the
   reason steps 6–8 are in this order.

**The self-test runs behind the first frame, and the single-instance check in
front of it** (`R-06` option A, with `P-03`): a launch shows a window saying why
it is waiting, and a double-click allocates 256 MiB once. It runs at the
production cost, never a cheaper one — §6.8's second Argon2id vector exists to
catch a build that derives at parameters other than the ones it was handed — and
on the UI thread, so the window does not respond while it runs.

**No vault is read or written before it passes.** The gate opens on a frame
being laid out (an application launched minimised waits until it is shown), and
`App::finish_startup`'s doc comment lists every path to vault content and why
each is shut on these frames; `app::tests::no_vault_is_touched_before_the_self_test`
proves it on disk.

**A window that cannot be created is said in a message box** (`BUG-21`,
`window_failed`): `main` returns the renderer's error, but the GUI has no console,
so a machine whose graphics driver refuses Direct3D 12 used to show nothing at
all. The box carries the reason; the process then exits non-zero. A window that
eframe gives up on later (`BUG-26`, §12) ends in the same box.

**So is a panic before the window has opened** (`BUG-43`), with the panic's words
and its place in the source as the reason. It used to look like a double-click
that did nothing. `main` puts this in front of the crash guard's hook, which runs
first, and the box is shown by a thread that owns no other window, so it cannot
wait for one the panic left half-made. It ends with the first painted frame:
nothing in the process is secret before that, and a panic after it ends the
process at once (§6.4).

9. **The lock screen.** From step 8 on, this is an ordinary lock screen, and it
   is the first thing a user sees. It is not excluded from capture — no open
   vault, no protection (§6.6).

### Shutdown

Locking or closing wipes the decrypted vault and every editor buffer from
memory, releases the vault file handle, and **clears the clipboard immediately**
— the Windows clipboard outlives the process that wrote to it and the 30-second
timer does not.

**Unsaved edits at the end.** The `✕` and `Ctrl+Q` ask (§12), and a lock saves
them (§6.3). Two ends have nobody to ask and save them the way a lock does,
through `App::save_edits_unattended`: the end of the Windows session (`BUG-27`,
§6.3), and a window eframe gives up on because no graphics device can be made
for it (`BUG-26`, §12), which reaches `App::on_exit`. Both wait for an operation on
the vault that is still running, 3 seconds at the most (`App::wait_for_the_job`).

The release profile is `panic = "abort"`, so destructors do not run on a panic.
What runs instead is one panic hook (`security::crash_guard`, `PRIV-01`): it
wipes the application's secrets and every registered key buffer, hands the
panic to the standard hook, and the process then aborts exactly as before — no
panic is caught, swallowed or recovered from. `crash_guard::install()` is the
first statement of `main` in both binaries, and the hook exists only in builds
where a panic aborts. §6.4 ("Crash reports") has what it covers and what it
cannot; §9 has what that leaves.

---

## 4. Data model and on-disk formats

### The container header

`vault::format` defines the layout; every offset is a named constant in
`format::off` and a `const` block asserts the whole layout so a forgotten edit is
a compile error rather than a vault nobody can open.

`HEADER_LEN` = **702** bytes. The container version byte (`FORMAT_VERSION`) is
**`0x09`**.

| Offset | Len | Field |
|---|---|---|
| 0 | 8 | `MAGIC` — `AGAMLOCK`, in the clear |
| 8 | 1 | `version` — `FORMAT_VERSION` |
| 9 | 16 | `vault_uuid` |
| 25 | 1 | `name_len` |
| 26 | 20 | `vault_name` — **in the clear** (`VAULT_NAME_MAX`); see `M-11` |
| 46 | 32 | `real_salt` — 32 bytes of `OsRng` |
| 78 | 24 | `real_nonce` — 24 bytes of `OsRng` |
| 102 | 36 | `tpm_key_name` (`TPM_KEY_NAME_LEN`) |
| 138 | 2 | `tpm_blob_len` |
| 140 | 512 | `tpm_blob` slot (`TPM_BLOB_SLOT_LEN`), zero-padded so the header length does not vary with the size the platform returns |
| 652 | 4 | `real_ct_len` |
| 656 | 1 | `kdf_algorithm` (`0x01` = Argon2id) |
| 657 | 4 | `kdf_m_cost` |
| 661 | 4 | `kdf_t_cost` |
| 665 | 4 | `kdf_p_cost` |
| 669 | 1 | `recovery_code_required` (`0x00` no, `0x01` yes) |
| 670 | 32 | `HMAC-SHA256` over bytes `0..670` |

After the header comes the ciphertext body, and optionally a **44-byte counter
trailer** (`COUNTER_TRAILER_LEN`). Nothing in the header records the trailer's
presence: a file is `HEADER_LEN + body_len` bytes without one and exactly 44 more
with one, which is the whole of the presence check. `real_ct_range()` comes from
header lengths alone, so no trailer byte ever reaches the cipher.

### Legacy refusal

`LAST_LEGACY_FORMAT_VERSION` = **`0x08`**. Everything up to and including `0x08`
is recognised as *ours but too old* and refused with `HeaderError::Legacy` — the
message "this vault was created with an older version of AgamemLock and cannot be
opened" — rather than the integrity error, so nobody is sent back to the password
box for a file no password will ever open.

**There is no migration and none is to be built.** 4.0.0 is the format break,
taken while nothing was in the field.

### The key-derivation block, and why it is read before the HMAC

**The cost is a property of the vault file.** The algorithm identifier and the
three Argon2id costs the file's key was derived under are in the header. Every path that derives a key — including
`agamemlock-decrypt` — reads them from the file rather than from a compiled-in
constant. **That is what makes raising the cost possible later:** the cost is an
input to the key, so a build with the cost compiled in would derive a different
key from the same password and could not open a single file written before the
raise.

Those fields are necessarily read **before** the header HMAC can be verified —
verifying it needs a key, and deriving that key needs them. That is not a
confidentiality problem, because tampered parameters derive a different key and
the HMAC then fails. It is a **resource-exhaustion surface**: a hostile file
could declare an enormous memory cost. So `parse_header` bounds all four fields
before any allocation is attempted, from `crypto::kdf::KdfParams`:

| Field | Accepted range |
|---|---|
| `m_cost` | `MIN_M_COST` 65 536 KiB (64 MiB) … `MAX_M_COST` 1 048 576 KiB (1 GiB) |
| `t_cost` | `MIN_T_COST` 1 … `MAX_T_COST` 10 |
| `p_cost` | `MIN_P_COST` 1 … `MAX_P_COST` 8 |
| `algorithm` | one byte this build knows (`0x01`) |

A file outside those bounds is reported as a **malformed container**, which costs
nothing against the failed-attempt throttle and is never reported as a wrong
password. The memory check that runs before Argon2id allocates — the one that
turns "the process vanished on an unlock" into a sentence a user can act on —
asks for the figure *this file* declares and names that figure if the machine
cannot spare it.

### The recovery-code flag

Beside the cost there is one flag: whether this container needs a **recovery
code** as well as a password. That is what lets Restore and `agamemlock-decrypt`
learn from the file that a second secret is needed, rather than from the user
remembering which kind of backup they took. It is written from the key itself, so
it cannot disagree with how the key was made, and **a container claiming both a
recovery code and a TPM binding is refused on the way out and on the way in** —
the two kinds of second secret are mutually exclusive by construction.

### The payload

`bincode` 1.x with fixint encoding, inside the AEAD. The byte layout of
`VaultPayload` on disk is defined by it, and it has **no field names**: a field's
position is its identity. The first byte is the payload version,
`PAYLOAD_VERSION` = **7**; this build writes only 7 and reads 7 and 6. The header
HMAC and the Poly1305 tag are both verified before `deserialize_payload` is
reached, so the version byte is authenticated plaintext and not a downgrade path.

Version 6 appended `Note::section` (an `Option<Section>`, the last field of each
note) and `VaultPayload::section_names` (a fixed `[String; 7]`, the last field of
the payload — seven strings with **no length prefix**, because a registry of
seven is not a count an input file gets to claim). A section is written as its
**declaration index**, a fixint `u32`, so the variant order *is* on-disk data:
reordering `Section` would repaint every tagged note in every vault and backup
without an error. `vault::format::tests::each_section_is_encoded_as_its_declaration_index`
pins the bytes and `notes::model::tests::the_section_order_is_the_mnemonic` the
order. An index past the seventh cannot be represented by the type and is
refused by the decoder itself — a decode error, never a panic.

Version 7 (`REL-04`) appended one more field, the payload's new last byte:
`VaultPayload::screen_capture_protection`, a `bool` (§6.6). **A version-6
payload is read, not refused**, and needs no shape of its own: its bytes are
exactly a version-7 payload without that last byte
(`vault::format::tests::the_v6_prefix_of_a_current_payload_is_byte_identical`),
so `deserialize_payload` appends one zero byte — *off* — and decodes it as
version 7. That *off* is the value a file written before the setting stores,
not the default for new vaults, which is on since `N3` (§6.6): an existing vault
is not migrated. Nothing earlier in the layout moved, which is what makes this
safe where the versions below were not. The vault is written back as version 7
on its next save.

**Versions 1–5 are refused, not read, and there is no migration.** Their
read-only shapes and conversions were deleted rather than kept: every one of
them held a `Vec<Note>`, so adding a field to `Note` shifted every byte after it
in all of their layouts at once, and a shape left behind would not have failed —
it would have read old bytes into the new layout and handed back reinterpreted
notes. A payload whose version byte is `1..=LAST_LEGACY_PAYLOAD_VERSION` (5) is
`PayloadError::Legacy`, which reaches the user as `UnlockFailure::Legacy`: "this
vault was created with an older version of AgamemLock and cannot be opened" —
never the wrong-password or damaged-file message, and at no cost against the
throttle (only a correct password reaches the payload, so it answers no guess).
`0` and anything above 7 are `Malformed`.

`vault::format::deserialize_payload` bounds the payload explicitly
(`MAX_PAYLOAD_BYTES`, checked before bincode runs), because bincode 1.3 drops its
configured limit on the slice-deserialise path; the `.agasec` decoder,
`decrypt_note`, does the same for an exchange note (§5.5).

### Files on disk

All in the vault directory. Names come from constants, not literals.

| Name | Constant | What it is |
|---|---|---|
| `vault.agamemlock` | `storage::VAULT_FILE` | The live vault |
| `vault.agamemlock.tmp` | `storage::VAULT_TMP` | The save temp file. Between the fsync and the rename this is a complete, decryptable vault |
| `vault-safety-<ts>.agamemlock` | `restore::SAFETY_PREFIX` | A complete vault kept aside: what a restore replaced (under the **old** password), or the file an unlock's interrupted-save recovery did not keep in place (§7.1) — which, after a crash during a password change, can be under the **newer** one |
| `vault-unreadable-<ts>.bak` | `recovery::UNREADABLE_PREFIX` | A copy of a file that would not open, which may still hold vault contents behind a damaged header |
| `language` | `i18n::pref::FILE` | The interface language's code (`en`, …) and nothing else. A display preference, not vault content: a panic wipe leaves it (§12, "Languages") |

`MAX_VAULT_FILE_BYTES` is 128 MiB.

### Where the vault directory is

* **MSIX (Store) build** — the package family's `LocalState` folder, resolved via
  `GetCurrentPackageFamilyName` (`Win32_Storage_Packaging_Appx`).
* **Unpackaged** (the plain `agamemlock.exe` run directly — a build, or the
  owner's CI artefact; there is no unpackaged installer, `REL-01`) —
  `%APPDATA%\AgamemLock`.

An environment without the variable its installation needs (`LOCALAPPDATA` in a
package, `APPDATA` outside one) leaves no vault folder: the unlock screen stays
and an unlock says why. A package never uses the unpackaged folder instead, where
it would find no vault and offer to create one (`BUG-41`).

**These are two different folders holding two different vaults.** Settings →
Vault Info has a **Vault folder** button that copies the folder's path (through
the one copy channel, §6.5) and says so on the status bar; the path itself is
not displayed.

### Registry state

One subkey, and it is the only thing AgamemLock writes that is not a file:

```text
HKEY_CURRENT_USER\Software\AgamemLock\RestoreAttempts
```

`platform::machine_store::RESTORE_ATTEMPTS_SUBKEY`. One `REG_BINARY` value per
vault UUID, named by that UUID in lower-case hex. See §6.2.

### File locking

The live vault is held under a Windows share-mode lock while open, opened
through the wide-character API so it holds on any path, ASCII or not
(`BUG-01`). The lock is released around the atomic rename — which is survivable because of the salt
check in §7.3, not because the window is short. The lock is a Windows-only code
path and cannot be exercised on Linux.

---

## 5. Cryptographic design

All primitives are from the [RustCrypto](https://github.com/RustCrypto) crate
ecosystem; **there is no custom cryptography.**

| Purpose | Primitive | Parameters |
|---|---|---|
| Key derivation | Argon2id | the cost is **read from the vault file**; every file this build writes declares m = 262144 KiB (256 MiB), t = 3, p = 4. 32-byte salt from `OsRng`, 32-byte output |
| Subkey separation | HMAC-SHA256 | two labels → an encryption subkey and a MAC subkey |
| Vault encryption | XChaCha20-Poly1305 | 24-byte nonce from `OsRng`, 16-byte tag appended |
| Header authentication | HMAC-SHA256 | over header bytes `0..670`, keyed by the MAC subkey |
| TPM key mixing | HKDF-SHA256 | IKM = `enc_subkey ‖ supplement`, salt = `vault_uuid`, info = `agamemlock-tpm-enc-v4` |
| Backup recovery-code mixing | HKDF-SHA256 | IKM = `argon2id_master ‖ recovery_code`, salt = `vault_uuid`, info = `agamemlock-recovery-code-master-v1`; **backups only** |
| Backup recovery code | `OsRng` | 128 bits, fresh per backup, Crockford base32 with one check character |
| Exchange key agreement | X25519 | ephemeral sender key → recipient's static key |
| Exchange key derivation | HKDF-SHA256 | over the shared secret |
| Identity and signatures | Ed25519 | over the exchange header |
| Attempt counter | HMAC-SHA256 | a 44-byte trailer inside the vault file |
| Randomness | `OsRng` | the only source; never a timestamp, a counter, or `thread_rng` |

### 5.1 The key hierarchy

```
password ──Argon2id(salt, m,t,p from the file)──► 32-byte master
                                                     │
   (backups only) ──HKDF(uuid, recovery code)────────┤
                                                     │
                                       ┌─────────────┴─────────────┐
                        HMAC "agamemlock-enc-key-v1"   HMAC "agamemlock-mac-key-v1"
                                       │                           │
                                  enc_subkey                   mac_subkey
                                       │                           │
             (TPM only) HKDF(uuid, supplement)                     │
                                       │                           │
                                 XChaCha20-Poly1305          header HMAC
```

**The raw Argon2id output is never used directly as a key.**
`kdf::derive_subkeys` splits it by HMAC-SHA256 domain separation under
`agamemlock-enc-key-v1` and `agamemlock-mac-key-v1`, so the cipher key and the
MAC key are never the same bytes. `enc_and_mac_subkeys_differ` holds it.

**Without the master password the contents cannot be read.** What bounds an
offline attack on *the vault* is Argon2id, and the number that matters is not the
wall clock but the **256 MiB each guess needs before it can start** — that is
what denies a GPU or an ASIC the parallelism it would otherwise bring. The
derivation is paid once, when the vault is opened; saving a note does not repeat
it.

### 5.2 Nonces

A fresh 24 bytes from `OsRng` per `cipher::encrypt`. `encrypt_with_nonce` is
private to the module and only the KAT reaches it. 192-bit random nonces; no
counter, no derivation, no deterministic path.

**192 bits of randomness make a collision statistically impossible; reuse
remains catastrophic.** Both halves hold, and `crypto::cipher`'s header says both
(`M-20`). The width makes *drawing* a nonce safe without a counter or state
carried between encryptions — a claim about accidental repetition only. A (key,
nonce) pair used twice still costs the construction its confidentiality: the
keystream repeats, and the Poly1305 key goes with it.

### 5.3 The backup recovery code

**A full vault backup takes two secrets**: its own password *and* a 128-bit
recovery code, neither of which opens it alone. The `.agasec` exchange does not
use one.

**Why.** A backup is always re-encrypted *unbound*, so it survives a dead
motherboard, a Windows reinstall or a new machine. The price is that it opens
anywhere: whoever obtains a copy can attack it offline, at their own pace, where
no throttle applies. With a password alone, Argon2id would be the only thing in
the way, and a password a person invents does not survive that indefinitely; 128
bits from the operating system does. So the recovery code is what an offline
attacker cannot guess at any cost, and Argon2id prices the password behind it.

**How it is combined.** The password goes through Argon2id under the cost the
file carries; the code is mixed into that output by HKDF-SHA256 — the mechanism
that mixes a TPM supplement, under its own label — **before** the subkeys are
split. The MAC subkey therefore depends on both secrets, so **a wrong password and
a wrong recovery code are one indistinguishable authentication failure**: one
key, one derivation, one verification, and nothing that could say which was
wrong.

**What the code is.** Drawn from `OsRng` fresh for every backup, never derived
from the vault, never reused, and **stored nowhere** — not in the vault, not
beside the backup, not by the application. It is shown once, before the file is
written. It cannot be re-issued: it is an input to that file's key, so a new code
means a new backup.

**Losing either secret is final.** Nothing — this application,
`agamemlock-decrypt`, the author — can open a backup whose password or code is
gone. While the vault still opens, the repair is a fresh backup.

**Typing it in** (at restore). 27 characters of Crockford base32 in groups of five, the
last a check character. Entry ignores case, dashes and spaces, and reads `O` as
`0`, `I` and `L` as `1`. A code whose check character does not match is a
**typing mistake, not a failed authentication**: it is caught before any key is
derived and **costs no attempt against the throttle**. The check character's
alphabet adds `*`, `~`, `$`, `=` and `U`, which never appear in the body, so the
dialog names such a final character in words.

**And the dialog makes you say you saved it before the backup is written.**
Showing a code is no evidence anyone wrote it down, and a backup nobody can open
is the outcome the second secret exists to prevent. Nothing is written until the
box is ticked ("I have saved this recovery code somewhere safe, away from the
backup file.") and **Create backup** is pressed; while it is unticked the
window cannot be left except by locking or quitting, which write nothing (UI
pass 3, D7; it replaced typing the code back).

**Copy is the one deliberate exception to the one copy channel** (D8). The
code label is not selectable, so `Ctrl+C` cannot copy it; the **Copy** button
calls `security::clipboard::write_recovery_code`, which writes the code straight
to the Windows clipboard together with all three exclusion formats in one
clipboard session (§6.5) and **fails closed**: if a marker cannot be set the
clipboard is emptied and the status bar says "Could not copy the code. Write it
down instead." The code is **not** also handed to egui's copy channel. It then
gets the ordinary 30-second fingerprinted clear, which clears only if the
clipboard still holds the code, and at once on lock and on exit. Its UTF-16
buffer is zeroized on every path. The exception is for this one code:
`release::tests::the_clipboard_writers_are_exactly_these` pins every clipboard
writer and its one caller. There is still no Save button: **paper remains the
intended medium**, and a Save button invites storing the code beside the backup
it unlocks.

### 5.4 TPM binding semantics

`security::tpm` seals a 32-byte random supplement with NCrypt (RSA-2048-OAEP-
SHA256, MS Platform Crypto Provider) and mixes it into the encryption key by
HKDF, so a **hardware-bound** vault cannot be opened on another machine even
with the correct password. The header's `tpm_blob` slot holds the **ciphertext**
`NCryptEncrypt` produced, never the supplement.

The key is in the **current user's** store, because the machine store needs
administrator rights. So it **survives reboots** and does **not** survive a
Windows reinstall, a different Windows account, or a cleared or replaced TPM
chip; the dialogs say so in the danger colour before anything is enabled.
**Disable it before moving the vault to another machine.**

**A TPM that cannot be used is not a key that is gone** (`BUG-32`). A TPM
switched off by a firmware update, in its time-out after wrong PINs elsewhere,
still testing itself or behind a stopped Windows service is reported as "TPM 2.0
is not available on this machine" (`TpmError::NotAvailable`), as a machine with
none is. `tpm::the_tpm_is_unusable` lists the status codes that say so; every
other one is about the key and is reported as such. All of them used to read
"hardware-bound to a different machine" or "this vault cannot be recovered",
which tells the owner to give up a vault that opens again as soon as the TPM
does.

**It is a location restriction, not a second factor** (`T-03` option A). The key
has no UI policy and no PIN, so it unseals for anything running as that Windows
user, and the enable dialog says so
(`ui::dialogs::tests::the_enable_tpm_dialog_keeps_every_warning`).
**There is no PCR sealing** (`T-02`): the key unseals on any boot state, so an
Evil Maid who alters the boot chain is not locked out by it.

**A backup is the escape, and it is unconditional**: always unbound, always
under its own password and recovery code, and keeping the vault UUID and
display name, so a restore leaves the vault's identity unchanged.

**Key ownership.** A TPM key is deleted only when its name shows it is ours:
`AgamemLock-` followed by the UUID the vault header holds. Anything else is left
alone — a leftover key is harmless, someone else's deleted key is not. A vault
bound before that rule keeps a bare-UUID key and still unlocks (the unseal tries
the prefixed name, then the bare one); deletion has no fallback, so turning TPM
Protection off and on again replaces it.

**The orphan sweep** reads its keep-set off every vault-format file in the vault
directory **of every AgamemLock installation under this Windows account**
(`BUG-33`, `platform::other_vault_dirs`). The key store belongs to the account,
so the Store package, a plain executable and a package signed for testing share
it, and a keep-set read off one directory took the others' keys for orphans and
deleted them. `KeepSet::Incomplete` — a file or a directory that cannot be
accounted for — vetoes the sweep entirely. Headers are not HMAC-verified before
entering the keep-set, so a planted file can keep an orphan alive or block the
sweep (`T-06`) — the safe direction: an undeleted orphan is one invisible entry,
a wrongly deleted key is a user's data.

**Disabling cannot orphan a vault.** `jobs::disable_tpm` writes the unbound
vault, adopts the new session key, and only then deletes the TPM key.

**What the user is told about the binding is read back off the file** (`T-08`),
because a vault wrongly reported as unbound is one its owner will not think to
unbind before moving it. `vault::storage::binding_on_disk` reads the header
(never an unseal) and `ui::main_window::finish_tpm_toggle` reports bound,
unbound or unreadable — leaving `App::tpm_enabled` as it stood in the last case —
and says so when the file disagrees with what the operation was for, on the
failure path too.

**Not verified on hardware** — see §15.

### 5.5 The `.agasec` exchange protocol

One encrypted note sent to a specific person with no shared password.

* **Key agreement** — X25519, ephemeral sender key to the recipient's static key.
* **Key derivation** — HKDF-SHA256 over the shared secret.
* **Header authentication** — Ed25519 over bytes `0..153`: magic, version,
  sender identity key, ephemeral public key, recipient key, message id,
  timestamp and nonce, with the signature at `153..217`. **No unsigned header
  field.**
* **Body** — authenticated by Poly1305 under a key only the sender and recipient
  can derive.
* **The fingerprint** (`crypto::identity::fingerprint`) — what two people read
  to each other before [Verify] — is the first 10 bytes of SHA-256 over the 64
  bytes of the key text, both halves (`SEC-06`). It covered the Ed25519 half
  alone, so somebody who carried the key text could put an X25519 half of their
  own in it: the comparison passed, and every note sent to that contact was
  theirs to read. It is 80 bits, not 64, because the Ed25519 half of such a key
  can be anything, which makes a try one hash: 2⁶⁴ of them are about fifty years
  of one graphics card of 2026, a few weeks of a thousand rented ones.
* **The sender's X25519 half travels in the body**, after the note
  (`ExchangeBody`), so that the Incoming window shows the fingerprint the sender
  sees in their own My Identity tab. It is not in the header: that is in the
  clear, and the half is what files *to* this person carry in theirs. A contact
  is the sender only when both halves match. A file from before `SEC-06` holds
  no such half; it opens, and an unknown sender then has no fingerprint line.
* **Replay protection is bounded by count, not by clock**: a ±7-day window
  (with `saturating_sub().unsigned_abs()`, so an `i64::MIN` timestamp cannot
  abort the process), which the Send Note window states before the file is
  saved (`send_open_within`), *plus* `imported_message_ids` persisted inside the
  encrypted payload and bounded at 4096 entries.
* **The decoder is bounded before it allocates.** `read_file_under_its_cap`
  decides the cap from the file's **magic**, not its extension — so it reads the
  first 8 bytes to learn which cap applies — and refuses an oversized `.agasec`
  on its metadata before reading any more (`MAX_EXCHANGE_FILE_BYTES` = 1 MiB);
  the read itself is bounded too, so a file that grows after the check is
  refused, not read whole.
* **What is sent is what was saved** (`BUG-62`). With unsaved edits in the editor
  Send is refused, as a backup is (`status_unsaved_before_send`): the file holds the
  note as it was saved last, so the sender read one text on the screen and the
  recipient got another, and nothing said so.
* **The note has a wire type of its own.** The plaintext is
  `secure_exchange::ExchangeNote` — `id`, `title`, `content`, `created_at`,
  `modified_at`, fixint bincode — not the vault's `Note`, so a field added to
  `Note` cannot change the wire format. The bytes are pinned by a literal
  (`wire_bytes_are_pinned_independently_of_the_note_model`), and so is the place
  of the sender's half after them. **No tag travels**: an imported note arrives
  in no section.

**The one property to state: the sender's identity key is in the clear.** The
exchange is point-to-point authenticated encryption, not an anonymous channel —
it is not unobservable and it has no transport of its own. §16 forbids calling
it a "dead drop".

---

## 6. Security mechanisms

### 6.1 The failed-attempt throttle

Consecutive failures cost, per `attempts::delay_secs`:

| Failures | Delay per attempt |
|---|---|
| 1 | 2 s |
| 2–10 | one second more than the failure before: 3 s … 11 s |
| 11–15 | 600 s (10 min) |
| 16 and after | 28 800 s (8 h) |

The owner's schedule of 2026-12-19 (it was 3 s ×4, 10 min ×2, then 8 h). Ten
cheap guesses cover typos and a half-remembered password, five more cost ten
minutes each, and past fifteen the working assumption is a deliberate attack.
The price of the longer allowance: someone at the keyboard gets fifteen guesses
before the eight-hour tier rather than six. A copied vault file is attacked
offline, where no UI throttle applies and Argon2id is the control.
`MAX_DELAY_TIER` (16) is the first eight-hour failure, and the "*n* attempts
remaining before 8-hour lockout" line under a password box is shown after the
fourteenth and fifteenth failures (`dialogs::lockout_warning`). Both the count *and* the wall-clock time of the last failure
are persisted and HMAC-protected, so neither the schedule nor the wait it imposes
is cleared by relaunching or by a reboot: the countdown is computed from the
stored `last_fail_at`. **This schedule is the only one there is** — both counters
below run it, through the same `delay_secs`.

**The charge is taken before the derivation that tests it.** `attempt_unlock`
charges synchronously on the UI thread and spawns the Argon2id job only
afterwards, and it **refuses the attempt outright** when the charge cannot land.
Killing the process mid-derivation therefore costs an attacker a counted guess.
The same ordering holds on the restore path. An attempt that cannot be charged is
not a free one, but the two paths make it cost differently. On the lock screen
`Charge::Unwritable` and `Charge::NotAContainer` end the unlock with a message
and no derivation. On Restore the attempt goes ahead, priced as if the schedule
had reached the eight-hour tier: when either half of the charge — the trailer
of the file being restored from, or the machine-local entry — cannot be written,
`main_window::charge_failed_restore` sets the count to at least
`MAX_DELAY_TIER` (a file on read-only media is the ordinary case).

**What charges what.** Every password prompt that opens a vault-format file is
throttled, against the vault it is actually guessing at:

| Prompt | Charges |
|---|---|
| Lock screen | the live vault's trailer |
| Restore from backup | **the backup's own record** (trailer + machine-local entry) |
| Mistyped recovery code | **nothing at all** |
| Malformed container | **nothing** — and it is never reported as a wrong password |
| `agamemlock-decrypt` | **nothing** — it is outside the throttle entirely |

**Restore charges the backup, not the live vault,** because a backup holds a
vault this machine may never have had: charging it to the live vault meant a
failed restore locked the working vault, and meant the first backup password
inherited whatever tier the lock screen had reached. So a wrong backup password
leaves `vault.agamemlock` byte-for-byte as it was and does not move the live
vault's state, and the count survives cancelling Restore and restarting the
application.

A **mistyped recovery code** charges nothing: it is caught by its check character
before any key is derived, which makes it a typing mistake rather than a guess.

**Only a proven password clears the count** (`DEC-3`, decided 2026-12-21). The
charge is taken before the password is tested, so every outcome says what
becomes of it (`UnlockFailure::charge_effect`): a wrong password keeps it; an
unlock that opens, and a TPM failure — the TPM is asked only after the header
HMAC has verified under the password — clear the whole count; **everything
else** gives back this attempt's charge and leaves the count standing before it
untouched, count and timestamp: a damaged body, a structural refusal, an
internal failure such as the memory pre-flight or a worker thread Windows will
not start (`BUG-31`), and a declined promotion of an interrupted save (§7.1).
Clearing on an internal failure used to let a provoked
"not enough memory" reset the schedule after every ten cheap guesses. Pinned by
`vault::error::tests::only_a_proven_password_clears_the_earlier_count` and
`stress::unlock_writes::an_internal_failure_does_not_clear_a_count_already_standing`.
Clearing and giving back open the file again right after all of it was read,
which is when a virus scanner is likeliest to be holding it, so that open is
retried once on a sharing violation, as the charge's own is (`BUG-30`).

**The trailer fails open.** `decode_state` verifies the tag in constant time with
`verify_slice`; `state_from_bytes` returns the zero state for a missing, short or
unverifiable trailer. A damaged counter cannot lock an owner out of their own
vault.

### 6.2 The machine-local Restore attempt counter

A count kept only inside the backup leaves copying open: ten copies made before
the first guess would be ten independent budgets. **The vault UUID is identical
in every copy**, so the second record is keyed on it and stored where no copy of
the file can carry it:

```text
HKEY_CURRENT_USER\Software\AgamemLock\RestoreAttempts
```

One `REG_BINARY` value per vault UUID, named by that UUID in lower-case hex.
**No file is created anywhere** — not in the vault directory, not in `%APPDATA%`
— because a file beside the vault would be copied by the same command that
copies the backup. The value is a **DPAPI**-protected blob, current-user scope,
holding the same 44 bytes as the trailer under its own domain separator
(`MACHINE_V1 = 0x04`), HMAC-keyed by `vault_uuid ‖ machine_identifier` so that an
entry lifted out of one machine's hive does not replay on another. Neither key
half is a secret; DPAPI provides the confidentiality. Both records are charged
and refunded together.

**A missing entry is zero attempts and no lockout** — that is a new PC, a
reinstall or another Windows account, exactly what a backup is for. **A damaged
entry fails closed**, at the schedule's ceiling, and a charge against it resumes
from the ceiling — the opposite of the trailer's fail-open rule, because
refusing to trust a registry entry destroys no vault and no note.

**What this defends against: duplication of the backup on the same Windows
account.** Copies, renames, moves and ten files on one USB stick all resolve to
one entry and one budget. That is the whole of the claim.

**What it does not defend against.** An attacker who can `fully control` the
machine can delete the value (missing means zero, by the rule above), restore a
saved hive, use another account or machine, or skip AgamemLock and attack the
file offline. Against them neither counter is in the defence: **what defends the
backup there is its two secrets — the 128-bit recovery code first, not guessable
at any price, and then Argon2id at the cost the file declares** (m = 256 MiB,
t = 3, p = 4 for every file this build writes) over a password whose strength is
the user's. A backup copied to a **second machine** gets a fresh budget there,
by the same rule that makes the new-PC case work (`B-03`).

### 6.3 Auto-lock

The vault locks itself a fixed time after it was unlocked — 1, 5, 15, 30 or 60
minutes, or 4 or 8 hours (`AUTOLOCK_OPTIONS`), 15 minutes by default, set in the
**Settings** window (`Ctrl+P`). The countdown in the status bar turns red in the
final minute.

**It is a countdown from the unlock, not an inactivity timer, and using the
application does not extend it.** A timer reset by typing keeps a vault open
indefinitely for exactly the person sitting at an unlocked machine. The one
thing that restarts it, besides an unlock, is saving a new value in Settings:
the countdown starts again at the new value (`security::autolock`'s module
doc, `AutoLockTimer::new_with_minutes`).

Locking wipes the decrypted vault and every editor buffer, releases the vault
file handle and clears the clipboard immediately (§6.5). **The save before the
lock is attempted, and a save that fails is reported**: it goes through
`main_window::persist_vault`, the editor's save path (§7.3 names the Exchange's
second one), a write that cannot complete (a full disk,
a file an antivirus holds) does not stop the lock, and
`App::save_edits_before_locking` hands the lock screen the reason. What is lost
is lost loudly. **A title the vault refuses does not take the text with it**
(`BUG-35`): an empty title, or one another note has, stops [Save] with the user
there to correct it, and used to stop this save too, with nobody there. Now the
note keeps the title it had, the text and the tag are written under it, and the
lock screen says that the new title was not saved.

**A Windows session lock locks the vault too** (`M-16`), **and the end of the
session saves and seals it** (`BUG-27`). `security::session_lock` subclasses the
window procedure of the application's own window — the one eframe made it with,
kept by `security::app_window` (`BUG-34`), not whichever window of this thread
Windows lists first — registers it with `WTSRegisterSessionNotification`, and
raises a flag on `WTS_SESSION_LOCK` and on `WM_ENDSESSION` with the session
really ending. A frame reads the flag, and the hook has `winit` run that frame
before it passes the message on: an idle window would otherwise paint nothing
for up to a minute, with the vault open behind the Windows lock screen, and once
`WM_ENDSESSION` has been answered Windows may end the process.

* **A session lock** is a trigger only: the countdown is neither reset nor
  consulted, or locking the screen would extend a session.
* **The end of the session** is a shutdown, a restart, a sign-out, or Windows
  closing the application for an update. No window is asked to close then, so the
  `✕`'s question was never put and the edits went with the process.
  `App::close_if_session_ending` saves them without asking, as a lock does, seals
  the vault and closes the window. It first waits for a job in flight, 3 seconds
  at the most (`SESSION_END_JOB_WAIT`), because Windows gives an application
  about five. A save that fails leaves the vault open with the edits in the
  editor and says why: when only this application was being closed, the user is
  still there. AgamemLock never holds up a shutdown: `WM_QUERYENDSESSION` is left
  to Windows' own answer.
* **An update of the package while it is open** depends on the Windows. Windows 11
  sends a packaged application it has to close the same messages and waits 30
  seconds, so the edits are saved. Windows Server 2022 and 2025 end the process
  without a word: the vault is whole (§7.3), an edit not saved yet is gone. Both
  were observed with forced updates on 2026-12-22. An update nobody forces waits
  until the application has been closed.

**Console and remote disconnects are not wired** (§16). A registration Windows
refuses leaves the application as it was and is tried again on the next frame;
`WM_ENDSESSION` needs none.

**A file window does not hold any of it up** (`SEC-03`). The four windows in
which a file is chosen — backup, restore, Send, Get — are Windows' own and run
until they are answered. They used to be opened on the UI thread, so while one
was open nothing painted, and the countdown, `Win+L`, the clipboard clear and the
end of the session all waited for it. Each now has a thread of its own
(`ui::file_window`): a command asks for the file, the end of the frame opens the
window over the application's, and a later frame takes the answer. Meanwhile the
application behind it takes no keyboard and no mouse. A lock drops the request,
and the backup password in it, and the lock screen says that no file was saved
or opened; Windows' window stays until somebody closes it, and what is chosen in
it by then goes nowhere.

**Nor does the menu of the window, or moving it** (`SEC-05`). While the menu that a
right click on the title bar opens is up, or [Move] is chosen in it, Windows hands
out the messages from a loop of its own, and `winit` wakes for a time in its own
loop alone. So nothing due by the clock came: the countdown and the clipboard clear
waited until somebody closed the menu. The session hook now sets a Windows timer
when such a loop begins (`WM_ENTERMENULOOP`, `WM_ENTERSIZEMOVE`), has a frame run
once a second for as long as it lasts, and stops the timer with it. The menu itself
stays open over the lock screen, and is Windows' own.

**Sleep and hibernation.** Nothing hooks the power messages; two existing
paths cover a machine that sleeps with the vault open. Waking to the Windows
sign-in screen is a session lock, so `WTS_SESSION_LOCK` locks the vault as
`Win+L` does. And the countdown is `std::time::Instant`, which on Windows reads
`QueryPerformanceCounter`; that counter is expected to keep running through
sleep, so a deadline that passed while the machine slept locks the vault on the
first frame after waking. Both are Windows behaviour no test here can produce;
the hand-run Windows test pass checks them on a real machine.

**No operation is interrupted by a lock.** One that writes would leave the vault
half changed, and none can be cancelled once it has started. So with an operation
running every lock is the same two steps (`App::request_lock`): the vault leaves the
screen at once, and it is torn down when the operation has ended, however long that
takes. The lock screen then says how it ended. That holds for the padlock and
`Ctrl+L`, for the countdown and `Win+L` (`App::lock_unattended`), and for the `✕`,
which closes the window afterwards (§12). The countdown used to wait with the vault on
the screen, which is why its wait had to be bounded (`M-10`), and then to lock without
a word: a backup that had failed looked like one that had not (`BUG-63`). Pinned by
`app::tests::the_auto_lock_hides_the_vault_and_waits_for_the_job` for every kind of
job and by `stress::lock_machine::every_lock_call_site_uses_the_right_entry_point`.

**All of it works in a minimised window** (`SEC-07`). eframe runs only `App::logic`
there, never `App::ui`, and a wake that has been used does not come again. Three
things were left to a frame that did not come until somebody opened the window:

* **What an operation had found.** One that had ended still counted as running, so the
  countdown and `Win+L` waited for it, and the vault stayed open for hours; a vault
  that had been unlocked there had no countdown over it at all. `App::logic` now
  applies the outcome itself, before the locks when no vault is open and right after
  a lock that has to wait.
* **egui's copies of the text boxes**, the undo history of the note among them
  (`SEC-01`, §6.4).
* **A clipboard clear that failed at the lock**, because another program was holding
  the clipboard. The next try waited for the end of the copy's 30 seconds.

And `Win+L` pressed while the password was still being checked found no vault to seal
and was spent, so the vault opened a second later in a session that was locked. The
event now waits until that operation has reported.

**What a password has opened on the lock screen does not wait there for ever**
(`SEC-08`). Two windows hold decrypted notes with no vault open: the question whether
an interrupted save may take the vault's place (§7.1), and a restored backup that
waits for its new password (§7.5). No countdown ran over either and `Win+L` passed
them by. Whoever came to the computer an hour later could answer the first and be in
the vault, or give the vault in the backup a password of their own. Both now have the
auto-lock's default time, 15 minutes, and a session lock ends them as well: the
question as [Cancel] does, with the attempt given back, the restore by closing its
window.

### 6.4 Memory hygiene

The 32-byte session key lives in a guard that pins its pages with `VirtualLock`
(`security::memlock::lock_memory`), so it does not reach the pagefile; on drop it
zeroizes the bytes and *then* unlocks them. A `VirtualLock` that fails is not
fatal — `lock_memory` logs it and carries on, and the key's pages are then as
pageable as any other — so "not in the pagefile" holds when the lock was granted,
which the per-process working-set limit decides, not this program.

**A page is unlocked only when no other locked buffer is on it** (`SEC-02`).
Windows keeps no lock count: `VirtualLock` and `VirtualUnlock` act on every page a
range touches, and one unlock undoes any number of locks. The keys are 32-byte
heap allocations, so two can share a 4 KiB page, and dropping a short-lived one
(each save of a TPM-bound vault makes and drops one) then made the session key's
page pageable again for the rest of the session. `security::memlock` now
keeps the list of locked regions itself and unlocks only the pages the last region
leaves (`security::memlock::tests::a_page_two_regions_share_is_released_with_the_second`,
and the same against Windows itself in the test beside it).

**The session holds the derived key, not the master password** — the password
is wiped as soon as the vault opens, so a RAM dump yields a key that opens this
vault and nothing else, not a password the user may have reused for a backup.

Every other copy of a password or a decrypted note is `Zeroizing` or explicitly
zeroized: `Note`, `IdentityKeypair`, `Contact`, `VaultPayload`, `DerivedKey`,
`CarriedProtections`, the editor's buffer type and the two dalek wrapper types
have `Drop` → `zeroize`. Tags are content and are treated as the title is:
`Note`'s wipe clears its `section`, `SectionNames` wipes itself and is listed in
`VaultPayload`'s own `Drop`, a rename wipes each outgoing name, and
`App::zeroize_secrets` wipes the staged tag, the search filter, the content-search
index (`ui::note_list::ContentIndex`, §12) and the Tag Names dialog's boxes.

**egui's own copies of what a text box holds** (`SEC-01`). Every `TextEdit` keeps
a `TextEditState` in the egui context's memory, and inside it an undo history that
clones the box's whole text on every frame the box has the focus — up to a
hundred states, out of reach of any `App` field. Ctrl+Z restores from it even in
a masked box, so until `SEC-01` a master password typed on the lock screen came
back with Ctrl+Z after the unlock had wiped the buffer, and again after the next
lock: anyone at the machine could reopen a locked vault without the password.
Three rules now keep those copies away:

* **No secret box has a history.** `ui::clear_undo_history` empties it after the
  widget runs, every frame it is drawn: in `ui::dialogs::password_field`, the one
  helper every password box goes through, in the Restore recovery-code box, and
  in the note body in **both** modes — view mode is a focusable widget under the
  same id, and a note only ever read used to leave its full text there. Pinned by
  `ui::dialogs::tests::a_password_box_cannot_undo_back_to_a_wiped_password`.
* **The note title box has one history per edit session**, under an id that
  carries the note and the session, as the body's does, so Ctrl+Z in one note's
  title can no longer bring back the title typed into another.
* **A lock forgets every box.** `App::lock` sets `forget_text_edit_state`, and the
  first frame after it (`App::forget_text_boxes_after_a_lock`) drops every `TextEditState`
  egui holds (`ui::forget_every_text_edit_state`): titles, search queries, contact
  names, caret positions. Pinned by
  `app::tests::a_lock_forgets_every_text_box_egui_remembers`.

What this cannot do is overwrite them: egui gives no mutable access to the states
it holds, so the cleared ones are freed, not zeroed — the same footing as the
galley cache and a reallocated `String` in the table below.

**An input method never gets a secret** (`SEC-04`). Japanese, Chinese and Korean
are typed with one: a program that gets each key before the application does,
shows what was typed in a window of its own, in clear text, remembers words to
suggest them again, and may ask a server for suggestions. Windows switches it off
in its own password boxes. egui asks for one in every box that has the keyboard;
for a password it only adds that the box holds one, which `winit` ignores on
Windows. So a master password typed with Japanese input still on went into the
input method, which on Windows 11 showed it in clear text on the lock screen, and
the box, which takes ASCII only, stayed empty.
`ui::refuse_input_method` takes the request back: in `ui::dialogs::password_field`,
masked or with the eye held down, in the Restore recovery-code box, and in a note
that is not open for editing, where typing goes nowhere. Pinned by
`ui::dialogs::tests::a_box_for_a_secret_asks_for_no_input_method` and
`ui::note_editor::tests::only_a_note_open_for_editing_asks_for_an_input_method`.
Every other box, the text of a note included, is typed with it (§9).

**The Argon2id working set is wiped as well** (`P-06`) — 256 MiB of 1 KiB blocks
at the profile every file this build writes, which the crate's `zeroize` feature
does not reach. `crypto::kdf::Argon2Arena` **owns that allocation** and
`derive_key` hands it to the crate through
`Argon2::hash_password_into_with_memory`; the arena's `Drop` wipes it on every
exit path, a derivation abandoned by a cancelled job included. There is one
array, not two, and nothing in `vendor/` is modified. **It is kept**: option B,
decided on 2026-12-06 on a bound rather than on the ARM64 measurement it had
waited for (§17).

**What is still not wiped, and what is not locked:**

* **The Argon2id working set is not page-locked.** `VirtualLock` over a quarter
  of a gigabyte fights the per-process working-set limit, and an unlock that
  fails for want of locked pages is worse than a page that may be swapped
  (`M-01` option B, declined). What the crate wipes itself, through its
  `zeroize` feature, is its short-lived pre-images of the key — the initial hash
  `H0` and the final block. **Full-disk encryption is the mitigation**, as for
  everything in §9's pagefile paragraph.
* **Stack-local intermediates.** A value in a register or a spilled stack slot,
  or the source of a moved `[u8; 32]`, is out of reach of any guard.
* **The derived subkeys are not page-locked** (`M-02` option B). `SessionKey`
  holds the master key alone and `subkeys()` re-derives the pair per call, so the
  AEAD and header-MAC keys exist for one encode or decode, `Zeroizing`, returned
  by value — on the stack (`crypto::kdf::Subkeys`), as the table below says.
* **The unsealed TPM supplement is not page-locked** (`T-05`): unsealed, mixed by
  HKDF, wiped — on the decode, a save (before the file is written), enabling the
  binding and a password change. Pinned by
  `vault::storage::tests::the_tpm_supplement_never_outlives_the_hkdf_mixing`. The
  copy that keys a **counter trailer** (§6.1, §6.2) is held in `Zeroizing` for
  the length of a Restore flow, which needs it for every trailer read and write.
* **Decrypted note content is deliberately not locked** — buffers the size of a
  vault's contents exceed the working-set limit (`security::memlock`).
* **And `panic = "abort"`** (§3): no destructor runs on a panic. The crash
  guard below wipes what it can name before the abort; what it cannot name is
  listed with it.

#### Crash reports (`PRIV-01`, option (б), decided 2026-12-06)

Every crash of a release build ends in Windows Error Reporting (WER): a panic
aborts (`panic = "abort"`, which on Windows is a fail-fast), and an access
violation or a fail-fast Windows raises itself goes there directly. Depending on
the user's diagnostic-data settings WER may send a report to Microsoft, and a
report can carry a memory dump. While a vault is open the process holds
decrypted notes, password input, derived keys and identity private keys. The
publisher does not download or open these reports (`packaging/PRIVACY.md`); the
point of this section is that a report should not carry them in the first
place. `security::crash_guard` is the defence, in three layers:

1. **The panic path wipes before it aborts.** One hook, installed by
   `crash_guard::install()` only under `cfg(panic = "abort")`, runs before the
   abort and (a) wipes the **owner** — the `App`, registered by `main` as soon as
   eframe builds it — through `CrashWipe::wipe_for_crash`, which is
   `App::zeroize_secrets` plus dropping the payloads a Restore or an import is
   holding and the outcome channel of a job in flight; (b) zeroes every
   **registered region**: each `VirtualLock`ed buffer (`memlock::lock_memory`
   registers what it locks, so every `DerivedKey` and `RecoveryCode` is in the
   table for exactly its lifetime) and the Argon2id working set
   (`Argon2Arena`); (c) chains the hook that was there before. Every call
   eframe makes into the `App` — `raw_input_hook`, `logic`, `ui`, `clear_color`,
   `on_exit`, `Drop` — holds
   the owner's **turn**, so a panic on the worker thread waits (at most 2 s) for
   the UI thread to finish its frame before it touches the `App`; a panic on the
   UI thread wipes on its own thread at once. The table is a fixed array of 64
   slots behind a spin lock, so it needs no allocation, and the hook never waits on
   a lock a frozen thread holds for more than 250 ms.
2. **Registered regions are excluded from WER reports.** Each region is also
   passed to `WerRegisterExcludedMemoryBlock`, which "marks a memory block (that
   is normally included by default in error reports) to be excluded", and
   `WerUnregisterExcludedMemoryBlock`'d before it is freed. This reaches the
   crashes the hook never sees: an access violation, `std::process::abort`, a
   fail-fast raised by Windows.
3. **The process asks WER for no heap.** `install()` calls
   `WerSetFlags(WER_FAULT_REPORTING_FLAG_NOHEAP)` — "Do not collect heap
   information in the event of an application crash or non-response". This is
   the layer that reaches what no table can name.

Nothing here needs administrator rights, writes the registry or changes a
system-wide setting, and crash reporting itself stays on: the publisher keeps
the aggregate crash statistics Partner Center shows.

**Where each secret is, and which layer covers it:**

| Secret | Lives in | Panic wipe | Excluded block | No-heap flag |
|---|---|---|---|---|
| Session key, backup and TPM-mixed keys (`DerivedKey`) | page-locked heap | **yes** (region) | **yes** | yes |
| Backup recovery code (`RecoveryCode`) | page-locked heap | **yes** (region) | **yes** | yes |
| Argon2id working set (256 MiB) | heap (`Argon2Arena`) | **yes** (region) | **yes** | yes |
| Open vault: notes, titles, tags, identity keys, contacts | heap (`App::vault`) | **yes** (owner) | no | yes |
| Editor, title, search and password buffers; staged dialog state | heap (`App`) | **yes** (owner) | no | yes |
| A held unlock, a Restore payload and TPM supplement, an imported note | heap (`App`) | **yes** (owner) | no | yes |
| A job's finished result waiting in its channel | heap (`jobs::Pending`) | **yes** (dropped) | no | yes |
| A job's password and the payload it is encoding or decoding | worker thread's heap | no | no | yes |
| Derived subkeys, an `.agasec` message key, dalek and Argon2 temporaries | **stack** (transient) | no | no | **no** |
| Laid-out note text in egui's galley cache | heap (egui) | no | no | yes |
| A text box's caret and undo state (`TextEditState`) — secret boxes keep no history; the rest are dropped on lock (`SEC-01`) | heap (egui) | no | no | yes |
| Old buffers left behind by a `String` reallocation, and copies that live for one frame (a title or a tag name being drawn, a text being compared) | freed heap | no | no | yes |

**Rejected, and why.**
`WerAddExcludedApplication` turns reporting off for the executable altogether
(no statistics left for the publisher) by writing a persistent per-user registry
value outside the application, which an MSIX package's registry virtualization
would in any case keep away from WER. Excluding thread stacks would remove the
stack every crash bucket is computed from. Walking the heap from the hook would
deadlock against threads suspended while holding the allocator. Registering
every `String` separately would chase reallocations and exhaust WER's
registration limit (`WER_MAX_REGISTERED_ENTRIES`). Installing the hook in builds
that unwind was rejected too: a panic caught further up could carry on with a
zeroed key and save under it.

**Residual risk — what none of this can promise:**

* **Stack-resident secrets.** A dump always carries the crashing thread's
  stack, and the subkeys and library temporaries in the table above can be on
  it at the moment of a crash.
* **Dumps WER does not control.** A full or custom dump an administrator
  configures under `LocalDumps` — "configured and controlled independently of
  the rest of the WER infrastructure" — a dump taken from Task Manager, a
  debugger, a kernel or full-memory dump, hibernation and the page file.
* **A fault before the hook runs**, inside a Win32 call, a graphics driver or
  other native code, and a crash that corrupts the very memory the hook reads.
* **A wipe racing a save.** The owner's turn keeps the hook off the `App`
  mid-frame, but a worker job writing a vault while the UI thread panics keeps
  running until the abort; the abort follows the wipe within microseconds, and a
  write is milliseconds, so the window is real but narrow. Nothing the job
  writes is plaintext.
* **Rust's aliasing rules.** A panic on the UI thread wipes the `App` through a
  pointer while the frame that panicked still borrows it. The process ends
  immediately afterwards and nothing reads the `App` again, but it is formally
  undefined behaviour, stated rather than hidden.
* **The clipboard.** A note copied less than 30 seconds before a crash stays
  on the clipboard, which outlives the process (§6.5); only a lock or a clean
  close clears it.

**Seen on Windows** (2026-12-22, Windows Server 2022 and 2025). The
development-only crash drill (`security::crash_drill`, feature `crash-drill`),
which `release::the_crash_drill_is_absent_from_every_release_artefact` keeps out of
every release artefact, ended the program on purpose with a note open: by a panic,
a panic on the worker thread, an abort and an access violation, each as released
and, in a scratch build, with the three layers switched off.

* **The report Windows makes by itself** held stacks and no heap: nothing of the
  note, the password or the session key, with the layers or without.
* **The memory a reporting service may ask for afterwards**
  ([MS-CER2](https://learn.microsoft.com/en-us/openspecs/windows_protocols/ms-cer2/5f3ccbc1-84ec-4235-ba0b-9a8ac6fcc00e)).
  A stand-in for the service asked. Without the layers Windows sent it 50 to 66 MB,
  with the text of the note in there 60 to 104 times and the session key once. As
  released it sent no heap and nothing of either. The same held for a report another
  program requests about the running application.
* **It is the no-heap flag that decides it**: Windows made no heap dump at all, so
  the excluded blocks were never put to the test.
* **A full dump set up with `LocalDumps` heeds neither**, as said above. Taken from
  the program as released, it held the note, and after the access violation the
  session key; after a panic, where the hook had wiped it, not the key.

Sources (Microsoft Learn, read 2026-12-06 through the `MicrosoftDocs` sources
on GitHub; page dates in brackets): [WerSetFlags](https://learn.microsoft.com/en-us/windows/win32/api/werapi/nf-werapi-wersetflags)
(2023-07-26), [WerRegisterExcludedMemoryBlock](https://learn.microsoft.com/en-us/windows/win32/api/werapi/nf-werapi-werregisterexcludedmemoryblock)
(2023-07-25), [WerUnregisterExcludedMemoryBlock](https://learn.microsoft.com/en-us/windows/win32/api/werapi/nf-werapi-werunregisterexcludedmemoryblock)
(2023-07-26), [WerAddExcludedApplication](https://learn.microsoft.com/en-us/windows/win32/api/werapi/nf-werapi-weraddexcludedapplication)
(2023-07-21), [Collecting User-Mode Dumps](https://learn.microsoft.com/en-us/windows/win32/wer/collecting-user-mode-dumps)
(2024-07-18), [WER Settings](https://learn.microsoft.com/en-us/windows/win32/wer/wer-settings)
(2021-03-12).

### 6.5 The clipboard

Any copy through the application's copy channel — `Ctrl+C`, the editor's context
menu, the identity key, the vault folder, the repository address selected on
About — and the recovery code's Copy (§5.3)
arm a **30**-**second** timer
(`clipboard::CLIPBOARD_CLEAR_AFTER`). **Locking the vault clears the clipboard
immediately**, and **so does closing the application**, because the Windows
clipboard outlives the process that wrote to it and the timer does not. A clear
that fails — another process holding the clipboard — keeps the timer armed,
already due, and is retried about once a second.

**Only this application's copy is cleared** (`ARCH-03`). The armed clear
(`clipboard::PendingClear`) remembers the last copy as a `CopyFingerprint` —
SHA-256 over a fresh random salt and the text, never the text itself, so the
record can outlive a lock without a copy of a note outliving it. Every clear,
timed or on lock or exit, first reads the clipboard: the copy still there is
cleared; text the user has copied in another application since is left alone,
and so is a clipboard with no text on it, since every copy this application makes
is text. **When the comparison cannot be made, the clear happens anyway** — a
clipboard that cannot be read, or a copy that could not be fingerprinted, is
cleared as before. The read and the clear are two clipboard sessions, so a write
landing between them is still erased, in a window of microseconds.
`PendingClear::clear_now` is the only route to the clear, pinned by
`security::clipboard::tests::arch_03_every_clear_goes_through_the_comparison`.

**Every copy carries the Windows exclusion formats** (`M-03`). Clearing replaces
what is *on* the clipboard; it never removes the entry Windows keeps for
`Win+V`. So the copy itself declares that entry unwanted:
`ExcludeClipboardContentFromMonitorProcessing`, and `CanIncludeInClipboardHistory`
and `CanUploadToCloudClipboard` both `0` — the history, and the sync to other
devices signed in to the same Microsoft account. They have to be set in the
*same* clipboard session as the text, because `SetClipboardData` needs the
ownership `EmptyClipboard` assigns and a clipboard another process has filled and
closed cannot be marked. So on Windows
`security::clipboard::write_excluded_from_history` writes the text and the three
markers together, and the copy is then taken off egui's output so the
integration does not write the same bytes again without them.

**There is one copy channel, and one exception**: `egui::Context::copy_text`,
which every copy above and egui's own selection copy go through, and which
`App::ui` observes at the end of every frame. The timer is armed *before* the
write, so a copy cannot land without one. The exception is the backup recovery
code's Copy button (§5.3), which writes directly and fails closed; the set of
clipboard writers is pinned by `release::tests::the_clipboard_writers_are_exactly_these`.

**It is best-effort, in one direction.** A clipboard this process cannot open
leaves the copy to the integration's `arboard` write, which retries on its own:
the user gets the copy, without the exclusion. Off Windows there are no such
formats and nothing to exclude from.

**None of it can be observed here** — there is no clipboard, no `Win+V` and no
`SetClipboardData` on Linux. The suite proves that a real editor copy reaches the
function that sets the formats, that the three names are spelled as Windows
registers them, that they are set inside the session that wrote the text, and
every arm of the `ARCH-03` decision. That Windows 11 keeps such a copy out of its
history was seen once, by hand (§15).

### 6.6 Screen-capture exclusion

**Optional, per vault, and on by default for every new vault** (`N3`, the
owner's decision of 2026-12-15; off by default from `REL-04`, 2026-12-06, until
then, and always on before that, UI pass 3 D13). Settings → **Allow Screen
Capture** turns it off and **Block Screen Capture** turns it back on; the row's
tick box says which is in force.
Both directions open a sub-window that asks for the master password and verify
it exactly as the TPM dialogs do — `storage::verify_master_password`, the same
decode, on a background job, nothing charged to the throttle, the typed password
zeroized on submit, Back and ✕, and a wrong password reads the same sentence.

**Where it is stored.** The last field of the encrypted payload,
`VaultPayload::screen_capture_protection` (payload version 7, §4). It is in the
vault the way the auto-lock timeout is, so it travels with every backup and
restore and is in no file beside the vault: deleting files, moving the vault,
opening a backup on another PC or reinstalling Windows cannot change it short of
the vault itself. A version-6 payload — every vault written before `REL-04` —
reads as **off**. The setting is saved through `persist_vault` like the
auto-lock; **a save that does not land changes nothing** — the payload and the
"not on disk" flag are put back, and the dialog stays open and says so.

**Where the default comes from.** `VaultPayload::new`, and nowhere else: it is
the payload Create new vault writes (`jobs::create_vault`, §7.2), so a new
vault's file holds *on* before its first unlock and the first frame that shows
it is already excluded. Nothing applies the default at display time or to a
payload that was decoded: **an existing vault keeps the value its payload
stores, and a restored backup the value the backup carries** — a backup of a
vault turned off restores off. There was no migration and there is no new file,
registry value or format change: the field, its place in the payload and
payload version 7 are as `REL-04` made them.

**When it applies — `App::sync_capture_protection`**, called at the start of
`App::logic` and again at the end of `App::ui`, after the screens and before the
frame is presented, so a vault that opens during a pass is excluded before its
first frame is shown. The rule is **no open vault, no protection**: wanted means
a vault is open *and* its setting is on. While wanted, every top-level window
this process owns gets `SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE)`,
retried once a frame until **the application's own window** has accepted it
(`BUG-34`, `security::app_window`). The process also owns windows that show
nothing, `winit`'s and the input method's, and any one of those accepting used
to count, with no warning if the vault's window had refused. When it stops being
wanted — turned off,
or the vault locked — the exclusion is held for `CAPTURE_RELEASE_FRAMES` (2)
more **painted** frames (`Context::cumulative_frame_nr`, repaints requested
meanwhile) and then released with `WDA_NONE`: the frame already on its way to
the screen still shows the vault, and nothing flickers. The lock and create
screens are therefore unprotected.

**A change of the affinity is followed by a move of one pixel and back**
(`BUG-51`, 2026-12-22, `screenshot::put_the_picture_back`). The window manager of
Windows 10, which Windows Server 2022 shares, loses the place of a Direct3D picture
in its window when the affinity changes, in either direction. It then draws it from
the corner of the window and not of the client area: at 100 % scaling 31 pixels too
high and 8 too far left. The menu bar of the vault that had just been opened was
hidden behind the title bar, no control was where it could be clicked, and it stayed
so until the window was minimised or moved. Protection is on for a new vault, so that
was the first thing its owner saw. Of the cures tried in the running program only a
move helped: painting, input, `RedrawWindow`, `SWP_FRAMECHANGED`,
`DwmExtendFrameIntoClientArea` and another non-client rendering policy changed
nothing. The picture is back in its place within a frame or two, with every processor
busy as well. Windows 11 needs none of it and shows no difference. A minimised window
is left alone, because restoring it is a move. That the window is moved, once for a
change and never without one, is a test on Windows
(`security::screenshot::tests::a_change_of_the_exclusion_moves_the_window_a_pixel_and_back`);
where the picture is can only be seen from outside (§15).

**It is best-effort, and a failure is not silent** (`M-04`) — **while it is
on**. After **120 consecutive frames** in which it is wanted and not in effect —
two seconds at the most — `screenshot::ExclusionWatch` produces one security
notice and raises a persistent indicator that stays on the status bar for as long
as the exclusion is missing (§12). With protection off the watch is fed "in
effect", so neither ever appears: they mean "on, and Windows refused it", never
"off".

The count is of frames, and **an idle window paints none**, so
`sync_capture_protection` asks for them itself until what is painted says what is
so (`BUG-36`, 2026-12-22). It used to count only the frames something else had
asked for: a user who opened the vault and read, without moving the mouse, was
never told. Once the indicator is up nothing more is asked for.

The threshold is not politeness: it is the whole of the anti-flicker rule. The
affinity call is made before the native window exists, and on the frames between
the first egui pass and the first `HWND` it correctly reports failure. A warning
on the first failed frame would fire on every launch, and an indicator driven by
the raw result would blink off the moment the window appeared. The sentence is
**one-shot per session** — a display that refuses the affinity goes on refusing
it, and repeating the sentence every two seconds would be the flicker written out
in words — while the indicator is not, because the condition is what it reports.

**Fail-open.** Nothing on this path refuses anything: refusing to unlock a vault
a display will not protect would turn a driver refusal into an inability to
open your own notes.

And **native file-picker dialogs are not covered**: exclusion is applied to the
windows this process owns, and the OS-owned pickers are created afterwards. They
show file paths and filenames, never vault contents.

The affinity failure itself is a manual check (§15).

### 6.7 The panic wipe

**Settings → the flame**, alone in the bottom-right corner of Settings (pre-release
pass A, 1.2; until then it was a row with the word): since `REL-04` on the line
of Vault Info's last row, at the body's right-hand end, beside the Vault folder
button — which stops `WIPE_GLYPH_ROOM` (24 px) short of the edge so the two
never overlap — because the Screen Capture row took the height it stood in
below Vault Info. It is placed, not allocated.
The flame (U+1F525, from the monochrome `NotoEmoji-Regular` face `epaint`
bundles, so egui can tint it) at the body's 12 px, grey at rest and red under
the pointer; its accessible name is "Wipe". It destroys everything in the vault folder that could
hold vault content and exits. **Two confirmations, one of which is typing
`WIPE`; there is no undo**, and the only control that destroys anything is the
confirm button of the second one: the `✕`, Escape and `← Back` all abandon from
either step. That button is **disabled for its first second**
(`ui::dialogs::WIPE_FINAL_ARM_DELAY`, `BUG-10`): it is the rightmost button of the
same footer as the first step's [Wipe Forever], so the two overlap on screen, and
the second click of a double-click on the first used to land on it and wipe.
One second is longer than Windows' default double-click time (500 ms). Pinned by
`ui::dialogs::tests::the_final_wipe_button_ignores_clicks_until_it_is_armed`.

Each target is overwritten in three passes — zeros, then ones, then `OsRng`
random — and then deleted, and the machine-local Restore attempt entries go too,
as the last step. §8 is the exact answer, file kind by file kind.

The three passes are honest about a spinning disk and only about a spinning disk:
on flash, what they guarantee is that the data is gone from the addresses the
file occupied, not from the device (§16).

**How much of a file is overwritten.** A file at or below the 128 MiB vault size
limit is overwritten in full. A larger one — too large to be anything AgamemLock
wrote — has its first 64 KiB, the whole header and so everything that leads to
the key, overwritten three times and is then deleted: that buys time, which a
panic wipe has least of, and leaves ciphertext with no path to a key.

**The order is fixed and the live vault goes first**, then its temp file, then
everything whose name says it is ours, then everything whose header says so —
shortest first, so a planted giant cannot delay the rest of the folder.

**It is armed before anything is destroyed.** `begin_vault_destruction()` is the
first statement of `execute_vault_wipe`; the in-memory secrets are zeroized
**before** any file is touched; every writer checks `refuse_if_destroyed` where
bytes become vault content; a write already inside a syscall undoes itself; and
the target scan is re-run after the key deletions to catch anything a worker
landed.

**It does not reach outside the vault directory** (`B-05`, the intended
boundary), and the confirmation says so in the danger colour — copies in
"another folder, a USB stick, cloud storage" are **not reached**
(`the_wipe_confirmation_says_copies_elsewhere_are_untouched_and_fits`).

### 6.8 Startup known-answer tests

Before any vault file is opened, both binaries run Known-Answer Tests for **all
six** primitives a vault depends on — Argon2id, XChaCha20-Poly1305, HMAC-SHA256,
HKDF-SHA256, X25519 and Ed25519 — against vectors compiled into them, and exit
non-zero if any fails. The GUI runs all six and names every primitive that
failed; the decryptor stops at the first failure and names the six it checks,
not the one that failed. The GUI is a Windows
GUI-subsystem program, so nobody sees its stderr: on Windows it first shows a
message box (`selftest_failed`: this copy failed its self-test, the vault file
was not touched, reinstall from the Microsoft Store) and then exits all the
same (`AUD-01`, `main::tests::a_failed_self_test_is_shown_before_the_exit`).

**Too little memory is not a broken build** (`BUG-29`). Argon2id cannot be
checked without the 256 MiB one derivation takes, and a start with none to spare
used to end in that same "reinstall" box — while uninstalling a Store
application deletes its data folder, with the vault in it. When Argon2id is the
only name that failed, `main::judge` asks it once more through
`crypto::kdf::known_answers`, which tells a shortage from a wrong answer. A
shortage is said as one, by both binaries, and they still exit; a wrong answer
is refused as before.

The risk is not an attacker: it is a dependency update silently changing what a
primitive outputs. Every round-trip test would still pass while every vault on
disk became permanently unreadable. The vectors live in `src/crypto/kdf.rs`,
`src/crypto/cipher.rs`, `src/crypto/ecdh.rs` and `src/crypto/identity.rs` and
**are never to be regenerated to make a failing test pass.**

**Two Argon2id vectors**, at two parameter sets. The second, at `MIN_M_COST`,
can only be reproduced by a derivation that used the parameters it was handed:
it catches a build that reads a file's cost and then derives at its own default
anyway, which the default-profile vector cannot see. Both are project-generated
of necessity — RFC 9106 publishes no vector at 256 MiB — and were cross-checked
against an independent implementation.

**The other four are published vectors** (`M-05`): **RFC 4231** (two HMAC-SHA-256
cases, both with keys shorter than the 64-byte block — the only path this
program's HMAC keys take, at 32, 48 and 52 bytes; the hashed long-key path is not
exercised),
**RFC 5869** (two HKDF-SHA256 cases differing only in salt and info),
**RFC 7748** (§6.1's complete exchange and §5.2's bare scalar multiplication)
and **RFC 8032** (§7.1's first two vectors, one of which signs the empty
message). HMAC keys every header, HKDF mixes both second secrets, and X25519 and
Ed25519 are the whole `.agasec` exchange — a drifted Ed25519 would attribute
files to the wrong sender. Each vector carries its RFC and section in a comment.

They cost microseconds; `lock_screen::verifying_notice()` names no primitive
(`the_lock_screen_is_inert_until_the_self_test_has_passed`). The GUI pays the
production-cost derivation on the first `App::logic` pass after a frame has been
laid out (§3); the decryptor runs the same six from `main`.

### 6.9 Single instance

A named mutex, taken before anything expensive and before any UI (§3, step 2).
Its name is `Global\AgamemLockInstance_v2_` plus the hex SHA-256 of the SID of
the account the process runs as, so one user is one
instance across every session they are signed into and each user's name is
invisible to every other user on the machine.

It is an interface courtesy and **not the vault's protection**: if Windows
refuses to create it the application starts without it, because the vault file
lock, the save-time salt check and recovery's copy-before-rename are what protect
the data and they hold either way.

### 6.10 A tampered file is refused, not misread

A file whose header verifies and whose body does not is reported as damaged
contents under a *correct* password — a different message and a different exit
code from a wrong one, because the header verifying proves the password.

---

## 7. Data flows, with their failure paths

Every operation that derives a key runs on the `jobs` worker; exactly one may be
in flight (`App::pending`), and every spawn site refuses rather than queueing
when the slot is taken. Refusing in front of the file picker is deliberate:
after it, the user would have chosen a destination for an operation that cannot
start. The lock screen's **Restore from backup** and **Create New Vault**, and
the Replace dialog's destructive button, are disabled while a job is out
(`BUG-14`): an unlock lands in `finish_unlock` whatever the screen has done
since, so a vault replaced behind a running unlock used to be opened anyway and
written back by its first save. A worker thread Windows will not start is a
failed operation and not the end of the program (`BUG-31`): `jobs::spawn` hands
back that operation's own failure, which goes the way every other failure of it
goes. The four file windows have threads too (`SEC-03`, §6.3).

### 7.1 Unlock

1. Charge the throttle synchronously on the UI thread; refuse outright if the
   charge cannot land.
2. Parse the header. A malformed or legacy container stops here, costs nothing,
   and is reported as such rather than as a wrong password.
3. Check the machine can spare the memory the *file* declares.
4. Derive on the worker: Argon2id at the file's cost → subkeys.
5. Verify the header HMAC. Failure is one authentication error — for a backup,
   without saying which of password or recovery code was wrong.
6. Only then, if the vault is TPM-bound: unseal the supplement and mix it into
   the encryption subkey with HKDF (`vault::storage::open_with_session`), so a
   wrong password never reaches the hardware.
7. Decrypt and decode the payload. A body that fails under a header that
   verified is **damaged contents**, not a wrong password.
8. Refund the charge; adopt the session key; wipe the password.

**Interrupted-save recovery runs before this.** `vault::recovery` decides
between the live file and a surviving temp file. At startup, **and whenever the
lock screen finds no vault it can read** (`BUG-28`), the temp file is put in place
when the vault file is missing or unreadable; when the vault file is
intact, the first unlock decides between the two by the password and the
payload's own timestamp, and keeps the other aside as
`vault-safety-<ts>.agamemlock` (a live vault that cannot be read is
the one kept as `vault-unreadable-<ts>.bak`). The decision table is in
`vault::recovery`, and no other code is allowed to invent a second rule for it.

Startup alone is not enough, because a save can be interrupted without the
application ending: a program holding the file refuses the rename, and then the
recovery the save itself asks for (§7.3). Once that vault was locked, the lock
screen called it damaged and pointed to a backup, or took it for deleted and
offered to create a new one, with the complete vault lying beside it. The lock
screen now asks before it reads the vault for an unlock, once a second while it
finds none, and before it offers to create one (`App::recover_interrupted_save`).

### 7.2 Create vault

Password chosen under the policy in §10 → fresh 32-byte salt and 24-byte nonce
from `OsRng` → `encode_vault` → atomic save. No recovery code and no TPM
binding; both are later choices. The payload is `VaultPayload::new`, which
carries every new-vault default — screen-capture protection **on** among them
(`N3`, §6.6) — so the vault is excluded from capture from the first frame that
shows it.

The create screen is one step: the name, the password with its live checklist
and strength meter, the confirmation, the standing warning (`create_warning`),
the acknowledgement box and [Create vault], which stays disabled until the name
is set, the password meets the policy, the confirmation matches **and the box is
ticked**. The box says "I understand that nobody can recover this vault without
the master password." The warning above it says the same in its own words
("Your password CANNOT be recovered … Nobody can open the vault without it.");
"not even the author" was dropped from both on 2026-12-17. It starts unticked every time
create mode is entered and is never stored (§8, "Warnings before data loss").
Every line that is only there some of the time has a reserved slot, so nothing
moves as the screen is filled in, and the whole screen fits 414 px with no
scrollbar.

**A create never replaces a vault** (`BUG-09`). Whether anything stands at
`vault.agamemlock` is asked twice — on the form, before a derivation is spent,
and by the job immediately before it writes, because the write zero-overwrites
and replaces whatever is at that path and the derivation between the two takes
seconds — through `storage::vault_file_exists`, which looks at the directory
entry and fails closed: a file that exists but cannot be read (held open, denied,
over the size cap) is a vault, and a folder that cannot be asked is an error. It
used to ask whether the file could be *read*, so an unreadable vault, or one
copied back into the folder during the derivation, was overwritten. With no live
file, a complete interrupted save counts too (`BUG-28`): it is the vault, and a
create would stage its own temp file over it. An unlock asks the same: it says that
the vault was not found only when nothing stands there, and names the reason when
the file could not be read (`BUG-65`).

When a vault already exists, the lock screen's **Replace existing vault** asks
for `CONFIRM` and then scrubs and deletes `vault.agamemlock` and any
`vault.agamemlock.tmp` an interrupted save left, so recovery has nothing to put
back at the next start (`BUG-03`). Safety and unreadable copies are not
touched. A link standing at either name is removed and **not followed**
(`BUG-15`, `security::wipe::must_not_follow`, the panic wipe's own check): the
scrub used to overwrite whatever file the link pointed at.

### 7.3 Save

`vault::storage::atomic_write`: write `vault.agamemlock.tmp`, `fsync` it,
zero-overwrite the outgoing `vault.agamemlock`, rename the temp file over it,
then **`fsync` the containing directory**. A temp file whose write or `fsync`
fails is removed before the error is returned (`BUG-04`): it is not a vault
recovery could use, and on a full disk it holds the space the next unlock needs
for its counter trailer.

**There are two writers, and `vault::storage` holds both.** `atomic_write` writes
the vault under its fixed name and scrubs the outgoing file (F12).
`vault::storage::write_bytes_to` writes **arbitrary bytes to a path the user chose
in a file picker**, staged through `<name>` plus `vault::storage::TMP_SUFFIX`, and
scrubs nothing, because that file is the user's. The full vault backup (§7.4) and
the `.agasec` export (§7.6) go through it, and it is the **only** implementation
of that sequence. Both share `rename_into_place`'s retry, `sync_directory`, the
temp-file naming and the panic-wipe gate at its three positions.
`write_bytes_to` refuses the vault in use as a destination, under any name that
leads to it (`BUG-22`, `storage::ERR_DESTINATION_IS_THE_VAULT`): the picker can be
pointed at `vault.agamemlock`, and until then only the best-effort file lock (§4)
stood between a backup or an `.agasec` export and the live vault.

**Durability is the code's own, not the filesystem's.** The rename is atomic
when it returns, so no kill of this process exposes a half-written vault;
`vault::storage::sync_directory` then fsyncs the directory (on Windows with
`FILE_FLAG_BACKUP_SEMANTICS`) after both writers' renames (`R-05`), so
durability does not rest on the NTFS metadata journal — absent on the FAT32
stick a backup can live on. A sync the platform refuses is reported on stderr and
does not fail the save. **FAT32 itself has not been exercised** (§15). The
renames `vault::recovery` makes use plain `std::fs::rename`, without the retry or
the sync; that is recoverable rather than a gap, because until the rename is
durable the complete temp file is still there and the same decision is taken
again at the next start or unlock (`ARCH-01`).

**A save never overwrites a vault this session did not open.** The session key
is derived from the password *and* the salt of the file it unlocked, and
`save_vault` refuses when the on-disk salt differs
(`ERR_VAULT_REWRITTEN_SINCE_OPENED`) — which is what makes the file-lock release
around the rename survivable. **No save derives a key.**

**A failed rename is retried, then recovered from in-session** (`R-04`). On
Windows a rename onto the live vault can fail transiently — an antivirus or an
indexer holding the file — after the outgoing vault has been scrubbed:

1. `vault::storage::rename_into_place` retries on `ERROR_ACCESS_DENIED` and
   `ERROR_SHARING_VIOLATION`, matched on the raw code and nothing else — four
   attempts over at most 175 ms, enough for a holder that lets go.
2. For one that does not, `write_vault_bytes` (after a rename that failed inside
   the call) and `save_vault` (before its read, for a live file it cannot parse)
   **ask `vault::recovery`**, through `recover_interrupted_save_in` — the same
   function and table startup uses. Neither decides anything itself. The
   write-side branch reads the recovered file back and compares it before
   reporting success.
3. Deliberately *not* recovered from: a live file that parses under a salt the
   session's key does not hold. Something other than this session rewrote the
   vault, and replacing it is exactly what the salt check exists to prevent; the
   refusal is permanent for the session and shown **with no expiry**.

**A save is write-then-commit, so the unsaved-work predicate cannot disagree with
the disk** (`R-01`). The editor stages the change, writes from it, and commits
only when the write succeeds; a write that reached no disk is rolled back
(`VaultPayload::note_snapshot` and `restore_note`), so the note in memory holds
exactly what the file holds and `App::has_unsaved_changes` answers the question
it claims to. What is staged is the **change** — one note's title, content and
tag — not a copy of the vault: `VaultPayload` has no `Clone`, a test asserts it
never gains one, and `clone_for_backup` is its single production copy. A tag
picked in the titlebar (`App::edit_section`) goes through the same bracket,
pinned through a real vault whose file is taken away mid-session by
`ui::main_window::stress::a_staged_tag_is_committed_by_save_and_rolled_back_when_the_write_fails`.

Failure paths that remain:

* `App::unsaved_on_disk` is still set by a failed save, deliberately: the
  rollback does not reach a note added or deleted, the auto-lock timeout or the
  tag names, and for those the flag is the only thing that notices.
* A write that cannot land is **announced rather than kept**: the failure is
  shown for `SECURITY_NOTICE_SECS`, every guard built on the predicate sees the
  work — auto-lock (§6.3), the window closing (§12), a note switch, a backup —
  and the auto-lock hands the lock screen the reason.
* Identity and contact changes, and an imported `.agasec` note, go through a
  **second** save path (`ui::identity_dialog::persist_vault`). It reports its own
  failures and, since `BUG-13`, keeps the same record the editor's path keeps: a
  write that does not land sets `App::unsaved_on_disk`, so the indicator, the
  quit question and the pre-lock save all see it, and one that lands clears it.
  It used to set nothing, so a note imported while the disk was full was shown
  as a status line for a few seconds and then lost at the next quit or lock.

### 7.4 Backup

Settings → **Backup vault** (or `Ctrl+Shift+B`). Two screens (UI pass 3, D7).

1. Refuse if a job is already in flight, and refuse if there are unsaved changes.
2. **Screen 1** asks for a backup password and its confirmation, with the
   checklist and meter, held to the same standard as every other new password
   (§10). The intro says reusing the master password is **allowed**: the
   application holds a derived key and genuinely cannot check, and a user told
   nothing invents a second secret to be careful and then forgets it.
3. **Choose location…** opens the file picker, defaulting to
   `agamemlock-backup-YYYY-MM-DD.agamemlock` — the vault's name is deliberately
   **not** in it, because the filename travels into sync folders and mail
   attachments. What it still discloses — AgamemLock in use, a backup, its date
   — is `B-06` (pinned by
   `backup::restore::tests::the_default_backup_filename_carries_no_vault_name`).
   The date is the local one, like every date shown (`BUG-40`).
   A cancelled picker leaves screen 1 as it was. The picker does not hold up a
   lock (`SEC-03`, §6.3).
4. Generate a 128-bit recovery code from `OsRng` and stage the payload, the
   password and the destination (`App::backup_staged`). **Screen 2** shows the
   code once, in 18 px monospace, with the line explaining its check symbol, a
   **Copy** button (§5.3) and a mandatory checkbox. **No file is written until
   the box is ticked and Create backup is pressed.** While it is unticked, `✕`,
   `← Back` and Escape do nothing, and the top bar, the note list, its header,
   the search bar and every shortcut but `Ctrl+L` are refused with "Save the
   recovery code and tick the box first." Lock, auto-lock and quit still work:
   they drop the code and the staged backup (zeroized on drop) and write nothing.
5. Derive one key from both secrets, `encode_vault` unbound, append a fresh
   counter trailer keyed by the vault UUID alone, and write through
   `write_bytes_to` (§7.3): `<name>.tmp`, `fsync`, the same `rename_into_place`
   with its retry, `fsync` the directory.

The payload reaches the worker through `clone_for_backup` — the only route to a
second plaintext copy of the vault — and is wiped by `Drop` when the job ends,
even when nobody is left waiting for it. **A backup carries every note's tag and
none of the seven tag names**: the copy holds the defaults, so a backup is the
same wherever it is restored and seven owner-chosen strings stay out of a file
built to travel
(`backup::restore::tests::a_backup_carries_tag_assignments_and_not_tag_names`).

**An interrupted backup write leaves the previous backup byte for byte as it
was** (`B-04`). The outgoing file is **not scrubbed** — it is the user's previous
backup at a path they chose, and scrubbing it before a rename that then failed
would destroy it; the same reasoning keeps F12 off the `.agasec` export
(`P-07`). The temp file is removed on every failure, and scrubbed first when the
failure is a panic wipe. A backup temp file in the vault directory left by a
process killed mid-backup is not in Settings → Delete leftover files' list
(`backup::restore::is_leftover_vault_file` matches `vault.agamemlock.tmp` and the
`vault-safety-` and `vault-unreadable-` prefixes only); the panic wipe still
destroys it, because the wipe classifies by header.

**While the backup is written the window stays up** (`DEC-11`): the recovery-code
screen, with the code's place left empty (the code is in the job, and is not
copied for this), the button reading "Encrypting…", and `✕`, `← Back` and
Escape refused, as for every window whose job is running (decision 33). It used
to close the moment the job started, so nothing said a backup was being written.

A failed backup reopens the password screen with the error — unless a window
other than the backup's own is open by then, in which case the error goes to the
status line and that window is left as it is (`BUG-17`): reopening used to
replace it and wipe what was typed there. With the window now held for the
job's length, that is a safeguard rather than the ordinary path.

Backups **accumulate without bound** (`B-07`), each an independent offline
target under its own password *and* recovery code, so the weakest password ever
chosen sets the strength of the weakest copy; the one-line notice after a backup
says older backups still open under their own secrets. There is **no way to
securely delete a backup from inside the application** (`B-10`).

### 7.5 Restore

**Restore vault** (or `Ctrl+Shift+R`), also reachable from the lock screen. Two
screens (UI pass 3, D9): Restoring vault (steps 1–3), then Set new vault
password (step 4). A picked file that is refused before step 1 — the live vault
itself, a file too large, unreadable, too old or not a vault — is said on the
status line, and on the lock screen, which has none, on its error line
(`BUG-18`, `main_window::mirror_on_the_lock_screen`). With unsaved edits in the
editor it is refused before the file picker, as a backup is
(`status_unsaved_before_restore`, `DEC-1`): a completed restore locks the
session without saving, and its safety copy holds only what was on disk.

1. Read the backup's header; charge **its** record, not the live vault's.
2. Ask for the password it was written under, and for the recovery code **only
   when the file's own header says it needs one** — so a backup taken years ago
   still opens with whatever it was written with.
3. A wrong password and a wrong code give the same answer; the application does
   not say which it was.
4. Ask for a new password for this device, re-encrypt with a fresh salt and
   nonce, keeping the backup's vault UUID and display name so the vault's
   identity stays stable. **A restored vault carries no TPM binding** — the
   binding belonged to the machine the backup came from.
   If writing the restored vault fails, the dialog reopens with the reason and
   the decrypted backup is handed back with it, so the same step can be
   submitted again without opening the backup a second time (`BUG-02`).
5. Whatever it replaced is kept as a timestamped `vault-safety-…` file, a
   complete interrupted save beside the vault included (`BUG-28`) — a live
   vault that cannot be looked at or copied stops the restore (`BUG-23`) — and the
   last step shows where it is and offers to delete it securely —
   **`Escape` there means Keep.** Keep it until you have opened the restored
   vault: it is a complete vault under the **old** password.

### 7.6 Import / export

* **Export** — one note to `.agasec` for a named contact (§5.5); there is no
  other export. The `.agasec` file is written to the path
  the picker returns through `vault::storage::write_bytes_to` — the same
  arbitrary-path atomic write the full vault backup uses (§7.3, §7.4) — so an
  export that fails leaves whatever was at that path **byte for byte** as it
  was, and the status line says so (`P-07`).
* **Import** (Exchange → Get, `Ctrl+I`) — `.agasec` only, from any sender,
  including one not in the contact list, by design: Poly1305 proves the sender authenticated the message,
  and the sender may be the attacker. What bounds that path is the 1 MiB cap
  applied on metadata once the 8-byte magic is read, the explicit plaintext cap in
  `decrypt_note`, and `notes::model::validate_note` re-checking the decoded note
  against the model limits. Control characters, line separators and direction
  overrides in a received title become spaces (`BUG-24`), so a sender cannot lay
  out the Incoming window. A vault-format file picked there — the vault, a
  backup, a safety copy — is refused with a status line that names Restore,
  before any password is asked for and without charging anything (`IMP-01`).
  A double-clicked `.agasec` file (§3) is read by the same reader once the vault
  is open, and one that can no longer be read is reported (`BUG-39`). Both ways
  give a refusal in the language in use (`BUG-59`: "this exchange file is too
  large" was English in all of them when the file was picked under Get).

### 7.7 Password change

Settings → Master Password, one screen (UI pass 3, D6): current password, new
password with checklist and meter, confirmation; a new password equal to the
current one is refused, as before. Re-derives under a fresh salt and rewrites the
container, **carrying the TPM binding across** rather than silently dropping it.
The session adopts the key the new container was encoded under
(`storage::Rewrite`), so the change costs two key derivations — the current
password's and the new one's — and the TPM toggles likewise (`OPT-01`).
A password change does not reach any backup already written: each backup keeps
the password it was made under.

### 7.8 TPM enable / disable

* **Enable** — generate a 32-byte supplement from `OsRng`, seal it with NCrypt
  under the key name `AgamemLock-<uuid>`, mix it in by HKDF, rewrite the
  container bound. The dialogs state in the danger colour what binding does and
  does not survive, before anything is enabled.
* **Disable** — `jobs::disable_tpm` writes the unbound vault, adopts the new
  session key, and only then deletes the key, so a failed write leaves a bound
  vault whose key still exists.

**Failure path:** an interrupted *enable* leaves a scrubbed live vault and a
bound temp file beside it, recovered from in-session through
`write_vault_bytes` (§7.3); the binding the user is told about is **read back
off the vault file** (§5.4, `T-08`), and a failed Enable reopens on its password
step, where that sentence and the error are drawn (`BUG-16`; the explanation step
draws no error line). The full path cannot be exercised without a real TPM
(§15).

**The enable dialog tells the user to take a backup first** (`T-09`), in one
line. Requiring a backup before Enable is rejected: the application can only
show that a write returned `Ok` at a path the user chose, which may be a stick
since pulled, and a guard satisfied without doing the thing reads as proof.
Pinned by `ui::dialogs::tests::the_enable_tpm_dialog_keeps_every_warning` and
`the_enable_tpm_backup_warning_is_in_the_danger_colour`.

When sealing fails after NCrypt has created the persisted key, the key is
deleted before the error is returned, as it is when encoding fails (`BUG-05`).

### 7.9 Panic wipe

§6.7 for the mechanism, §8 for what survives. A vault that an operation still
running when WIPE was confirmed would have written — a password change, a
restore, a TPM toggle, a backup saved into the folder — is refused, undone or
swept rather than left behind. **The wipe does not wait for the operation.**

---

## 8. Recoverability — what survives what

A confirmed panic wipe destroys every file in the vault directory that is
AgamemLock vault content, whatever it is called, and nothing else — plus this
account's machine-local Restore attempt entries, the one thing AgamemLock writes
that is not a file. The application still starts afterwards, on a fresh vault.

| File | Destroyed by a confirmed panic wipe? |
|---|---|
| `vault.agamemlock` | **Yes** |
| `vault.agamemlock.tmp` | **Yes** — between the fsync and the rename this is a complete, decryptable vault |
| `vault-safety-<ts>.agamemlock` | **Yes** — a complete vault: what a restore replaced, under the password it had, or what interrupted-save recovery set aside (§7.1), under whichever password that file was written with |
| `vault-unreadable-<ts>.bak` | **Yes** — a copy of a file that would not open, which may still hold vault contents behind a damaged header |
| Any other file directly in the vault directory that is a vault — a backup saved there, a copy made by hand, whatever its name or extension, current format or legacy | **Yes** |
| …**including one padded past the 128 MiB vault limit.** A vault with megabytes of anything appended is still a vault | **Yes** — the file is classified by its header, and its size decides nothing about *whether* it is destroyed, only how much of it is overwritten |
| Any other file there that is not a vault, and anything inside a subdirectory | **No** — left as it was |
| A link, junction or other reparse point in the vault directory — **including one named like the vault or a safety copy** | **No** — neither the link nor what it points at. It is not followed, so it cannot reach a file somewhere else, and it is counted among the survivors the wipe logs |
| A **hard link** in the vault directory to a file kept outside it | **The name, yes. The contents, no.** A hard link is not a reparse point: it *is* that file under a second name, so overwriting it would destroy a file outside the directory. The entry is removed; the contents survive through the other link. Two hard links to each other *inside* the directory are both destroyed, because nothing outside is then at stake |
| The failed-attempt trailer | **Yes** — it is inside `vault.agamemlock`, destroyed by the same passes |
| The machine-local Restore attempt entries — every value under the `RestoreAttempts` subkey, and the key itself | **Yes**, best-effort. Not because they hold a secret but because a value there is *named by a vault's UUID*, so what would survive is a list, in the clear, of the vaults this account restored from, naming backups that still exist on other media. Each value is deleted on its own, and no failure stops the exit |
| The TPM key of **every vault file the wipe is entitled to destroy** in the vault directory | **Yes, when it can be shown to be AgamemLock's**, best-effort — it opens nothing without the ciphertext, but an AgamemLock-shaped key in the Windows key store says a vault existed here |
| …the key of a vault reached only through a reparse point or a hard link, or of a vault-format file that **could not be read** | **No** — and the wipe logs that its survey was incomplete rather than passing over it. The keys it did find are still deleted |
| A vault an operation that was **still running** when WIPE was confirmed would have written — a password change, a restore, a TPM toggle, a backup saved here | **Yes** — the write is refused, undone or swept rather than left behind. The wipe does not wait for the operation |
| **A backup you saved elsewhere** — another folder, a USB stick, cloud storage, a mail attachment | **No. Nothing here reaches outside the vault directory.** |

For everything else:

| Event | Vault survives? |
|---|---|
| Power loss mid-save | **Yes** — the complete copy is kept whatever happens. Startup puts it in place when the vault file is missing or unreadable; when the vault file is intact, the first unlock decides between the two by the password and the payload's own timestamp, and keeps the other aside |
| Forgotten master password | **No.** By design. Restore a backup — which takes that backup's own password **and** its recovery code — or the data is gone |
| Lost a backup's recovery code, or its password | **No** for that backup, whichever of the two is missing. Nothing opens it: not AgamemLock, not `agamemlock-decrypt`. Take a fresh backup while the vault still opens |
| Windows reinstall / new user account / cleared TPM, vault **not** bound | Yes |
| …vault **is** TPM-bound | **No** for that file. Restore an (always unbound) backup |
| Moving the vault to another machine | **Yes, when it is not TPM-bound** — nothing in an unbound container is tied to a machine: `vault.agamemlock` placed in the new machine's vault directory (§4) opens there under the same password. **No for a TPM-bound file** — the chip's key does not travel, so **disable TPM Protection before you move it** (§5.4), or restore an (always unbound) backup on the new machine |
| GUI will not start | Yes — the owner's emergency tool `agamemlock-decrypt` (§11) reads the same file. It is not distributed, so for a user this is a support case, not a self-service step |
| Uninstalling the Store app | **The vault is deleted with it.** Windows removes the package family's folder, `LocalState` and the vault in it included, and asks nothing. Take a backup first; the release guide asks for the listing to say so |
| Deleting the plain `agamemlock.exe` (unpackaged, the owner's test build) | Yes — nothing removes `%APPDATA%\AgamemLock`; there is no unpackaged installer and so no uninstaller (`REL-01`) |
| Uninstalling, with a TPM-bound vault | The **TPM key survives the uninstall** with nothing left to sweep it — `T-10`. **So disable TPM Protection before uninstalling**, which is the manual step that answers it: `security::tpm::cleanup_orphan_tpm_keys` runs only from the live application, and MSIX has no uninstall hook at all. What is left behind opens nothing without the ciphertext, but a key named `AgamemLock-<uuid>` in the Windows key store says a vault existed here |

### Warnings before data loss

What the user is told **before** each of the four losses that nothing can undo,
on which screen, by which catalogue key. Every key exists in all six languages
(the catalogue is a struct, so a missing one does not compile), and each was
checked against the English for meaning on 2026-12-06, and the ones the
decisions of 2026-12-07 changed or added again on that date (the translation
review, `packaging/translation-review/<code>.md`).
`release::the_data_loss_warnings_are_on_the_screens_that_promise_them` pins
that each screen still draws its key, and the uninstall and only-copy sentences
in `backup_uninstall_warning`; `release::the_no_recovery_claims_are_still_made`
pins what the five no-recovery keys must still claim — that *nobody* can open
the vault, the backup or recover the password without what the user alone holds
("not even the author" was dropped from all five on 2026-12-17).

| Loss | Screen (function) | Keys |
|---|---|---|
| Nobody can open the vault without the master password (the five keys stopped adding "not even the author" on 2026-12-17, the owner's decision; About and the Store listing still say "not you, not the author") | Lock screen, *Create new vault* (`lock_screen::show_create_mode`) | `create_warning` ("… Nobody can open the vault without it."), `create_understand` — the box that must be ticked: "I understand that nobody can recover this vault without the master password." |
| | *Change Password* (`dialogs::show_change_password_dialog`) | `change_pw_warning` — the same two facts as `create_warning` |
| | *Restore*, last step (`dialogs::show_restore_new_password_dialog`) | `restore_new_pw_warning`, `restore_understand` — the box that must be ticked (`L4`) |
| | Help → *About* (`info_screen`) | `about_1_text` ("nobody … not you, not the author") |
| A backup needs both its password and its recovery code | *Back up vault*, password step (`dialogs::show_backup_password_dialog`) | `backup_intro` |
| | *Back up vault*, recovery-code step (`dialogs::show_backup_recovery_code_dialog`) | `recovery_code_intro` ("… nobody can open it"), `recovery_code_keep_apart`, `recovery_code_ack` |
| TPM binding ties the vault to this machine and account | *Enable TPM Protection*, before the password is asked (`dialogs::enable_tpm_step`) | `tpm_binds`, `tpm_must_disable`, `tpm_cleared`, `tpm_backup_first`, `tpm_account`, `tpm_backups_unaffected` |
| | *Disable TPM Protection*, while bound (`dialogs::show_disable_tpm_dialog`) | `tpm_unrecoverable_warning` |
| Uninstalling deletes the vault | *Back up vault*, recovery-code step (`dialogs::show_backup_recovery_code_dialog`) | `backup_uninstall_warning`: "Uninstalling AgamemLock deletes the vault, so the vault should not be the only copy of data you cannot replace: keep a backup somewhere else." (`WARN-01`). `tpm_unrecoverable_warning` names uninstalling as a reason to disable TPM first; the Store listing and the privacy text say it before installation |

The create screen's box is the one acknowledgement there, and it follows the
Delete-leftover-files pattern: [Create vault] is disabled until it is ticked,
it starts unticked on every entry to create mode (`enter_create_mode`), on the
way out (`leave_create_mode`) and after a vault is created
(`finish_create_vault`), and it is held in `App::create_vault_confirmed` only —
nothing writes it to disk, and no other screen shows it.
`lock_screen::tests::the_create_acknowledgement_gates_creation_and_is_never_kept`
pins all three. Its sentence replaced "I understand. I have saved my password."
on 2026-12-07: a second box does not fit the 414 px create screen, and the owner
chose to reword the one box rather than change the layout. The warning above it
still says "Write it down in a safe place."

**Restore's last step carries the same box** (`L4`, 2026-12-14), because a
restore also sets a new master password: `restore_understand` ("I understand
that nobody can recover this password.") under
`restore_new_pw_warning`. [Restore] is disabled until it is ticked; it is held
in `App::restore_new_pw_confirmed` only, unticked whenever the step opens, is
left or completes, and written nowhere
(`ui::dialogs::tests::l4_restore_is_gated_on_the_acknowledgement_box`).

---

## 9. Trust boundaries and the threat model

Attacker profiles used throughout:

| | Profile |
|---|---|
| **[U]** | Same-user malware — no elevation, same Windows session |
| **[A]** | Admin / SYSTEM — elevated, no physical presence |
| **[P]** | Physical access — cold boot, disk clone, USB boot |
| **[O]** | Offline attacker — holds the vault or backup file, unlimited compute. A vault yields to Argon2id cost alone; a backup needs **both secrets**, so the recovery code is what stands in front of it |
| **[N]** | Network attacker — holds an exfiltrated file, no machine access |

### What is defended, and against whom

| Defence | Against |
|---|---|
| Argon2id at the file's declared cost | **[O] [N]** — the only thing that prices an offline guess at a vault |
| The 128-bit backup recovery code | **[O] [N]** — a backup copy is not enough; the second secret was never on a machine |
| XChaCha20-Poly1305 + header HMAC | **[O] [N] [P]** — ciphertext at rest; tampering is detected, not misread |
| TPM binding | **[O] [N]** holding the vault file *from another machine* — a location restriction only |
| The attempt throttle (both counters) | **[U]** guessing *through the application*, on a machine the owner still controls |
| The machine-local Restore record | **[U]** duplicating one backup on the same Windows account |
| Auto-lock, clipboard clear, capture exclusion (on by default, can be turned off, §6.6) | **[U]** opportunistic capture while the machine is in use |
| `VirtualLock` on the session key | **[P]** reading the pagefile for the key |
| Panic wipe | **[P] [A]** arriving after the owner has had a moment to act |

### What it does not protect against

**Nothing here is a claim that the application "is secure"** — these are the
boundaries that were checked, and §15 says what could not be checked at all.

**Malware with OS-level access.** If the operating system is compromised,
AgamemLock cannot protect data held in RAM while the vault is unlocked: an
attacker with kernel-level or process-injection access reads the decrypted
contents directly, and a software keylogger captures the master password as it is
typed. The mitigation is a secure operating system and full-disk encryption.

**Physical access to an unlocked computer.** If the screen is unlocked and
AgamemLock is open, anyone present can read the notes. The auto-lock countdown
bounds the exposure and `Ctrl+L` is immediate.

**A RAM dump while the vault is open.** Decrypted note content exists in RAM
while unlocked, so a dump or hibernation image taken then contains plaintext. The
master password is not *held*: the session keeps the derived key, the password
buffer is wiped as soon as the vault opens, and no password box keeps an undo
history (`SEC-01`). Heap that once held it and has since been freed — a `String`
reallocation, the state egui drops — is not overwritten, so a dump can still
carry a fragment (§6.4). Use full-disk encryption.

**The pagefile, partially.** The 32-byte session key is pinned with `VirtualLock`
and does not reach the pagefile while the lock holds — a lock Windows refuses is
logged and the key stays pageable (§6.4). Decrypted note content is not locked, so if the OS
swaps those pages out before zeroize runs, plaintext may persist in the swap file.

Argon2id's block array, the derived subkeys and the unsealed TPM supplement are
not locked either, but each is wiped when its operation ends (§6.4). Full-disk
encryption is the mitigation for all three.

**SSD wear levelling.** Flash controllers may retain copies of overwritten data
in cells the OS cannot address. The three-pass overwrite is honest about spinning
disks; full-disk encryption is the mitigation for everything else.

**A panicking release build.** The release profile is `panic = "abort"`, so
destructors do not run on a panic. The crash guard (§6.4, "Crash reports")
wipes the application's secrets and the registered key buffers before the
abort and asks Windows Error Reporting to leave the heap and those buffers out
of a report; what it cannot reach — stack temporaries, dumps an administrator
or a debugger takes, faults in native code — is listed there. That residue is
consistent with the threat model above, which already concedes RAM to an
attacker with OS-level access.

**An entropy failure does not panic it** (`M-18`, closed 2026-12-14). Every
random value the application draws — salts, nonces, the recovery code, note,
contact and vault ids, the identity and exchange keys, the TPM supplement and
its key name, the clipboard fingerprint and the wipe's random pass — comes
through `crypto::random` (`fill_random`, `random_uuid_v4`), which returns the
operating system's failure as an error. The dalek keys are built from bytes
drawn there (`SigningKey::from_bytes`, `StaticSecret::from`), and the vault's
UUID and the TPM key's name use `random_uuid_v4` rather than `Uuid::new_v4`,
which panics. Each caller shows the failure and changes nothing: a note,
contact or vault is not created, an exchange file is not written, TPM binding
is not enabled, a wipe's random pass stops with an error after the zero and
one passes. `release::m_18_no_production_code_draws_randomness_that_can_panic`
fails if a panicking call comes back.

**The attempt counter, against a file-level attacker.** For a vault that is *not*
TPM-bound, the trailer's HMAC key is the vault UUID alone, which is in the clear
in the same file, so anyone holding the vault can forge any count — unavoidably,
since before an unlock the only reachable secret is a TPM supplement an unbound
vault does not have. The throttle prices guessing *through the application*; an
attacker with file-level access copies the vault and attacks the copy offline.
**Argon2id at the cost the file declares, not the counter, is the defence against
offline brute force of a vault — and for a backup, the recovery code before
it.** The emergency decryptor is outside the throttle entirely: anyone who can
run it can copy the bytes and write their own loop.

**What Windows records about the application's use.** A file picked or saved
in a native dialog is not added to Windows' recent items (`N1`); the dialog still
remembers the last folder it was used in, under the user's registry, as Windows'
common dialogs do. The window title is "AgamemLock" and carries no vault name
(`N2`). The interface is exposed to UI Automation for screen readers (`N4`), so
another program running as the same user can read the open note's text — the
same attacker who can read the process's memory. Screen-capture protection is
on by default for a new vault (`N3`), which keeps the window out of what Windows
Recall, where the user has turned Recall on, stores: with that flag "the window
content won't show up in Recall or any other screenshot application"
([Manage Recall](https://learn.microsoft.com/en-us/windows/client-management/manage-recall),
read 2026-12-22). It has not been seen here (§15). With protection turned off
in Settings — or on a vault created before `N3` that never had it on — Recall
can store images of the window.

**An input method reads the words it types, and remembers them.** Japanese,
Chinese and Korean text reaches a note through the input method chosen in Windows,
a program of its own that keeps the words it has converted, offers them again in
every program, and may look them up online, by its own settings. AgamemLock keeps it
away from passwords and the recovery code (`SEC-04`, §6.4), and cannot do the same
for a note typed with it. Windows has a call that declares typing private
(`SetInputScope` with `IS_PRIVATE`). With Microsoft's Japanese input method, on
Windows Server 2022, Windows Server 2025 and Windows 11, it succeeded, Windows 11
showed its sign for it, and a made-up word typed under it was offered again
afterwards all the same (2026-12-22). The application does not make that call: it
would promise what it does not do.

**Native file-picker dialogs are not screen-capture protected.** Exclusion is
applied to the windows this process owns; the OS-owned pickers are created
afterwards. They show file paths and filenames, never vault contents — every
other dialog in this application is an egui window inside the single viewport.
One that is open when the vault locks stays on screen until somebody closes it,
and has nothing to save by then (`SEC-03`, §6.3).

**The vault's display name is in the clear** in the header (`M-11`), as is the
`AGAMLOCK` magic and the fixed filename. There is no hidden vault.

**Coercion.** There is no duress password, no decoy vault and no destroy
password; README.md's previously-used inventory says why each was removed. What protects a vault under
coercion is what protects it otherwise: the password policy, Argon2id at a cost
that prices guessing, the optional hardware binding, and a throttle that reaches
eight hours by the sixteenth wrong attempt — and for a backup, the recovery code as
well.

---

## 10. Password policy

`security::password`. ASCII, and then **either** route:

* at least `MIN_PASSWORD_LEN` = 12 characters with one uppercase letter, one
  lowercase letter, one digit and one special character among them, **or**
* at least `MIN_LONG_PASSWORD_LEN` = 20 characters with none of those four
  required.

On **both** routes, no character may appear more than `MAX_RUN` = 2 times in
a row (`longest_run`): `aaa`, `111` and `!!!` are refused, `aa` is allowed.
This rule came back in pre-release pass A (Roman's decision); it is the one
thing the long route does not waive, because twenty of one key is not twenty
characters of anything.

The long route exists because `correct horse battery staple` is stronger than
`P@ssw0rd!`, and a rule that refused the first while accepting the second was
pushing people towards the weaker password. It only ever *adds*: everything the
four-class rule accepted is still accepted, apart from passwords the repeat
rule refuses.

Where a password is *chosen*, every caller goes through the one validator,
and `every_caller_of_the_policy_is_on_the_list` pins the list: the lock
screen's Create (`show_create_mode`, `attempt_create`), Change Master Password
(`apply_password_change`), the backup password (`apply_backup_password`), the
password chosen while restoring (`render_restore_dialogs`), the checklist and
meter in `ui::dialogs` (`password_requirements_met`, `password_strength`), and
`backup::restore::validate_exchange_password`, which no production path calls
but which is kept as the documented entry point for exchange passwords.
Where a password *opens* something that already exists — unlock, opening a
backup — it is never applied, so a vault or backup made before the rule came
back still opens.

ASCII is required on both routes, because a password typed under a different
keyboard layout would not match when you need it most. **Every password is put
through one input rule** (`security::password::normalize_input`, `DEC-4`/`DEC-5`,
decided 2026-12-21) as it is typed or pasted — in every password box of the GUI
and at `agamemlock-decrypt`'s prompt alike: **printable ASCII only** (space to
`~`; a non-ASCII character and a control character such as a pasted TAB, which
the Tab key could never retype, are dropped) and **at most 150 characters**
(`MAX_PASSWORD_INPUT`; the rest is dropped, silently). A character that could
never match is therefore never left sitting invisibly in a masked field, and a
password pasted whole past the cap opens in the decryptor exactly what it opened
in the application — the decryptor used to read it uncut and answer "wrong
password". The rule used to keep every ASCII character, controls included; a
vault whose password was pasted with one no longer opens from the GUI.

The same six-line checklist is under every new-password field — the sixth is
"No character 3 times in a row" — showing the four class lines as *not
required* — a dash in grey, not a tick — once the password passes twenty
characters, with the submit button disabled until every line is satisfied;
**checklist and button are computed from one function**, so they cannot
disagree. **Both strength meters are held to the same rule**: a password the
validator refuses is always rated at the meter's lowest level, however long it
is — the four-segment meter (`password_strength`, on the create screen and the
other new-password screens) shows "Very weak" with no segment lit
(`the_meter_never_rates_a_refused_password_above_its_lowest_level`), and the
Change Master Password dialog's eight-segment meter (`master_password_score`)
shows "Too short" or "Very weak" with none lit
(`the_eight_segment_meter_never_rates_a_refused_password_above_its_lowest`,
`DEC-7`, 2026-12-21; it used to grade length first, so a refused 12-character
password could read "Strong" over a disabled button).

**Unlocking never calls the validator**, so a vault created under an older,
looser rule still opens: the policy applies only where a password is *chosen*.

Composition rules plus an ASCII-only restriction run against current NIST
guidance, on the one secret that defends an offline attack — recorded as `M-12`,
whose test pin lives in `security::password`.

---

## 11. The emergency decryptor — `agamemlock-decrypt`

The release build produces a second binary whose only purpose is to read a vault
when the GUI will not start — a Windows update breaks the GPU stack the UI sits
on, a future OS refuses the MSIX package — because a vault that is still good
ciphertext with no surviving program able to open it is itself a security
failure, and a permanent one.

```
agamemlock-decrypt --vault <PATH> [--format plain|json]
```

**The file is checked before any secret is asked for** (`ARCH-04`). It is read
under the storage layer's size cap and its header parsed first, so a path that
names something other than a vault, or a vault an older build wrote, gets exit
code 5 and its sentence without anyone typing a password for it. Nothing about a
password decides that, so answering early says nothing a wrong guess could not.

**Both secrets are typed at a prompt, and neither is an option.** For a full
vault backup the session looks like this — the second prompt appears only when
the file's own header says a recovery code is needed:

```
> agamemlock-decrypt --vault D:\agamemlock-backup-2026-10-13.agamemlock
Vault: D:\agamemlock-backup-2026-10-13.agamemlock
SECURITY: decrypted notes will be written to standard output.
Master password:

This backup needs its recovery code as well as the password.
It is the 27-character code shown when the backup was
taken. Grouping, spacing and case do not matter.
Recovery code:
```

Both are read with echo disabled (`rpassword`), so neither reaches the screen,
the shell history or the process argument list. The password is then put through
the application's own input rule (§10, `security::password::normalize_input`), so
it is taken exactly as the GUI's password boxes take it. There is deliberately no
`--password` or `--recovery-code` option: an option would put a secret in the
argument list of a process anybody on the machine can list.

**It is not part of the Store package** (`REL-01`). It is not in the MSIX
packages, and no user-facing, Store or privacy text names or promises it; CI
builds it on every commit (`ci.yml` uploads it as an artefact) and the release
workflow keeps the x64 and ARM64 builds in the draft build record (§14). Its
source is public with the rest of the program, so anyone can build it; it exists
so that a vault can be read when the application cannot run.
`release::the_emergency_decryptor_is_an_owner_artefact_only` holds all of that.
`--vault` is required and has no default, because the tool is run on a copy of
the vault, outside any package.

**What it does not change.** It calls the same read and decode functions the
application calls — it re-declares the shared modules by `#[path]`, so it is the
same source text, with no second decryption implementation and no path that
bypasses the header HMAC, the AEAD tag or the TPM unseal. It derives the key from
the algorithm and cost the file it was handed declares, under the same accepted
ranges the application applies, and has no compiled-in cost of its own — a vault
written at any cost the application would accept opens here, and one declaring a
cost outside those ranges is refused as unreadable rather than as a wrong
password. It opens the vault **read-only**. It runs the same startup
known-answer tests as the GUI. It grants no capability an attacker did not
already have.

**It reports everything the vault holds about its notes, tags included.** The
plain format lists the vault's seven tag names under a `Tags:` heading, each
beside its colour key (`red` … `violet`), and gives every note a `Tag:` line —
`Battle (blue)`, or `none`. The JSON format carries `vault.sections`, always seven
`{ "section": "<key>", "name": "<name>" }` objects in the fixed order, and on every
note `"section"` and `"section_name"`, both `null` for a note in no tag. The full
shape is in `write_json`'s documentation in `src/bin/decrypt.rs`, which
`the_json_export_carries_sections_in_the_documented_shape` holds to what is
emitted.

**What it does add, stated plainly: its output is plaintext.** That is the point
of a recovery tool, and it is why no equivalent feature exists in the GUI, where
it would be a standing invitation to leave plaintext on disk. Anything you
redirect it into is an unencrypted copy of your vault with none of the vault
file's protections. Notes go to stdout and diagnostics to stderr, so redirecting
stdout captures a clean export.

### The exit-code map — a stable interface

A script branching on `$LASTEXITCODE` is the realistic way this tool gets used
years from now, so **a code never changes meaning.** The map is `exit_code_for`
in `src/bin/decrypt.rs`, one exhaustive `match`, with every number pinned by
value in `the_exit_code_map_is_a_stable_contract`.

| Code | Meaning |
|---|---|
| 0 | Success — the vault was decrypted and written to stdout |
| 1 | This binary must not be used, or its output did not land: the cryptographic self-test failed or had not the memory to run (the message says which, `BUG-29`), or stdout could not be written |
| 2 | Usage error (bad or missing arguments, or a recovery code that fails its check character) |
| 3 | The vault file could not be read |
| 4 | Authentication failed — the secrets did not open this vault. For a backup, which of the password and the recovery code was wrong is deliberately not reported |
| 5 | Not a vault this build can read — an older format, a damaged or truncated file, a vault whose *contents* are damaged under a password that verified its header, or not an AgamemLock file at all |
| 6 | TPM error — see the message for which one |
| 7 | Could not read a password from the terminal |
| 8 | An unexpected internal error from the storage layer |

A recovery code that fails its check character is **2**, not 4: it is decided
from the characters typed, before any key is derived, so it is a usage error
rather than a failed authentication — and it costs nothing.

Codes 4 and 5 are deliberately distinct. A file this build cannot read at all is
not an authentication failure — no password was involved in deciding it — and
telling an operator to try another password would waste their time. A vault whose
header verified and whose body did not is 5 for the same reason, never 4: the
header HMAC verifying proves the password, so the file is what is damaged.

---

## 12. UI reference

One process, one 599 × 414 fixed viewport, not resizable, no maximise and so no
fullscreen. Every dialog is a window *inside* that viewport: the in-scope windows
in one rectangle in the note area (below), the small confirmations centred.

### Screens

| Screen | Contents |
|---|---|
| **Lock screen** | Password field, **Open vault**, and two recovery buttons that work before anything is unlocked: **Restore from Backup** and **Create New Vault**. Both are always on screen, because after a reinstall that leaves the vault file in place, someone who has lost the master password otherwise has no way forward. While a delay runs, the button shows the countdown |
| **Main window** | Top bar, note list with its toolbar, note editor, status bar with the auto-lock countdown and the padlock |
| **Note editor** | Title (20), content (9999), context menu with copy, and the note's tag in the titlebar — see below |

### Top bar

**Settings** opens its window and **Exchange** drops its menu (the table below),
and neither acts while the bar is being painted: each collects a `TopbarAction` that
`render_topbar` runs **after** the whole bar is drawn, which is what keeps a
deferred lock from landing half-way through building it.

The strip is 27 px tall (`TOPBAR_H` plus two 3 px margins); `TRIGGER_H` is
`TOPBAR_H`, so each label is centred on the strip, and the hit rectangles are
measured with the resting font the labels are painted in.

| Trigger | Opens |
|---|---|
| **Exchange** | Its dropdown: Send, Get, My Identity, Contacts, Add Contact |
| **Settings** (or `Ctrl+P`) | The Settings window, below |

There is no Info trigger and no route to an Info window: what it carried is in
Settings (UI pass 3, D2/D3; `there_is_no_info_trigger`).

### The in-scope windows: one rectangle, one font, no scrolling but Licences

**Which windows** (the final set). Settings; its three help pages — Shortcuts,
Features Wiki, About; Identity & Contacts (three tabs); every dialog reachable
from Settings — Tag Names, Change Master Password, Enable and Disable TPM
Protection, Back up vault, Backup recovery code, Restoring vault, Set new vault
password, Panic Wipe and its Final Confirmation, Delete leftover files; and the
post-restore Safety copy. They are drawn by one function,
`ui::window::show` (`show_tabbed` for Identity & Contacts), whichever way they
were opened, and all under one `egui::Area` id (`window::area_id`), so a switch
from one to another is the same layer drawing different content. The small
confirmations (Unsaved Changes, New note, Delete, Save Failed, Name your vault,
the promote-save window), the lock screen's own dialogs, Send Note and
Incoming Secure Note are still centred `egui::Window`s in their own look.
They are not windows in the sense below, so the note list and the panel's
buttons stay live behind them; the Delete prompt therefore closes the moment
another note is selected or [Edit] opens the selected one (`BUG-11`,
`main_window::select_note_now`, `App::begin_edit_session`), because its
[Delete] removes whichever note is selected when it is pressed.

**One rectangle: the whole area right of the note list** (D1).
`ui::window::full_area_rect` computes it from the panels' layout constants,
never from what was drawn: its left edge on the note list's 1 px divider, its
top at the bottom of the top bar, its right edge on the application window's
edge and its bottom on the status bar's 1 px rule. Its own 1 px border is
painted **on** the divider and the rule, so there is one line on each side, not
two. In the 599 × 414 window that is **448 × 361 at (151, 27)**. The note
titlebar, the editor and its counter are **not drawn at all** while a window is
open — nothing of the note can show or take input — and the edit in progress
stays in memory, live again when the window closes. It is the same for every
window, tab, page and step, with or without a selected note, and never moves:
the status bar under it is one height. Over the lock screen — the restore flow
and its Safety copy — it is the same size, centred (`Placement::Centred`).
`the_rect_is_flush_on_all_four_sides`,
`the_border_is_painted_on_the_divider_and_the_status_rule` and
`the_titlebar_and_editor_are_not_drawn_behind_a_window` hold it.

**The look.** Fully opaque and flat: a header in `theme::WINDOW_HEADER_BG`
(#E4E4E4) carrying the title bar, the navigation row of a sub-window and the
tab strip of a tabbed one; a 1 px #CCCCCC rule; a body in
`theme::WINDOW_BODY_BG` (#F5F5F5) in which text fields are white
(`theme::WINDOW_FIELD_BG`); a 1 px #CCCCCC border, no shadow. Not draggable,
never resized, never faded in. The colours are used only through `ui::window`
(`the_window_colours_are_the_palette_and_it_is_opaque`).

**One font.** Everything in a body is 12 px (`window::BODY_FONT`) — labels,
fields, hints, checklists, strength labels, errors and warnings, table rows,
buttons, the step and page indicators; window titles, tab labels and section
headings are 13 px (`HEADING_FONT`). The one exception is the backup recovery
code itself, 18 px monospace (`dialogs::RECOVERY_CODE_FONT`, D7), and the
Features Wiki's descriptions, secondary text at the 10.5 px floor
(`info_screen::WIKI_TEXT_FONT`, pre-release pass A 1.4). A body `Ui`
carries both sizes as its text styles, and the shared password helpers ask
`window::font`, which answers 12 inside a window and their old sizes on the lock
screen. `only_twelve_and_thirteen_pixel_text_is_drawn_inside_a_window` checks
every step, tab and page.

**Chrome.** The title at the left of the title bar, the `✕` in its right-hand
corner (a grey wash under the pointer). Under it, in sub-windows, one row:
`← Back` at its left and, in a multi-step dialog, "Step X of N" at its right;
in Identity & Contacts, the tab strip. Top-level windows (Settings, Identity &
Contacts) have no Back. At the bottom, a footer row for the dialog's buttons;
the page control "‹ X/N ›" sits in its centre, the one place it is ever drawn.

**Back, `✕`, Escape, Enter.** In a single-step sub-window — and on step 1 —
`← Back` is drawn only when the flow was opened from Settings
(`App::opened_from_settings`) and abandons it with full cleanup, back to
Settings; a help page's Back always goes to Settings. On step 2 or later it is
always drawn and goes to the previous step, zeroizing the fields of the step it
leaves; earlier steps keep theirs. `✕` and Escape cancel the whole flow from any
step — except on the recovery-code screen while its box is unticked (§7.4).
Enter presses the forward button when it is enabled and, on the last step, the
dialog's own action (the Final Confirmation is deliberately not bound to
Enter). A step's first field has the focus on the frame that shows the step.

**No scrolling anywhere in them but the Licences view**
(`no_window_in_scope_contains_a_scroll_area` scans the sources). Across the
whole interface exactly four surfaces scroll, by the owner's decision
(`SCR-01` (б), 2026-12-07: scrolling was added to Licences; everything else
stays as it was): the Licences view, the note list, the note editor and Send
Note's contact list. `every_scrolling_surface_in_the_interface_is_on_the_list`
scans the whole interface and fails on a fifth. What does not fit is split, never scrolled, shrunk below
12 px or clipped; what fits is not split. Every window, step and page is
measured at the full-area rectangle (the ignored
`window::tests::window_measurements` prints the table):

* **Every password screen is one screen** (D5): Change Master Password (D6 —
  current, new with checklist, meter and advice, confirmation; a new password
  equal to the current one is still refused), Back up vault screen 1, Restoring
  vault, Set new vault password. The six-rule checklist is four rows inside a
  window — length, then two pairs, then "No character 3 times in a row" alone —
  at a 14 px pitch (`dialogs::REQ_LINE_H`). The fields of one form share one
  width and one left and right edge, the visibility toggle included, behind
  captions of one width (`dialogs::PW_CAPTION_W`;
  `the_fields_of_each_password_form_are_one_width`). Each has a
  `*_is_one_screen` test.
* **Two-screen flows.** Back up vault: password, then the recovery code (D7,
  §7.4). Restore: Restoring vault (the backup's password, plus its recovery
  code when the header needs one; a wrong password and a wrong code give one
  answer, and the throttle is unchanged), then Set new vault password (D9).
  **Enable TPM Protection is exactly 2 steps**: every explanation and warning,
  then the master password, its error and the action. Disable TPM Protection,
  Tag Names, the two wipe confirmations and Safety copy are one step. **Steps only collect**: there is no derivation and no attempt charge
  before the final submit, which is the one verification and the one charge,
  in the order they always were.
* **Pages**, for read-only content and lists: the Features Wiki 2 pages of whole
  sections (`info_screen::WIKI_PAGES`) — its line and heading pitches taken
  down to whole device pixels (`info_screen::whole_pixels_down`, 2026-12-19),
  because epaint rounds each row of text to the nearest device pixel and at
  150 % the first page came out 6 pt taller than its window, cutting its last
  line off; every help page and every in-scope window is now checked at every
  fractional display scale in every language
  (`every_help_page_fits_at_every_display_scale`,
  `every_window_fits_at_every_fractional_display_scale`) — each section heading over a 1 px rule
  the width of the body, the contact list `CONTACTS_PER_PAGE`
  (11) a page, the Delete-leftover-files list `LEFTOVERS_PER_PAGE` (12) a page —
  each "as many as fit, and one more would not". Shortcuts (one column) and
  About (five headed sections, a footer — platform, version, licence, author —
  then the legal line `about_legal` (`L1`: free software under GPL-3.0-only,
  no warranty, not independently audited, use is the user's responsibility —
  the GPL's "appropriate legal notice", with the licence one click away in
  Licences), and under it one row: the website, `www.agamemlock.com`, as plain
  text — not a link, not selectable, the same in every language, nowhere else
  in the interface or the listings, `the_website_is_plain_text_on_about_alone` —
  then `·` and the public repository's address (`info_screen::SOURCE_URL`,
  which is `Cargo.toml`'s `repository`; 2026-12-19). The address is never a
  link either — no pointing hand, nothing opened — but it can be selected and
  copied with `Ctrl+C`, through the one copy channel (§6.5)
  (`the_repository_is_on_about_and_can_be_copied_but_not_opened`). It shares
  the website's row because About has no row to spare in German and Italian.
  These are one page each; About states only what `about_makes_no_claim_the_product_cannot_back`
  allows, and names no decryptor in any language. About's nav row carries a
  **Licences** link (`window::Spec::nav_action`, so it costs About no body
  height), underlined while the pointer is over it (`window::nav_action_link`,
  2026-12-19; `← Back` is not), that opens the third-party notices in the same
  window, with `← Back` to About and `✕`. The licence texts stay in English; the chrome is
  translated. Paged content opens on page 1; an arrow is disabled at its end;
  content that fits one page shows no control.
* **Licences is the one scrolling window** (owner's decision, 2026-12-07; it
  replaced ~280 pages of 22 rows). One continuous vertical `ScrollArea` fills
  the body (`info_screen::licences_body`): every line of
  `THIRD-PARTY-NOTICES.txt` wrapped to `notices::COLS` (68) characters
  (`notices::lines`, several thousand rows), in the monospace face at 10.5 px on a
  12 px pitch, so no row is wider than the body beside the scrollbar
  (`every_licence_line_fits_the_window_width`) and nothing scrolls sideways. The
  mouse wheel, a touchpad, the scrollbar's handle and the keyboard move it — ↑ /
  ↓ a row, Page Up / Page Down a screen less a row, Home / End the ends
  (`the_keyboard_scrolls_the_licence_view`,
  `the_wheel_scrolls_the_licence_view`, `the_touchpad_scrolls_the_licence_view`,
  `the_scrollbar_scrolls_the_licence_view`). It opens
  at the top every time it is opened: the caller sets `App::dialog_page` to 0
  when it opens the view, and the view resets its offset on that frame
  (`the_licence_view_opens_at_the_top_every_time`). Only the rows in view are
  laid out (`ScrollArea::show_rows`), so a frame costs the same anywhere in the
  file (`the_licence_view_paints_only_the_rows_in_view`; measurement in §17).
  Same window, same rectangle, same content and order in all six languages,
  Japanese included (`the_licence_pages_chrome_is_translated_and_the_text_is_not`).
* **Tag Names** is one tag a row in one column — the `#` in the tag's colour,
  then the name field across the row — under a one-row instruction.
* **Settings is one screen** (D3): no scroll, no pages, nothing removed. From
  the top: the Security rows — Auto-lock (selector and inline Save in the row),
  Master Password, TPM, Tag Names, Language (a picker that applies at once,
  "Languages" below), Screen Capture (`REL-04`: Block Screen Capture or Allow
  Screen Capture with a tick box, built like the TPM row; on for a new vault
  since `N3`, so a new vault shows Allow Screen Capture, ticked, §6.6), Backup vault,
  Restore vault, Delete leftover files;
  below a rule, the **help row** — Shortcuts, Features Wiki, About, each a
  page in this window with `← Back` and `✕`; below a rule, **Vault Info**, in
  two columns: Notes used n/limit, Contacts n/limit, Vault ID, **Created** (the
  creation timestamp stored inside the vault, `VaultPayload::created_at`, in
  the note titlebar's local format `dd/mm/yy HH:MM` — never a file-system
  time), TPM Protection on/off and a **Vault folder** button that copies the folder
  path through the copy channel and confirms on the status bar without showing
  the path. Its tooltip — "Copies the vault folder path. Paste it into File
  Explorer's address bar or a terminal." — appears at once, at 10.5 px, without
  animation. At the right-hand end of the Vault folder row, in the
  bottom-right corner, **the flame** alone (§6.7). Every row is a fixed height,
  so the content fits the body's 324 px in every state — exactly 324 px since
  `REL-04`, with no type shrunk (`settings_is_one_screen_in_its_tallest_state`:
  TPM absent, off, on; Auto-lock staged; folder unresolved; capture off, on),
  and the rows are one gap apart (`the_settings_rows_are_evenly_spaced`).
* **No key combination is written outside the Shortcuts page** — the wiki, About
  and every other window say what a control does
  (`no_key_combination_appears_outside_the_shortcuts_tab`).
* **Safety copy** wraps the path over three rows and shortens a longer one in the
  middle for display; [Copy path] copies it whole through egui's copy channel.

### The rest of the application while a window is open

* **The note list** stays scrollable and clickable. Another note with nothing
  unsaved switches and the window stays; over unsaved edits the window is closed
  exactly as `✕` closes it and the Unsaved Changes question is asked — the
  window does not come back.
* **The note titlebar and the editor are not drawn** (D1): the window covers
  their area and nothing there can be clicked, hovered, focused or typed into.
  An edit in progress stays in memory untouched, is live again when the window
  closes, and opening a window asks nothing.
* **Everything blocked says so (I1).** The left panel's header (New, Search,
  Sort, Edit/Save, Delete), the search bar (box, Content, tag filter) and every
  shortcut but `Ctrl+L` are blocked; a click or keystroke on
  any of them goes through `App::refuse_behind_window`: "Close this window
  first." on the status bar and the window's `✕` lit with the `[Edit]` hint's
  own mark — the hover wash and a 2 px gold ring — for `App::EDIT_HINT`, with
  one frame asked for when it goes out. A repeat restarts it; it never stacks
  and moves nothing
  (`everything_blocked_behind_a_window_says_close_it_first_and_lights_the_cross`).
  A search or filter already active stays active and keeps filtering.
* **The top bar**: an Exchange item (Send, Get, My Identity, Contacts, Add
  Contact) or another trigger closes the open window with its cleanup and opens
  its own; the open window's own trigger closes it.
* **Lock and auto-lock** — `Ctrl+L`, the padlock, the countdown — close any
  window with its cleanup (`App::lock` wipes every buffer); nothing reopens after
  unlock. An operation that is running ends first, behind the screen that says so
  (§6.3).
* **Quit**: the application's own `✕` quits as it always does, behind the same
  confirmation when there are unsaved edits, and after an operation that is running
  ("Closing the window", below).
* **Copies** inside a window go only through egui's copy channel — except the
  recovery code's Copy (§5.3) — and the status line they write moves nothing.
* **The recovery-code screen, while its box is unticked** (D7), refuses more:
  the top bar and the note list too, with "Save the recovery code and tick the
  box first." (`the_unticked_recovery_code_holds_everything_but_lock`). Lock,
  auto-lock and quit still work and write nothing
  (`auto_lock_and_quit_leave_the_unticked_recovery_code_and_write_nothing`).
* **While the window's own job runs** (Changing…, Encrypting…, Opening…), nothing
  that would close or replace it acts — `✕`, Escape, Back, a note switch over
  unsaved edits, a trigger — the status bar says "Wait until … finishes." and
  the `✕` is lit as above.
* **An incoming secure note** waits for the window to close, then appears
  (`App::offer_incoming_note`).

**No window is ever dropped without its cleanup.** `App::open_dialog` runs
`App::clean_up_window` whenever the window on screen belongs to another
`WindowFlow` than the one replacing it (a flow's own windows hand over to each
other with nothing wiped), `App::close_dialog` runs it on every close, and
`App::lock` wipes everything. Those three are the only writers of
`active_dialog` in production code
(`every_assignment_to_active_dialog_goes_through_the_lifecycle`), and
`every_way_a_window_goes_runs_its_cleanup` drives each route, the Exchange
items included.

The dialogs egui still draws keep egui's `✕`, with the hover wash added by
`ui::close_button_hover` (it finds egui's two line segments after
`Window::show` and paints under them).

**There is no [Cancel] button** where Cancel would be a pure dismissal. Dialogs
whose second button is a real choice keep both: Unsaved Changes (**`Escape`
means Stay** — no switch, the edit untouched, `DEC-2`; it used to mean Discard),
Safety copy (**`Escape` means Keep**), Save Failed, Name your vault and the
promote-interrupted-save dialog.

Every new-password field carries the same six-rule checklist and a submit button
computed from the same function (§10).

**Identity & Contacts.** Add Contact's name field keeps only a–z, A–Z and 0–9
(`identity_dialog::sanitize_contact_name`); its placeholder names them, and since
that is gone once the field holds text, an edit that loses characters says so
under the field ("Only English letters and digits: a–z, A–Z, 0–9.",
`id_contact_name_rejected`) until an edit is accepted whole, the form is
cleared or the window closes (2026-12-19). Add Contact's "Their public key" is a multi-line box
of My Identity's key box's width and rows (`KEY_BOX_W`, `KEY_BOX_ROWS`); Enter
inserts nothing, and a pasted line break still becomes a space before the
unchanged sanitising and truncation. In a contact's row the fingerprint is always
whole and clear of the buttons, in every language: the name gives way to it, ends
in `…` and is whole on hover (`BUG-58`; behind a long name the last groups lay
under [Verify], where nobody could compare them). **[Verify] asks first**: a small popup
anchored to the button, built like Delete's (`identity_dialog::confirm_popup`) —
"Verify <name>?", the fingerprint in monospace exactly as the list shows it,
"Same as in <name>'s My Identity? Check by call or in person.", and "Yes,
matches" / "No". Only "Yes, matches" marks the contact verified and saves,
through the ordinary save-failure reporting; "No", a click outside and Escape
change nothing (Escape is consumed, so the window stays). It is the only
production assignment of `verified = true`
(`the_popup_is_the_only_path_that_verifies`). Send's "verify first" gate is
unchanged.

### Frame stability: no flicker, no intermediate frame

**The rule.** For an unchanged state, consecutive frames are identical; a state
change shows its final layout on the first frame that reflects it; nothing
outside the region that changed moves; and no frame presents a blank or partial
window. `ui::frame`'s tests hold each of those, driving the application exactly
as `eframe` does, through `App::show_current_screen`.

**The root cause, and the architecture that removes it.** egui is
immediate-mode: a widget reports its click *while it is drawn*, so whatever a
click changes is reflected only by what the pass draws after it — everything
drawn before still shows the old state. Before this rule every such pass was
presented and the next frame corrected it, which is what a blink is. Each
reported symptom traced to it, or to something that made it worse:

| Symptom | Proven cause | Fix |
|---|---|---|
| Window content blinks on a tab switch (the old Info window, Identity & Contacts) | the tab bars `return`ed from the body on the pass of the click (a frame with an empty body); the tab bar was painted with the old tab marked; windows faded in and a first-shown window's first pass was its invisible sizing pass | the picked tab's body is drawn in the pass of the click (`window::show_tabbed`); the pass is re-run; `theme::ANIMATION_TIME` is 0 and a window's sizing pass is never presented |
| Content blinks on a note switch | the editor's scroll area carried the previous note's offset into the new note's first frame; the list row highlight was painted before the click registered | a newly selected note starts at offset 0 on its first pass (`note_editor::show`); the pass is re-run |
| The whole window blinks | a deferred lock returned before any panel was drawn (a blank frame); an immediate lock drew an emptied main window; the status bar jumped between 21 and 47 px (and could grow past its exact size), moving the whole list and editor; the countdown repainted the whole window every second | the stopped pass is discarded and redrawn as the Locking/Lock screen; one fixed status-bar height whose message allocates nothing; timers repaint at label granularity |
| A popup (Delete, and since pre-release pass A Verify) appears one frame after the click that opens it, and stays painted on the frame of the click that closes it | egui lays a popup it has not shown before out in an invisible sizing pass and only asks for another frame; a click that answers it is registered while it is drawn | `identity_dialog::confirm_popup` re-runs the pass (`request_discard`) on the pass that first lays the popup out and on the pass that closes it, so it is whole on the frame it opens and gone on the frame it closes (`verify_asks_first_and_the_popup_is_whole_on_the_frame_it_opens`) |
| A micro-freeze, an extra presented frame, on opening a window or switching from one to another (UI pass 3) | each window title had an `egui::Area` of its own: the first opening of each was an invisible sizing pass, and every switch was one layer appearing and another disappearing, which egui answers with another frame — so each presented a frame more than its own | every in-scope window is drawn under one `Area` id (`window::area_id`), kept alive empty while none is open (`window::keep_alive`), so a switch is the same layer drawing new content (`a_switch_is_followed_by_no_extra_frame`) |

**`ui::frame::settle_pass`** ends every pass: when the layout-relevant state
(`LayoutState` — screen, dialog, step, page, tab, selected note, edit mode,
search, status line and indicator as hashes, the two hints) differs from the
state the previous pass ended in, or a window, popup or menu appeared that the
previous pass did not have, the pass is discarded with
`Context::request_discard` and egui runs it again at once, inside the same
frame, before anything is tessellated. That is egui's own multi-pass mechanism
(the one `Grid` uses for its sizing pass), not a skipped or delayed frame: the
frame that registers a click is the frame that shows its result, complete.
`MAX_PASSES` is 3, so a second pass that settles one more consequence (a field
taking focus, the queued incoming note opening as a window closes) is re-run
too. The lock path keeps both properties it needs: the pass that stops drawing
still draws no vault content after the vault is gone, and it is never
presented — the Locking or Lock screen is.

**Nothing animates** (`theme::ANIMATION_TIME` = 0): no fade-in of a window or
popup, no growing scroll bar. The mouse wheel's own smooth scroll is a motion
the user is making, not a transition between states, and is unchanged.

**A caret comes to rest** (`BUG-48`). egui asks for a frame at every half second in
which a caret has to appear or go, and gets three or four, because it is woken one
predicted frame early and draws until the time has come. A note left in edit mode
therefore kept the whole window being drawn, eight frames a second, for as long as it
was open; on a machine without a graphics card, where Windows draws in software, that
was between two and three processor cores. Windows' own caret stops blinking five
seconds after the last input (`SPI_GETCARETTIMEOUT`, to save power), and this one now
does the same: `App::rest_the_caret` turns egui's blinking off
`theme::CARET_BLINKS_FOR` seconds after the last key, click, paste, composed text or
return to the window, and the next of these turns it on again. A caret at rest is
drawn, not hidden (`a_caret_nobody_types_at_comes_to_rest`).

**Repaints.** An idle main window asks for no frame of its own; the auto-lock
countdown asks for one when its label next changes (each minute, each second
in the last); the clipboard auto-clear for one at its deadline (1 s retries
only after a failed clear); a status message for one at its expiry; the `✕`
hint for one when it goes out; a caret for those of its blinking, for five seconds
after the last input. The one condition that asks for frames in a row is
a capture exclusion that is missing, until the warning is on screen, about two
seconds (`BUG-36`, §6.6). **A switch is presented once**: opening, switching
or closing a window asks for no frame after its own, and a note switch asks for
no more frames than the same click on the row already selected. Those follow
every input event in egui (`InputState::wants_repaint_after`: any event asks
for an immediate repaint, which egui runs twice) and are not the application's;
the switch's own re-run pass uses up one of them
(`a_switch_is_followed_by_no_extra_frame`).

**Switch cost, measured** (UI pass 3; release, Linux, the ignored
`ui::frame::tests::switch_frame_timings`, both notes at 9,999 characters, median
of 15). CPU is every pass of `run_ui` plus tessellation — the UI thread's whole
share of one frame:

| Scenario | Before (passes, CPU, frame asked for at once) | After |
|---|---|---|
| Steady, nothing changes | 1, 41 µs, 0/15 | 1, 42 µs, 0/15 |
| Note switch (click) | 2, 1842 µs, 15/15 | 2, 1749 µs, 15/15 |
| Click on the selected row (control) | 1, 42 µs, 15/15 | 1, 43 µs, 15/15 |
| Open Settings | 2, 207 µs, **15/15** | 2, 402 µs, **0/15** |
| Switch window | 2, 182 µs, **30/30** | 2, 302 µs, **0/30** |
| Close window | 2, 81 µs, 0/15 | 2, 1683 µs, 0/15 |
| Note switch behind a window | 1–2, 1858 µs, 15/15 | 1–2, 120 µs, 15/15 |

Every scenario is under the 16.7 ms budget of one 60 Hz frame. The 15/15 on a
note switch is egui's input repaint, as the control row shows. Closing a window
now lays the note out afresh, because the editor is not drawn behind a window
(D1); a note switch behind a window no longer lays out a note at all. Opening
Settings costs more because Settings now carries the help row and Vault Info.

**Timers and hooks** (the `FLK-01` audit, UI pass 3). Nothing in the code fires
on a 3–4 s period. The only repaint requests are: the auto-lock countdown (once
a minute, once a second in the last minute), a status message's expiry (one
frame), the clipboard clear (one frame at 30 s; 1 s retries only after a failed
clear), the `✕` and `[Edit]` hints (one frame at 600 ms), a caret for five seconds
after the last input (`BUG-48`), input that waits for its turn (the next frame,
`BUG-47`), the question about unsaved edits (one frame, `BUG-55`), the countdown labels
of the two wait dialogs (at label granularity), a running job's 1 s backstop
poll and its worker's one `request_repaint` on completion, an answered file
window's one frame, the startup self-test's one frame, a missing capture
exclusion's frames until the warning is up (`BUG-36`), a replaced graphics
device's (`BUG-26`, below), and on the lock screen only a 1 s vault-file poll. The
hooks are: the session window procedure (`security::session_lock`), which chains
every message, and on a session lock or the end of the session records it and has
one frame run at once (§6.3);
`SetWindowDisplayAffinity` and the DWM transitions attribute, each set once
(retried once a frame only until the exclusion takes). One runs on a timer, once a
second: the first, and only while the window's menu is open or the window is being
moved (`SEC-05`, §6.3). The
`request_discard` calls (a window's sizing pass, a step's focus, a password
reveal, a deferred lock, `settle_pass`) re-run a pass inside the same frame and
present nothing extra.

**The renderer is pinned to Direct3D 12** (`FLK-02`). Left to its defaults,
`eframe::WgpuConfiguration::default()` requests `Backends::PRIMARY | GL` with
`PowerPreference::HighPerformance`; wgpu-core lists every backend's adapters in
the order Vulkan, Metal, Dx12, Gl, stable-sorts them discrete GPU first and
takes the head; and the `vulkan` backend is compiled in. So wherever the GPU
driver provides Vulkan — the current NVIDIA, AMD and Intel drivers do — the
window would be drawn by the GPU vendor's Vulkan driver, on the discrete GPU
where there is one, and handed to DWM through that driver's own presentation
layer; on a laptop whose panel hangs off the integrated GPU, every frame would
also cross adapters. That accounts for the symptoms the application-side fixes
above could not: a whole-window blink when DWM changes
the window's composition (focus, another window in front, a page change that
redraws everything) and a stall on the first click after a pause. The defaults
also take `WGPU_BACKEND`, `WGPU_POWER_PREF` and the DX12 options from the
environment. **The fix** (`main.rs`, `wgpu_options`) pins every field and
reads nothing from the environment: `Backends::DX12` only;
`PowerPreference::None`, which keeps DXGI's `EnumAdapters1` order — first the
adapter driving the primary display, honouring Windows' per-application GPU
choice — so frames are drawn where they are shown; a flip-model swap chain
made from the window handle (`Dx12SwapchainKind::DxgiFromHwnd`) paced by its
frame-latency waitable object; `PresentMode::Fifo` with
`desired_maximum_frame_latency: Some(2)` (three buffers); FXC, built into
Windows. Direct3D 12 always has an adapter on Windows 10/11: with no capable
GPU driver, DXGI offers WARP. The pin changed no crate, feature or `vendor/` byte:
`dx12` was already compiled in through eframe's defaults.
`the_renderer_is_pinned_to_direct3d_12_on_the_display_adapter` holds the
configuration and `the_eframe_default_would_pick_vulkan_on_the_discrete_gpu`
fails if an upgrade makes the pin redundant. Capture exclusion is unaffected:
`WDA_EXCLUDEFROMCAPTURE` is a property of the window, which DWM honours for a
DXGI flip-model swap chain; the evidence workflow reads the affinity back.
**The alternatives, and why not:** Vulkan or GL is each GPU vendor's own
presentation path on top of DWM, different on every machine — the variable
being removed; DXGI is Windows' own, the one DWM, the capture exclusion and the
window transitions are built around. `LOW_LATENCY` (two buffers) leaves the CPU
and GPU unable to overlap while DWM holds the other buffer. `Mailbox` and
`Immediate` present frames DWM never shows, or tear. The order of priorities
was capture exclusion, then stability, then latency.

**The device is made for a window, not for a scene** (`BUG-49`). `wgpu` makes a table
of a million bindings with every Direct3D 12 device and takes memory in blocks of
128 MB for the GPU and 64 MB for uploads. This window has two textures and three
buffers, and egui needs five places in the table. On an integrated graphics chip, and
without a graphics card, all of it is system memory: the process held 290 MB with a
note on the screen, next to the 256 MB an unlock has to find (§5), and holds 50 MB
now. `main.rs`, `small_device`, asks for a table of 1,024 and for
`MemoryHints::MemoryUsage`, whose blocks start at 8 and 4 MB. A place comes back when
its texture goes, which `ui::device_loss` tries with more textures than there are
places; `the_device_is_made_for_a_window_not_for_a_scene` holds the rest.

**Without a graphics card a frame cost a third of a second of processor time**
(`BUG-50`). Windows then draws in software (WARP): in a virtual machine, over some
remote desktops, on a computer whose graphics chip is too old for Direct3D 12 or whose
driver is missing. In `wgpu` a shader finds its sampler through a small table, once for
every pixel, and that table was in write-combined memory, which no processor caches.
The vendored `wgpu-hal` is patched (§13) to keep it in cached memory where the adapter
shares the processor's caches, which is what Direct3D does with upload memory on such
an adapter by itself. A frame went from about 300 ms of processor time to 20–40 ms,
and the most that could be drawn from ten frames a second to fifty or sixty.

**A lost graphics device is replaced in the same window** (`BUG-26`). A display
driver that is updated, reset after a hang or taken away ends every Direct3D
device made with it, and Windows Update replaces drivers by itself. `egui-wgpu`
answered with a panic in the next frame, which under `panic = "abort"` was the
end of the process and of everything typed and not saved. The vendored copy is
patched (`.cargo/config.toml`, "LOCAL PATCHES"; §13):

* a lost device, or any error `wgpu` reports, is written into
  `RenderState::failure`, and no call that would panic on it is made;
* the painter lets go of everything made with that device. Direct3D 12 has one
  device per adapter in a process and makes no other while a removed one is
  still referenced, which is why `App::logic` gives up eframe's handle to it too;
* the next frame makes an instance, a surface and a device anew, and uploads every
  texture from the copy the painter keeps: egui sends each one once, and later
  only what changed in it. A window without a client area, as a minimised one, has
  nothing to draw on; its surface is set up when it has a size again;
* while there is no device to be had it tries every 500 ms, 60 times. Then eframe
  closes the window, `App::on_exit` saves the edits, and `main` shows the reason
  (`window_failed`).

The interrupted frame is not shown, and the one after it is whole. Until a first
frame has been shown an error is final, as it was (`BUG-21`, §3).
`ui::device_loss::a_lost_graphics_device_is_replaced_in_the_same_window` opens a
window with this renderer, removes the device under it, and compares the pixels
before and after; and once more while the window has no client area.

**A window has its size at every scale** (`BUG-53`, `BUG-57`). A laptop put on its
dock, a monitor plugged in or taken away, a window dragged to another screen, or a
setting changes the scale Windows draws at, and the window is told with
`WM_DPICHANGED`. `winit` works the new size out from the one the window has at that
moment, and Windows 11 made that wrong in two ways. As the size of this window is
fixed, nobody could put it right by hand:

* A window that was minimised meanwhile hears of the scale on its way back, before it
  has a client area again. It came back as a title bar alone (`BUG-53`).
* A window that is dragged hears of it before it is moved. `winit` took the place
  Windows had chosen for one on the wrong screen and pushed the window back. Windows
  then gave it the old scale again and divided its size by the change, and so on. From
  100 to 150 % the window ended up at two thirds of its size, and it grew with every
  way back, to 3093 pixels across in the end (`BUG-57`).

Windows 10 restores or moves the window first, and there only the rounding added up, a
pixel or two at a time. The vendored `winit` is patched (§13): it remembers the size it
was asked for, in points, and works every other one out from that; it tells Windows
this size when it asks, which it does before the change (`WM_GETDPISCALEDSIZE`); and it
leaves the window where Windows then puts it, under the cursor and on the screen that
has the scale. `ui::device_loss` sends a real window the same messages.

**The evidence run.** By hand on Windows (there is no workflow for it since
2026-12-14): the trace is built in the `frame-evidence` profile (release
optimisation with debug assertions, which the trace requires; the renderer uses
the shipped instance flags in it, so its CPU figures describe the release
renderer) and driven through `src/ui/testdata/frame_scenario.txt`, which
`ui::frame_trace::tests::the_evidence_scenario_runs_to_its_end_headlessly`
holds to the application.

**What cannot be seen from here.** The compositor, the swap chain and
`WDA_EXCLUDEFROMCAPTURE` exist only on Windows, and a GPU vendor's driver only
on hardware with that GPU. Whether any of them also blinks
the window is what the **development frame trace** is for: the non-default cargo
feature `frame-trace` (`ui::frame_trace`) writes, to the one local file named by
`AGAMEMLOCK_FRAME_TRACE`, one line per egui pass — time, frame and pass,
presented or discarded and why, repaint causes, input event *kinds*, viewport
size/scale/focus/minimised/occluded changes, the rectangle in which the shapes
differ from the previous presented frame, viewport command *kinds*, every
non-success surface status and the action taken, every capture-exclusion and
session-hook call — and never a key, a character, a title, a note, a contact or
any vault data (`the_trace_never_names_a_key_or_writes_text`). It refuses to
compile without debug assertions, and no release or MSIX workflow
names it (`release::the_frame_trace_is_absent_from_every_release_artefact`). A
`Suboptimal` surface, which `egui-wgpu` reconfigures without reporting, is not
visible to it. `FLK-02` was delegated in pre-release pass A and is closed by
the renderer pin above.

### Tags in the main window

* **The note titlebar** shows the note's tag immediately left of the
  modification timestamp: `#` and the name, both in the tag's colour, at the
  title's size. In read mode a note with no tag shows nothing there — no slot,
  no placeholder. In edit mode a note with no tag shows `+ Tag`; one click opens
  the tag menu (the seven, each `#Name` in its colour, plus "No tag" when one is
  set), so adding, changing and removing a tag are each two clicks. The pick is
  staged and committed by Save (§7.3).
* **The timestamp is in this machine's own timezone**, `dd/mm/yy HH:MM`, like
  Created in Settings. If Windows does not give the rules of its timezone the
  corner stays empty and Created is a dash (`BUG-44`, `ui::dialogs::display_time`):
  `chrono` panics there, which ended the application at the first note opened. The
  call is documented as one that can fail. It was seen to under Wine; Windows
  Server 2022 and 2025 and Windows 11 answered even without their list of
  timezones.
* **The note list's left accent bar is the tag's colour**, on a tagged row
  whether or not it is selected. An untagged row's bar is unchanged — the navy
  bar on the selected row, nothing otherwise — and the selection is still the
  grey background.
* **The search bar's second row** carries the "Content" checkbox and, to its
  right, a tag filter: pick one tag and the list shows only its notes. A `×`
  beside it clears it, as does the menu's "All tags", and closing the search bar
  resets it on the same terms as the query and "Content" (`App::close_search`).
  The row is laid out from fixed widths checked at compile time against the
  144 px panel — 58 + 2 + 70 + 14 = 144 — and
  `the_filter_row_fits_the_panel_budget` measures the checkbox against its slot.
* **A content search keeps a lowercased copy of each body it reads**
  (`ui::note_list::ContentIndex`, `OPT-02`), so a frame no longer lowercases the
  whole vault. An entry is reused only while its note's body is byte-for-byte the
  body it was computed from — the key is the text itself, so no edit path can
  leave a stale answer — and the copies are `Zeroizing` and dropped when
  "Content" is unticked, the query emptied, the bar closed or the vault locked.
  Ticking "Content" says so on the status bar, once.
* **Colours** live in `ui::theme` (`section_color`), not in the data model, so the
  GUI-free decryptor carries none. Each is dark enough to be text on this light
  theme (`every_section_colour_is_readable` — 4.5:1 on the page, the panel and a
  hover wash), and **nothing identifies a tag by colour alone**: the titlebar, the
  menu and the filter always write the name.

There is no keyboard shortcut for tags.

### Keyboard shortcuts

The live list is in **Settings → Shortcuts**, rendered from the same table the
application dispatches, so it cannot drift. This table is the third copy and the
only one nothing else checked, which is why `docs::the_architecture_shortcut_table_matches_the_application` pins it.

| Keys | Action |
|---|---|
| `Ctrl+N` | New note |
| `Ctrl+E` | Edit note |
| `Ctrl+S` | Save note |
| `Ctrl+D` | Delete note |
| `Ctrl+F` | Search notes |
| `Ctrl+Shift+B` | Back up the whole vault to a file |
| `Ctrl+I` | Exchange → Get (import) |
| `Ctrl+Shift+R` | Restore from backup |
| `Ctrl+P` | The Settings window |
| `Ctrl+L` | Lock the vault (also the status bar’s padlock) |
| `Ctrl+Q` | Quit (asks once if there are unsaved edits) |
| `Escape` | Cancel dialog / close search |

Every binding is dispatched on the **physical key position**, so they work on any
keyboard layout: on a Cyrillic or Greek layout, `Ctrl+N` is still the key where N
sits on a Latin one. Both operations that replace the whole vault take Shift, so
neither is one unshifted keystroke away, and `Ctrl+Q` with unsaved edits asks
first ("Closing the window", below).

Behind an in-scope window or a small confirmation every binding is off **except
`Ctrl+L`**, which locks from anywhere in the main window — the small
confirmations included since `BUG-12`, the Incoming Secure Note (which shows
decrypted text) among them (`main_window::handle_shortcuts`). An `Escape` that
closes a window is spent on it (`BUG-20`, `ui::window::show`), so it does not
also close an active search, exactly as the window's `✕` does not.

**A click counts where the pointer is, moved or not** (`BUG-46`). When a file
window, a notification or the screen of `Win+L` covers the window, Windows says
that the pointer has left it. Once the window was back, `winit` reported the
pointer only after it had moved by a pixel; until then egui knew of none, and
every click — a tap on a touchpad moves nothing — was dropped without a sign.
The vendored `winit` is patched (§13).

**What was typed is in its field before anything acts on it** (`BUG-47`,
`ui::input_order`). A frame hands the interface everything that has happened
since the last one, and the shortcuts are dispatched before the editor is drawn.
So a letter and the `Ctrl+S` after it, come in one frame, saved the note without
the letter, closed the editor over it and said "Saved"; `Ctrl+L`, a click on
[Save], `Ctrl+Q` and another note picked in the list missed it in the same way.
It takes a frame that lasts longer than the typing does, as on a busy machine or
one without a graphics driver, and it was found on such a Windows, where the last
character of a note was missing. A frame now holds
typing, or something that acts on what was typed (a shortcut, a click, `Escape`,
`Tab`), and never one after the other: at the first change the input is cut, and
the rest waits for the next frame, which is asked for at once. The order is kept
and nothing is dropped; a lock wipes what waits. The same cut gives what is typed
right after `Ctrl+N` or `Tab` to the field that got the focus from it.

**A click acts where it was made, however long it took** (`BUG-54`,
`ui::input_order`). egui answers for a whole frame from where the pointer is at its
end, and takes a click for one only if the button was down for less than 0.8 seconds
of frame time. A machine that stands still for a second loses the click that way:
seen on Windows 11 ARM64, where picking a note did nothing. And a click on a note
with the way on to `Settings`, come in one frame, opened the settings; two clicks in
one frame were one; text drawn over with the mouse was not selected. A frame now
holds one click and ends before the pointer moves on, and a click counts for as long
as the button is held, as in every window of Windows. A finger that stays down keeps
egui's limit, because that is what opens the menu of the text on a touch screen.

**[Copy] in that menu copies what was selected** (`BUG-56`). The press that opens the
menu takes the selection away, so what [Copy] will put on the clipboard is noted when
the press goes down: the selection, or the whole note if there is none. That was done
for the right button alone, and after a long touch [Copy] copied nothing. The note is
wiped when the menu closes, or when no menu came of the press.

### Input methods

Japanese, Chinese and Korean are typed with one. The word being composed is in the
note from its first letter, highlighted, and a window of the input method offers
ways to write it.

**That window stands under the word** (`BUG-52`, `ui::input_method_at_the_word`).
egui tells the system the rectangle of the whole text box, and Windows' input
methods keep off the rectangle they are given. The box of a note fills the window,
so the suggestions stood in one place for the whole note: over the title and the
menu, or over its first lines, whatever line was being typed. The editor now gives
the rectangle of the word itself. Pinned by
`ui::note_editor::tests::an_input_method_is_told_where_the_word_being_typed_is`.

**An open word is not lost.** While one is open every key goes to the input method,
as in any Windows program, so `Ctrl+L` does nothing until Enter or `Escape` has
closed it. A click on [Save], `Win+L` and the auto-lock do not wait for that: the
note is saved with the word as it stands.

The boxes for a password and for the recovery code take no input method (`SEC-04`,
§6.4). The touch keyboard of Windows types in them all the same.

### Closing the window

The title-bar **`✕` asks the same question `Ctrl+Q` asks** (`R-02`), through
`main_window::may_quit_now`, and there is one question for both, so a `✕` after
a `Ctrl+Q` — or the reverse — is the second press. With nothing unsaved either
closes at once. A close the window manager has begun is taken back with
`ViewportCommand::CancelClose`, read in `App::logic` so that a `✕` on a taskbar
thumbnail of a hidden window is caught too. Any close request from outside
meets the same refusal over unsaved edits.

**The press that confirms holds until the window is gone** (`BUG-38`,
`App::quit_confirmed`). `Ctrl+Q` closes nothing itself: it asks egui to, and that
arrives a frame later as the request a `✕` makes, at this same guard. The question
had been answered by then, so the guard took it for a first press and refused it, and
`Ctrl+Q` never closed a window over unsaved edits, however often it was pressed.

**A press answers only a question that could be read** (`BUG-55`,
`App::quit_question`). Any second press within five seconds used to do. A double click
on `✕`, `Alt+F4` held down for half a second, a second click while the window was
still busy with the first, and [Close window] twice on the taskbar button of a
minimised window all threw the edits away, and nobody had seen the question. Now it
has to have been on the screen for a second since the last press, and the keys that
asked it have to have been let go: Windows presses a held key again and again, and a
user can slow that down to once in two seconds. A press before that asks again. After
five seconds the message is gone, and the next press asks anew; so does one after the
edits were saved and others were made, or after the window was minimised. A window
that is minimised or behind another one comes to the front with the question. And what
was typed right before the close is in the note only when a frame has drawn it, so the
close waits for the one after.

**And only while it is there** (`BUG-60`). `Ctrl+S` is what the question names first,
and a save can fail. The status bar then says why, in the question's place, and the
next `Ctrl+Q` still counted as the answer: it closed the window over the edits that had
just failed to be saved. Any other message ends the question now, and so does
minimising the window, which takes the text with it.

**An operation on the vault is waited for** (`BUG-61`,
`main_window::may_leave_the_operation`). The `✕` used to end the program in the middle
of a backup or of a change of the master password. The vault was whole (§7.3), but the
backup somebody had just asked for was nowhere, and nothing had said so. Now the vault
leaves the screen as for a lock (§6.3), and the window closes when the operation has
ended. If it failed, or the edits after it could not be saved, or a restore asks about
its safety copy, the window stays and comes to the front with that on the lock screen,
and the next `✕` closes it. Nobody has to wait: a press after the screen could be read
for a second closes at once, except over edits the lock has yet to save. Those are
given up only for an operation that has not ended in 30 seconds (`OPERATION_HANGS`).
An unlock, a new vault and a restore begun on the lock screen are not waited for: what
they had not finished can be asked for again.

**`✕` is not in the shortcut table above, and must not be added to it**: the
table is pinned against `main_window::shortcuts`, and `✕` is a viewport event,
not a binding the dispatcher contains.

### The status bar shows two kinds of thing, and they are cleared differently

The bar carries the auto-lock countdown and the padlock on the right, and on the
left **messages** and **indicators**:

| | Cleared by | Examples |
|---|---|---|
| **Message** (`status_message`, `status_message_secs`) | a **timer** — 2 s, or 5 s for a security notice, or never for `R-04`'s salt refusal | "Saved", "Note deleted", a failed save, the one-shot capture warning |
| **Indicator** (`app::Indicator`) | a **state change**, and nothing else | "⚠ not saved to disk", "⚠ screen capture not blocked" (only while protection is on and refused, §6.6) |

An indicator is a *condition that is still true*; a message is an *event that
has happened*, and a deadline is the wrong shape for the first (`R-03`, `M-04`).
Neither indicator owns a flag: `App::indicator_holds` is one exhaustive match
over state that exists for another reason — `App::unsaved_on_disk` (§7.3) and
`security::screenshot::ExclusionWatch` (§6.6) — so a third condition does not
compile until somebody adds it there.

**One line, the top bar's height** (D10). The bar is 27 px with its 1 px rule
(`main_window::STATUS_BAR_OUTER_H` = `TOPBAR_OUTER_H`) in every state and never
grows, so no message, indicator or countdown change moves anything outside it
(`ui::frame::tests::status_changes_move_nothing_outside_the_status_bar`). The
line is centred on the ink of its glyphs, within 0.5 px
(`the_status_bar_is_the_top_bar_height_and_its_text_is_centred`).
`render_status_row` lays the line out from explicit rectangles, in this order:

1. **the countdown**, right-aligned;
2. **the padlock**, left of it;
3. **the indicator**, if one holds, at the left edge in the danger colour —
   **never shortened or hidden**; two are joined with " · ";
4. **the message**, in what is left between them. Every message the
   application writes fits that space at 599 px beside the countdown and the
   padlock — 462.8 px — (`every_status_message_fits_one_line` enumerates every
   string and format given to the status line). With an indicator
   on the line the message takes what the indicator leaves, so a message can
   then be cut; that, and text the application did not write (an
   operating-system error) that does not fit, ends in "…" and is shown whole
   while the pointer is over it.

Messages that were too long for one line have status-only short forms (the
catalogue's `status_*` keys and `note_deleted_notice`); the full `ERR_*` texts are
unchanged where they are shown elsewhere (the lock screen, the dialogs).

### Timers

| Timer | Value |
|---|---|
| Auto-lock | 1 / 5 / 15 / 30 / 60 min, 4 / 8 h (`AUTOLOCK_OPTIONS`); default 15 min; countdown turns red in the final minute; one frame each time its label changes (`main_window::countdown_label_changes_in`) |
| Clipboard auto-clear | 30 s (`CLIPBOARD_CLEAR_AFTER`); one frame at the deadline; retried ~1/s only if a clear fails |
| `✕` hint (I1) | `App::EDIT_HINT` (600 ms), as the `[Edit]` hint; one frame when it goes out |
| Question about unsaved edits | a second `Ctrl+Q` or `✕` is the answer from 1 s (`QUIT_QUESTION_READ`) to 5 s (`QUIT_CONFIRM_WINDOW`) after it came onto the screen |
| Status message | 2 s (`DEFAULT_STATUS_SECS`) |
| Security notice | 5 s (`SECURITY_NOTICE_SECS`) — and every save failure, §7.3 |
| Capture-exclusion retry | while wanted (§6.6): once a frame until it takes; 120 consecutive failures (≈2 s, the frames for them asked for) before anything is said |
| Capture-exclusion release | 2 painted frames after it stops being wanted (`CAPTURE_RELEASE_FRAMES`) |
| A question or an opened backup on the lock screen | 15 min, the auto-lock's default (`App::limit_the_wait_on_the_lock_screen`) — §6.3 |
| `✕` over a running operation | a press closes at once from 1 s (`QUIT_QUESTION_READ`) after the screen that says so came up, from 30 s (`OPERATION_HANGS`) with edits still to be saved |
| Job in flight at the end of a Windows session, or of a window that is given up | waited for 3 s at the most (`SESSION_END_JOB_WAIT`) — §6.3 |
| Replacing a lost graphics device | at once, then every 500 ms, 60 attempts (`egui-wgpu`, `TRY_AGAIN_AFTER`, `ATTEMPTS`) |
| Persistent indicator | **no timer** — see above |

### The lock screen: one centred block, two gaps

Both modes of the lock screen are one block, centred vertically in the window
by **measurement**: `lock_screen::centred_block` remembers the block's height
per mode in egui's temporary memory, and a pass that finds it different from
the height it was laid out with is discarded and redrawn at once (the
`ui::frame` mechanism), so no frame with the block off-centre is presented.
Inside the block there is no item spacing; every gap is one of three constants:

| Constant | Px | Between |
|---|---|---|
| `ROW_GAP` | 5 | rows of one section — the fields, the button and the links under it |
| `ATTACH_GAP` | 3 | a field and the checklist that belongs to it |
| `SECTION_GAP` | 16 | sections — wordmark and form on the unlock screen; heading, fields, the warning and its checkbox, and the button on the create screen |

The create screen's error line lives **in** the section gap above **Create
vault** (`the_create_error_fits_its_section_gap`), not in a reserved hole of its
own, and the links row under the button is centred on the column. On the
unlock screen the rule above Restore from Backup / Create New Vault is a filled
1 px row in the middle of a section gap, and that row has the password field's
two outer edges. The column is the window's width rounded down to an even
number of pixels, so its centre — and every even-width control centred on it —
is on a whole pixel: half a pixel left of the 599 px window's centre. The
create screen's top-left corner holds the language picker and nothing else
(see "Languages" below). `lock_screen::rhythm` pins
all of it.

### Empty input is refused where it was typed

A primary action that cannot act on what was typed **says so in place**: the
window stays open, focus stays in the field, and the reason is shown in the
window's existing error slot in its existing colour, cleared by the next
keystroke. New note with an empty or blank title shows "Enter a title first."
(Create, Enter; Escape and `✕` close it with no error). Restoring vault with an
empty backup password shows "Enter the backup's password first." **before**
anything is charged or derived — an empty field is not an authentication
attempt. A button that is disabled until its form is ready is a visible state,
not a silent one, and stays as it is where the screen says what is missing.

**A message longer than its place ends in "…"**, and is shown whole while the
pointer is over it: in an error slot (`ui::message`, `window::error_slot`) as on
the status bar. Every message of the application fits its slot in every language,
and tests hold that; an operating-system error can be any length. A slot used to
cut one off with no sign that there was more (`BUG-37`), and what went missing
from a failed TPM change was the sentence saying whether the vault is bound now.

### The pixel grid

Every control with a 1 px border has its four edges on whole pixels, and every
1 px rule lights one row or column of pixels: a border or a line on a pixel edge
is anti-aliased into two half-tone rows. epaint already rounds rectangles, axis
lines and text to the pixel grid when it tessellates; the layout is held to
whole pixels anyway, because a value rounded at paint time can round either way
from one frame to the next as the layout above it changes. What keeps it there:

- **Widths that come from text are rounded up** — `ui::button`,
  `window::action_button`, `window::small_button` and the Identity tab strip:
  at most one pixel wider than the text and its padding.
- **Rows have explicit heights** — egui's `ui.horizontal` starts a row
  `interact_size.y` (18 px) tall and centres taller or shorter content on it,
  which left the strength meter's word, the navigation row and the password
  captions a pixel off (and clipped). The rows are allocated at their content's
  height instead (`dialogs::meter_row`, `field_row`, `password_field`).
- **Rules are filled rectangles**, not lines on an edge (the note list's
  separators and accent bar, the lock screen's rule).
- **A cursor under labels is snapped** (`ui::snap_cursor_to_pixel`) before a
  bordered control in a dialog whose labels are a fractional number of pixels
  tall.

`window::tests` checks every window and screen in its fullest state for text
clipped by its row, bordered shapes off the grid, rules on a pixel edge, and
side-by-side text off a shared baseline.

### Fonts

Note text is 14.5 px in both modes (`note_editor::NOTE_FONT`, D11). IBM Plex
Sans (Regular, Medium) and IBM Plex Mono (Regular), committed under
`assets/fonts/` and compiled in by `app::build_font_definitions`, plus one
Microsoft system font read out of `%WINDIR%\Fonts` at runtime by
`app::system_fallback_font`: the first candidate that is there **and is a font**
(`BUG-25`). egui panics on a font its parser refuses, so a file damaged by a disk
error or replaced by a "font changer" used to end the application before its
window was drawn, at every start. `app::is_a_font` asks that same parser first,
and a file it refuses is passed over like one that is missing.

**Japanese** is drawn by **AgamemLock Sans JP** (Regular and Medium,
`assets/fonts/AgamemLockSansJP-*.ttf`, about 74 KB each): a subset of IBM Plex
Sans JP 1.1.0 holding exactly the characters the Japanese catalogue and the
name 日本語 paint that IBM Plex Sans does not — 414 codepoints, every one at or
above U+3000 (kana, CJK punctuation, kanji, full-width forms). It is renamed
because the SIL Open Font License reserves the name "Plex" for the unmodified
fonts; the copyright, licence and licence-URL name records are kept. Each
family lists it **after every bundled face and before the system fallback**,
the Medium cut in the medium family, so it can draw only what no Plex face
carries: no Latin, Cyrillic, digit or symbol another language paints comes
from it, and English renders exactly as before. A Japanese string changed
means a new subset: the face must keep carrying every character the catalogue
paints (`the_japanese_face_carries_the_japanese_catalogue`), and must carry
nothing another catalogue or Plex draws
(`the_japanese_face_draws_nothing_another_language_uses`). Plex Sans itself
carries every Latin and Cyrillic character es, uk, de and it paint
(`plex_carries_every_latin_and_cyrillic_character`). The tests read each
font's `cmap` table directly: egui's `has_glyph` answers "no" for a face that
is its family's only member and also its replacement-character face.

**A note in Japanese takes more than the subset** (`BUG-45`). It has 119 of the
176 kana and 285 kanji, so everyday Japanese was broken up by empty boxes until
it could not be read — in an application the Store offers in Japanese. In the
Japanese interface every family therefore ends with a Japanese font of Windows'
own, read at runtime like the symbol font and passed over like it when it is not
a font (`app::fonts_of_an_interface`): Yu Gothic Medium or Regular, Meiryo or MS
Gothic, the first there is. Yu Gothic and MS Gothic are on every Windows 10 and
11 whatever its language. The subset stays in front of it, so the interface looks
the same on every machine and is complete on one with no Japanese font at all.
egui counts a font's line gap when it places a fallback face, and Yu Gothic's is
half an em; `app::japanese_face` takes that out again, so the two faces stand on
one line. The cost is about 14 MB of memory, in the Japanese interface only.

What a note may hold is not limited by any of this: text no face here can draw —
Chinese, Korean, Hebrew, Arabic, Thai, or Japanese in an interface other than the
Japanese — is stored, copied and exported whole, and shown as boxes.

**The fonts follow the interface language** (2026-12-17, the fix for specks
drawn over the text after leaving Japanese). That order holds **for the
Japanese interface**; every other interface installs the regular Japanese face
in the proportional family only, for the one thing it still writes in
Japanese — 日本語 in the language pickers
(`every_language_name_is_drawable_in_every_interface`) — so no medium or
monospace run can reach a Japanese glyph. `app::sync_fonts` runs before every
screen is drawn: when the language has crossed into or out of Japanese since
the fonts were installed, it installs the other set and discards the pass.
Different definitions make egui drop its fonts and glyph atlas at the start of
the next pass, which reaches the GPU as **one whole new texture**, so the frame
the change is drawn in already uses a clean one
(`moving_into_or_out_of_japanese_starts_a_new_font_texture`). What it answers:
on the owner's laptop, after Japanese → English on the lock screen, small black
and grey specks and dashes sat over the English text there and in the vault
window after signing in. egui's atlas was checked against a texture rebuilt
from exactly the uploads an integration applies, at 100, 125, 150 and 200 %
scale through EN → JA → EN → UK → JA → EN, and the two were identical texel for
texel — the same check is in that test — so the fault is in the texture on the
GPU, which nothing here can observe. Whether the specks are gone is a manual
check on Windows.

### Languages

**One catalogue per language, compiled in** (`i18n`). Every string the window
shows is a field of `i18n::Catalogue`; English is declared with the struct by
one macro (`i18n/en.rs`), so a key a language lacks is a compile error and
there is no fallback at run time — not in release, not anywhere. Nothing is
loaded from disk and nothing from the network. The languages are en, es, uk,
de, it and ja — English, Spanish, Ukrainian, German, Italian and Japanese, all
written left to right. Every language has a catalogue (`Lang::catalogue`
returns one for each), so the selector lists all six (`Lang::ALL`), each by its
own name. Part 2 of pre-release prompt 1 shipped English alone, with
`catalogue` an `Option`; Part 3 added the translations (now
`i18n/{es,uk,de,it,ja}.rs`) and made it total. A saved code that names none of
the six — one a removed language left in the preference file included — starts
the interface in English, silently (`i18n::pref`;
`i18n::tests::a_saved_french_preference_starts_the_interface_in_english`,
`REL-07`).

**The translations.** Each file opens with its register (es: tú; uk: ви;
de: Sie; it: tu; ja: です/ます in sentences, plain style in labels) and a **glossary**
of the terms every screen must say the same way (vault, backup, recovery code,
master password, TPM, contact, fingerprint, auto-lock, …). A security or
honest-claims sentence keeps its exact meaning — "only full-disk encryption
keeps old copies unreadable", "a this-PC restriction, not a second factor",
"neither opens it alone", "nobody can open it". A translation too long for its slot is given a **shorter
wording that keeps every fact**, never `…`, never a smaller font. Where no such
wording fits, the older, shorter string stays and is recorded as a conflict
in the review file's *Slot conflicts*. Its meaning is not shortened away and
the layout is not changed. On 2026-12-07 the owner decided those conflicts
(`I18N-04`): status-line English was shortened so every language
fits in full, and the note-list header buttons keep their abbreviations. Japanese joins two sentences with no space
(`two_sentences` is `{first}{second}`).

The translations are a translator's work, not a native speaker's review. On
2026-12-06 they were reviewed twice: first an independent review of each
language, then the mandatory fidelity review of every key and listing field
against the English. Both sets of corrections are applied and recorded with
before, after and reason in `packaging/translation-review/`, which
`release::the_translation_review_files_are_current` holds to the catalogues.
A native speaker's review follows the first submission (`I18N-02`).

**What is not translated:** what the user typed or stored (notes, vault and
contact names, tag names they chose), passwords, recovery codes, keys,
fingerprints, key names (`Ctrl`, `Esc`), file names, and the words a user types
to confirm (`WIPE`, `CONFIRM`) — the translated instruction names them exactly.
The **default tag names** (Richard, Of, York, …) stay too: they are the
vault's own default names, compared for uniqueness by `notes::model` against
names the user chose, and a translated default could collide with a stored
name in one language and not another. `agamemlock-decrypt` and every log line
are English.

**Composition.** A string with a variable part is one template with named
placeholders (`{n}`, `{name}`) filled by `i18n::fill`, so each language puts
the variable where its grammar does; a count goes through `i18n::Plural` and
the language's CLDR rule (one/other; Ukrainian
one/few/many; Japanese other). Translated fragments are never concatenated:
two whole sentences are joined by the `two_sentences` template, and "X failed:
reason" keeps the reason in a `{error}` slot.

**Messages from outside the interface.** `vault`, `crypto`, `notes` and
`platform` are compiled into the decryptor too and keep their English text;
`security` and `backup` keep theirs under the same rule. The interface shows
each through `i18n::core_message`, which knows every one by its English text
(`i18n::en::CORE`, the `core_*` entries) and puts the language in use in its
place — keeping a part it does not know (a Windows reason, a file name, a
count) as it is, and translating a known message inside a known message.
`every_message_the_modules_can_show_has_an_entry` holds every message those
modules write to an entry or to a short, named list of diagnostics that name a
Windows call or a primitive and stay as written so they can be searched for.

**Choosing a language.** A compact picker in the **top-left corner of the
create screen** (default English), and a **Language** row in Settings, under
Tag Names and above Screen Capture. A pick applies at once (`App::set_language`):
every string is read from the catalogue as it is painted, so the next frame is
in the new language — nothing restarts, relocks, resizes or moves. Messages
written in the previous language and waiting to be read (a create-screen
error, a status toast) are cleared; a refusal held on the status bar while a
job runs stays. The unlock screen has no picker; it, and the box a second
instance shows, use the saved language.

**The preference** (`i18n::pref`) is one file, `language`, in the vault's own
folder, resolved the same way (`platform::vault_dir`: the package's
`LocalState` for the Store build, `%APPDATA%\AgamemLock` unpackaged). It holds
the language's code and nothing else and is written atomically through
`storage::write_bytes_to`, never into a folder a panic wipe is destroying.
Missing, unreadable, unknown or too long — English, silently. It is a display preference, not security state: it has
to be read before the vault is open, and nothing about the vault depends on
it.

| Scenario | Outcome |
|---|---|
| The file is deleted | The next start is in English; the vault is untouched |
| The vault is moved to another PC, or opened from USB on another PC | That PC's own preference, or English: the preference stays with the folder it was saved in and travels only if the whole folder is copied |
| Windows is reinstalled | English, until a language is picked again |
| Packaged (MSIX) and unpackaged builds on one PC | Two folders, two vaults, two preferences — as the vault itself (§4) |
| A panic wipe | The file survives; it holds two letters and no vault content (`the_language_preference_survives_the_wipe`) |
| The write fails | The language stays for this run; the file keeps what it held |

**What proves it.** `i18n::tests` (every key filled, placeholders kept, plural
rules, the selector, every preference scenario above, the core messages);
`english_paints_as_it_did_before_localization` — the before/after gate: with
English, every audited screen paints exactly the shapes, rectangles, colours
and text recorded at the end of Part 1 (`src/ui/testdata/english_frames.txt`),
apart from the picker's corner on the create screen and, in Settings, the
Language row with the rows under it one pitch lower — two since `REL-04`, the
Screen Capture row under Language, with the flame and the shorter Vault folder
frame checked in place rather than matched;
`every_shipped_language_fits_every_slot` — every audited screen and every
window state painted in each shipped language, failing on text cut by its
slot or off the window, text running out of the clickable control it is
painted in (the smallest clickable widget on the run's own layer that holds the
run's centre — a label a painter centres on a fixed-size button is clipped by
the panel, not by the button, so the clip alone never saw it), text ended with
`…`, a one-line string wrapping, a
window that no longer fits its body, or a screen that paints another number of
runs of text than English; `the_fit_test_sees_a_string_that_does_not_fit` — the
same check over a test-only pseudo-language (accented, vowels doubled, about
40 % longer) does fail, and `tight_slots` (ignored; a report) lists where; and
`no_interface_text_is_written_outside_the_catalogue`, a scan of the interface
source for words written in the code; and the font tests under §12, "Fonts".
The English reference the fit test compares each language with is painted with
English's plural rule as well as its catalogue: with the catalogue alone a count
picked the form of the language under test — Ukrainian `few` for 2, which
English leaves empty — and the reference lost a run.

**Fixed-size buttons, in every state.** The note-list header's `[Edit]` /
`[Save]` button is 40 px wide and its label is painted in the heavier medium
cut under the pointer and while held, so the resting paint the fit test sees is
not the widest one.
`note_list::tests::header_labels_paint_inside_their_buttons_in_every_state`
paints it in every language at rest, hovered, held and with the typing hint
lit, in view and edit mode, and requires the painted label inside the button
less the hint ring's inner pixel each side (38 px);
`the_header_row_labels_fit_their_buttons` measures the same in both cuts, and
`a_hovered_trigger_label_stays_inside_its_hit_rectangle` does it for the top
bar's triggers in every language. Where a language's word does not fit, its
catalogue uses a short form with a period ("Редаг.", "Збер.", "Speich.",
"Modif.", "Guard."), recorded in its glossary; the Help
entry naming the two buttons shows them as painted
(`help_names_the_header_buttons_as_they_are_painted`). The header's `[Save]` is
its own key, `note_save`, so the dialogs' wider buttons keep `common_save` in
full.

**Per-language status width.** `every_status_message_fits_one_line` checks
every status message of every language against the room the status line
leaves in that language: the auto-lock countdown beside it is translated too,
so the room runs from 457 px (ja) to 477 px (de, it) against English's 462.8.

### The logo is decoration; this screen is not

A wordmark that will not decode is a **state**, not an exit (`M-19`): under
`panic = "abort"` a panic here would abort without destructors on the one screen
every user passes. `lock_screen::LogoState` has three states — not decoded,
decoded, unavailable — and the screen draws without a wordmark in the third,
the policy `main.rs::load_icon` applies to the window icon. The third state is
remembered, so a broken PNG is not re-decoded on every countdown repaint.
`the_lock_screen_renders_without_a_logo` and
`the_lock_screen_has_no_production_expect_or_unwrap` pin it.

---

## 13. Dependencies and supply chain

`README.md` carries the full inventory table (name, version, features, purpose,
call site). This section is the *architecture* of the supply chain.

**Everything is vendored.** Every transitive dependency's source is committed
under `vendor/`, and `.cargo/config.toml` replaces the crates-io source with it,
so a checkout of this repository is by itself enough to rebuild the shipped
binary and **no build can pull in third-party code that is not already visible
in a diff.**

**`--frozen` is `--locked --offline` together:** it fails the build if
`Cargo.lock` would have to change, and forbids network access outright. **Always
pass it.** `.cargo/config.toml` documents the deliberately explicit procedure for
adding or bumping a dependency.

**Four vendored crates are patched, and nothing else in `vendor/` differs from
crates.io** (every file was compared with the published packages on 2026-12-21).
`rfd` keeps picked files out of Windows' recent items (`N1`). `egui-wgpu` has two
patches: the swap chain is configured again only when its size has changed, so
that activating the window does not flash, and a lost graphics device is replaced
instead of ending the process (`BUG-26`, §12). `winit` has two as well: a pointer
that has come back to where it was is reported (`BUG-46`), and a window keeps the size
it was asked to have when the scale changes (`BUG-53`, `BUG-57`, all §12). `wgpu-hal`
has one expression, which keeps a table of samplers in cached memory (`BUG-50`, §12).
`.cargo/config.toml`, "LOCAL PATCHES", says what each one does, how it is marked
in the source, and how to carry it over to a new version. Re-vendoring undoes a
patch without a word, so a test fails when one is lost:
`release::n1_file_dialogs_never_add_to_windows_recent_items`,
`release::the_painter_keeps_its_two_local_patches`,
`release::a_pointer_that_comes_back_is_reported_again`,
`release::a_window_keeps_its_size_when_the_scale_changes` and
`release::a_software_renderer_finds_its_samplers_in_cached_memory`. The swap-chain
patch had been in the tree with neither a description nor a test (`CI-05`).

**A crate that is already here can be named here.** `skrifa`, the font parser
inside egui, is a direct dependency since `BUG-25` (§12, "Fonts"), and the window
test uses `winit` and the Direct3D 12 half of the `windows` crate that
`wgpu-hal` brings. All three were in `vendor/` and add no package. `skrifa` has to
be the version `epaint` uses, which
`release::the_font_check_uses_the_parser_egui_uses` holds.

**Enabling a feature is not adding a dependency, and the two leave different
traces.** A feature on a crate already in `vendor/` (`winapi`'s and `windows`'s
cfg gates, `argon2`'s `zeroize`) moves at most a line of `Cargo.lock` and never
`vendor/`. `winapi`'s `winbase` serves the exclusion-carrying clipboard write
(§6.5) and `wtsapi32` makes the build script link the session-notification
library (§6.3), whose two prototypes are written out where they are used.
**A feature change that moved `vendor/` is a version change in disguise and
should be read as one.** `.cargo/audit.toml` carries the review of each
yank-driven version bump.

**The compiler is pinned.** `rust-toolchain.toml` names **1.97.1** exactly, the
`rustfmt` and `clippy` components, and both Windows targets. Naming the channel
exactly is what keeps a build off a different compiler: rustup installs that
toolchain or fails, and never substitutes another. (`profile = "minimal"` only
chooses which components come with it.) `eframe 0.36.2` and the `egui 0.36.2`
under it need at least 1.95 (`rust-version`, which `Cargo.toml` repeats).
Changing the compiler invalidates the assumption that the KATs were last
verified against this toolchain, so a bump must be accompanied by a full
`cargo test` run confirming they still pass.

**Why 1.97.1 and neither older nor newer (`BUG-64`).** 1.95.0, the version named
here before, has two known faults that can turn correct source into wrong
machine code, both only in an optimised build. An MIR pass can remove a
comparison whose result the same block still reads (rust-lang/rust#158214,
fixed in 1.96.1), and the x86-64 backend can merge loads into one that reads
past the end of the object (rust-lang/rust#159035, fixed in 1.97.1). No symptom
was seen in this program, but reading the source cannot rule it out, and a
program meant to stay unchanged for years should not carry the question. 1.97.1
is the first release with both fixes. It keeps the LLVM major version that built
4.0.0, and it is older than the regressions 1.98.0 and 1.99.0 brought (each
corrected a release later). A bump is therefore a decision about known faults,
not a matter of keeping up: read the release notes of every point release after
the candidate before taking it. The suite was run with it in the release profile
too, because faults of this kind do not show in a debug build.

**Two development `[features]`, and neither is a door.** `#[cfg(test)]` is the
only gate the test-only code here may use, because a feature is a gate a release
build can be asked to open. The table holds `default = []`, the development
frame trace, `frame-trace = []` (§12), and the crash drill, `crash-drill = []`
(`PRIV-01`, §6.4), and nothing else: `release::no_cargo_feature_can_switch_test_code_on`
holds the table to exactly those and every `cfg(feature = …)` in `src/` to the
files that install them. The trace module refuses to compile without debug
assertions, which no release build has, and no workflow or packaging script
names either (`release::the_frame_trace_is_absent_from_every_release_artefact`,
`release::the_crash_drill_is_absent_from_every_release_artefact`).
This is why `--all-features` is deliberately absent from every release command;
build the trace with `cargo build --frozen --features frame-trace`.

**One source of truth for the version.** `Cargo.toml`'s `[package] version` is
the only place a version number is written, and it is the number the binary
compiles in: `build-msix.ps1` parses it out, and the MSIX manifest carries a
placeholder the build substitutes.
A test fails if any packaging file hardcodes the number, and the release workflow
refuses a tag that disagrees with it.

### `cargo audit` and the acknowledged advisories

`.cargo/audit.toml` is a **dated debt register, not a mute button.**
`informational_warnings = ["unmaintained", "unsound", "notice"]`,
`severity_threshold = "none"`, `deny = ["unmaintained", "unsound", "yanked"]` —
so the first advisory that is **not** in the register fails the build. Every
entry carries the advisory ID, why it cannot affect this program, the date of
the analysis, and what would invalidate it. Two of the entries below are
vulnerabilities; they were registered rather than upgraded away (`M-21`, option
A) because no upgrade route existed for `chrono`, `rustix` or `url`, and the one
for `curve25519-dalek` would replace code that is not compiled.

Two of the nine rest on **reachability** rather than on the code being absent,
and reachability is the kind of claim that rots silently when the application
changes — so both are pinned rather than only written down:
`crypto::identity::tests::the_dalek_avx512_advisory_analysis_still_holds` and
`app::tests::nothing_in_this_application_opens_a_url`.

| Advisory | Crate | Why it is acknowledged | What would invalidate it |
|---|---|---|---|
| `RUSTSEC-2025-0141` | `bincode` 1.3.3 | A **direct** dependency and *the vault payload format*: bincode 1.x with fixint encoding defines `VaultPayload`'s byte layout, so moving to 2.x would make every vault and backup already written unreadable. The path that reaches attacker-chosen input (`.agasec` from any sender, behind a signature) is bounded by the 1 MiB file cap, the explicit plaintext cap in `decrypt_note`, and `validate_note` — and those bounds are **measured**, not only argued: ~590 000 hostile inputs through the stress harness under a test-only allocator probe asserting no panic and a largest allocation of at most 2 × input + 64 KiB | bincode being adopted again, a migrated format change off it, or the advisory being upgraded to an actual vulnerability |
| `RUSTSEC-2026-0192` | `ttf-parser` 0.25.1 | Reached only through `ttf-parser → owned_ttf_parser → ab_glyph → sctk-adwaita → winit`. `sctk-adwaita` draws Wayland client-side decorations and is declared under `cfg(all(unix, not(…)))`, so **for both shipped Windows targets the crate is not compiled into the binary at all.** egui 0.36 lays out and rasterises with `skrifa`/`harfrust`/`vello_cpu`, so no font this application supplies passes through it any more | a port to any Unix platform; winit dropping it. If a font picker is ever added, `skrifa` is the crate to re-review |
| `RUSTSEC-2026-0370` | `zvariant` 4.2.0, 5.15.0 | The zbus/D-Bus family, arrived 2026-10-16 when the advisory database moved against an unchanged lockfile — exactly what a scheduled audit run would catch, and what the next push now catches. Both paths in (`rfd → ashpd → zbus`, and `eframe → … → accesskit_unix → atspi → zbus`) are gated to Unix **in the vendored manifests' dependency declarations**, so the code is not built for either shipped target | a port to any Unix platform; `rfd` dropping `ashpd` or `accesskit_winit` dropping `accesskit_unix`; an upgrade to an actual vulnerability |
| `RUSTSEC-2026-0371` | `zbus_names` 3.0.0, 4.3.4 | same argument | same |
| `RUSTSEC-2026-0372` | `zvariant_derive` 4.2.0, 5.15.0 | same argument | same |
| `RUSTSEC-2026-0620` | `curve25519-dalek` 4.1.3 | **A vulnerability, and in the crate under this product's identity keys** — `ed25519-dalek` signs with it and `x25519-dalek` does the `.agasec` ECDH. Acknowledged because **the affected code is not compiled**: every AVX-512 path is behind `cfg(all(curve25519_dalek_backend = "simd", nightly))`, the crate's `build.rs` emits `nightly` only on a nightly channel, and `rust-toolchain.toml` pins stable `1.97.1`. Read out of what the build script actually emitted — `target/*/build/curve25519-dalek-*/output` carries `curve25519_dalek_bits` and `curve25519_dalek_backend` and **no `nightly`**, in debug, in release, and in the `aarch64-pc-windows-msvc` cross, where the backend is `serial` and AVX-512 is doubly unreachable. The upgrade to `>=5.1.0` is **rejected**: a major bump of the key path, new majors of both dalek wrappers, `vendor/` rebuilt from the network and both KATs re-verified, to replace code that is not in the binary | `rust-toolchain.toml` naming a nightly channel — pinned by `crypto::identity::tests::the_dalek_avx512_advisory_analysis_still_holds`, which goes red before this register is read; or the dalek stack being upgraded, which removes the entry |
| `RUSTSEC-2026-0592` | `url` 2.5.8 | **A vulnerability** — stack overflow in `Url::origin()` on nested `blob:` URLs — and unlike the rows above the crate **is** compiled in, through `url → webbrowser → egui-winit → eframe`. Acknowledged on reachability: `Url::origin()` is reached only by parsing a URL and asking for its origin, and this application parses none. There is no `Hyperlink` widget, no `ctx.open_url` call, and no network code anywhere in `src/`; `webbrowser` is linked because `egui-winit` declares it unconditionally and is never handed a string | any route that gives a URL to a parser — a hyperlink, an "open the manual" button, an update check. Pinned by `app::tests::nothing_in_this_application_opens_a_url` |
| `RUSTSEC-2026-0543` | `chrono` 0.4.45 | `unmaintained`, and **no fixed version exists**, so the only responses are to keep it or to replace a date library — which is not a security fix. A direct and load-bearing dependency: every note's timestamp is a UTC moment rendered in the machine's own zone (§12). What reaches hostile input is narrow, because the vault format stores moments as **integers** and no user-supplied string is parsed as a date anywhere | an advisory carrying an actual vulnerability; or a date arriving from outside the vault, which an import format with textual timestamps would be |
| `RUSTSEC-2026-0486` | `rustix` | `unsound` — the xattr functions mark unwritten bytes as initialized on a zero-length buffer. **Not compiled for either shipped target**: `cargo tree --target x86_64-pc-windows-msvc -i` prints nothing for either version in the lockfile, so it is Linux-only and present because Cargo resolves the union of all targets. Where it *is* built — the Linux test jobs — the unsoundness is still unreachable: `grep -rn xattr src/` is empty, and `vault::storage` uses plain reads, writes, renames and fsyncs. The fix is `>=1.1.6` and this project does not choose the version; it arrives through `winit`/`ashpd` | a port to any Unix platform; anything that starts reading extended attributes, such as a "was this downloaded" check on an imported vault |

The three zbus rows and `rustix` rest on the most durable claim this file can
make — *the code is not in the shipped binary* — so nothing short of a port to
Unix can invalidate them. **`webbrowser` and `url` are linked and inert**: the
only mentions of `OutputCommand::OpenUrl` are match arms in `app` that classify
the command, and `hyperlink_color` in `ui/theme.rs` is a style value;
`app::tests::nothing_in_this_application_opens_a_url` allows exactly those two
shapes.

**Reproducibility is not claimed on Windows** (`M-14`): a signature — now the
Store's — proves who vouched for a file, never "this file is what this commit
compiles to". What exists instead is a manual step (`M-14` option B) in
the owner's release procedure: the owner builds the tag locally, compares
hashes with the executables inside CI's MSIX, and **records the result with the
date and the machine** whether or not they match — the MSVC linker embeds paths and
timestamps, so a divergence is a measurement to be made visible, not a failure.
The procedure lives outside this repository (`src/docs.rs` records that the
release guide moved to the owner's private repository on 2026-12-14), so no test
here can keep the step in it. On Linux, two `cargo build --release --frozen` runs from separate
directories on 2026-12-05 produced byte-identical `agamemlock` and
`agamemlock-decrypt` — an observation about one toolchain on one platform, not
a claim about the Windows binaries.

---

## 14. Build, CI, packaging, signing and release

### Build

```
cargo build --release --frozen
```

Release profile: `opt-level = 3`, `lto = true`, `codegen-units = 1`,
`strip = true`, `panic = "abort"`. `argon2` and `blake2` are overridden to
`opt-level = 3` in the `dev` **and** `test` profiles (the `test` profile inherits
from `dev` but not its package overrides, so they are repeated), because an
unoptimised Argon2id at 256 MiB measures ~11 s against ~0.6 s optimised and the
suite derives keys in the hundreds. This changes no behaviour and no output —
Argon2id is a specification, and the KAT is what proves this build still produces
the bytes the format was verified against.

`build.rs` uses `winres` to attach the Windows icon and version resource. A
**release** build for Windows fails if the icon is missing or the resource does
not compile (`DEC-10`); a development build carries on with a `cargo:warning`,
so a machine without the resource compiler can still build and test. The
warning used to be written to stderr, where Cargo does not read it, so a failed
resource compile was silent.

**The executables need nothing but Windows** (`BUG-42`). `.cargo/config.toml`
links the C runtime into them (`+crt-static`, both architectures). Built without
that they load `VCRUNTIME140.dll`, which is not part of Windows, and the package
neither carried it nor named Microsoft's framework package for it: on a computer
where no other program had installed it, neither the application nor the decryptor
started. A computer that builds or certifies AgamemLock always has the DLL, so
starting the program there proves nothing, and `packaging/check-runtime.ps1` reads
the executable's imports instead. `build-msix.ps1` runs it before it packages one,
`release.yml` before it keeps one and `ci.yml` on every commit;
`release::the_shipped_executables_need_nothing_that_windows_lacks` holds the flags
and those three calls. Everything else the application imports is part of Windows
in every version the package allows: compared on 2026-12-22 with the versions
stated in Microsoft's Win32 metadata, the newest functions it cannot start without
(`WerRegisterExcludedMemoryBlock` and its counterpart) came with Windows 10
build 15063, and the package asks for 19041.

### CI (`.github/workflows/ci.yml`)

**A pull request's own earlier runs are cancelled; a push to `main` is not.**
The `concurrency` group is per workflow, and per ref on a pull request — a newer
push replaces the commit an older run was judging — but **per commit on a push**
(`CI-03`): GitHub keeps one *pending* run per group and cancels it when a newer
one queues, whatever `cancel-in-progress` says, so a per-ref group used to
cancel the middle of three quick merges before it started, and that merged
commit got no result. **Nothing runs on a schedule** (decided 2026-12-14): every
push and pull request runs the gate and `cargo audit`.

**Every workflow's token is read-only** (`CI-01`): `permissions: contents: read`
at the top of `ci.yml`, `release.yml` and `store-package.yml`, and only
`release.yml`'s `release` job — the one that creates the draft — has `contents:
write`, with a checkout that does not keep the token on disk
(`persist-credentials: false`). The build jobs run every vendored build script
and proc-macro, with the token `actions/checkout` leaves in `.git/config`.

**The build-directory caches are keyed on the vendored sources** (`CI-02`), not
on `Cargo.lock` alone: `hashFiles('rust-toolchain.toml',
'vendor/*/.cargo-checksum.json')` is in every key and every restore prefix, so a
new compiler starts from an empty directory too. Cargo fingerprints a registry crate by its
version, so a local patch to `vendor/` that leaves `Cargo.lock` unchanged — all
the patches of §13 do — used to restore a `target/` holding the
unpatched build, and a release or dev build could ship it. A `target/` on a
developer's machine has the same trap: `cargo clean -p <crate>` after editing a
vendored file.

Three jobs. `ci` on **windows-latest** (x86-64), 45-minute timeout:

1. `cargo fmt --check`
2. `cargo clippy --all-targets --frozen -- -D warnings`
3. `cargo build --release --frozen`
4. `packaging/check-runtime.ps1` on both executables step 3 built (`BUG-42`, above)
5. `cargo build --frozen --bins` — builds the decryptor on every commit, because
   its whole value is that it still compiles when the UI stack does not
6. `cargo test --frozen --bin agamemlock`
7. `cargo test --frozen --bin agamemlock-decrypt --` with
   `--skip crypto:: --skip notes:: --skip platform:: --skip security:: --skip vault::`

The split in 6/7 is deliberate: the decryptor re-declares the shared modules by
`#[path]`, so its harness contains their unit tests too and the great majority of
what it would run is repeats. Building that harness is still worth it — it is
what proves the shared modules and the `decrypt_security` shim compile into the
GUI-free binary — so only the duplicates are skipped.

`test-linux` on **ubuntu-latest**, 45-minute timeout: `cargo clippy --all-targets
--frozen -- -D warnings`, then `cargo test --frozen --bin agamemlock`, then the
decryptor with the same five `--skip` prefixes as step 7 above and for the same
reason. The job exists so a Linux-only or unprivileged-only failure lands on the
pull request that causes it: its runner is GitHub-hosted and unprivileged, the
identity §15 requires a permission-bit test to be run under.

It is a separate job rather than a matrix over `ci` (the release build is for a
Windows product), it skips `cargo fmt` (platform-independent under a pinned
toolchain) but not clippy (it is the only lint of `#[cfg(unix)]` code), and it
runs no `heavy_` tier — those `#[ignore]`d tests have exhausted a runner's disk
before and are run by hand (`-- --ignored heavy_`). It needs no `apt` step:
`eframe` and `rfd` load their Linux backends at run time. Making it a
**required** status check is a branch-protection setting in GitHub.

`audit` on **ubuntu-latest**: installs `cargo-audit` from `${{ runner.temp }}`
(load-bearing — running `cargo install` inside the checkout would look for
cargo-audit's own dependencies in AgamemLock's vendor tree and fail), then
`cargo audit --deny warnings` from the checkout. The cargo-audit *version* is
deliberately **not** pinned: an older one eventually cannot parse the advisory
database at all, and a scanner that errors out is a scanner that reports nothing.

The binary is cached under a key carrying the ISO week with no restore-keys (a
restore-key would serve an old binary indefinitely), saved in a separate step
*before* the audit so a failing audit does not skip the save; the advisory
database is never cached. A new advisory against a vendored dependency is
therefore seen on the next push, not on a schedule.

**The dev build is the `ci` job's own output.** Its last step uploads the two
release executables `Build (release)` already produced —
`agamemlock-dev-<branch>-<run>`, with `pr-<number>-` before the branch on a pull
request, because a fork's branch can be called `main` too; kept 7 days — on every pull request and every
push to `main`, and only when every step before it passed. No second build is
made for it.

The other two workflows are `release.yml` (below) and `store-package.yml` (by
hand or by a pull-request label: both MSIX packages, their measured sizes and
the Windows App Certification Kit report — below). There are no others: the
stress, hostile-filesystem, ARM64, frame-evidence and dev-build workflows were
removed on 2026-12-14, and what they ran is run by hand (§15).

**Run clippy twice, and the second time is not optional.** The Linux or macOS run
cannot see inside a `#[cfg(target_os = "windows")]` block at all — not a type
error, not an unused import, not a lint — so every Windows-only path is
unchecked by the host run: the vault file lock, the TPM key store, the
single-instance mutex, screen-capture protection, and the reparse-point and
share-mode halves of the panic wipe.
`cargo clippy --all-targets --frozen --target x86_64-pc-windows-msvc -- -D warnings`
type-checks all of it without a linker or a Windows machine;
`aarch64-pc-windows-msvc` is worth a third run before a release.

### Packaging

**One release channel: the Microsoft Store, as MSIX.** One unsigned package per
architecture, built by `packaging/msix/build-msix.ps1` from one manifest.

| Item | Source | Notes |
|---|---|---|
| **MSIX** (Microsoft Store) | `packaging/msix/AppxManifest.xml`, `build-msix.ps1` | `runFullTrust` and nothing else. `TargetDeviceFamily MinVersion 10.0.19041.0`, `MaxVersionTested 10.0.22631.0`. Six `<Resource>` languages, the interface's (`release::the_manifest_declares_every_interface_language`). `Identity/@Version` is `Cargo.toml`'s version plus `.0`. Holds `agamemlock.exe`, `LICENSE`, `COPYRIGHT`, `THIRD-PARTY-NOTICES.txt`, `OFL.txt` and the tile images `build-msix.ps1` generates from the icon — not the decryptor. Vault lives in the package family's `LocalState`, which uninstall deletes |
| Plain executables | `release.yml` `build-exe` | `agamemlock.exe` for x64 and ARM64, for the owner to run a build outside the Store (vault in `%APPDATA%\AgamemLock`, §4), and `agamemlock-decrypt.exe` (§11). CI artefacts and the draft build record only — never a distribution channel |

The Inno Setup installer, its scripts and the GPG signing were removed on
2026-12-06 (`REL-01`); `release::no_installer_or_gpg_remnant_is_referenced_anywhere`
fails if any build file, workflow, packaging file, source file or current
document names them again.

**The third-party notices travel in the package** (`LIC-01`, `LIC-02`, `LIC-04`).
`THIRD-PARTY-NOTICES.txt` — every crate in either binary (`cargo tree -e normal`
for both targets), the Rust standard library, and every font compiled in, egui's
defaults included: version,
licence, copyright lines, and each distinct licence text once — and
`assets/fonts/OFL.txt` are written by a test-only generator
(`src/notices/generate.rs`) from `cargo tree`, `vendor/` and the font files,
never by hand. The same file is compiled into the application with
`include_str!` and shown by About → Licences as one scroll (§12), so the
packaged file and the in-app view cannot differ
(`notices::tests::the_lines_are_the_packaged_file_and_nothing_else`).
`notices::generate::tests::the_committed_notices_are_what_the_generator_writes`
regenerates and compares on every test run, so a change to `Cargo.lock`,
`vendor/`, the pinned compiler or the font set without a regeneration fails the
suite. The procedure
is in README.md, "Third-party licences".

**The application cannot network, and a test says so** (`TST-01`).
`release::nothing_in_the_application_can_network` scans three things, because
each is a different way network code could arrive:

* **The manifest's capabilities** — the list must be exactly `runFullTrust`. A
  packaged app declares `internetClient` and its kin to be let onto the network;
  none may appear.
* **`Cargo.lock`** — every package whose name is in `release::NETWORK_CRATES`
  (HTTP clients and servers, TLS stacks, async runtimes and socket crates) must
  be on a documented allow-list, `release::NETWORK_ALLOWED`, which records
  whether it is compiled into the shipped binaries — checked against
  `THIRD-PARTY-NOTICES.txt`, so the record cannot go stale. Today it holds
  `url` (string parsing only) and `webbrowser` (hands a URL to the OS shell),
  both in the GUI binary through `egui-winit` and neither opening a socket
  (nothing in `src/` hands either a string), and `async-net` and `uds_windows`,
  which are in `Cargo.lock` only through `zbus`, the Linux D-Bus client, and so
  in neither Windows binary.
* **The application source** — `src/` (minus the test file itself), `Cargo.toml`
  and `build.rs` must not name a socket or HTTP API: `std::net`, `TcpStream`,
  `UdpSocket`, WinSock, WinHTTP, WinINet, `URLDownloadToFile` and their kin.

The scan is lexical, so it is a tripwire, not a proof: it is what makes adding
network code a visible, test-failing change rather than a quiet one.

**One file association: `.agasec`** — the point-to-point note exchange, which
`main` takes as `argv[1]` (§3), and the only extension the application accepts
(`P-05`). The two lists — the filter in `main.rs` and the `FileType` elements in
`AppxManifest.xml` — are pinned against each other in both directions by
`release::the_declared_file_associations_match_what_the_application_accepts`.

The manifest's header records each Store requirement it was checked against,
with the Microsoft documentation page, as read on 2026-12-05 from the source of
learn.microsoft.com; they are to be re-read before each submission, because
they change.

Four behaviours differ between a packaged and an unpackaged build and **cannot be
observed by any test on any platform**: the vault directory, screen-capture
exclusion, the platform crypto provider, and the single-instance mutex. The
packaged-mode pass of the hand-run Windows tests is their only home
(observed once, x64, 2026-10-11).

### Release: tag → draft build record → Partner Center

`release.yml` runs on a `v*` tag. `verify-tag` gates every build job on the
tagged commit being **on `main`** (`git merge-base --is-ancestor`, `DEC-10`) —
every commit on `main` has passed the full gate in `ci.yml`, per commit since
`CI-03`, which is why the release itself runs no tests — on the tag matching
`Cargo.toml`, and on no workflow referencing a signing secret; the
`build-exe` matrix (x64, ARM64) builds both binaries and checks that
`agamemlock.exe` reports the tag's version; the `build-msix` matrix runs
`build-msix.ps1`; the `release` job requires all six files — the two packages,
`agamemlock-x64.exe`, `agamemlock-arm64.exe` and the two decryptors — and
attaches them to a **draft** GitHub release whose body says it is a build
record, not a distribution channel, and that official builds are published only
through the Microsoft Store (`release::the_release_is_a_draft_build_record`).
The draft is created with the GitHub CLI the runner image ships
(`gh release create --draft`, `DEC-9`), not a third-party action: this is the one
job with a write token, and the action it replaced was referenced by a tag its
author could move.
The owner uploads the two `.msix` files to Partner Center.

**Why a draft release rather than workflow artefacts alone** (`REL-01`): one page
with the six files under their own names, kept until the owner deletes it,
where artefacts arrive as zips and expire after 90 days — shorter than the life
of a Store submission. A draft is visible only to people with write access to
this repository — public since 2026-12-14, but a draft release is not — so it
reaches no user, and it is never published
(`release::the_release_is_a_draft_build_record`).

`store-package.yml` is the pre-submission check, started by hand — or, for a
branch not yet merged, by the label `store-package` on its pull request: the same two
packages, their sizes and the sizes of the executables in the job summary, and
the Windows App Certification Kit run on the x64 package, whose XML report is
uploaded. WACK installs what it tests and Windows installs only a signed MSIX, so
the job signs a **copy** with an ephemeral self-signed certificate created and
discarded inside the job; the uploaded packages stay unsigned. It tries every
installed SDK's `signtool`, newest version first, until one signs (`CI-04`), as
`build-msix.ps1` does. ARM64 is not
tested by WACK: an ARM64 package does not install on the x64 runner. The first
run (run `47634576664`, 2026-12-06, on a commit from before the public history,
which starts at 4.0.0) reported **PASS**, with a
boundary stated here so it is not over-read: the kit ran "without application
deployment", so it checked the package statically (manifest, resources, files,
signing, capabilities, run level) and did not launch it; the launch, crash and
performance checks are the Store's own at certification, and the owner's in
the hand-run Windows pass. Sizes from that run: `agamemlock.exe`
13,040,128 bytes (x64) and 11,225,088 (ARM64); `agamemlock-decrypt.exe` 502,272
and 397,824; the packages 6,551,276 and 6,016,179.

### Signing

**The Store signs every package it distributes with a Microsoft certificate**
("The app certification process for MSIX app", Publishing), so there is no
code-signing certificate and no signing secret anywhere in this repository or
its CI — `release::no_workflow_references_a_signing_secret` keeps it so. The
only signature applied outside the Store is the throwaway one in
`store-package.yml` and the local one of `build-msix.ps1 -SignForLocalTest`,
both for installing a package on a machine before publication.
A Store user verifies nothing by hand: Windows checks the Store's signature on
install. The pre-Store GPG signing of GitHub releases was removed with the
installer (`REL-01`).

---

## 15. Testing architecture, and what cannot be verified here

Tests live beside the code they test, as `#[cfg(test)]` child modules — there is
no `tests/` directory. The kinds:

| Kind | Where | What it does |
|---|---|---|
| Unit | every module | ordinary behaviour |
| Property | `proptest`, e.g. `vault::storage::tests::fuzz` | structured mutation of headers and payloads |
| Stress / adversarial | `src/stress/*`, `*_stress.rs` | hostile inputs, hostile filesystems, counter mutation, the unlock matrix |
| Allocator probe | `stress::alloc_probe` | a test-only global allocator recording the largest single allocation, so a decode bound is measured rather than argued |
| Old files | `stress::old_files`, `backup::restore`, `backup::secure_exchange` | a vault, a full backup and an `.agasec` file that the source of the tag `v4.0.0` wrote open and hold what was put into them. The files (`src/stress/testdata/`) are never regenerated: every other test reads what the code beside it wrote a moment earlier, so a change to both halves of a format passes all of them and opens no existing vault |
| Real window | `ui::device_loss` | opens a window with the renderer the application ships with, removes its graphics device and compares the pixels before and after (`BUG-26`); before that it changes the scale while the window is empty (`BUG-53`) or has a wrong size (`BUG-57`), and clicks without a move (`BUG-46`). One test, because a process can have one event loop. It runs on `windows-latest`; elsewhere it is `#[ignore]`d and run by hand under a virtual display |
| Scanner / pin tests | `src/docs.rs`, `src/release.rs`, `main_window`'s shortcut tests, `the_exit_code_map_is_a_stable_contract` | tie a document or a table to the constant it restates |

The stress suites are two-tiered: a **gate** tier at fixed seeds and bounded
counts on every pull request, and a `#[ignore]`d **heavy** tier run by hand
(`cargo test --frozen --bin agamemlock -- --ignored heavy_`). Every `#[ignore]` carries its reason as a string, so
`cargo test -- --ignored --list` is the current list of what CI does not run.

**A scanner reads lines, never a needle containing a newline.** A Windows
checkout has `\r\n` throughout `src/` and the documents (`.gitattributes`
exempts `vendor/` only), so a needle such as `"\n    }\n"` matches nowhere and
`str::split` then yields the whole input — a scanner written that way passes by
reading too much. The convention is `str::lines()`, or normalising `\r\n` first
(`docs::paragraphs`, `security::wipe`'s source scan).

### Measured baseline on this platform

Linux container, debug profile, pinned 1.97.1 toolchain, run from the repository
root (one test reads `.cargo/audit.toml` and one reads
`src/ui/identity_dialog.rs` by relative path), 2026-12-22:

| Command | Result |
|---|---|
| `cargo fmt --check` | pass |
| `cargo clippy --all-targets --frozen -- -D warnings` | pass |
| `cargo clippy --all-targets --frozen --target x86_64-pc-windows-msvc -- -D warnings` | pass |
| `cargo test --frozen --bin agamemlock` | 1649 passed, 0 failed, 26 ignored |
| `cargo test --frozen --bin agamemlock-decrypt` (with CI's `--skip`s) | 16 passed, 0 failed |

`windows-latest` runs the `cfg(target_os = "windows")` tests on top, so its
counts are higher; a Windows figure is read off the `ci` job of a named CI run,
never derived.

**The identity a suite runs as is a second axis.** A Unix permission bit is
advisory for root, so the seven tests that arrange a failure out of one
(`security::wipe` three, `security::attempts` one, `stress::hostile_fs` three)
probe that the arrangement holds and print `NOT tested` when it does not; under
root the three mode-`0o000` legs in `security::wipe` do, and the unprivileged
`test-linux` runner executes them. A read-only vault directory and a full disk
are reachable only through a hand run on Windows (an `icacls` leg and a VHD
leg, see `stress::hostile_fs`), and both have been observed: at 4 KiB free on a
64 MiB volume `atomic_write` returned its own error and the live vault survived.
Every test-binary invocation there is piped, because PowerShell does not wait for
a GUI-subsystem executable
(`stress::hostile_fs::every_test_binary_invocation_in_the_hostile_fs_workflow_is_awaited`).

**The ignored count belongs to the run, not to the code.** Some `#[ignore]`d
tests are also `cfg(target_os = "windows")` and do not exist in a Linux binary:
`security::tpm` has seven `#[ignore]`d tests and five appear on Linux. The
ignored tests are the TPM-hardware tests, the two clipboard tests that need a
real clipboard, the heavy stress tiers, two benchmarks —
`measure_save_latency` and `crypto::kdf::tests::measure_derivation_memset_cost`
— which measure and assert no duration, two UI reports that print and
assert nothing: `ui::window::tests::window_measurements` and
`ui::frame::tests::switch_frame_timings`, and off Windows `ui::device_loss`,
which needs a display. No count is restated (`P-02`).

**A claim this document makes about the code is checked where it can be.**
`release::m_18_no_production_code_draws_randomness_that_can_panic` holds §9's
statement that no panicking randomness call is left (`M-18`). The order of statements inside `fn main` cannot be tested;
§3's startup order is verified by review and a manual launch, and what is tested
is the gate `App::logic` and `App::ui` drive.

### What cannot be verified off Windows, or at all here

Stated so that nothing in this document implies it was observed. What was
observed, once and by hand, is in "Observed on real Windows" below.

* **Every TPM path.** Every `security::tpm` test that needs a key store is
  `#[ignore]`d and none has run in CI. They, and the binding in the running
  program, were run once by hand against an emulated TPM 2.0 (below); no seal,
  unseal or delete has run against a chip of real hardware. What runs without
  either is the mechanism around it: the failed rename, the recovery branch, the
  binding read back off the header (`T-08`), and on `windows-latest` the refusal
  of a vault bound to a key the runner does not have (`P-09`).
* **Screen-capture exclusion** (`M-04`, `REL-04`). The reporting is pinned — the
  120-frame threshold, the one-shot sentence, the indicator that does not blink,
  the vault opening anyway — and so is the `REL-04` wiring: applied in the pass
  that first shows the vault, released after two painted frames, never on the
  lock screen, and the warning only while it is on and refused (off Windows, a
  test-only thread-local makes the platform call refuse). So is `N3`'s default:
  a vault made through the create screen's button holds protection on in memory
  and on disk (`ui::lock_screen::tests::a_vault_made_through_create_has_capture_protection_on`),
  is excluded from its first frame and, refused, still opens with the notice
  and the indicator (`app::tests::a_new_vault_*`); turning it off and on
  survives a lock, `Win+L` and a restart
  (`…::the_capture_setting_persists_across_lock_win_l_and_restart`); a restored
  backup keeps the value it carries either way
  (`backup::restore::tests::a_restored_backup_keeps_the_capture_setting_it_carries`);
  and a version-6 payload still reads off
  (`vault::format::tests::a_version_6_payload_reads_with_capture_protection_off`).
  A display that refuses the exclusion is a manual check, and so is a look into
  Windows Recall, which honours it by Microsoft's documentation (§9).
* **The clipboard exclusion formats** (`M-03`). That a copy reaches the function
  which sets them, their spelling and their place in the clipboard session are
  pinned. That Windows 11 keeps such a copy out of its history was seen once
  (below); the sync to other devices, and the fallback when another process holds
  the clipboard, are manual checks.
* **The Windows session lock and the end of a session** (`M-16`, `BUG-27`).
  Off Windows, nothing before the flag executes; everything after it is pinned
  through a test-only door. On `windows-latest` the two messages are sent to a
  hooked window, and the frame has to come before the answer
  (`security::session_lock::tests::a_hooked_window_runs_a_frame_before_it_answers_that_the_session_ends`).
  A sign-out and a shutdown have been observed once (below).
* **A lost graphics device on real hardware** (`BUG-26`). `windows-latest` has no
  GPU: the test there removes a WARP device. A driver update, a driver reset
  (`Win+Ctrl+Shift+B`) and a docked GPU being pulled out are manual checks.
* **Two real monitors** (`BUG-57`). The second one was a virtual monitor so far (below).
* **A real touch screen** (`BUG-54`, `BUG-56`). The finger below was injected
  (`InjectTouchInput`), and the suite hands egui the events that `egui-winit` makes of
  one.
* **What a TPM says when it cannot be used** (`BUG-32`). The status codes come
  from `winerror.h` and Microsoft's documentation and are compared by name on
  `windows-latest`. One that is switched off was seen once (below); one that is
  locked out or resetting has not been observed.
* **A removed file association** (`P-05`). The three declarations are pinned
  against each other; what a double-click on a `.agamemlock` or `.zeldasec` file
  now does needs Windows with the package installed.
* **The vault file lock and share modes**, the reparse-point and share-mode
  halves of the panic wipe, the single-instance mutex, DPAPI and the registry
  record — Windows-only; the host clippy run cannot see inside them, the
  Windows-target one type-checks them, and only `windows-latest` executes them.
* **Packaged-mode behaviour** — the four differences in §14. No workflow installs
  the package and uses it.
* **The crash-report protection** (`PRIV-01`). Pinned off Windows: the table
  wipe, the owner's turn across threads, the timeouts, the `App`'s crash wipe,
  every locked buffer being registered, and the wiring
  (`release::the_crash_report_protection_is_wired_and_terminates_as_before`).
  That Windows accepts the flags is a Windows-target test. That a real report lacks
  a decrypted note's text was seen once, with `security::crash_drill` (§6.4), and no
  workflow repeats it.
* **ARM64.** `release.yml` cross-builds `aarch64-pc-windows-msvc` and runs no
  tests on it, and no workflow runs them on an ARM64 host since 2026-12-14. They
  were run there by hand (below), on a server-class machine: not the low-end ARM64
  tablet the Store reaches.
* **Reproducibility of the signed artefact** — `M-14`.
* **FAT32**, the filesystem the directory `fsync` in §7.3 exists for. Pinned:
  that the call is made, that it stands after the rename, and that it returns
  `Ok` on the platform the suite runs on
  (`vault::storage::tests::the_directory_sync_succeeds_on_this_platform`). A
  rename surviving power loss on a volume with no metadata journal has not been
  observed.

### Observed on real Windows

Once, on 2026-12-22, and by no workflow since: release builds of this code on
GitHub's Windows Server 2022, Windows Server 2025 and Windows 11 ARM64 (25H2),
driven with the mouse and the keyboard as a user drives them, and on Windows 10
(22H2) and Windows 11 (26H2) installed for this from Microsoft's disc images, each
with an emulated TPM 2.0 (`swtpm`). All are virtual machines without a graphics card.

* **It starts without the Visual C++ runtime**, where the builds of 4.0.0 end
  before their first line (`BUG-42`); the two new Windows never had it. It opens a
  vault that 4.0.0 wrote.
* **TPM protection** (§5.4), on the emulated chip of both. The seven
  `security::tpm` tests that need a key store passed. Turned on in Settings, it put
  one key into the chip, and the vault opened after a lock, in a new process, after a
  restart and in the decryptor. With the chip switched off the vault stayed shut and
  the lock screen said that no TPM 2.0 is available (`BUG-32`); it opened again as
  soon as the chip was back. With another chip in its place, as after a new
  mainboard, the lock screen said that the key is not there. Turned off again, it
  left no key behind, and the vault opened without the chip.
* **Left alone it uses no processor time**: 0.0 % of one core on the lock screen, with
  a vault, with a note and with a note in edit mode (after `BUG-48`; before it, the
  last was 246 to 290 %). Over 5,600 moves of the pointer its memory, handles, GDI and
  USER objects stayed where they were.
* **The cost of a frame without a graphics card** (`BUG-50`), a note in edit mode, in
  processor time: 262 to 373 ms before, 18 to 38 ms after, on AMD and ARM processors.
  On Intel ones it was 4 to 26 ms either way; presumably that hypervisor caches the
  memory whatever the program asks for. **Private memory** (`BUG-49`): 288 to 294 MB
  before, 49 to 57 MB after.
* **Capture exclusion** (§6.6): the window of an open vault reported
  `WDA_EXCLUDEFROMCAPTURE` and was missing from a picture of the screen; that of a
  locked one reported `WDA_NONE`. **Its picture stays in its place** (`BUG-51`). On
  Server 2022 a vault was opened and locked again and again, most of the time with
  every processor busy, and looked at through Remote Desktop, whose client shows an
  excluded window too: 31 pixels too high in 53 pictures of 53 without the fix, and in
  none of 106 with it. A build that switched the exclusion by a clock, over a thousand
  times and faster than anybody can, had its picture in place after 60 ms every time;
  without the fix never. Windows 10 showed the same: the menu bar of an open vault lay
  under the title without the fix, and in its place with it.
* **The locks** (§6.3): locking the desktop locked the vault within 0.3 seconds,
  with a file window open too. The auto-lock and the 30-second clipboard clear kept
  their time behind a file window (`SEC-03`), behind the menu of the window, which
  stayed open over the lock screen, and while the window was held by its title bar
  (`SEC-05`).
* **An operation that is still running** (§6.3, `BUG-61`, `SEC-07`): the master password
  was being changed, which took about 1.7 seconds, and in that time the window was
  closed, closed twice, minimised and closed from the taskbar, or closed and minimised.
  Every time the change was made, the program then ended by itself, and the new password
  opened the vault. The same with the desktop locked meanwhile, the window shown or
  minimised: the vault was locked when the change was done. With `WM_ENDSESSION` in that
  time the answer came after 0.9 seconds, with the change in the vault. A desktop locked
  up to 0.4 seconds after the password had been entered on the lock screen left the vault
  shut.
* **A minimised window** cleared the clipboard after 29 seconds and locked after 52, with
  the unsaved text in the vault. **A vault another program holds** stayed shut, with the
  reason, and opened as soon as it was let go (`BUG-65`).
* **The end of the session** (§6.3, `BUG-27`): an edit was in the vault before
  `WM_ENDSESSION` had been answered, in less than 0.2 seconds. On both servers
  Windows then signed an account out for real, in a session of its own, while a note
  was being edited: the edit was in the vault, on Server 2025 also from a minimised
  window, and with a build without `BUG-27` it was gone. Windows 10 and Windows 11,
  shut down while a note was being edited, had the edit in the vault after their next
  start.
  Windows 11 also sent the messages for a forced update of the package; the servers
  did not.
* **The scale of the display**, on GitHub's three: at 100, 125, 150 and 175 % the
  window had its size and its text was drawn sharp. Changed up and down under an open
  note, while the window was minimised (`BUG-53`; without the fix it came back empty
  on Windows 11 and on Server 2025) and while the desktop was locked, the window took
  the new size and the note kept its text.
* **Two monitors with different scales** (`BUG-57`), on the two servers, the second
  one virtual: beside each other at 100 and 150 %, 150 and 100, 125 and 175, and 100
  and 200, and one above the other at 125 and 150. The window was dragged slowly,
  thrown, and shaken over the edge, 55 times on each server, and sent with `Win+Shift`
  and an arrow; the scale was changed under it; its monitor was unplugged and plugged in
  again, also while the window was minimised. It had its exact size every time, stayed
  under the cursor, and the note kept its text. On Server 2025 most of that went wrong
  without the fix.
* **Input** (§12): a click where the pointer already was counts (`BUG-46`), and
  letters sent together with the `Ctrl+S` after them are saved, 132 of 132, where
  a build without `BUG-47` saved none. The program was stopped for 0.7 to 2.5 seconds
  in the middle of a click on a note, and right before one, with the pointer on
  [Settings] by the time it went on: it opened the note every time (`BUG-54`, found
  when a machine stood still for over a second).
* **Closing over unsaved text** (§12, `BUG-55`): with a double click on `✕`, with
  `Alt+F4` and with `Ctrl+Q` held down for three seconds, with letters typed in the same
  moment, and with the message the taskbar sends, twice, to the minimised window. The
  window stayed, asked, and had every letter; one more press, a second or more after the
  question, closed it. A build without the fix, tried under Wine, was gone each time.
* **A finger** (`BUG-56`), injected: held on the text for a second it opened the menu,
  and [Copy] there copied the note, both in and out of edit mode.
* **Fonts** (§12): a note in Japanese is readable in the Japanese interface with
  the face each of the three Windows brings (`BUG-45`).
* **Typing in Japanese** (§12), with Microsoft's input method: words composed,
  converted, chosen from the list and saved, with the suggestions right under the
  word (`BUG-52`). A desktop locked while a word was open left the note saved with
  the word in it, once, and the note took the input method again afterwards. With it
  still on, the master password opened the vault at the first Enter; in a build
  without `SEC-04` Enter only closed the word and the vault stayed shut.
* **Typing without keys**, on Server 2022 and Windows 11: an emoji picked in the panel
  of `Win+.`, with Enter or with the mouse, was in the note, and a vault opened with a
  password typed on the touch keyboard alone.
* **The clipboard history of Windows 11** (`M-03`, §6.5), turned on: what another
  program copied before and after was in it, and the note copied with `Ctrl+C` in
  between was not, though it was on the clipboard.
* **Crash reports** (`PRIV-01`), on the two servers: §6.4 has what they held.
* **The package**: it installs, starts, keeps the vault in `LocalState`, answers a
  second start with a message, opens an `.agasec` file from a double-click, and
  takes its folder with it when it is removed.
* **A display adapter switched off and on again** under an open editor, on Server
  2025: the window went on and the edit was saved (`BUG-26`).
* **The suite**: 1663 passed, 0 failed, 29 ignored on Windows 11 ARM64, and the same on
  `windows-latest`; the decryptor's own, with no `--skip`: 493 passed, 0 failed, 10
  ignored on Windows 11 ARM64.

---

## 16. Known vulnerabilities and limitations

Rows marked **closed** stay so that a regression in one is recognised as one,
and say what holds now; rows marked **accepted** are limitations kept by
decision, with the reason. The pins are named after the IDs — including the `BUG-`, `OPT-`, `ARCH-` and `SUS-` findings of the
2026-12-01 review.

**Nothing in this document says the application "is secure".** These are the
things that were checked and found wanting; §15 lists what could not be checked
at all.

### Reliability

| ID | Severity | One line |
|---|---|---|
| `R-01` | Critical, **closed** | The editor save path is write-then-commit, so the unsaved-work predicate cannot disagree with the disk; `App::unsaved_on_disk` stays as belt-and-braces for the paths the rollback does not reach (§7.3) |
| `R-03` | High, **closed** | A failed save is shown for 5 s and the "⚠ not saved to disk" indicator stays until a write succeeds (§12) |
| `R-04` | High, **closed** | A failed rename is retried, then recovered from in-session through `vault::recovery`; the salt refusal is permanent and shown with no expiry (§7.3) |
| `R-05` | Medium, **closed** | Every rename the save paths make is followed by a directory `fsync`; FAT32 is untested (§7.3, §15) |
| `R-06` | Medium, **closed** | The self-test runs behind the first frame and the single-instance guard in front of it; the window is unresponsive while it runs (§3) |

### Memory and key handling

| ID | Severity | One line |
|---|---|---|
| `M-01` | Critical, **closed** | `argon2`'s `zeroize` feature wipes the crate's short-lived pre-images of the key; pinned by `crypto::kdf::tests::argon2_is_built_with_zeroize_enabled` (§6.4) |
| `M-02` | High, **closed** | Subkeys live for one encode or decode and are wiped; not page-locked (§6.4) |
| `T-05` | Low, **closed** | The unsealed TPM supplement is wiped after the HKDF mix on all four paths; not page-locked (§6.4) |
| `P-06` | High, **closed** (option B, kept 2026-12-06) | `crypto::kdf::Argon2Arena` owns and wipes the 256 MiB block array; kept on a bound — one write pass against three Argon2id passes (§6.4, §17) |
| `PRIV-01` | High, **closed** (option (б), 2026-12-06) | A crash report should not carry secrets: the panic hook wipes the `App` and every registered key buffer before the abort, those buffers are excluded from WER reports, and WER is asked for no heap. Seen on two Windows servers: a report carries nothing of the note, where without this it did. Stack temporaries and dumps WER does not control remain (§6.4) |
| `M-18` | Low, **closed** (2026-12-14) | No production code draws randomness through a call that panics on an entropy failure; everything goes through `crypto::random`, which returns the error (§9) |

### Backup

| ID | Severity | One line |
|---|---|---|
| `B-04` | High, **closed** | A backup is written through a temp file, `fsync`, rename and directory `fsync`, so a failed write leaves the previous backup intact (§7.4) |
| `B-05` | Medium, **closed** | The wipe does not reach outside the vault directory, by design, and its confirmation says so in the danger colour (§6.7) |
| `B-03` | Low, **accepted** (2026-12-14) | A backup copied to a second machine gets a fresh attempt budget there (§6.2). No machine can count guesses made on another; the 128-bit recovery code is what defends a copied backup |
| `B-06` | Low, **accepted** (2026-12-14) | The default backup filename discloses that AgamemLock is in use, that a backup exists, and its date (§7.4). The name is editable in the save dialog, and the `.agamemlock` extension would disclose the same; Windows' recent items no longer record it (`N1`) |
| `B-07` | Low, **closed** | Backups accumulate without bound; the notice after a backup says older backups still open under their own secrets (§7.4) |
| `B-10` | Low, **accepted** (2026-12-14) | There is no way to securely delete a backup from inside the application. It would be a new feature, and on SSD, USB flash or cloud storage an overwrite cannot reach the copies that matter (§16, SSD caveat) |

### TPM

| ID | Severity | One line |
|---|---|---|
| `T-02` | Medium, **accepted** (2026-12-14) | The NCrypt key is not sealed to PCR values, so it unseals on any boot state. Sealing to PCRs would make a firmware or Windows update leave the vault unopenable on its own machine; boot-chain attacks are full-disk encryption's to answer |
| `T-03` | Medium, **closed** (option A) | The enable dialog says the binding asks for nothing at unlock and is a place restriction, not a second factor (§5.4) |
| `T-08` | Medium, **closed** | The binding reported after a toggle is read back off the vault file (§5.4) |
| `T-10` | Medium, **accepted** (2026-12-14) | TPM keys survive an uninstall, with nothing left to sweep them (§8). MSIX runs no code at uninstall; the TPM dialog, the listing and the privacy text tell the user to disable TPM Protection first |
| `T-06` | Low, **accepted** (2026-12-14) | Headers are not HMAC-verified before entering the orphan-sweep keep-set (§5.4). Verifying another vault's header needs its password; an error keeps a key rather than deleting one |
| `T-09` | Low, **closed** | The enable dialog says to take a backup before enabling (§7.8) |

### Partially resolved

| ID | Severity | What was fixed, and what remains |
|---|---|---|
| `M-12` | Medium, **accepted** (2026-12-14) | A 20-character passphrase needs none of the four classes (§10). ASCII-only remains, by decision: a non-ASCII password depends on the keyboard layout and on Unicode normalisation at every unlock, and a password that cannot be typed again is a lost vault |

### Other

| ID | Severity | One line |
|---|---|---|
| `M-03` | High, **closed** | Every copy carries the three Windows exclusion formats, best-effort (§6.5) |
| `ARCH-03` | Medium, **closed** | A clipboard clear removes only this application's copy, recognised by a salted digest; what cannot be compared is cleared anyway (§6.5) |
| `M-04` | Medium, **closed** | A failed capture exclusion raises one notice and a persistent indicator; the vault still opens (§6.6) |
| `M-05` | Medium, **closed** | The startup self-test covers all six primitives, four of them with published vectors (§6.8) |
| `M-14` | Medium, **closed** (option B) | The owner compares a local build of the tag against the CI artefact and records the result; reproducibility is not claimed (§13) |
| `M-10` | Low, **closed** | An operation that is running does not keep the vault on the screen past the auto-lock (§6.3) |
| `M-11` | Low, **accepted** (2026-12-14) | The vault's display name is stored in the clear in the header, so the lock screen can show it. It is no longer in the window title (`N2`) |
| `M-16` | Low, **closed** | `Win+L` locks the vault, and the end of the session saves and seals it (`BUG-27`); console and remote disconnects are not wired (§6.3) |
| `M-19` | Low, **closed** | A logo that will not decode leaves a working lock screen without one (§12) |
| `M-20` | Low, **closed** | 192 random bits make a collision statistically impossible; reuse remains catastrophic (§5.2) |
| `P-02` | Low, **closed** | No comment carries a test count; the `--skip` prefixes and the CI output determine it (§15) |
| `P-03` | Low, **closed** | The single-instance check runs before the self-test, as `main.rs`'s comment says (§3) |
| `P-05` | Low, **closed** | `.agasec` is the only file association the manifest declares (§14) |
| `N1` | Medium, **closed** (2026-12-14) | A file picked or saved in a native dialog is not added to Windows' recent items (`FOS_DONTADDTORECENT`, a patch to the vendored `rfd`); the dialog's own last-folder memory remains (§9) |
| `N2` | Low, **closed** (2026-12-14) | The window title is "AgamemLock" alone; it carried the vault's name to the taskbar, Alt+Tab and screen shares |
| `N3` | Medium, **closed** (2026-12-15) | Screen-capture protection is **on by default for every new vault** (the owner's decision of 2026-12-15; `REL-04` had made it optional and off by default), so a new vault asks Windows to leave its window out of capture — Windows Recall included — from its first frame; it can be turned off in Settings. Existing vaults and restored backups keep their stored value, and a version-6 payload still reads as off. That Recall honours `WDA_EXCLUDEFROMCAPTURE` is Microsoft's word, not an observation (§9, §15) |
| `N4` | Low, **accepted** (2026-12-14) | The interface, note text included, is exposed to UI Automation for screen readers (egui's AccessKit); any program running as the same user can read it — the same attacker who can already read the process's memory (§9) |
| `N5` | Low, **accepted** (2026-12-14) | A release binary carries the source paths of the machine that built it; Store packages are built by CI, so those are the runner's paths |

### The SSD / flash caveat

The three-pass overwrite is honest about a spinning disk and only about a
spinning disk. On flash, what it guarantees is that the data is gone from the
**addresses the file occupied**, not from the **device**: wear levelling, the
over-provisioned pool and the FTL's remapping mean a controller may retain copies
in cells the operating system cannot address, and no user-space program can reach
them. The same is true of NTFS itself — a previous version in a shadow copy, a
resident small file's data in the MFT record, or the journal.

**Full-disk encryption is the mitigation**, and it is the only one: if the volume
was encrypted from the start, a cell the wipe could not reach holds ciphertext.
This is not a defect to be fixed; it is a property of the storage layer, stated
so nobody relies on the wipe for something it cannot do.

### The honest-claims list — what must never be said about this product

This list governs every listing, store page, release note and document.

**Features that do not exist, removed by decision**

* **No duress / decoy password.** Format `0x06` had one; it was removed. There is
  no decoy vault.
* **No destroy / self-destruct password.** Format `0x07` had one; it was removed.
* **No plausible deniability, hidden vault, or "they can't find it."** The vault
  has a fixed filename, a cleartext `AGAMLOCK` magic at offset 0, a fixed-length
  header (§4) and a **cleartext vault name** (`format::off::NAME`, see `M-11`).
* **Not a "dead drop."** The phrase appears nowhere in the codebase. The
  `.agasec` exchange is point-to-point authenticated encryption with the
  sender's public key in the clear — not anonymous, not unobservable, with no
  transport of its own.

**Claims that are currently false in substance**

* **"Nothing sensitive reaches the pagefile" / "all key material is
  memory-locked."** False. **Only the 32-byte session key is `VirtualLock`ed**;
  the subkeys, the unsealed TPM supplement and Argon2id's block array are
  pageable while in use (§6.4). What may be said: *every secret this
  application holds is wiped when it is finished with, and the session key is
  additionally locked out of the pagefile.* Never attach "all" to
  "memory-locked".
* **"Copied passwords are gone after 30 seconds."** Not sayable flat: the
  exclusion formats are best-effort (§6.5), and for those 30 seconds the content
  is readable by any process running as that user. Say "cleared from the
  clipboard after 30 seconds, and marked so that Windows Clipboard History and
  Cloud Clipboard do not keep a copy of it", with the word *best-effort*.
* **"Autosave" or "your work is never lost."** AgamemLock saves on explicit Save,
  and when it locks or ends with nobody to ask (§3, §6.3), and a write that
  cannot land is announced rather than kept (§7.3).
  "Nothing is discarded without telling you" is defensible; "never lost" is
  not.
* **"Atomic backups."** Say "a file AgamemLock replaces is replaced atomically,
  so a failed write leaves the previous one intact" — true of the live vault,
  the full backup and the `.agasec` export (§7.3, §7.4, §7.6). Do not say
  "nothing is ever lost", and do not promise durability on FAT32, which is
  untested (§15).
* **"The throttle protects a stolen vault file."** It does not (§9). **Argon2id
  is the defence against a stolen vault file, and for a backup the recovery code
  before it.** Market the Argon2id cost, never the throttle, in that context.
* **"TPM binding adds a second factor at unlock."** It does not (`T-03`, §5.4).
  It is a *this-PC-only* restriction, which is what the enable dialog says.
* **"Screen-capture protection is always on."** It is on by default for a new
  vault (`N3`) but can be turned off in Settings, an existing vault keeps its
  own value, and it is best-effort, never covers native file pickers, and stops
  no camera (§6.6). "On by default: while the vault is open, AgamemLock asks
  Windows to leave this window out of screenshots, recordings and screen
  sharing; you can turn it off in Settings, and you are told if Windows
  refuses" is defensible; "always on", "screenshot-proof" and "Recall can never
  see your notes" are not. "On by default" is defensible only of new vaults
  (it was not until `N3`, 2026-12-15).
* **"A backup is protected by your password."** Incomplete: a backup takes
  **two** secrets and neither opens it alone (§5.3).
* **Outcomes stated as promises: "only you can open it", "only that contact
  can read it", "your data is safe", "never connects".** The product has not
  been independently audited, and no software can be guaranteed free of
  vulnerabilities. Say what the design is for — "by design, the vault opens
  only with your master password", "is encrypted for that contact alone",
  "contains no network code: it is built not to connect" — and keep the
  no-recovery warnings, which are statements about the design, not promises
  (the Store listing's six descriptions and the interface's six catalogues,
  2026-12-07; `release::no_outcome_is_promised_where_the_design_is_meant`).
  The same goes for deletion: "overwritten and deleted", never "securely
  deleted" (`CLM-01`).
* **A trademark sign after the name, or "a trademark of" its author.** The name is
  not a registered trademark, and nothing claims it is
  (`release::no_trademark_is_claimed_for_agamemlock`). The owner's name check
  before submission found no conflict (`TM-01`, 2026-12-07); that is not a
  legal clearance.

**Platform claims that outrun the evidence**

* **ARM64 must not be described as "tested"** (§15). "ARM64 build available" is
  honest; "ARM64 supported and tested" is not.
* **The Microsoft Store is the only channel for official builds.** Do not
  advertise a direct download: there is none. The plain executables built by CI
  are test builds; anyone may build their own from the source under the GPL. The MSIX requires Windows 10 2004 (10.0.19041) or later.
* **Never promise the emergency decryptor.** `agamemlock-decrypt` is not part
  of the Store package (§11); no listing, user-facing text or privacy text may
  name it or offer it as a recovery path.
* **AgamemLock opens one kind of file by double-click: `.agasec`** (§14).
  Nothing may advertise `.agamemlock` or `.zeldasec` associations, as working or
  as "legacy support". A `.agamemlock` vault or backup is opened from inside the
  application; a `.zeldasec` file was never openable by this product.
* **"Verified TPM behaviour."** No `NCrypt` seal, unseal or delete has run
  against hardware in an automated run (§15). The logic around them — the
  store-name namespace, the ownership predicate, keep-set completeness, the
  sweep's refusals — runs on every pull request.
* **"Reproducible builds."** Not sayable (§13). Say that the dependencies are
  vendored and the toolchain is pinned, which is a different and weaker claim.

---

## 17. Measurements, and where they came from

Each figure is stated with the machine it was measured on, and **none is a
promise.**

**Derivation cost — ~0.6 s per guess** at m = 256 MiB, t = 3, p = 4, release
build, measured on a 4-core Intel Xeon at 2.8 GHz. It prices an offline guess at
*these* parameters; a file written at another cost prices a guess differently.

**The Argon2id working-set wipe — kept on a bound, not a measurement**
(`P-06`, decided 2026-12-06). Option B was conditional on the wipe costing at
most 10 % of one unlock derivation at the default profile, to be measured on
ARM64. The owner closed it on the structure of the two instead, without the
measurement:

* **The derivation** at t = 3 makes three passes over all 262,144 blocks of the
  256 MiB working set. Producing a block reads two blocks (the previous one and
  a reference block), runs the compression function over them and writes the
  result; from the second pass on the result is XORed into the block already
  there (`vendor/argon2-0.5.3/src/lib.rs`, `fill_blocks`). The compression
  function is sixteen applications of a permutation of eight steps, each step
  32 64-bit operations with four multiplications
  (`vendor/argon2-0.5.3/src/block.rs`): **4,096 operations per block per pass**,
  plus the XORs.
* **The wipe** is one pass of plain stores over the same blocks — 128 per block,
  no reads it depends on, no arithmetic (`Argon2Arena::wipe`).

So one wipe pass stands against three passes that each write the same memory,
read at least as much again and compute about 4,000 operations per block on top,
and the owner ruled that this keeps the wipe under the 10 % threshold. The bound
rests on the arithmetic, not on memory traffic alone — counted as transfers
only, as if the compression function were free, one write pass against three
passes of reads and writes would be somewhat above 10 %. The derivation's
~0.6 s on the Xeon above is that arithmetic: three passes over 256 MiB in that
time is about 1.3 GB/s of blocks produced. The single-pass profile the startup
gate also derives at (m = 64 MiB, t = 1) has one Argon2id pass against the one
wipe pass, so its share is higher; it is not an unlock and the threshold was
never set on it.

**Measured once since, on x86-64 (not ARM64), 2026-12-19, commit `7d33087c`** —
the owner's laptop above, release build, two runs: at m = 256 MiB, t = 3, p = 4
the derivation took 411.7 / 412.2 ms and the wipe 19.6 / 19.0 ms, **4.8 / 4.6 %**
— under the 10 % threshold, as the bound argued; at the startup gate's
m = 64 MiB, t = 1, p = 2, 43.5 / 41.4 ms and 4.7 / 4.6 ms, 10.9 / 11.0 %, the
higher share the single pass predicts. One unlock is therefore about 0.41 s on
that laptop, against ~0.6 s on the Xeon above; the startup gate derives at both
profiles, about 0.45 s. ARM64 is still unmeasured.

The instrument stays, `#[ignore]`d:
`crypto::kdf::tests::measure_derivation_memset_cost` prints both profiles and
the wipe's share on whatever machine runs it (optional). No figure from this repository's Linux container is
stated here: a number measured where the product does not ship gets quoted back
as one that was.

**The Licences view — a bound, and an instrument.** A frame lays out and paints
only the rows in view plus one (`ScrollArea::show_rows`; about 25 of several
thousand at the 12 px pitch), so its cost does not depend on the position or on the length of
the notices file — `info_screen::tests::the_licence_view_paints_only_the_rows_in_view`
asserts the row bound on every frame of a Page Down walk from the top to the
end and prints the frame times on whatever machine runs it (median and worst;
`--nocapture`). The frame on Windows, with the GPU painter, is a hand-run
check; no figure from the Linux container is
stated here, for the reason above.

**Save latency — Windows 11, x86-64, NTFS, 2026-10-11.** Release build, best of
three runs per size, `vault::storage`'s `#[ignore]`d `measure_save_latency`:
100 notes (206 KiB) 2.8 ms, 500 notes (1027 KiB) 5.9 ms, 999 notes (2053 KiB)
9.3 ms. Unpackaged, Defender state not recorded, ARM64 not measured. A save is
single-digit milliseconds, scales linearly with vault size, and derives no key.

**Save latency — Windows 11, x86-64, 2026-12-19, commit `7d33087c`.** The
owner's laptop: Intel Core i7-1165G7 (4 cores, 8 threads), NVMe WD PC SN530
512 GB, Defender real-time protection **on**, power scheme Balanced; release
build, unpackaged (`cargo test`), two runs. Best of three per size, serialise +
encrypt / write / total: 100 notes (206 KiB) 0.4–0.5 / 3.3–3.6 / 3.8–4.0 ms;
500 notes (1028 KiB) 1.5–2.0 / 5.5 / 7.0–7.4 ms; 999 notes (2054 KiB) 3.2–3.3 /
7.0 / 10.2–10.4 ms. The same shape as 2026-10-11: the disk's half dominates and
the whole stays near 10 ms at the note limit.

**Content search over a full vault — Linux container, x86-64.** 999 notes of
9999 characters, "Content" checked, optimised build, per frame. Before `OPT-02`,
lowercasing every body on every frame: about 2 ms for ASCII text and 150–185 ms
for Cyrillic (2026-12-01, 2026-12-02). With `ui::note_list::ContentIndex`, whose
per-frame cost is a byte comparison of each body plus the substring search:
about 3 ms for ASCII and 7 ms for Cyrillic (2026-12-02, average of ten frames).
ASCII pays ~1 ms for the comparison that makes the cache impossible to make
stale; ARM64 not measured.

**The test-suite baseline in §15** was measured in a Linux container, debug
profile, and is a count of what passes, not a timing claim.

**The ~590 000 hostile inputs** cited for the bincode advisory (§13) were run in
a Linux container on four threads, debug profile, 12 min 13 s, all passing.

---

## 18. Documentation discipline

Two documents, declared in `docs::ROOT_MARKDOWN` and enforced by the tests in
`src/docs.rs`:

| File | Language | Role |
|---|---|---|
| `README.md` | EN | Entry point: repository map, technology and cryptography inventory (current and historical), Store identity, quick start, licence |
| `ARCHITECTURE.md` | EN | **The** reference for current system behaviour — this file |

Beside the things that use them, and deliberately **not** in `ROOT_MARKDOWN`:
[packaging/PRIVACY.md](packaging/PRIVACY.md) (the Partner Center privacy
statement), [packaging/STORE_LISTING.md](packaging/STORE_LISTING.md) (the Store
listing in six languages) and `packaging/translation-review/` (each translation
beside the English). The owner's working documents — the release record, the
plan of open items, the Store release guide and the hand-run test plan — are
kept outside this repository (decided 2026-12-14, when the source was opened).

**The rules:**

* Where behaviour, structure, formats, UI, dependencies or security properties
  change, `ARCHITECTURE.md` is updated in the same change (the resulting current
  state). `README.md` is updated when the repository map or the technology
  inventory changes.
* **A behaviour fact lives in one document only** — this one. `README.md` may
  name a primitive in its inventory and link to the section here that explains
  it; it does not describe behaviour.
* A finding is resolved by **a fix in the code plus a pin in the tests**, and
  the pin names the finding.
* **No new root `.md` without adding it to `ROOT_MARKDOWN` with a reason.**

---

## Licence

Free software under the GNU General Public License, version 3 only
(GPL-3.0-only). See [LICENSE](LICENSE) and [COPYRIGHT](COPYRIGHT).

© 2026 Roman Ivat. It comes without any warranty (GPL sections 15 and 16).
Under GPL section 7, `COPYRIGHT` withholds the name "AgamemLock" and its logo
from use as a trade name or mark and asks that a modified version be marked as
different. Official builds are published only through the Microsoft Store,
under the same licence (the listing's *Additional license terms*). Third-party
components remain under their own licences (`THIRD-PARTY-NOTICES.txt`), all of
them compatible with GPL-3.0.

Author: Roman Ivat.
