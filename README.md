# AgamemLock

**Windows 10/11 · x64 and ARM64 · Offline · v4.0.1**

AgamemLock is an offline encrypted notepad for Windows. Your notes stay in one
encrypted file on your own computer. There is no account, no cloud, no sync and
no network code. One note can also be sent to one person as an encrypted file,
without a shared password.

**If you forget the master password, nobody can recover the vault.** Write the
password down, keep it somewhere safe, and keep a backup.

AgamemLock has not undergone an independent security audit, and no software can
be guaranteed free of vulnerabilities.

| Your question | Document |
|---|---|
| How does it protect my notes, what are its limits, and what does it not protect against? | [ARCHITECTURE.md](ARCHITECTURE.md) |
| What does it store, and what leaves my computer? | [Privacy policy](packaging/PRIVACY.md) |
| What may I do with the code, the name and the logo? | [LICENSE](LICENSE) and [COPYRIGHT](COPYRIGHT) |
| Whose work is included? | [THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt) |

---

## What it does

- Up to 999 notes, found by title or by content, sorted with seven coloured tags.
- Backups that open only with **both** their password and a recovery code.
- Sending one note to one contact as a signed, encrypted `.agasec` file. You pass
  the file on yourself.
- Optional binding of the vault to this computer's TPM 2.0.
- Locking itself after a set time, clearing copied text from the clipboard, and
  asking Windows to leave its window out of screenshots and recordings.
- Panic Wipe: deletes the vault and its copies from the app's folder.
- Interface in English, Spanish, Ukrainian, German, Italian and Japanese.

## What it is not

AgamemLock is not a password manager. It has no browser autofill, no
attachments, no two-factor codes and no sync. It does not hide that a vault
exists.

## Getting it

Official builds are published only through the Microsoft Store:
<https://apps.microsoft.com/detail/9N5JRJKPNG9W>. It needs Windows 10 version
2004 or later.

**Uninstalling the app deletes the vault with it.** Make a backup first.
If the app does not start, copy `vault.agamemlock` to another place before you
reinstall. Paste this into File Explorer's address bar to open its folder:

```
%LOCALAPPDATA%\Packages\RomanIvat.AgamemLockOfflineEncryptedNotes_gw837fyddqe5m\LocalState
```

An official package carries this identity:

| Field | Value |
|---|---|
| Store listing name | `AgamemLock – Offline Encrypted Notes` |
| Package name | `RomanIvat.AgamemLockOfflineEncryptedNotes` |
| Publisher | `CN=65A56653-DAD9-481B-A0A7-75B5D60571F1` |
| Publisher display name | `Roman Ivat` |
| Store ID | `9N5JRJKPNG9W` |

---

## Building from source

The compiler version is pinned in `rust-toolchain.toml`, and the source of every
dependency is in `vendor/`, so a build needs no download beyond the compiler.
On Windows:

```
cargo build --release --frozen --bin agamemlock
```

Before a change is proposed:

```
cargo fmt --check
cargo clippy --all-targets --frozen -- -D warnings
cargo test --frozen --bin agamemlock
```

A build of your own keeps its vault in `%APPDATA%\AgamemLock`, apart from the
vault of the Store app.

## Reporting a security vulnerability

Write to **ivatroman@protonmail.com** with the subject
`[AgamemLock Security] Brief description`, and please do not open a public issue
for it. Include the steps to reproduce and what an attacker would gain. There is
no bug bounty.

## Contributing

Issues are welcome. Pull requests are reviewed case by case. A contribution is
accepted under GPL-3.0-only, like the rest of the code, and each commit must be
signed off (`git commit -s`, the
[Developer Certificate of Origin](https://developercertificate.org/)).

---

## Licence

Free software under the GNU General Public License, version 3 only
(GPL-3.0-only). See [LICENSE](LICENSE) and [COPYRIGHT](COPYRIGHT).

© 2026 Roman Ivat. You may use, study, share and modify AgamemLock under the
terms of the GPL. It comes **without any warranty** (GPL sections 15 and 16).

**Name and logo.** The logo (`Logo_Agam.png`) and the icons (`assets/icons/`)
were created by Roman Ivat for AgamemLock with the help of AI. They are the
app's distinctive mark. `COPYRIGHT` adds two terms under section 7 of the GPL:
the name "AgamemLock", the logo and the icons are not licensed for use as a
trade name or mark, and a modified version must be marked as different and must
not be presented as AgamemLock. A fork is welcome under its own name.

**Third-party components** remain under their own licences, all of them
compatible with GPL-3.0. `THIRD-PARTY-NOTICES.txt` names every crate and font in
the program with its copyright and licence text. It is generated from the
sources, and the app shows it under *About → Licences*. The bundled IBM Plex
fonts, and AgamemLock Sans JP, which is a renamed subset of IBM Plex Sans JP, are
under the SIL Open Font License 1.1 (`assets/fonts/OFL.txt`).

*Windows* and *Microsoft Store* are trademarks of Microsoft Corporation.
AgamemLock is not affiliated with Microsoft.
