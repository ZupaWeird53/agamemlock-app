# AgamemLock — how it works, in short

Version `4.0.1`. This page says what a user should know: how the notes are
protected, what the limits are, and what the app does not protect against. The
source code is the full description.

## What it is

AgamemLock is an offline encrypted notepad. All notes, contacts, keys and
settings are kept in one encrypted file, the vault. Nothing is sent anywhere:
the program contains no network code, and its Store package does not ask for
internet access.

There is no account, no sync, no reset and no back door. **If you forget the
master password, nobody can open the vault**, the author included.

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

- The key is made from the master password with **Argon2id** (256 MiB of memory,
  3 passes), so that every guess is slow and costly.
- The content is encrypted with **XChaCha20-Poly1305**, with a new random nonce
  at every save. A changed or damaged file is refused, not shown wrongly.
- Two things in the file are not encrypted: the name you gave the vault, and the
  count of failed attempts with the time of the last one.
- When a new version of the file is saved, it is written completely beside the
  old one before it takes its place, so an interrupted save leaves a whole copy.

A master password has at least 12 characters with an upper-case letter, a
lower-case letter, a digit and a special character, or at least 20 characters of
any kind. No character may stand three times in a row. Only the characters of an
English keyboard are accepted, so that the password can be typed on any computer.

After a wrong password you have to wait before the next try. The wait grows from 2
seconds to 8 hours and survives a restart. This slows down somebody at your
computer. It does not protect a copied file: there, only the strength of the
password counts.

## Backups

A backup is encrypted with **two secrets: its password and a recovery code** of
128 random bits, which is shown once, when the backup is made. Neither opens the
backup without the other, and nobody can replace a lost one. Keep the code apart
from the backup file.

A backup opens on any computer. It is never bound to a TPM.

## Sending a note

Each vault has an identity key. Two people exchange their public keys once and
compare the fingerprints over another channel, such as a phone call. After that a
note can be saved as an `.agasec` file that is encrypted for one contact and
signed by the sender. The sender's public key can be read in the file.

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

## Licence

Free software under the GNU General Public License, version 3 only
(GPL-3.0-only). See [LICENSE](LICENSE) and [COPYRIGHT](COPYRIGHT).

© 2026 Roman Ivat. It comes without any warranty. The included third-party
components and their licences are listed in
[THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt).
