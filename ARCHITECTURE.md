# AgamemLock — how it works

Version `4.0.1`. This page says what a user should know: how the app is built,
how the notes are protected, what the limits are, and what the app does not
protect against. The source code is the full description.

- [What it is](#what-it-is)
- [The whole picture](#the-whole-picture)
- [Limits](#limits)
- [Where the data is](#where-the-data-is)
- [How the vault is encrypted](#how-the-vault-is-encrypted)
- [What happens when you unlock](#what-happens-when-you-unlock)
- [What happens when you save](#what-happens-when-you-save)
- [Backups](#backups)
- [Sending a note](#sending-a-note)
- [TPM protection](#tpm-protection)
- [While the vault is open](#while-the-vault-is-open)
- [What it does not protect against](#what-it-does-not-protect-against)
- [Updates and old files](#updates-and-old-files)
- [Where to look in the source](#where-to-look-in-the-source)
- [Licence](#licence)

## What it is

AgamemLock is an offline encrypted notepad. All notes, contacts, keys and
settings are kept in one encrypted file, the vault. Nothing is sent anywhere:
the program contains no network code, and its Store package does not ask for
internet access.

There is no account, no sync, no reset and no back door. **If you forget the
master password, nobody can open the vault**, the author included.

## The whole picture

```mermaid
flowchart TB
    you(["You and your master password"])

    subgraph pc["Your computer"]
        app["AgamemLock<br>shows and edits the notes<br>while the vault is open"]
        vault[("Vault<br>one encrypted file")]
        win["Windows<br>clipboard, screen capture,<br>TPM if you turn it on"]
    end

    subgraph files["Files saved where you choose"]
        backup["Backup<br>opens with its password<br>and a recovery code"]
        note[".agasec file<br>one note for one contact"]
    end

    other(["Your contact's AgamemLock"])

    you -->|unlock| app
    app <-->|"open, save"| vault
    app -->|"ask for protection"| win
    vault ~~~ backup
    win ~~~ note
    app <-->|"back up, restore"| backup
    app -->|"send a note"| note
    note -->|"you pass it on yourself"| other
```

The app is one program with one window. It reads and writes files on your
computer and asks Windows for a few services. No arrow leads to a server, because
there is none. A backup or an `.agasec` file leaves the computer only if you, or
a program such as a cloud folder, take it from the place where you saved it.

## Limits

| What | Limit |
|---|---|
| Notes in a vault | 999 |
| A note's title | 20 characters, unique in the vault |
| A note's text | 9999 characters, plain text |
| Contacts | 50 |
| Tags | 7, with names of up to 12 characters |

Notes in Chinese, Korean, Arabic, Hebrew, Thai or Hindi are kept whole, but their
letters are shown as boxes. Japanese is shown in the Japanese interface.

## Where the data is

The vault is `vault.agamemlock`, in the app's own folder. *Settings → Vault
folder* copies the path. The same folder can also hold:

| File | What it is |
|---|---|
| `vault.agamemlock.tmp` | A save that was interrupted. The app decides at the next start or unlock which copy is the right one |
| `vault-safety-….agamemlock` | The vault that a restore replaced, still encrypted under its old password |
| `vault-unreadable-….bak` | A copy of a vault file that could not be read |
| `language` | The interface language |

Outside this folder, a counter of failed attempts on a backup is kept in your
Windows registry, encrypted by Windows, and TPM protection creates one key in
the computer's TPM. Backups and `.agasec` files are written only where you
choose.

**Uninstalling the app deletes its folder, the vault included.** Make a backup
first, and turn TPM protection off if it is on: its key is not removed by
uninstalling.

## How the vault is encrypted

```mermaid
flowchart TB
    pw["Master password"] --> argon["Argon2id<br>slow and costly on purpose"]
    salt["Random salt<br>stored in the file"] --> argon
    argon --> master["Main key"]
    master --> mac["Check key"]
    master --> enc["Encryption key"]
    tpm["Secret sealed by the TPM<br>only with TPM protection"] -.-> enc
    mac --> header["Detects a wrong password<br>or a changed file header"]
    enc --> body["Encrypts notes, contacts,<br>identity key and settings"]
```

The app does not store these keys in any file. It makes them again from the
password at every unlock. In a backup, the recovery code is mixed into the main
key, so both secrets are needed there.

- The key is made from the master password with **Argon2id** (256 MiB of memory,
  3 passes), so that every guess is slow and costly.
- The content is encrypted with **XChaCha20-Poly1305**, with a new random nonce
  at every save. A changed or damaged file is refused, not shown wrongly.
- Two things about you in the file are not encrypted: the name you gave the vault,
  and the count of failed attempts with the time of the last one. The technical
  values that are needed to open the file, such as the salt, are readable too.
- The algorithms are well-known public ones, taken from open-source libraries.
  AgamemLock has no encryption algorithm of its own.

A master password has at least 12 characters with an upper-case letter, a
lower-case letter, a digit and a special character, or at least 20 characters of
any kind. No character may stand three times in a row. Only the characters of an
English keyboard are accepted, so that the password can be typed on any computer.

After a wrong password you have to wait before the next try. The wait grows from 2
seconds to 8 hours and survives a restart. This slows down somebody at your
computer. It does not protect a copied file: there, only the strength of the
password counts.

## What happens when you unlock

1. At every start, before any vault is opened, the app checks its encryption
   algorithms against known results. If one of them is wrong, it refuses to work.
2. When you enter the password, the attempt is counted **before** the password is
   checked. Closing the app in the middle does not give a free guess.
3. The keys are made from the password. This takes about a second on a usual
   computer and longer on a weak one.
4. The app checks the file header. A wrong password stops here.
5. If TPM protection is on, the TPM is asked for its part of the key.
6. The content is decrypted into memory and checked, and the count of failed
   attempts is cleared. The app writes no decrypted copy to the disk.

If the password is right but the content is damaged, the app says that the vault
is damaged, and not that the password is wrong.

## What happens when you save

```mermaid
flowchart LR
    a["Encrypt<br>in memory"] --> b["Write a complete<br>new file beside<br>the old one"]
    b --> c["Make Windows put<br>it on the disk"]
    c --> d["Overwrite<br>the old file"]
    d --> e["The new file<br>takes its place"]
```

The app keeps at least one whole copy of the vault on the disk at every step. If
the computer loses power in between, the app finds the whole copy at the next
start or unlock and goes on with it.

Edits to a note are saved when you press Save, and by the app itself before it
locks or when Windows shuts down. If a save fails, for example because the disk
is full, the app says so.

## Backups

A backup is encrypted with **two secrets: its password and a recovery code** of
128 random bits, which is shown once, when the backup is made. Neither opens the
backup without the other, and nobody can replace a lost one. Keep the code apart
from the backup file.

A backup opens on any computer. It is never bound to a TPM.

When you restore a backup, you choose a new master password, and the vault is
encrypted again under it. The vault that was there before is kept as a safety
copy until you delete it.

## Sending a note

```mermaid
sequenceDiagram
    participant A as You
    participant B as Your contact
    A->>B: Your public key
    B->>A: Their public key
    Note over A,B: Compare the fingerprints, for example by phone
    Note over A: The app encrypts one note<br>for this contact and signs it
    A->>B: .agasec file, passed on by you
    Note over B: The app checks that the file<br>is for this vault, within 7 days,<br>signed and not changed
    Note over B: The note is shown and can<br>be added to the vault
```

A vault can have an identity key. Two people exchange their public keys once and
compare the fingerprints over another channel, such as a phone call. The app does
not send to a contact whose fingerprint you have not confirmed. After that a note
can be saved as an `.agasec` file that is encrypted for one contact and signed by
the sender. The keys are X25519 for the encryption and Ed25519 for the signature.

The public keys of the sender and the recipient and the time of sending can be
read in the file by anyone who has it. The title and the text of the note are
encrypted.

**An `.agasec` file can be opened for 7 days**, and a copy of the same file is
refused once it has been accepted. It is for sending, not for storing.

## TPM protection

It is off until you turn it on. It binds the vault to this computer's TPM 2.0 and
to your Windows account, so that a copied vault file does not open elsewhere. It
is not a second factor: on this computer the password alone still opens the vault.

If the TPM is cleared, Windows is installed again or the computer breaks, a bound
vault cannot be opened. Only a backup helps then.

## While the vault is open

- **Automatic lock** after a time you choose, from 1 minute to 8 hours. It counts
  from the unlock and not from the last key press. The vault also locks when you
  lock Windows. A text being edited is saved first.
- **Clipboard:** copied text is cleared after 30 seconds or when the vault locks,
  unless you have copied something else since. Windows is asked to keep it out of
  the clipboard history.
- **Screen capture:** in a new vault Windows is asked to leave the app's window
  out of screenshots, recordings and screen sharing. You can turn this off in
  Settings, and the app tells you if Windows refuses. It cannot stop a camera, and
  it does not cover the Windows dialogs for choosing a file.
- **Memory:** keys and passwords are wiped when they are no longer needed.
- **Panic Wipe** overwrites and deletes the vault and its copies in the app's
  folder after two confirmations. It does not reach files kept elsewhere.

## What it does not protect against

- **Harmful software on your computer.** It can read an open vault or record the
  master password as you type it.
- **Somebody at your computer while the vault is open.**
- **Traces that Windows leaves on the disk.** Text of an open note can reach the
  page file or the hibernation file. Full-disk encryption, such as BitLocker,
  protects against this.
- **Copies on SSDs and USB drives.** Such drives can keep old data after a file
  was overwritten, so a wipe cannot promise that nothing is left.
- **What an input method remembers.** The Windows input for Japanese, Chinese and
  similar languages can remember words typed in a note. It is switched off in
  password fields.
- **Being forced to open the vault.** There is no hidden vault and no second
  password, and the file can be recognised as a vault.
- **A lost password or recovery code.**

AgamemLock has not undergone an independent security audit, and no software can
be guaranteed free of vulnerabilities.

## Updates and old files

Version 4.0.1 opens vaults and backups made by 4.0.0. Sample files written by both
versions are kept in the source and opened by the tests at every change, and later
versions are meant to go on opening them. The other way round is not promised: an
older version may refuse a file written by a newer one. Files made before 4.0 are
not opened.

Whatever you update, keep a backup in another place.

## Where to look in the source

The app is written in Rust. Its window is drawn with the egui library. The code
is in `src/`:

| Folder | What is in it |
|---|---|
| `crypto` | Making keys, encryption, signatures, random numbers, the recovery code |
| `vault` | The vault file: its format, saving, and recovery after an interrupted save |
| `backup` | Backup and restore, `.agasec` files |
| `security` | Password rules, failed attempts, automatic lock, clipboard, screen capture, TPM, Panic Wipe |
| `notes` | Notes, contacts and tags, with their limits |
| `ui` | The windows and everything drawn in them |
| `i18n` | The interface languages |
| `platform` | Folders, the registry and other calls to Windows |

The source of every library is in `vendor/`, and the version of the compiler is
fixed in `rust-toolchain.toml`.

## Licence

Free software under the GNU General Public License, version 3 only
(GPL-3.0-only). See [LICENSE](LICENSE) and [COPYRIGHT](COPYRIGHT).

© 2026 Roman Ivat. It comes without any warranty. The included third-party
components and their licences are listed in
[THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt).
