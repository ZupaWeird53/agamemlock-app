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
