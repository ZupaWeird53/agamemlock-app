# Translation review — Deutsch

This file is the Deutsch interface and Store listing laid out for a reviewer:
below the marker, every catalogue key with the English beside it, then the
listing field by field. That part is generated from `src/i18n/de.rs` and
`packaging/STORE_LISTING.md` and checked against them on every test run
(`release::the_translation_review_files_are_current`); these notes above it
are kept as written. `I18N-02` stays open until a native speaker has read it.

## Review

**2026-12-22, catalogue — two new keys, `lock_title_not_saved` and `lock_file_window_open`.** What the lock screen says when a lock saved the text being edited but could not use its new title (`BUG-35`), and when the vault locked with one of Windows' file windows still open (`SEC-03`). Machine-checked for meaning against the English; terminology from this catalogue; part of the native-speaker review (`I18N-02`).

**2026-12-21, catalogue — two new keys, `window_failed` and `core_destination_is_vault`.** The message box shown when the application's window cannot be created (`BUG-21`), and the refusal to save a backup or an exchange file over the vault in use (`BUG-22`). Machine-checked for meaning against the English; terminology from this catalogue; part of the native-speaker review (`I18N-02`).

**2026-12-15, catalogue and Store listing — screen-capture protection on by default (`N3`, owner's decision of that date).** A new vault now starts with screen-capture protection on, and it can be turned off in Settings; every text that said it was off by default now says so. Changed in the catalogue: `wiki_4_9_text` (the Features wiki's Screenshot prevention line). English: "Off by default; when on, captures leave this window out." → "On by default, can be turned off in Settings; left out of captures." Before: «Standardmäßig aus; wenn an, fehlt das Fenster in Aufnahmen.» After: «Standardmäßig an; in Einstellungen abschaltbar. Fehlt in Aufnahmen.» «Fehlt in Aufnahmen» keeps the fact under the row's own label («Aufnahmeschutz»); «fehlt das Fenster in Aufnahmen» did not fit one row beside the new default and the Settings clause. Changed in the Store listing: the description's screen-capture bullet — now on by default, AgamemLock *asks* Windows to leave its window out (design wording, as the clipboard bullet already said it), and it can be turned off in Settings; the camera and remote-desktop / virtual-machine limits are kept word for word: «Blockieren von Bildschirmaufnahmen, standardmäßig aktiviert: … bittet AgamemLock Windows, sein Fenster bei Screenshots, Bildschirmaufzeichnungen und Bildschirmfreigabe auszulassen. Sie können es in den Einstellungen ausschalten. …»; and the product feature: «Blockieren von Bildschirmaufnahmen, solange der Tresor geöffnet ist: standardmäßig aktiviert, in den Einstellungen abschaltbar». No other key changed. Fits measured (`window::tests::every_shipped_language_fits_every_slot`, every Wiki line one row in all six languages); the listing limits by `release::the_store_listing_fits_the_fields_it_is_pasted_into`. Machine-checked for meaning; part of the native-speaker review (`I18N-02`).

