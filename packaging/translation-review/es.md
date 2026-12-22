# Translation review — Español

This file is the Español interface and Store listing laid out for a reviewer:
below the marker, every catalogue key with the English beside it, then the
listing field by field. That part is generated from `src/i18n/es.rs` and
`packaging/STORE_LISTING.md` and checked against them on every test run
(`release::the_translation_review_files_are_current`); these notes above it
are kept as written. `I18N-02` stays open until a native speaker has read it.

## Review

**2026-12-22, catalogue — two new keys, `lock_title_not_saved` and `lock_file_window_open`.** What the lock screen says when a lock saved the text being edited but could not use its new title (`BUG-35`), and when the vault locked with one of Windows' file windows still open (`SEC-03`). Machine-checked for meaning against the English; terminology from this catalogue; part of the native-speaker review (`I18N-02`).

**2026-12-21, catalogue — two new keys, `window_failed` and `core_destination_is_vault`.** The message box shown when the application's window cannot be created (`BUG-21`), and the refusal to save a backup or an exchange file over the vault in use (`BUG-22`). Machine-checked for meaning against the English; terminology from this catalogue; part of the native-speaker review (`I18N-02`).

**2026-12-15, catalogue and Store listing — screen-capture protection on by default (`N3`, owner's decision of that date).** A new vault now starts with screen-capture protection on, and it can be turned off in Settings; every text that said it was off by default now says so. Changed in the catalogue: `wiki_4_9_text` (the Features wiki's Screenshot prevention line). English: "Off by default; when on, captures leave this window out." → "On by default, can be turned off in Settings; left out of captures." Before: «Desactivado por defecto; si se activa, oculta la ventana en las capturas.» After: «Activo por defecto; se desactiva en Configuración. Fuera de las capturas.» «Fuera de las capturas» keeps the fact under the row's own label («Sin capturas»); the longer «oculta la ventana en las capturas» did not fit one row beside the new default and the Settings clause. Changed in the Store listing: the description's screen-capture bullet — now on by default, AgamemLock *asks* Windows to leave its window out (design wording, as the clipboard bullet already said it), and it can be turned off in Settings; the camera and remote-desktop / virtual-machine limits are kept word for word: «Bloqueo de la captura de pantalla, activado por defecto: … AgamemLock pide a Windows que deje su ventana fuera de las capturas, las grabaciones y la pantalla compartida. Puedes desactivarlo en Configuración. …»; and the product feature: «Bloqueo de la captura de pantalla mientras la bóveda está abierta, activado por defecto; se puede desactivar en Configuración». No other key changed. Fits measured (`window::tests::every_shipped_language_fits_every_slot`, every Wiki line one row in all six languages); the listing limits by `release::the_store_listing_fits_the_fields_it_is_pasted_into`. Machine-checked for meaning; part of the native-speaker review (`I18N-02`).

