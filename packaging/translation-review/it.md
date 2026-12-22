# Translation review — Italiano

This file is the Italiano interface and Store listing laid out for a reviewer:
below the marker, every catalogue key with the English beside it, then the
listing field by field. That part is generated from `src/i18n/it.rs` and
`packaging/STORE_LISTING.md` and checked against them on every test run
(`release::the_translation_review_files_are_current`); these notes above it
are kept as written. `I18N-02` stays open until a native speaker has read it.

## Review

**2026-12-22, catalogue — two new keys, `lock_title_not_saved` and `lock_file_window_open`.** What the lock screen says when a lock saved the text being edited but could not use its new title (`BUG-35`), and when the vault locked with one of Windows' file windows still open (`SEC-03`). Machine-checked for meaning against the English; terminology from this catalogue; part of the native-speaker review (`I18N-02`).

**2026-12-21, catalogue — two new keys, `window_failed` and `core_destination_is_vault`.** The message box shown when the application's window cannot be created (`BUG-21`), and the refusal to save a backup or an exchange file over the vault in use (`BUG-22`). Machine-checked for meaning against the English; terminology from this catalogue; part of the native-speaker review (`I18N-02`).

**2026-12-15, catalogue and Store listing — screen-capture protection on by default (`N3`, owner's decision of that date).** A new vault now starts with screen-capture protection on, and it can be turned off in Settings; every text that said it was off by default now says so. Changed in the catalogue: `wiki_4_9_text` (the Features wiki's Screenshot prevention line). English: "Off by default; when on, captures leave this window out." → "On by default, can be turned off in Settings; left out of captures." Before: «Spento di default; se attivo, esclude la finestra dalle acquisizioni.» After: «Attivo di default; si spegne in Impostazioni. Fuori dalle acquisizioni.» «Fuori dalle acquisizioni» keeps the fact under the row's own label («Blocco acquisizioni»); «esclude la finestra dalle acquisizioni» did not fit one row beside the new default and the Settings clause. Changed in the Store listing: the description's screen-capture bullet — now on by default, AgamemLock *asks* Windows to leave its window out (design wording, as the clipboard bullet already said it), and it can be turned off in Settings; the camera and remote-desktop / virtual-machine limits are kept word for word: «Blocco dell’acquisizione dello schermo, attivo di default: … AgamemLock chiede a Windows di escludere la sua finestra da screenshot, registrazioni e condivisione dello schermo. Puoi disattivarlo in Impostazioni. …»; and the product feature: «Blocco dell’acquisizione dello schermo mentre la cassaforte è aperta: attivo di default, disattivabile in Impostazioni». No other key changed. Fits measured (`window::tests::every_shipped_language_fits_every_slot`, every Wiki line one row in all six languages); the listing limits by `release::the_store_listing_fits_the_fields_it_is_pasted_into`. Machine-checked for meaning; part of the native-speaker review (`I18N-02`).

**2026-12-08, Store listing — two disclaimers in the description (`DIS-01`, owner's decision (a)).** A new paragraph after the "not audited" one: the app is free and provided without support or any obligation to update it, and the user is responsible for the lawfulness of encryption software where they are. The English is the approved wording of the 2026-12-07 terms (sections 8 and 12), word for word; the translation uses this listing's own words for the app and the author. Machine-checked for meaning; part of the native-speaker review (`I18N-02`).

**2026-12-08, catalogue — Get takes only `.agasec` (`IMP-01`).** The single-note `.agamemlock` import is gone, and with it 14 keys (the Import note window, its busy and wait lines, its status lines and two core messages). One new key, `status_get_vault_file`: the status line when a vault-format file is picked in Get. English: "This is a vault file, not an .agasec exchange file. To open a backup, use Restore vault." Translation: «È un file della cassaforte, non un file di scambio .agasec. Per aprire un backup usa Ripristina cassaforte.» `wiki_3_2_text` (the Features wiki's Get line) no longer names an `.agamemlock` note export: English "Opens an .agasec exchange file.", translation «Apre un file di scambio .agasec.» Terms from this catalogue (`settings_restore`, `core_exchange_too_large`). Machine-checked for meaning; part of the native-speaker review (`I18N-02`).

**2026-12-08, catalogue — design, not outcome, in `wiki_3_1_text` (`CLM-02`).** The Features wiki's Send line said who alone can open an exchange file; like `about_5_text` on 2026-12-07, it now says what the file is encrypted for. English: "Writes the note to a file only one contact can open." → "Writes the note to a file encrypted for one contact." Before: «Scrive la nota in un file che solo un contatto può aprire.» After: «Scrive la nota in un file cifrato per un contatto.» Machine-checked for meaning; part of the native-speaker review (`I18N-02`).

**2026-12-07, catalogue — one new key, `selftest_failed`.** The message box a failed startup self-test now shows before the process exits (until then the window vanished without a word). Machine-checked for meaning against the English; terminology from this catalogue (vault, Microsoft Store); part of the native-speaker review.

**2026-12-07, catalogue — button names without "Secure" (owner's decision).** `send_title` ("Send Note"), `safety_secure_delete` ("Delete") and `leftovers_delete_all` ("Delete All") dropped the word for "securely"; each translation now uses this catalogue's own words for "send", "note" and "delete" (`send_button`, `delete_button`), so the same action has the same name everywhere. Fits measured; part of the native-speaker review.

**2026-12-07, catalogue — design, not outcome, in three strings.** On the same instructions, and against the new English: `about_5_text` says an `.agasec` note is encrypted for the contact's key alone (was: opened only with their key); `recovery_code_intro` says the backup is encrypted with its password and this code (was: opens only with them), keeping disclaimer 1's "not even the author"; `status_safety_deleted` says the safety copy was overwritten and deleted (was: securely deleted — on SSD/NVMe the overwrite cannot reach the drive's own older copies, as `CLM-01` already says for notes). Machine-checked for meaning; fits measured by the fit tests; part of the native-speaker review.

**2026-12-07, Store listing — honest claims, user responsibility and copyright only.** On the owner's instructions of that date (pre-release audit), and against the English: (1) sentences that stated who can open a vault, a backup or an `.agasec` file as an outcome now state it as design ("by design", "is encrypted for that contact alone", "is encrypted so that opening it needs both"), and "never connects to the internet" became "is built not to connect"; (2) every description gained the user-responsibility paragraph (the publisher has no access to notes, passwords or keys; a forgotten master password or a lost backup password or recovery code is unrecoverable by anyone, the publisher included; the device and the Windows account are the user's to keep secure), checked in every language by `release::every_description_states_the_users_responsibility`; (3) the copyright field is the copyright line only — the English Windows trademark legend was removed. "Publisher" is rendered as the word the Microsoft Store itself uses for the listing's publisher in this language. These sentences are machine-checked for meaning only and are part of the native-speaker review (`I18N-02`). The security and legal sentences are now checked against `packaging/PRIVACY.md` and the Microsoft Store Standard Application License Terms (`LIC-03`, decision (a)): the product's own end-user terms were withdrawn.

**2026-12-06, fidelity review against the English (outcome 9).** This pass is mandatory before the first submission; under decision `D8`, the native-speaker review follows after it.

Scope: every key in `src/i18n/it.rs`, 625 strings and 3 plurals, and every field of the listing in `packaging/STORE_LISTING.md`. Each was checked against the English source, without relying on the earlier verdicts below, for:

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

Verdict: Accurate and natural. The faults were small drops («ciascuno», «di recupero», «caratteri», «del messaggio»), objectless «per bloccare» / «per consentire», and «Testo» for Content.

### Changed in the catalogue (2026-12-06)

| Key | Before | After | Why |
|---|---|---|---|
| `create_name_invalid` | Nome: solo a–z, A–Z, 0–9, trattino (max 20) | Nome della cassaforte: solo a–z, A–Z, 0–9, trattino (max 20 caratteri) | Dropped 'vault' and 'characters'. |
| `name_give` | Scegli un nome (a–z, A–Z, 0–9, trattino, max 20): | Scegli un nome (a–z, A–Z, 0–9, trattino, max 20 caratteri): | Dropped 'characters'. |
| `name_invalid` | Usa a–z, A–Z, 0–9 o trattino, max 20. | Usa a–z, A–Z, 0–9 o trattino, max 20 caratteri. | Dropped 'characters'. |
| `tag_names_instruction` | Max {max} caratteri, tutti diversi; uno vuoto usa il predefinito. | Max {max} caratteri ciascuno, tutti diversi; uno vuoto usa il predefinito. | Dropped 'each'. |
| `status_malformed_file` | File AgamemLock illeggibile: danneggiato, incompleto o di altro tipo. | Non è un file AgamemLock leggibile: danneggiato, incompleto o di altro tipo. | 'File AgamemLock illeggibile' asserted that it is an AgamemLock file; the English leaves open that it is another kind of file. |
| `status_unchargeable` | Il file della cassaforte non è scrivibile: tentativo non registrato. Correggi l'accesso. | Il file della cassaforte non è scrivibile: tentativo non registrato. Correggi l'accesso e riprova. | Dropped 'retry'. |
| `filter_all_label` | Tutte | Tutte le etichette | 'Tutte' alone dropped 'tags'. |
| `recovery_code_copied` | Codice copiato. Gli appunti si svuotano tra 30 s. | Codice di recupero copiato. Gli appunti si svuotano tra 30 s. | Dropped 'recovery'. |
| `lock_unsaved_not_saved` | Le modifiche non sono state salvate prima del blocco della cassaforte. {reason} | Non è stato possibile salvare le modifiche prima del blocco della cassaforte. {reason} | 'non sono state salvate' (were not saved) lost 'could not'. |
| `wiki_2_5_text` | Chiesto prima di lasciare una nota: salva o scarta. | Chiesto prima di lasciare una nota modificata: salva o scarta. | Dropped 'edited'. |
| `wiki_4_4_label` | Backup | Backup della cassaforte | Should match the Settings button (settings_backup). |
| `wiki_4_5_label` | Ripristina | Ripristina cassaforte | Should match the Settings button (settings_restore). |
| `wiki_6_title` | Barra di stato e sempre attivo | Barra di stato e funzioni sempre attive | 'sempre attivo' had no noun. |
| `wiki_6_2_label` | conto alla rovescia | conto alla rovescia del blocco | Dropped 'auto-lock'. |
| `wiki_6_6_label` | Conto alla rovescia | Conto alla rovescia del blocco | Dropped 'auto-lock'. |
| `wiki_6_3_label` | Appunti che si svuotano | Gli appunti si svuotano da soli | Dropped 'itself'. |
| `wiki_6_5_label` | Attesa dopo errori | Attesa dopo password errate | 'dopo errori' did not say which error. |
| `search_content` | Testo | Contenuto | 'Testo' (text) for 'Content'. |
| `wiki_1_6_text` | «Testo» legge ogni nota a ogni tasto. | «Contenuto» legge ogni nota a ogni tasto. | Follows search_content. |
| `capture_enter_enable` | Password principale per bloccare: | Password principale per bloccare le acquisizioni: | 'per bloccare' had no object. |
| `capture_enter_disable` | Password principale per consentire: | Password principale per consentire le acquisizioni: | 'per consentire' had no object. |
| `core_exchange_replay_window` | marca temporale fuori dalla finestra anti-replay di ±7 giorni | marca temporale del messaggio fuori dalla finestra anti-replay di ±7 giorni | Dropped 'message'. |

### Changed in the Store listing (2026-12-06)

| Field | Before | After | Why |
|---|---|---|---|
| Description | Il testo copiato resta fuori dalla cronologia degli appunti e viene cancellato dopo 30 secondi o al blocco della cassaforte. | AgamemLock chiede a Windows di tenere il testo copiato fuori dalla cronologia degli appunti, e lo cancella dopo 30 secondi o al blocco della cassaforte. | Same correction as English. |

### Changed in the catalogue (2026-12-07, owner's decisions)

Roman's decisions of 2026-12-07 (`WARN-01` (б), `WARN-02` (б), `CLM-01` (б), `I18N-04` (в) for the status line, disclaimers 1, 3 and 5). Every new or changed string was translated from the new English, checked for the same meaning and measured by the fit tests named above, and fits in full; nothing was shortened away.

| Key | Before | After | Why |
|---|---|---|---|
| `create_warning` | ⚠ La password NON si può recuperare. Annotala in un posto sicuro. | ⚠ La password NON si può recuperare. Annotala in un posto sicuro. Senza di essa nessuno, nemmeno l'autore, può aprire la cassaforte. | `WARN-02` (б): the English adds «Nobody, not even the author, can open the vault without it.» |
| `create_understand` | Ho capito. Ho annotato la mia password. | Ho capito che nessuno, nemmeno l'autore, può recuperare questa cassaforte senza la password principale. | Disclaimer 1: the existing acknowledgement box now says «I understand that nobody, not even the author, can recover this vault without the master password.» (owner's choice of 2026-12-07: reword the box rather than add a second one, which the create screen has no room for). |
| `status_outdated_contacts` | ⚠ Alcuni contatti hanno chiavi in formato obsoleto. Riaggiungili da Identità → Contatti. | ⚠ Alcuni contatti hanno chiavi obsolete. Riaggiungili da Identità → Contatti. | `I18N-04` (в): the English was shortened so the full translation fits the status line, then re-translated. |
| `change_pw_warning` | ⚠ La nuova password non si può recuperare. Annotala in un posto sicuro. | ⚠ La nuova password non si può recuperare. Annotala in un posto sicuro. Senza di essa nessuno, nemmeno l'autore, può aprire la cassaforte. | `WARN-02` (б): the English adds «Nobody, not even the author, can open the vault without it.» |
| `recovery_code_intro` | Il backup si apre solo con la sua password e questo codice. Se perdi uno dei due, nessuno potrà aprirlo, nemmeno noi. | Il backup si apre solo con la sua password e questo codice. Se perdi uno dei due, nessuno potrà aprirlo, nemmeno l'autore. | `WARN-02` (б): «us» → «the author»; the terms name one individual author. |
| `backup_uninstall_warning` | — | Disinstallare AgamemLock elimina la cassaforte, che quindi non dovrebbe essere l'unica copia di dati insostituibili: conserva un backup altrove. | New key. `WARN-01` (б) and disclaimer 3, on the recovery-code step of *Back up vault* (owner's choice of 2026-12-07: `backup_intro` could not take it without moving its window). |
| `backup_created_notice` | Backup creato. Questo e i precedenti si aprono con password e codice propri. | Backup creato. Questo e i precedenti si aprono ciascuno con password e codice propri. | `I18N-04` (в): the English was shortened so the full translation fits the status line, then re-translated. |
| `note_deleted_notice` | Nota eliminata. Su SSD/NVMe la cancellazione è garantita solo con disco cifrato (BitLocker). | Nota eliminata. Su SSD/NVMe solo la cifratura dell'intero disco rende illeggibili le copie vecchie. | `CLM-01` (б): no «guaranteed»; full-disk encryption keeps old copies unreadable rather than erasing them. «(BitLocker)» dropped by the owner's choice of 2026-12-07, so every language fits in full. «cifratura dell'intero disco» restores full-disk, which «disco cifrato» did not say: the former slot conflict is closed. |
| `status_unchargeable` | Il file della cassaforte non è scrivibile: tentativo non registrato. Correggi l'accesso e riprova. | File della cassaforte non scrivibile: tentativo non registrato. Correggi l'accesso e riprova. | `I18N-04` (в): the English was shortened so the full translation fits the status line, then re-translated. |
| `save_session_incomplete` | Salvataggio non riuscito: sessione incompleta. Blocca, sblocca e riprova. | Salvataggio non riuscito: la sessione della cassaforte è incompleta. Blocca, sblocca e riprova. | `I18N-04` (в): the English was shortened so the full translation fits the status line, then re-translated. «della cassaforte» is restored, as in the English. |
| `tpm_state_unreadable` | Cassaforte illeggibile, stato TPM ignoto e non presunto: {error}. Blocca e sblocca. | Cassaforte illeggibile; stato TPM ignoto, non presunto: {error}. Blocca e sblocca. | `I18N-04` (в): the English was shortened so the full translation fits the status line, then re-translated. |
| `send_outdated_key` | Non inviato: chiave in formato obsoleto. Riaggiungi il contatto da Identità → Contatti. | Non inviato: la chiave del contatto è obsoleta. Riaggiungi il contatto da Identità → Contatti. | `I18N-04` (в): the English was shortened so the full translation fits the status line, then re-translated. |
| `wiki_3_note` | — | AgamemLock non invia mai file: li consegni tu e verifichi tu ogni contatto. | New key. Disclaimer 5, in the Wiki's Exchange section as an unlabelled row (owner's choice of 2026-12-07; the section gap went from 3 to 2 px so the page keeps its sections). |
| `err_backup_job_out_status` | È in corso un'altra operazione. Attendi che finisca, poi esegui il backup. | È in corso un'altra operazione. Quando finisce, esegui il backup. | `I18N-04` (в): the English «Another operation is still running. Wait for it to finish, then …» became «Another operation is running. When it finishes, …», so every language fits in full; re-translated. |
| `err_change_password_job_out_status` | È in corso un'altra operazione. Attendi che finisca, poi cambia la password principale. | È in corso un'altra operazione. Quando finisce, cambia la password principale. | As above. |
| `err_enable_tpm_job_out_status` | È in corso un'altra operazione. Attendi che finisca, poi attiva la protezione TPM. | È in corso un'altra operazione. Quando finisce, attiva la protezione TPM. | As above. |
| `err_disable_tpm_job_out_status` | È in corso un'altra operazione. Attendi che finisca, poi disattiva la protezione TPM. | È in corso un'altra operazione. Quando finisce, disattiva la protezione TPM. | As above. |
| `err_enable_capture_job_out_status` | È in corso un'altra operazione. Attendi che finisca, poi blocca le acquisizioni schermo. | È in corso un'altra operazione. Quando finisce, blocca le acquisizioni schermo. | As above. |
| `err_disable_capture_job_out_status` | È in corso un'altra operazione. Attendi che finisca, poi consenti le acquisizioni schermo. | È in corso un'altra operazione. Quando finisce, consenti le acquisizioni schermo. | As above. |