**2026-12-08, Store listing — two disclaimers in the description (`DIS-01`, owner's decision (a)).** A new paragraph after the "not audited" one: the app is free and provided without support or any obligation to update it, and the user is responsible for the lawfulness of encryption software where they are. The English is the approved wording of the 2026-12-07 terms (sections 8 and 12), word for word; the translation uses this listing's own words for the app and the author. Machine-checked for meaning; part of the native-speaker review (`I18N-02`).

**2026-12-08, catalogue — Get takes only `.agasec` (`IMP-01`).** The single-note `.agamemlock` import is gone, and with it 14 keys (the Import note window, its busy and wait lines, its status lines and two core messages). One new key, `status_get_vault_file`: the status line when a vault-format file is picked in Get. English: "This is a vault file, not an .agasec exchange file. To open a backup, use Restore vault." Translation: «Das ist eine Tresordatei, keine .agasec-Austauschdatei. Eine Sicherung öffnet „Tresor wiederherstellen“.» `wiki_3_2_text` (the Features wiki's Get line) no longer names an `.agamemlock` note export: English "Opens an .agasec exchange file.", translation «Öffnet eine .agasec-Austauschdatei.» Terms from this catalogue (`settings_restore`, `core_exchange_too_large`). Machine-checked for meaning; part of the native-speaker review (`I18N-02`).

**2026-12-08, catalogue — design, not outcome, in `wiki_3_1_text` (`CLM-02`).** The Features wiki's Send line said who alone can open an exchange file; like `about_5_text` on 2026-12-07, it now says what the file is encrypted for. English: "Writes the note to a file only one contact can open." → "Writes the note to a file encrypted for one contact." Before: «Schreibt die Notiz in eine Datei, die nur ein Kontakt öffnet.» After: «Schreibt die Notiz in eine Datei, verschlüsselt für einen Kontakt.» Machine-checked for meaning; part of the native-speaker review (`I18N-02`).

**2026-12-07, catalogue — one new key, `selftest_failed`.** The message box a failed startup self-test now shows before the process exits (until then the window vanished without a word). Machine-checked for meaning against the English; terminology from this catalogue (vault, Microsoft Store); part of the native-speaker review.

**2026-12-07, catalogue — button names without "Secure" (owner's decision).** `send_title` ("Send Note"), `safety_secure_delete` ("Delete") and `leftovers_delete_all` ("Delete All") dropped the word for "securely"; each translation now uses this catalogue's own words for "send", "note" and "delete" (`send_button`, `delete_button`), so the same action has the same name everywhere. Fits measured; part of the native-speaker review.

**2026-12-07, catalogue — design, not outcome, in three strings.** On the same instructions, and against the new English: `about_5_text` says an `.agasec` note is encrypted for the contact's key alone (was: opened only with their key); `recovery_code_intro` says the backup is encrypted with its password and this code (was: opens only with them), keeping disclaimer 1's "not even the author"; `status_safety_deleted` says the safety copy was overwritten and deleted (was: securely deleted — on SSD/NVMe the overwrite cannot reach the drive's own older copies, as `CLM-01` already says for notes). Machine-checked for meaning; fits measured by the fit tests; part of the native-speaker review.

**2026-12-07, Store listing — honest claims, user responsibility and copyright only.** On the owner's instructions of that date (pre-release audit), and against the English: (1) sentences that stated who can open a vault, a backup or an `.agasec` file as an outcome now state it as design ("by design", "is encrypted for that contact alone", "is encrypted so that opening it needs both"), and "never connects to the internet" became "is built not to connect"; (2) every description gained the user-responsibility paragraph (the publisher has no access to notes, passwords or keys; a forgotten master password or a lost backup password or recovery code is unrecoverable by anyone, the publisher included; the device and the Windows account are the user's to keep secure), checked in every language by `release::every_description_states_the_users_responsibility`; (3) the copyright field is the copyright line only — the English Windows trademark legend was removed. "Publisher" is rendered as the word the Microsoft Store itself uses for the listing's publisher in this language. These sentences are machine-checked for meaning only and are part of the native-speaker review (`I18N-02`). The security and legal sentences are now checked against `packaging/PRIVACY.md` and the Microsoft Store Standard Application License Terms (`LIC-03`, decision (a)): the product's own end-user terms were withdrawn.

**2026-12-06, fidelity review against the English (outcome 9).** This pass is mandatory before the first submission; under decision `D8`, the native-speaker review follows after it.

Scope: every key in `src/i18n/de.rs`, 625 strings and 3 plurals, and every field of the listing in `packaging/STORE_LISTING.md`. Each was checked against the English source, without relying on the earlier verdicts below, for:

- the exact meaning, with nothing added and nothing dropped;
- identical negations, numbers and limits;
- security and legal sentences that agreed with the end-user terms then in force (since withdrawn, see above) and `packaging/PRIVACY.md`;
- the glossary;
- complete, natural sentences.

Every changed string was then measured by the fit tests:

- `window::tests::every_shipped_language_fits_every_slot`;
- `main_window::tests::every_status_message_fits_one_line`;
- `note_list::tests`.

A string whose correct form does not fit was put back and is listed under *Slot conflicts*. Its meaning was not shortened away, and no layout was changed.

Verdict: Accurate, but the most telegraphic of the five: infinitive lists and noun fragments where the English has sentences. Every one that fits is now a sentence; seven do not fit and are listed as conflicts.

### Changed in the catalogue (2026-12-06)

| Key | Before | After | Why |
|---|---|---|---|
| `create_name_hint` | Name (a–z, A–Z, 0–9, Bindestrich) | Tresorname (a–z, A–Z, 0–9, Bindestrich) | Dropped 'vault'. |
| `create_name_invalid` | Name: nur a–z, A–Z, 0–9, Bindestrich (max. 20) | Tresorname: nur a–z, A–Z, 0–9, Bindestrich (max. 20 Zeichen) | Dropped 'vault' and 'characters'. |
| `recovery_code_title` | Wiederherstellungscode | Wiederherstellungscode der Sicherung | Dropped 'backup'. |
| `tag_names_instruction` | Je bis zu {max} Zeichen, alle verschieden; leer = Standardname. | Je bis zu {max} Zeichen, alle verschieden; leer heißt Standardname. | 'leer = Standardname' was a formula, not a sentence. |
| `name_give` | Geben Sie ihm einen Namen (a–z, A–Z, 0–9, Bindestrich, max. 20): | Geben Sie ihm einen Namen (a–z, A–Z, 0–9, Bindestrich, max. 20 Zeichen): | Dropped 'characters'. |
| `backup_created_notice` | Sicherung erstellt. Sie und ältere öffnen sich je mit eigenem Passwort und Code. | Sicherung erstellt. Sie und ältere Sicherungen öffnen sich je mit eigenem Passwort und Code. | 'ältere' alone was clipped. |
| `note_deleted_notice` | Notiz gelöscht. Auf SSD/NVMe ist Löschen nur mit Laufwerkverschlüsselung sicher (BitLocker). | Notiz gelöscht. Auf SSD/NVMe garantiert nur Vollverschlüsselung (BitLocker) das Löschen. | 'sicher' weakened 'guaranteed' and 'full-disk' was dropped; 'Vollverschlüsselung' is the German term for full-disk encryption. |
| `status_unchargeable` | Tresordatei nicht beschreibbar, Versuch wird nicht erfasst. Zugriff beheben, erneut versuchen. | Tresordatei nicht beschreibbar, Versuch nicht erfasst. Zugriff beheben und erneut versuchen. | Clipped instruction (the same issue as the Ukrainian example). |
| `status_unsaved_before_backup` | Ungespeichert: Erst mit Ctrl+S speichern, sonst fehlen die Änderungen in der Sicherung. | Ungespeicherte Änderungen: Erst mit Ctrl+S speichern, sonst fehlen sie in der Sicherung. | 'Ungespeichert:' was clipped. |
| `name_invalid` | a–z, A–Z, 0–9 oder Bindestrich, max. 20. | Erlaubt: a–z, A–Z, 0–9 oder Bindestrich, max. 20 Zeichen. | Dropped 'Use' and 'characters'. |
| `status_unsaved_quit` | Ungespeichert. Ctrl+S speichert, erneut Ctrl+Q beendet und verwirft die Änderungen. | Ungespeicherte Änderungen. Ctrl+S speichert, erneut Ctrl+Q beendet und verwirft sie. | 'Ungespeichert.' was clipped. |
| `save_the_code_first` | Bewahren Sie zuerst den Code auf und setzen Sie das Häkchen. | Bewahren Sie zuerst den Wiederherstellungscode auf und setzen Sie das Häkchen. | Dropped 'recovery'. |
| `recovery_code_copied` | Code kopiert. Zwischenablage wird in 30 s geleert. | Wiederherstellungscode kopiert. Zwischenablage wird in 30 s geleert. | Dropped 'recovery'. |
| `recovery_code_not_copied` | Code konnte nicht kopiert werden. Notieren Sie ihn. | Code konnte nicht kopiert werden. Notieren Sie ihn stattdessen. | Dropped 'instead'. |
| `send_not_verified_warning` | ⚠ Fingerabdruck des Kontakts nicht geprüft.⏎Vor dem Senden unter Identität → Kontakte prüfen. | ⚠ Fingerabdruck des gewählten Kontakts nicht geprüft.⏎Vor dem Senden unter Identität → Kontakte prüfen. | Dropped 'Selected'. |
| `exchange_file_filter` | AgamemLock Secure Exchange | AgamemLock – sicherer Austausch | Left in English; the file-type name is user-visible in the save dialog. |
| `help_features` | Funktionen | Funktionsübersicht | 'Funktionen' dropped 'Wiki' (an overview page, not the features themselves). |
| `note_edit` | Bearb. | Ändern | Clipped 'Bearb.'; 'Ändern' says Edit in full and fits. |
| `wiki_1_4_label` | [Bearb.] / [Speich.] | [Ändern] / [Speich.] | Follows note_edit. 'Speich.' stays clipped: see slot conflicts. |
| `wiki_2_2_text` | Öffnet die Notiz zum Ändern; ein Speichern schreibt alles. | Öffnet die Notiz zum Ändern; ein Speichern schreibt Titel und Text. | 'alles' replaced 'title and text'. |
| `wiki_2_5_text` | Vor dem Verlassen: speichern oder verwerfen. | Vor dem Verlassen: speichern oder verwerfen? | The question mark carries that the app asks; 'edited' still implied by the label. |
| `wiki_3_3_text` | Ihr öffentlicher Schlüssel; [Kopieren] kopiert ihn. | Ihr öffentlicher Schlüssel zum Teilen; [Kopieren] kopiert ihn. | Dropped 'to share'. |
| `wiki_4_5_label` | Wiederherstellen | Tresor wiederherstellen | Should match the Settings button (settings_restore). |
| `wiki_6_title` | Statusleiste und immer aktiv | Statusleiste und dauerhaft Aktives | 'immer aktiv' had no noun. |
| `wiki_6_3_text` | 30 Sekunden nach dem Kopieren oder beim Sperren. | 30 Sekunden nach dem Kopieren oder sofort beim Sperren. | Dropped 'at once'. |
| `wiki_6_5_label` | Wartezeit bei Fehlern | Wartezeit nach falschem Passwort | 'bei Fehlern' did not say which error. |
| `about_1_text` | Ein verschlüsselter Notizblock: Ihre Notizen in einer verschlüsselten Datei auf diesem Computer. Ohne Master-Passwort kann sie niemand wiederherstellen – weder Sie noch der Autor. | Ein verschlüsselter Notizblock: Ihre Notizen in einer verschlüsselten Datei auf diesem Computer. Vergessen Sie das Master-Passwort, kann sie niemand wiederherstellen – weder Sie noch der Autor. | 'Ohne Master-Passwort' (without) is not 'forget'. |
| `about_3_text` | Argon2id (256 MiB/Versuch), XChaCha20-Poly1305. Sicherung: eigenes Passwort und Wiederherstellungscode; keins öffnet allein. | Argon2id (256 MiB pro Versuch) und XChaCha20-Poly1305. Eine Sicherung braucht ein eigenes Passwort und einen Wiederherstellungscode; keins öffnet sie allein. | Telegraphic note style. |
| `about_4_text` | Optional; bindet den Tresor an das TPM 2.0 dieses PCs. Begrenzt, wo er sich öffnet; kein zweiter Faktor. | Optional; bindet den Tresor an das TPM 2.0 dieses PCs. Das begrenzt, wo er sich öffnet, und ist kein zweiter Faktor. | Telegraphic note style. |
| `core_exchange_replay_window` | Zeitstempel außerhalb des Wiederholungsfensters von ±7 Tagen | Zeitstempel der Nachricht außerhalb des Wiederholungsschutzfensters von ±7 Tagen | Dropped 'message'; 'Wiederholungsfenster' read as a window for repeating. |

### Changed in the Store listing (2026-12-06)

| Field | Before | After | Why |
|---|---|---|---|
| Description | Kopierter Text wird aus dem Zwischenablageverlauf herausgehalten und nach 30 Sekunden oder beim Sperren des Tresors gelöscht. | AgamemLock bittet Windows, kopierten Text aus dem Zwischenablageverlauf herauszuhalten, und löscht ihn nach 30 Sekunden oder beim Sperren des Tresors. | Same correction as English. |

### Changed in the catalogue (2026-12-07, owner's decisions)

Roman's decisions of 2026-12-07 (`WARN-01` (б), `WARN-02` (б), `CLM-01` (б), `I18N-04` (в) for the status line, disclaimers 1, 3 and 5). Every new or changed string was translated from the new English, checked for the same meaning and measured by the fit tests named above, and fits in full; nothing was shortened away.

| Key | Before | After | Why |
|---|---|---|---|
| `create_warning` | ⚠ Ihr Passwort ist NICHT wiederherstellbar. Notieren Sie es an einem sicheren Ort. | ⚠ Ihr Passwort ist NICHT wiederherstellbar. Notieren Sie es an einem sicheren Ort. Ohne das Passwort kann niemand, auch nicht der Autor, den Tresor öffnen. | `WARN-02` (б): the English adds «Nobody, not even the author, can open the vault without it.» |
| `create_understand` | Verstanden. Ich habe mein Passwort notiert. | Ich verstehe, dass niemand, auch nicht der Autor, den Tresor ohne Master-Passwort wiederherstellen kann. | Disclaimer 1: the existing acknowledgement box now says «I understand that nobody, not even the author, can recover this vault without the master password.» (owner's choice of 2026-12-07: reword the box rather than add a second one, which the create screen has no room for). |
| `status_outdated_contacts` | ⚠ Einige Kontakte haben ein veraltetes Schlüsselformat. Neu hinzufügen: Identität → Kontakte. | ⚠ Veraltete Kontaktschlüssel: Fügen Sie die Kontakte unter Identität → Kontakte neu hinzu. | `I18N-04` (в): the English was shortened so the full translation fits the status line, then re-translated. The full sentence now fits: the former slot conflict is closed. |
| `change_pw_warning` | ⚠ Das neue Passwort ist nicht wiederherstellbar. Notieren Sie es sicher. | ⚠ Das neue Passwort ist nicht wiederherstellbar; notieren Sie es an einem sicheren Ort. Ohne es öffnet niemand den Tresor, auch nicht der Autor. | `WARN-02` (б): the English adds «Nobody, not even the author, can open the vault without it.» «an einem sicheren Ort» is restored: the warning now wraps to a second line like the English, which closes the former slot conflict. |
| `recovery_code_intro` | Die Sicherung öffnet sich nur mit ihrem Passwort und diesem Code. Geht eines verloren, kann niemand sie öffnen – auch wir nicht. | Die Sicherung öffnet sich nur mit ihrem Passwort und diesem Code. Geht eines verloren, kann niemand sie öffnen – auch nicht der Autor. | `WARN-02` (б): «us» → «the author»; the terms name one individual author. |
| `backup_uninstall_warning` | — | Beim Deinstallieren von AgamemLock wird der Tresor gelöscht; er sollte daher nicht die einzige Kopie unersetzlicher Daten sein: Bewahren Sie eine Sicherung an einem anderen Ort auf. | New key. `WARN-01` (б) and disclaimer 3, on the recovery-code step of *Back up vault* (owner's choice of 2026-12-07: `backup_intro` could not take it without moving its window). |
| `backup_created_notice` | Sicherung erstellt. Sie und ältere Sicherungen öffnen sich je mit eigenem Passwort und Code. | Sicherung erstellt. Sie und ältere öffnen sich je mit eigenem Passwort und Code. | `I18N-04` (в): the English was shortened so the full translation fits the status line, then re-translated. |
| `note_deleted_notice` | Notiz gelöscht. Auf SSD/NVMe garantiert nur Vollverschlüsselung (BitLocker) das Löschen. | Notiz gelöscht. Auf SSD/NVMe hält nur Vollverschlüsselung alte Kopien unlesbar. | `CLM-01` (б): no «guaranteed»; full-disk encryption keeps old copies unreadable rather than erasing them. «(BitLocker)» dropped by the owner's choice of 2026-12-07, so every language fits in full. |
| `save_session_incomplete` | Speichern fehlgeschlagen: Tresorsitzung unvollständig. Sperren, entsperren, erneut versuchen. | Nicht gespeichert: Tresorsitzung ist unvollständig. Sperren, entsperren und erneut versuchen. | `I18N-04` (в): the English was shortened so the full translation fits the status line, then re-translated. «Sperren, entsperren und erneut versuchen» is a complete instruction now: the former slot conflict is closed. |
| `tpm_state_unreadable` | Tresordatei unlesbar, TPM-Zustand unbekannt, nicht angenommen: {error}. Sperren, entsperren. | Tresordatei unlesbar; TPM-Zustand unbekannt, nicht vermutet: {error}. Sperren und entsperren Sie. | `I18N-04` (в): the English was shortened so the full translation fits the status line, then re-translated. «Sperren und entsperren Sie.» now fits: the former slot conflict is closed. «nicht vermutet» is closer to «not assumed» than «nicht angenommen». |
| `send_outdated_key` | Nicht gesendet: veraltetes Schlüsselformat. Kontakt neu hinzufügen: Identität → Kontakte. | Nicht gesendet: Schlüssel veraltet. Fügen Sie den Kontakt unter Identität → Kontakte neu hinzu. | `I18N-04` (в): the English was shortened so the full translation fits the status line, then re-translated. |
| `wiki_3_note` | — | AgamemLock versendet nie Dateien; Sie geben sie selbst weiter und prüfen jeden Kontakt. | New key. Disclaimer 5, in the Wiki's Exchange section as an unlabelled row (owner's choice of 2026-12-07; the section gap went from 3 to 2 px so the page keeps its sections). |
| `err_backup_job_out_status` | Ein anderer Vorgang läuft noch. Warten Sie sein Ende ab, dann sichern Sie. | Ein anderer Vorgang läuft. Sichern Sie den Tresor, wenn er beendet ist. | `I18N-04` (в): the English «Another operation is still running. Wait for it to finish, then …» became «Another operation is running. When it finishes, …», so every language fits in full; re-translated. «wenn er beendet ist» restores the «when it finishes» that «Warten Sie, dann …» dropped: the former slot conflict is closed. |
| `err_change_password_job_out_status` | Ein anderer Vorgang läuft noch. Warten Sie, dann ändern Sie das Master-Passwort. | Ein anderer Vorgang läuft. Ändern Sie das Master-Passwort, wenn er beendet ist. | As above. |
| `err_enable_tpm_job_out_status` | Ein anderer Vorgang läuft noch. Warten Sie, dann aktivieren Sie den TPM-Schutz. | Ein anderer Vorgang läuft. Aktivieren Sie den TPM-Schutz, wenn er beendet ist. | As above. |
| `err_disable_tpm_job_out_status` | Ein anderer Vorgang läuft noch. Warten Sie, dann deaktivieren Sie den TPM-Schutz. | Ein anderer Vorgang läuft. Deaktivieren Sie den TPM-Schutz, wenn er beendet ist. | As above. |
| `err_enable_capture_job_out_status` | Ein anderer Vorgang läuft noch. Warten Sie, dann blockieren Sie Bildschirmaufnahmen. | Ein anderer Vorgang läuft. Blockieren Sie Bildschirmaufnahmen, wenn er beendet ist. | As above. |
| `err_disable_capture_job_out_status` | Ein anderer Vorgang läuft noch. Warten Sie, dann lassen Sie Bildschirmaufnahmen zu. | Ein anderer Vorgang läuft. Lassen Sie Bildschirmaufnahmen zu, wenn er beendet ist. | As above. |

### Changed in the Store listing (2026-12-07)

| Field | Before | After | Why |
|---|---|---|---|
| Description | — | AgamemLock wurde keinem unabhängigen Sicherheitsaudit unterzogen, und bei keiner Software lässt sich garantieren, dass sie frei von Schwachstellen ist. | Disclaimer 2: new paragraph after «What it is not», the English «AgamemLock has not undergone an independent security audit, and no software can be guaranteed free of vulnerabilities.» The same sentence is in the warranty section of the terms. |

### Slot conflicts (reported, not shortened)

- `note_save, wiki_1_4_label`: «Speich.» stays clipped. Decided on 2026-12-07 as `I18N-04` (а): the abbreviation with a full stop is the usual form for a header button, and a wider button would move the header in every language.
- `restore_new_pw_intro`: «Das Passwort, mit dem dieses Gerät den Tresor öffnet.» has no verb. The sentence with «Legen Sie fest» takes two lines. Not covered by the decision of 2026-12-07, which ruled on the status line and the header buttons only; left for the native-speaker review (`I18N-02`).

Closed on 2026-12-07 by `I18N-04` (в) and `WARN-02` (б): `status_outdated_contacts`, `save_session_incomplete`, the six `err_*_job_out_status`, `tpm_state_unreadable` and `change_pw_warning` (see the table above).

### Checked and kept

- `autolock_countdown_*` «Sperre:» and the plural «Restdateien» drop «auto» / «vault» where the screen gives the context.
- `create_understand` «notiert» for «saved»: writing it down is the intended way to save it.

### Still for a native speaker (`I18N-02`, after the first submission)

- Every conflict above: the status line and the header buttons cannot carry the full German forms.
- `wiki_6_title` «Statusleiste und dauerhaft Aktives».
- `note_deleted_notice` «Vollverschlüsselung» for full-disk encryption.
- `exchange_file_filter` «AgamemLock – sicherer Austausch» (file-type name in the save dialog).

**2026-12-06, independent review.** A reviewer with no part in the
translation (a fresh agent) read every key and the listing against the
register and glossary in `src/i18n/de.rs`, for correctness, natural
phrasing, glossary consistency, plural forms and placeholders, and for every
security or honest-claims sentence keeping the English meaning exactly. The
fixes were applied and the fit, completeness, placeholder and glyph tests run
again (`window::tests::every_shipped_language_fits_every_slot`,
`main_window::tests::every_status_message_fits_one_line`,
`note_list::tests::header_labels_paint_inside_their_buttons_in_every_state`,
`i18n::tests`): all pass.

Verdict: High quality: Sie register, glossary and plurals consistent, das TPM neuter; two security sentences could be misread and one dropped a fact — fixed below.

### Changed in the catalogue

Every string of this language changed in this review pass (against commit
`82529f91`, Part 2 of the release work), with the reason. Strings that grew
were measured by the fit tests.

| Key | Before | After | Why |
|---|---|---|---|
| `wipe_name` | Löschen | Notlöschung | the flame's accessible name read like the ordinary Delete |
| `tpm_unrecoverable_warning` | ⚠  Deaktivieren Sie TPM, bevor Sie den Tresor auf einen anderen Rechner verschieben, Windows neu installieren oder deinstallieren. Geht der TPM-Schlüssel verloren, ist der Tresor nicht wiederherstellbar. | ⚠  Deaktivieren Sie den TPM-Schutz, bevor Sie den Tresor auf einen anderen Rechner verschieben, Windows neu installieren oder die App deinstallieren. Geht der TPM-Schlüssel verloren, ist der Tresor nicht wiederherstellbar. | "deinstallieren" attached to Windows; "Deaktivieren Sie TPM" read like switching the chip off |
| `wipe_not_copies` | ⚠  Anderswo gespeicherte Kopien (anderer Ordner, USB-Stick, Cloud) werden NICHT erreicht. | ⚠  Anderswo gespeicherte Kopien (anderer Ordner, USB-Stick, Cloud) sind NICHT betroffen. | more natural, same meaning |
| `safety_complete` | ⚠  Es ist ein vollständiger verschlüsselter Tresor, der sich mit dem alten Passwort öffnet – auch mit einem gerade geänderten. | ⚠  Es ist ein vollständiger verschlüsselter Tresor, der sich mit dem alten Passwort öffnet – auch wenn Sie es gerade geändert haben. | could read as "also with the just-changed (new) password" — the opposite |
| `safety_keep_until` | Bewahren Sie ihn auf, bis der wiederhergestellte Tresor sich öffnet und das Erwartete enthält, und löschen Sie ihn dann. | Bewahren Sie ihn auf, bis Sie geprüft haben, dass der wiederhergestellte Tresor sich öffnet und das Erwartete enthält, und löschen Sie ihn dann. | "until you have confirmed" was dropped |
| `note_deleted_notice` | Notiz gelöscht. Auf SSD/NVMe ist Löschen nur mit Festplattenverschlüsselung sicher (BitLocker). | Notiz gelöscht. Auf SSD/NVMe ist Löschen nur mit Laufwerkverschlüsselung sicher (BitLocker). | Windows' own term (BitLocker-Laufwerkverschlüsselung) |
| `tpm_state_on_unchanged` | TPM-Schutz ist an: Dieser Tresor ist an diesen PC gebunden. Nichts geändert. | TPM-Schutz ist an: Dieser Tresor ist an diesen PC gebunden. Unverändert. | says exactly "not changed" |
| `tpm_state_off_unchanged` | TPM-Schutz ist aus: Dieser Tresor ist nicht an diesen PC gebunden. Nichts geändert. | TPM-Schutz ist aus: Dieser Tresor ist nicht an diesen PC gebunden. Unverändert. | same |
| `status_vault_named` | Tresor „{name}“ benannt | Tresorname: „{name}“ | awkward phrasing |
| `save_the_code_first` | Sichern Sie zuerst den Code und setzen Sie das Häkchen. | Bewahren Sie zuerst den Code auf und setzen Sie das Häkchen. | glossary: «sichern» means back up |
| `id_contact_name_hint` | Kontaktname… | Kontaktname (a–z, A–Z, 0–9) | `I18N-03`: the hint names the characters the field accepts |
| `id_their_key_label` | Dessen öffentlicher Schlüssel (agamem1…): | Schlüssel des Kontakts (agamem1…): | "Dessen" had nothing to refer to |
| `lock_job_incomplete` | Der Tresor wurde gesperrt. Der erwartete Vorgang wurde nicht abgeschlossen. | Der Tresor wurde gesperrt. Der laufende Vorgang wurde nicht abgeschlossen. | "erwartete" read as "anticipated" |
| `lock_job_incomplete_why` | Der Tresor wurde gesperrt. Der erwartete Vorgang wurde nicht abgeschlossen: {reason} | Der Tresor wurde gesperrt. Der laufende Vorgang wurde nicht abgeschlossen: {reason} | same |
| `wiki_1_4_label` | [Bearbeiten] / [Speichern] | [Bearb.] / [Speich.] | shows the header buttons as they are painted (`help_names_the_header_buttons_as_they_are_painted`) |
| `wiki_2_2_text` | Öffnet die Notiz zum Ändern; ein Speichern sichert alles. | Öffnet die Notiz zum Ändern; ein Speichern schreibt alles. | glossary: «sichern» means back up |
| `wiki_3_5_text` | Ein Name und dessen agamem1…-Schlüssel. | Ein Name und der agamem1…-Schlüssel. | "dessen" referred to the name |
| `wiki_5_1_text` | 12+ mit A-Z, a-z, 0-9 und Symbol, oder 20+ beliebige. | 12+ mit A-Z, a-z, 0-9 und Symbol oder 20+ beliebige. | no comma before "oder" joining phrases |
| `about_2_text` | Kein Netzwerkcode: kein Internet, Konto, Cloud oder Telemetrie. | Kein Netzwerkcode: ohne Internet, Konto, Cloud oder Telemetrie. | "kein" did not agree with Cloud, Telemetrie |
| `note_edit` | Bearbeiten | Bearb. | 3.5: the full word overflowed the 40 px button (38 px of label); short form with a period |
| `note_save` | — | Speich. | 3.5: new key for the header `[Save]`; short form where the full word overflows |
| `core_pw_too_short` | Mindestens 12 Zeichen, oder 20 ohne weitere Regeln | Mindestens 12 Zeichen oder 20 ohne weitere Regeln | no comma before "oder" |
| `core_pw_rule_length` | Mindestens 12 Zeichen, oder 20 ohne weitere Regeln | Mindestens 12 Zeichen oder 20 ohne weitere Regeln | no comma before "oder" |

### Changed in the Store listing

- "aus dem Verlauf der Zwischenablage" → "aus dem Zwischenablageverlauf" (Windows' term).
- Keywords: "Offline-Notizblock" as one keyword; "sicherer Austausch" added.
- Short description shortened to fit 270 characters (the test caught 285).

### Suggested and not applied

- tpm_binds "Der TPM-Schutz bindet…": tried, wraps to a second line in Enable TPM; reverted.
- promote_save_other_opens, wipe_what, change_pw_warning, shortcuts_footnote, tpm_backup_first, wiki_6_3_text: longer phrasing; left for the native reviewer.

### For a native speaker

- `note_edit` "Bearb." is a dictionary abbreviation; `note_save` "Speich." is understandable but not a recognised one, and no full word fits 38 px ("Sichern" is the glossary's backup). "Ändern" for Edit?
- "Ctrl" vs "Strg": the in-app shortcut table is hard-coded "Ctrl+…"; decide both together.
- `create_understand` "notiert" narrows "saved".
- `tpm_state_unreadable` "nicht angenommen"; `restore_new_pw_intro` verbless; `core_wipe_rewind` "Zurückspulen".

### Added on 2026-12-14 (open source, `L1`, `L2`, `L4`)

New strings, translated from the English and measured by the fit tests, for the
native speaker to check with the rest: `about_legal` (About's legal line: free
software under GPL-3.0-only, no warranty, not independently audited, use is the
user's responsibility), `restore_understand` (the box on Restore's last step),
and in the Store listing the user's responsibility for what they store and
share, the author's lack of access, the open-source sentence and the copyright
line, which now names GPL-3.0-only. Where a language did not fit About, the
legal line was shortened with every fact kept (es, uk, de).

<!-- Generated below by release::translation_review; do not edit by hand. -->

## The catalogue — 628 keys

From `src/i18n/en.rs` and `src/i18n/de.rs`, in catalogue order. A plural lists each form the language uses (one, few, many, other) on a line of its own.

| Key | English | Deutsch |
|---|---|---|
| `lock_password_hint` | Password | Passwort |
| `lock_open_vault` | Open vault | Tresor öffnen |
| `lock_verifying_notice` | Verifying this build's cryptography before anything is opened. | Die Kryptografie dieses Builds wird geprüft, bevor etwas geöffnet wird. |
| `lock_verifying_button` | Verifying cryptography… | Kryptografie wird geprüft… |
| `lock_restore_from_backup` | Restore from Backup | Aus Sicherung wiederherstellen |
| `lock_create_new_vault` | Create New Vault | Neuen Tresor erstellen |
| `lock_enter_password` | Enter password | Passwort eingeben |
| `lock_vault_not_found` | Vault not found: {error} | Tresor nicht gefunden: {error} |
| `lock_quit` | Quit | Beenden |
| `locking_title` | Locking… | Wird gesperrt… |
| `locking_detail` | Waiting for an operation on the vault to finish. The vault locks as soon as it has. | Ein Vorgang am Tresor läuft noch. Der Tresor wird gesperrt, sobald er beendet ist. |
| `replace_title` | Replace existing vault | Vorhandenen Tresor ersetzen |
| `replace_exists` | ⚠ A vault already exists. | ⚠ Es gibt bereits einen Tresor. |
| `replace_body` | Creating a new vault will REPLACE the current vault. The old vault will be overwritten with zeros and deleted. | Ein neuer Tresor ERSETZT den aktuellen. Der alte Tresor wird mit Nullen überschrieben und gelöscht. |
| `replace_back_up_first` | Back it up first if you still need its contents. | Sichern Sie ihn zuerst, falls Sie den Inhalt noch brauchen. |
| `replace_type_word` | Type {word} to proceed: | Geben Sie {word} ein, um fortzufahren: |
| `replace_delete_and_create` | Delete and Create New | Löschen und neu erstellen |
| `replace_could_not_remove` | Could not remove vault: {error} | Tresor konnte nicht entfernt werden: {error} |
| `replace_no_vault_folder` | vault directory not found | Tresorordner nicht gefunden |
| `replace_overwrite_failed` | secure overwrite failed: {error} | sicheres Überschreiben fehlgeschlagen: {error} |
| `create_heading` | New vault | Neuer Tresor |
| `create_name_hint` | Vault name (a–z, A–Z, 0–9, hyphen) | Tresorname (a–z, A–Z, 0–9, Bindestrich) |
| `create_password_hint` | New password | Neues Passwort |
| `create_confirm_hint` | Confirm password | Passwort bestätigen |
| `create_warning` | ⚠ Your password CANNOT be recovered. Write it down in a safe place. Nobody can open the vault without it. | ⚠ Ihr Passwort ist NICHT wiederherstellbar. Notieren Sie es an einem sicheren Ort. Ohne es öffnet niemand den Tresor. |
| `create_understand` | I understand that nobody can recover this vault without the master password. | Ich verstehe, dass niemand den Tresor ohne Master-Passwort wiederherstellen kann. |
| `create_vault_button` | Create vault | Tresor erstellen |
| `create_back_to_sign_in` | ← Back to sign in | ← Zurück zur Anmeldung |
| `create_name_required` | Vault name is required | Tresorname erforderlich |
| `create_name_invalid` | Vault name: a–z, A–Z, 0–9, hyphen only (max 20 chars) | Tresorname: nur a–z, A–Z, 0–9, Bindestrich (max. 20 Zeichen) |
| `create_mismatch` | Passwords do not match | Passwörter stimmen nicht überein |
| `create_exists` | Vault already exists. Unlock it with your password. | Tresor existiert bereits. Entsperren Sie ihn mit Ihrem Passwort. |
| `create_failed` | Failed to create vault: {error} | Tresor konnte nicht erstellt werden: {error} |
| `status_vault_created` | Vault created | Tresor erstellt |
| `status_outdated_contacts` | ⚠ Some contacts have outdated keys. Re-add them in Identity → Contacts. | ⚠ Veraltete Kontaktschlüssel: Fügen Sie die Kontakte unter Identität → Kontakte neu hinzu. |
| `status_cannot_open_file` | Cannot open file: {error} | Datei kann nicht geöffnet werden: {error} |
| `status_identity_first` | Set up an identity first to open .agasec files. | Richten Sie zuerst eine Identität ein, um .agasec-Dateien zu öffnen. |
| `busy_opening` | Opening… | Wird geöffnet… |
| `busy_creating` | Creating… | Wird erstellt… |
| `busy_restoring` | Restoring… | Wird wiederhergestellt… |
| `busy_encrypting` | Encrypting… | Wird verschlüsselt… |
| `busy_changing` | Changing… | Wird geändert… |
| `busy_enabling` | Enabling… | Wird aktiviert… |
| `busy_disabling` | Disabling… | Wird deaktiviert… |
| `password_recommendation` | Recommended: a passphrase of 16+ characters you can remember. | Empfohlen: eine merkbare Passphrase mit 16+ Zeichen. |
| `settings_title` | Settings | Einstellungen |
| `delete_leftovers_label` | Delete leftover files | Restdateien löschen |
| `wipe_name` | Wipe | Notlöschung |
| `delete_confirm_label` | Yes, I understand — this vault will be permanently deleted and cannot be recovered. | Ja, ich verstehe: Dieser Tresor wird endgültig gelöscht und ist nicht wiederherstellbar. |
| `change_password_title` | Change Master Password | Master-Passwort ändern |
| `change_pw_warning` | ⚠ The new password cannot be recovered. Write it down somewhere safe. Nobody can open the vault without it. | ⚠ Das neue Passwort ist nicht wiederherstellbar; notieren Sie es an einem sicheren Ort. Ohne es öffnet niemand den Tresor. |
| `new_note_empty_title` | Enter a title first. | Geben Sie zuerst einen Titel ein. |
| `wipe_title` | ⚠ Panic Wipe | ⚠ Notlöschung |
| `wipe_final_title` | ⚠ Final Confirmation | ⚠ Letzte Bestätigung |
| `tag_names_title` | Tag Names | Tag-Namen |
| `restore_password_title` | Restoring vault | Tresor wiederherstellen |
| `restore_empty_password` | Enter the backup's password first. | Geben Sie zuerst das Passwort der Sicherung ein. |
| `restore_safety_note` |    A safety backup will be created automatically. |    Eine Sicherheitskopie wird automatisch erstellt. |
| `restore_new_password_title` | Set new vault password | Neues Tresorpasswort festlegen |
| `restore_new_pw_intro` | Set the password this device opens the vault with. Reusing the old one is fine. | Das Passwort, mit dem dieses Gerät den Tresor öffnet. Das alte ist erlaubt. |
| `restore_new_pw_warning` | ⚠  This password cannot be recovered. Write it down. | ⚠  Dieses Passwort ist nicht wiederherstellbar. Notieren Sie es. |
| `restore_understand` | I understand that nobody can recover this password. | Ich verstehe: Niemand kann es wiederherstellen. |
| `backup_password_title` | Back up vault | Tresor sichern |
| `backup_intro` | A backup opens on any computer, so it has no hardware protection: someone with a copy still needs its own password and the recovery code shown next. Reusing your master password is allowed, but anyone who learns it could open your vault as well. | Eine Sicherung öffnet sich auf jedem Computer, also ohne Hardwareschutz: Wer eine Kopie hat, braucht ihr eigenes Passwort und den gleich angezeigten Wiederherstellungscode. Das Master-Passwort wiederzuverwenden ist erlaubt, doch wer es kennt, könnte dann auch Ihren Tresor öffnen. |
| `backup_warning` | ⚠  This password cannot be recovered. Write it down. | ⚠  Dieses Passwort ist nicht wiederherstellbar. Notieren Sie es. |
| `backup_continue_label` | Choose location… | Speicherort wählen… |
| `recovery_code_title` | Backup recovery code | Wiederherstellungscode der Sicherung |
| `recovery_code_intro` | The backup is encrypted with its password and this code. Lose either and nobody can open it. | Die Sicherung ist mit ihrem Passwort und diesem Code verschlüsselt. Geht eines verloren, kann niemand sie öffnen. |
| `backup_uninstall_warning` | Uninstalling AgamemLock deletes the vault, so the vault should not be the only copy of data you cannot replace: keep a backup somewhere else. | Beim Deinstallieren von AgamemLock wird der Tresor gelöscht; er sollte daher nicht die einzige Kopie unersetzlicher Daten sein: Bewahren Sie eine Sicherung an einem anderen Ort auf. |
| `recovery_code_keep_apart` | Keep the code away from the backup file: stored together, the code protects nothing. | Bewahren Sie den Code getrennt von der Sicherungsdatei auf: zusammen schützt er nichts. |
| `recovery_code_ack` | I have saved this recovery code somewhere safe, away from the backup file. | Ich habe den Code sicher aufbewahrt, getrennt von der Sicherungsdatei. |
| `recovery_code_copy_label` | Copy | Kopieren |
| `create_backup_label` | Create backup | Sicherung erstellen |
| `safety_copy_title` | Safety copy | Sicherheitskopie |
| `copy_path_label` | Copy path | Pfad kopieren |
| `enable_tpm_title` | Enable TPM Protection | TPM-Schutz aktivieren |
| `disable_tpm_title` | Disable TPM Protection | TPM-Schutz deaktivieren |
| `tpm_unrecoverable_warning` | ⚠  Disable TPM before moving this vault to a different machine, reinstalling Windows or uninstalling. If the TPM key is lost, the vault cannot be recovered. | ⚠  Deaktivieren Sie den TPM-Schutz, bevor Sie den Tresor auf einen anderen Rechner verschieben, Windows neu installieren oder die App deinstallieren. Geht der TPM-Schlüssel verloren, ist der Tresor nicht wiederherstellbar. |
| `promote_save_title` | Replace the vault? | Tresor ersetzen? |
| `promote_save_live_shut` | The vault file now in place does not open with the password you typed. | Die vorhandene Tresordatei öffnet sich nicht mit dem eingegebenen Passwort. |
| `promote_save_other_opens` | A file left beside it by a save that was interrupted does open with it. | Eine Datei, die ein unterbrochenes Speichern daneben ließ, öffnet sich damit. |
| `promote_save_what_happens` | Continuing puts that file in place as your vault. | Fortfahren macht diese Datei zu Ihrem Tresor. |
| `promote_save_kept` | The vault now in place is not deleted. It is kept in the same folder as vault-safety-<date-time>.agamemlock, and Restore from Backup (Ctrl+Shift+R) opens it with the password it already had. | Der vorhandene Tresor wird nicht gelöscht. Er bleibt im selben Ordner als vault-safety-<Datum-Uhrzeit>.agamemlock erhalten, und „Aus Sicherung wiederherstellen“ (Ctrl+Shift+R) öffnet ihn mit seinem bisherigen Passwort. |
| `promote_save_way_out` | If you did not expect this, choose Cancel. Nothing is changed and you can try another password. | Wenn Sie das nicht erwartet haben, wählen Sie Abbrechen. Nichts wird geändert, und Sie können ein anderes Passwort versuchen. |
| `promote_save_confirm` | Replace the vault | Tresor ersetzen |
| `promote_save_cancel` | Cancel | Abbrechen |
| `strength_very_weak` | Very weak | Sehr schwach |
| `strength_weak` | Weak | Schwach |
| `strength_fair` | Fair | Mäßig |
| `strength_good` | Good | Gut |
| `strength_strong` | Strong | Stark |
| `strength_too_short` | Too short | Zu kurz |
| `strength_medium` | Medium | Mittel |
| `settings_autolock` | Auto-lock timeout: | Automatische Sperre: |
| `common_save` | Save | Speichern |
| `settings_master_password` | Master Password | Master-Passwort |
| `settings_tpm` | TPM Protection | TPM-Schutz |
| `settings_disable_tpm` | Disable TPM | TPM deaktivieren |
| `settings_enable_tpm` | Enable TPM | TPM aktivieren |
| `settings_no_tpm` | TPM 2.0 not detected on this machine. | Kein TPM 2.0 auf diesem Rechner erkannt. |
| `settings_tag_names` | Tag Names | Tag-Namen |
| `settings_language` | Language: | Sprache: |
| `language_hover` | Interface language | Sprache der Oberfläche |
| `settings_backup` | Backup vault | Tresor sichern |
| `settings_restore` | Restore vault | Tresor wiederherstellen |
| `leftovers_none` | Leftover vault files: none beside your vault. | Restdateien: keine neben Ihrem Tresor. |
| `leftovers_restore` | Complete copies open with Restore. | Vollständige Kopien öffnen Sie mit Wiederherstellen. |
| `leftovers_delete_all` | Delete All | Alle löschen |
| `chpw_current` | Current password: | Aktuelles Passwort: |
| `chpw_current_hint` | Current password… | Aktuelles Passwort… |
| `common_new_password` | New password: | Neues Passwort: |
| `common_new_password_hint` | New password… | Neues Passwort… |
| `chpw_confirm` | Confirm new password: | Neues Passwort bestätigen: |
| `chpw_confirm_hint` | Confirm new password… | Neues Passwort bestätigen… |
| `chpw_button` | Change Password | Passwort ändern |
| `delete_title` | Confirmation | Bestätigung |
| `delete_question` | Delete permanently? | Endgültig löschen? |
| `delete_cannot_undo` | This action cannot be undone. | Dies kann nicht rückgängig gemacht werden. |
| `delete_button` | Delete | Löschen |
| `unsaved_title` | Unsaved Changes | Ungespeicherte Änderungen |
| `unsaved_question` | Save this note before switching? | Notiz vor dem Wechsel speichern? |
| `unsaved_detail` | This note has changes that are not in the vault yet. | Diese Notiz hat Änderungen, die noch nicht im Tresor sind. |
| `unsaved_discard` | Discard | Verwerfen |
| `new_note_title` | New note | Neue Notiz |
| `new_note_hint` | Title… | Titel… |
| `new_note_create` | Create | Erstellen |
| `wipe_destroys` | This will permanently destroy the vault. | Der Tresor wird endgültig vernichtet. |
| `wipe_what` | Every vault file in the vault folder is destroyed and deleted, whatever its name: the vault, its safety copies, partly written files, and backups saved there. Each is overwritten three times — a very large file, in the part that unlocks it. Other files in the folder are left alone. This cannot be undone: your notes will be gone forever. | Jede Tresordatei im Tresorordner wird vernichtet und gelöscht, egal wie sie heißt: der Tresor, seine Sicherheitskopien, halb geschriebene Dateien und dort gespeicherte Sicherungen. Jede wird dreimal überschrieben (eine sehr große Datei in dem Teil, der sie entsperrt). Andere Dateien im Ordner bleiben unberührt. Dies ist endgültig: Ihre Notizen sind für immer verloren. |
| `wipe_not_copies` | ⚠  Copies you saved elsewhere — another folder, a USB stick, cloud storage — are NOT reached. | ⚠  Anderswo gespeicherte Kopien (anderer Ordner, USB-Stick, Cloud) sind NICHT betroffen. |
| `wipe_forever` | Wipe Forever | Endgültig löschen |
| `wipe_sure` | Are you absolutely sure? | Sind Sie absolut sicher? |
| `wipe_all_notes` | This will permanently destroy ALL notes in this vault. | ALLE Notizen in diesem Tresor werden endgültig vernichtet. |
| `wipe_cannot_undo` | This action CANNOT be undone. | Dies kann NICHT rückgängig gemacht werden. |
| `wipe_permanently` | ⚠ Permanently Wipe | ⚠ Endgültig löschen |
| `name_title` | Name your vault | Tresor benennen |
| `name_without` | Your vault was created without a name. | Ihr Tresor wurde ohne Namen erstellt. |
| `name_give` | Give it a name (a–z, A–Z, 0–9, hyphen, max 20 chars): | Geben Sie ihm einen Namen (a–z, A–Z, 0–9, Bindestrich, max. 20 Zeichen): |
| `name_hint` | Vault name… | Tresorname… |
| `name_save` | Save name | Namen speichern |
| `name_skip` | Skip | Überspringen |
| `restore_replaces` | ⚠  This will REPLACE your current vault. | ⚠  Dies ERSETZT Ihren aktuellen Tresor. |
| `common_backup_password` | Backup password: | Passwort der Sicherung: |
| `common_backup_password_hint` | Backup password… | Passwort der Sicherung… |
| `restore_code` | Recovery code: | Wiederherstellungscode: |
| `restore_code_hint` | Recovery code… | Wiederherstellungscode… |
| `restore_button` | Restore | Wiederherstellen |
| `common_confirm_password` | Confirm password: | Passwort bestätigen: |
| `common_confirm_password_hint` | Confirm password… | Passwort bestätigen… |
| `safety_kept_here` | The vault you replaced was kept here: | Der ersetzte Tresor wurde hier aufbewahrt: |
| `safety_complete` | ⚠  It is a complete encrypted vault, openable with the old password — including one you have just changed away from. | ⚠  Es ist ein vollständiger verschlüsselter Tresor, der sich mit dem alten Passwort öffnet – auch wenn Sie es gerade geändert haben. |
| `safety_keep_until` | Keep it until you have confirmed the restored vault opens and holds what you expect, then delete it. | Bewahren Sie ihn auf, bis Sie geprüft haben, dass der wiederhergestellte Tresor sich öffnet und das Erwartete enthält, und löschen Sie ihn dann. |
| `safety_to_open` | To open one: Restore from Backup and pick this file. | Zum Öffnen: „Aus Sicherung wiederherstellen“ und diese Datei wählen. |
| `safety_secure_delete` | Delete | Löschen |
| `safety_keep` | Keep | Behalten |
| `tpm_binds` | TPM Protection binds this vault to this computer's TPM security chip. | TPM-Schutz bindet diesen Tresor an den TPM-Sicherheitschip dieses Computers. |
| `tpm_must_disable` | ⚠  You MUST disable TPM Protection before moving this vault to another computer. If you do not, you will be locked out permanently. | ⚠  Sie MÜSSEN den TPM-Schutz deaktivieren, bevor Sie den Tresor auf einen anderen Computer verschieben. Sonst sind Sie dauerhaft ausgesperrt. |
| `tpm_cleared` | ⚠  If the TPM chip is cleared or replaced, the vault cannot be recovered by any means. | ⚠  Wird der TPM-Chip gelöscht oder ersetzt, ist der Tresor auf keinem Weg wiederherstellbar. |
| `tpm_backup_first` | ⚠  Make a backup BEFORE you enable this. It is the only way back if the chip is lost or enabling is interrupted. | ⚠  Erstellen Sie VOR dem Aktivieren eine Sicherung. Sie ist der einzige Weg zurück, falls der Chip verloren geht oder das Aktivieren abbricht. |
| `tpm_account` | The TPM key is tied to your Windows account and to this chip. It does NOT survive reinstalling Windows or moving to a new Windows account. Disable TPM Protection before either. | Der TPM-Schlüssel ist an Ihr Windows-Konto und diesen Chip gebunden. Er übersteht WEDER eine Neuinstallation von Windows NOCH einen Wechsel des Windows-Kontos. Deaktivieren Sie vorher den TPM-Schutz. |
| `tpm_not_second_factor` | Unlocking asks for nothing extra: the binding limits where the vault opens, it is not a second factor, and any program running under this Windows account can use it. | Beim Entsperren wird nichts zusätzlich abgefragt: Die Bindung begrenzt, wo der Tresor sich öffnet, ist kein zweiter Faktor, und jedes Programm unter diesem Windows-Konto kann sie nutzen. |
| `tpm_backups_unaffected` | Backups are not affected: every backup is re-encrypted under its own password and its own recovery code, and opens on any computer. | Sicherungen sind nicht betroffen: Jede wird mit eigenem Passwort und eigenem Wiederherstellungscode neu verschlüsselt und öffnet sich auf jedem Computer. |
| `tpm_enter_enable` | Enter master password to enable: | Master-Passwort zum Aktivieren: |
| `common_master_password_hint` | Master password… | Master-Passwort… |
| `tpm_enabled_state` | Enabled — hardware-bound to this device | Aktiviert – hardwaregebunden an dieses Gerät |
| `tpm_disabling_allows` | Disabling TPM Protection allows this vault to be opened on any machine with the correct master password. | Ohne TPM-Schutz lässt sich dieser Tresor auf jedem Rechner mit dem richtigen Master-Passwort öffnen. |
| `tpm_always` | Always do this before transferring the vault to a new laptop. | Tun Sie das immer, bevor Sie den Tresor auf einen neuen Laptop übertragen. |
| `tpm_enter_disable` | Enter master password to disable: | Master-Passwort zum Deaktivieren: |
| `save_failed_title` | Save Failed | Speichern fehlgeschlagen |
| `save_failed_could_not` | Could not save unsaved changes. | Änderungen konnten nicht gespeichert werden. |
| `save_failed_lock_anyway` | Lock anyway? Unsaved changes will be lost. | Trotzdem sperren? Ungespeichertes geht verloren. |
| `save_failed_lock_button` | Lock Anyway | Trotzdem sperren |
| `common_cancel` | Cancel | Abbrechen |
| `wait_seconds` | Wait {s} s… | Warten: {s} s… |
| `wait_minutes` | Wait {m} min… | Warten: {m} min… |
| `wait_hours` | Wait {h} h {m} min… | Warten: {h} h {m} min… |
| `lockout_remaining` | *one:* {n} attempt remaining before 8-hour lockout.<br>*other:* {n} attempts remaining before 8-hour lockout. | *one:* Noch {n} Versuch vor der 8-Stunden-Sperre.<br>*other:* Noch {n} Versuche vor der 8-Stunden-Sperre. |
| `password_hint` | Either {short} characters with an uppercase letter, a lowercase letter, a digit and a special character, or {long} characters with none of those. ASCII only. | Entweder {short} Zeichen mit Groß- und Kleinbuchstabe, Ziffer und Sonderzeichen oder {long} Zeichen ohne diese Regeln. Nur ASCII. |
| `autolock_off` | off | aus |
| `autolock_hours` | {h} h | {h} h |
| `autolock_minutes` | {m} min | {m} min |
| `leftovers_found` | *one:* Leftover vault files: {n} file found.<br>*other:* Leftover vault files: {n} files found. | *one:* Restdateien: {n} Datei gefunden.<br>*other:* Restdateien: {n} Dateien gefunden. |
| `status_leftovers_deleted` | *one:* {n} leftover file deleted.<br>*other:* {n} leftover files deleted. | *one:* {n} Restdatei gelöscht.<br>*other:* {n} Restdateien gelöscht. |
| `new_note_label` | Note title (max {max} characters): | Notiztitel (max. {max} Zeichen): |
| `wipe_type_word` | Type {word} to confirm: | Zum Bestätigen {word} eingeben: |
| `tag_names_instruction` | Up to {max} characters each, no two the same; an empty one uses its default. | Je bis zu {max} Zeichen, alle verschieden; leer heißt Standardname. |
| `restore_vault_in_file` | Vault in file: {name} | Tresor in der Datei: {name} |
| `restore_file_date` | File date: {date} | Dateidatum: {date} |
| `restore_backup_opened` | ✓ Backup opened. Vault: {name} | ✓ Sicherung geöffnet. Tresor: {name} |
| `code_last_character` | The last character is {name}. It is part of the code. | Das letzte Zeichen ist {name}. Es gehört zum Code. |
| `symbol_asterisk` | asterisk | ein Sternchen |
| `symbol_tilde` | tilde | eine Tilde |
| `symbol_dollar` | dollar sign | ein Dollarzeichen |
| `symbol_equals` | equals sign | ein Gleichheitszeichen |
| `symbol_letter_u` | the letter U | der Buchstabe U |
| `section_add_label` | + Tag | + Tag |
| `err_restore_from_live_vault` | That file is your current vault, not a backup. Choose a backup file to restore from. | Diese Datei ist Ihr aktueller Tresor, keine Sicherung. Wählen Sie eine Sicherungsdatei. |
| `err_backup_job_out` | another operation is still running. Wait for it to finish, then start the backup again. | ein anderer Vorgang läuft noch. Warten Sie, bis er endet, und starten Sie die Sicherung erneut. |
| `backup_created_notice` | Backup created. It and older ones each open with their own password and code. | Sicherung erstellt. Sie und ältere öffnen sich je mit eigenem Passwort und Code. |
| `err_backup_job_out_status` | Another operation is running. When it finishes, back the vault up. | Ein anderer Vorgang läuft. Sichern Sie den Tresor, wenn er beendet ist. |
| `err_change_password_job_out_status` | Another operation is running. When it finishes, change the master password. | Ein anderer Vorgang läuft. Ändern Sie das Master-Passwort, wenn er beendet ist. |
| `err_enable_tpm_job_out_status` | Another operation is running. When it finishes, turn TPM protection on. | Ein anderer Vorgang läuft. Aktivieren Sie den TPM-Schutz, wenn er beendet ist. |
| `err_disable_tpm_job_out_status` | Another operation is running. When it finishes, turn TPM protection off. | Ein anderer Vorgang läuft. Deaktivieren Sie den TPM-Schutz, wenn er beendet ist. |
| `err_enable_capture_job_out_status` | Another operation is running. When it finishes, block screen capture. | Ein anderer Vorgang läuft. Blockieren Sie Bildschirmaufnahmen, wenn er beendet ist. |
| `err_disable_capture_job_out_status` | Another operation is running. When it finishes, allow screen capture. | Ein anderer Vorgang läuft. Lassen Sie Bildschirmaufnahmen zu, wenn er beendet ist. |
| `note_deleted_notice` | Note deleted. On SSD/NVMe, only full-disk encryption keeps old copies unreadable. | Notiz gelöscht. Auf SSD/NVMe hält nur Vollverschlüsselung alte Kopien unlesbar. |
| `status_legacy_file` | This file was made by an older AgamemLock version and cannot be opened. | Diese Datei stammt aus einer älteren AgamemLock-Version und lässt sich nicht öffnen. |
| `status_malformed_file` | Not a readable AgamemLock file: damaged, incomplete, or another kind of file. | Keine lesbare AgamemLock-Datei: beschädigt, unvollständig oder anderer Dateityp. |
| `status_get_vault_file` | This is a vault file, not an .agasec exchange file. To open a backup, use Restore vault. | Das ist eine Tresordatei, keine .agasec-Austauschdatei. Eine Sicherung öffnet „Tresor wiederherstellen“. |
| `vault_folder_copied` | Vault folder path copied. | Pfad des Tresorordners kopiert. |
| `tag_change_or_remove` | Change or remove the tag | Tag ändern oder entfernen |
| `tag_add` | Add a tag | Tag hinzufügen |
| `tag_none` | No tag | Kein Tag |
| `undo_tooltip` | Undo (Ctrl+Z) | Rückgängig (Ctrl+Z) |
| `redo_tooltip` | Redo (Ctrl+Y) | Wiederholen (Ctrl+Y) |
| `topbar_exchange` | Exchange | Austausch |
| `exchange_send` | Send | Senden |
| `exchange_get` | Get | Empfangen |
| `exchange_my_identity` | My Identity | Meine Identität |
| `exchange_contacts` | Contacts | Kontakte |
| `exchange_add_contact` | Add Contact | Kontakt hinzufügen |
| `save_session_incomplete` | Save failed: the vault session is incomplete. Lock, unlock and retry. | Nicht gespeichert: Tresorsitzung ist unvollständig. Sperren, entsperren und erneut versuchen. |
| `status_saved` | Saved | Gespeichert |
| `status_tag_names_saved` | Tag names saved. | Tag-Namen gespeichert. |
| `status_unsaved_before_backup` | Unsaved changes: save with Ctrl+S first, or the backup will not include them. | Ungespeicherte Änderungen: Erst mit Ctrl+S speichern, sonst fehlen sie in der Sicherung. |
| `status_unsaved_before_send` | Unsaved changes: save with Ctrl+S first, or the file will not include them. | Ungespeicherte Änderungen: Erst mit Ctrl+S speichern, sonst fehlen sie in der Datei. |
| `status_unsaved_before_restore` | Unsaved changes: save with Ctrl+S first, or the restore will discard them. | Ungespeicherte Änderungen: Erst mit Ctrl+S speichern, sonst verwirft die Wiederherstellung sie. |
| `common_passwords_mismatch` | Passwords do not match. | Passwörter stimmen nicht überein. |
| `restore_done_enter_new` | Vault restored. Enter your new password. | Tresor wiederhergestellt. Geben Sie Ihr neues Passwort ein. |
| `vault_file_filter` | AgamemLock vault | AgamemLock-Tresor |
| `err_no_vault_open` | No vault is open. | Kein Tresor geöffnet. |
| `err_no_identity` | The open vault has no identity. | Der geöffnete Tresor hat keine Identität. |
| `common_unknown` | Unknown | Unbekannt |
| `chpw_must_differ` | New password must differ from the current password. | Das neue Passwort muss sich vom aktuellen unterscheiden. |
| `tpm_state_on` | TPM Protection is on: this vault is bound to this PC. | TPM-Schutz ist an: Dieser Tresor ist an diesen PC gebunden. |
| `tpm_state_off` | TPM Protection is off: this vault is not bound to this PC. | TPM-Schutz ist aus: Dieser Tresor ist nicht an diesen PC gebunden. |
| `status_password_changed` | Password changed. | Passwort geändert. |
| `chpw_wrong_current` | Wrong current password. | Aktuelles Passwort falsch. |
| `status_no_identity_found` | No identity found. Open the Identity dialog to generate one. | Keine Identität gefunden. Öffnen Sie das Fenster Identität, um eine zu erzeugen. |
| `note_name_exists` | A note with this name already exists. | Eine Notiz mit diesem Namen existiert bereits. |
| `status_note_created` | Note created | Notiz erstellt |
| `common_password_empty` | Password cannot be empty. | Das Passwort darf nicht leer sein. |
| `status_settings_saved` | Settings saved. | Einstellungen gespeichert. |
| `name_empty` | Name must not be empty | Der Name darf nicht leer sein |
| `name_invalid` | Use a–z, A–Z, 0–9 or hyphen, max 20 chars. | Erlaubt: a–z, A–Z, 0–9 oder Bindestrich, max. 20 Zeichen. |
| `status_unsaved_quit` | Unsaved changes. Press Ctrl+S to save, or Ctrl+Q again to quit and discard them. | Ungespeicherte Änderungen. Ctrl+S speichert, erneut Ctrl+Q beendet und verwirft sie. |
| `status_safety_path_copied` | Safety copy path copied. | Pfad der Sicherheitskopie kopiert. |
| `status_safety_deleted` | Safety copy overwritten and deleted. | Sicherheitskopie überschrieben und gelöscht. |
| `cleared_on_failure` | All three fields were cleared — please retype them. | Alle drei Felder wurden geleert – bitte neu eingeben. |
| `two_sentences` | {first} {second} | {first} {second} |
| `autolock_countdown_min` | auto-lock: {m} min | Sperre: {m} min |
| `autolock_countdown_sec` | auto-lock: {s} sec | Sperre: {s} s |
| `status_save_error` | Save error: {error} | Speicherfehler: {error} |
| `status_content_limit` | Content limit: {max} characters | Inhaltsgrenze: {max} Zeichen |
| `status_error` | Error: {error} | Fehler: {error} |
| `status_delete_failed` | Delete failed: {error} | Löschen fehlgeschlagen: {error} |
| `restore_error` | Restore error: {error} | Wiederherstellungsfehler: {error} |
| `status_cannot_read_backup` | Cannot read backup file: {error} | Sicherungsdatei nicht lesbar: {error} |
| `status_leftovers_not_all` | Could not delete every leftover file — {error} | Nicht alle Restdateien konnten gelöscht werden – {error} |
| `chpw_rejected` | Password rejected: {reason}. | Passwort abgelehnt: {reason}. |
| `err_cannot_read_vault` | Cannot read vault: {error} | Tresor nicht lesbar: {error} |
| `err_failed_read_vault` | Failed to read vault: {error} | Tresor konnte nicht gelesen werden: {error} |
| `tpm_state_on_unchanged` | TPM Protection is on: this vault is bound to this PC. It was not changed. | TPM-Schutz ist an: Dieser Tresor ist an diesen PC gebunden. Unverändert. |
| `tpm_state_off_unchanged` | TPM Protection is off: this vault is not bound to this PC. It was not changed. | TPM-Schutz ist aus: Dieser Tresor ist nicht an diesen PC gebunden. Unverändert. |
| `tpm_state_unreadable` | Vault file unreadable; TPM state unknown, not assumed: {error}. Lock and unlock. | Tresordatei unlesbar; TPM-Zustand unbekannt, nicht vermutet: {error}. Sperren und entsperren Sie. |
| `status_vault_full_import` | Vault is full ({max}/{max}). Delete a note before importing. | Tresor ist voll ({max}/{max}). Löschen Sie vor dem Import eine Notiz. |
| `status_cannot_read_file` | Cannot read file: {error} | Datei nicht lesbar: {error} |
| `status_secure_import_failed` | Secure import failed: {error} | Sicherer Import fehlgeschlagen: {error} |
| `status_vault_named` | Vault named "{name}" | Tresorname: „{name}“ |
| `status_safety_not_deleted` | Safety copy not deleted: {error} | Sicherheitskopie nicht gelöscht: {error} |
| `backup_error` | Backup error: {error} | Sicherungsfehler: {error} |
| `shortcut_new_note` | New note | Neue Notiz |
| `shortcut_edit_note` | Edit note | Notiz bearbeiten |
| `shortcut_save_note` | Save note | Notiz speichern |
| `shortcut_delete_note` | Delete note | Notiz löschen |
| `shortcut_search` | Search notes | Notizen durchsuchen |
| `shortcut_backup` | Back up the whole vault to a file | Ganzen Tresor in eine Datei sichern |
| `shortcut_import` | Exchange → Get (import) | Austausch → Empfangen (Import) |
| `shortcut_restore` | Restore from backup | Aus Sicherung wiederherstellen |
| `shortcut_settings` | Settings | Einstellungen |
| `shortcut_lock` | Lock the vault | Tresor sperren |
| `shortcut_quit` | Quit | Beenden |
| `shortcut_escape` | Cancel dialog / close search | Dialog abbrechen / Suche schließen |
| `identity_title` | Identity & Contacts | Identität & Kontakte |
| `verify_label` | Verify | Prüfen |
| `verify_yes` | Yes, matches | Ja, stimmt |
| `verify_no` | No | Nein |
| `already_imported` | This note was already imported. | Diese Notiz wurde bereits importiert. |
| `back_label` | ← Back | ← Zurück |
| `next_label` | Next → | Weiter → |
| `close_window_first` | Close this window first. | Schließen Sie zuerst dieses Fenster. |
| `filter_all_label` | All tags | Alle Tags |
| `save_the_code_first` | Save the recovery code and tick the box first. | Bewahren Sie zuerst den Wiederherstellungscode auf und setzen Sie das Häkchen. |
| `recovery_code_copied` | Recovery code copied. Clipboard clears in 30 s. | Wiederherstellungscode kopiert. Zwischenablage wird in 30 s geleert. |
| `recovery_code_not_copied` | Could not copy the code. Write it down instead. | Code konnte nicht kopiert werden. Notieren Sie ihn stattdessen. |
| `job_lost` | That operation failed unexpectedly. Please try again. | Der Vorgang ist unerwartet fehlgeschlagen. Bitte erneut versuchen. |
| `vault_info_heading` | Vault Info | Tresor-Info |
| `vault_folder_label` | Vault folder | Tresorordner |
| `vault_folder_tip` | Copies the vault folder path. Paste it into File Explorer's address bar or a terminal. | Kopiert den Pfad des Tresorordners. Fügen Sie ihn in die Adressleiste des Explorers oder ein Terminal ein. |
| `shortcuts_footnote` | Shortcuts follow physical key positions, so they work on any keyboard layout — Cyrillic and Greek included. | Tastenkürzel folgen der physischen Tastenposition und gelten daher mit jedem Layout – auch Kyrillisch und Griechisch. |
| `info_notes_used` | Notes used | Notizen belegt |
| `info_contacts` | Contacts | Kontakte |
| `info_vault_id` | Vault ID | Tresor-ID |
| `info_created` | Created | Erstellt |
| `info_tpm` | TPM Protection | TPM-Schutz |
| `id_public_key_label` | Your public key (share this with contacts): | Ihr öffentlicher Schlüssel (für Ihre Kontakte): |
| `id_public_key_copied` | Public key copied. | Öffentlicher Schlüssel kopiert. |
| `id_no_contacts` | No contacts yet. | Noch keine Kontakte. |
| `id_readd` | ⚠ Re-add | ⚠ Neu hinzufügen |
| `id_contact_removed_session` | Contact removed in this session only | Kontakt nur in dieser Sitzung entfernt |
| `id_verification_not_saved` | Verification not saved | Prüfung nicht gespeichert |
| `id_name_label` | Name: | Name: |
| `id_contact_name_hint` | Contact name (a–z, A–Z, 0–9) | Kontaktname (a–z, A–Z, 0–9) |
| `id_contact_name_rejected` | Only English letters and digits: a–z, A–Z, 0–9. | Nur englische Buchstaben und Ziffern: a–z, A–Z, 0–9. |
| `id_their_key_label` | Their public key (agamem1…): | Schlüssel des Kontakts (agamem1…): |
| `id_key_hint` | agamem1… | agamem1… |
| `id_add` | Add | Hinzufügen |
| `id_clear` | Clear | Leeren |
| `id_contact_not_saved` | Contact not saved | Kontakt nicht gespeichert |
| `send_title` | Send Note | Notiz senden |
| `send_independent_of_tpm` | Exchange files use recipient's identity key — independent of TPM binding. | Austauschdateien nutzen den Identitätsschlüssel des Empfängers – unabhängig von der TPM-Bindung. |
| `send_no_contacts` | No contacts yet. Add a contact in Identity → Contacts. | Noch keine Kontakte. Fügen Sie einen unter Identität → Kontakte hinzu. |
| `send_to` | Send to: | Senden an: |
| `send_not_verified_warning` | ⚠ Selected contact fingerprint not verified.<br>Verify in Identity → Contacts before sending. | ⚠ Fingerabdruck des gewählten Kontakts nicht geprüft.<br>Vor dem Senden unter Identität → Kontakte prüfen. |
| `send_open_within` | The contact must open the file within 7 days. After that it will not open. | Der Kontakt muss die Datei innerhalb von 7 Tagen öffnen. Danach lässt sie sich nicht mehr öffnen. |
| `common_close` | Close | Schließen |
| `send_button` | Send (save file) | Senden (Datei speichern) |
| `send_no_identity` | No identity — generate one in the Identity dialog. | Keine Identität – erzeugen Sie eine im Fenster Identität. |
| `send_no_contact` | No contact selected. | Kein Kontakt gewählt. |
| `send_verify_first` | Cannot send: verify the contact fingerprint first. | Senden nicht möglich: Prüfen Sie zuerst den Fingerabdruck. |
| `send_outdated_key` | Not sent: the contact's key is outdated. Re-add the contact in Identity → Contacts. | Nicht gesendet: Schlüssel veraltet. Fügen Sie den Kontakt unter Identität → Kontakte neu hinzu. |
| `exchange_file_filter` | AgamemLock Secure Exchange | AgamemLock – sicherer Austausch |
| `incoming_unknown_fp` | (unknown) | (unbekannt) |
| `incoming_unknown_sender` | Unknown sender | Unbekannter Absender |
| `incoming_title` | Incoming Secure Note | Eingehende sichere Notiz |
| `incoming_verified` | ✓ Signature verified | ✓ Signatur geprüft |
| `incoming_verified_unknown` | ⚠ Signature verified (unknown sender) | ⚠ Signatur geprüft (unbekannter Absender) |
| `incoming_import` | Import Note | Notiz importieren |
| `err_session_incomplete` | the vault session is incomplete | die Tresorsitzung ist unvollständig |
| `err_vault_not_open` | the vault is not open | der Tresor ist nicht geöffnet |
| `id_identity_not_saved` | Identity not saved: {error} | Identität nicht gespeichert: {error} |
| `fingerprint_line` | Fingerprint: {fp} | Fingerabdruck: {fp} |
| `id_delete_contact` | Delete {name}? | {name} löschen? |
| `verify_question` | Verify {name}? | {name} prüfen? |
| `verify_instruction` | Same as in {name}'s My Identity? Check by call or in person. | Wie in „Meine Identität“ von {name}? Per Anruf oder persönlich prüfen. |
| `id_max_contacts` | Maximum {max} contacts reached. | Maximum von {max} Kontakten erreicht. |
| `id_invalid_key` | Invalid key: {error} | Ungültiger Schlüssel: {error} |
| `id_key_exists` | This key is already saved as "{name}". | Dieser Schlüssel ist schon als „{name}“ gespeichert. |
| `send_sending` | Sending: "{title}" | Wird gesendet: „{title}“ |
| `send_contact_unverified` | ? {name} (not verified) | ? {name} (nicht geprüft) |
| `send_export_failed` | Export failed: {error} | Export fehlgeschlagen: {error} |
| `send_sent` | Sent to {name} — file saved. | An {name} gesendet – Datei gespeichert. |
| `send_failed_save` | Failed to save: {error} | Speichern fehlgeschlagen: {error} |
| `send_failed_nothing_written` | Failed to save: {error} Nothing was written — any file already at that path is unchanged. | Speichern fehlgeschlagen: {error} Nichts wurde geschrieben – eine Datei unter diesem Pfad ist unverändert. |
| `incoming_from` | From: {name} | Von: {name} |
| `incoming_sent` | Sent: {date} | Gesendet: {date} |
| `incoming_note` | Note: "{title}" | Notiz: „{title}“ |
| `incoming_imported` | Note "{title}" imported. | Notiz „{title}“ importiert. |
| `incoming_imported_session_only` | Note "{title}" imported into this session only — the vault was not saved: {error} | Notiz „{title}“ nur in diese Sitzung importiert – der Tresor wurde nicht gespeichert: {error} |
| `incoming_import_failed` | Import failed: {error} | Import fehlgeschlagen: {error} |
| `context_with_reason` | {context}: {reason} | {context}: {reason} |
| `indicator_not_saved` | ⚠ not saved to disk | ⚠ nicht auf Datenträger gespeichert |
| `indicator_capture` | ⚠ screen capture not blocked | ⚠ Bildschirmaufnahme nicht blockiert |
| `help_shortcuts` | Shortcuts | Tastenkürzel |
| `help_features` | Features Wiki | Funktionsübersicht |
| `help_about` | About | Info |
| `help_licences` | Licences | Lizenzen |
| `lock_job_incomplete` | The vault was locked. The operation it waited for did not complete. | Der Tresor wurde gesperrt. Der laufende Vorgang wurde nicht abgeschlossen. |
| `lock_file_window_open` | The vault was locked while a file window was open. No file was saved or opened. | Der Tresor wurde gesperrt, während ein Dateifenster geöffnet war. Es wurde keine Datei gespeichert oder geöffnet. |
| `lock_unsaved_not_saved` | Your unsaved changes could not be saved before the vault locked. {reason} | Ungespeicherte Änderungen konnten vor dem Sperren nicht gespeichert werden. {reason} |
| `lock_title_not_saved` | Your text was saved, but the new title was not. {reason} | Ihr Text wurde gespeichert, der neue Titel nicht. {reason} |
| `lock_job_incomplete_why` | The vault was locked. The operation it waited for did not complete: {reason} | Der Tresor wurde gesperrt. Der laufende Vorgang wurde nicht abgeschlossen: {reason} |
| `wiki_1_title` | Note list | Notizliste |
| `wiki_1_1_label` | [+]  New note | [+]  Neue Notiz |
| `wiki_1_1_text` | Creates a note; greyed out at 999 notes. | Erstellt eine Notiz; ab 999 Notizen ausgegraut. |
| `wiki_1_2_label` | [🔍]  Search | [🔍]  Suche |
| `wiki_1_2_text` | Opens the search bar, which filters the list. | Öffnet die Suchleiste, die die Liste filtert. |
| `wiki_1_3_label` | [⇅]  Sort | [⇅]  Sortieren |
| `wiki_1_3_text` | Newest or oldest first, by most recently changed. | Neueste oder älteste zuerst, nach letzter Änderung. |
| `wiki_1_4_label` | [Edit] / [Save] | [Ändern] / [Speich.] |
| `wiki_1_4_text` | Edit the selected note, then save it. | Gewählte Notiz bearbeiten, dann speichern. |
| `wiki_1_5_label` | [🗑]  Delete | [🗑]  Löschen |
| `wiki_1_5_text` | Deletes the selected note after a confirmation. | Löscht die gewählte Notiz nach Bestätigung. |
| `wiki_1_6_label` | Search: titles or content | Suche: Titel oder Inhalt |
| `wiki_1_6_text` | Content reads every note on each keystroke. | Inhalt liest bei jedem Tastendruck jede Notiz. |
| `wiki_2_title` | Editing | Bearbeiten |
| `wiki_2_1_label` | Viewing | Ansicht |
| `wiki_2_1_text` | A note opens read-only; you can select and copy. | Notizen öffnen schreibgeschützt; Markieren und Kopieren geht. |
| `wiki_2_2_label` | Editing | Bearbeiten |
| `wiki_2_2_text` | Opens the note to edit; one Save writes title and text. | Öffnet die Notiz zum Ändern; ein Speichern schreibt Titel und Text. |
| `wiki_2_3_label` | [↩] [↪]  Undo and Redo | [↩] [↪]  Rückgängig, Wiederholen |
| `wiki_2_3_text` | Takes back or redoes a change, while editing. | Beim Bearbeiten: zurücknehmen oder wiederholen. |
| `wiki_2_4_label` | Right-click menu | Rechtsklickmenü |
| `wiki_2_4_text` | Copy; Paste too while editing. | Kopieren; beim Bearbeiten auch Einfügen. |
| `wiki_2_5_label` | Unsaved Changes | Ungespeicherte Änderungen |
| `wiki_2_5_text` | Asked before leaving an edited note: save or discard. | Vor dem Verlassen: speichern oder verwerfen? |
| `wiki_3_title` | Exchange | Austausch |
| `wiki_3_1_label` | Send | Senden |
| `wiki_3_1_text` | Writes the note to a file encrypted for one contact. | Schreibt die Notiz in eine Datei, verschlüsselt für einen Kontakt. |
| `wiki_3_2_label` | Get | Empfangen |
| `wiki_3_2_text` | Opens an .agasec exchange file. | Öffnet eine .agasec-Austauschdatei. |
| `wiki_3_3_label` | My Identity | Meine Identität |
| `wiki_3_3_text` | Your public key, to share; [Copy] copies it. | Ihr öffentlicher Schlüssel zum Teilen; [Kopieren] kopiert ihn. |
| `wiki_3_4_label` | Contacts | Kontakte |
| `wiki_3_4_text` | [Verify] asks you to confirm the fingerprint you checked. | [Prüfen] lässt den geprüften Fingerabdruck bestätigen. |
| `wiki_3_5_label` | Add Contact | Kontakt hinzufügen |
| `wiki_3_5_text` | A name and their agamem1… key. | Ein Name und der agamem1…-Schlüssel. |
| `wiki_3_note` | AgamemLock never sends files; you pass them on and verify each contact yourself. | AgamemLock versendet nie Dateien; Sie geben sie selbst weiter und prüfen jeden Kontakt. |
| `wiki_4_title` | Settings | Einstellungen |
| `wiki_4_1_label` | Auto-lock | Automatische Sperre |
| `wiki_4_1_text` | A countdown from unlock, not an idle timer. | Countdown ab Entsperren, kein Leerlauf-Timer. |
| `wiki_4_2_label` | Master Password | Master-Passwort |
| `wiki_4_2_text` | Changes the password the vault opens with. | Ändert das Passwort, das den Tresor öffnet. |
| `wiki_4_3_label` | TPM Protection | TPM-Schutz |
| `wiki_4_3_text` | Ties the vault to this computer's chip. | Bindet den Tresor an den Chip dieses PCs. |
| `wiki_4_4_label` | Backup vault | Tresor sichern |
| `wiki_4_4_text` | A copy that needs its password and recovery code. | Eine Kopie mit eigenem Passwort und Wiederherstellungscode. |
| `wiki_4_5_label` | Restore vault | Tresor wiederherstellen |
| `wiki_4_5_text` | Replaces the vault with a backup. | Ersetzt den Tresor durch eine Sicherung. |
| `wiki_4_6_label` | The flame | Die Flamme |
| `wiki_4_6_text` | Bottom-right; destroys the vault after two confirmations. | Unten rechts; vernichtet den Tresor nach zwei Bestätigungen. |
| `wiki_4_7_label` | Help row | Hilfezeile |
| `wiki_4_7_text` | Shortcuts, this wiki, and About. | Tastenkürzel, diese Übersicht und Info. |
| `wiki_4_8_label` | Vault Info | Tresor-Info |
| `wiki_4_8_text` | Usage, vault ID, creation date; copies the folder path. | Belegung, ID, Erstelldatum; kopiert den Ordnerpfad. |
| `wiki_4_9_label` | Screenshot prevention | Aufnahmeschutz |
| `wiki_4_9_text` | On by default, can be turned off in Settings; left out of captures. | Standardmäßig an; in Einstellungen abschaltbar. Fehlt in Aufnahmen. |
| `wiki_5_title` | Passwords | Passwörter |
| `wiki_5_1_label` | Every new password | Jedes neue Passwort |
| `wiki_5_1_text` | 12+ with A-Z, a-z, 0-9 and a symbol, or 20+ of anything. | 12+ mit A-Z, a-z, 0-9 und Symbol oder 20+ beliebige. |
| `wiki_5_2_label` | Never | Nie |
| `wiki_5_2_text` | One character 3 times in a row, or a non-ASCII character. | Ein Zeichen 3-mal in Folge oder ein Nicht-ASCII-Zeichen. |
| `wiki_6_title` | Status bar and always on | Statusleiste und dauerhaft Aktives |
| `wiki_6_1_label` | [🔒]  Lock | [🔒]  Sperren |
| `wiki_6_1_text` | Locks now and clears the clipboard. | Sperrt sofort und leert die Zwischenablage. |
| `wiki_6_2_label` | auto-lock countdown | Sperr-Countdown |
| `wiki_6_2_text` | Time left before the vault locks itself. | Zeit, bis der Tresor sich selbst sperrt. |
| `wiki_6_3_label` | Clipboard clears itself | Zwischenablage leert sich |
| `wiki_6_3_text` | 30 seconds after a copy, or at once on lock. | 30 Sekunden nach dem Kopieren oder sofort beim Sperren. |
| `wiki_6_5_label` | Wrong-password delay | Wartezeit nach falschem Passwort |
| `wiki_6_5_text` | Up to eight hours; the count is in the vault. | Bis zu acht Stunden; der Zähler liegt im Tresor. |
| `wiki_6_6_label` | Auto-lock countdown | Sperr-Countdown |
| `wiki_6_6_text` | Turns red in its last minute. | Wird in der letzten Minute rot. |
| `about_1_title` | What it is | Was es ist |
| `about_1_text` | An encrypted notepad: your notes in one encrypted file on this computer. Forget the master password and nobody can recover them — not you, not the author. | Ein verschlüsselter Notizblock: Ihre Notizen in einer verschlüsselten Datei auf diesem Computer. Vergessen Sie das Master-Passwort, kann sie niemand wiederherstellen – weder Sie noch der Autor. |
| `about_2_title` | Offline | Offline |
| `about_2_text` | No network code: no internet access, account, cloud or telemetry. | Kein Netzwerkcode: ohne Internet, Konto, Cloud oder Telemetrie. |
| `about_3_title` | Vault and backups | Tresor und Sicherungen |
| `about_3_text` | Argon2id (256 MiB per guess) and XChaCha20-Poly1305. A backup needs its own password and a recovery code; neither opens it alone. | Argon2id (256 MiB pro Versuch) und XChaCha20-Poly1305. Eine Sicherung braucht ein eigenes Passwort und einen Wiederherstellungscode; keins öffnet sie allein. |
| `about_4_title` | TPM binding | TPM-Bindung |
| `about_4_text` | Optional; ties the vault to this computer's TPM 2.0. It limits where the vault opens and is not a second factor. | Optional; bindet den Tresor an das TPM 2.0 dieses PCs. Das begrenzt, wo er sich öffnet, und ist kein zweiter Faktor. |
| `about_5_title` | Secure exchange | Sicherer Austausch |
| `about_5_text` | One note to one contact as an .agasec file: X25519 key agreement, signed with Ed25519, encrypted for their key alone. | Eine Notiz an einen Kontakt als .agasec-Datei: X25519-Schlüsseltausch, Ed25519-signiert, nur für dessen Schlüssel verschlüsselt. |
| `info_on` | On | An |
| `info_off` | Off | Aus |
| `about_footer` | Windows 10/11, x86-64 and ARM64 · Version {version} · Licence: {licence} · Author: Roman Ivat | Windows 10/11, x86-64/ARM64 · Version {version} · Lizenz: {licence} · Autor: Roman Ivat |
| `about_legal` | Free software: you may share and change it under GPL-3.0-only. It comes without any warranty and has not been independently audited; how you use it is your responsibility. | Freie Software (GPL-3.0-only), frei weiterzugeben und zu ändern. Ohne Gewährleistung, nicht unabhängig geprüft; die Nutzung verantworten Sie. |
| `step_label` | Step {x} of {n} | Schritt {x} von {n} |
| `note_edit` | Edit | Ändern |
| `note_save` | Save | Speich. |
| `editor_select_note` | Select a note from the list | Wählen Sie eine Notiz aus der Liste |
| `editor_hint` | Edit your note, then press Save. | Notiz bearbeiten, dann Speichern drücken. |
| `menu_copy` | Copy | Kopieren |
| `menu_paste` | Paste | Einfügen |
| `search_content` | Content | Inhalt |
| `search_hint` | Search… | Suchen… |
| `filter_tag_tooltip` | Show only the notes with one tag | Nur Notizen mit einem Tag zeigen |
| `filter_clear_tooltip` | Show every tag | Alle Tags zeigen |
| `content_search_notice` | ⚠ Content search active — a copy of every note is held in memory while enabled. | ⚠ Inhaltssuche aktiv – solange sie an ist, liegt eine Kopie jeder Notiz im Speicher. |
| `wait_until_unlock` | Wait until the unlock finishes. | Warten Sie, bis das Entsperren abgeschlossen ist. |
| `wait_until_create` | Wait until the new vault finishes. | Warten Sie, bis der neue Tresor erstellt ist. |
| `wait_until_open_backup` | Wait until opening the backup finishes. | Warten Sie, bis die Sicherung geöffnet ist. |
| `wait_until_restore` | Wait until the restore finishes. | Warten Sie, bis die Wiederherstellung abgeschlossen ist. |
| `wait_until_backup` | Wait until the backup finishes. | Warten Sie, bis die Sicherung abgeschlossen ist. |
| `wait_until_change_password` | Wait until the password change finishes. | Warten Sie, bis die Passwortänderung abgeschlossen ist. |
| `wait_until_enable_tpm` | Wait until enabling TPM protection finishes. | Warten Sie, bis der TPM-Schutz aktiviert ist. |
| `wait_until_disable_tpm` | Wait until disabling TPM protection finishes. | Warten Sie, bis der TPM-Schutz deaktiviert ist. |
| `settings_enable_capture` | Block Screen Capture | Bildschirmaufnahmen blockieren |
| `settings_disable_capture` | Allow Screen Capture | Bildschirmaufnahmen zulassen |
| `enable_capture_title` | Block Screen Capture | Bildschirmaufnahmen blockieren |
| `disable_capture_title` | Allow Screen Capture | Bildschirmaufnahmen zulassen |
| `capture_blocks` | While this vault is open, Windows hides the AgamemLock window from screenshots, screen recording and screen sharing. | Solange dieser Tresor geöffnet ist, blendet Windows das AgamemLock-Fenster in Screenshots, Bildschirmaufnahmen und Bildschirmfreigaben aus. |
| `capture_limits` | It cannot stop a camera or a phone pointed at the screen. Some systems refuse it — remote desktop, some virtual machines and drivers; the status bar then says so. | Gegen eine auf den Bildschirm gerichtete Kamera oder ein Handy hilft das nicht. Manche Systeme verweigern es (Remotedesktop, manche virtuellen Maschinen und Treiber); dann meldet es die Statusleiste. |
| `capture_stored` | The setting is kept inside the encrypted vault, so it travels with backups. With no vault open, nothing is hidden. | Die Einstellung liegt im verschlüsselten Tresor und geht daher mit jeder Sicherung mit. Ohne geöffneten Tresor wird nichts ausgeblendet. |
| `capture_enter_enable` | Enter master password to block screen capture: | Master-Passwort zum Blockieren: |
| `capture_on_state` | On — this window is hidden from screen capture | Aktiviert – dieses Fenster ist vor Aufnahmen verborgen |
| `capture_allowing` | Allowing screen capture lets screenshots, recordings and screen sharing show this window, notes included. | Wenn Sie Aufnahmen zulassen, zeigen Screenshots, Aufnahmen und Bildschirmfreigaben dieses Fenster samt Notizen. |
| `capture_enter_disable` | Enter master password to allow screen capture: | Master-Passwort zum Zulassen: |
| `capture_state_on` | Screen capture is blocked while this vault is open. | Bildschirmaufnahmen sind blockiert, solange dieser Tresor geöffnet ist. |
| `capture_state_off` | Screen capture is allowed. | Bildschirmaufnahmen sind zugelassen. |
| `capture_not_saved` | Not saved: the setting is unchanged. | Nicht gespeichert: Die Einstellung ist unverändert. |
| `wait_until_enable_capture` | Wait until blocking screen capture finishes. | Warten Sie, bis Bildschirmaufnahmen blockiert sind. |
| `wait_until_disable_capture` | Wait until allowing screen capture finishes. | Warten Sie, bis Bildschirmaufnahmen zugelassen sind. |
| `already_running` | AgamemLock is already running. | AgamemLock läuft bereits. |
| `already_running_with_file` | AgamemLock is already running. Please open the file from inside AgamemLock. | AgamemLock läuft bereits. Bitte öffnen Sie die Datei in AgamemLock. |
| `selftest_failed` | AgamemLock cannot start: this copy failed its cryptographic self-test, so it could not read or write vaults correctly. Your vault file has not been touched. Reinstall AgamemLock from the Microsoft Store. | AgamemLock kann nicht starten: Diese Kopie hat ihren kryptografischen Selbsttest nicht bestanden und könnte Tresore daher nicht korrekt lesen oder schreiben. Ihre Tresordatei wurde nicht verändert. Installieren Sie AgamemLock erneut aus dem Microsoft Store. |
| `window_failed` | AgamemLock could not open its window and has to close. Restart the computer, install the updates for Windows and for the graphics driver, and try again. Reason: {error} | AgamemLock konnte sein Fenster nicht öffnen und muss beendet werden. Starten Sie den Computer neu, installieren Sie die Updates für Windows und den Grafiktreiber und versuchen Sie es erneut. Grund: {error} |
| `file_and_error` | {name}: {error} | {name}: {error} |
| `core_err_auth` | Vault integrity verification failed. | Integritätsprüfung des Tresors fehlgeschlagen. |
| `core_err_malformed` | This file is not a readable AgamemLock vault. It may be damaged, incomplete, or not an AgamemLock file at all. | Diese Datei ist kein lesbarer AgamemLock-Tresor. Sie ist vielleicht beschädigt, unvollständig oder gar keine AgamemLock-Datei. |
| `core_err_recovery_code_required` | This backup needs its recovery code as well as the password. | Diese Sicherung braucht neben dem Passwort auch ihren Wiederherstellungscode. |
| `core_err_legacy_format` | This vault was created with an older version of AgamemLock and cannot be opened. Please create a new vault. | Dieser Tresor wurde mit einer älteren AgamemLock-Version erstellt und lässt sich nicht öffnen. Bitte erstellen Sie einen neuen Tresor. |
| `core_err_damaged_body` | The password is correct; this vault's contents are damaged. | Das Passwort ist richtig; der Inhalt dieses Tresors ist beschädigt. |
| `core_err_vault_damaged` | The password is correct; this vault file's contents are damaged. Recover from an interrupted save or vault-safety copy in the vault folder, or from a backup. | Das Passwort ist richtig; der Inhalt dieser Tresordatei ist beschädigt. Stellen Sie ihn aus einem unterbrochenen Speichern oder einer vault-safety-Kopie im Tresorordner oder aus einer Sicherung wieder her. |
| `core_err_wrong_password` | Wrong password. | Falsches Passwort. |
| `core_err_wrong_password_or_code` | The password or the recovery code is wrong. | Das Passwort oder der Wiederherstellungscode ist falsch. |
| `core_tpm_key_not_found` | TPM key not found. If the TPM was cleared, this vault cannot be recovered. | TPM-Schlüssel nicht gefunden. Wurde das TPM gelöscht, ist dieser Tresor nicht wiederherstellbar. |
| `core_hardware_bound` | This vault is hardware-bound to a different machine. | Dieser Tresor ist an die Hardware eines anderen Rechners gebunden. |
| `core_appdata_not_set` | APPDATA / LOCALAPPDATA environment variable not set | Umgebungsvariable APPDATA / LOCALAPPDATA nicht gesetzt |
| `core_cannot_read_vault` | cannot read vault: {error} | Tresor nicht lesbar: {error} |
| `core_vault_destroyed` | Not written: a panic wipe has destroyed this vault directory. | Nicht geschrieben: Eine Notlöschung hat diesen Tresorordner vernichtet. |
| `core_destination_is_vault` | Not saved: this file is the vault in use. Choose another name or folder. | Nicht gespeichert: Diese Datei ist der verwendete Tresor. Wählen Sie einen anderen Namen oder Ordner. |
| `core_copy_needs_name` | a copy needs a file name | eine Kopie braucht einen Dateinamen |
| `core_cannot_create_copy` | cannot create the copy: {error} | Kopie kann nicht erstellt werden: {error} |
| `core_cannot_copy` | cannot copy: {error} | Kopieren nicht möglich: {error} |
| `core_copy_names_taken` | every name for a copy made this second is taken ({n} tried) | alle Namen für eine Kopie aus dieser Sekunde sind belegt ({n} versucht) |
| `core_atomic_rename_failed` | atomic rename failed: {error} | atomares Umbenennen fehlgeschlagen: {error} |
| `core_cannot_create_vault_dir` | cannot create vault directory: {error} | Tresorordner kann nicht erstellt werden: {error} |
| `core_cannot_set_dir_permissions` | cannot set directory permissions: {error} | Ordnerberechtigungen können nicht gesetzt werden: {error} |
| `core_cannot_create_temp` | cannot create temp file: {error} | temporäre Datei kann nicht erstellt werden: {error} |
| `core_cannot_write_temp` | cannot write temp file: {error} | temporäre Datei kann nicht geschrieben werden: {error} |
| `core_fsync_failed` | fsync failed: {error} | fsync fehlgeschlagen: {error} |
| `core_cannot_create_dir` | cannot create directory: {error} | Ordner kann nicht erstellt werden: {error} |
| `core_destination_needs_name` | a destination needs a file name | ein Ziel braucht einen Dateinamen |
| `core_cannot_create_file` | cannot create file: {error} | Datei kann nicht erstellt werden: {error} |
| `core_cannot_write_file` | cannot write file: {error} | Datei kann nicht geschrieben werden: {error} |
| `core_vault_dir_unresolved` | the vault directory did not resolve: {error} | der Tresorordner ließ sich nicht ermitteln: {error} |
| `core_vault_file_unreadable` | a vault-format file in the vault directory could not be read | eine Datei im Tresorformat im Tresorordner war nicht lesbar |
| `core_vault_dir_unlisted` | the vault directory could not be listed: {error} | der Tresorordner ließ sich nicht auflisten: {error} |
| `core_vault_dir_entry_unreadable` | a vault directory entry could not be read: {error} | ein Eintrag im Tresorordner war nicht lesbar: {error} |
| `core_vault_file_bad_header` | a vault-format file in the vault directory has an unreadable header | eine Datei im Tresorformat im Tresorordner hat einen unlesbaren Header |
| `core_vault_rewritten` | Not saved: the vault file was changed after this session opened it (a new password, a TPM change or a restore). Lock and unlock again to continue. | Nicht gespeichert: Die Tresordatei wurde geändert, nachdem diese Sitzung sie geöffnet hat (neues Passwort, TPM-Änderung oder Wiederherstellung). Sperren und entsperren Sie, um fortzufahren. |
| `core_not_tpm_protected` | This vault is not TPM-protected. | Dieser Tresor ist nicht TPM-geschützt. |
| `core_invalid_vault_name` | Invalid vault name | Ungültiger Tresorname |
| `core_invalid_tpm_key_name` | Invalid TPM key name | Ungültiger TPM-Schlüsselname |
| `core_code_and_hardware` | a container cannot require a recovery code and be hardware-bound | ein Container kann nicht zugleich einen Wiederherstellungscode verlangen und hardwaregebunden sein |
| `core_cannot_move_recovered` | cannot move the recovered save: {error} | das wiederhergestellte Speichern lässt sich nicht verschieben: {error} |
| `core_cannot_remove_temp` | cannot remove the temp file: {error} | temporäre Datei kann nicht entfernt werden: {error} |
| `core_temp_changed` | the temp file changed after it was read | die temporäre Datei hat sich nach dem Lesen geändert |
| `core_copy_not_read_back` | {why}; the copy at {path} could not be read back | {why}; die Kopie unter {path} ließ sich nicht zurücklesen |
| `core_copy_kept` | {why}; the copy at {path} was kept: it is the only file holding those bytes | {why}; die Kopie unter {path} wurde behalten: Nur sie enthält diese Bytes |
| `core_interrupted_save_not_moved` | Your password opens a save that was interrupted, but it could not be put in place, so nothing was changed and this attempt was counted. Check that the vault folder can be written, then try again. | Ihr Passwort öffnet ein unterbrochenes Speichern, das sich aber nicht einsetzen ließ. Daher wurde nichts geändert, und dieser Versuch wurde gezählt. Prüfen Sie, ob der Tresorordner beschreibbar ist, und versuchen Sie es erneut. |
| `core_interrupted_save_not_promoted` | A save that was interrupted could not be put in place, so your vault was opened as it stands. The interrupted save is still beside it: the next unlock tries again, and a save before then replaces it. | Ein unterbrochenes Speichern ließ sich nicht einsetzen, daher wurde Ihr Tresor so geöffnet, wie er ist. Das unterbrochene Speichern liegt weiter daneben: Das nächste Entsperren versucht es erneut, und ein Speichern vorher ersetzt es. |
| `core_promotion_declined` | Nothing was changed: the vault in place was not replaced and the interrupted save was left where it is. Try the password the vault in place opens with. | Nichts wurde geändert: Der vorhandene Tresor wurde nicht ersetzt, das unterbrochene Speichern blieb, wo es ist. Versuchen Sie das Passwort, mit dem sich der vorhandene Tresor öffnet. |
| `core_interrupted_save_left` | An interrupted save beside your vault could not be moved. Your next save replaces it. | Ein unterbrochenes Speichern neben Ihrem Tresor ließ sich nicht verschieben. Ihr nächstes Speichern ersetzt es. |
| `core_recovered_old_kept` | Interrupted save recovered. Old vault kept as {name}. | Unterbrochenes Speichern wiederhergestellt. Alter Tresor als {name} behalten. |
| `core_older_save_kept` | An older interrupted save was found; kept as {name}. | Ein älteres unterbrochenes Speichern wurde gefunden; als {name} behalten. |
| `core_unreadable_save_kept` | An unreadable interrupted save was kept as {name}. | Ein unlesbares unterbrochenes Speichern wurde als {name} behalten. |
| `core_save_restored` | A save was interrupted. The complete copy left beside your vault has been restored — enter your password to check it. | Ein Speichervorgang wurde unterbrochen. Die vollständige Kopie neben Ihrem Tresor wurde wiederhergestellt – geben Sie Ihr Passwort ein, um sie zu prüfen. |
| `core_save_restored_from` | A save was interrupted. The complete copy from {date} has been restored — enter your password to check it. | Ein Speichervorgang wurde unterbrochen. Die vollständige Kopie vom {date} wurde wiederhergestellt – geben Sie Ihr Passwort ein, um sie zu prüfen. |
| `core_invalid_public_key` | invalid public key: {error} | ungültiger öffentlicher Schlüssel: {error} |
| `core_signature_failed` | signature verification failed | Signaturprüfung fehlgeschlagen |
| `core_key_prefix` | Key must start with 'agamem1' | Der Schlüssel muss mit „agamem1“ beginnen |
| `core_invalid_base58` | invalid base58: {error} | ungültiges Base58: {error} |
| `core_key_length` | expected 64 bytes, got {n} | 64 Bytes erwartet, {n} erhalten |
| `core_not_enough_memory` | Not enough memory to unlock. AgamemLock needs about {mib} MiB free to derive the vault key. Close some applications and try again. | Nicht genug Speicher zum Entsperren. AgamemLock braucht etwa {mib} MiB freien Speicher, um den Tresorschlüssel abzuleiten. Schließen Sie einige Programme und versuchen Sie es erneut. |
| `core_clipboard_access_failed` | clipboard access failed: {error} | Zugriff auf die Zwischenablage fehlgeschlagen: {error} |
| `core_clipboard_read_failed` | clipboard read failed: {error} | Lesen der Zwischenablage fehlgeschlagen: {error} |
| `core_clipboard_clear_failed` | clipboard clear failed: {error} | Leeren der Zwischenablage fehlgeschlagen: {error} |
| `core_vault_file_gone` | a vault-format file in the vault directory was gone before it could be read | eine Datei im Tresorformat im Tresorordner verschwand, bevor sie gelesen werden konnte |
| `core_vault_file_unopened` | a vault-format file in the vault directory could not be opened | eine Datei im Tresorformat im Tresorordner ließ sich nicht öffnen |
| `core_encryption_failed` | encryption failed | Verschlüsselung fehlgeschlagen |
| `core_tag_mismatch` | decryption failed: authentication tag mismatch | Entschlüsselung fehlgeschlagen: Authentifizierungs-Tag stimmt nicht |
| `core_code_length` | A recovery code has {chars} characters; this one has {found}. | Ein Wiederherstellungscode hat {chars} Zeichen; dieser hat {found}. |
| `core_code_symbol` | That is not a recovery code: it contains a character no code uses. | Das ist kein Wiederherstellungscode: Er enthält ein Zeichen, das kein Code verwendet. |
| `core_code_not_canonical` | That is not a recovery code this application could have produced. | Das ist kein Wiederherstellungscode, den diese Anwendung erzeugt haben könnte. |
| `core_code_check` | That recovery code has a typing mistake in it. Check it and try again. | Dieser Wiederherstellungscode enthält einen Tippfehler. Prüfen Sie ihn und versuchen Sie es erneut. |
| `core_vault_full` | Vault is full (max {max} notes). | Tresor ist voll (max. {max} Notizen). |
| `core_title_too_long` | Title must be {max} characters or fewer. | Der Titel darf höchstens {max} Zeichen haben. |
| `core_title_empty` | Title must not be empty. | Der Titel darf nicht leer sein. |
| `core_content_too_long` | Content must be {max} characters or fewer. | Der Inhalt darf höchstens {max} Zeichen haben. |
| `core_note_not_found` | Note not found. | Notiz nicht gefunden. |
| `core_duplicate_title` | A note with this name already exists. | Eine Notiz mit diesem Namen existiert bereits. |
| `core_contacts_full` | Contact book is full (max {max} contacts). | Das Kontaktbuch ist voll (max. {max} Kontakte). |
| `core_contact_name_too_long` | Contact name must be {max} characters or fewer. | Der Kontaktname darf höchstens {max} Zeichen haben. |
| `core_tag_name_too_long` | A tag name must be {max} characters or fewer. | Ein Tag-Name darf höchstens {max} Zeichen haben. |
| `core_duplicate_tag` | Two tags cannot have the same name. | Zwei Tags dürfen nicht denselben Namen haben. |
| `core_vault_implausibly_large` | vault file is implausibly large | Tresordatei ist unplausibel groß |
| `core_cannot_read_vault_file` | cannot read vault file: {error} | Tresordatei nicht lesbar: {error} |
| `core_not_a_container` | the vault file is not a readable container | die Tresordatei ist kein lesbarer Container |
| `core_cannot_open_vault_file` | cannot open vault file: {error} | Tresordatei kann nicht geöffnet werden: {error} |
| `core_cannot_seek_vault_file` | cannot seek vault file: {error} | Positionieren in der Tresordatei nicht möglich: {error} |
| `core_cannot_write_trailer` | cannot write counter trailer: {error} | Versuchszähler kann nicht geschrieben werden: {error} |
| `core_cannot_truncate_vault_file` | cannot truncate vault file: {error} | Tresordatei kann nicht gekürzt werden: {error} |
| `core_fsync_vault_file_failed` | fsync vault file failed: {error} | fsync der Tresordatei fehlgeschlagen: {error} |
| `core_cannot_stat_vault_file` | cannot stat vault file: {error} | Tresordatei kann nicht abgefragt werden: {error} |
| `core_unchargeable` | The vault file cannot be written, so this attempt cannot be recorded. Restore write access to the vault file, then try again. | Die Tresordatei ist nicht beschreibbar, daher kann dieser Versuch nicht erfasst werden. Stellen Sie den Schreibzugriff auf die Tresordatei wieder her und versuchen Sie es erneut. |
| `core_not_a_container_long` | The vault file is damaged: it is not a readable AgamemLock vault. Restore from a backup to recover it. | Die Tresordatei ist beschädigt: Sie ist kein lesbarer AgamemLock-Tresor. Stellen Sie sie aus einer Sicherung wieder her. |
| `core_no_machine_id` | this machine has no stable identifier to key the counter with | dieser Rechner hat keine stabile Kennung als Schlüssel für den Zähler |
| `core_pw_ascii_note` | ASCII only, because a password typed under a different keyboard layout would not match when you need it most. | Nur ASCII: Ein unter einem anderen Tastaturlayout getipptes Passwort passt sonst gerade dann nicht, wenn es zählt. |
| `core_pw_too_short` | Minimum 12 characters, or 20 with no other rules | Mindestens 12 Zeichen oder 20 ohne weitere Regeln |
| `core_pw_not_ascii` | ASCII only (English letters, digits, symbols) | Nur ASCII (englische Buchstaben, Ziffern, Symbole) |
| `core_pw_no_upper` | Needs an uppercase letter (A-Z) | Großbuchstabe nötig (A-Z) |
| `core_pw_no_lower` | Needs a lowercase letter (a-z) | Kleinbuchstabe nötig (a-z) |
| `core_pw_no_digit` | Needs a digit (0-9) | Ziffer nötig (0-9) |
| `core_pw_no_special` | Needs a special character (!@# ...) | Sonderzeichen nötig (!@# ...) |
| `core_pw_repeated` | No character 3 times in a row (aaa, 111) | Kein Zeichen 3-mal in Folge (aaa, 111) |
| `core_pw_rule_length` | At least 12 characters, or 20 with no other rules | Mindestens 12 Zeichen oder 20 ohne weitere Regeln |
| `core_pw_rule_upper` | One uppercase letter (A-Z) | Ein Großbuchstabe (A-Z) |
| `core_pw_rule_lower` | One lowercase letter (a-z) | Ein Kleinbuchstabe (a-z) |
| `core_pw_rule_digit` | One digit (0-9) | Eine Ziffer (0-9) |
| `core_pw_rule_special` | One special character  (!@# ...) | Ein Sonderzeichen  (!@# ...) |
| `core_pw_rule_repeat` | No character 3 times in a row | Kein Zeichen 3-mal in Folge |
| `core_capture_warning` | Screen capture is not blocked: this window can be captured or shared. Vault still open. | Bildschirmaufnahme nicht blockiert: Dieses Fenster kann aufgenommen oder geteilt werden. Tresor noch offen. |
| `core_tpm_not_available` | TPM 2.0 is not available on this machine | TPM 2.0 ist auf diesem Rechner nicht verfügbar |
| `core_tpm_seal_failed` | TPM seal failed: {error} | TPM-Versiegelung fehlgeschlagen: {error} |
| `core_hardware_bound_detail` | This vault is hardware-bound to a different machine. ({error}) | Dieser Tresor ist an die Hardware eines anderen Rechners gebunden. ({error}) |
| `core_tpm_delete_failed` | TPM key deletion failed: {error} | Löschen des TPM-Schlüssels fehlgeschlagen: {error} |
| `core_tpm_not_owned` | TPM key left in place: it could not be shown to be one AgamemLock created | TPM-Schlüssel belassen: Es ließ sich nicht zeigen, dass AgamemLock ihn erstellt hat |
| `core_tpm_unseal_failed` | Decryption failed — wrong machine or TPM cleared | Entschlüsselung fehlgeschlagen – falscher Rechner oder TPM gelöscht |
| `core_wipe_stat` | wipe: cannot stat: {error} | Löschen: Abfrage nicht möglich: {error} |
| `core_wipe_delete` | wipe: cannot delete: {error} | Löschen: Entfernen nicht möglich: {error} |
| `core_wipe_rewind` | wipe: cannot rewind: {error} | Löschen: Zurückspulen nicht möglich: {error} |
| `core_wipe_write` | wipe: write error: {error} | Löschen: Schreibfehler: {error} |
| `core_wipe_flush` | wipe: flush error: {error} | Löschen: Fehler beim Leeren des Puffers: {error} |
| `core_wipe_sync` | wipe: sync error: {error} | Löschen: Synchronisierungsfehler: {error} |
| `core_wipe_open` | wipe: cannot open: {error} | Löschen: Öffnen nicht möglich: {error} |
| `core_cannot_create_safety` | cannot create safety backup: {error} | Sicherheitskopie kann nicht erstellt werden: {error} |
| `core_exchange_too_large` | This exchange file is too large: a single-note .agasec file is at most 1 MiB. | Diese Austauschdatei ist zu groß: Eine .agasec-Datei mit einer Notiz hat höchstens 1 MiB. |
| `core_exchange_decrypt_failed` | decryption failed — wrong key or tampered file | Entschlüsselung fehlgeschlagen – falscher Schlüssel oder manipulierte Datei |
| `core_exchange_payload_too_large` | exchange payload too large for a single note | Austauschinhalt zu groß für eine einzelne Notiz |
| `core_exchange_invalid_note` | invalid note: {error} | ungültige Notiz: {error} |
| `core_exchange_old_format` | This file uses the old ZELDASEC format which is no longer supported. Ask the sender to re-send using the updated AgamemLock. | Diese Datei nutzt das alte ZELDASEC-Format, das nicht mehr unterstützt wird. Bitten Sie den Absender, sie mit dem aktuellen AgamemLock neu zu senden. |
| `core_exchange_too_short` | file too short | Datei zu kurz |
| `core_exchange_file_too_large` | file too large for a single-note exchange file | Datei zu groß für eine Austauschdatei mit einer Notiz |
| `core_exchange_not_agasec` | not an AGASEC file | keine AGASEC-Datei |
| `core_exchange_version` | unsupported AGASEC version: {version} | nicht unterstützte AGASEC-Version: {version} |
| `core_exchange_not_addressed` | this file is not addressed to you | diese Datei ist nicht an Sie adressiert |
| `core_exchange_replay_window` | message timestamp outside the ±7-day replay window | Zeitstempel der Nachricht außerhalb des Wiederholungsschutzfensters von ±7 Tagen |

## The Store listing

From `packaging/STORE_LISTING.md`: each field in English, then in Deutsch.

### Copyright and trademark info

English:

```text
© 2026 Roman Ivat. Free software under GPL-3.0-only.
```

Deutsch:

```text
© 2026 Roman Ivat. Freie Software unter GPL-3.0-only.
```

### Description

English:

```text
AgamemLock is an offline encrypted notepad for Windows. It keeps what you would rather not put in a cloud notes app — passwords, private notes — in one encrypted file on your own computer.

There is no account, no sign-in, no cloud and no sync. The app contains no network code: it is built not to connect to the internet.

By design, the vault opens only with your master password, and its notes are decrypted only in memory while the app is open. If you forget the master password, nobody can recover the vault — not you and not the author. Write it down, keep it somewhere safe, and keep a backup.

What you can do:
• Write up to 999 notes, find them by title or content, and organise them with seven coloured tags.
• Send one note to one contact as an encrypted .agasec file. It is encrypted for that contact alone and signed with your identity key. No shared password is needed, and AgamemLock does not send the file for you: you pass it on yourself.
• Back up the whole vault. A backup is encrypted so that opening it needs both its password and the recovery code shown when you make it.
• Optionally bind the vault to this computer's TPM 2.0, so that, by design, the vault file does not open on another computer. It limits where the vault opens; it is not a second factor.
• Screen-capture blocking, on by default: while the vault is open, AgamemLock asks Windows to leave its window out of screenshots, screen recordings and screen sharing. You can turn it off in Settings. It cannot stop a camera pointed at the screen, and some systems refuse it (remote desktop, some virtual machines); the app then tells you.
• The vault locks itself a set time after you unlock it. AgamemLock asks Windows, where it can, to keep copied text out of clipboard history, and clears it after 30 seconds or when the vault locks, unless you have copied something else since.
• Panic Wipe deletes the vault and its copies from the app's folder after two confirmations.

What it is not: AgamemLock is not a password manager. It has no browser autofill, no attachments and no two-factor codes. Notes in Chinese, Korean, Arabic, Hebrew, Thai or Hindi are kept whole, but their letters are shown as boxes; Japanese is shown in the Japanese interface.

AgamemLock has not undergone an independent security audit, and no software can be guaranteed free of vulnerabilities.

The app is free and is provided without support. The author has no obligation to provide support, updates, fixes or any particular feature, or to keep the app available. You are responsible for making sure that possessing and using encryption software is lawful where you are. You are responsible for what you store and share with AgamemLock and for using it lawfully. The author has no access to, and no control over, your notes or the files you send.

AgamemLock is free and open-source software under the GNU General Public License, version 3: its source code is public, and it is provided without warranty.

The publisher has no access to your notes, passwords or keys. If you forget the master password, or lose a backup's password or its recovery code, that data cannot be recovered by anyone, including the publisher. Keeping your device and your Windows account secure is your responsibility.

Before you uninstall: uninstalling deletes the vault with the app. Make a backup first, and turn TPM protection off if it is on.

Available in English, Spanish, Ukrainian, German, Italian and Japanese.
```

Deutsch:

```text
AgamemLock ist ein verschlüsselter Offline-Notizblock für Windows. Er bewahrt auf, was Sie lieber nicht in einer Cloud-Notiz-App ablegen – Passwörter, private Notizen –, und zwar in einer einzigen verschlüsselten Datei auf Ihrem eigenen Computer.

Es gibt kein Konto, keine Anmeldung, keine Cloud und keine Synchronisierung. Die App enthält keinen Netzwerkcode: Sie ist so gebaut, dass sie sich nicht mit dem Internet verbindet.

Der Tresor öffnet sich konstruktionsbedingt nur mit Ihrem Master-Passwort, und seine Notizen werden nur im Arbeitsspeicher entschlüsselt, solange die App geöffnet ist. Wenn Sie das Master-Passwort vergessen, kann niemand den Tresor wiederherstellen – weder Sie noch der Autor. Schreiben Sie es auf, bewahren Sie es sicher auf und legen Sie eine Sicherung an.

Was Sie tun können:
• Bis zu 999 Notizen schreiben, nach Titel oder Inhalt finden und mit sieben farbigen Tags ordnen.
• Eine Notiz als verschlüsselte .agasec-Datei an einen Kontakt senden. Sie ist nur für diesen Kontakt verschlüsselt und mit Ihrem Identitätsschlüssel signiert. Ein gemeinsames Passwort ist nicht nötig, und AgamemLock verschickt die Datei nicht für Sie: Sie geben sie selbst weiter.
• Den ganzen Tresor sichern. Eine Sicherung ist so verschlüsselt, dass zum Öffnen sowohl ihr Passwort als auch der Wiederherstellungscode nötig sind, der beim Erstellen angezeigt wird.
• Den Tresor auf Wunsch an das TPM 2.0 dieses Computers binden, damit sich die Tresordatei konstruktionsbedingt auf keinem anderen Computer öffnet. Das beschränkt, wo sich der Tresor öffnet; es ist kein zweiter Faktor.
• Blockieren von Bildschirmaufnahmen, standardmäßig aktiviert: Solange der Tresor geöffnet ist, bittet AgamemLock Windows, sein Fenster bei Screenshots, Bildschirmaufzeichnungen und Bildschirmfreigabe auszulassen. Sie können es in den Einstellungen ausschalten. Eine auf den Bildschirm gerichtete Kamera hält das nicht auf, und manche Systeme lehnen es ab (Remotedesktop, manche virtuellen Maschinen); die App zeigt das dann an.
• Der Tresor sperrt sich eine festgelegte Zeit nach dem Entsperren selbst. AgamemLock bittet Windows, wo möglich, kopierten Text aus dem Zwischenablageverlauf herauszuhalten, und löscht ihn nach 30 Sekunden oder beim Sperren des Tresors, sofern Sie nicht inzwischen etwas anderes kopiert haben.
• Die Notlöschung entfernt den Tresor und seine Kopien nach zwei Bestätigungen aus dem Ordner der App.

Was es nicht ist: AgamemLock ist kein Passwort-Manager. Es gibt kein automatisches Ausfüllen im Browser, keine Anhänge und keine Zwei-Faktor-Codes. Notizen auf Chinesisch, Koreanisch, Arabisch, Hebräisch, Thai oder Hindi bleiben vollständig erhalten, ihre Zeichen erscheinen aber als Kästchen; Japanisch wird in der japanischen Oberfläche angezeigt.

AgamemLock wurde keinem unabhängigen Sicherheitsaudit unterzogen, und bei keiner Software lässt sich garantieren, dass sie frei von Schwachstellen ist.

Die App ist kostenlos und wird ohne Support bereitgestellt. Der Autor ist nicht verpflichtet, Support, Updates, Fehlerbehebungen oder bestimmte Funktionen bereitzustellen oder die App verfügbar zu halten. Sie sind dafür verantwortlich, dass Besitz und Nutzung von Verschlüsselungssoftware dort, wo Sie sich befinden, rechtmäßig sind. Sie sind dafür verantwortlich, was Sie mit AgamemLock speichern und weitergeben, und dafür, es rechtmäßig zu nutzen. Der Autor hat keinen Zugriff auf Ihre Notizen und die Dateien, die Sie senden, und keine Kontrolle darüber.

AgamemLock ist freie Open-Source-Software unter der GNU General Public License, Version 3: Der Quellcode ist öffentlich, und die App wird ohne Gewährleistung bereitgestellt.

Der Herausgeber hat keinen Zugriff auf Ihre Notizen, Passwörter oder Schlüssel. Wenn Sie das Master-Passwort vergessen oder das Passwort einer Sicherung oder ihren Wiederherstellungscode verlieren, kann niemand diese Daten wiederherstellen, auch nicht der Herausgeber. Für die Sicherheit Ihres Geräts und Ihres Windows-Kontos sind Sie selbst verantwortlich.

Vor dem Deinstallieren: Beim Deinstallieren wird auch der Tresor gelöscht. Legen Sie zuerst eine Sicherung an und schalten Sie den TPM-Schutz aus, falls er aktiviert ist.

Verfügbar auf Englisch, Spanisch, Ukrainisch, Deutsch, Italienisch und Japanisch.
```

### Keywords

English:

```text
encrypted notes
offline notepad
secure notes
encryption
private notes
note vault
secure exchange
```

Deutsch:

```text
verschlüsselte Notizen
Offline-Notizblock
Verschlüsselung
private Notizen
Tresor
sichere Notizen
sicherer Austausch
```

### Product features

English:

```text
Offline: no account, no cloud, no sync, no network code
One encrypted vault file on your computer, by design opened only with your master password
Up to 999 notes, search by title or content, seven coloured tags
Send one note to one contact as a signed, encrypted .agasec file
Vault backups encrypted with both a password and a recovery code
Optional TPM 2.0 binding to this computer
Screen-capture blocking while the vault is open, on by default; can be turned off in Settings
Auto-lock, and copied text cleared from the clipboard after 30 seconds
Panic Wipe, after two confirmations
English, Spanish, Ukrainian, German, Italian and Japanese
```

Deutsch:

```text
Offline: kein Konto, keine Cloud, keine Synchronisierung, kein Netzwerkcode
Eine verschlüsselte Tresordatei auf Ihrem Computer, die konstruktionsbedingt nur Ihr Master-Passwort öffnet
Bis zu 999 Notizen, Suche nach Titel oder Inhalt, sieben farbige Tags
Eine Notiz als signierte, verschlüsselte .agasec-Datei an einen Kontakt senden
Sicherungen, verschlüsselt mit Passwort und Wiederherstellungscode
Optionale Bindung an das TPM 2.0 dieses Computers
Blockieren von Bildschirmaufnahmen, solange der Tresor geöffnet ist: standardmäßig aktiviert, in den Einstellungen abschaltbar
Automatische Sperre; kopierter Text wird nach 30 Sekunden aus der Zwischenablage gelöscht
Notlöschung nach zwei Bestätigungen
Englisch, Spanisch, Ukrainisch, Deutsch, Italienisch und Japanisch
```

### Short description

English:

```text
An offline encrypted notepad for Windows. Your notes stay in one encrypted file on your own computer: no account, no cloud, no network code. Send one note, encrypted and signed, to one contact, and keep backups protected by a recovery code.
```

Deutsch:

```text
Ein verschlüsselter Offline-Notizblock für Windows. Ihre Notizen bleiben in einer verschlüsselten Datei auf Ihrem Computer: kein Konto, keine Cloud, kein Netzwerkcode. Senden Sie eine Notiz verschlüsselt an einen Kontakt; Sicherungen schützt ein Wiederherstellungscode.
```