**2026-12-08, Store listing — two disclaimers in the description (`DIS-01`, owner's decision (a)).** A new paragraph after the "not audited" one: the app is free and provided without support or any obligation to update it, and the user is responsible for the lawfulness of encryption software where they are. The English is the approved wording of the 2026-12-07 terms (sections 8 and 12), word for word; the translation uses this listing's own words for the app and the author. Machine-checked for meaning; part of the native-speaker review (`I18N-02`).

**2026-12-08, catalogue — Get takes only `.agasec` (`IMP-01`).** The single-note `.agamemlock` import is gone, and with it 14 keys (the Import note window, its busy and wait lines, its status lines and two core messages). One new key, `status_get_vault_file`: the status line when a vault-format file is picked in Get. English: "This is a vault file, not an .agasec exchange file. To open a backup, use Restore vault." Translation: «Es un archivo de bóveda, no un archivo de intercambio .agasec. Para abrir una copia, usa Restaurar bóveda.» `wiki_3_2_text` (the Features wiki's Get line) no longer names an `.agamemlock` note export: English "Opens an .agasec exchange file.", translation «Abre un archivo de intercambio .agasec.» Terms from this catalogue (`settings_restore`, `core_exchange_too_large`). Machine-checked for meaning; part of the native-speaker review (`I18N-02`).

**2026-12-08, catalogue — design, not outcome, in `wiki_3_1_text` (`CLM-02`).** The Features wiki's Send line said who alone can open an exchange file; like `about_5_text` on 2026-12-07, it now says what the file is encrypted for. English: "Writes the note to a file only one contact can open." → "Writes the note to a file encrypted for one contact." Before: «Guarda la nota en un archivo que solo un contacto puede abrir.» After: «Guarda la nota en un archivo cifrado para un contacto.» Machine-checked for meaning; part of the native-speaker review (`I18N-02`).

**2026-12-07, catalogue — one new key, `selftest_failed`.** The message box a failed startup self-test now shows before the process exits (until then the window vanished without a word). Machine-checked for meaning against the English; terminology from this catalogue (vault, Microsoft Store); part of the native-speaker review.

**2026-12-07, catalogue — button names without "Secure" (owner's decision).** `send_title` ("Send Note"), `safety_secure_delete` ("Delete") and `leftovers_delete_all` ("Delete All") dropped the word for "securely"; each translation now uses this catalogue's own words for "send", "note" and "delete" (`send_button`, `delete_button`), so the same action has the same name everywhere. Fits measured; part of the native-speaker review.

**2026-12-07, catalogue — design, not outcome, in three strings.** On the same instructions, and against the new English: `about_5_text` says an `.agasec` note is encrypted for the contact's key alone (was: opened only with their key); `recovery_code_intro` says the backup is encrypted with its password and this code (was: opens only with them), keeping disclaimer 1's "not even the author"; `status_safety_deleted` says the safety copy was overwritten and deleted (was: securely deleted — on SSD/NVMe the overwrite cannot reach the drive's own older copies, as `CLM-01` already says for notes). Machine-checked for meaning; fits measured by the fit tests; part of the native-speaker review.

**2026-12-07, Store listing — honest claims, user responsibility and copyright only.** On the owner's instructions of that date (pre-release audit), and against the English: (1) sentences that stated who can open a vault, a backup or an `.agasec` file as an outcome now state it as design ("by design", "is encrypted for that contact alone", "is encrypted so that opening it needs both"), and "never connects to the internet" became "is built not to connect"; (2) every description gained the user-responsibility paragraph (the publisher has no access to notes, passwords or keys; a forgotten master password or a lost backup password or recovery code is unrecoverable by anyone, the publisher included; the device and the Windows account are the user's to keep secure), checked in every language by `release::every_description_states_the_users_responsibility`; (3) the copyright field is the copyright line only — the English Windows trademark legend was removed. "Publisher" is rendered as the word the Microsoft Store itself uses for the listing's publisher in this language. These sentences are machine-checked for meaning only and are part of the native-speaker review (`I18N-02`). The security and legal sentences are now checked against `packaging/PRIVACY.md` and the Microsoft Store Standard Application License Terms (`LIC-03`, decision (a)): the product's own end-user terms were withdrawn.

**2026-12-06, fidelity review against the English (outcome 9).** This pass is mandatory before the first submission; under decision `D8`, the native-speaker review follows after it.

Scope: every key in `src/i18n/es.rs`, 625 strings and 3 plurals, and every field of the listing in `packaging/STORE_LISTING.md`. Each was checked against the English source, without relying on the earlier verdicts below, for:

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

Verdict: Accurate and natural on the whole. The common faults were dropped words where the English names an object («de recuperación», «cada uno», «en un archivo», «del mensaje»), a camera sentence narrowed to taking photos (catalogue and listing), and a clipped «Guard.».

### Changed in the catalogue (2026-12-06)

| Key | Before | After | Why |
|---|---|---|---|
| `create_name_invalid` | Nombre: solo a–z, A–Z, 0–9 y guion (máx. 20) | Nombre de la bóveda: solo a–z, A–Z, 0–9 y guion (máx. 20 caracteres) | Dropped 'vault' and 'characters'; '(máx. 20)' did not say 20 of what. |
| `status_outdated_contacts` | ⚠ Contactos con clave en formato antiguo: añádelos otra vez en Identidad → Contactos. | ⚠ Hay contactos con clave en formato antiguo. Vuelve a añadirlos en Identidad → Contactos. | Telegraphic: a heading-like fragment instead of a sentence. |
| `recovery_code_title` | Código de recuperación | Código de recuperación de la copia | Dropped 'backup': the code belongs to one backup. |
| `safety_to_open` | Para abrir una: Restaurar copia y elige este archivo. | Para abrir una: usa Restaurar copia y elige este archivo. | Mixed a label with an imperative; now one instruction. |
| `tag_names_instruction` | Hasta {max} caracteres, sin repetir; uno vacío usa el predeterminado. | Hasta {max} caracteres cada uno, sin repetir; uno vacío usa el predeterminado. | Dropped 'each': the limit is per name. |
| `note_deleted_notice` | Nota eliminada. En SSD/NVMe solo el cifrado de disco (BitLocker) garantiza el borrado. | Nota eliminada. En SSD/NVMe solo el cifrado del disco entero (BitLocker) garantiza el borrado. | Dropped 'full-'; the English says full-disk encryption. |
| `shortcut_backup` | Copia de seguridad de toda la bóveda | Copia de seguridad de toda la bóveda en un archivo | Dropped 'to a file'. |
| `recovery_code_copied` | Código copiado. El portapapeles se vacía en 30 s. | Código de recuperación copiado. El portapapeles se vacía en 30 s. | Dropped 'recovery'. |
| `search_content` | Texto | Contenido | 'Texto' (text) for 'Content'; the mode searches note content, as content_search_notice says. |
| `wiki_1_6_text` | «Texto» lee cada nota a cada pulsación. | «Contenido» lee cada nota a cada pulsación. | Follows search_content. |
| `wiki_2_5_text` | Al salir de una nota editada: guardar o descartar. | Se pregunta al salir de una nota editada: guardar o descartar. | Dropped 'Asked'. |
| `filter_all_label` | Todas | Todas las etiquetas | 'Todas' alone dropped 'tags'. |
| `wiki_4_8_label` | Información | Información de la bóveda | Dropped 'Vault'; the wiki label should match the heading (vault_info_heading). |
| `wiki_6_title` | Barra de estado y siempre activo | Barra de estado y funciones siempre activas | 'siempre activo' had no noun to agree with. |
| `wiki_6_2_label` | cuenta del bloqueo | cuenta atrás del bloqueo | 'cuenta' alone is 'count', not 'countdown'; matches wiki_6_6_label. |
| `wiki_6_3_label` | El portapapeles se vacía | El portapapeles se vacía solo | Dropped 'itself'. |
| `wiki_6_3_text` | 30 segundos tras copiar, o al bloquear. | 30 segundos tras copiar, o de inmediato al bloquear. | Dropped 'at once'. |
| `wiki_6_5_label` | Espera por fallo | Espera por contraseña errónea | 'Espera por fallo' did not say what fails. |
| `capture_limits` | No impide fotografiar la pantalla con una cámara o un teléfono. Algunos sistemas lo rechazan (escritorio remoto, algunas máquinas virtuales y controladores); entonces lo indica la barra de estado. | No sirve contra una cámara o un teléfono que apunten a la pantalla. Algunos sistemas lo rechazan (escritorio remoto, algunas máquinas virtuales y controladores); entonces lo indica la barra de estado. | 'fotografiar' narrowed a camera pointed at the screen to taking photos. |
| `capture_enter_enable` | Escribe la contraseña maestra para bloquearlas: | Escribe la contraseña maestra para bloquear las capturas: | 'bloquearlas' depended on the title for its object. |
| `capture_enter_disable` | Escribe la contraseña maestra para permitirlas: | Escribe la contraseña maestra para permitir las capturas: | 'permitirlas' depended on the title for its object. |
| `core_exchange_replay_window` | marca de tiempo fuera de la ventana de repetición de ±7 días | marca de tiempo del mensaje fuera de la ventana antirrepetición de ±7 días | Dropped 'message'; 'ventana de repetición' read as a window for repeating. |

### Changed in the Store listing (2026-12-06)

| Field | Before | After | Why |
|---|---|---|---|
| Description | El texto copiado queda fuera del historial del portapapeles y se borra a los 30 segundos o al bloquearse la bóveda. | AgamemLock pide a Windows que deje el texto copiado fuera del historial del portapapeles, y lo borra a los 30 segundos o al bloquearse la bóveda. | Same correction as English. |
| Description | No puede evitar que una cámara fotografíe la pantalla, | No sirve contra una cámara que apunte a la pantalla, | «fotografíe» narrowed 'a camera pointed at the screen' to still photos; a camera can also film. |

### Changed in the catalogue (2026-12-07, owner's decisions)

Roman's decisions of 2026-12-07 (`WARN-01` (б), `WARN-02` (б), `CLM-01` (б), `I18N-04` (в) for the status line, disclaimers 1, 3 and 5). Every new or changed string was translated from the new English, checked for the same meaning and measured by the fit tests named above, and fits in full; nothing was shortened away.

| Key | Before | After | Why |
|---|---|---|---|
| `create_warning` | ⚠ Tu contraseña NO se puede recuperar. Anótala en un lugar seguro. | ⚠ Tu contraseña NO se puede recuperar. Anótala en un lugar seguro. Sin ella nadie, ni siquiera el autor, puede abrir la bóveda. | `WARN-02` (б): the English adds «Nobody, not even the author, can open the vault without it.» |
| `create_understand` | Entendido. He guardado mi contraseña. | Entiendo que nadie, ni siquiera el autor, puede recuperar esta bóveda sin la contraseña maestra. | Disclaimer 1: the existing acknowledgement box now says «I understand that nobody, not even the author, can recover this vault without the master password.» (owner's choice of 2026-12-07: reword the box rather than add a second one, which the create screen has no room for). |
| `status_outdated_contacts` | ⚠ Hay contactos con clave en formato antiguo. Vuelve a añadirlos en Identidad → Contactos. | ⚠ Algunos contactos tienen claves obsoletas. Vuelve a añadirlos en Identidad → Contactos. | `I18N-04` (в): the English was shortened so the full translation fits the status line, then re-translated. |
| `change_pw_warning` | ⚠ La contraseña nueva no se puede recuperar. Anótala en un lugar seguro. | ⚠ La contraseña nueva no se puede recuperar. Anótala en un lugar seguro. Sin ella nadie, ni siquiera el autor, puede abrir la bóveda. | `WARN-02` (б): the English adds «Nobody, not even the author, can open the vault without it.» |
| `recovery_code_intro` | La copia solo se abre con su contraseña y este código. Si pierdes cualquiera de los dos, nadie podrá abrirla, ni siquiera nosotros. | La copia solo se abre con su contraseña y este código. Si pierdes cualquiera de los dos, nadie podrá abrirla, ni siquiera el autor. | `WARN-02` (б): «us» → «the author»; the terms name one individual author. |
| `backup_uninstall_warning` | — | Al desinstalar AgamemLock se elimina la bóveda, así que no debe ser la única copia de datos que no puedas reemplazar: guarda una copia en otro lugar. | New key. `WARN-01` (б) and disclaimer 3, on the recovery-code step of *Back up vault* (owner's choice of 2026-12-07: `backup_intro` could not take it without moving its window). |
| `backup_created_notice` | Copia creada. Esta y las anteriores se abren con su propia contraseña y código. | Copia creada. Esta y las anteriores se abren cada una con su propia contraseña y código. | `I18N-04` (в): the English was shortened so the full translation fits the status line, then re-translated. |
| `note_deleted_notice` | Nota eliminada. En SSD/NVMe solo el cifrado del disco entero (BitLocker) garantiza el borrado. | Nota eliminada. En SSD/NVMe, solo el cifrado total del disco deja ilegibles las copias viejas. | `CLM-01` (б): no «guaranteed»; full-disk encryption keeps old copies unreadable rather than erasing them. «(BitLocker)» dropped by the owner's choice of 2026-12-07, so every language fits in full. |
| `tpm_state_unreadable` | Bóveda ilegible, estado del TPM desconocido y no supuesto: {error}. Bloquea y desbloquea. | Bóveda ilegible; estado del TPM desconocido, no supuesto: {error}. Bloquea y desbloquea. | `I18N-04` (в): the English was shortened so the full translation fits the status line, then re-translated. |
| `send_outdated_key` | No se puede enviar: formato de clave antiguo. Vuelve a añadirlo en Identidad → Contactos. | No enviado: la clave del contacto es obsoleta. Vuelve a añadirlo en Identidad → Contactos. | `I18N-04` (в): the English was shortened so the full translation fits the status line, then re-translated. «Vuelve a añadirlo» now has «el contacto» as its antecedent: the former slot conflict is closed. |
| `wiki_3_note` | — | AgamemLock nunca envía archivos; tú los entregas y verificas cada contacto. | New key. Disclaimer 5, in the Wiki's Exchange section as an unlabelled row (owner's choice of 2026-12-07; the section gap went from 3 to 2 px so the page keeps its sections). |
| `err_backup_job_out_status` | Aún hay otra operación en curso. Espera a que termine y haz la copia. | Hay otra operación en curso. Cuando termine, haz la copia de seguridad. | `I18N-04` (в): the English «Another operation is still running. Wait for it to finish, then …» became «Another operation is running. When it finishes, …», so every language fits in full; re-translated. |
| `err_change_password_job_out_status` | Aún hay otra operación en curso. Espera a que termine y cambia la contraseña maestra. | Hay otra operación en curso. Cuando termine, cambia la contraseña maestra. | As above. |
| `err_enable_tpm_job_out_status` | Aún hay otra operación en curso. Espera a que termine y activa la protección TPM. | Hay otra operación en curso. Cuando termine, activa la protección TPM. | As above. |
| `err_disable_tpm_job_out_status` | Aún hay otra operación en curso. Espera a que termine y desactiva la protección TPM. | Hay otra operación en curso. Cuando termine, desactiva la protección TPM. | As above. |
| `err_enable_capture_job_out_status` | Aún hay otra operación en curso. Espera a que termine y bloquea las capturas de pantalla. | Hay otra operación en curso. Cuando termine, bloquea las capturas de pantalla. | As above. |
| `err_disable_capture_job_out_status` | Aún hay otra operación en curso. Espera a que termine y permite las capturas de pantalla. | Hay otra operación en curso. Cuando termine, permite las capturas de pantalla. | As above. |

### Changed in the Store listing (2026-12-07)

| Field | Before | After | Why |
|---|---|---|---|
| Description | — | AgamemLock no ha pasado ninguna auditoría de seguridad independiente, y no hay software del que pueda garantizarse que esté libre de vulnerabilidades. | Disclaimer 2: new paragraph after «What it is not», the English «AgamemLock has not undergone an independent security audit, and no software can be guaranteed free of vulnerabilities.» The same sentence is in the warranty section of the terms. |

### Slot conflicts (reported, not shortened)

- `note_save, wiki_1_4_label`: «Guard.» stays clipped. Decided on 2026-12-07 as `I18N-04` (а): the abbreviation with a full stop is the usual form for a header button, and a wider button would move the header in every language.
- `create_name_hint`: «Nombre (…)» drops «de la bóveda». «Nombre de la bóveda (a–z, A–Z, 0–9, guion)» is ended with … in the create screen. The heading «Bóveda nueva» gives the context. Not covered by the decision of 2026-12-07, which ruled on the status line and the header buttons only; left for the native-speaker review (`I18N-02`).
- `recovery_code_ack`: «He guardado el código…» drops «de recuperación». The full sentence takes two lines where the English takes one. The dialog title names the recovery code. Not covered by the decision of 2026-12-07; left for `I18N-02`.
- `wiki_4_9_label`: «Sin capturas» does not name the feature. With «Bloqueo de capturas» the row took two lines and the Features page overflowed by 1 px. Since 2026-12-07 the Wiki's section gap is 2 px rather than 3, which leaves that page more room; the label was not changed, because the decision of 2026-12-07 does not cover it. Left for `I18N-02`.

### Checked and kept

- `status_malformed_file`, `core_err_malformed`, `core_not_a_container*`: «legible» / «ilegible» is the normal Spanish word, unlike the Ukrainian calque, and is kept.
- `autolock_countdown_*` «bloqueo:» drops «auto» in the status-bar countdown; the wiki names it in full.
- `about_footer` «x86-64/ARM64» for «x86-64 and ARM64» (all five languages): the meaning is the same.

### Still for a native speaker (`I18N-02`, after the first submission)

- The conflicts above. Which shortening a native speaker prefers is the owner's call; the layout is not changed (STOP-AND-ASK).
- `core_exchange_replay_window` «ventana antirrepetición»: is this the established term?
- `symbol_*` articles («un asterisco», «el signo de dólar») read inside «El último carácter es {name}».

**2026-12-06, independent review.** A reviewer with no part in the
translation (a fresh agent) read every key and the listing against the
register and glossary in `src/i18n/es.rs`, for correctness, natural
phrasing, glossary consistency, plural forms and placeholders, and for every
security or honest-claims sentence keeping the English meaning exactly. The
fixes were applied and the fit, completeness, placeholder and glyph tests run
again (`window::tests::every_shipped_language_fits_every_slot`,
`main_window::tests::every_status_message_fits_one_line`,
`note_list::tests::header_labels_paint_inside_their_buttons_in_every_state`,
`i18n::tests`): all pass.

Verdict: High quality: accurate, idiomatic tú-register Spanish (Spain), consistent Windows vocabulary, placeholders and plurals correct; a few meaning slips in short wiki and status strings and one in the listing, all fixed below.

### Changed in the catalogue

Every string of this language changed in this review pass (against commit
`82529f91`, Part 2 of the release work), with the reason. Strings that grew
were measured by the fit tests.

| Key | Before | After | Why |
|---|---|---|---|
| `create_back_to_sign_in` | ← Volver a iniciar sesión | ← Volver al inicio de sesión | "Volver a iniciar sesión" read as "sign in again" |
| `wipe_not_copies` | ⚠  Las copias guardadas en otro sitio (otra carpeta, una memoria USB, la nube) NO se alcanzan. | ⚠  Las copias guardadas en otro sitio (otra carpeta, una memoria USB, la nube) NO se tocan. | "no se alcanzan" was a calque; "no se tocan" matches wipe_what |
| `safety_complete` | ⚠  Es una bóveda cifrada completa que se abre con la contraseña anterior, incluso una que acabas de cambiar. | ⚠  Es una bóveda cifrada completa que se abre con la contraseña anterior, aunque acabes de cambiarla. | more natural, shorter |
| `password_hint` | O {short} caracteres con una mayúscula, una minúscula, una cifra y un carácter especial, o {long} caracteres sin ninguno de ellos. Solo ASCII. | O {short} caracteres con una mayúscula, una minúscula, una cifra y un carácter especial, o {long} caracteres sin esos requisitos. Solo ASCII. | "sin ninguno de ellos" could read as a prohibition |
| `note_deleted_notice` | Nota eliminada. En SSD/NVMe el borrado solo es seguro con cifrado completo (BitLocker). | Nota eliminada. En SSD/NVMe solo el cifrado de disco (BitLocker) garantiza el borrado. | English says "guaranteed" and full-disk; reworded to fit the 470 px status line |
| `status_unchargeable` | No se puede escribir en la bóveda, así que este intento no se registra. Corrige el acceso. | No se puede escribir en la bóveda: este intento no se registra. Corrige el acceso y reintenta. | "retry" was dropped |
| `id_contact_name_hint` | Nombre del contacto… | Nombre del contacto (a–z, A–Z, 0–9) | `I18N-03`: the hint names the characters the field accepts |
| `send_outdated_key` | No se envió: formato de clave antiguo. Añade otra vez el contacto en Identidad → Contactos. | No se puede enviar: formato de clave antiguo. Vuelve a añadirlo en Identidad → Contactos. | English is "Cannot send", not "was not sent"; shortened to fit the status line |
| `wiki_1_4_label` | [Editar] / [Guardar] | [Editar] / [Guard.] | shows the header buttons as they are painted (`help_names_the_header_buttons_as_they_are_painted`) |
| `wiki_1_6_text` | Contenido lee cada nota en cada tecla. | «Texto» lee cada nota a cada pulsación. | the toggle is labelled «Texto»; "en cada tecla" unidiomatic |
| `wiki_3_1_text` | Guarda la nota en un archivo que solo un contacto abre. | Guarda la nota en un archivo que solo un contacto puede abrir. | "can open" is a capability claim |
| `wiki_4_6_text` | Abajo a la derecha; destruye la bóveda tras dos avisos. | Abajo a la derecha; destruye la bóveda tras dos confirmaciones. | "avisos" are warnings; the English is confirmations |
| `wiki_4_9_text` | Desactivado por defecto; activo, saca la ventana de las capturas. | Desactivado por defecto; si se activa, oculta la ventana en las capturas. | bare "activo," was awkward |
| `wiki_5_2_text` | Un carácter 3 veces seguidas, ni caracteres no ASCII. | Un carácter 3 veces seguidas o uno no ASCII. | "ni" had no negation to attach to |
| `about_3_text` | Argon2id (256 MiB por intento) y XChaCha20-Poly1305. Una copia pide contraseña propia y código de recuperación; ninguno la abre solo. | Argon2id (256 MiB por intento) y XChaCha20-Poly1305. Una copia pide contraseña propia y código de recuperación; ninguno la abre por sí solo. | "solo" could read as "only" |
| `note_save` | — | Guard. | 3.5: new key for the header `[Save]`; short form where the full word overflows |
| `capture_enter_enable` | Escribe la contraseña maestra para bloquear: | Escribe la contraseña maestra para bloquearlas: | the verb had no object |
| `capture_enter_disable` | Escribe la contraseña maestra para permitir: | Escribe la contraseña maestra para permitirlas: | the verb had no object |
| `core_wipe_rewind` | borrado: no se puede rebobinar: {error} | borrado: no se puede volver al inicio: {error} | "rebobinar" is a tape metaphor |

### Changed in the Store listing

- Description, screen-capture bullet: "No puede impedir que una cámara apunte a la pantalla" said the app cannot stop a camera from *pointing* → "No puede evitar que una cámara fotografíe la pantalla".
- "códigos de doble factor" → "códigos de verificación en dos pasos" (Microsoft's term).
- "la Protección TPM" → lower case, as in the interface prose.
- Keywords: "bloc de notas" alone is Windows Notepad's name → "bloc de notas sin conexión"; "intercambio seguro" added (the English has "secure exchange").
- Short description shortened to fit 270 characters (the test caught 271).

### Suggested and not applied

- wipe_name "Borrar" → "Borrado de pánico" — see native-speaker items.
- safety_to_open, tpm_not_second_factor, status_unsaved_quit, backup_created_notice, tpm_state_unreadable and the listing's auto-lock wording: phrasing only, left for the native reviewer (several are longer than their slot allows).

### For a native speaker

- `note_save` "Guard.": a valid truncation under RAE rules (cut after a consonant, ends with a period), not a standard abbreviation; "Guardar" measures 41 px hovered against 38 px of room. "Grabar" fits but breaks Windows vocabulary.
- "copia" alone for backup in tight slots — can it be confused with "copia de resguardo" (safety copy)?
- `wipe_name` "Borrar" (the flame's screen-reader name) is the same word as `id_clear`; "Borrado de pánico"?
- `core_pw_not_ascii` "letras inglesas" vs "letras sin tildes ni ñ".
- `wipe_sure` "¿Estás completamente seguro?" is masculine; a neutral form?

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

From `src/i18n/en.rs` and `src/i18n/es.rs`, in catalogue order. A plural lists each form the language uses (one, few, many, other) on a line of its own.

| Key | English | Español |
|---|---|---|
| `lock_password_hint` | Password | Contraseña |
| `lock_open_vault` | Open vault | Abrir bóveda |
| `lock_verifying_notice` | Verifying this build's cryptography before anything is opened. | Verificando la criptografía de esta versión antes de abrir nada. |
| `lock_verifying_button` | Verifying cryptography… | Verificando criptografía… |
| `lock_restore_from_backup` | Restore from Backup | Restaurar copia |
| `lock_create_new_vault` | Create New Vault | Crear bóveda nueva |
| `lock_enter_password` | Enter password | Escribe la contraseña |
| `lock_vault_not_found` | Vault not found: {error} | Bóveda no encontrada: {error} |
| `lock_quit` | Quit | Salir |
| `locking_title` | Locking… | Bloqueando… |
| `locking_detail` | Waiting for an operation on the vault to finish. The vault locks as soon as it has. | Esperando a que termine una operación con la bóveda. Se bloqueará en cuanto termine. |
| `replace_title` | Replace existing vault | Reemplazar la bóveda existente |
| `replace_exists` | ⚠ A vault already exists. | ⚠ Ya existe una bóveda. |
| `replace_body` | Creating a new vault will REPLACE the current vault. The old vault will be overwritten with zeros and deleted. | Crear una bóveda nueva REEMPLAZARÁ la actual. La bóveda anterior se sobrescribirá con ceros y se eliminará. |
| `replace_back_up_first` | Back it up first if you still need its contents. | Haz antes una copia de seguridad si aún necesitas su contenido. |
| `replace_type_word` | Type {word} to proceed: | Escribe {word} para continuar: |
| `replace_delete_and_create` | Delete and Create New | Eliminar y crear nueva |
| `replace_could_not_remove` | Could not remove vault: {error} | No se pudo eliminar la bóveda: {error} |
| `replace_no_vault_folder` | vault directory not found | no se encontró la carpeta de la bóveda |
| `replace_overwrite_failed` | secure overwrite failed: {error} | falló la sobrescritura segura: {error} |
| `create_heading` | New vault | Bóveda nueva |
| `create_name_hint` | Vault name (a–z, A–Z, 0–9, hyphen) | Nombre (a–z, A–Z, 0–9, guion) |
| `create_password_hint` | New password | Contraseña nueva |
| `create_confirm_hint` | Confirm password | Confirmar contraseña |
| `create_warning` | ⚠ Your password CANNOT be recovered. Write it down in a safe place. Nobody can open the vault without it. | ⚠ Tu contraseña NO se puede recuperar. Anótala en un lugar seguro. Sin ella nadie puede abrir la bóveda. |
| `create_understand` | I understand that nobody can recover this vault without the master password. | Entiendo que nadie puede recuperar esta bóveda sin la contraseña maestra. |
| `create_vault_button` | Create vault | Crear bóveda |
| `create_back_to_sign_in` | ← Back to sign in | ← Volver al inicio de sesión |
| `create_name_required` | Vault name is required | El nombre de la bóveda es obligatorio |
| `create_name_invalid` | Vault name: a–z, A–Z, 0–9, hyphen only (max 20 chars) | Nombre de la bóveda: solo a–z, A–Z, 0–9 y guion (máx. 20 caracteres) |
| `create_mismatch` | Passwords do not match | Las contraseñas no coinciden |
| `create_exists` | Vault already exists. Unlock it with your password. | La bóveda ya existe. Desbloquéala con tu contraseña. |
| `create_failed` | Failed to create vault: {error} | No se pudo crear la bóveda: {error} |
| `status_vault_created` | Vault created | Bóveda creada |
| `status_outdated_contacts` | ⚠ Some contacts have outdated keys. Re-add them in Identity → Contacts. | ⚠ Algunos contactos tienen claves obsoletas. Vuelve a añadirlos en Identidad → Contactos. |
| `status_cannot_open_file` | Cannot open file: {error} | No se puede abrir el archivo: {error} |
| `status_identity_first` | Set up an identity first to open .agasec files. | Configura primero una identidad para abrir archivos .agasec. |
| `busy_opening` | Opening… | Abriendo… |
| `busy_creating` | Creating… | Creando… |
| `busy_restoring` | Restoring… | Restaurando… |
| `busy_encrypting` | Encrypting… | Cifrando… |
| `busy_changing` | Changing… | Cambiando… |
| `busy_enabling` | Enabling… | Activando… |
| `busy_disabling` | Disabling… | Desactivando… |
| `password_recommendation` | Recommended: a passphrase of 16+ characters you can remember. | Recomendado: una frase de 16+ caracteres que puedas recordar. |
| `settings_title` | Settings | Configuración |
| `delete_leftovers_label` | Delete leftover files | Eliminar archivos sobrantes |
| `wipe_name` | Wipe | Borrar |
| `delete_confirm_label` | Yes, I understand — this vault will be permanently deleted and cannot be recovered. | Sí, entiendo que esta bóveda se eliminará para siempre y no se podrá recuperar. |
| `change_password_title` | Change Master Password | Cambiar contraseña maestra |
| `change_pw_warning` | ⚠ The new password cannot be recovered. Write it down somewhere safe. Nobody can open the vault without it. | ⚠ La contraseña nueva no se puede recuperar. Anótala en un lugar seguro. Sin ella nadie puede abrir la bóveda. |
| `new_note_empty_title` | Enter a title first. | Escribe primero un título. |
| `wipe_title` | ⚠ Panic Wipe | ⚠ Borrado de pánico |
| `wipe_final_title` | ⚠ Final Confirmation | ⚠ Confirmación final |
| `tag_names_title` | Tag Names | Nombres de etiquetas |
| `restore_password_title` | Restoring vault | Restaurando la bóveda |
| `restore_empty_password` | Enter the backup's password first. | Escribe primero la contraseña de la copia. |
| `restore_safety_note` |    A safety backup will be created automatically. |    Se creará automáticamente una copia de resguardo. |
| `restore_new_password_title` | Set new vault password | Nueva contraseña de la bóveda |
| `restore_new_pw_intro` | Set the password this device opens the vault with. Reusing the old one is fine. | Elige la contraseña de la bóveda en este equipo. Puedes reutilizar la anterior. |
| `restore_new_pw_warning` | ⚠  This password cannot be recovered. Write it down. | ⚠  Esta contraseña no se puede recuperar. Anótala. |
| `restore_understand` | I understand that nobody can recover this password. | Entiendo que nadie puede recuperar esta contraseña. |
| `backup_password_title` | Back up vault | Copia de seguridad |
| `backup_intro` | A backup opens on any computer, so it has no hardware protection: someone with a copy still needs its own password and the recovery code shown next. Reusing your master password is allowed, but anyone who learns it could open your vault as well. | Una copia se abre en cualquier equipo, así que no tiene protección por hardware: quien tenga una copia necesita su propia contraseña y el código de recuperación que verás a continuación. Puedes reutilizar tu contraseña maestra, pero quien la conozca también podría abrir tu bóveda. |
| `backup_warning` | ⚠  This password cannot be recovered. Write it down. | ⚠  Esta contraseña no se puede recuperar. Anótala. |
| `backup_continue_label` | Choose location… | Elegir ubicación… |
| `recovery_code_title` | Backup recovery code | Código de recuperación de la copia |
| `recovery_code_intro` | The backup is encrypted with its password and this code. Lose either and nobody can open it. | La copia se cifra con su contraseña y este código. Si pierdes cualquiera de los dos, nadie podrá abrirla. |
| `backup_uninstall_warning` | Uninstalling AgamemLock deletes the vault, so the vault should not be the only copy of data you cannot replace: keep a backup somewhere else. | Al desinstalar AgamemLock se elimina la bóveda, así que no debe ser la única copia de datos que no puedas reemplazar: guarda una copia en otro lugar. |
| `recovery_code_keep_apart` | Keep the code away from the backup file: stored together, the code protects nothing. | Guarda el código lejos del archivo de copia: si están juntos, el código no protege nada. |
| `recovery_code_ack` | I have saved this recovery code somewhere safe, away from the backup file. | He guardado el código en un lugar seguro, lejos del archivo de copia. |
| `recovery_code_copy_label` | Copy | Copiar |
| `create_backup_label` | Create backup | Crear copia |
| `safety_copy_title` | Safety copy | Copia de resguardo |
| `copy_path_label` | Copy path | Copiar ruta |
| `enable_tpm_title` | Enable TPM Protection | Activar la protección TPM |
| `disable_tpm_title` | Disable TPM Protection | Desactivar la protección TPM |
| `tpm_unrecoverable_warning` | ⚠  Disable TPM before moving this vault to a different machine, reinstalling Windows or uninstalling. If the TPM key is lost, the vault cannot be recovered. | ⚠  Desactiva el TPM antes de mover esta bóveda a otro equipo, reinstalar Windows o desinstalar. Si se pierde la clave del TPM, la bóveda no se podrá recuperar. |
| `promote_save_title` | Replace the vault? | ¿Reemplazar la bóveda? |
| `promote_save_live_shut` | The vault file now in place does not open with the password you typed. | El archivo de bóveda actual no se abre con la contraseña que escribiste. |
| `promote_save_other_opens` | A file left beside it by a save that was interrupted does open with it. | Un archivo que dejó a su lado un guardado interrumpido sí se abre con ella. |
| `promote_save_what_happens` | Continuing puts that file in place as your vault. | Al continuar, ese archivo pasa a ser tu bóveda. |
| `promote_save_kept` | The vault now in place is not deleted. It is kept in the same folder as vault-safety-<date-time>.agamemlock, and Restore from Backup (Ctrl+Shift+R) opens it with the password it already had. | La bóveda actual no se elimina. Se conserva en la misma carpeta como vault-safety-<fecha-hora>.agamemlock, y Restaurar copia (Ctrl+Shift+R) la abre con la contraseña que ya tenía. |
| `promote_save_way_out` | If you did not expect this, choose Cancel. Nothing is changed and you can try another password. | Si no esperabas esto, elige Cancelar. No se cambia nada y puedes probar otra contraseña. |
| `promote_save_confirm` | Replace the vault | Reemplazar la bóveda |
| `promote_save_cancel` | Cancel | Cancelar |
| `strength_very_weak` | Very weak | Muy débil |
| `strength_weak` | Weak | Débil |
| `strength_fair` | Fair | Aceptable |
| `strength_good` | Good | Buena |
| `strength_strong` | Strong | Fuerte |
| `strength_too_short` | Too short | Demasiado corta |
| `strength_medium` | Medium | Media |
| `settings_autolock` | Auto-lock timeout: | Bloqueo automático: |
| `common_save` | Save | Guardar |
| `settings_master_password` | Master Password | Contraseña maestra |
| `settings_tpm` | TPM Protection | Protección TPM |
| `settings_disable_tpm` | Disable TPM | Desactivar TPM |
| `settings_enable_tpm` | Enable TPM | Activar TPM |
| `settings_no_tpm` | TPM 2.0 not detected on this machine. | No se detectó TPM 2.0 en este equipo. |
| `settings_tag_names` | Tag Names | Nombres de etiquetas |
| `settings_language` | Language: | Idioma: |
| `language_hover` | Interface language | Idioma de la interfaz |
| `settings_backup` | Backup vault | Copia de seguridad |
| `settings_restore` | Restore vault | Restaurar bóveda |
| `leftovers_none` | Leftover vault files: none beside your vault. | Archivos sobrantes: ninguno junto a tu bóveda. |
| `leftovers_restore` | Complete copies open with Restore. | Las copias completas se abren con Restaurar. |
| `leftovers_delete_all` | Delete All | Eliminar todo |
| `chpw_current` | Current password: | Contraseña actual: |
| `chpw_current_hint` | Current password… | Contraseña actual… |
| `common_new_password` | New password: | Contraseña nueva: |
| `common_new_password_hint` | New password… | Contraseña nueva… |
| `chpw_confirm` | Confirm new password: | Confirmar contraseña nueva: |
| `chpw_confirm_hint` | Confirm new password… | Confirmar contraseña nueva… |
| `chpw_button` | Change Password | Cambiar contraseña |
| `delete_title` | Confirmation | Confirmación |
| `delete_question` | Delete permanently? | ¿Eliminar para siempre? |
| `delete_cannot_undo` | This action cannot be undone. | Esta acción no se puede deshacer. |
| `delete_button` | Delete | Eliminar |
| `unsaved_title` | Unsaved Changes | Cambios sin guardar |
| `unsaved_question` | Save this note before switching? | ¿Guardar esta nota antes de cambiar? |
| `unsaved_detail` | This note has changes that are not in the vault yet. | Esta nota tiene cambios que aún no están en la bóveda. |
| `unsaved_discard` | Discard | Descartar |
| `new_note_title` | New note | Nota nueva |
| `new_note_hint` | Title… | Título… |
| `new_note_create` | Create | Crear |
| `wipe_destroys` | This will permanently destroy the vault. | Esto destruirá la bóveda para siempre. |
| `wipe_what` | Every vault file in the vault folder is destroyed and deleted, whatever its name: the vault, its safety copies, partly written files, and backups saved there. Each is overwritten three times — a very large file, in the part that unlocks it. Other files in the folder are left alone. This cannot be undone: your notes will be gone forever. | Se destruye y elimina cada archivo de bóveda de la carpeta de la bóveda, se llame como se llame: la bóveda, sus copias de resguardo, archivos a medio escribir y copias de seguridad guardadas allí. Cada uno se sobrescribe tres veces (si es muy grande, la parte que lo desbloquea). Los demás archivos de la carpeta no se tocan. Esto no se puede deshacer: tus notas desaparecerán para siempre. |
| `wipe_not_copies` | ⚠  Copies you saved elsewhere — another folder, a USB stick, cloud storage — are NOT reached. | ⚠  Las copias guardadas en otro sitio (otra carpeta, una memoria USB, la nube) NO se tocan. |
| `wipe_forever` | Wipe Forever | Borrar para siempre |
| `wipe_sure` | Are you absolutely sure? | ¿Estás completamente seguro? |
| `wipe_all_notes` | This will permanently destroy ALL notes in this vault. | Esto destruirá para siempre TODAS las notas de esta bóveda. |
| `wipe_cannot_undo` | This action CANNOT be undone. | Esta acción NO se puede deshacer. |
| `wipe_permanently` | ⚠ Permanently Wipe | ⚠ Borrar para siempre |
| `name_title` | Name your vault | Pon nombre a tu bóveda |
| `name_without` | Your vault was created without a name. | Tu bóveda se creó sin nombre. |
| `name_give` | Give it a name (a–z, A–Z, 0–9, hyphen, max 20 chars): | Dale un nombre (a–z, A–Z, 0–9, guion, máx. 20): |
| `name_hint` | Vault name… | Nombre de la bóveda… |
| `name_save` | Save name | Guardar nombre |
| `name_skip` | Skip | Omitir |
| `restore_replaces` | ⚠  This will REPLACE your current vault. | ⚠  Esto REEMPLAZARÁ tu bóveda actual. |
| `common_backup_password` | Backup password: | Contraseña de la copia: |
| `common_backup_password_hint` | Backup password… | Contraseña de la copia… |
| `restore_code` | Recovery code: | Código de recuperación: |
| `restore_code_hint` | Recovery code… | Código de recuperación… |
| `restore_button` | Restore | Restaurar |
| `common_confirm_password` | Confirm password: | Confirmar contraseña: |
| `common_confirm_password_hint` | Confirm password… | Confirmar contraseña… |
| `safety_kept_here` | The vault you replaced was kept here: | La bóveda que reemplazaste se guardó aquí: |
| `safety_complete` | ⚠  It is a complete encrypted vault, openable with the old password — including one you have just changed away from. | ⚠  Es una bóveda cifrada completa que se abre con la contraseña anterior, aunque acabes de cambiarla. |
| `safety_keep_until` | Keep it until you have confirmed the restored vault opens and holds what you expect, then delete it. | Consérvala hasta comprobar que la bóveda restaurada se abre y contiene lo esperado; después elimínala. |
| `safety_to_open` | To open one: Restore from Backup and pick this file. | Para abrir una: usa Restaurar copia y elige este archivo. |
| `safety_secure_delete` | Delete | Eliminar |
| `safety_keep` | Keep | Conservar |
| `tpm_binds` | TPM Protection binds this vault to this computer's TPM security chip. | La protección TPM vincula esta bóveda al chip de seguridad TPM de este equipo. |
| `tpm_must_disable` | ⚠  You MUST disable TPM Protection before moving this vault to another computer. If you do not, you will be locked out permanently. | ⚠  DEBES desactivar la protección TPM antes de mover esta bóveda a otro equipo. Si no, perderás el acceso para siempre. |
| `tpm_cleared` | ⚠  If the TPM chip is cleared or replaced, the vault cannot be recovered by any means. | ⚠  Si el chip TPM se borra o se sustituye, la bóveda no podrá recuperarse de ninguna forma. |
| `tpm_backup_first` | ⚠  Make a backup BEFORE you enable this. It is the only way back if the chip is lost or enabling is interrupted. | ⚠  Haz una copia de seguridad ANTES de activarla. Es la única salida si se pierde el chip o se interrumpe la activación. |
| `tpm_account` | The TPM key is tied to your Windows account and to this chip. It does NOT survive reinstalling Windows or moving to a new Windows account. Disable TPM Protection before either. | La clave del TPM está ligada a tu cuenta de Windows y a este chip. NO sobrevive a reinstalar Windows ni a cambiar de cuenta de Windows. Desactiva antes la protección TPM. |
| `tpm_not_second_factor` | Unlocking asks for nothing extra: the binding limits where the vault opens, it is not a second factor, and any program running under this Windows account can use it. | El desbloqueo no pide nada más: el vínculo limita dónde se abre la bóveda, no es un segundo factor, y cualquier programa de esta cuenta de Windows puede usarlo. |
| `tpm_backups_unaffected` | Backups are not affected: every backup is re-encrypted under its own password and its own recovery code, and opens on any computer. | Las copias no se ven afectadas: cada una se vuelve a cifrar con su propia contraseña y su propio código de recuperación, y se abre en cualquier equipo. |
| `tpm_enter_enable` | Enter master password to enable: | Escribe la contraseña maestra para activar: |
| `common_master_password_hint` | Master password… | Contraseña maestra… |
| `tpm_enabled_state` | Enabled — hardware-bound to this device | Activada: vinculada al hardware de este equipo |
| `tpm_disabling_allows` | Disabling TPM Protection allows this vault to be opened on any machine with the correct master password. | Al desactivar la protección TPM, esta bóveda podrá abrirse en cualquier equipo con la contraseña maestra correcta. |
| `tpm_always` | Always do this before transferring the vault to a new laptop. | Hazlo siempre antes de pasar la bóveda a un portátil nuevo. |
| `tpm_enter_disable` | Enter master password to disable: | Escribe la contraseña maestra para desactivar: |
| `save_failed_title` | Save Failed | Error al guardar |
| `save_failed_could_not` | Could not save unsaved changes. | No se pudieron guardar los cambios. |
| `save_failed_lock_anyway` | Lock anyway? Unsaved changes will be lost. | ¿Bloquear igualmente? Se perderán los cambios sin guardar. |
| `save_failed_lock_button` | Lock Anyway | Bloquear igualmente |
| `common_cancel` | Cancel | Cancelar |
| `wait_seconds` | Wait {s} s… | Espera {s} s… |
| `wait_minutes` | Wait {m} min… | Espera {m} min… |
| `wait_hours` | Wait {h} h {m} min… | Espera {h} h {m} min… |
| `lockout_remaining` | *one:* {n} attempt remaining before 8-hour lockout.<br>*other:* {n} attempts remaining before 8-hour lockout. | *one:* Queda {n} intento antes del bloqueo de 8 horas.<br>*other:* Quedan {n} intentos antes del bloqueo de 8 horas. |
| `password_hint` | Either {short} characters with an uppercase letter, a lowercase letter, a digit and a special character, or {long} characters with none of those. ASCII only. | O {short} caracteres con una mayúscula, una minúscula, una cifra y un carácter especial, o {long} caracteres sin esos requisitos. Solo ASCII. |
| `autolock_off` | off | desactivado |
| `autolock_hours` | {h} h | {h} h |
| `autolock_minutes` | {m} min | {m} min |
| `leftovers_found` | *one:* Leftover vault files: {n} file found.<br>*other:* Leftover vault files: {n} files found. | *one:* Archivos sobrantes: se encontró {n} archivo.<br>*other:* Archivos sobrantes: se encontraron {n} archivos. |
| `status_leftovers_deleted` | *one:* {n} leftover file deleted.<br>*other:* {n} leftover files deleted. | *one:* Se eliminó {n} archivo sobrante.<br>*other:* Se eliminaron {n} archivos sobrantes. |
| `new_note_label` | Note title (max {max} characters): | Título de la nota (máx. {max} caracteres): |
| `wipe_type_word` | Type {word} to confirm: | Escribe {word} para confirmar: |
| `tag_names_instruction` | Up to {max} characters each, no two the same; an empty one uses its default. | Hasta {max} caracteres cada uno, sin repetir; uno vacío usa el predeterminado. |
| `restore_vault_in_file` | Vault in file: {name} | Bóveda del archivo: {name} |
| `restore_file_date` | File date: {date} | Fecha del archivo: {date} |
| `restore_backup_opened` | ✓ Backup opened. Vault: {name} | ✓ Copia abierta. Bóveda: {name} |
| `code_last_character` | The last character is {name}. It is part of the code. | El último carácter es {name}. Forma parte del código. |
| `symbol_asterisk` | asterisk | un asterisco |
| `symbol_tilde` | tilde | una virgulilla |
| `symbol_dollar` | dollar sign | el signo de dólar |
| `symbol_equals` | equals sign | el signo igual |
| `symbol_letter_u` | the letter U | la letra U |
| `section_add_label` | + Tag | + Etiqueta |
| `err_restore_from_live_vault` | That file is your current vault, not a backup. Choose a backup file to restore from. | Ese archivo es tu bóveda actual, no una copia. Elige un archivo de copia para restaurar. |
| `err_backup_job_out` | another operation is still running. Wait for it to finish, then start the backup again. | aún hay otra operación en curso. Espera a que termine y vuelve a iniciar la copia. |
| `backup_created_notice` | Backup created. It and older ones each open with their own password and code. | Copia creada. Esta y las anteriores se abren cada una con su propia contraseña y código. |
| `err_backup_job_out_status` | Another operation is running. When it finishes, back the vault up. | Hay otra operación en curso. Cuando termine, haz la copia de seguridad. |
| `err_change_password_job_out_status` | Another operation is running. When it finishes, change the master password. | Hay otra operación en curso. Cuando termine, cambia la contraseña maestra. |
| `err_enable_tpm_job_out_status` | Another operation is running. When it finishes, turn TPM protection on. | Hay otra operación en curso. Cuando termine, activa la protección TPM. |
| `err_disable_tpm_job_out_status` | Another operation is running. When it finishes, turn TPM protection off. | Hay otra operación en curso. Cuando termine, desactiva la protección TPM. |
| `err_enable_capture_job_out_status` | Another operation is running. When it finishes, block screen capture. | Hay otra operación en curso. Cuando termine, bloquea las capturas de pantalla. |
| `err_disable_capture_job_out_status` | Another operation is running. When it finishes, allow screen capture. | Hay otra operación en curso. Cuando termine, permite las capturas de pantalla. |
| `note_deleted_notice` | Note deleted. On SSD/NVMe, only full-disk encryption keeps old copies unreadable. | Nota eliminada. En SSD/NVMe, solo el cifrado total del disco deja ilegibles las copias viejas. |
| `status_legacy_file` | This file was made by an older AgamemLock version and cannot be opened. | Este archivo lo creó una versión antigua de AgamemLock y no se puede abrir. |
| `status_malformed_file` | Not a readable AgamemLock file: damaged, incomplete, or another kind of file. | No es un archivo legible de AgamemLock: dañado, incompleto o de otro tipo. |
| `status_get_vault_file` | This is a vault file, not an .agasec exchange file. To open a backup, use Restore vault. | Es un archivo de bóveda, no un archivo de intercambio .agasec. Para abrir una copia, usa Restaurar bóveda. |
| `vault_folder_copied` | Vault folder path copied. | Ruta de la carpeta copiada. |
| `tag_change_or_remove` | Change or remove the tag | Cambiar o quitar la etiqueta |
| `tag_add` | Add a tag | Añadir una etiqueta |
| `tag_none` | No tag | Sin etiqueta |
| `undo_tooltip` | Undo (Ctrl+Z) | Deshacer (Ctrl+Z) |
| `redo_tooltip` | Redo (Ctrl+Y) | Rehacer (Ctrl+Y) |
| `topbar_exchange` | Exchange | Intercambio |
| `exchange_send` | Send | Enviar |
| `exchange_get` | Get | Recibir |
| `exchange_my_identity` | My Identity | Mi identidad |
| `exchange_contacts` | Contacts | Contactos |
| `exchange_add_contact` | Add Contact | Añadir contacto |
| `save_session_incomplete` | Save failed: the vault session is incomplete. Lock, unlock and retry. | Error al guardar: la sesión de la bóveda está incompleta. Bloquea, desbloquea y reintenta. |
| `status_saved` | Saved | Guardado |
| `status_tag_names_saved` | Tag names saved. | Nombres de etiquetas guardados. |
| `status_unsaved_before_backup` | Unsaved changes: save with Ctrl+S first, or the backup will not include them. | Cambios sin guardar: guarda antes con Ctrl+S o la copia no los incluirá. |
| `status_unsaved_before_send` | Unsaved changes: save with Ctrl+S first, or the file will not include them. | Cambios sin guardar: guarda antes con Ctrl+S o el archivo no los incluirá. |
| `status_unsaved_before_restore` | Unsaved changes: save with Ctrl+S first, or the restore will discard them. | Cambios sin guardar: guarda antes con Ctrl+S o la restauración los descartará. |
| `common_passwords_mismatch` | Passwords do not match. | Las contraseñas no coinciden. |
| `restore_done_enter_new` | Vault restored. Enter your new password. | Bóveda restaurada. Escribe tu contraseña nueva. |
| `vault_file_filter` | AgamemLock vault | Bóveda de AgamemLock |
| `err_no_vault_open` | No vault is open. | No hay ninguna bóveda abierta. |
| `err_no_identity` | The open vault has no identity. | La bóveda abierta no tiene identidad. |
| `common_unknown` | Unknown | Desconocido |
| `chpw_must_differ` | New password must differ from the current password. | La contraseña nueva debe ser distinta de la actual. |
| `tpm_state_on` | TPM Protection is on: this vault is bound to this PC. | La protección TPM está activada: esta bóveda está vinculada a este PC. |
| `tpm_state_off` | TPM Protection is off: this vault is not bound to this PC. | La protección TPM está desactivada: esta bóveda no está vinculada a este PC. |
| `status_password_changed` | Password changed. | Contraseña cambiada. |
| `chpw_wrong_current` | Wrong current password. | Contraseña actual incorrecta. |
| `status_no_identity_found` | No identity found. Open the Identity dialog to generate one. | No hay identidad. Abre la ventana Identidad para generar una. |
| `note_name_exists` | A note with this name already exists. | Ya existe una nota con este nombre. |
| `status_note_created` | Note created | Nota creada |
| `common_password_empty` | Password cannot be empty. | La contraseña no puede estar vacía. |
| `status_settings_saved` | Settings saved. | Configuración guardada. |
| `name_empty` | Name must not be empty | El nombre no puede estar vacío |
| `name_invalid` | Use a–z, A–Z, 0–9 or hyphen, max 20 chars. | Usa a–z, A–Z, 0–9 o guion, máx. 20. |
| `status_unsaved_quit` | Unsaved changes. Press Ctrl+S to save, or Ctrl+Q again to quit and discard them. | Cambios sin guardar. Pulsa Ctrl+S para guardar, o Ctrl+Q otra vez para salir sin ellos. |
| `status_safety_path_copied` | Safety copy path copied. | Ruta de la copia de resguardo copiada. |
| `status_safety_deleted` | Safety copy overwritten and deleted. | Copia de resguardo sobrescrita y eliminada. |
| `cleared_on_failure` | All three fields were cleared — please retype them. | Se vaciaron los tres campos: vuelve a escribirlos. |
| `two_sentences` | {first} {second} | {first} {second} |
| `autolock_countdown_min` | auto-lock: {m} min | bloqueo: {m} min |
| `autolock_countdown_sec` | auto-lock: {s} sec | bloqueo: {s} s |
| `status_save_error` | Save error: {error} | Error al guardar: {error} |
| `status_content_limit` | Content limit: {max} characters | Límite de contenido: {max} caracteres |
| `status_error` | Error: {error} | Error: {error} |
| `status_delete_failed` | Delete failed: {error} | Error al eliminar: {error} |
| `restore_error` | Restore error: {error} | Error al restaurar: {error} |
| `status_cannot_read_backup` | Cannot read backup file: {error} | No se puede leer la copia: {error} |
| `status_leftovers_not_all` | Could not delete every leftover file — {error} | No se pudieron eliminar todos los archivos sobrantes: {error} |
| `chpw_rejected` | Password rejected: {reason}. | Contraseña rechazada: {reason}. |
| `err_cannot_read_vault` | Cannot read vault: {error} | No se puede leer la bóveda: {error} |
| `err_failed_read_vault` | Failed to read vault: {error} | Error al leer la bóveda: {error} |
| `tpm_state_on_unchanged` | TPM Protection is on: this vault is bound to this PC. It was not changed. | La protección TPM está activada: esta bóveda está vinculada a este PC. No se cambió. |
| `tpm_state_off_unchanged` | TPM Protection is off: this vault is not bound to this PC. It was not changed. | La protección TPM está desactivada: esta bóveda no está vinculada a este PC. No se cambió. |
| `tpm_state_unreadable` | Vault file unreadable; TPM state unknown, not assumed: {error}. Lock and unlock. | Bóveda ilegible; estado del TPM desconocido, no supuesto: {error}. Bloquea y desbloquea. |
| `status_vault_full_import` | Vault is full ({max}/{max}). Delete a note before importing. | La bóveda está llena ({max}/{max}). Elimina una nota antes de importar. |
| `status_cannot_read_file` | Cannot read file: {error} | No se puede leer el archivo: {error} |
| `status_secure_import_failed` | Secure import failed: {error} | Error en la importación segura: {error} |
| `status_vault_named` | Vault named "{name}" | Bóveda llamada «{name}» |
| `status_safety_not_deleted` | Safety copy not deleted: {error} | Copia de resguardo no eliminada: {error} |
| `backup_error` | Backup error: {error} | Error de copia: {error} |
| `shortcut_new_note` | New note | Nota nueva |
| `shortcut_edit_note` | Edit note | Editar nota |
| `shortcut_save_note` | Save note | Guardar nota |
| `shortcut_delete_note` | Delete note | Eliminar nota |
| `shortcut_search` | Search notes | Buscar notas |
| `shortcut_backup` | Back up the whole vault to a file | Copia de seguridad de toda la bóveda en un archivo |
| `shortcut_import` | Exchange → Get (import) | Intercambio → Recibir (importar) |
| `shortcut_restore` | Restore from backup | Restaurar una copia |
| `shortcut_settings` | Settings | Configuración |
| `shortcut_lock` | Lock the vault | Bloquear la bóveda |
| `shortcut_quit` | Quit | Salir |
| `shortcut_escape` | Cancel dialog / close search | Cancelar diálogo / cerrar búsqueda |
| `identity_title` | Identity & Contacts | Identidad y contactos |
| `verify_label` | Verify | Verificar |
| `verify_yes` | Yes, matches | Sí, coincide |
| `verify_no` | No | No |
| `already_imported` | This note was already imported. | Esta nota ya se importó. |
| `back_label` | ← Back | ← Atrás |
| `next_label` | Next → | Siguiente → |
| `close_window_first` | Close this window first. | Cierra antes esta ventana. |
| `filter_all_label` | All tags | Todas las etiquetas |
| `save_the_code_first` | Save the recovery code and tick the box first. | Guarda el código de recuperación y marca la casilla primero. |
| `recovery_code_copied` | Recovery code copied. Clipboard clears in 30 s. | Código de recuperación copiado. El portapapeles se vacía en 30 s. |
| `recovery_code_not_copied` | Could not copy the code. Write it down instead. | No se pudo copiar el código. Anótalo a mano. |
| `job_lost` | That operation failed unexpectedly. Please try again. | La operación falló de forma inesperada. Inténtalo de nuevo. |
| `vault_info_heading` | Vault Info | Información de la bóveda |
| `vault_folder_label` | Vault folder | Carpeta de la bóveda |
| `vault_folder_tip` | Copies the vault folder path. Paste it into File Explorer's address bar or a terminal. | Copia la ruta de la carpeta de la bóveda. Pégala en la barra de direcciones del Explorador o en un terminal. |
| `shortcuts_footnote` | Shortcuts follow physical key positions, so they work on any keyboard layout — Cyrillic and Greek included. | Los atajos siguen la posición física de las teclas: funcionan con cualquier distribución, incluidas la cirílica y la griega. |
| `info_notes_used` | Notes used | Notas usadas |
| `info_contacts` | Contacts | Contactos |
| `info_vault_id` | Vault ID | ID de la bóveda |
| `info_created` | Created | Creada |
| `info_tpm` | TPM Protection | Protección TPM |
| `id_public_key_label` | Your public key (share this with contacts): | Tu clave pública (compártela con tus contactos): |
| `id_public_key_copied` | Public key copied. | Clave pública copiada. |
| `id_no_contacts` | No contacts yet. | Aún no hay contactos. |
| `id_readd` | ⚠ Re-add | ⚠ Volver a añadir |
| `id_contact_removed_session` | Contact removed in this session only | Contacto eliminado solo en esta sesión |
| `id_verification_not_saved` | Verification not saved | Verificación no guardada |
| `id_name_label` | Name: | Nombre: |
| `id_contact_name_hint` | Contact name (a–z, A–Z, 0–9) | Nombre del contacto (a–z, A–Z, 0–9) |
| `id_contact_name_rejected` | Only English letters and digits: a–z, A–Z, 0–9. | Solo letras inglesas y dígitos: a–z, A–Z, 0–9. |
| `id_their_key_label` | Their public key (agamem1…): | Su clave pública (agamem1…): |
| `id_key_hint` | agamem1… | agamem1… |
| `id_add` | Add | Añadir |
| `id_clear` | Clear | Borrar |
| `id_contact_not_saved` | Contact not saved | Contacto no guardado |
| `send_title` | Send Note | Enviar nota |
| `send_independent_of_tpm` | Exchange files use recipient's identity key — independent of TPM binding. | Los archivos de intercambio usan la clave de identidad del destinatario, sin relación con el TPM. |
| `send_no_contacts` | No contacts yet. Add a contact in Identity → Contacts. | Aún no hay contactos. Añade uno en Identidad → Contactos. |
| `send_to` | Send to: | Enviar a: |
| `send_not_verified_warning` | ⚠ Selected contact fingerprint not verified.<br>Verify in Identity → Contacts before sending. | ⚠ La huella del contacto elegido no está verificada.<br>Verifícala en Identidad → Contactos antes de enviar. |
| `send_open_within` | The contact must open the file within 7 days. After that it will not open. | El contacto debe abrir el archivo en un plazo de 7 días. Después ya no se abrirá. |
| `common_close` | Close | Cerrar |
| `send_button` | Send (save file) | Enviar (guardar archivo) |
| `send_no_identity` | No identity — generate one in the Identity dialog. | No hay identidad: genera una en la ventana Identidad. |
| `send_no_contact` | No contact selected. | No hay ningún contacto elegido. |
| `send_verify_first` | Cannot send: verify the contact fingerprint first. | No se puede enviar: verifica primero la huella del contacto. |
| `send_outdated_key` | Not sent: the contact's key is outdated. Re-add the contact in Identity → Contacts. | No enviado: la clave del contacto es obsoleta. Vuelve a añadirlo en Identidad → Contactos. |
| `exchange_file_filter` | AgamemLock Secure Exchange | Intercambio seguro de AgamemLock |
| `incoming_unknown_fp` | (unknown) | (desconocida) |
| `incoming_unknown_sender` | Unknown sender | Remitente desconocido |
| `incoming_title` | Incoming Secure Note | Nota segura recibida |
| `incoming_verified` | ✓ Signature verified | ✓ Firma verificada |
| `incoming_verified_unknown` | ⚠ Signature verified (unknown sender) | ⚠ Firma verificada (remitente desconocido) |
| `incoming_import` | Import Note | Importar nota |
| `err_session_incomplete` | the vault session is incomplete | la sesión de la bóveda está incompleta |
| `err_vault_not_open` | the vault is not open | la bóveda no está abierta |
| `id_identity_not_saved` | Identity not saved: {error} | Identidad no guardada: {error} |
| `fingerprint_line` | Fingerprint: {fp} | Huella: {fp} |
| `id_delete_contact` | Delete {name}? | ¿Eliminar a {name}? |
| `verify_question` | Verify {name}? | ¿Verificar a {name}? |
| `verify_instruction` | Same as in {name}'s My Identity? Check by call or in person. | ¿Igual que en Mi identidad de {name}? Compruébalo por teléfono o en persona. |
| `id_max_contacts` | Maximum {max} contacts reached. | Se alcanzó el máximo de {max} contactos. |
| `id_invalid_key` | Invalid key: {error} | Clave no válida: {error} |
| `id_key_exists` | This key is already saved as "{name}". | Esta clave ya está guardada como «{name}». |
| `send_sending` | Sending: "{title}" | Enviando: «{title}» |
| `send_contact_unverified` | ? {name} (not verified) | ? {name} (sin verificar) |
| `send_export_failed` | Export failed: {error} | Error al exportar: {error} |
| `send_sent` | Sent to {name} — file saved. | Enviado a {name}: archivo guardado. |
| `send_failed_save` | Failed to save: {error} | No se pudo guardar: {error} |
| `send_failed_nothing_written` | Failed to save: {error} Nothing was written — any file already at that path is unchanged. | No se pudo guardar: {error} No se escribió nada: el archivo que hubiera en esa ruta no ha cambiado. |
| `incoming_from` | From: {name} | De: {name} |
| `incoming_sent` | Sent: {date} | Enviado: {date} |
| `incoming_note` | Note: "{title}" | Nota: «{title}» |
| `incoming_imported` | Note "{title}" imported. | Nota «{title}» importada. |
| `incoming_imported_session_only` | Note "{title}" imported into this session only — the vault was not saved: {error} | Nota «{title}» importada solo en esta sesión; la bóveda no se guardó: {error} |
| `incoming_import_failed` | Import failed: {error} | Error al importar: {error} |
| `context_with_reason` | {context}: {reason} | {context}: {reason} |
| `indicator_not_saved` | ⚠ not saved to disk | ⚠ no guardado en disco |
| `indicator_capture` | ⚠ screen capture not blocked | ⚠ captura de pantalla no bloqueada |
| `help_shortcuts` | Shortcuts | Atajos |
| `help_features` | Features Wiki | Guía de funciones |
| `help_about` | About | Acerca de |
| `help_licences` | Licences | Licencias |
| `lock_job_incomplete` | The vault was locked. The operation it waited for did not complete. | La bóveda se bloqueó. La operación que esperaba no terminó. |
| `lock_file_window_open` | The vault was locked while a file window was open. No file was saved or opened. | La bóveda se bloqueó con una ventana de archivos abierta. No se guardó ni se abrió ningún archivo. |
| `lock_unsaved_not_saved` | Your unsaved changes could not be saved before the vault locked. {reason} | Tus cambios no se pudieron guardar antes de bloquear la bóveda. {reason} |
| `lock_title_not_saved` | Your text was saved, but the new title was not. {reason} | Tu texto se guardó, pero el título nuevo no. {reason} |
| `lock_job_incomplete_why` | The vault was locked. The operation it waited for did not complete: {reason} | La bóveda se bloqueó. La operación que esperaba no terminó: {reason} |
| `wiki_1_title` | Note list | Lista de notas |
| `wiki_1_1_label` | [+]  New note | [+]  Nota nueva |
| `wiki_1_1_text` | Creates a note; greyed out at 999 notes. | Crea una nota; se desactiva con 999 notas. |
| `wiki_1_2_label` | [🔍]  Search | [🔍]  Buscar |
| `wiki_1_2_text` | Opens the search bar, which filters the list. | Abre la barra de búsqueda, que filtra la lista. |
| `wiki_1_3_label` | [⇅]  Sort | [⇅]  Ordenar |
| `wiki_1_3_text` | Newest or oldest first, by most recently changed. | Más nuevas o más antiguas primero, por último cambio. |
| `wiki_1_4_label` | [Edit] / [Save] | [Editar] / [Guard.] |
| `wiki_1_4_text` | Edit the selected note, then save it. | Edita la nota elegida y luego guárdala. |
| `wiki_1_5_label` | [🗑]  Delete | [🗑]  Eliminar |
| `wiki_1_5_text` | Deletes the selected note after a confirmation. | Elimina la nota elegida tras confirmarlo. |
| `wiki_1_6_label` | Search: titles or content | Buscar: títulos o contenido |
| `wiki_1_6_text` | Content reads every note on each keystroke. | «Contenido» lee cada nota a cada pulsación. |
| `wiki_2_title` | Editing | Edición |
| `wiki_2_1_label` | Viewing | Lectura |
| `wiki_2_1_text` | A note opens read-only; you can select and copy. | La nota se abre en solo lectura; se puede seleccionar y copiar. |
| `wiki_2_2_label` | Editing | Edición |
| `wiki_2_2_text` | Opens the note to edit; one Save writes title and text. | Abre la nota para editar; un Guardar escribe título y texto. |
| `wiki_2_3_label` | [↩] [↪]  Undo and Redo | [↩] [↪]  Deshacer y rehacer |
| `wiki_2_3_text` | Takes back or redoes a change, while editing. | Deshace o rehace un cambio al editar. |
| `wiki_2_4_label` | Right-click menu | Menú contextual |
| `wiki_2_4_text` | Copy; Paste too while editing. | Copiar; también Pegar al editar. |
| `wiki_2_5_label` | Unsaved Changes | Cambios sin guardar |
| `wiki_2_5_text` | Asked before leaving an edited note: save or discard. | Se pregunta al salir de una nota editada: guardar o descartar. |
| `wiki_3_title` | Exchange | Intercambio |
| `wiki_3_1_label` | Send | Enviar |
| `wiki_3_1_text` | Writes the note to a file encrypted for one contact. | Guarda la nota en un archivo cifrado para un contacto. |
| `wiki_3_2_label` | Get | Recibir |
| `wiki_3_2_text` | Opens an .agasec exchange file. | Abre un archivo de intercambio .agasec. |
| `wiki_3_3_label` | My Identity | Mi identidad |
| `wiki_3_3_text` | Your public key, to share; [Copy] copies it. | Tu clave pública, para compartir; [Copiar] la copia. |
| `wiki_3_4_label` | Contacts | Contactos |
| `wiki_3_4_text` | [Verify] asks you to confirm the fingerprint you checked. | [Verificar] te pide confirmar la huella comprobada. |
| `wiki_3_5_label` | Add Contact | Añadir contacto |
| `wiki_3_5_text` | A name and their agamem1… key. | Un nombre y su clave agamem1… |
| `wiki_3_note` | AgamemLock never sends files; you pass them on and verify each contact yourself. | AgamemLock nunca envía archivos; tú los entregas y verificas cada contacto. |
| `wiki_4_title` | Settings | Configuración |
| `wiki_4_1_label` | Auto-lock | Bloqueo automático |
| `wiki_4_1_text` | A countdown from unlock, not an idle timer. | Cuenta atrás desde el desbloqueo, no por inactividad. |
| `wiki_4_2_label` | Master Password | Contraseña maestra |
| `wiki_4_2_text` | Changes the password the vault opens with. | Cambia la contraseña que abre la bóveda. |
| `wiki_4_3_label` | TPM Protection | Protección TPM |
| `wiki_4_3_text` | Ties the vault to this computer's chip. | Vincula la bóveda al chip de este equipo. |
| `wiki_4_4_label` | Backup vault | Copia de seguridad |
| `wiki_4_4_text` | A copy that needs its password and recovery code. | Una copia que pide contraseña y código de recuperación. |
| `wiki_4_5_label` | Restore vault | Restaurar bóveda |
| `wiki_4_5_text` | Replaces the vault with a backup. | Reemplaza la bóveda por una copia. |
| `wiki_4_6_label` | The flame | La llama |
| `wiki_4_6_text` | Bottom-right; destroys the vault after two confirmations. | Abajo a la derecha; destruye la bóveda tras dos confirmaciones. |
| `wiki_4_7_label` | Help row | Fila de ayuda |
| `wiki_4_7_text` | Shortcuts, this wiki, and About. | Atajos, esta guía y Acerca de. |
| `wiki_4_8_label` | Vault Info | Información de la bóveda |
| `wiki_4_8_text` | Usage, vault ID, creation date; copies the folder path. | Uso, ID, fecha de creación; copia la ruta de la carpeta. |
| `wiki_4_9_label` | Screenshot prevention | Sin capturas |
| `wiki_4_9_text` | On by default, can be turned off in Settings; left out of captures. | Activo por defecto; se desactiva en Configuración. Fuera de las capturas. |
| `wiki_5_title` | Passwords | Contraseñas |
| `wiki_5_1_label` | Every new password | Toda contraseña nueva |
| `wiki_5_1_text` | 12+ with A-Z, a-z, 0-9 and a symbol, or 20+ of anything. | 12+ con A-Z, a-z, 0-9 y un símbolo, o 20+ de lo que sea. |
| `wiki_5_2_label` | Never | Nunca |
| `wiki_5_2_text` | One character 3 times in a row, or a non-ASCII character. | Un carácter 3 veces seguidas o uno no ASCII. |
| `wiki_6_title` | Status bar and always on | Barra de estado y funciones siempre activas |
| `wiki_6_1_label` | [🔒]  Lock | [🔒]  Bloquear |
| `wiki_6_1_text` | Locks now and clears the clipboard. | Bloquea al momento y vacía el portapapeles. |
| `wiki_6_2_label` | auto-lock countdown | cuenta atrás del bloqueo |
| `wiki_6_2_text` | Time left before the vault locks itself. | Tiempo hasta que la bóveda se bloquee sola. |
| `wiki_6_3_label` | Clipboard clears itself | El portapapeles se vacía solo |
| `wiki_6_3_text` | 30 seconds after a copy, or at once on lock. | 30 segundos tras copiar, o de inmediato al bloquear. |
| `wiki_6_5_label` | Wrong-password delay | Espera por contraseña errónea |
| `wiki_6_5_text` | Up to eight hours; the count is in the vault. | Hasta ocho horas; el recuento está en la bóveda. |
| `wiki_6_6_label` | Auto-lock countdown | Cuenta atrás del bloqueo |
| `wiki_6_6_text` | Turns red in its last minute. | Se pone roja en su último minuto. |
| `about_1_title` | What it is | Qué es |
| `about_1_text` | An encrypted notepad: your notes in one encrypted file on this computer. Forget the master password and nobody can recover them — not you, not the author. | Un bloc de notas cifrado: tus notas en un único archivo cifrado en este equipo. Si olvidas la contraseña maestra, nadie podrá recuperarlas, ni tú ni el autor. |
| `about_2_title` | Offline | Sin conexión |
| `about_2_text` | No network code: no internet access, account, cloud or telemetry. | Sin código de red: sin internet, cuenta, nube ni telemetría. |
| `about_3_title` | Vault and backups | Bóveda y copias |
| `about_3_text` | Argon2id (256 MiB per guess) and XChaCha20-Poly1305. A backup needs its own password and a recovery code; neither opens it alone. | Argon2id (256 MiB por intento) y XChaCha20-Poly1305. Una copia pide contraseña propia y código de recuperación; ninguno la abre por sí solo. |
| `about_4_title` | TPM binding | Vínculo TPM |
| `about_4_text` | Optional; ties the vault to this computer's TPM 2.0. It limits where the vault opens and is not a second factor. | Opcional; vincula la bóveda al TPM 2.0 de este equipo. Limita dónde se abre la bóveda y no es un segundo factor. |
| `about_5_title` | Secure exchange | Intercambio seguro |
| `about_5_text` | One note to one contact as an .agasec file: X25519 key agreement, signed with Ed25519, encrypted for their key alone. | Una nota a un contacto como archivo .agasec: acuerdo de claves X25519, firma Ed25519, cifrada solo para su clave. |
| `info_on` | On | Activada |
| `info_off` | Off | Desactivada |
| `about_footer` | Windows 10/11, x86-64 and ARM64 · Version {version} · Licence: {licence} · Author: Roman Ivat | Windows 10/11, x86-64/ARM64 · Versión {version} · Licencia: {licence} · Autor: Roman Ivat |
| `about_legal` | Free software: you may share and change it under GPL-3.0-only. It comes without any warranty and has not been independently audited; how you use it is your responsibility. | Software libre: puedes compartirlo y modificarlo según la GPL-3.0-only. Sin garantía y sin auditoría independiente; cómo lo usas es responsabilidad tuya. |
| `step_label` | Step {x} of {n} | Paso {x} de {n} |
| `note_edit` | Edit | Editar |
| `note_save` | Save | Guard. |
| `editor_select_note` | Select a note from the list | Elige una nota de la lista |
| `editor_hint` | Edit your note, then press Save. | Edita tu nota y pulsa Guardar. |
| `menu_copy` | Copy | Copiar |
| `menu_paste` | Paste | Pegar |
| `search_content` | Content | Contenido |
| `search_hint` | Search… | Buscar… |
| `filter_tag_tooltip` | Show only the notes with one tag | Mostrar solo las notas con una etiqueta |
| `filter_clear_tooltip` | Show every tag | Mostrar todas las etiquetas |
| `content_search_notice` | ⚠ Content search active — a copy of every note is held in memory while enabled. | ⚠ Búsqueda en el contenido activa: se guarda en memoria una copia de cada nota mientras esté activada. |
| `wait_until_unlock` | Wait until the unlock finishes. | Espera a que termine el desbloqueo. |
| `wait_until_create` | Wait until the new vault finishes. | Espera a que se termine de crear la bóveda. |
| `wait_until_open_backup` | Wait until opening the backup finishes. | Espera a que se termine de abrir la copia. |
| `wait_until_restore` | Wait until the restore finishes. | Espera a que termine la restauración. |
| `wait_until_backup` | Wait until the backup finishes. | Espera a que termine la copia de seguridad. |
| `wait_until_change_password` | Wait until the password change finishes. | Espera a que termine el cambio de contraseña. |
| `wait_until_enable_tpm` | Wait until enabling TPM protection finishes. | Espera a que termine la activación del TPM. |
| `wait_until_disable_tpm` | Wait until disabling TPM protection finishes. | Espera a que termine la desactivación del TPM. |
| `settings_enable_capture` | Block Screen Capture | Bloquear capturas de pantalla |
| `settings_disable_capture` | Allow Screen Capture | Permitir capturas de pantalla |
| `enable_capture_title` | Block Screen Capture | Bloquear capturas de pantalla |
| `disable_capture_title` | Allow Screen Capture | Permitir capturas de pantalla |
| `capture_blocks` | While this vault is open, Windows hides the AgamemLock window from screenshots, screen recording and screen sharing. | Mientras esta bóveda está abierta, Windows oculta la ventana de AgamemLock en capturas de pantalla, grabaciones y pantallas compartidas. |
| `capture_limits` | It cannot stop a camera or a phone pointed at the screen. Some systems refuse it — remote desktop, some virtual machines and drivers; the status bar then says so. | No sirve contra una cámara o un teléfono que apunten a la pantalla. Algunos sistemas lo rechazan (escritorio remoto, algunas máquinas virtuales y controladores); entonces lo indica la barra de estado. |
| `capture_stored` | The setting is kept inside the encrypted vault, so it travels with backups. With no vault open, nothing is hidden. | El ajuste se guarda dentro de la bóveda cifrada, así que viaja con las copias de seguridad. Sin una bóveda abierta, no se oculta nada. |
| `capture_enter_enable` | Enter master password to block screen capture: | Escribe la contraseña maestra para bloquear las capturas: |
| `capture_on_state` | On — this window is hidden from screen capture | Activado: esta ventana está oculta a las capturas |
| `capture_allowing` | Allowing screen capture lets screenshots, recordings and screen sharing show this window, notes included. | Al permitirlas, las capturas de pantalla, grabaciones y pantallas compartidas mostrarán esta ventana, notas incluidas. |
| `capture_enter_disable` | Enter master password to allow screen capture: | Escribe la contraseña maestra para permitir las capturas: |
| `capture_state_on` | Screen capture is blocked while this vault is open. | Las capturas de pantalla están bloqueadas mientras esta bóveda está abierta. |
| `capture_state_off` | Screen capture is allowed. | Las capturas de pantalla están permitidas. |
| `capture_not_saved` | Not saved: the setting is unchanged. | No se ha guardado: el ajuste no ha cambiado. |
| `wait_until_enable_capture` | Wait until blocking screen capture finishes. | Espera a que termine el bloqueo de capturas. |
| `wait_until_disable_capture` | Wait until allowing screen capture finishes. | Espera a que terminen de permitirse las capturas. |
| `already_running` | AgamemLock is already running. | AgamemLock ya se está ejecutando. |
| `already_running_with_file` | AgamemLock is already running. Please open the file from inside AgamemLock. | AgamemLock ya se está ejecutando. Abre el archivo desde AgamemLock. |
| `selftest_failed` | AgamemLock cannot start: this copy failed its cryptographic self-test, so it could not read or write vaults correctly. Your vault file has not been touched. Reinstall AgamemLock from the Microsoft Store. | AgamemLock no puede iniciarse: esta copia no ha superado su autocomprobación criptográfica, así que no podría leer ni escribir bóvedas correctamente. Tu archivo de bóveda no se ha tocado. Vuelve a instalar AgamemLock desde Microsoft Store. |
| `window_failed` | AgamemLock could not open its window and has to close. Restart the computer, install the updates for Windows and for the graphics driver, and try again. Reason: {error} | AgamemLock no ha podido abrir su ventana y tiene que cerrarse. Reinicia el equipo, instala las actualizaciones de Windows y del controlador gráfico e inténtalo de nuevo. Motivo: {error} |
| `file_and_error` | {name}: {error} | {name}: {error} |
| `core_err_auth` | Vault integrity verification failed. | Falló la verificación de integridad de la bóveda. |
| `core_err_malformed` | This file is not a readable AgamemLock vault. It may be damaged, incomplete, or not an AgamemLock file at all. | Este archivo no es una bóveda legible de AgamemLock. Puede estar dañado, incompleto o no ser un archivo de AgamemLock. |
| `core_err_recovery_code_required` | This backup needs its recovery code as well as the password. | Esta copia necesita su código de recuperación además de la contraseña. |
| `core_err_legacy_format` | This vault was created with an older version of AgamemLock and cannot be opened. Please create a new vault. | Esta bóveda se creó con una versión antigua de AgamemLock y no se puede abrir. Crea una bóveda nueva. |
| `core_err_damaged_body` | The password is correct; this vault's contents are damaged. | La contraseña es correcta; el contenido de esta bóveda está dañado. |
| `core_err_vault_damaged` | The password is correct; this vault file's contents are damaged. Recover from an interrupted save or vault-safety copy in the vault folder, or from a backup. | La contraseña es correcta; el contenido de este archivo de bóveda está dañado. Recupéralo de un guardado interrumpido o de una copia vault-safety en la carpeta de la bóveda, o de una copia de seguridad. |
| `core_err_wrong_password` | Wrong password. | Contraseña incorrecta. |
| `core_err_wrong_password_or_code` | The password or the recovery code is wrong. | La contraseña o el código de recuperación son incorrectos. |
| `core_tpm_key_not_found` | TPM key not found. If the TPM was cleared, this vault cannot be recovered. | No se encontró la clave del TPM. Si el TPM se borró, esta bóveda no se puede recuperar. |
| `core_hardware_bound` | This vault is hardware-bound to a different machine. | Esta bóveda está vinculada al hardware de otro equipo. |
| `core_appdata_not_set` | APPDATA / LOCALAPPDATA environment variable not set | la variable de entorno APPDATA / LOCALAPPDATA no está definida |
| `core_cannot_read_vault` | cannot read vault: {error} | no se puede leer la bóveda: {error} |
| `core_vault_destroyed` | Not written: a panic wipe has destroyed this vault directory. | No se escribió: un borrado de pánico ha destruido esta carpeta de bóveda. |
| `core_destination_is_vault` | Not saved: this file is the vault in use. Choose another name or folder. | No se guardó: este archivo es la bóveda en uso. Elige otro nombre u otra carpeta. |
| `core_copy_needs_name` | a copy needs a file name | una copia necesita un nombre de archivo |
| `core_cannot_create_copy` | cannot create the copy: {error} | no se puede crear la copia: {error} |
| `core_cannot_copy` | cannot copy: {error} | no se puede copiar: {error} |
| `core_copy_names_taken` | every name for a copy made this second is taken ({n} tried) | todos los nombres para una copia hecha en este segundo están ocupados ({n} probados) |
| `core_atomic_rename_failed` | atomic rename failed: {error} | falló el cambio de nombre atómico: {error} |
| `core_cannot_create_vault_dir` | cannot create vault directory: {error} | no se puede crear la carpeta de la bóveda: {error} |
| `core_cannot_set_dir_permissions` | cannot set directory permissions: {error} | no se pueden establecer los permisos de la carpeta: {error} |
| `core_cannot_create_temp` | cannot create temp file: {error} | no se puede crear el archivo temporal: {error} |
| `core_cannot_write_temp` | cannot write temp file: {error} | no se puede escribir el archivo temporal: {error} |
| `core_fsync_failed` | fsync failed: {error} | falló fsync: {error} |
| `core_cannot_create_dir` | cannot create directory: {error} | no se puede crear la carpeta: {error} |
| `core_destination_needs_name` | a destination needs a file name | un destino necesita un nombre de archivo |
| `core_cannot_create_file` | cannot create file: {error} | no se puede crear el archivo: {error} |
| `core_cannot_write_file` | cannot write file: {error} | no se puede escribir el archivo: {error} |
| `core_vault_dir_unresolved` | the vault directory did not resolve: {error} | no se pudo resolver la carpeta de la bóveda: {error} |
| `core_vault_file_unreadable` | a vault-format file in the vault directory could not be read | no se pudo leer un archivo con formato de bóveda de la carpeta de la bóveda |
| `core_vault_dir_unlisted` | the vault directory could not be listed: {error} | no se pudo listar la carpeta de la bóveda: {error} |
| `core_vault_dir_entry_unreadable` | a vault directory entry could not be read: {error} | no se pudo leer una entrada de la carpeta de la bóveda: {error} |
| `core_vault_file_bad_header` | a vault-format file in the vault directory has an unreadable header | un archivo con formato de bóveda de la carpeta de la bóveda tiene una cabecera ilegible |
| `core_vault_rewritten` | Not saved: the vault file was changed after this session opened it (a new password, a TPM change or a restore). Lock and unlock again to continue. | No se guardó: el archivo de la bóveda cambió después de que esta sesión lo abriera (una contraseña nueva, un cambio del TPM o una restauración). Bloquea y desbloquea para continuar. |
| `core_not_tpm_protected` | This vault is not TPM-protected. | Esta bóveda no está protegida por TPM. |
| `core_invalid_vault_name` | Invalid vault name | Nombre de bóveda no válido |
| `core_invalid_tpm_key_name` | Invalid TPM key name | Nombre de clave TPM no válido |
| `core_code_and_hardware` | a container cannot require a recovery code and be hardware-bound | un contenedor no puede exigir código de recuperación y estar vinculado al hardware |
| `core_cannot_move_recovered` | cannot move the recovered save: {error} | no se puede mover el guardado recuperado: {error} |
| `core_cannot_remove_temp` | cannot remove the temp file: {error} | no se puede eliminar el archivo temporal: {error} |
| `core_temp_changed` | the temp file changed after it was read | el archivo temporal cambió después de leerlo |
| `core_copy_not_read_back` | {why}; the copy at {path} could not be read back | {why}; no se pudo volver a leer la copia de {path} |
| `core_copy_kept` | {why}; the copy at {path} was kept: it is the only file holding those bytes | {why}; se conservó la copia de {path}: es el único archivo con esos bytes |
| `core_interrupted_save_not_moved` | Your password opens a save that was interrupted, but it could not be put in place, so nothing was changed and this attempt was counted. Check that the vault folder can be written, then try again. | Tu contraseña abre un guardado interrumpido, pero no se pudo colocar en su sitio, así que no se cambió nada y este intento se contó. Comprueba que se puede escribir en la carpeta de la bóveda e inténtalo de nuevo. |
| `core_interrupted_save_not_promoted` | A save that was interrupted could not be put in place, so your vault was opened as it stands. The interrupted save is still beside it: the next unlock tries again, and a save before then replaces it. | Un guardado interrumpido no se pudo colocar en su sitio, así que tu bóveda se abrió tal como está. El guardado interrumpido sigue a su lado: el próximo desbloqueo lo reintenta, y un guardado antes de eso lo reemplaza. |
| `core_promotion_declined` | Nothing was changed: the vault in place was not replaced and the interrupted save was left where it is. Try the password the vault in place opens with. | No se cambió nada: la bóveda actual no se reemplazó y el guardado interrumpido sigue donde estaba. Prueba la contraseña con la que se abre la bóveda actual. |
| `core_interrupted_save_left` | An interrupted save beside your vault could not be moved. Your next save replaces it. | No se pudo mover un guardado interrumpido que hay junto a tu bóveda. Tu próximo guardado lo reemplazará. |
| `core_recovered_old_kept` | Interrupted save recovered. Old vault kept as {name}. | Guardado interrumpido recuperado. Bóveda anterior conservada como {name}. |
| `core_older_save_kept` | An older interrupted save was found; kept as {name}. | Se encontró un guardado interrumpido más antiguo; conservado como {name}. |
| `core_unreadable_save_kept` | An unreadable interrupted save was kept as {name}. | Un guardado interrumpido ilegible se conservó como {name}. |
| `core_save_restored` | A save was interrupted. The complete copy left beside your vault has been restored — enter your password to check it. | Se interrumpió un guardado. Se restauró la copia completa que había junto a tu bóveda: escribe tu contraseña para comprobarla. |
| `core_save_restored_from` | A save was interrupted. The complete copy from {date} has been restored — enter your password to check it. | Se interrumpió un guardado. Se restauró la copia completa del {date}: escribe tu contraseña para comprobarla. |
| `core_invalid_public_key` | invalid public key: {error} | clave pública no válida: {error} |
| `core_signature_failed` | signature verification failed | falló la verificación de la firma |
| `core_key_prefix` | Key must start with 'agamem1' | La clave debe empezar por 'agamem1' |
| `core_invalid_base58` | invalid base58: {error} | base58 no válido: {error} |
| `core_key_length` | expected 64 bytes, got {n} | se esperaban 64 bytes, se recibieron {n} |
| `core_not_enough_memory` | Not enough memory to unlock. AgamemLock needs about {mib} MiB free to derive the vault key. Close some applications and try again. | No hay memoria suficiente para desbloquear. AgamemLock necesita unos {mib} MiB libres para derivar la clave de la bóveda. Cierra algunas aplicaciones e inténtalo de nuevo. |
| `core_clipboard_access_failed` | clipboard access failed: {error} | falló el acceso al portapapeles: {error} |
| `core_clipboard_read_failed` | clipboard read failed: {error} | falló la lectura del portapapeles: {error} |
| `core_clipboard_clear_failed` | clipboard clear failed: {error} | falló el vaciado del portapapeles: {error} |
| `core_vault_file_gone` | a vault-format file in the vault directory was gone before it could be read | un archivo con formato de bóveda de la carpeta de la bóveda desapareció antes de poder leerlo |
| `core_vault_file_unopened` | a vault-format file in the vault directory could not be opened | no se pudo abrir un archivo con formato de bóveda de la carpeta de la bóveda |
| `core_encryption_failed` | encryption failed | falló el cifrado |
| `core_tag_mismatch` | decryption failed: authentication tag mismatch | falló el descifrado: la etiqueta de autenticación no coincide |
| `core_code_length` | A recovery code has {chars} characters; this one has {found}. | Un código de recuperación tiene {chars} caracteres; este tiene {found}. |
| `core_code_symbol` | That is not a recovery code: it contains a character no code uses. | Eso no es un código de recuperación: contiene un carácter que ningún código usa. |
| `core_code_not_canonical` | That is not a recovery code this application could have produced. | Eso no es un código de recuperación que esta aplicación pudiera generar. |
| `core_code_check` | That recovery code has a typing mistake in it. Check it and try again. | Ese código de recuperación tiene un error de escritura. Revísalo e inténtalo de nuevo. |
| `core_vault_full` | Vault is full (max {max} notes). | La bóveda está llena (máx. {max} notas). |
| `core_title_too_long` | Title must be {max} characters or fewer. | El título debe tener {max} caracteres como máximo. |
| `core_title_empty` | Title must not be empty. | El título no puede estar vacío. |
| `core_content_too_long` | Content must be {max} characters or fewer. | El contenido debe tener {max} caracteres como máximo. |
| `core_note_not_found` | Note not found. | Nota no encontrada. |
| `core_duplicate_title` | A note with this name already exists. | Ya existe una nota con este nombre. |
| `core_contacts_full` | Contact book is full (max {max} contacts). | La libreta de contactos está llena (máx. {max} contactos). |
| `core_contact_name_too_long` | Contact name must be {max} characters or fewer. | El nombre del contacto debe tener {max} caracteres como máximo. |
| `core_tag_name_too_long` | A tag name must be {max} characters or fewer. | Un nombre de etiqueta debe tener {max} caracteres como máximo. |
| `core_duplicate_tag` | Two tags cannot have the same name. | Dos etiquetas no pueden tener el mismo nombre. |
| `core_vault_implausibly_large` | vault file is implausibly large | el archivo de la bóveda es demasiado grande para ser válido |
| `core_cannot_read_vault_file` | cannot read vault file: {error} | no se puede leer el archivo de la bóveda: {error} |
| `core_not_a_container` | the vault file is not a readable container | el archivo de la bóveda no es un contenedor legible |
| `core_cannot_open_vault_file` | cannot open vault file: {error} | no se puede abrir el archivo de la bóveda: {error} |
| `core_cannot_seek_vault_file` | cannot seek vault file: {error} | no se puede posicionar en el archivo de la bóveda: {error} |
| `core_cannot_write_trailer` | cannot write counter trailer: {error} | no se puede escribir el contador de intentos: {error} |
| `core_cannot_truncate_vault_file` | cannot truncate vault file: {error} | no se puede truncar el archivo de la bóveda: {error} |
| `core_fsync_vault_file_failed` | fsync vault file failed: {error} | falló fsync del archivo de la bóveda: {error} |
| `core_cannot_stat_vault_file` | cannot stat vault file: {error} | no se puede consultar el archivo de la bóveda: {error} |
| `core_unchargeable` | The vault file cannot be written, so this attempt cannot be recorded. Restore write access to the vault file, then try again. | No se puede escribir en el archivo de la bóveda, así que este intento no se puede registrar. Restablece el permiso de escritura y vuelve a intentarlo. |
| `core_not_a_container_long` | The vault file is damaged: it is not a readable AgamemLock vault. Restore from a backup to recover it. | El archivo de la bóveda está dañado: no es una bóveda legible de AgamemLock. Restaura una copia para recuperarlo. |
| `core_no_machine_id` | this machine has no stable identifier to key the counter with | este equipo no tiene un identificador estable para la clave del contador |
| `core_pw_ascii_note` | ASCII only, because a password typed under a different keyboard layout would not match when you need it most. | Solo ASCII, porque una contraseña escrita con otra distribución de teclado no coincidiría cuando más la necesites. |
| `core_pw_too_short` | Minimum 12 characters, or 20 with no other rules | Mínimo 12 caracteres, o 20 sin otras reglas |
| `core_pw_not_ascii` | ASCII only (English letters, digits, symbols) | Solo ASCII (letras inglesas, cifras, símbolos) |
| `core_pw_no_upper` | Needs an uppercase letter (A-Z) | Falta una mayúscula (A-Z) |
| `core_pw_no_lower` | Needs a lowercase letter (a-z) | Falta una minúscula (a-z) |
| `core_pw_no_digit` | Needs a digit (0-9) | Falta una cifra (0-9) |
| `core_pw_no_special` | Needs a special character (!@# ...) | Falta un carácter especial (!@# ...) |
| `core_pw_repeated` | No character 3 times in a row (aaa, 111) | Ningún carácter 3 veces seguidas (aaa, 111) |
| `core_pw_rule_length` | At least 12 characters, or 20 with no other rules | Al menos 12 caracteres, o 20 sin otras reglas |
| `core_pw_rule_upper` | One uppercase letter (A-Z) | Una mayúscula (A-Z) |
| `core_pw_rule_lower` | One lowercase letter (a-z) | Una minúscula (a-z) |
| `core_pw_rule_digit` | One digit (0-9) | Una cifra (0-9) |
| `core_pw_rule_special` | One special character  (!@# ...) | Un carácter especial  (!@# ...) |
| `core_pw_rule_repeat` | No character 3 times in a row | Ningún carácter 3 veces seguidas |
| `core_capture_warning` | Screen capture is not blocked: this window can be captured or shared. Vault still open. | La captura de pantalla no está bloqueada: esta ventana se puede capturar o compartir. La bóveda sigue abierta. |
| `core_tpm_not_available` | TPM 2.0 is not available on this machine | TPM 2.0 no está disponible en este equipo |
| `core_tpm_seal_failed` | TPM seal failed: {error} | falló el sellado TPM: {error} |
| `core_hardware_bound_detail` | This vault is hardware-bound to a different machine. ({error}) | Esta bóveda está vinculada al hardware de otro equipo. ({error}) |
| `core_tpm_delete_failed` | TPM key deletion failed: {error} | falló la eliminación de la clave TPM: {error} |
| `core_tpm_not_owned` | TPM key left in place: it could not be shown to be one AgamemLock created | Clave TPM no eliminada: no se pudo demostrar que la creó AgamemLock |
| `core_tpm_unseal_failed` | Decryption failed — wrong machine or TPM cleared | Falló el descifrado: otro equipo o TPM borrado |
| `core_wipe_stat` | wipe: cannot stat: {error} | borrado: no se puede consultar: {error} |
| `core_wipe_delete` | wipe: cannot delete: {error} | borrado: no se puede eliminar: {error} |
| `core_wipe_rewind` | wipe: cannot rewind: {error} | borrado: no se puede volver al inicio: {error} |
| `core_wipe_write` | wipe: write error: {error} | borrado: error de escritura: {error} |
| `core_wipe_flush` | wipe: flush error: {error} | borrado: error al vaciar el búfer: {error} |
| `core_wipe_sync` | wipe: sync error: {error} | borrado: error de sincronización: {error} |
| `core_wipe_open` | wipe: cannot open: {error} | borrado: no se puede abrir: {error} |
| `core_cannot_create_safety` | cannot create safety backup: {error} | no se puede crear la copia de resguardo: {error} |
| `core_exchange_too_large` | This exchange file is too large: a single-note .agasec file is at most 1 MiB. | Este archivo de intercambio es demasiado grande: un archivo .agasec de una nota ocupa como máximo 1 MiB. |
| `core_exchange_decrypt_failed` | decryption failed — wrong key or tampered file | falló el descifrado: clave incorrecta o archivo manipulado |
| `core_exchange_payload_too_large` | exchange payload too large for a single note | contenido de intercambio demasiado grande para una sola nota |
| `core_exchange_invalid_note` | invalid note: {error} | nota no válida: {error} |
| `core_exchange_old_format` | This file uses the old ZELDASEC format which is no longer supported. Ask the sender to re-send using the updated AgamemLock. | Este archivo usa el antiguo formato ZELDASEC, que ya no se admite. Pide al remitente que lo reenvíe con AgamemLock actualizado. |
| `core_exchange_too_short` | file too short | archivo demasiado corto |
| `core_exchange_file_too_large` | file too large for a single-note exchange file | archivo demasiado grande para un intercambio de una nota |
| `core_exchange_not_agasec` | not an AGASEC file | no es un archivo AGASEC |
| `core_exchange_version` | unsupported AGASEC version: {version} | versión de AGASEC no admitida: {version} |
| `core_exchange_not_addressed` | this file is not addressed to you | este archivo no va dirigido a ti |
| `core_exchange_replay_window` | message timestamp outside the ±7-day replay window | marca de tiempo del mensaje fuera de la ventana antirrepetición de ±7 días |

## The Store listing

From `packaging/STORE_LISTING.md`: each field in English, then in Español.

### Copyright and trademark info

English:

```text
© 2026 Roman Ivat. Free software under GPL-3.0-only.
```

Español:

```text
© 2026 Roman Ivat. Software libre bajo GPL-3.0-only.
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

Español:

```text
AgamemLock es un bloc de notas cifrado y sin conexión para Windows. Guarda lo que preferirías no dejar en una app de notas en la nube —contraseñas, notas privadas— en un único archivo cifrado en tu propio equipo.

No hay cuenta, ni inicio de sesión, ni nube, ni sincronización. La app no contiene código de red: está hecha para no conectarse a internet.

Por diseño, la bóveda solo se abre con tu contraseña maestra, y sus notas solo se descifran en memoria mientras la app está abierta. Si olvidas la contraseña maestra, nadie puede recuperar la bóveda: ni tú ni el autor. Anótala, guárdala en un lugar seguro y haz una copia de seguridad.

Qué puedes hacer:
• Escribir hasta 999 notas, buscarlas por título o contenido y organizarlas con siete etiquetas de colores.
• Enviar una nota a un contacto como archivo .agasec cifrado. Va cifrado solo para ese contacto y firmado con tu clave de identidad. No hace falta una contraseña compartida, y AgamemLock no envía el archivo por ti: se lo haces llegar tú.
• Hacer una copia de seguridad de toda la bóveda. Una copia está cifrada de modo que abrirla requiere tanto su contraseña como el código de recuperación que se muestra al crearla.
• Vincular, si quieres, la bóveda al TPM 2.0 de este equipo, para que, por diseño, el archivo de la bóveda no se abra en otro equipo. Limita dónde se abre la bóveda; no es un segundo factor.
• Bloqueo de la captura de pantalla, activado por defecto: mientras la bóveda está abierta, AgamemLock pide a Windows que deje su ventana fuera de las capturas, las grabaciones y la pantalla compartida. Puedes desactivarlo en Configuración. No sirve contra una cámara que apunte a la pantalla, y algunos sistemas lo rechazan (escritorio remoto, algunas máquinas virtuales); en ese caso la app te lo indica.
• La bóveda se bloquea sola un tiempo fijado después de desbloquearla. AgamemLock pide a Windows, cuando puede, que deje el texto copiado fuera del historial del portapapeles, y lo borra a los 30 segundos o al bloquearse la bóveda, salvo que hayas copiado otra cosa después.
• El Borrado de pánico elimina la bóveda y sus copias de la carpeta de la app tras dos confirmaciones.

Lo que no es: AgamemLock no es un gestor de contraseñas. No tiene autocompletado en el navegador, ni archivos adjuntos, ni códigos de verificación en dos pasos. Las notas en chino, coreano, árabe, hebreo, tailandés o hindi se guardan completas, pero sus letras se ven como recuadros; el japonés se muestra con la interfaz en japonés.

AgamemLock no ha pasado ninguna auditoría de seguridad independiente, y no hay software del que pueda garantizarse que esté libre de vulnerabilidades.

La app es gratuita y se ofrece sin soporte. El autor no tiene obligación de ofrecer soporte, actualizaciones, correcciones ni ninguna función concreta, ni de mantener la app disponible. Eres responsable de asegurarte de que poseer y usar software de cifrado es legal donde estás. Eres responsable de lo que guardas y compartes con AgamemLock y de usarlo de forma legal. El autor no tiene acceso ni control sobre tus notas ni sobre los archivos que envías.

AgamemLock es software libre y de código abierto bajo la Licencia Pública General de GNU, versión 3: su código fuente es público y se ofrece sin garantía.

El editor no tiene acceso a tus notas, contraseñas ni claves. Si olvidas la contraseña maestra, o pierdes la contraseña de una copia de seguridad o su código de recuperación, nadie podrá recuperar esos datos, tampoco el editor. Mantener seguros tu dispositivo y tu cuenta de Windows es responsabilidad tuya.

Antes de desinstalar: al desinstalar la app se elimina también la bóveda. Haz antes una copia de seguridad y desactiva la protección TPM si está activada.

Disponible en inglés, español, ucraniano, alemán, italiano y japonés.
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

Español:

```text
notas cifradas
bloc de notas sin conexión
cifrado
notas privadas
bóveda
notas seguras
intercambio seguro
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

Español:

```text
Sin conexión: sin cuenta, sin nube, sin sincronización, sin código de red
Un único archivo de bóveda cifrado en tu equipo, que por diseño solo abre tu contraseña maestra
Hasta 999 notas, búsqueda por título o contenido, siete etiquetas de colores
Envía una nota a un contacto como archivo .agasec cifrado y firmado
Copias de seguridad cifradas con una contraseña y un código de recuperación
Vinculación opcional al TPM 2.0 de este equipo
Bloqueo de la captura de pantalla mientras la bóveda está abierta, activado por defecto; se puede desactivar en Configuración
Bloqueo automático, y el texto copiado se borra del portapapeles a los 30 segundos
Borrado de pánico, tras dos confirmaciones
Inglés, español, ucraniano, alemán, italiano y japonés
```

### Short description

English:

```text
An offline encrypted notepad for Windows. Your notes stay in one encrypted file on your own computer: no account, no cloud, no network code. Send one note, encrypted and signed, to one contact, and keep backups protected by a recovery code.
```

Español:

```text
Un bloc de notas cifrado y sin conexión para Windows. Tus notas quedan en un único archivo cifrado en tu propio equipo: sin cuenta, sin nube y sin código de red. Envía una nota cifrada y firmada a un contacto y protege tus copias con un código de recuperación.
```