### Changed in the Store listing (2026-12-07)

| Field | Before | After | Why |
|---|---|---|---|
| Description | — | AgamemLock non è stato sottoposto a un audit di sicurezza indipendente, e nessun software può essere garantito privo di vulnerabilità. | Disclaimer 2: new paragraph after «What it is not», the English «AgamemLock has not undergone an independent security audit, and no software can be guaranteed free of vulnerabilities.» The same sentence is in the warranty section of the terms. |

### Slot conflicts (reported, not shortened)

- `note_edit, wiki_1_4_label`: «Modif.» stays clipped (header button, 38 px of label). Decided on 2026-12-07 as `I18N-04` (а).

Closed on 2026-12-07 by `CLM-01` (б): `note_deleted_notice` now says «cifratura dell'intero disco» and fits.

### Checked and kept

- `create_name_hint` «Nome (…)» drops «della cassaforte», as in es (see the conflict there); not measured separately.
- `create_understand` «annotato» for «saved»: as in de.

### Still for a native speaker (`I18N-02`, after the first submission)

- `note_deleted_notice` (conflict above).
- `status_unchargeable` keeps «tentativo non registrato» as a clipped clause.
- `core_exchange_replay_window` «finestra anti-replay»: established, or an anglicism?

**2026-12-06, independent review.** A reviewer with no part in the
translation (a fresh agent) read every key and the listing against the
register and glossary in `src/i18n/it.rs`, for correctness, natural
phrasing, glossary consistency, plural forms and placeholders, and for every
security or honest-claims sentence keeping the English meaning exactly. The
fixes were applied and the fit, completeness, placeholder and glyph tests run
again (`window::tests::every_shipped_language_fits_every_slot`,
`main_window::tests::every_status_message_fits_one_line`,
`note_list::tests::header_labels_paint_inside_their_buttons_in_every_state`,
`i18n::tests`): all pass.

Verdict: High quality: accurate, natural, glossary-consistent; one security ambiguity, one softened "cannot", one grammar slip and two label mismatches — fixed below.

### Changed in the catalogue

Every string of this language changed in this review pass (against commit
`82529f91`, Part 2 of the release work), with the reason. Strings that grew
were measured by the fit tests.

| Key | Before | After | Why |
|---|---|---|---|
| `backup_intro` | Un backup si apre su qualsiasi computer, quindi non ha protezione hardware: chi ne ha una copia deve avere la sua password e il codice di recupero mostrato dopo. Puoi riusare la password principale, ma chi la scopre potrebbe aprire anche la tua cassaforte. | Un backup si apre su qualsiasi computer, quindi non ha protezione hardware: chi ne ha una copia deve comunque avere la password del backup e il codice di recupero mostrato dopo. Puoi riusare la password principale, ma chi la scopre potrebbe aprire anche la tua cassaforte. | "la sua password" read as the holder's own; "still" was dropped |
| `wipe_not_copies` | ⚠  Le copie salvate altrove (altra cartella, chiavetta USB, cloud) NON vengono raggiunte. | ⚠  Le copie salvate altrove (altra cartella, chiavetta USB, cloud) NON vengono toccate. | "raggiunte" was a calque of "reached" |
| `safety_complete` | ⚠  È una cassaforte cifrata completa, apribile con la vecchia password, anche una che hai appena cambiato. | ⚠  È una cassaforte cifrata completa, apribile con la vecchia password, anche se l'hai appena cambiata. | more idiomatic |
| `backup_created_notice` | Backup creato. Questo e i precedenti si aprono con la propria password e codice. | Backup creato. Questo e i precedenti si aprono con password e codice propri. | one article shared across a feminine and a masculine noun |
| `save_the_code_first` | Salva il codice di recupero e spunta prima la casella. | Prima salva il codice di recupero e spunta la casella. | "first" covers both actions |
| `job_lost` | L'operazione non è riuscita in modo imprevisto. Riprova. | Errore imprevisto nell'operazione. Riprova. | "non riuscita in modo imprevisto" was awkward |
| `id_contact_name_hint` | Nome del contatto… | Nome del contatto (a–z, A–Z, 0–9) | `I18N-03`: the hint names the characters the field accepts |
| `wiki_1_4_label` | [Modifica] / [Salva] | [Modif.] / [Salva] | shows the header buttons as they are painted (`help_names_the_header_buttons_as_they_are_painted`) |
| `wiki_1_6_text` | Contenuto legge ogni nota a ogni tasto. | «Testo» legge ogni nota a ogni tasto. | the toggle is labelled «Testo» |
| `wiki_4_9_label` | Blocco delle catture | Blocco acquisizioni | glossary: screen capture is «acquisizione» |
| `wiki_4_9_text` | Spento di default; attivo, esclude la finestra dalle acquisizioni. | Spento di default; se attivo, esclude la finestra dalle acquisizioni. | bare "attivo," read clipped |
| `about_3_text` | Argon2id (256 MiB a tentativo), XChaCha20-Poly1305. Un backup vuole la sua password e un codice di recupero; nessuno basta da solo. | Argon2id (256 MiB a tentativo), XChaCha20-Poly1305. Un backup richiede la sua password e un codice di recupero; nessuno dei due basta da solo. | "vuole" colloquial; "nessuno" alone could read as "nobody" |
| `note_edit` | Modifica | Modif. | 3.5: the full word overflowed the 40 px button (38 px of label); short form with a period |
| `note_save` | — | Salva | 3.5: new key for the header `[Save]`; short form where the full word overflows |
| `capture_limits` | Non impedisce di riprendere lo schermo con una fotocamera o un telefono. Alcuni sistemi lo rifiutano (desktop remoto, alcune macchine virtuali e driver); in quel caso lo dice la barra di stato. | Non può impedire di riprendere lo schermo con una fotocamera o un telefono. Alcuni sistemi lo rifiutano (desktop remoto, alcune macchine virtuali e driver); in quel caso lo dice la barra di stato. | English says "cannot"; "non impedisce" was weaker |
| `capture_stored` | L'impostazione è salvata dentro la cassaforte cifrata, quindi segue i backup. Senza una cassaforte aperta non si nasconde nulla. | L'impostazione è salvata dentro la cassaforte cifrata, quindi è inclusa nei backup. Senza una cassaforte aperta non si nasconde nulla. | "segue" could read as "comes after" |

### Changed in the Store listing

- "vincolare"/"Vincolo" → "legare"/"Legame", the interface's words.
- "Scrivila" → "Annotala", the interface's wording.
- Keywords: "blocco note offline" as one keyword; "scambio sicuro" added.

### Suggested and not applied

- wiki_2_5_text, locking_detail, wipe_what, status_unchargeable, lock_unsaved_not_saved: phrasing, several longer than their slot; left for the native reviewer.

### For a native speaker

- `note_edit` "Modif.": the usual abbreviation; keep.
- `info_on`/`info_off` "Attiva"/"Disattiva" read like the imperative buttons; Windows uses "Attivato"/"Disattivato".
- `verify_instruction` capital mid-sentence; `tpm_cleared` "azzerato"; `tpm_state_unreadable` "non presunto"; `unsaved_question` "prima di cambiare?"; `wiki_6_title` "sempre attivo" without a noun; "acquisizioni schermo" without "dello"; masculine "sicuro", "bloccato".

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

From `src/i18n/en.rs` and `src/i18n/it.rs`, in catalogue order. A plural lists each form the language uses (one, few, many, other) on a line of its own.

| Key | English | Italiano |
|---|---|---|
| `lock_password_hint` | Password | Password |
| `lock_open_vault` | Open vault | Apri cassaforte |
| `lock_verifying_notice` | Verifying this build's cryptography before anything is opened. | Verifica della crittografia di questa build prima di aprire qualsiasi cosa. |
| `lock_verifying_button` | Verifying cryptography… | Verifica crittografia… |
| `lock_restore_from_backup` | Restore from Backup | Ripristina da backup |
| `lock_create_new_vault` | Create New Vault | Crea nuova cassaforte |
| `lock_enter_password` | Enter password | Inserisci la password |
| `lock_vault_not_found` | Vault not found: {error} | Cassaforte non trovata: {error} |
| `lock_quit` | Quit | Esci |
| `locking_title` | Locking… | Blocco in corso… |
| `locking_detail` | Waiting for an operation on the vault to finish. The vault locks as soon as it has. | In attesa che termini un'operazione sulla cassaforte. Si bloccherà appena finita. |
| `replace_title` | Replace existing vault | Sostituisci la cassaforte esistente |
| `replace_exists` | ⚠ A vault already exists. | ⚠ Esiste già una cassaforte. |
| `replace_body` | Creating a new vault will REPLACE the current vault. The old vault will be overwritten with zeros and deleted. | Creare una nuova cassaforte SOSTITUIRÀ quella attuale. La vecchia verrà sovrascritta con zeri ed eliminata. |
| `replace_back_up_first` | Back it up first if you still need its contents. | Fanne prima un backup se ti serve ancora il contenuto. |
| `replace_type_word` | Type {word} to proceed: | Digita {word} per procedere: |
| `replace_delete_and_create` | Delete and Create New | Elimina e crea nuova |
| `replace_could_not_remove` | Could not remove vault: {error} | Impossibile rimuovere la cassaforte: {error} |
| `replace_no_vault_folder` | vault directory not found | cartella della cassaforte non trovata |
| `replace_overwrite_failed` | secure overwrite failed: {error} | sovrascrittura sicura non riuscita: {error} |
| `create_heading` | New vault | Nuova cassaforte |
| `create_name_hint` | Vault name (a–z, A–Z, 0–9, hyphen) | Nome (a–z, A–Z, 0–9, trattino) |
| `create_password_hint` | New password | Nuova password |
| `create_confirm_hint` | Confirm password | Conferma password |
| `create_warning` | ⚠ Your password CANNOT be recovered. Write it down in a safe place. Nobody can open the vault without it. | ⚠ La password NON si può recuperare. Annotala in un posto sicuro. Senza di essa nessuno può aprire la cassaforte. |
| `create_understand` | I understand that nobody can recover this vault without the master password. | Ho capito che nessuno può recuperare questa cassaforte senza la password principale. |
| `create_vault_button` | Create vault | Crea cassaforte |
| `create_back_to_sign_in` | ← Back to sign in | ← Torna all'accesso |
| `create_name_required` | Vault name is required | Il nome della cassaforte è obbligatorio |
| `create_name_invalid` | Vault name: a–z, A–Z, 0–9, hyphen only (max 20 chars) | Nome della cassaforte: solo a–z, A–Z, 0–9, trattino (max 20 caratteri) |
| `create_mismatch` | Passwords do not match | Le password non coincidono |
| `create_exists` | Vault already exists. Unlock it with your password. | La cassaforte esiste già. Sbloccala con la tua password. |
| `create_failed` | Failed to create vault: {error} | Creazione della cassaforte non riuscita: {error} |
| `status_vault_created` | Vault created | Cassaforte creata |
| `status_outdated_contacts` | ⚠ Some contacts have outdated keys. Re-add them in Identity → Contacts. | ⚠ Alcuni contatti hanno chiavi obsolete. Riaggiungili da Identità → Contatti. |
| `status_cannot_open_file` | Cannot open file: {error} | Impossibile aprire il file: {error} |
| `status_identity_first` | Set up an identity first to open .agasec files. | Configura prima un'identità per aprire i file .agasec. |
| `busy_opening` | Opening… | Apertura… |
| `busy_creating` | Creating… | Creazione… |
| `busy_restoring` | Restoring… | Ripristino… |
| `busy_encrypting` | Encrypting… | Cifratura… |
| `busy_changing` | Changing… | Modifica… |
| `busy_enabling` | Enabling… | Attivazione… |
| `busy_disabling` | Disabling… | Disattivazione… |
| `password_recommendation` | Recommended: a passphrase of 16+ characters you can remember. | Consigliata: una passphrase di 16+ caratteri che ricordi. |
| `settings_title` | Settings | Impostazioni |
| `delete_leftovers_label` | Delete leftover files | Elimina file residui |
| `wipe_name` | Wipe | Cancella |
| `delete_confirm_label` | Yes, I understand — this vault will be permanently deleted and cannot be recovered. | Sì, ho capito: questa cassaforte verrà eliminata per sempre e non potrà essere recuperata. |
| `change_password_title` | Change Master Password | Cambia password principale |
| `change_pw_warning` | ⚠ The new password cannot be recovered. Write it down somewhere safe. Nobody can open the vault without it. | ⚠ La nuova password non si può recuperare. Annotala in un posto sicuro. Senza di essa nessuno può aprire la cassaforte. |
| `new_note_empty_title` | Enter a title first. | Inserisci prima un titolo. |
| `wipe_title` | ⚠ Panic Wipe | ⚠ Cancellazione d'emergenza |
| `wipe_final_title` | ⚠ Final Confirmation | ⚠ Conferma finale |
| `tag_names_title` | Tag Names | Nomi delle etichette |
| `restore_password_title` | Restoring vault | Ripristino della cassaforte |
| `restore_empty_password` | Enter the backup's password first. | Inserisci prima la password del backup. |
| `restore_safety_note` |    A safety backup will be created automatically. |    Verrà creata automaticamente una copia di sicurezza. |
| `restore_new_password_title` | Set new vault password | Nuova password della cassaforte |
| `restore_new_pw_intro` | Set the password this device opens the vault with. Reusing the old one is fine. | Scegli la password della cassaforte su questo dispositivo. Puoi riusare la vecchia. |
| `restore_new_pw_warning` | ⚠  This password cannot be recovered. Write it down. | ⚠  Questa password non si può recuperare. Annotala. |
| `restore_understand` | I understand that nobody can recover this password. | Capisco che nessuno può recuperare questa password. |
| `backup_password_title` | Back up vault | Backup della cassaforte |
| `backup_intro` | A backup opens on any computer, so it has no hardware protection: someone with a copy still needs its own password and the recovery code shown next. Reusing your master password is allowed, but anyone who learns it could open your vault as well. | Un backup si apre su qualsiasi computer, quindi non ha protezione hardware: chi ne ha una copia deve comunque avere la password del backup e il codice di recupero mostrato dopo. Puoi riusare la password principale, ma chi la scopre potrebbe aprire anche la tua cassaforte. |
| `backup_warning` | ⚠  This password cannot be recovered. Write it down. | ⚠  Questa password non si può recuperare. Annotala. |
| `backup_continue_label` | Choose location… | Scegli posizione… |
| `recovery_code_title` | Backup recovery code | Codice di recupero del backup |
| `recovery_code_intro` | The backup is encrypted with its password and this code. Lose either and nobody can open it. | Il backup è cifrato con la sua password e questo codice. Se perdi uno dei due, nessuno potrà aprirlo. |
| `backup_uninstall_warning` | Uninstalling AgamemLock deletes the vault, so the vault should not be the only copy of data you cannot replace: keep a backup somewhere else. | Disinstallare AgamemLock elimina la cassaforte, che quindi non dovrebbe essere l'unica copia di dati insostituibili: conserva un backup altrove. |
| `recovery_code_keep_apart` | Keep the code away from the backup file: stored together, the code protects nothing. | Tieni il codice lontano dal file di backup: conservati insieme, il codice non protegge nulla. |
| `recovery_code_ack` | I have saved this recovery code somewhere safe, away from the backup file. | Ho salvato questo codice in un posto sicuro, lontano dal file di backup. |
| `recovery_code_copy_label` | Copy | Copia |
| `create_backup_label` | Create backup | Crea backup |
| `safety_copy_title` | Safety copy | Copia di sicurezza |
| `copy_path_label` | Copy path | Copia percorso |
| `enable_tpm_title` | Enable TPM Protection | Attiva protezione TPM |
| `disable_tpm_title` | Disable TPM Protection | Disattiva protezione TPM |
| `tpm_unrecoverable_warning` | ⚠  Disable TPM before moving this vault to a different machine, reinstalling Windows or uninstalling. If the TPM key is lost, the vault cannot be recovered. | ⚠  Disattiva il TPM prima di spostare questa cassaforte su un altro computer, reinstallare Windows o disinstallare. Se la chiave TPM va persa, la cassaforte non si può recuperare. |
| `promote_save_title` | Replace the vault? | Sostituire la cassaforte? |
| `promote_save_live_shut` | The vault file now in place does not open with the password you typed. | Il file della cassaforte attuale non si apre con la password inserita. |
| `promote_save_other_opens` | A file left beside it by a save that was interrupted does open with it. | Un file lasciato accanto da un salvataggio interrotto invece si apre. |
| `promote_save_what_happens` | Continuing puts that file in place as your vault. | Continuando, quel file diventa la tua cassaforte. |
| `promote_save_kept` | The vault now in place is not deleted. It is kept in the same folder as vault-safety-<date-time>.agamemlock, and Restore from Backup (Ctrl+Shift+R) opens it with the password it already had. | La cassaforte attuale non viene eliminata. Resta nella stessa cartella come vault-safety-<data-ora>.agamemlock e Ripristina da backup (Ctrl+Shift+R) la apre con la password che aveva già. |
| `promote_save_way_out` | If you did not expect this, choose Cancel. Nothing is changed and you can try another password. | Se non te lo aspettavi, scegli Annulla. Non cambia nulla e puoi provare un'altra password. |
| `promote_save_confirm` | Replace the vault | Sostituisci la cassaforte |
| `promote_save_cancel` | Cancel | Annulla |
| `strength_very_weak` | Very weak | Molto debole |
| `strength_weak` | Weak | Debole |
| `strength_fair` | Fair | Discreta |
| `strength_good` | Good | Buona |
| `strength_strong` | Strong | Forte |
| `strength_too_short` | Too short | Troppo corta |
| `strength_medium` | Medium | Media |
| `settings_autolock` | Auto-lock timeout: | Blocco automatico: |
| `common_save` | Save | Salva |
| `settings_master_password` | Master Password | Password principale |
| `settings_tpm` | TPM Protection | Protezione TPM |
| `settings_disable_tpm` | Disable TPM | Disattiva TPM |
| `settings_enable_tpm` | Enable TPM | Attiva TPM |
| `settings_no_tpm` | TPM 2.0 not detected on this machine. | TPM 2.0 non rilevato su questo computer. |
| `settings_tag_names` | Tag Names | Nomi delle etichette |
| `settings_language` | Language: | Lingua: |
| `language_hover` | Interface language | Lingua dell'interfaccia |
| `settings_backup` | Backup vault | Backup della cassaforte |
| `settings_restore` | Restore vault | Ripristina cassaforte |
| `leftovers_none` | Leftover vault files: none beside your vault. | File residui: nessuno accanto alla cassaforte. |
| `leftovers_restore` | Complete copies open with Restore. | Le copie complete si aprono con Ripristina. |
| `leftovers_delete_all` | Delete All | Elimina tutto |
| `chpw_current` | Current password: | Password attuale: |
| `chpw_current_hint` | Current password… | Password attuale… |
| `common_new_password` | New password: | Nuova password: |
| `common_new_password_hint` | New password… | Nuova password… |
| `chpw_confirm` | Confirm new password: | Conferma nuova password: |
| `chpw_confirm_hint` | Confirm new password… | Conferma nuova password… |
| `chpw_button` | Change Password | Cambia password |
| `delete_title` | Confirmation | Conferma |
| `delete_question` | Delete permanently? | Eliminare definitivamente? |
| `delete_cannot_undo` | This action cannot be undone. | Questa azione non si può annullare. |
| `delete_button` | Delete | Elimina |
| `unsaved_title` | Unsaved Changes | Modifiche non salvate |
| `unsaved_question` | Save this note before switching? | Salvare questa nota prima di cambiare? |
| `unsaved_detail` | This note has changes that are not in the vault yet. | Questa nota ha modifiche non ancora nella cassaforte. |
| `unsaved_discard` | Discard | Scarta |
| `new_note_title` | New note | Nuova nota |
| `new_note_hint` | Title… | Titolo… |
| `new_note_create` | Create | Crea |
| `wipe_destroys` | This will permanently destroy the vault. | La cassaforte verrà distrutta per sempre. |
| `wipe_what` | Every vault file in the vault folder is destroyed and deleted, whatever its name: the vault, its safety copies, partly written files, and backups saved there. Each is overwritten three times — a very large file, in the part that unlocks it. Other files in the folder are left alone. This cannot be undone: your notes will be gone forever. | Ogni file di cassaforte nella cartella della cassaforte viene distrutto ed eliminato, qualunque sia il nome: la cassaforte, le sue copie di sicurezza, i file scritti a metà e i backup salvati lì. Ognuno viene sovrascritto tre volte (un file molto grande, nella parte che lo sblocca). Gli altri file della cartella restano intatti. Non si può annullare: le tue note spariranno per sempre. |
| `wipe_not_copies` | ⚠  Copies you saved elsewhere — another folder, a USB stick, cloud storage — are NOT reached. | ⚠  Le copie salvate altrove (altra cartella, chiavetta USB, cloud) NON vengono toccate. |
| `wipe_forever` | Wipe Forever | Cancella per sempre |
| `wipe_sure` | Are you absolutely sure? | Ne sei assolutamente sicuro? |
| `wipe_all_notes` | This will permanently destroy ALL notes in this vault. | TUTTE le note di questa cassaforte verranno distrutte per sempre. |
| `wipe_cannot_undo` | This action CANNOT be undone. | Questa azione NON si può annullare. |
| `wipe_permanently` | ⚠ Permanently Wipe | ⚠ Cancella per sempre |
| `name_title` | Name your vault | Dai un nome alla cassaforte |
| `name_without` | Your vault was created without a name. | La tua cassaforte è stata creata senza nome. |
| `name_give` | Give it a name (a–z, A–Z, 0–9, hyphen, max 20 chars): | Scegli un nome (a–z, A–Z, 0–9, trattino, max 20 caratteri): |
| `name_hint` | Vault name… | Nome della cassaforte… |
| `name_save` | Save name | Salva nome |
| `name_skip` | Skip | Salta |
| `restore_replaces` | ⚠  This will REPLACE your current vault. | ⚠  Questo SOSTITUIRÀ la cassaforte attuale. |
| `common_backup_password` | Backup password: | Password del backup: |
| `common_backup_password_hint` | Backup password… | Password del backup… |
| `restore_code` | Recovery code: | Codice di recupero: |
| `restore_code_hint` | Recovery code… | Codice di recupero… |
| `restore_button` | Restore | Ripristina |
| `common_confirm_password` | Confirm password: | Conferma password: |
| `common_confirm_password_hint` | Confirm password… | Conferma password… |
| `safety_kept_here` | The vault you replaced was kept here: | La cassaforte sostituita è stata conservata qui: |
| `safety_complete` | ⚠  It is a complete encrypted vault, openable with the old password — including one you have just changed away from. | ⚠  È una cassaforte cifrata completa, apribile con la vecchia password, anche se l'hai appena cambiata. |
| `safety_keep_until` | Keep it until you have confirmed the restored vault opens and holds what you expect, then delete it. | Conservala finché non verifichi che la cassaforte ripristinata si apre e contiene ciò che ti aspetti, poi eliminala. |
| `safety_to_open` | To open one: Restore from Backup and pick this file. | Per aprirla: Ripristina da backup e scegli questo file. |
| `safety_secure_delete` | Delete | Elimina |
| `safety_keep` | Keep | Conserva |
| `tpm_binds` | TPM Protection binds this vault to this computer's TPM security chip. | La protezione TPM lega la cassaforte al chip di sicurezza TPM di questo PC. |
| `tpm_must_disable` | ⚠  You MUST disable TPM Protection before moving this vault to another computer. If you do not, you will be locked out permanently. | ⚠  DEVI disattivare la protezione TPM prima di spostare questa cassaforte su un altro computer. Altrimenti resterai bloccato fuori per sempre. |
| `tpm_cleared` | ⚠  If the TPM chip is cleared or replaced, the vault cannot be recovered by any means. | ⚠  Se il chip TPM viene azzerato o sostituito, la cassaforte non si può recuperare in alcun modo. |
| `tpm_backup_first` | ⚠  Make a backup BEFORE you enable this. It is the only way back if the chip is lost or enabling is interrupted. | ⚠  Fai un backup PRIMA di attivarla. È l'unica via di ritorno se il chip va perso o l'attivazione si interrompe. |
| `tpm_account` | The TPM key is tied to your Windows account and to this chip. It does NOT survive reinstalling Windows or moving to a new Windows account. Disable TPM Protection before either. | La chiave TPM è legata al tuo account Windows e a questo chip. NON sopravvive alla reinstallazione di Windows né al passaggio a un nuovo account Windows. Prima disattiva la protezione TPM. |
| `tpm_not_second_factor` | Unlocking asks for nothing extra: the binding limits where the vault opens, it is not a second factor, and any program running under this Windows account can use it. | Lo sblocco non chiede altro: il legame limita dove si apre la cassaforte, non è un secondo fattore, e qualsiasi programma di questo account Windows può usarlo. |
| `tpm_backups_unaffected` | Backups are not affected: every backup is re-encrypted under its own password and its own recovery code, and opens on any computer. | I backup non sono interessati: ognuno viene ricifrato con la sua password e il suo codice di recupero, e si apre su qualsiasi computer. |
| `tpm_enter_enable` | Enter master password to enable: | Password principale per attivare: |
| `common_master_password_hint` | Master password… | Password principale… |
| `tpm_enabled_state` | Enabled — hardware-bound to this device | Attiva: legata all'hardware di questo dispositivo |
| `tpm_disabling_allows` | Disabling TPM Protection allows this vault to be opened on any machine with the correct master password. | Disattivando la protezione TPM, questa cassaforte si può aprire su qualsiasi computer con la password principale corretta. |
| `tpm_always` | Always do this before transferring the vault to a new laptop. | Fallo sempre prima di trasferire la cassaforte su un nuovo portatile. |
| `tpm_enter_disable` | Enter master password to disable: | Password principale per disattivare: |
| `save_failed_title` | Save Failed | Salvataggio non riuscito |
| `save_failed_could_not` | Could not save unsaved changes. | Impossibile salvare le modifiche. |
| `save_failed_lock_anyway` | Lock anyway? Unsaved changes will be lost. | Bloccare comunque? Le modifiche andranno perse. |
| `save_failed_lock_button` | Lock Anyway | Blocca comunque |
| `common_cancel` | Cancel | Annulla |
| `wait_seconds` | Wait {s} s… | Attendi {s} s… |
| `wait_minutes` | Wait {m} min… | Attendi {m} min… |
| `wait_hours` | Wait {h} h {m} min… | Attendi {h} h {m} min… |
| `lockout_remaining` | *one:* {n} attempt remaining before 8-hour lockout.<br>*other:* {n} attempts remaining before 8-hour lockout. | *one:* Resta {n} tentativo prima del blocco di 8 ore.<br>*other:* Restano {n} tentativi prima del blocco di 8 ore. |
| `password_hint` | Either {short} characters with an uppercase letter, a lowercase letter, a digit and a special character, or {long} characters with none of those. ASCII only. | O {short} caratteri con una maiuscola, una minuscola, una cifra e un carattere speciale, o {long} caratteri senza nessuno di questi. Solo ASCII. |
| `autolock_off` | off | disattivato |
| `autolock_hours` | {h} h | {h} h |
| `autolock_minutes` | {m} min | {m} min |
| `leftovers_found` | *one:* Leftover vault files: {n} file found.<br>*other:* Leftover vault files: {n} files found. | *one:* File residui: trovato {n} file.<br>*other:* File residui: trovati {n} file. |
| `status_leftovers_deleted` | *one:* {n} leftover file deleted.<br>*other:* {n} leftover files deleted. | *one:* {n} file residuo eliminato.<br>*other:* {n} file residui eliminati. |
| `new_note_label` | Note title (max {max} characters): | Titolo della nota (max {max} caratteri): |
| `wipe_type_word` | Type {word} to confirm: | Digita {word} per confermare: |
| `tag_names_instruction` | Up to {max} characters each, no two the same; an empty one uses its default. | Max {max} caratteri ciascuno, tutti diversi; uno vuoto usa il predefinito. |
| `restore_vault_in_file` | Vault in file: {name} | Cassaforte nel file: {name} |
| `restore_file_date` | File date: {date} | Data del file: {date} |
| `restore_backup_opened` | ✓ Backup opened. Vault: {name} | ✓ Backup aperto. Cassaforte: {name} |
| `code_last_character` | The last character is {name}. It is part of the code. | L'ultimo carattere è {name}. Fa parte del codice. |
| `symbol_asterisk` | asterisk | un asterisco |
| `symbol_tilde` | tilde | una tilde |
| `symbol_dollar` | dollar sign | il simbolo del dollaro |
| `symbol_equals` | equals sign | il segno di uguale |
| `symbol_letter_u` | the letter U | la lettera U |
| `section_add_label` | + Tag | + Etichetta |
| `err_restore_from_live_vault` | That file is your current vault, not a backup. Choose a backup file to restore from. | Quel file è la cassaforte attuale, non un backup. Scegli un file di backup da ripristinare. |
| `err_backup_job_out` | another operation is still running. Wait for it to finish, then start the backup again. | è in corso un'altra operazione. Attendi che finisca, poi riavvia il backup. |
| `backup_created_notice` | Backup created. It and older ones each open with their own password and code. | Backup creato. Questo e i precedenti si aprono ciascuno con password e codice propri. |
| `err_backup_job_out_status` | Another operation is running. When it finishes, back the vault up. | È in corso un'altra operazione. Quando finisce, esegui il backup. |
| `err_change_password_job_out_status` | Another operation is running. When it finishes, change the master password. | È in corso un'altra operazione. Quando finisce, cambia la password principale. |
| `err_enable_tpm_job_out_status` | Another operation is running. When it finishes, turn TPM protection on. | È in corso un'altra operazione. Quando finisce, attiva la protezione TPM. |
| `err_disable_tpm_job_out_status` | Another operation is running. When it finishes, turn TPM protection off. | È in corso un'altra operazione. Quando finisce, disattiva la protezione TPM. |
| `err_enable_capture_job_out_status` | Another operation is running. When it finishes, block screen capture. | È in corso un'altra operazione. Quando finisce, blocca le acquisizioni schermo. |
| `err_disable_capture_job_out_status` | Another operation is running. When it finishes, allow screen capture. | È in corso un'altra operazione. Quando finisce, consenti le acquisizioni schermo. |
| `note_deleted_notice` | Note deleted. On SSD/NVMe, only full-disk encryption keeps old copies unreadable. | Nota eliminata. Su SSD/NVMe solo la cifratura dell'intero disco rende illeggibili le copie vecchie. |
| `status_legacy_file` | This file was made by an older AgamemLock version and cannot be opened. | Questo file è di una versione precedente di AgamemLock e non si può aprire. |
| `status_malformed_file` | Not a readable AgamemLock file: damaged, incomplete, or another kind of file. | Non è un file AgamemLock leggibile: danneggiato, incompleto o di altro tipo. |
| `status_get_vault_file` | This is a vault file, not an .agasec exchange file. To open a backup, use Restore vault. | È un file della cassaforte, non un file di scambio .agasec. Per aprire un backup usa Ripristina cassaforte. |
| `vault_folder_copied` | Vault folder path copied. | Percorso della cartella copiato. |
| `tag_change_or_remove` | Change or remove the tag | Cambia o rimuovi l'etichetta |
| `tag_add` | Add a tag | Aggiungi un'etichetta |
| `tag_none` | No tag | Nessuna etichetta |
| `undo_tooltip` | Undo (Ctrl+Z) | Annulla (Ctrl+Z) |
| `redo_tooltip` | Redo (Ctrl+Y) | Ripeti (Ctrl+Y) |
| `topbar_exchange` | Exchange | Scambio |
| `exchange_send` | Send | Invia |
| `exchange_get` | Get | Ricevi |
| `exchange_my_identity` | My Identity | La mia identità |
| `exchange_contacts` | Contacts | Contatti |
| `exchange_add_contact` | Add Contact | Aggiungi contatto |
| `save_session_incomplete` | Save failed: the vault session is incomplete. Lock, unlock and retry. | Salvataggio non riuscito: la sessione della cassaforte è incompleta. Blocca, sblocca e riprova. |
| `status_saved` | Saved | Salvato |
| `status_tag_names_saved` | Tag names saved. | Nomi delle etichette salvati. |
| `status_unsaved_before_backup` | Unsaved changes: save with Ctrl+S first, or the backup will not include them. | Modifiche non salvate: salva prima con Ctrl+S, o il backup non le includerà. |
| `status_unsaved_before_send` | Unsaved changes: save with Ctrl+S first, or the file will not include them. | Modifiche non salvate: salva prima con Ctrl+S, o il file non le includerà. |
| `status_unsaved_before_restore` | Unsaved changes: save with Ctrl+S first, or the restore will discard them. | Modifiche non salvate: salva prima con Ctrl+S, o il ripristino le scarterà. |
| `common_passwords_mismatch` | Passwords do not match. | Le password non coincidono. |
| `restore_done_enter_new` | Vault restored. Enter your new password. | Cassaforte ripristinata. Inserisci la nuova password. |
| `vault_file_filter` | AgamemLock vault | Cassaforte AgamemLock |
| `err_no_vault_open` | No vault is open. | Nessuna cassaforte aperta. |
| `err_no_identity` | The open vault has no identity. | La cassaforte aperta non ha un'identità. |
| `common_unknown` | Unknown | Sconosciuto |
| `chpw_must_differ` | New password must differ from the current password. | La nuova password deve essere diversa da quella attuale. |
| `tpm_state_on` | TPM Protection is on: this vault is bound to this PC. | Protezione TPM attiva: questa cassaforte è legata a questo PC. |
| `tpm_state_off` | TPM Protection is off: this vault is not bound to this PC. | Protezione TPM disattiva: questa cassaforte non è legata a questo PC. |
| `status_password_changed` | Password changed. | Password cambiata. |
| `chpw_wrong_current` | Wrong current password. | Password attuale errata. |
| `status_no_identity_found` | No identity found. Open the Identity dialog to generate one. | Nessuna identità. Apri la finestra Identità per generarne una. |
| `note_name_exists` | A note with this name already exists. | Esiste già una nota con questo nome. |
| `status_note_created` | Note created | Nota creata |
| `common_password_empty` | Password cannot be empty. | La password non può essere vuota. |
| `status_settings_saved` | Settings saved. | Impostazioni salvate. |
| `name_empty` | Name must not be empty | Il nome non può essere vuoto |
| `name_invalid` | Use a–z, A–Z, 0–9 or hyphen, max 20 chars. | Usa a–z, A–Z, 0–9 o trattino, max 20 caratteri. |
| `status_unsaved_quit` | Unsaved changes. Press Ctrl+S to save, or Ctrl+Q again to quit and discard them. | Modifiche non salvate. Ctrl+S per salvare, o di nuovo Ctrl+Q per uscire scartandole. |
| `status_safety_path_copied` | Safety copy path copied. | Percorso della copia di sicurezza copiato. |
| `status_safety_deleted` | Safety copy overwritten and deleted. | Copia di sicurezza sovrascritta ed eliminata. |
| `cleared_on_failure` | All three fields were cleared — please retype them. | Tutti e tre i campi sono stati svuotati: inseriscili di nuovo. |
| `two_sentences` | {first} {second} | {first} {second} |
| `autolock_countdown_min` | auto-lock: {m} min | blocco: {m} min |
| `autolock_countdown_sec` | auto-lock: {s} sec | blocco: {s} s |
| `status_save_error` | Save error: {error} | Errore di salvataggio: {error} |
| `status_content_limit` | Content limit: {max} characters | Limite contenuto: {max} caratteri |
| `status_error` | Error: {error} | Errore: {error} |
| `status_delete_failed` | Delete failed: {error} | Eliminazione non riuscita: {error} |
| `restore_error` | Restore error: {error} | Errore di ripristino: {error} |
| `status_cannot_read_backup` | Cannot read backup file: {error} | Impossibile leggere il backup: {error} |
| `status_leftovers_not_all` | Could not delete every leftover file — {error} | Impossibile eliminare tutti i file residui: {error} |
| `chpw_rejected` | Password rejected: {reason}. | Password rifiutata: {reason}. |
| `err_cannot_read_vault` | Cannot read vault: {error} | Impossibile leggere la cassaforte: {error} |
| `err_failed_read_vault` | Failed to read vault: {error} | Lettura della cassaforte non riuscita: {error} |
| `tpm_state_on_unchanged` | TPM Protection is on: this vault is bound to this PC. It was not changed. | Protezione TPM attiva: questa cassaforte è legata a questo PC. Non è cambiato nulla. |
| `tpm_state_off_unchanged` | TPM Protection is off: this vault is not bound to this PC. It was not changed. | Protezione TPM disattiva: questa cassaforte non è legata a questo PC. Non è cambiato nulla. |
| `tpm_state_unreadable` | Vault file unreadable; TPM state unknown, not assumed: {error}. Lock and unlock. | Cassaforte illeggibile; stato TPM ignoto, non presunto: {error}. Blocca e sblocca. |
| `status_vault_full_import` | Vault is full ({max}/{max}). Delete a note before importing. | La cassaforte è piena ({max}/{max}). Elimina una nota prima di importare. |
| `status_cannot_read_file` | Cannot read file: {error} | Impossibile leggere il file: {error} |
| `status_secure_import_failed` | Secure import failed: {error} | Importazione sicura non riuscita: {error} |
| `status_vault_named` | Vault named "{name}" | Cassaforte chiamata «{name}» |
| `status_safety_not_deleted` | Safety copy not deleted: {error} | Copia di sicurezza non eliminata: {error} |
| `backup_error` | Backup error: {error} | Errore di backup: {error} |
| `shortcut_new_note` | New note | Nuova nota |
| `shortcut_edit_note` | Edit note | Modifica nota |
| `shortcut_save_note` | Save note | Salva nota |
| `shortcut_delete_note` | Delete note | Elimina nota |
| `shortcut_search` | Search notes | Cerca nelle note |
| `shortcut_backup` | Back up the whole vault to a file | Backup dell'intera cassaforte in un file |
| `shortcut_import` | Exchange → Get (import) | Scambio → Ricevi (importa) |
| `shortcut_restore` | Restore from backup | Ripristina da backup |
| `shortcut_settings` | Settings | Impostazioni |
| `shortcut_lock` | Lock the vault | Blocca la cassaforte |
| `shortcut_quit` | Quit | Esci |
| `shortcut_escape` | Cancel dialog / close search | Annulla finestra / chiudi ricerca |
| `identity_title` | Identity & Contacts | Identità e contatti |
| `verify_label` | Verify | Verifica |
| `verify_yes` | Yes, matches | Sì, coincide |
| `verify_no` | No | No |
| `already_imported` | This note was already imported. | Questa nota è già stata importata. |
| `back_label` | ← Back | ← Indietro |
| `next_label` | Next → | Avanti → |
| `close_window_first` | Close this window first. | Chiudi prima questa finestra. |
| `filter_all_label` | All tags | Tutte le etichette |
| `save_the_code_first` | Save the recovery code and tick the box first. | Prima salva il codice di recupero e spunta la casella. |
| `recovery_code_copied` | Recovery code copied. Clipboard clears in 30 s. | Codice di recupero copiato. Gli appunti si svuotano tra 30 s. |
| `recovery_code_not_copied` | Could not copy the code. Write it down instead. | Impossibile copiare il codice. Annotalo a mano. |
| `job_lost` | That operation failed unexpectedly. Please try again. | Errore imprevisto nell'operazione. Riprova. |
| `vault_info_heading` | Vault Info | Info cassaforte |
| `vault_folder_label` | Vault folder | Cartella cassaforte |
| `vault_folder_tip` | Copies the vault folder path. Paste it into File Explorer's address bar or a terminal. | Copia il percorso della cartella della cassaforte. Incollalo nella barra degli indirizzi di Esplora file o in un terminale. |
| `shortcuts_footnote` | Shortcuts follow physical key positions, so they work on any keyboard layout — Cyrillic and Greek included. | Le scorciatoie seguono la posizione fisica dei tasti, quindi funzionano con ogni layout, cirillico e greco compresi. |
| `info_notes_used` | Notes used | Note usate |
| `info_contacts` | Contacts | Contatti |
| `info_vault_id` | Vault ID | ID cassaforte |
| `info_created` | Created | Creata |
| `info_tpm` | TPM Protection | Protezione TPM |
| `id_public_key_label` | Your public key (share this with contacts): | La tua chiave pubblica (condividila con i contatti): |
| `id_public_key_copied` | Public key copied. | Chiave pubblica copiata. |
| `id_no_contacts` | No contacts yet. | Ancora nessun contatto. |
| `id_readd` | ⚠ Re-add | ⚠ Riaggiungi |
| `id_contact_removed_session` | Contact removed in this session only | Contatto rimosso solo in questa sessione |
| `id_verification_not_saved` | Verification not saved | Verifica non salvata |
| `id_name_label` | Name: | Nome: |
| `id_contact_name_hint` | Contact name (a–z, A–Z, 0–9) | Nome del contatto (a–z, A–Z, 0–9) |
| `id_contact_name_rejected` | Only English letters and digits: a–z, A–Z, 0–9. | Solo lettere inglesi e cifre: a–z, A–Z, 0–9. |
| `id_their_key_label` | Their public key (agamem1…): | La sua chiave pubblica (agamem1…): |
| `id_key_hint` | agamem1… | agamem1… |
| `id_add` | Add | Aggiungi |
| `id_clear` | Clear | Svuota |
| `id_contact_not_saved` | Contact not saved | Contatto non salvato |
| `send_title` | Send Note | Invia nota |
| `send_independent_of_tpm` | Exchange files use recipient's identity key — independent of TPM binding. | I file di scambio usano la chiave d'identità del destinatario, indipendente dal legame TPM. |
| `send_no_contacts` | No contacts yet. Add a contact in Identity → Contacts. | Ancora nessun contatto. Aggiungine uno da Identità → Contatti. |
| `send_to` | Send to: | Invia a: |
| `send_not_verified_warning` | ⚠ Selected contact fingerprint not verified.<br>Verify in Identity → Contacts before sending. | ⚠ Impronta del contatto scelto non verificata.<br>Verificala da Identità → Contatti prima di inviare. |
| `send_open_within` | The contact must open the file within 7 days. After that it will not open. | Il contatto deve aprire il file entro 7 giorni. Dopo non si aprirà più. |
| `common_close` | Close | Chiudi |
| `send_button` | Send (save file) | Invia (salva file) |
| `send_no_identity` | No identity — generate one in the Identity dialog. | Nessuna identità: generane una nella finestra Identità. |
| `send_no_contact` | No contact selected. | Nessun contatto scelto. |
| `send_verify_first` | Cannot send: verify the contact fingerprint first. | Impossibile inviare: verifica prima l'impronta del contatto. |
| `send_outdated_key` | Not sent: the contact's key is outdated. Re-add the contact in Identity → Contacts. | Non inviato: la chiave del contatto è obsoleta. Riaggiungi il contatto da Identità → Contatti. |
| `exchange_file_filter` | AgamemLock Secure Exchange | Scambio sicuro AgamemLock |
| `incoming_unknown_fp` | (unknown) | (sconosciuta) |
| `incoming_unknown_sender` | Unknown sender | Mittente sconosciuto |
| `incoming_title` | Incoming Secure Note | Nota sicura in arrivo |
| `incoming_verified` | ✓ Signature verified | ✓ Firma verificata |
| `incoming_verified_unknown` | ⚠ Signature verified (unknown sender) | ⚠ Firma verificata (mittente sconosciuto) |
| `incoming_import` | Import Note | Importa nota |
| `err_session_incomplete` | the vault session is incomplete | la sessione della cassaforte è incompleta |
| `err_vault_not_open` | the vault is not open | la cassaforte non è aperta |
| `id_identity_not_saved` | Identity not saved: {error} | Identità non salvata: {error} |
| `fingerprint_line` | Fingerprint: {fp} | Impronta: {fp} |
| `id_delete_contact` | Delete {name}? | Eliminare {name}? |
| `verify_question` | Verify {name}? | Verificare {name}? |
| `verify_instruction` | Same as in {name}'s My Identity? Check by call or in person. | Uguale a La mia identità di {name}? Controlla per telefono o di persona. |
| `id_max_contacts` | Maximum {max} contacts reached. | Raggiunto il massimo di {max} contatti. |
| `id_invalid_key` | Invalid key: {error} | Chiave non valida: {error} |
| `id_key_exists` | This key is already saved as "{name}". | Questa chiave è già salvata come «{name}». |
| `send_sending` | Sending: "{title}" | Invio: «{title}» |
| `send_contact_unverified` | ? {name} (not verified) | ? {name} (non verificato) |
| `send_export_failed` | Export failed: {error} | Esportazione non riuscita: {error} |
| `send_sent` | Sent to {name} — file saved. | Inviato a {name}: file salvato. |
| `send_failed_save` | Failed to save: {error} | Salvataggio non riuscito: {error} |
| `send_failed_nothing_written` | Failed to save: {error} Nothing was written — any file already at that path is unchanged. | Salvataggio non riuscito: {error} Non è stato scritto nulla: un file già presente in quel percorso è invariato. |
| `incoming_from` | From: {name} | Da: {name} |
| `incoming_sent` | Sent: {date} | Inviata: {date} |
| `incoming_note` | Note: "{title}" | Nota: «{title}» |
| `incoming_imported` | Note "{title}" imported. | Nota «{title}» importata. |
| `incoming_imported_session_only` | Note "{title}" imported into this session only — the vault was not saved: {error} | Nota «{title}» importata solo in questa sessione; la cassaforte non è stata salvata: {error} |
| `incoming_import_failed` | Import failed: {error} | Importazione non riuscita: {error} |
| `context_with_reason` | {context}: {reason} | {context}: {reason} |
| `indicator_not_saved` | ⚠ not saved to disk | ⚠ non salvato su disco |
| `indicator_capture` | ⚠ screen capture not blocked | ⚠ acquisizione schermo non bloccata |
| `help_shortcuts` | Shortcuts | Scorciatoie |
| `help_features` | Features Wiki | Guida alle funzioni |
| `help_about` | About | Informazioni |
| `help_licences` | Licences | Licenze |
| `lock_job_incomplete` | The vault was locked. The operation it waited for did not complete. | La cassaforte è stata bloccata. L'operazione attesa non è terminata. |
| `lock_file_window_open` | The vault was locked while a file window was open. No file was saved or opened. | La cassaforte è stata bloccata con una finestra dei file aperta. Nessun file è stato salvato o aperto. |
| `lock_unsaved_not_saved` | Your unsaved changes could not be saved before the vault locked. {reason} | Non è stato possibile salvare le modifiche prima del blocco della cassaforte. {reason} |
| `lock_title_not_saved` | Your text was saved, but the new title was not. {reason} | Il testo è stato salvato, il nuovo titolo no. {reason} |
| `lock_job_incomplete_why` | The vault was locked. The operation it waited for did not complete: {reason} | La cassaforte è stata bloccata. L'operazione attesa non è terminata: {reason} |
| `wiki_1_title` | Note list | Elenco note |
| `wiki_1_1_label` | [+]  New note | [+]  Nuova nota |
| `wiki_1_1_text` | Creates a note; greyed out at 999 notes. | Crea una nota; disattivato a 999 note. |
| `wiki_1_2_label` | [🔍]  Search | [🔍]  Cerca |
| `wiki_1_2_text` | Opens the search bar, which filters the list. | Apre la barra di ricerca, che filtra l'elenco. |
| `wiki_1_3_label` | [⇅]  Sort | [⇅]  Ordina |
| `wiki_1_3_text` | Newest or oldest first, by most recently changed. | Più recenti o meno recenti prima, per ultima modifica. |
| `wiki_1_4_label` | [Edit] / [Save] | [Modif.] / [Salva] |
| `wiki_1_4_text` | Edit the selected note, then save it. | Modifica la nota scelta, poi salvala. |
| `wiki_1_5_label` | [🗑]  Delete | [🗑]  Elimina |
| `wiki_1_5_text` | Deletes the selected note after a confirmation. | Elimina la nota scelta dopo una conferma. |
| `wiki_1_6_label` | Search: titles or content | Cerca: titoli o contenuto |
| `wiki_1_6_text` | Content reads every note on each keystroke. | «Contenuto» legge ogni nota a ogni tasto. |
| `wiki_2_title` | Editing | Modifica |
| `wiki_2_1_label` | Viewing | Lettura |
| `wiki_2_1_text` | A note opens read-only; you can select and copy. | La nota si apre in sola lettura; puoi selezionare e copiare. |
| `wiki_2_2_label` | Editing | Modifica |
| `wiki_2_2_text` | Opens the note to edit; one Save writes title and text. | Apre la nota da modificare; un Salva scrive titolo e testo. |
| `wiki_2_3_label` | [↩] [↪]  Undo and Redo | [↩] [↪]  Annulla e Ripeti |
| `wiki_2_3_text` | Takes back or redoes a change, while editing. | Annulla o ripete una modifica mentre modifichi. |
| `wiki_2_4_label` | Right-click menu | Menu tasto destro |
| `wiki_2_4_text` | Copy; Paste too while editing. | Copia; anche Incolla durante la modifica. |
| `wiki_2_5_label` | Unsaved Changes | Modifiche non salvate |
| `wiki_2_5_text` | Asked before leaving an edited note: save or discard. | Chiesto prima di lasciare una nota modificata: salva o scarta. |
| `wiki_3_title` | Exchange | Scambio |
| `wiki_3_1_label` | Send | Invia |
| `wiki_3_1_text` | Writes the note to a file encrypted for one contact. | Scrive la nota in un file cifrato per un contatto. |
| `wiki_3_2_label` | Get | Ricevi |
| `wiki_3_2_text` | Opens an .agasec exchange file. | Apre un file di scambio .agasec. |
| `wiki_3_3_label` | My Identity | La mia identità |
| `wiki_3_3_text` | Your public key, to share; [Copy] copies it. | La tua chiave pubblica, da condividere; [Copia] la copia. |
| `wiki_3_4_label` | Contacts | Contatti |
| `wiki_3_4_text` | [Verify] asks you to confirm the fingerprint you checked. | [Verifica] ti fa confermare l'impronta controllata. |
| `wiki_3_5_label` | Add Contact | Aggiungi contatto |
| `wiki_3_5_text` | A name and their agamem1… key. | Un nome e la sua chiave agamem1… |
| `wiki_3_note` | AgamemLock never sends files; you pass them on and verify each contact yourself. | AgamemLock non invia mai file: li consegni tu e verifichi tu ogni contatto. |
| `wiki_4_title` | Settings | Impostazioni |
| `wiki_4_1_label` | Auto-lock | Blocco automatico |
| `wiki_4_1_text` | A countdown from unlock, not an idle timer. | Un conto alla rovescia dallo sblocco, non da inattività. |
| `wiki_4_2_label` | Master Password | Password principale |
| `wiki_4_2_text` | Changes the password the vault opens with. | Cambia la password che apre la cassaforte. |
| `wiki_4_3_label` | TPM Protection | Protezione TPM |
| `wiki_4_3_text` | Ties the vault to this computer's chip. | Lega la cassaforte al chip di questo computer. |
| `wiki_4_4_label` | Backup vault | Backup della cassaforte |
| `wiki_4_4_text` | A copy that needs its password and recovery code. | Una copia che chiede la sua password e il codice di recupero. |
| `wiki_4_5_label` | Restore vault | Ripristina cassaforte |
| `wiki_4_5_text` | Replaces the vault with a backup. | Sostituisce la cassaforte con un backup. |
| `wiki_4_6_label` | The flame | La fiamma |
| `wiki_4_6_text` | Bottom-right; destroys the vault after two confirmations. | In basso a destra; distrugge la cassaforte dopo due conferme. |
| `wiki_4_7_label` | Help row | Riga dell'aiuto |
| `wiki_4_7_text` | Shortcuts, this wiki, and About. | Scorciatoie, questa guida e Informazioni. |
| `wiki_4_8_label` | Vault Info | Info cassaforte |
| `wiki_4_8_text` | Usage, vault ID, creation date; copies the folder path. | Uso, ID, data di creazione; copia il percorso della cartella. |
| `wiki_4_9_label` | Screenshot prevention | Blocco acquisizioni |
| `wiki_4_9_text` | On by default, can be turned off in Settings; left out of captures. | Attivo di default; si spegne in Impostazioni. Fuori dalle acquisizioni. |
| `wiki_5_title` | Passwords | Password |
| `wiki_5_1_label` | Every new password | Ogni nuova password |
| `wiki_5_1_text` | 12+ with A-Z, a-z, 0-9 and a symbol, or 20+ of anything. | 12+ con A-Z, a-z, 0-9 e un simbolo, o 20+ qualsiasi. |
| `wiki_5_2_label` | Never | Mai |
| `wiki_5_2_text` | One character 3 times in a row, or a non-ASCII character. | Un carattere 3 volte di fila, o un carattere non ASCII. |
| `wiki_6_title` | Status bar and always on | Barra di stato e funzioni sempre attive |
| `wiki_6_1_label` | [🔒]  Lock | [🔒]  Blocca |
| `wiki_6_1_text` | Locks now and clears the clipboard. | Blocca subito e svuota gli appunti. |
| `wiki_6_2_label` | auto-lock countdown | conto alla rovescia del blocco |
| `wiki_6_2_text` | Time left before the vault locks itself. | Tempo prima che la cassaforte si blocchi da sola. |
| `wiki_6_3_label` | Clipboard clears itself | Gli appunti si svuotano da soli |
| `wiki_6_3_text` | 30 seconds after a copy, or at once on lock. | 30 secondi dopo una copia, o subito al blocco. |
| `wiki_6_5_label` | Wrong-password delay | Attesa dopo password errate |
| `wiki_6_5_text` | Up to eight hours; the count is in the vault. | Fino a otto ore; il conteggio è nella cassaforte. |
| `wiki_6_6_label` | Auto-lock countdown | Conto alla rovescia del blocco |
| `wiki_6_6_text` | Turns red in its last minute. | Diventa rosso nell'ultimo minuto. |
| `about_1_title` | What it is | Che cos'è |
| `about_1_text` | An encrypted notepad: your notes in one encrypted file on this computer. Forget the master password and nobody can recover them — not you, not the author. | Un blocco note cifrato: le tue note in un unico file cifrato su questo computer. Se dimentichi la password principale nessuno può recuperarle, né tu né l'autore. |
| `about_2_title` | Offline | Offline |
| `about_2_text` | No network code: no internet access, account, cloud or telemetry. | Nessun codice di rete: niente internet, account, cloud o telemetria. |
| `about_3_title` | Vault and backups | Cassaforte e backup |
| `about_3_text` | Argon2id (256 MiB per guess) and XChaCha20-Poly1305. A backup needs its own password and a recovery code; neither opens it alone. | Argon2id (256 MiB a tentativo), XChaCha20-Poly1305. Un backup richiede la sua password e un codice di recupero; nessuno dei due basta da solo. |
| `about_4_title` | TPM binding | Legame TPM |
| `about_4_text` | Optional; ties the vault to this computer's TPM 2.0. It limits where the vault opens and is not a second factor. | Facoltativo; lega la cassaforte al TPM 2.0 di questo computer. Limita dove si apre e non è un secondo fattore. |
| `about_5_title` | Secure exchange | Scambio sicuro |
| `about_5_text` | One note to one contact as an .agasec file: X25519 key agreement, signed with Ed25519, encrypted for their key alone. | Una nota a un contatto come file .agasec: accordo di chiavi X25519, firma Ed25519, cifrata solo per la sua chiave. |
| `info_on` | On | Attiva |
| `info_off` | Off | Disattiva |
| `about_footer` | Windows 10/11, x86-64 and ARM64 · Version {version} · Licence: {licence} · Author: Roman Ivat | Windows 10/11, x86-64/ARM64 · Versione {version} · Licenza: {licence} · Autore: Roman Ivat |
| `about_legal` | Free software: you may share and change it under GPL-3.0-only. It comes without any warranty and has not been independently audited; how you use it is your responsibility. | Software libero: puoi condividerlo e modificarlo secondo la GPL-3.0-only. È fornito senza alcuna garanzia e senza audit indipendente; come lo usi è una tua responsabilità. |
| `step_label` | Step {x} of {n} | Passo {x} di {n} |
| `note_edit` | Edit | Modif. |
| `note_save` | Save | Salva |
| `editor_select_note` | Select a note from the list | Scegli una nota dall'elenco |
| `editor_hint` | Edit your note, then press Save. | Modifica la nota, poi premi Salva. |
| `menu_copy` | Copy | Copia |
| `menu_paste` | Paste | Incolla |
| `search_content` | Content | Contenuto |
| `search_hint` | Search… | Cerca… |
| `filter_tag_tooltip` | Show only the notes with one tag | Mostra solo le note con un'etichetta |
| `filter_clear_tooltip` | Show every tag | Mostra tutte le etichette |
| `content_search_notice` | ⚠ Content search active — a copy of every note is held in memory while enabled. | ⚠ Ricerca nel contenuto attiva: finché è attiva, una copia di ogni nota resta in memoria. |
| `wait_until_unlock` | Wait until the unlock finishes. | Attendi la fine dello sblocco. |
| `wait_until_create` | Wait until the new vault finishes. | Attendi che la nuova cassaforte sia creata. |
| `wait_until_open_backup` | Wait until opening the backup finishes. | Attendi che il backup sia aperto. |
| `wait_until_restore` | Wait until the restore finishes. | Attendi la fine del ripristino. |
| `wait_until_backup` | Wait until the backup finishes. | Attendi la fine del backup. |
| `wait_until_change_password` | Wait until the password change finishes. | Attendi la fine del cambio password. |
| `wait_until_enable_tpm` | Wait until enabling TPM protection finishes. | Attendi la fine dell'attivazione della protezione TPM. |
| `wait_until_disable_tpm` | Wait until disabling TPM protection finishes. | Attendi la fine della disattivazione della protezione TPM. |
| `settings_enable_capture` | Block Screen Capture | Blocca acquisizioni schermo |
| `settings_disable_capture` | Allow Screen Capture | Consenti acquisizioni schermo |
| `enable_capture_title` | Block Screen Capture | Blocca acquisizioni schermo |
| `disable_capture_title` | Allow Screen Capture | Consenti acquisizioni schermo |
| `capture_blocks` | While this vault is open, Windows hides the AgamemLock window from screenshots, screen recording and screen sharing. | Finché questa cassaforte è aperta, Windows nasconde la finestra di AgamemLock a screenshot, registrazioni e condivisione dello schermo. |
| `capture_limits` | It cannot stop a camera or a phone pointed at the screen. Some systems refuse it — remote desktop, some virtual machines and drivers; the status bar then says so. | Non può impedire di riprendere lo schermo con una fotocamera o un telefono. Alcuni sistemi lo rifiutano (desktop remoto, alcune macchine virtuali e driver); in quel caso lo dice la barra di stato. |
| `capture_stored` | The setting is kept inside the encrypted vault, so it travels with backups. With no vault open, nothing is hidden. | L'impostazione è salvata dentro la cassaforte cifrata, quindi è inclusa nei backup. Senza una cassaforte aperta non si nasconde nulla. |
| `capture_enter_enable` | Enter master password to block screen capture: | Password principale per bloccare le acquisizioni: |
| `capture_on_state` | On — this window is hidden from screen capture | Attivo: questa finestra è nascosta alle acquisizioni |
| `capture_allowing` | Allowing screen capture lets screenshots, recordings and screen sharing show this window, notes included. | Consentendo le acquisizioni, screenshot, registrazioni e condivisione dello schermo mostreranno questa finestra, note comprese. |
| `capture_enter_disable` | Enter master password to allow screen capture: | Password principale per consentire le acquisizioni: |
| `capture_state_on` | Screen capture is blocked while this vault is open. | Acquisizioni dello schermo bloccate finché questa cassaforte è aperta. |
| `capture_state_off` | Screen capture is allowed. | Acquisizioni dello schermo consentite. |
| `capture_not_saved` | Not saved: the setting is unchanged. | Non salvato: l'impostazione non è cambiata. |
| `wait_until_enable_capture` | Wait until blocking screen capture finishes. | Attendi la fine del blocco delle acquisizioni. |
| `wait_until_disable_capture` | Wait until allowing screen capture finishes. | Attendi che le acquisizioni siano consentite. |
| `already_running` | AgamemLock is already running. | AgamemLock è già in esecuzione. |
| `already_running_with_file` | AgamemLock is already running. Please open the file from inside AgamemLock. | AgamemLock è già in esecuzione. Apri il file da AgamemLock. |
| `selftest_failed` | AgamemLock cannot start: this copy failed its cryptographic self-test, so it could not read or write vaults correctly. Your vault file has not been touched. Reinstall AgamemLock from the Microsoft Store. | AgamemLock non può avviarsi: questa copia non ha superato l’autoverifica crittografica, quindi non potrebbe leggere né scrivere correttamente le casseforti. Il file della tua cassaforte non è stato toccato. Reinstalla AgamemLock da Microsoft Store. |
| `window_failed` | AgamemLock could not open its window and has to close. Restart the computer, install the updates for Windows and for the graphics driver, and try again. Reason: {error} | AgamemLock non è riuscito ad aprire la sua finestra e deve chiudersi. Riavvia il computer, installa gli aggiornamenti di Windows e del driver grafico e riprova. Motivo: {error} |
| `file_and_error` | {name}: {error} | {name}: {error} |
| `core_err_auth` | Vault integrity verification failed. | Verifica dell'integrità della cassaforte non riuscita. |
| `core_err_malformed` | This file is not a readable AgamemLock vault. It may be damaged, incomplete, or not an AgamemLock file at all. | Questo file non è una cassaforte AgamemLock leggibile. Potrebbe essere danneggiato, incompleto o non essere affatto un file AgamemLock. |
| `core_err_recovery_code_required` | This backup needs its recovery code as well as the password. | Questo backup richiede il codice di recupero oltre alla password. |
| `core_err_legacy_format` | This vault was created with an older version of AgamemLock and cannot be opened. Please create a new vault. | Questa cassaforte è stata creata con una versione precedente di AgamemLock e non si può aprire. Crea una nuova cassaforte. |
| `core_err_damaged_body` | The password is correct; this vault's contents are damaged. | La password è corretta; il contenuto di questa cassaforte è danneggiato. |
| `core_err_vault_damaged` | The password is correct; this vault file's contents are damaged. Recover from an interrupted save or vault-safety copy in the vault folder, or from a backup. | La password è corretta; il contenuto di questo file di cassaforte è danneggiato. Recuperalo da un salvataggio interrotto o da una copia vault-safety nella cartella della cassaforte, oppure da un backup. |
| `core_err_wrong_password` | Wrong password. | Password errata. |
| `core_err_wrong_password_or_code` | The password or the recovery code is wrong. | La password o il codice di recupero è errato. |
| `core_tpm_key_not_found` | TPM key not found. If the TPM was cleared, this vault cannot be recovered. | Chiave TPM non trovata. Se il TPM è stato azzerato, questa cassaforte non si può recuperare. |
| `core_hardware_bound` | This vault is hardware-bound to a different machine. | Questa cassaforte è legata all'hardware di un altro computer. |
| `core_appdata_not_set` | APPDATA / LOCALAPPDATA environment variable not set | variabile d'ambiente APPDATA / LOCALAPPDATA non impostata |
| `core_cannot_read_vault` | cannot read vault: {error} | impossibile leggere la cassaforte: {error} |
| `core_vault_destroyed` | Not written: a panic wipe has destroyed this vault directory. | Non scritto: una cancellazione d'emergenza ha distrutto questa cartella della cassaforte. |
| `core_destination_is_vault` | Not saved: this file is the vault in use. Choose another name or folder. | Non salvato: questo file è la cassaforte in uso. Scegli un altro nome o un'altra cartella. |
| `core_copy_needs_name` | a copy needs a file name | una copia richiede un nome file |
| `core_cannot_create_copy` | cannot create the copy: {error} | impossibile creare la copia: {error} |
| `core_cannot_copy` | cannot copy: {error} | impossibile copiare: {error} |
| `core_copy_names_taken` | every name for a copy made this second is taken ({n} tried) | tutti i nomi per una copia fatta in questo secondo sono occupati ({n} provati) |
| `core_atomic_rename_failed` | atomic rename failed: {error} | rinomina atomica non riuscita: {error} |
| `core_cannot_create_vault_dir` | cannot create vault directory: {error} | impossibile creare la cartella della cassaforte: {error} |
| `core_cannot_set_dir_permissions` | cannot set directory permissions: {error} | impossibile impostare i permessi della cartella: {error} |
| `core_cannot_create_temp` | cannot create temp file: {error} | impossibile creare il file temporaneo: {error} |
| `core_cannot_write_temp` | cannot write temp file: {error} | impossibile scrivere il file temporaneo: {error} |
| `core_fsync_failed` | fsync failed: {error} | fsync non riuscito: {error} |
| `core_cannot_create_dir` | cannot create directory: {error} | impossibile creare la cartella: {error} |
| `core_destination_needs_name` | a destination needs a file name | una destinazione richiede un nome file |
| `core_cannot_create_file` | cannot create file: {error} | impossibile creare il file: {error} |
| `core_cannot_write_file` | cannot write file: {error} | impossibile scrivere il file: {error} |
| `core_vault_dir_unresolved` | the vault directory did not resolve: {error} | impossibile determinare la cartella della cassaforte: {error} |
| `core_vault_file_unreadable` | a vault-format file in the vault directory could not be read | impossibile leggere un file in formato cassaforte nella cartella della cassaforte |
| `core_vault_dir_unlisted` | the vault directory could not be listed: {error} | impossibile elencare la cartella della cassaforte: {error} |
| `core_vault_dir_entry_unreadable` | a vault directory entry could not be read: {error} | impossibile leggere una voce della cartella della cassaforte: {error} |
| `core_vault_file_bad_header` | a vault-format file in the vault directory has an unreadable header | un file in formato cassaforte nella cartella della cassaforte ha un'intestazione illeggibile |
| `core_vault_rewritten` | Not saved: the vault file was changed after this session opened it (a new password, a TPM change or a restore). Lock and unlock again to continue. | Non salvato: il file della cassaforte è cambiato dopo che questa sessione l'ha aperto (nuova password, modifica TPM o ripristino). Blocca e sblocca di nuovo per continuare. |
| `core_not_tpm_protected` | This vault is not TPM-protected. | Questa cassaforte non è protetta da TPM. |
| `core_invalid_vault_name` | Invalid vault name | Nome della cassaforte non valido |
| `core_invalid_tpm_key_name` | Invalid TPM key name | Nome della chiave TPM non valido |
| `core_code_and_hardware` | a container cannot require a recovery code and be hardware-bound | un contenitore non può richiedere un codice di recupero ed essere legato all'hardware |
| `core_cannot_move_recovered` | cannot move the recovered save: {error} | impossibile spostare il salvataggio recuperato: {error} |
| `core_cannot_remove_temp` | cannot remove the temp file: {error} | impossibile rimuovere il file temporaneo: {error} |
| `core_temp_changed` | the temp file changed after it was read | il file temporaneo è cambiato dopo la lettura |
| `core_copy_not_read_back` | {why}; the copy at {path} could not be read back | {why}; impossibile rileggere la copia in {path} |
| `core_copy_kept` | {why}; the copy at {path} was kept: it is the only file holding those bytes | {why}; la copia in {path} è stata conservata: è l'unico file con quei byte |
| `core_interrupted_save_not_moved` | Your password opens a save that was interrupted, but it could not be put in place, so nothing was changed and this attempt was counted. Check that the vault folder can be written, then try again. | La password apre un salvataggio interrotto, ma non è stato possibile metterlo al suo posto: non è cambiato nulla e questo tentativo è stato contato. Verifica che la cartella della cassaforte sia scrivibile e riprova. |
| `core_interrupted_save_not_promoted` | A save that was interrupted could not be put in place, so your vault was opened as it stands. The interrupted save is still beside it: the next unlock tries again, and a save before then replaces it. | Non è stato possibile mettere al suo posto un salvataggio interrotto, quindi la cassaforte è stata aperta così com'è. Il salvataggio interrotto resta lì accanto: il prossimo sblocco riprova, e un salvataggio prima di allora lo sostituisce. |
| `core_promotion_declined` | Nothing was changed: the vault in place was not replaced and the interrupted save was left where it is. Try the password the vault in place opens with. | Non è cambiato nulla: la cassaforte attuale non è stata sostituita e il salvataggio interrotto è rimasto dov'era. Prova la password con cui si apre la cassaforte attuale. |
| `core_interrupted_save_left` | An interrupted save beside your vault could not be moved. Your next save replaces it. | Non è stato possibile spostare un salvataggio interrotto accanto alla cassaforte. Il prossimo salvataggio lo sostituirà. |
| `core_recovered_old_kept` | Interrupted save recovered. Old vault kept as {name}. | Salvataggio interrotto recuperato. Vecchia cassaforte conservata come {name}. |
| `core_older_save_kept` | An older interrupted save was found; kept as {name}. | Trovato un salvataggio interrotto più vecchio; conservato come {name}. |
| `core_unreadable_save_kept` | An unreadable interrupted save was kept as {name}. | Un salvataggio interrotto illeggibile è stato conservato come {name}. |
| `core_save_restored` | A save was interrupted. The complete copy left beside your vault has been restored — enter your password to check it. | Un salvataggio è stato interrotto. La copia completa lasciata accanto alla cassaforte è stata ripristinata: inserisci la password per verificarla. |
| `core_save_restored_from` | A save was interrupted. The complete copy from {date} has been restored — enter your password to check it. | Un salvataggio è stato interrotto. La copia completa del {date} è stata ripristinata: inserisci la password per verificarla. |
| `core_invalid_public_key` | invalid public key: {error} | chiave pubblica non valida: {error} |
| `core_signature_failed` | signature verification failed | verifica della firma non riuscita |
| `core_key_prefix` | Key must start with 'agamem1' | La chiave deve iniziare con 'agamem1' |
| `core_invalid_base58` | invalid base58: {error} | base58 non valido: {error} |
| `core_key_length` | expected 64 bytes, got {n} | attesi 64 byte, ricevuti {n} |
| `core_not_enough_memory` | Not enough memory to unlock. AgamemLock needs about {mib} MiB free to derive the vault key. Close some applications and try again. | Memoria insufficiente per sbloccare. AgamemLock ha bisogno di circa {mib} MiB liberi per derivare la chiave della cassaforte. Chiudi alcune applicazioni e riprova. |
| `core_clipboard_access_failed` | clipboard access failed: {error} | accesso agli appunti non riuscito: {error} |
| `core_clipboard_read_failed` | clipboard read failed: {error} | lettura degli appunti non riuscita: {error} |
| `core_clipboard_clear_failed` | clipboard clear failed: {error} | svuotamento degli appunti non riuscito: {error} |
| `core_vault_file_gone` | a vault-format file in the vault directory was gone before it could be read | un file in formato cassaforte nella cartella della cassaforte è sparito prima di poter essere letto |
| `core_vault_file_unopened` | a vault-format file in the vault directory could not be opened | impossibile aprire un file in formato cassaforte nella cartella della cassaforte |
| `core_encryption_failed` | encryption failed | cifratura non riuscita |
| `core_tag_mismatch` | decryption failed: authentication tag mismatch | decifratura non riuscita: il tag di autenticazione non corrisponde |
| `core_code_length` | A recovery code has {chars} characters; this one has {found}. | Un codice di recupero ha {chars} caratteri; questo ne ha {found}. |
| `core_code_symbol` | That is not a recovery code: it contains a character no code uses. | Questo non è un codice di recupero: contiene un carattere che nessun codice usa. |
| `core_code_not_canonical` | That is not a recovery code this application could have produced. | Questo non è un codice di recupero che questa applicazione potrebbe aver prodotto. |
| `core_code_check` | That recovery code has a typing mistake in it. Check it and try again. | Il codice di recupero contiene un errore di battitura. Controllalo e riprova. |
| `core_vault_full` | Vault is full (max {max} notes). | La cassaforte è piena (max {max} note). |
| `core_title_too_long` | Title must be {max} characters or fewer. | Il titolo deve avere al massimo {max} caratteri. |
| `core_title_empty` | Title must not be empty. | Il titolo non può essere vuoto. |
| `core_content_too_long` | Content must be {max} characters or fewer. | Il contenuto deve avere al massimo {max} caratteri. |
| `core_note_not_found` | Note not found. | Nota non trovata. |
| `core_duplicate_title` | A note with this name already exists. | Esiste già una nota con questo nome. |
| `core_contacts_full` | Contact book is full (max {max} contacts). | La rubrica è piena (max {max} contatti). |
| `core_contact_name_too_long` | Contact name must be {max} characters or fewer. | Il nome del contatto deve avere al massimo {max} caratteri. |
| `core_tag_name_too_long` | A tag name must be {max} characters or fewer. | Il nome di un'etichetta deve avere al massimo {max} caratteri. |
| `core_duplicate_tag` | Two tags cannot have the same name. | Due etichette non possono avere lo stesso nome. |
| `core_vault_implausibly_large` | vault file is implausibly large | il file della cassaforte è di dimensioni non plausibili |
| `core_cannot_read_vault_file` | cannot read vault file: {error} | impossibile leggere il file della cassaforte: {error} |
| `core_not_a_container` | the vault file is not a readable container | il file della cassaforte non è un contenitore leggibile |
| `core_cannot_open_vault_file` | cannot open vault file: {error} | impossibile aprire il file della cassaforte: {error} |
| `core_cannot_seek_vault_file` | cannot seek vault file: {error} | impossibile posizionarsi nel file della cassaforte: {error} |
| `core_cannot_write_trailer` | cannot write counter trailer: {error} | impossibile scrivere il contatore dei tentativi: {error} |
| `core_cannot_truncate_vault_file` | cannot truncate vault file: {error} | impossibile troncare il file della cassaforte: {error} |
| `core_fsync_vault_file_failed` | fsync vault file failed: {error} | fsync del file della cassaforte non riuscito: {error} |
| `core_cannot_stat_vault_file` | cannot stat vault file: {error} | impossibile interrogare il file della cassaforte: {error} |
| `core_unchargeable` | The vault file cannot be written, so this attempt cannot be recorded. Restore write access to the vault file, then try again. | Il file della cassaforte non è scrivibile, quindi questo tentativo non può essere registrato. Ripristina l'accesso in scrittura al file della cassaforte e riprova. |
| `core_not_a_container_long` | The vault file is damaged: it is not a readable AgamemLock vault. Restore from a backup to recover it. | Il file della cassaforte è danneggiato: non è una cassaforte AgamemLock leggibile. Ripristina un backup per recuperarlo. |
| `core_no_machine_id` | this machine has no stable identifier to key the counter with | questo computer non ha un identificativo stabile per la chiave del contatore |
| `core_pw_ascii_note` | ASCII only, because a password typed under a different keyboard layout would not match when you need it most. | Solo ASCII, perché una password digitata con un altro layout di tastiera non coinciderebbe quando ti serve di più. |
| `core_pw_too_short` | Minimum 12 characters, or 20 with no other rules | Minimo 12 caratteri, o 20 senza altre regole |
| `core_pw_not_ascii` | ASCII only (English letters, digits, symbols) | Solo ASCII (lettere inglesi, cifre, simboli) |
| `core_pw_no_upper` | Needs an uppercase letter (A-Z) | Serve una maiuscola (A-Z) |
| `core_pw_no_lower` | Needs a lowercase letter (a-z) | Serve una minuscola (a-z) |
| `core_pw_no_digit` | Needs a digit (0-9) | Serve una cifra (0-9) |
| `core_pw_no_special` | Needs a special character (!@# ...) | Serve un carattere speciale (!@# ...) |
| `core_pw_repeated` | No character 3 times in a row (aaa, 111) | Nessun carattere 3 volte di fila (aaa, 111) |
| `core_pw_rule_length` | At least 12 characters, or 20 with no other rules | Almeno 12 caratteri, o 20 senza altre regole |
| `core_pw_rule_upper` | One uppercase letter (A-Z) | Una maiuscola (A-Z) |
| `core_pw_rule_lower` | One lowercase letter (a-z) | Una minuscola (a-z) |
| `core_pw_rule_digit` | One digit (0-9) | Una cifra (0-9) |
| `core_pw_rule_special` | One special character  (!@# ...) | Un carattere speciale  (!@# ...) |
| `core_pw_rule_repeat` | No character 3 times in a row | Nessun carattere 3 volte di fila |
| `core_capture_warning` | Screen capture is not blocked: this window can be captured or shared. Vault still open. | L'acquisizione dello schermo non è bloccata: questa finestra può essere catturata o condivisa. Cassaforte ancora aperta. |
| `core_tpm_not_available` | TPM 2.0 is not available on this machine | TPM 2.0 non è disponibile su questo computer |
| `core_tpm_seal_failed` | TPM seal failed: {error} | sigillatura TPM non riuscita: {error} |
| `core_hardware_bound_detail` | This vault is hardware-bound to a different machine. ({error}) | Questa cassaforte è legata all'hardware di un altro computer. ({error}) |
| `core_tpm_delete_failed` | TPM key deletion failed: {error} | eliminazione della chiave TPM non riuscita: {error} |
| `core_tpm_not_owned` | TPM key left in place: it could not be shown to be one AgamemLock created | Chiave TPM lasciata al suo posto: impossibile dimostrare che l'abbia creata AgamemLock |
| `core_tpm_unseal_failed` | Decryption failed — wrong machine or TPM cleared | Decifratura non riuscita: computer diverso o TPM azzerato |
| `core_wipe_stat` | wipe: cannot stat: {error} | cancellazione: impossibile interrogare: {error} |
| `core_wipe_delete` | wipe: cannot delete: {error} | cancellazione: impossibile eliminare: {error} |
| `core_wipe_rewind` | wipe: cannot rewind: {error} | cancellazione: impossibile riavvolgere: {error} |
| `core_wipe_write` | wipe: write error: {error} | cancellazione: errore di scrittura: {error} |
| `core_wipe_flush` | wipe: flush error: {error} | cancellazione: errore di svuotamento buffer: {error} |
| `core_wipe_sync` | wipe: sync error: {error} | cancellazione: errore di sincronizzazione: {error} |
| `core_wipe_open` | wipe: cannot open: {error} | cancellazione: impossibile aprire: {error} |
| `core_cannot_create_safety` | cannot create safety backup: {error} | impossibile creare la copia di sicurezza: {error} |
| `core_exchange_too_large` | This exchange file is too large: a single-note .agasec file is at most 1 MiB. | Questo file di scambio è troppo grande: un file .agasec con una nota è al massimo 1 MiB. |
| `core_exchange_decrypt_failed` | decryption failed — wrong key or tampered file | decifratura non riuscita: chiave errata o file manomesso |
| `core_exchange_payload_too_large` | exchange payload too large for a single note | contenuto di scambio troppo grande per una sola nota |
| `core_exchange_invalid_note` | invalid note: {error} | nota non valida: {error} |
| `core_exchange_old_format` | This file uses the old ZELDASEC format which is no longer supported. Ask the sender to re-send using the updated AgamemLock. | Questo file usa il vecchio formato ZELDASEC, non più supportato. Chiedi al mittente di inviarlo di nuovo con AgamemLock aggiornato. |
| `core_exchange_too_short` | file too short | file troppo corto |
| `core_exchange_file_too_large` | file too large for a single-note exchange file | file troppo grande per uno scambio di una nota |
| `core_exchange_not_agasec` | not an AGASEC file | non è un file AGASEC |
| `core_exchange_version` | unsupported AGASEC version: {version} | versione AGASEC non supportata: {version} |
| `core_exchange_not_addressed` | this file is not addressed to you | questo file non è indirizzato a te |
| `core_exchange_replay_window` | message timestamp outside the ±7-day replay window | marca temporale del messaggio fuori dalla finestra anti-replay di ±7 giorni |

## The Store listing

From `packaging/STORE_LISTING.md`: each field in English, then in Italiano.

### Copyright and trademark info

English:

```text
© 2026 Roman Ivat. Free software under GPL-3.0-only.
```

Italiano:

```text
© 2026 Roman Ivat. Software libero con licenza GPL-3.0-only.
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

Italiano:

```text
AgamemLock è un blocco note cifrato e offline per Windows. Conserva ciò che preferiresti non mettere in un’app di note nel cloud — password, note private — in un unico file cifrato sul tuo computer.

Nessun account, nessun accesso, nessun cloud e nessuna sincronizzazione. L’app non contiene codice di rete: è progettata per non connettersi a Internet.

La cassaforte è progettata per aprirsi solo con la tua password principale, e le note vengono decifrate solo in memoria finché l’app è aperta. Se dimentichi la password principale, nessuno può recuperare la cassaforte: né tu né l’autore. Annotala, conservala in un posto sicuro e fai un backup.

Cosa puoi fare:
• Scrivere fino a 999 note, trovarle per titolo o contenuto e organizzarle con sette etichette colorate.
• Inviare una nota a un contatto come file .agasec cifrato. È cifrato solo per quel contatto e firmato con la tua chiave di identità. Non serve una password condivisa, e AgamemLock non invia il file al posto tuo: sei tu a consegnarlo.
• Eseguire il backup dell’intera cassaforte. Un backup è cifrato in modo che per aprirlo servano sia la sua password sia il codice di recupero mostrato quando lo crei.
• Se vuoi, legare la cassaforte al TPM 2.0 di questo computer, così il file della cassaforte, per come è progettato, non si apre su un altro computer. Limita dove si apre la cassaforte; non è un secondo fattore.
• Blocco dell’acquisizione dello schermo, attivo di default: mentre la cassaforte è aperta, AgamemLock chiede a Windows di escludere la sua finestra da screenshot, registrazioni e condivisione dello schermo. Puoi disattivarlo in Impostazioni. Non può fermare una fotocamera puntata sullo schermo, e alcuni sistemi lo rifiutano (desktop remoto, alcune macchine virtuali); in quel caso l’app te lo segnala.
• La cassaforte si blocca da sola dopo un tempo stabilito dallo sblocco. AgamemLock chiede a Windows, quando può, di tenere il testo copiato fuori dalla cronologia degli appunti, e lo cancella dopo 30 secondi o al blocco della cassaforte, a meno che nel frattempo tu non abbia copiato altro.
• La Cancellazione d’emergenza elimina la cassaforte e le sue copie dalla cartella dell’app dopo due conferme.

Cosa non è: AgamemLock non è un gestore di password. Non ha compilazione automatica nel browser, allegati né codici a due fattori. Le note in cinese, coreano, arabo, ebraico, thailandese o hindi vengono conservate per intero, ma le loro lettere appaiono come riquadri; il giapponese è visibile con l’interfaccia in giapponese.

AgamemLock non è stato sottoposto a un audit di sicurezza indipendente, e nessun software può essere garantito privo di vulnerabilità.

L’app è gratuita ed è fornita senza assistenza. L’autore non ha alcun obbligo di fornire assistenza, aggiornamenti, correzioni o funzionalità specifiche, né di mantenere l’app disponibile. Sei responsabile di verificare che possedere e usare software di crittografia sia legale dove ti trovi. Sei responsabile di ciò che conservi e condividi con AgamemLock e di usarlo in modo legale. L’autore non ha accesso né controllo sulle tue note o sui file che invii.

AgamemLock è software libero e open source con licenza GNU General Public License, versione 3: il codice sorgente è pubblico e l’app è fornita senza garanzia.

L’editore non ha accesso alle tue note, password o chiavi. Se dimentichi la password principale, o perdi la password di un backup o il suo codice di recupero, nessuno potrà recuperare quei dati, nemmeno l’editore. La sicurezza del tuo dispositivo e del tuo account Windows è una tua responsabilità.

Prima di disinstallare: disinstallando l’app viene eliminata anche la cassaforte. Fai prima un backup e disattiva la Protezione TPM se è attiva.

Disponibile in inglese, spagnolo, ucraino, tedesco, italiano e giapponese.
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

Italiano:

```text
note cifrate
blocco note offline
crittografia
note private
cassaforte
note sicure
scambio sicuro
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

Italiano:

```text
Offline: nessun account, nessun cloud, nessuna sincronizzazione, nessun codice di rete
Un unico file cifrato della cassaforte sul tuo computer, progettato per aprirsi solo con la password principale
Fino a 999 note, ricerca per titolo o contenuto, sette etichette colorate
Invio di una nota a un contatto come file .agasec cifrato e firmato
Backup cifrati con una password e un codice di recupero
Legame facoltativo al TPM 2.0 di questo computer
Blocco dell’acquisizione dello schermo mentre la cassaforte è aperta: attivo di default, disattivabile in Impostazioni
Blocco automatico, e testo copiato cancellato dagli appunti dopo 30 secondi
Cancellazione d’emergenza, dopo due conferme
Inglese, spagnolo, ucraino, tedesco, italiano e giapponese
```

### Short description

English:

```text
An offline encrypted notepad for Windows. Your notes stay in one encrypted file on your own computer: no account, no cloud, no network code. Send one note, encrypted and signed, to one contact, and keep backups protected by a recovery code.
```

Italiano:

```text
Un blocco note cifrato e offline per Windows. Le tue note restano in un unico file cifrato sul tuo computer: nessun account, nessun cloud, nessun codice di rete. Invia una nota cifrata e firmata a un contatto e proteggi i backup con un codice di recupero.
```

