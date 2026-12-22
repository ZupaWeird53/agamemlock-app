# Translation review — Українська

This file is the Українська interface and Store listing laid out for a reviewer:
below the marker, every catalogue key with the English beside it, then the
listing field by field. That part is generated from `src/i18n/uk.rs` and
`packaging/STORE_LISTING.md` and checked against them on every test run
(`release::the_translation_review_files_are_current`); these notes above it
are kept as written. `I18N-02` stays open until a native speaker has read it.

## Review

**2026-12-22, catalogue — two new keys, `lock_title_not_saved` and `lock_file_window_open`.** What the lock screen says when a lock saved the text being edited but could not use its new title (`BUG-35`), and when the vault locked with one of Windows' file windows still open (`SEC-03`). Machine-checked for meaning against the English; terminology from this catalogue; part of the native-speaker review (`I18N-02`).

**2026-12-21, catalogue — two new keys, `window_failed` and `core_destination_is_vault`.** The message box shown when the application's window cannot be created (`BUG-21`), and the refusal to save a backup or an exchange file over the vault in use (`BUG-22`). Machine-checked for meaning against the English; terminology from this catalogue; part of the native-speaker review (`I18N-02`).

**2026-12-15, catalogue and Store listing — screen-capture protection on by default (`N3`, owner's decision of that date).** A new vault now starts with screen-capture protection on, and it can be turned off in Settings; every text that said it was off by default now says so. Changed in the catalogue: `wiki_4_9_text` (the Features wiki's Screenshot prevention line). English: "Off by default; when on, captures leave this window out." → "On by default, can be turned off in Settings; left out of captures." Before: «Типово вимкнено; коли ввімкнено, вікна немає в знімках.» After: «Типово ввімкнено; вимикається в Налаштуваннях. Не в знімках.» «Не в знімках» keeps the fact under the row's own label («Захист від знімків»); «вікна немає в знімках» did not fit one row beside the new default and the Settings clause. Changed in the Store listing: the description's screen-capture bullet — now on by default, AgamemLock *asks* Windows to leave its window out (design wording, as the clipboard bullet already said it), and it can be turned off in Settings; the camera and remote-desktop / virtual-machine limits are kept word for word: «Блокування захоплення екрана, типово ввімкнене: … AgamemLock просить Windows не показувати його вікно на знімках і в записах екрана та під час демонстрації екрана. Вимкнути його можна в Налаштуваннях. …»; and the product feature: «Блокування захоплення екрана, поки сховище відкрите: типово ввімкнене, вимикається в Налаштуваннях». No other key changed. Fits measured (`window::tests::every_shipped_language_fits_every_slot`, every Wiki line one row in all six languages); the listing limits by `release::the_store_listing_fits_the_fields_it_is_pasted_into`. Machine-checked for meaning; part of the native-speaker review (`I18N-02`).

**2026-12-08, Store listing — two disclaimers in the description (`DIS-01`, owner's decision (a)).** A new paragraph after the "not audited" one: the app is free and provided without support or any obligation to update it, and the user is responsible for the lawfulness of encryption software where they are. The English is the approved wording of the 2026-12-07 terms (sections 8 and 12), word for word; the translation uses this listing's own words for the app and the author. Machine-checked for meaning; part of the native-speaker review (`I18N-02`).

**2026-12-08, catalogue — Get takes only `.agasec` (`IMP-01`).** The single-note `.agamemlock` import is gone, and with it 14 keys (the Import note window, its busy and wait lines, its status lines and two core messages). One new key, `status_get_vault_file`: the status line when a vault-format file is picked in Get. English: "This is a vault file, not an .agasec exchange file. To open a backup, use Restore vault." Translation: «Це файл сховища, а не файл обміну .agasec. Резервну копію відкриває «Відновити сховище».» `wiki_3_2_text` (the Features wiki's Get line) no longer names an `.agamemlock` note export: English "Opens an .agasec exchange file.", translation «Відкриває файл обміну .agasec.» Terms from this catalogue (`settings_restore`, `core_exchange_too_large`). Machine-checked for meaning; part of the native-speaker review (`I18N-02`).

**2026-12-08, catalogue — design, not outcome, in `wiki_3_1_text` (`CLM-02`).** The Features wiki's Send line said who alone can open an exchange file; like `about_5_text` on 2026-12-07, it now says what the file is encrypted for. English: "Writes the note to a file only one contact can open." → "Writes the note to a file encrypted for one contact." Before: «Записує нотатку у файл, який відкриє лише один контакт.» After: «Записує нотатку у файл, зашифрований для одного контакту.» Machine-checked for meaning; part of the native-speaker review (`I18N-02`).

**2026-12-07, catalogue — one new key, `selftest_failed`.** The message box a failed startup self-test now shows before the process exits (until then the window vanished without a word). Machine-checked for meaning against the English; terminology from this catalogue (vault, Microsoft Store); part of the native-speaker review.

**2026-12-07, catalogue — button names without "Secure" (owner's decision).** `send_title` ("Send Note"), `safety_secure_delete` ("Delete") and `leftovers_delete_all` ("Delete All") dropped the word for "securely"; each translation now uses this catalogue's own words for "send", "note" and "delete" (`send_button`, `delete_button`), so the same action has the same name everywhere. Fits measured; part of the native-speaker review.

**2026-12-07, catalogue — design, not outcome, in three strings.** On the same instructions, and against the new English: `about_5_text` says an `.agasec` note is encrypted for the contact's key alone (was: opened only with their key); `recovery_code_intro` says the backup is encrypted with its password and this code (was: opens only with them), keeping disclaimer 1's "not even the author"; `status_safety_deleted` says the safety copy was overwritten and deleted (was: securely deleted — on SSD/NVMe the overwrite cannot reach the drive's own older copies, as `CLM-01` already says for notes). Machine-checked for meaning; fits measured by the fit tests; part of the native-speaker review.

**2026-12-07, Store listing — honest claims, user responsibility and copyright only.** On the owner's instructions of that date (pre-release audit), and against the English: (1) sentences that stated who can open a vault, a backup or an `.agasec` file as an outcome now state it as design ("by design", "is encrypted for that contact alone", "is encrypted so that opening it needs both"), and "never connects to the internet" became "is built not to connect"; (2) every description gained the user-responsibility paragraph (the publisher has no access to notes, passwords or keys; a forgotten master password or a lost backup password or recovery code is unrecoverable by anyone, the publisher included; the device and the Windows account are the user's to keep secure), checked in every language by `release::every_description_states_the_users_responsibility`; (3) the copyright field is the copyright line only — the English Windows trademark legend was removed. "Publisher" is rendered as the word the Microsoft Store itself uses for the listing's publisher in this language. These sentences are machine-checked for meaning only and are part of the native-speaker review (`I18N-02`). The security and legal sentences are now checked against `packaging/PRIVACY.md` and the Microsoft Store Standard Application License Terms (`LIC-03`, decision (a)): the product's own end-user terms were withdrawn.

**2026-12-06, fidelity review against the English (outcome 9).** This pass is mandatory before the first submission; under decision `D8`, the native-speaker review follows after it.

Scope: every key in `src/i18n/uk.rs`, 625 strings and 3 plurals, and every field of the listing in `packaging/STORE_LISTING.md`. Each was checked against the English source, without relying on the earlier verdicts below, for:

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

Verdict: Security sentences are accurate. The recurring fault was the calque «(не)читабельний» in five error messages, including the owner's example, and clipped status lines (owner's example «Виправте доступ, повторіть.»). Both of the owner's examples are fixed and fit.

### Changed in the catalogue (2026-12-06)

| Key | Before | After | Why |
|---|---|---|---|
| `create_understand` | Я розумію. Я зберіг свій пароль. | Я розумію. Мій пароль збережено. | «Я зберіг» має лише чоловічий рід; безособова форма каже те саме для кожного користувача. |
| `recovery_code_intro` | Копія відкривається лише з її паролем і цим кодом. Втратите будь-що з двох — і ніхто її не відкриє, навіть ми. | Копія відкривається лише з її паролем і цим кодом. Втратите хоч одне з двох — і ніхто її не відкриє, навіть ми. | «будь-що з двох» — неприродний зворот; «хоч одне з двох» — звичайний. |
| `recovery_code_ack` | Я зберіг цей код відновлення в безпечному місці, окремо від файлу копії. | Код відновлення збережено в безпечному місці, окремо від файлу копії. | «Я зберіг» має лише чоловічий рід; безособова форма зберігає підтвердження. |
| `safety_to_open` | Щоб відкрити: «Відновити з копії» і виберіть цей файл. | Щоб відкрити: натисніть «Відновити з копії» й виберіть цей файл. | Була суміш назви кнопки й наказового способу («„Відновити з копії“ і виберіть»); тепер обидві дії — дієслова. |
| `tpm_not_second_factor` | Розблокування не вимагає нічого додатково: прив’язка обмежує, де відкривається сховище, вона не є другим фактором, і будь-яка програма цього облікового запису Windows може нею скористатися. | Розблокування не вимагає нічого додатково: прив’язка обмежує, де відкривається сховище, вона не є другим фактором, і будь-яка програма, запущена в цьому обліковому записі Windows, може нею скористатися. | «програма цього облікового запису» — неточно; англійське «running under this Windows account» — запущена в ньому. |
| `tag_names_instruction` | До {max} символів, без повторів; порожня назва — стандартна. | Кожна — до {max} символів, без повторів; порожня отримує стандартну назву. | Було «порожня назва — стандартна» (ніби порожня назва і є стандартна) і без «each»; англійське: кожна до {max}, порожня бере свою стандартну. |
| `status_malformed_file` | Це не читабельний файл AgamemLock: пошкоджений, неповний або іншого типу. | Не вдається прочитати як файл AgamemLock: пошкоджений, неповний або іншого типу. | Spec example: «не читабельний файл» is a calque. |
| `status_unchargeable` | У файл сховища не можна записати, спробу не враховано. Виправте доступ, повторіть. | Файл сховища не записується, тож спробу не враховано. Виправте доступ і повторіть. | Spec example: «Виправте доступ, повторіть.» is clipped; the first clause is also more natural. |
| `err_no_vault_open` | Жодне сховище не відкрите. | Жодного сховища не відкрито. | «Жодне сховище не відкрите» — неприродний порядок; звичайна форма — родовий відмінок. |
| `backup_error` | Помилка копіювання: {error} | Помилка резервного копіювання: {error} | «Помилка копіювання» можна сплутати з копіюванням у буфер; англійське — backup. |
| `recovery_code_copied` | Код скопійовано. Буфер обміну очиститься за 30 с. | Код відновлення скопійовано. Буфер обміну очиститься за 30 с. | Пропущено «відновлення». |
| `recovery_code_not_copied` | Не вдалося скопіювати код. Запишіть його. | Не вдалося скопіювати код. Натомість запишіть його. | Пропущено «instead» — «натомість». |
| `wiki_1_6_text` | «Вміст» читає кожну нотатку з кожною клавішею. | «Вміст» читає всі нотатки за кожного натискання клавіші. | «з кожною клавішею» — неприродно. |
| `wiki_2_2_text` | Відкриває нотатку для змін; одне «Зберегти» пише все. | Відкриває нотатку для змін; одне «Зберегти» записує назву й текст. | Було «пише все» — пропущено, що саме (назву й текст), і «пише» розмовне. |
| `wiki_2_5_text` | Перед виходом із нотатки: зберегти чи відкинути. | Перед виходом зі зміненої нотатки: зберегти чи відкинути? | Dropped 'edited' and that the app asks; the question mark carries 'asked'. |
| `wiki_3_1_text` | Пише нотатку у файл, який відкриє лише один контакт. | Записує нотатку у файл, який відкриє лише один контакт. | «Пише» — розмовне для запису у файл. |
| `wiki_3_3_text` | Ваш відкритий ключ; [Копіювати] копіює його. | Ваш відкритий ключ, щоб ним ділитися; [Копіювати] копіює його. | Пропущено «to share». |
| `wiki_4_8_text` | Заповненість, ID, дата створення; копіює шлях до теки. | Заповненість, ID сховища, дата створення; копіює шлях до теки. | Пропущено «vault» в «vault ID». |
| `wiki_6_title` | Рядок стану й завжди ввімкнене | Рядок стану й те, що діє завжди | «Рядок стану й завжди ввімкнене» — неграматичне поєднання. |
| `wait_until_disable_capture` | Зачекайте, доки завершиться дозвіл захоплення екрана. | Зачекайте, доки захоплення екрана буде дозволено. | «доки завершиться дозвіл захоплення» — неприродно. |
| `core_err_malformed` | Цей файл не є читабельним сховищем AgamemLock. Можливо, він пошкоджений, неповний або взагалі не є файлом AgamemLock. | Цей файл не вдається прочитати як сховище AgamemLock. Можливо, він пошкоджений, неповний або взагалі не є файлом AgamemLock. | «не є читабельним сховищем» — та сама калька, що в status_malformed_file. |
| `core_vault_file_bad_header` | файл формату сховища в теці сховища має нечитабельний заголовок | файл формату сховища в теці сховища має заголовок, який неможливо прочитати | «нечитабельний заголовок» — калька. |
| `about_3_text` | Argon2id (256 МіБ на спробу) і XChaCha20-Poly1305. Копії потрібні власний пароль і код відновлення; жоден не відкриває її сам. | Argon2id (256 МіБ на спробу) і XChaCha20-Poly1305. Резервній копії потрібні власний пароль і код відновлення; жоден із них не відкриває її сам. | «Копії потрібні» без «резервній» не впізнається як підмет речення. |
| `core_vault_destroyed` | Не записано: екстрене знищення вже знищило цю теку сховища. | Не записано: цю теку сховища знищено екстреним знищенням. | «екстрене знищення вже знищило» — тавтологія. |
| `core_copy_not_read_back` | {why}; копію за шляхом {path} не вдалося прочитати назад | {why}; копію за шляхом {path} не вдалося перечитати | «прочитати назад» — калька з read back. |
| `core_recovered_old_kept` | Перерване збереження відновлено. Старе сховище збережено як {name}. | Перерване збереження відновлено. Старе сховище залишено як {name}. | «збережено» плутається зі збереженням файлу; англ. kept = залишено. |
| `core_older_save_kept` | Знайдено старіше перерване збереження; збережено як {name}. | Знайдено старіше перерване збереження; його залишено як {name}. | Те саме: kept = залишено. |
| `core_unreadable_save_kept` | Нечитабельне перерване збереження збережено як {name}. | Перерване збереження, яке не вдається прочитати, залишено як {name}. | «Нечитабельне» — калька; kept = залишено. |
| `core_not_a_container` | файл сховища не є читабельним контейнером | файл сховища не вдається прочитати як контейнер | «не є читабельним контейнером» — калька. |
| `core_not_a_container_long` | Файл сховища пошкоджено: це не читабельне сховище AgamemLock. Відновіть його з резервної копії. | Файл сховища пошкоджено: його не вдається прочитати як сховище AgamemLock. Відновіть його з резервної копії. | «це не читабельне сховище» — калька, як у прикладі завдання. |
| `core_exchange_replay_window` | мітка часу поза межами вікна повторення ±7 днів | мітка часу повідомлення поза вікном захисту від повторення (±7 днів) | Пропущено «message»; «вікно повторення» не передає replay window. |

### Changed in the Store listing (2026-12-06)

| Field | Before | After | Why |
|---|---|---|---|
| Description | Скопійований текст не потрапляє в журнал буфера обміну й очищається через 30 секунд або під час блокування сховища. | AgamemLock просить Windows не додавати скопійований текст до журналу буфера обміну й очищає його через 30 секунд або під час блокування сховища. | Same correction as English. |
| Short description | …й захищайте копії кодом відновлення. | …й захищайте резервні копії кодом відновлення. | «копії» alone does not say 'backups'; in the short description there is no earlier context. |

### Changed in the catalogue (2026-12-07, owner's decisions)

Roman's decisions of 2026-12-07 (`WARN-01` (б), `WARN-02` (б), `CLM-01` (б), `I18N-04` (в) for the status line, disclaimers 1, 3 and 5). Every new or changed string was translated from the new English, checked for the same meaning and measured by the fit tests named above, and fits in full; nothing was shortened away.

| Key | Before | After | Why |
|---|---|---|---|
| `create_warning` | ⚠ Ваш пароль НЕМОЖЛИВО відновити. Запишіть його в безпечному місці. | ⚠ Ваш пароль НЕМОЖЛИВО відновити. Запишіть його в безпечному місці. Без нього ніхто, навіть автор, не відкриє сховище. | `WARN-02` (б): the English adds «Nobody, not even the author, can open the vault without it.» |
| `create_understand` | Я розумію. Мій пароль збережено. | Я розумію, що без головного пароля ніхто, навіть автор, не зможе відновити це сховище. | Disclaimer 1: the existing acknowledgement box now says «I understand that nobody, not even the author, can recover this vault without the master password.» (owner's choice of 2026-12-07: reword the box rather than add a second one, which the create screen has no room for). |
| `status_outdated_contacts` | ⚠ Ключі деяких контактів у старому форматі. Додайте їх знову: Ідентичність → Контакти. | ⚠ Деякі контакти мають застарілі ключі. Додайте їх знову: Ідентичність → Контакти. | `I18N-04` (в): the English was shortened so the full translation fits the status line, then re-translated. |
| `change_pw_warning` | ⚠ Новий пароль неможливо відновити. Запишіть його в безпечному місці. | ⚠ Новий пароль неможливо відновити. Запишіть його в безпечному місці. Без нього ніхто, навіть автор, не відкриє сховище. | `WARN-02` (б): the English adds «Nobody, not even the author, can open the vault without it.» |
| `recovery_code_intro` | Копія відкривається лише з її паролем і цим кодом. Втратите хоч одне з двох — і ніхто її не відкриє, навіть ми. | Копія відкривається лише з її паролем і цим кодом. Втратите хоч одне з двох — і ніхто її не відкриє, навіть автор. | `WARN-02` (б): «us» → «the author»; the terms name one individual author. |
| `backup_uninstall_warning` | — | Видалення AgamemLock видаляє сховище, тож воно не має бути єдиною копією даних, які не замінити: зберігайте резервну копію в іншому місці. | New key. `WARN-01` (б) and disclaimer 3, on the recovery-code step of *Back up vault* (owner's choice of 2026-12-07: `backup_intro` could not take it without moving its window). |
| `backup_created_notice` | Копію створено. Вона й старіші копії відкриваються кожна своїм паролем і кодом. | Копію створено. Вона й старіші відкриваються кожна своїм паролем і кодом. | `I18N-04` (в): the English was shortened so the full translation fits the status line, then re-translated. |
| `note_deleted_notice` | Нотатку видалено. На SSD/NVMe стирання гарантує лише шифрування диска (BitLocker). | Нотатку видалено. Старі копії нечитабельні лише на повністю зашифрованих SSD/NVMe. | `CLM-01` (б): no «guaranteed»; full-disk encryption keeps old copies unreadable rather than erasing them. «(BitLocker)» dropped by the owner's choice of 2026-12-07, so every language fits in full. «повністю зашифрованих» restores full-disk, which the earlier line dropped: the former slot conflict is closed. |
| `tpm_state_unreadable` | Сховище не читається, стан TPM невідомий, не вгадуємо: {error}. Заблокуйте й розблокуйте. | Сховище не читається; стан TPM невідомий, не вгадуємо: {error}. Заблокуйте й розблокуйте. | `I18N-04` (в): the English was shortened so the full translation fits the status line, then re-translated. |
| `send_outdated_key` | Не надіслано: старий формат ключа. Додайте контакт знову: Ідентичність → Контакти. | Не надіслано: ключ контакту застарів. Додайте контакт знову: Ідентичність → Контакти. | `I18N-04` (в): the English was shortened so the full translation fits the status line, then re-translated. |
| `wiki_3_note` | — | AgamemLock ніколи не надсилає файлів: їх передаєте й кожен контакт звіряєте ви. | New key. Disclaimer 5, in the Wiki's Exchange section as an unlabelled row (owner's choice of 2026-12-07; the section gap went from 3 to 2 px so the page keeps its sections). |
| `err_backup_job_out_status` | Інша операція ще триває. Дочекайтеся її завершення, тоді створіть копію. | Триває інша операція. Коли вона завершиться, створіть резервну копію. | `I18N-04` (в): the English «Another operation is still running. Wait for it to finish, then …» became «Another operation is running. When it finishes, …», so every language fits in full; re-translated. |
| `err_change_password_job_out_status` | Інша операція ще триває. Дочекайтеся її завершення, тоді змініть головний пароль. | Триває інша операція. Коли вона завершиться, змініть головний пароль. | As above. |
| `err_enable_tpm_job_out_status` | Інша операція ще триває. Дочекайтеся її завершення, тоді увімкніть захист TPM. | Триває інша операція. Коли вона завершиться, увімкніть захист TPM. | As above. |
| `err_disable_tpm_job_out_status` | Інша операція ще триває. Дочекайтеся її завершення, тоді вимкніть захист TPM. | Триває інша операція. Коли вона завершиться, вимкніть захист TPM. | As above. |
| `err_enable_capture_job_out_status` | Інша операція ще триває. Дочекайтеся її завершення й заблокуйте захоплення екрана. | Триває інша операція. Коли вона завершиться, заблокуйте захоплення екрана. | As above. |
| `err_disable_capture_job_out_status` | Інша операція ще триває. Дочекайтеся її завершення й дозвольте захоплення екрана. | Триває інша операція. Коли вона завершиться, дозвольте захоплення екрана. | As above. |

### Changed in the Store listing (2026-12-07)

| Field | Before | After | Why |
|---|---|---|---|
| Description | — | AgamemLock не проходив незалежного аудиту безпеки, і для жодного програмного забезпечення не можна гарантувати відсутність вразливостей. | Disclaimer 2: new paragraph after «What it is not», the English «AgamemLock has not undergone an independent security audit, and no software can be guaranteed free of vulnerabilities.» The same sentence is in the warranty section of the terms. |

### Slot conflicts (reported, not shortened)

None remain. The one listed on 2026-12-06, `note_deleted_notice`, is closed by `CLM-01` (б): the new line says full-disk and fits.

### Checked and kept

- `tpm_state_unreadable` «не вгадуємо», `send_outdated_key` «старий формат ключа», `restore_new_pw_intro` «Можна залишити старий», `wiki_4_9_text` «вікна немає в знімках»: the meaning is complete and kept after a check against the English. A rewrite was tried and did not fit; see the earlier native-speaker questions.

### Still for a native speaker (`I18N-02`, after the first submission)

- `note_deleted_notice` (conflict above).
- `status_malformed_file` «Не вдається прочитати як файл AgamemLock: …» has no subject; it fits only in this form.
- `core_vault_destroyed` «знищено екстреним знищенням»: the tautology is gone, but the product name «Екстрене знищення» forces a repeated root.
- `wiki_6_title` «Рядок стану й те, що діє завжди».
- `core_exchange_replay_window` «вікно захисту від повторення».

**2026-12-06, independent review.** A reviewer with no part in the
translation (a fresh agent) read every key and the listing against the
register and glossary in `src/i18n/uk.rs`, for correctness, natural
phrasing, glossary consistency, plural forms and placeholders, and for every
security or honest-claims sentence keeping the English meaning exactly. The
fixes were applied and the fit, completeness, placeholder and glyph tests run
again (`window::tests::every_shipped_language_fits_every_slot`,
`main_window::tests::every_status_message_fits_one_line`,
`note_list::tests::header_labels_paint_inside_their_buttons_in_every_state`,
`i18n::tests`): all pass.

Verdict: High quality: security sentences accurate apart from the items fixed below; the main real problem was the screen-capture term drifting from the glossary (in strings added by `REL-04`).

### Changed in the catalogue

Every string of this language changed in this review pass (against commit
`82529f91`, Part 2 of the release work), with the reason. Strings that grew
were measured by the fit tests.

| Key | Before | After | Why |
|---|---|---|---|
| `backup_created_notice` | Копію створено. Вона й старіші копії відкриваються власним паролем і кодом. | Копію створено. Вона й старіші копії відкриваються кожна своїм паролем і кодом. | "each" was dropped: it could read as one shared password and code |
| `err_enable_capture_job_out_status` | Інша операція ще триває. Дочекайтеся її завершення, тоді заблокуйте знімки екрана. | Інша операція ще триває. Дочекайтеся її завершення й заблокуйте захоплення екрана. | glossary term «захоплення екрана»; shortened to fit the status line |
| `err_disable_capture_job_out_status` | Інша операція ще триває. Дочекайтеся її завершення, тоді дозвольте знімки екрана. | Інша операція ще триває. Дочекайтеся її завершення й дозвольте захоплення екрана. | glossary term «захоплення екрана»; shortened to fit the status line |
| `status_malformed_file` | Нечитабельний файл AgamemLock: пошкоджений, неповний або іншого типу. | Це не читабельний файл AgamemLock: пошкоджений, неповний або іншого типу. | said it *is* an AgamemLock file, then "another kind" |
| `status_unchargeable` | У файл сховища не можна записати, тож спробу не враховано. Виправте доступ. | У файл сховища не можна записати, спробу не враховано. Виправте доступ, повторіть. | "retry" was dropped; shortened to fit the status line |
| `id_contact_name_hint` | Ім’я контакту… | Ім’я контакту (a–z, A–Z, 0–9) | `I18N-03`: the hint names the characters the field accepts |
| `verify_instruction` | Такий самий, як у «Моя ідентичність» {name}? Звірте телефоном або особисто. | Такий самий, як у «Моїй ідентичності» {name}? Звірте телефоном або особисто. | the quoted name after «як у» must be declined |
| `wiki_1_4_label` | [Редагувати] / [Зберегти] | [Редаг.] / [Збер.] | shows the header buttons as they are painted (`help_names_the_header_buttons_as_they_are_painted`) |
| `wiki_5_1_text` | 12+ з A-Z, a-z, 0-9 і символом або 20+ будь-яких. | 12+ з A-Z, a-z, 0-9 і спецсимволом або 20+ будь-яких. | «символ» is any character; the rule is a special character |
| `note_edit` | Редагувати | Редаг. | 3.5: the full word overflowed the 40 px button (38 px of label); short form with a period |
| `note_save` | — | Збер. | 3.5: new key for the header `[Save]`; short form where the full word overflows |
| `settings_enable_capture` | Блокувати знімки екрана | Блокувати захоплення екрана | glossary: «знімки екрана» narrowed screen capture to screenshots |
| `settings_disable_capture` | Дозволити знімки екрана | Дозволити захоплення екрана | glossary term |
| `enable_capture_title` | Блокувати знімки екрана | Блокувати захоплення екрана | glossary term |
| `disable_capture_title` | Дозволити знімки екрана | Дозволити захоплення екрана | glossary term |
| `capture_limits` | Це не зупинить камеру чи телефон, спрямовані на екран. Деякі системи відмовляють \u{2014} віддалений робочий стіл, деякі віртуальні машини й драйвери; тоді про це скаже рядок стану. | Це не зупинить камеру чи телефон, спрямовані на екран. Деякі системи цього не підтримують \u{2014} віддалений робочий стіл, деякі віртуальні машини й драйвери; тоді про це скаже рядок стану. | «відмовляють» needs an object |
| `capture_enter_enable` | Введіть головний пароль, щоб блокувати знімки екрана: | Введіть головний пароль, щоб блокувати захоплення екрана: | glossary term |
| `capture_on_state` | Увімкнено \u{2014} вікно приховане від знімків екрана | Увімкнено \u{2014} вікно приховане від захоплення екрана | glossary term |
| `capture_allowing` | Дозвіл знімків екрана дає змогу знімкам, записам і демонстрації екрана показувати це вікно разом із нотатками. | Якщо дозволити захоплення екрана, знімки, записи й демонстрація екрана показуватимуть це вікно разом із нотатками. | glossary term, natural word order |
| `capture_enter_disable` | Введіть головний пароль, щоб дозволити знімки екрана: | Введіть головний пароль, щоб дозволити захоплення екрана: | glossary term |
| `capture_state_on` | Знімки екрана заблоковано, поки це сховище відкрите. | Захоплення екрана заблоковано, поки це сховище відкрите. | glossary term |
| `capture_state_off` | Знімки екрана дозволено. | Захоплення екрана дозволено. | glossary term |
| `wait_until_enable_capture` | Зачекайте, доки завершиться блокування знімків екрана. | Зачекайте, доки завершиться блокування захоплення екрана. | glossary term |
| `wait_until_disable_capture` | Зачекайте, доки завершиться дозвіл знімків екрана. | Зачекайте, доки завершиться дозвіл захоплення екрана. | glossary term |
| `core_pw_repeated` | Жоден символ не тричі поспіль (aaa, 111) | Жодного символу тричі поспіль (aaa, 111) | «Жоден символ не тричі поспіль» was a broken ellipsis |
| `core_pw_rule_repeat` | Жоден символ не тричі поспіль | Жодного символу тричі поспіль | same |

### Changed in the Store listing

- Short description and feature 4: "one note to one contact" had become «нотатки контакту» → «одну нотатку одному контакту»; the awkward «захищено» removed.
- «Захист TPM» → lower case in prose.
- Keywords: generic «блокнот», «офлайн», «сховище» → «офлайн-блокнот», «сховище нотаток»; «безпечний обмін» added.

### Suggested and not applied

- Gender-neutral rewrites of create_understand and recovery_code_ack, recovery_code_intro, backup_intro («однаково»), leftovers_restore, core_not_a_note_export, send_no_contacts, send_not_verified_warning, safety_to_open, wiki_2_2_text/wiki_3_1_text («записує»), wiki_1_6_text, backup_error: phrasing only; left for the native reviewer.

### For a native speaker

- `note_edit` «Редаг.» and `note_save` «Збер.»: both follow the rules of графічні скорочення (cut after a consonant, before a vowel). The owner's example «Зберег.» was not used: it measures 38.5 px hovered against 38 px of room, and it cuts inside the cluster «гт».
- `note_deleted_notice` «шифрування диска» — clearly full-disk?
- `tpm_state_unreadable` «не вгадуємо» colloquial — «не припускаємо»?
- `core_exchange_replay_window` «вікна повторення» is not established terminology.
- `tag_names_instruction`, `status_outdated_contacts` («їх» keys or contacts?), `wiki_1_1_text` («при 999»), `about_3_text` («жоден» / «жодне з них»), «читабельний».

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

From `src/i18n/en.rs` and `src/i18n/uk.rs`, in catalogue order. A plural lists each form the language uses (one, few, many, other) on a line of its own.

| Key | English | Українська |
|---|---|---|
| `lock_password_hint` | Password | Пароль |
| `lock_open_vault` | Open vault | Відкрити сховище |
| `lock_verifying_notice` | Verifying this build's cryptography before anything is opened. | Перевіряємо криптографію цієї збірки, перш ніж щось відкрити. |
| `lock_verifying_button` | Verifying cryptography… | Перевірка криптографії… |
| `lock_restore_from_backup` | Restore from Backup | Відновити з копії |
| `lock_create_new_vault` | Create New Vault | Створити нове сховище |
| `lock_enter_password` | Enter password | Введіть пароль |
| `lock_vault_not_found` | Vault not found: {error} | Сховище не знайдено: {error} |
| `lock_quit` | Quit | Вийти |
| `locking_title` | Locking… | Блокування… |
| `locking_detail` | Waiting for an operation on the vault to finish. The vault locks as soon as it has. | Очікуємо завершення операції зі сховищем. Сховище заблокується, щойно вона завершиться. |
| `replace_title` | Replace existing vault | Замінити наявне сховище |
| `replace_exists` | ⚠ A vault already exists. | ⚠ Сховище вже існує. |
| `replace_body` | Creating a new vault will REPLACE the current vault. The old vault will be overwritten with zeros and deleted. | Створення нового сховища ЗАМІНИТЬ поточне. Старе сховище буде перезаписано нулями й видалено. |
| `replace_back_up_first` | Back it up first if you still need its contents. | Спершу створіть його резервну копію, якщо вміст іще потрібен. |
| `replace_type_word` | Type {word} to proceed: | Введіть {word}, щоб продовжити: |
| `replace_delete_and_create` | Delete and Create New | Видалити й створити нове |
| `replace_could_not_remove` | Could not remove vault: {error} | Не вдалося видалити сховище: {error} |
| `replace_no_vault_folder` | vault directory not found | теку сховища не знайдено |
| `replace_overwrite_failed` | secure overwrite failed: {error} | надійний перезапис не вдався: {error} |
| `create_heading` | New vault | Нове сховище |
| `create_name_hint` | Vault name (a–z, A–Z, 0–9, hyphen) | Назва (a–z, A–Z, 0–9, дефіс) |
| `create_password_hint` | New password | Новий пароль |
| `create_confirm_hint` | Confirm password | Підтвердіть пароль |
| `create_warning` | ⚠ Your password CANNOT be recovered. Write it down in a safe place. Nobody can open the vault without it. | ⚠ Ваш пароль НЕМОЖЛИВО відновити. Запишіть його в безпечному місці. Без нього ніхто не відкриє сховище. |
| `create_understand` | I understand that nobody can recover this vault without the master password. | Я розумію, що без головного пароля ніхто не зможе відновити це сховище. |
| `create_vault_button` | Create vault | Створити сховище |
| `create_back_to_sign_in` | ← Back to sign in | ← Назад до входу |
| `create_name_required` | Vault name is required | Потрібна назва сховища |
| `create_name_invalid` | Vault name: a–z, A–Z, 0–9, hyphen only (max 20 chars) | Назва: лише a–z, A–Z, 0–9, дефіс (до 20 символів) |
| `create_mismatch` | Passwords do not match | Паролі не збігаються |
| `create_exists` | Vault already exists. Unlock it with your password. | Сховище вже існує. Розблокуйте його своїм паролем. |
| `create_failed` | Failed to create vault: {error} | Не вдалося створити сховище: {error} |
| `status_vault_created` | Vault created | Сховище створено |
| `status_outdated_contacts` | ⚠ Some contacts have outdated keys. Re-add them in Identity → Contacts. | ⚠ Деякі контакти мають застарілі ключі. Додайте їх знову: Ідентичність → Контакти. |
| `status_cannot_open_file` | Cannot open file: {error} | Не вдається відкрити файл: {error} |
| `status_identity_first` | Set up an identity first to open .agasec files. | Щоб відкривати файли .agasec, спершу налаштуйте ідентичність. |
| `busy_opening` | Opening… | Відкриття… |
| `busy_creating` | Creating… | Створення… |
| `busy_restoring` | Restoring… | Відновлення… |
| `busy_encrypting` | Encrypting… | Шифрування… |
| `busy_changing` | Changing… | Зміна… |
| `busy_enabling` | Enabling… | Увімкнення… |
| `busy_disabling` | Disabling… | Вимкнення… |
| `password_recommendation` | Recommended: a passphrase of 16+ characters you can remember. | Рекомендовано: парольна фраза з 16+ символів, яку ви запам’ятаєте. |
| `settings_title` | Settings | Налаштування |
| `delete_leftovers_label` | Delete leftover files | Видалити залишкові файли |
| `wipe_name` | Wipe | Знищити |
| `delete_confirm_label` | Yes, I understand — this vault will be permanently deleted and cannot be recovered. | Так, я розумію: це сховище буде видалено назавжди, і його неможливо відновити. |
| `change_password_title` | Change Master Password | Зміна головного пароля |
| `change_pw_warning` | ⚠ The new password cannot be recovered. Write it down somewhere safe. Nobody can open the vault without it. | ⚠ Новий пароль неможливо відновити. Запишіть його в безпечному місці. Без нього ніхто не відкриє сховище. |
| `new_note_empty_title` | Enter a title first. | Спершу введіть назву. |
| `wipe_title` | ⚠ Panic Wipe | ⚠ Екстрене знищення |
| `wipe_final_title` | ⚠ Final Confirmation | ⚠ Остаточне підтвердження |
| `tag_names_title` | Tag Names | Назви міток |
| `restore_password_title` | Restoring vault | Відновлення сховища |
| `restore_empty_password` | Enter the backup's password first. | Спершу введіть пароль резервної копії. |
| `restore_safety_note` |    A safety backup will be created automatically. |    Страхову копію буде створено автоматично. |
| `restore_new_password_title` | Set new vault password | Новий пароль сховища |
| `restore_new_pw_intro` | Set the password this device opens the vault with. Reusing the old one is fine. | Задайте пароль сховища на цьому пристрої. Можна залишити старий. |
| `restore_new_pw_warning` | ⚠  This password cannot be recovered. Write it down. | ⚠  Цей пароль неможливо відновити. Запишіть його. |
| `restore_understand` | I understand that nobody can recover this password. | Я розумію, що ніхто не зможе відновити цей пароль. |
| `backup_password_title` | Back up vault | Резервна копія сховища |
| `backup_intro` | A backup opens on any computer, so it has no hardware protection: someone with a copy still needs its own password and the recovery code shown next. Reusing your master password is allowed, but anyone who learns it could open your vault as well. | Резервна копія відкривається на будь-якому комп’ютері, тож апаратного захисту не має: тому, хто має копію, потрібні її власний пароль і код відновлення, показаний далі. Можна використати головний пароль, але тоді кожен, хто його дізнається, зможе відкрити й ваше сховище. |
| `backup_warning` | ⚠  This password cannot be recovered. Write it down. | ⚠  Цей пароль неможливо відновити. Запишіть його. |
| `backup_continue_label` | Choose location… | Вибрати місце… |
| `recovery_code_title` | Backup recovery code | Код відновлення копії |
| `recovery_code_intro` | The backup is encrypted with its password and this code. Lose either and nobody can open it. | Копію зашифровано її паролем і цим кодом. Втратите хоч одне з двох — і ніхто її не відкриє. |
| `backup_uninstall_warning` | Uninstalling AgamemLock deletes the vault, so the vault should not be the only copy of data you cannot replace: keep a backup somewhere else. | Видалення AgamemLock видаляє сховище, тож воно не має бути єдиною копією даних, які не замінити: зберігайте резервну копію в іншому місці. |
| `recovery_code_keep_apart` | Keep the code away from the backup file: stored together, the code protects nothing. | Зберігайте код окремо від файлу копії: разом із ним код нічого не захищає. |
| `recovery_code_ack` | I have saved this recovery code somewhere safe, away from the backup file. | Код відновлення збережено в безпечному місці, окремо від файлу копії. |
| `recovery_code_copy_label` | Copy | Копіювати |
| `create_backup_label` | Create backup | Створити копію |
| `safety_copy_title` | Safety copy | Страхова копія |
| `copy_path_label` | Copy path | Копіювати шлях |
| `enable_tpm_title` | Enable TPM Protection | Увімкнення захисту TPM |
| `disable_tpm_title` | Disable TPM Protection | Вимкнення захисту TPM |
| `tpm_unrecoverable_warning` | ⚠  Disable TPM before moving this vault to a different machine, reinstalling Windows or uninstalling. If the TPM key is lost, the vault cannot be recovered. | ⚠  Вимкніть TPM, перш ніж перенести сховище на інший комп’ютер, перевстановити Windows або видалити програму. Якщо ключ TPM втрачено, сховище неможливо відновити. |
| `promote_save_title` | Replace the vault? | Замінити сховище? |
| `promote_save_live_shut` | The vault file now in place does not open with the password you typed. | Наявний файл сховища не відкривається введеним паролем. |
| `promote_save_other_opens` | A file left beside it by a save that was interrupted does open with it. | Файл, який поруч залишило перерване збереження, ним відкривається. |
| `promote_save_what_happens` | Continuing puts that file in place as your vault. | Якщо продовжити, цей файл стане вашим сховищем. |
| `promote_save_kept` | The vault now in place is not deleted. It is kept in the same folder as vault-safety-<date-time>.agamemlock, and Restore from Backup (Ctrl+Shift+R) opens it with the password it already had. | Наявне сховище не видаляється. Воно зберігається в тій самій теці як vault-safety-<дата-час>.agamemlock, і «Відновити з копії» (Ctrl+Shift+R) відкриває його паролем, який воно вже мало. |
| `promote_save_way_out` | If you did not expect this, choose Cancel. Nothing is changed and you can try another password. | Якщо ви цього не очікували, натисніть «Скасувати». Нічого не зміниться, і ви зможете спробувати інший пароль. |
| `promote_save_confirm` | Replace the vault | Замінити сховище |
| `promote_save_cancel` | Cancel | Скасувати |
| `strength_very_weak` | Very weak | Дуже слабкий |
| `strength_weak` | Weak | Слабкий |
| `strength_fair` | Fair | Прийнятний |
| `strength_good` | Good | Добрий |
| `strength_strong` | Strong | Надійний |
| `strength_too_short` | Too short | Закороткий |
| `strength_medium` | Medium | Середній |
| `settings_autolock` | Auto-lock timeout: | Автоблокування: |
| `common_save` | Save | Зберегти |
| `settings_master_password` | Master Password | Головний пароль |
| `settings_tpm` | TPM Protection | Захист TPM |
| `settings_disable_tpm` | Disable TPM | Вимкнути TPM |
| `settings_enable_tpm` | Enable TPM | Увімкнути TPM |
| `settings_no_tpm` | TPM 2.0 not detected on this machine. | На цьому комп’ютері не виявлено TPM 2.0. |
| `settings_tag_names` | Tag Names | Назви міток |
| `settings_language` | Language: | Мова: |
| `language_hover` | Interface language | Мова інтерфейсу |
| `settings_backup` | Backup vault | Резервна копія |
| `settings_restore` | Restore vault | Відновити сховище |
| `leftovers_none` | Leftover vault files: none beside your vault. | Залишкові файли: поруч зі сховищем їх немає. |
| `leftovers_restore` | Complete copies open with Restore. | Повні копії відкриваються через Відновлення. |
| `leftovers_delete_all` | Delete All | Видалити все |
| `chpw_current` | Current password: | Поточний пароль: |
| `chpw_current_hint` | Current password… | Поточний пароль… |
| `common_new_password` | New password: | Новий пароль: |
| `common_new_password_hint` | New password… | Новий пароль… |
| `chpw_confirm` | Confirm new password: | Підтвердіть новий пароль: |
| `chpw_confirm_hint` | Confirm new password… | Підтвердіть новий пароль… |
| `chpw_button` | Change Password | Змінити пароль |
| `delete_title` | Confirmation | Підтвердження |
| `delete_question` | Delete permanently? | Видалити назавжди? |
| `delete_cannot_undo` | This action cannot be undone. | Цю дію неможливо скасувати. |
| `delete_button` | Delete | Видалити |
| `unsaved_title` | Unsaved Changes | Незбережені зміни |
| `unsaved_question` | Save this note before switching? | Зберегти цю нотатку перед переходом? |
| `unsaved_detail` | This note has changes that are not in the vault yet. | У нотатці є зміни, яких ще немає в сховищі. |
| `unsaved_discard` | Discard | Відкинути |
| `new_note_title` | New note | Нова нотатка |
| `new_note_hint` | Title… | Назва… |
| `new_note_create` | Create | Створити |
| `wipe_destroys` | This will permanently destroy the vault. | Це назавжди знищить сховище. |
| `wipe_what` | Every vault file in the vault folder is destroyed and deleted, whatever its name: the vault, its safety copies, partly written files, and backups saved there. Each is overwritten three times — a very large file, in the part that unlocks it. Other files in the folder are left alone. This cannot be undone: your notes will be gone forever. | Кожен файл сховища в теці сховища знищується й видаляється, хоч би як він називався: сховище, його страхові копії, недописані файли й збережені там резервні копії. Кожен перезаписується тричі (дуже великий — у частині, що його відмикає). Інші файли в теці лишаються недоторканими. Це неможливо скасувати: ваші нотатки зникнуть назавжди. |
| `wipe_not_copies` | ⚠  Copies you saved elsewhere — another folder, a USB stick, cloud storage — are NOT reached. | ⚠  Копії, збережені деінде (інша тека, USB-накопичувач, хмара), НЕ знищуються. |
| `wipe_forever` | Wipe Forever | Знищити назавжди |
| `wipe_sure` | Are you absolutely sure? | Ви абсолютно впевнені? |
| `wipe_all_notes` | This will permanently destroy ALL notes in this vault. | Це назавжди знищить УСІ нотатки цього сховища. |
| `wipe_cannot_undo` | This action CANNOT be undone. | Цю дію НЕМОЖЛИВО скасувати. |
| `wipe_permanently` | ⚠ Permanently Wipe | ⚠ Знищити назавжди |
| `name_title` | Name your vault | Назвіть сховище |
| `name_without` | Your vault was created without a name. | Ваше сховище створено без назви. |
| `name_give` | Give it a name (a–z, A–Z, 0–9, hyphen, max 20 chars): | Дайте йому назву (a–z, A–Z, 0–9, дефіс, до 20 символів): |
| `name_hint` | Vault name… | Назва сховища… |
| `name_save` | Save name | Зберегти назву |
| `name_skip` | Skip | Пропустити |
| `restore_replaces` | ⚠  This will REPLACE your current vault. | ⚠  Це ЗАМІНИТЬ ваше поточне сховище. |
| `common_backup_password` | Backup password: | Пароль копії: |
| `common_backup_password_hint` | Backup password… | Пароль копії… |
| `restore_code` | Recovery code: | Код відновлення: |
| `restore_code_hint` | Recovery code… | Код відновлення… |
| `restore_button` | Restore | Відновити |
| `common_confirm_password` | Confirm password: | Підтвердіть пароль: |
| `common_confirm_password_hint` | Confirm password… | Підтвердіть пароль… |
| `safety_kept_here` | The vault you replaced was kept here: | Замінене сховище збережено тут: |
| `safety_complete` | ⚠  It is a complete encrypted vault, openable with the old password — including one you have just changed away from. | ⚠  Це повне зашифроване сховище, яке відкривається старим паролем — зокрема тим, який ви щойно змінили. |
| `safety_keep_until` | Keep it until you have confirmed the restored vault opens and holds what you expect, then delete it. | Зберігайте його, доки не переконаєтеся, що відновлене сховище відкривається й містить очікуване, а тоді видаліть. |
| `safety_to_open` | To open one: Restore from Backup and pick this file. | Щоб відкрити: натисніть «Відновити з копії» й виберіть цей файл. |
| `safety_secure_delete` | Delete | Видалити |
| `safety_keep` | Keep | Залишити |
| `tpm_binds` | TPM Protection binds this vault to this computer's TPM security chip. | Захист TPM прив’язує це сховище до чипа безпеки TPM цього комп’ютера. |
| `tpm_must_disable` | ⚠  You MUST disable TPM Protection before moving this vault to another computer. If you do not, you will be locked out permanently. | ⚠  Ви ОБОВ’ЯЗКОВО маєте вимкнути захист TPM, перш ніж переносити сховище на інший комп’ютер. Інакше доступ буде втрачено назавжди. |
| `tpm_cleared` | ⚠  If the TPM chip is cleared or replaced, the vault cannot be recovered by any means. | ⚠  Якщо чип TPM очищено або замінено, сховище неможливо відновити жодним способом. |
| `tpm_backup_first` | ⚠  Make a backup BEFORE you enable this. It is the only way back if the chip is lost or enabling is interrupted. | ⚠  Створіть резервну копію ДО увімкнення. Це єдиний шлях назад, якщо чип втрачено або увімкнення перервано. |
| `tpm_account` | The TPM key is tied to your Windows account and to this chip. It does NOT survive reinstalling Windows or moving to a new Windows account. Disable TPM Protection before either. | Ключ TPM прив’язаний до вашого облікового запису Windows і цього чипа. Він НЕ переживе перевстановлення Windows чи перехід на новий обліковий запис. Перед цим вимкніть захист TPM. |
| `tpm_not_second_factor` | Unlocking asks for nothing extra: the binding limits where the vault opens, it is not a second factor, and any program running under this Windows account can use it. | Розблокування не вимагає нічого додатково: прив’язка обмежує, де відкривається сховище, вона не є другим фактором, і будь-яка програма, запущена в цьому обліковому записі Windows, може нею скористатися. |
| `tpm_backups_unaffected` | Backups are not affected: every backup is re-encrypted under its own password and its own recovery code, and opens on any computer. | Резервні копії це не зачіпає: кожна копія повторно шифрується власним паролем і власним кодом відновлення й відкривається на будь-якому комп’ютері. |
| `tpm_enter_enable` | Enter master password to enable: | Введіть головний пароль, щоб увімкнути: |
| `common_master_password_hint` | Master password… | Головний пароль… |
| `tpm_enabled_state` | Enabled — hardware-bound to this device | Увімкнено — апаратно прив’язано до цього пристрою |
| `tpm_disabling_allows` | Disabling TPM Protection allows this vault to be opened on any machine with the correct master password. | Вимкнення захисту TPM дає змогу відкрити сховище на будь-якому комп’ютері з правильним головним паролем. |
| `tpm_always` | Always do this before transferring the vault to a new laptop. | Завжди робіть це перед перенесенням сховища на новий ноутбук. |
| `tpm_enter_disable` | Enter master password to disable: | Введіть головний пароль, щоб вимкнути: |
| `save_failed_title` | Save Failed | Збереження не вдалося |
| `save_failed_could_not` | Could not save unsaved changes. | Не вдалося зберегти незбережені зміни. |
| `save_failed_lock_anyway` | Lock anyway? Unsaved changes will be lost. | Однаково заблокувати? Незбережені зміни зникнуть. |
| `save_failed_lock_button` | Lock Anyway | Однаково заблокувати |
| `common_cancel` | Cancel | Скасувати |
| `wait_seconds` | Wait {s} s… | Зачекайте {s} с… |
| `wait_minutes` | Wait {m} min… | Зачекайте {m} хв… |
| `wait_hours` | Wait {h} h {m} min… | Зачекайте {h} год {m} хв… |
| `lockout_remaining` | *one:* {n} attempt remaining before 8-hour lockout.<br>*other:* {n} attempts remaining before 8-hour lockout. | *one:* Залишилася {n} спроба до 8-годинного блокування.<br>*few:* Залишилося {n} спроби до 8-годинного блокування.<br>*many:* Залишилося {n} спроб до 8-годинного блокування. |
| `password_hint` | Either {short} characters with an uppercase letter, a lowercase letter, a digit and a special character, or {long} characters with none of those. ASCII only. | Або {short} символів з великою літерою, малою літерою, цифрою й спецсимволом, або {long} символів без жодної з цих вимог. Лише ASCII. |
| `autolock_off` | off | вимк. |
| `autolock_hours` | {h} h | {h} год |
| `autolock_minutes` | {m} min | {m} хв |
| `leftovers_found` | *one:* Leftover vault files: {n} file found.<br>*other:* Leftover vault files: {n} files found. | *one:* Залишкові файли сховища: знайдено {n} файл.<br>*few:* Залишкові файли сховища: знайдено {n} файли.<br>*many:* Залишкові файли сховища: знайдено {n} файлів. |
| `status_leftovers_deleted` | *one:* {n} leftover file deleted.<br>*other:* {n} leftover files deleted. | *one:* Видалено {n} залишковий файл.<br>*few:* Видалено {n} залишкові файли.<br>*many:* Видалено {n} залишкових файлів. |
| `new_note_label` | Note title (max {max} characters): | Назва нотатки (до {max} символів): |
| `wipe_type_word` | Type {word} to confirm: | Введіть {word} для підтвердження: |
| `tag_names_instruction` | Up to {max} characters each, no two the same; an empty one uses its default. | Кожна — до {max} символів, без повторів; порожня отримує стандартну назву. |
| `restore_vault_in_file` | Vault in file: {name} | Сховище у файлі: {name} |
| `restore_file_date` | File date: {date} | Дата файлу: {date} |
| `restore_backup_opened` | ✓ Backup opened. Vault: {name} | ✓ Копію відкрито. Сховище: {name} |
| `code_last_character` | The last character is {name}. It is part of the code. | Останній символ — {name}. Він є частиною коду. |
| `symbol_asterisk` | asterisk | зірочка |
| `symbol_tilde` | tilde | тильда |
| `symbol_dollar` | dollar sign | знак долара |
| `symbol_equals` | equals sign | знак рівності |
| `symbol_letter_u` | the letter U | літера U |
| `section_add_label` | + Tag | + Мітка |
| `err_restore_from_live_vault` | That file is your current vault, not a backup. Choose a backup file to restore from. | Це ваше поточне сховище, а не копія. Виберіть для відновлення файл резервної копії. |
| `err_backup_job_out` | another operation is still running. Wait for it to finish, then start the backup again. | інша операція ще триває. Дочекайтеся її завершення й почніть резервне копіювання знову. |
| `backup_created_notice` | Backup created. It and older ones each open with their own password and code. | Копію створено. Вона й старіші відкриваються кожна своїм паролем і кодом. |
| `err_backup_job_out_status` | Another operation is running. When it finishes, back the vault up. | Триває інша операція. Коли вона завершиться, створіть резервну копію. |
| `err_change_password_job_out_status` | Another operation is running. When it finishes, change the master password. | Триває інша операція. Коли вона завершиться, змініть головний пароль. |
| `err_enable_tpm_job_out_status` | Another operation is running. When it finishes, turn TPM protection on. | Триває інша операція. Коли вона завершиться, увімкніть захист TPM. |
| `err_disable_tpm_job_out_status` | Another operation is running. When it finishes, turn TPM protection off. | Триває інша операція. Коли вона завершиться, вимкніть захист TPM. |
| `err_enable_capture_job_out_status` | Another operation is running. When it finishes, block screen capture. | Триває інша операція. Коли вона завершиться, заблокуйте захоплення екрана. |
| `err_disable_capture_job_out_status` | Another operation is running. When it finishes, allow screen capture. | Триває інша операція. Коли вона завершиться, дозвольте захоплення екрана. |
| `note_deleted_notice` | Note deleted. On SSD/NVMe, only full-disk encryption keeps old copies unreadable. | Нотатку видалено. Старі копії нечитабельні лише на повністю зашифрованих SSD/NVMe. |
| `status_legacy_file` | This file was made by an older AgamemLock version and cannot be opened. | Цей файл створено старішою версією AgamemLock, його неможливо відкрити. |
| `status_malformed_file` | Not a readable AgamemLock file: damaged, incomplete, or another kind of file. | Не вдається прочитати як файл AgamemLock: пошкоджений, неповний або іншого типу. |
| `status_get_vault_file` | This is a vault file, not an .agasec exchange file. To open a backup, use Restore vault. | Це файл сховища, а не файл обміну .agasec. Резервну копію відкриває «Відновити сховище». |
| `vault_folder_copied` | Vault folder path copied. | Шлях до теки сховища скопійовано. |
| `tag_change_or_remove` | Change or remove the tag | Змінити або прибрати мітку |
| `tag_add` | Add a tag | Додати мітку |
| `tag_none` | No tag | Без мітки |
| `undo_tooltip` | Undo (Ctrl+Z) | Скасувати (Ctrl+Z) |
| `redo_tooltip` | Redo (Ctrl+Y) | Повторити (Ctrl+Y) |
| `topbar_exchange` | Exchange | Обмін |
| `exchange_send` | Send | Надіслати |
| `exchange_get` | Get | Отримати |
| `exchange_my_identity` | My Identity | Моя ідентичність |
| `exchange_contacts` | Contacts | Контакти |
| `exchange_add_contact` | Add Contact | Додати контакт |
| `save_session_incomplete` | Save failed: the vault session is incomplete. Lock, unlock and retry. | Збереження не вдалося: сеанс сховища неповний. Заблокуйте, розблокуйте й повторіть. |
| `status_saved` | Saved | Збережено |
| `status_tag_names_saved` | Tag names saved. | Назви міток збережено. |
| `status_unsaved_before_backup` | Unsaved changes: save with Ctrl+S first, or the backup will not include them. | Є незбережені зміни: спершу збережіть їх (Ctrl+S), інакше копія їх не міститиме. |
| `status_unsaved_before_send` | Unsaved changes: save with Ctrl+S first, or the file will not include them. | Є незбережені зміни: спершу збережіть їх (Ctrl+S), інакше файл їх не міститиме. |
| `status_unsaved_before_restore` | Unsaved changes: save with Ctrl+S first, or the restore will discard them. | Є незбережені зміни: спершу збережіть їх (Ctrl+S), інакше відновлення їх відкине. |
| `common_passwords_mismatch` | Passwords do not match. | Паролі не збігаються. |
| `restore_done_enter_new` | Vault restored. Enter your new password. | Сховище відновлено. Введіть новий пароль. |
| `vault_file_filter` | AgamemLock vault | Сховище AgamemLock |
| `err_no_vault_open` | No vault is open. | Жодного сховища не відкрито. |
| `err_no_identity` | The open vault has no identity. | Відкрите сховище не має ідентичності. |
| `common_unknown` | Unknown | Невідомо |
| `chpw_must_differ` | New password must differ from the current password. | Новий пароль має відрізнятися від поточного. |
| `tpm_state_on` | TPM Protection is on: this vault is bound to this PC. | Захист TPM увімкнено: це сховище прив’язане до цього ПК. |
| `tpm_state_off` | TPM Protection is off: this vault is not bound to this PC. | Захист TPM вимкнено: це сховище не прив’язане до цього ПК. |
| `status_password_changed` | Password changed. | Пароль змінено. |
| `chpw_wrong_current` | Wrong current password. | Неправильний поточний пароль. |
| `status_no_identity_found` | No identity found. Open the Identity dialog to generate one. | Ідентичність не знайдено. Відкрийте вікно «Ідентичність», щоб створити її. |
| `note_name_exists` | A note with this name already exists. | Нотатка з такою назвою вже існує. |
| `status_note_created` | Note created | Нотатку створено |
| `common_password_empty` | Password cannot be empty. | Пароль не може бути порожнім. |
| `status_settings_saved` | Settings saved. | Налаштування збережено. |
| `name_empty` | Name must not be empty | Назва не може бути порожньою |
| `name_invalid` | Use a–z, A–Z, 0–9 or hyphen, max 20 chars. | Лише a–z, A–Z, 0–9 або дефіс, до 20 символів. |
| `status_unsaved_quit` | Unsaved changes. Press Ctrl+S to save, or Ctrl+Q again to quit and discard them. | Є незбережені зміни. Ctrl+S — зберегти, Ctrl+Q ще раз — вийти без збереження. |
| `status_safety_path_copied` | Safety copy path copied. | Шлях до страхової копії скопійовано. |
| `status_safety_deleted` | Safety copy overwritten and deleted. | Страхову копію перезаписано й видалено. |
| `cleared_on_failure` | All three fields were cleared — please retype them. | Усі три поля очищено — введіть їх знову. |
| `two_sentences` | {first} {second} | {first} {second} |
| `autolock_countdown_min` | auto-lock: {m} min | автоблок.: {m} хв |
| `autolock_countdown_sec` | auto-lock: {s} sec | автоблок.: {s} с |
| `status_save_error` | Save error: {error} | Помилка збереження: {error} |
| `status_content_limit` | Content limit: {max} characters | Ліміт вмісту: {max} символів |
| `status_error` | Error: {error} | Помилка: {error} |
| `status_delete_failed` | Delete failed: {error} | Видалення не вдалося: {error} |
| `restore_error` | Restore error: {error} | Помилка відновлення: {error} |
| `status_cannot_read_backup` | Cannot read backup file: {error} | Не вдається прочитати файл копії: {error} |
| `status_leftovers_not_all` | Could not delete every leftover file — {error} | Не вдалося видалити всі залишкові файли — {error} |
| `chpw_rejected` | Password rejected: {reason}. | Пароль відхилено: {reason}. |
| `err_cannot_read_vault` | Cannot read vault: {error} | Не вдається прочитати сховище: {error} |
| `err_failed_read_vault` | Failed to read vault: {error} | Не вдалося прочитати сховище: {error} |
| `tpm_state_on_unchanged` | TPM Protection is on: this vault is bound to this PC. It was not changed. | Захист TPM увімкнено: це сховище прив’язане до цього ПК. Нічого не змінено. |
| `tpm_state_off_unchanged` | TPM Protection is off: this vault is not bound to this PC. It was not changed. | Захист TPM вимкнено: це сховище не прив’язане до цього ПК. Нічого не змінено. |
| `tpm_state_unreadable` | Vault file unreadable; TPM state unknown, not assumed: {error}. Lock and unlock. | Сховище не читається; стан TPM невідомий, не вгадуємо: {error}. Заблокуйте й розблокуйте. |
| `status_vault_full_import` | Vault is full ({max}/{max}). Delete a note before importing. | Сховище заповнене ({max}/{max}). Видаліть нотатку перед імпортом. |
| `status_cannot_read_file` | Cannot read file: {error} | Не вдається прочитати файл: {error} |
| `status_secure_import_failed` | Secure import failed: {error} | Захищений імпорт не вдався: {error} |
| `status_vault_named` | Vault named "{name}" | Сховище названо «{name}» |
| `status_safety_not_deleted` | Safety copy not deleted: {error} | Страхову копію не видалено: {error} |
| `backup_error` | Backup error: {error} | Помилка резервного копіювання: {error} |
| `shortcut_new_note` | New note | Нова нотатка |
| `shortcut_edit_note` | Edit note | Редагувати нотатку |
| `shortcut_save_note` | Save note | Зберегти нотатку |
| `shortcut_delete_note` | Delete note | Видалити нотатку |
| `shortcut_search` | Search notes | Пошук нотаток |
| `shortcut_backup` | Back up the whole vault to a file | Резервна копія всього сховища у файл |
| `shortcut_import` | Exchange → Get (import) | Обмін → Отримати (імпорт) |
| `shortcut_restore` | Restore from backup | Відновити з копії |
| `shortcut_settings` | Settings | Налаштування |
| `shortcut_lock` | Lock the vault | Заблокувати сховище |
| `shortcut_quit` | Quit | Вийти |
| `shortcut_escape` | Cancel dialog / close search | Скасувати діалог / закрити пошук |
| `identity_title` | Identity & Contacts | Ідентичність і контакти |
| `verify_label` | Verify | Перевірити |
| `verify_yes` | Yes, matches | Так, збігається |
| `verify_no` | No | Ні |
| `already_imported` | This note was already imported. | Цю нотатку вже імпортовано. |
| `back_label` | ← Back | ← Назад |
| `next_label` | Next → | Далі → |
| `close_window_first` | Close this window first. | Спершу закрийте це вікно. |
| `filter_all_label` | All tags | Усі мітки |
| `save_the_code_first` | Save the recovery code and tick the box first. | Спершу збережіть код відновлення й поставте позначку. |
| `recovery_code_copied` | Recovery code copied. Clipboard clears in 30 s. | Код відновлення скопійовано. Буфер обміну очиститься за 30 с. |
| `recovery_code_not_copied` | Could not copy the code. Write it down instead. | Не вдалося скопіювати код. Натомість запишіть його. |
| `job_lost` | That operation failed unexpectedly. Please try again. | Операція несподівано завершилася помилкою. Спробуйте ще раз. |
| `vault_info_heading` | Vault Info | Про сховище |
| `vault_folder_label` | Vault folder | Тека сховища |
| `vault_folder_tip` | Copies the vault folder path. Paste it into File Explorer's address bar or a terminal. | Копіює шлях до теки сховища. Вставте його в адресний рядок Провідника або в термінал. |
| `shortcuts_footnote` | Shortcuts follow physical key positions, so they work on any keyboard layout — Cyrillic and Greek included. | Сполучення клавіш прив’язані до фізичних клавіш, тож працюють за будь-якої розкладки — і кириличної, і грецької. |
| `info_notes_used` | Notes used | Нотаток |
| `info_contacts` | Contacts | Контакти |
| `info_vault_id` | Vault ID | ID сховища |
| `info_created` | Created | Створено |
| `info_tpm` | TPM Protection | Захист TPM |
| `id_public_key_label` | Your public key (share this with contacts): | Ваш відкритий ключ (поділіться ним із контактами): |
| `id_public_key_copied` | Public key copied. | Відкритий ключ скопійовано. |
| `id_no_contacts` | No contacts yet. | Контактів ще немає. |
| `id_readd` | ⚠ Re-add | ⚠ Додати знову |
| `id_contact_removed_session` | Contact removed in this session only | Контакт видалено лише в цьому сеансі |
| `id_verification_not_saved` | Verification not saved | Перевірку не збережено |
| `id_name_label` | Name: | Ім’я: |
| `id_contact_name_hint` | Contact name (a–z, A–Z, 0–9) | Ім’я контакту (a–z, A–Z, 0–9) |
| `id_contact_name_rejected` | Only English letters and digits: a–z, A–Z, 0–9. | Лише англійські літери та цифри: a–z, A–Z, 0–9. |
| `id_their_key_label` | Their public key (agamem1…): | Відкритий ключ контакту (agamem1…): |
| `id_key_hint` | agamem1… | agamem1… |
| `id_add` | Add | Додати |
| `id_clear` | Clear | Очистити |
| `id_contact_not_saved` | Contact not saved | Контакт не збережено |
| `send_title` | Send Note | Надіслати нотатку |
| `send_independent_of_tpm` | Exchange files use recipient's identity key — independent of TPM binding. | Файли обміну використовують ключ ідентичності отримувача — незалежно від прив’язки TPM. |
| `send_no_contacts` | No contacts yet. Add a contact in Identity → Contacts. | Контактів ще немає. Додайте контакт в Ідентичність → Контакти. |
| `send_to` | Send to: | Кому: |
| `send_not_verified_warning` | ⚠ Selected contact fingerprint not verified.<br>Verify in Identity → Contacts before sending. | ⚠ Відбиток вибраного контакту не перевірено.<br>Перевірте його в Ідентичність → Контакти перед надсиланням. |
| `send_open_within` | The contact must open the file within 7 days. After that it will not open. | Контакт має відкрити файл протягом 7 днів. Потім він уже не відкриється. |
| `common_close` | Close | Закрити |
| `send_button` | Send (save file) | Надіслати (зберегти файл) |
| `send_no_identity` | No identity — generate one in the Identity dialog. | Немає ідентичності — створіть її у вікні «Ідентичність». |
| `send_no_contact` | No contact selected. | Контакт не вибрано. |
| `send_verify_first` | Cannot send: verify the contact fingerprint first. | Неможливо надіслати: спершу перевірте відбиток контакту. |
| `send_outdated_key` | Not sent: the contact's key is outdated. Re-add the contact in Identity → Contacts. | Не надіслано: ключ контакту застарів. Додайте контакт знову: Ідентичність → Контакти. |
| `exchange_file_filter` | AgamemLock Secure Exchange | Безпечний обмін AgamemLock |
| `incoming_unknown_fp` | (unknown) | (невідомо) |
| `incoming_unknown_sender` | Unknown sender | Невідомий відправник |
| `incoming_title` | Incoming Secure Note | Вхідна захищена нотатка |
| `incoming_verified` | ✓ Signature verified | ✓ Підпис перевірено |
| `incoming_verified_unknown` | ⚠ Signature verified (unknown sender) | ⚠ Підпис перевірено (невідомий відправник) |
| `incoming_import` | Import Note | Імпортувати нотатку |
| `err_session_incomplete` | the vault session is incomplete | сеанс сховища неповний |
| `err_vault_not_open` | the vault is not open | сховище не відкрите |
| `id_identity_not_saved` | Identity not saved: {error} | Ідентичність не збережено: {error} |
| `fingerprint_line` | Fingerprint: {fp} | Відбиток: {fp} |
| `id_delete_contact` | Delete {name}? | Видалити {name}? |
| `verify_question` | Verify {name}? | Перевірити {name}? |
| `verify_instruction` | Same as in {name}'s My Identity? Check by call or in person. | Такий самий, як у «Моїй ідентичності» {name}? Звірте телефоном або особисто. |
| `id_max_contacts` | Maximum {max} contacts reached. | Досягнуто максимуму: {max} контактів. |
| `id_invalid_key` | Invalid key: {error} | Недійсний ключ: {error} |
| `id_key_exists` | This key is already saved as "{name}". | Цей ключ уже збережено як «{name}». |
| `send_sending` | Sending: "{title}" | Надсилання: «{title}» |
| `send_contact_unverified` | ? {name} (not verified) | ? {name} (не перевірено) |
| `send_export_failed` | Export failed: {error} | Експорт не вдався: {error} |
| `send_sent` | Sent to {name} — file saved. | Надіслано {name} — файл збережено. |
| `send_failed_save` | Failed to save: {error} | Не вдалося зберегти: {error} |
| `send_failed_nothing_written` | Failed to save: {error} Nothing was written — any file already at that path is unchanged. | Не вдалося зберегти: {error} Нічого не записано — файл, що вже був за цим шляхом, не змінено. |
| `incoming_from` | From: {name} | Від: {name} |
| `incoming_sent` | Sent: {date} | Надіслано: {date} |
| `incoming_note` | Note: "{title}" | Нотатка: «{title}» |
| `incoming_imported` | Note "{title}" imported. | Нотатку «{title}» імпортовано. |
| `incoming_imported_session_only` | Note "{title}" imported into this session only — the vault was not saved: {error} | Нотатку «{title}» імпортовано лише в цей сеанс — сховище не збережено: {error} |
| `incoming_import_failed` | Import failed: {error} | Імпорт не вдався: {error} |
| `context_with_reason` | {context}: {reason} | {context}: {reason} |
| `indicator_not_saved` | ⚠ not saved to disk | ⚠ не збережено на диск |
| `indicator_capture` | ⚠ screen capture not blocked | ⚠ захоплення екрана не заблоковано |
| `help_shortcuts` | Shortcuts | Клавіші |
| `help_features` | Features Wiki | Довідник функцій |
| `help_about` | About | Про програму |
| `help_licences` | Licences | Ліцензії |
| `lock_job_incomplete` | The vault was locked. The operation it waited for did not complete. | Сховище заблоковано. Операція, на яку воно чекало, не завершилася. |
| `lock_file_window_open` | The vault was locked while a file window was open. No file was saved or opened. | Сховище заблоковано, поки було відкрите вікно вибору файлу. Жодного файлу не збережено й не відкрито. |
| `lock_unsaved_not_saved` | Your unsaved changes could not be saved before the vault locked. {reason} | Незбережені зміни не вдалося зберегти до блокування сховища. {reason} |
| `lock_title_not_saved` | Your text was saved, but the new title was not. {reason} | Текст збережено, а нову назву — ні. {reason} |
| `lock_job_incomplete_why` | The vault was locked. The operation it waited for did not complete: {reason} | Сховище заблоковано. Операція, на яку воно чекало, не завершилася: {reason} |
| `wiki_1_title` | Note list | Список нотаток |
| `wiki_1_1_label` | [+]  New note | [+]  Нова нотатка |
| `wiki_1_1_text` | Creates a note; greyed out at 999 notes. | Створює нотатку; неактивна при 999 нотатках. |
| `wiki_1_2_label` | [🔍]  Search | [🔍]  Пошук |
| `wiki_1_2_text` | Opens the search bar, which filters the list. | Відкриває рядок пошуку, що фільтрує список. |
| `wiki_1_3_label` | [⇅]  Sort | [⇅]  Сортування |
| `wiki_1_3_text` | Newest or oldest first, by most recently changed. | Спершу новіші або старіші, за часом зміни. |
| `wiki_1_4_label` | [Edit] / [Save] | [Редаг.] / [Збер.] |
| `wiki_1_4_text` | Edit the selected note, then save it. | Редагуйте вибрану нотатку й збережіть. |
| `wiki_1_5_label` | [🗑]  Delete | [🗑]  Видалити |
| `wiki_1_5_text` | Deletes the selected note after a confirmation. | Видаляє вибрану нотатку після підтвердження. |
| `wiki_1_6_label` | Search: titles or content | Пошук: назви або вміст |
| `wiki_1_6_text` | Content reads every note on each keystroke. | «Вміст» читає всі нотатки за кожного натискання клавіші. |
| `wiki_2_title` | Editing | Редагування |
| `wiki_2_1_label` | Viewing | Перегляд |
| `wiki_2_1_text` | A note opens read-only; you can select and copy. | Нотатка відкривається для читання; можна виділити й скопіювати. |
| `wiki_2_2_label` | Editing | Редагування |
| `wiki_2_2_text` | Opens the note to edit; one Save writes title and text. | Відкриває нотатку для змін; одне «Зберегти» записує назву й текст. |
| `wiki_2_3_label` | [↩] [↪]  Undo and Redo | [↩] [↪]  Скасувати й повторити |
| `wiki_2_3_text` | Takes back or redoes a change, while editing. | Скасовує або повторює зміну під час редагування. |
| `wiki_2_4_label` | Right-click menu | Контекстне меню |
| `wiki_2_4_text` | Copy; Paste too while editing. | Копіювати; під час редагування ще й Вставити. |
| `wiki_2_5_label` | Unsaved Changes | Незбережені зміни |
| `wiki_2_5_text` | Asked before leaving an edited note: save or discard. | Перед виходом зі зміненої нотатки: зберегти чи відкинути? |
| `wiki_3_title` | Exchange | Обмін |
| `wiki_3_1_label` | Send | Надіслати |
| `wiki_3_1_text` | Writes the note to a file encrypted for one contact. | Записує нотатку у файл, зашифрований для одного контакту. |
| `wiki_3_2_label` | Get | Отримати |
| `wiki_3_2_text` | Opens an .agasec exchange file. | Відкриває файл обміну .agasec. |
| `wiki_3_3_label` | My Identity | Моя ідентичність |
| `wiki_3_3_text` | Your public key, to share; [Copy] copies it. | Ваш відкритий ключ, щоб ним ділитися; [Копіювати] копіює його. |
| `wiki_3_4_label` | Contacts | Контакти |
| `wiki_3_4_text` | [Verify] asks you to confirm the fingerprint you checked. | [Перевірити] просить підтвердити звірений відбиток. |
| `wiki_3_5_label` | Add Contact | Додати контакт |
| `wiki_3_5_text` | A name and their agamem1… key. | Ім’я та ключ agamem1… контакту. |
| `wiki_3_note` | AgamemLock never sends files; you pass them on and verify each contact yourself. | AgamemLock ніколи не надсилає файлів: їх передаєте й кожен контакт звіряєте ви. |
| `wiki_4_title` | Settings | Налаштування |
| `wiki_4_1_label` | Auto-lock | Автоблокування |
| `wiki_4_1_text` | A countdown from unlock, not an idle timer. | Відлік від розблокування, а не від бездіяльності. |
| `wiki_4_2_label` | Master Password | Головний пароль |
| `wiki_4_2_text` | Changes the password the vault opens with. | Змінює пароль, яким відкривається сховище. |
| `wiki_4_3_label` | TPM Protection | Захист TPM |
| `wiki_4_3_text` | Ties the vault to this computer's chip. | Прив’язує сховище до чипа цього комп’ютера. |
| `wiki_4_4_label` | Backup vault | Резервна копія |
| `wiki_4_4_text` | A copy that needs its password and recovery code. | Копія, якій потрібні її пароль і код відновлення. |
| `wiki_4_5_label` | Restore vault | Відновити сховище |
| `wiki_4_5_text` | Replaces the vault with a backup. | Замінює сховище резервною копією. |
| `wiki_4_6_label` | The flame | Полум’я |
| `wiki_4_6_text` | Bottom-right; destroys the vault after two confirmations. | Унизу праворуч; знищує сховище після двох підтверджень. |
| `wiki_4_7_label` | Help row | Рядок довідки |
| `wiki_4_7_text` | Shortcuts, this wiki, and About. | Клавіші, цей довідник і «Про програму». |
| `wiki_4_8_label` | Vault Info | Про сховище |
| `wiki_4_8_text` | Usage, vault ID, creation date; copies the folder path. | Заповненість, ID сховища, дата створення; копіює шлях до теки. |
| `wiki_4_9_label` | Screenshot prevention | Захист від знімків |
| `wiki_4_9_text` | On by default, can be turned off in Settings; left out of captures. | Типово ввімкнено; вимикається в Налаштуваннях. Не в знімках. |
| `wiki_5_title` | Passwords | Паролі |
| `wiki_5_1_label` | Every new password | Кожен новий пароль |
| `wiki_5_1_text` | 12+ with A-Z, a-z, 0-9 and a symbol, or 20+ of anything. | 12+ з A-Z, a-z, 0-9 і спецсимволом або 20+ будь-яких. |
| `wiki_5_2_label` | Never | Ніколи |
| `wiki_5_2_text` | One character 3 times in a row, or a non-ASCII character. | Символ 3 рази поспіль або символ не з ASCII. |
| `wiki_6_title` | Status bar and always on | Рядок стану й те, що діє завжди |
| `wiki_6_1_label` | [🔒]  Lock | [🔒]  Блокування |
| `wiki_6_1_text` | Locks now and clears the clipboard. | Блокує одразу й очищає буфер обміну. |
| `wiki_6_2_label` | auto-lock countdown | відлік автоблокування |
| `wiki_6_2_text` | Time left before the vault locks itself. | Скільки лишилося до самоблокування сховища. |
| `wiki_6_3_label` | Clipboard clears itself | Буфер очищається сам |
| `wiki_6_3_text` | 30 seconds after a copy, or at once on lock. | За 30 секунд після копіювання або одразу при блокуванні. |
| `wiki_6_5_label` | Wrong-password delay | Затримка за хибний пароль |
| `wiki_6_5_text` | Up to eight hours; the count is in the vault. | До восьми годин; лічильник у сховищі. |
| `wiki_6_6_label` | Auto-lock countdown | Відлік автоблокування |
| `wiki_6_6_text` | Turns red in its last minute. | Червоніє в останню хвилину. |
| `about_1_title` | What it is | Що це |
| `about_1_text` | An encrypted notepad: your notes in one encrypted file on this computer. Forget the master password and nobody can recover them — not you, not the author. | Зашифрований блокнот: ваші нотатки в одному зашифрованому файлі на цьому комп’ютері. Забудете головний пароль — і ніхто їх не відновить: ні ви, ні автор. |
| `about_2_title` | Offline | Офлайн |
| `about_2_text` | No network code: no internet access, account, cloud or telemetry. | Без мережевого коду, інтернету, реєстрації, хмари й телеметрії. |
| `about_3_title` | Vault and backups | Сховище й копії |
| `about_3_text` | Argon2id (256 MiB per guess) and XChaCha20-Poly1305. A backup needs its own password and a recovery code; neither opens it alone. | Argon2id (256 МіБ на спробу) і XChaCha20-Poly1305. Резервній копії потрібні власний пароль і код відновлення; жоден із них не відкриває її сам. |
| `about_4_title` | TPM binding | Прив’язка TPM |
| `about_4_text` | Optional; ties the vault to this computer's TPM 2.0. It limits where the vault opens and is not a second factor. | Необов’язкова; прив’язує сховище до TPM 2.0 цього комп’ютера. Обмежує, де воно відкривається, і не є другим фактором. |
| `about_5_title` | Secure exchange | Безпечний обмін |
| `about_5_text` | One note to one contact as an .agasec file: X25519 key agreement, signed with Ed25519, encrypted for their key alone. | Одна нотатка одному контакту у файлі .agasec: обмін ключами X25519, підпис Ed25519, зашифровано лише для його ключа. |
| `info_on` | On | Увімк. |
| `info_off` | Off | Вимк. |
| `about_footer` | Windows 10/11, x86-64 and ARM64 · Version {version} · Licence: {licence} · Author: Roman Ivat | Windows 10/11, x86-64/ARM64 · Версія {version} · Ліцензія: {licence} · Автор: Roman Ivat |
| `about_legal` | Free software: you may share and change it under GPL-3.0-only. It comes without any warranty and has not been independently audited; how you use it is your responsibility. | Вільна програма: її можна поширювати й змінювати за GPL-3.0-only. Без гарантій і без незалежного аудиту; за її використання відповідаєте ви. |
| `step_label` | Step {x} of {n} | Крок {x} з {n} |
| `note_edit` | Edit | Редаг. |
| `note_save` | Save | Збер. |
| `editor_select_note` | Select a note from the list | Виберіть нотатку зі списку |
| `editor_hint` | Edit your note, then press Save. | Відредагуйте нотатку й натисніть «Зберегти». |
| `menu_copy` | Copy | Копіювати |
| `menu_paste` | Paste | Вставити |
| `search_content` | Content | Вміст |
| `search_hint` | Search… | Пошук… |
| `filter_tag_tooltip` | Show only the notes with one tag | Показати лише нотатки з однією міткою |
| `filter_clear_tooltip` | Show every tag | Показати всі мітки |
| `content_search_notice` | ⚠ Content search active — a copy of every note is held in memory while enabled. | ⚠ Пошук у вмісті ввімкнено — поки він діє, копія кожної нотатки зберігається в пам’яті. |
| `wait_until_unlock` | Wait until the unlock finishes. | Зачекайте, доки завершиться розблокування. |
| `wait_until_create` | Wait until the new vault finishes. | Зачекайте, доки буде створено нове сховище. |
| `wait_until_open_backup` | Wait until opening the backup finishes. | Зачекайте, доки відкриється резервна копія. |
| `wait_until_restore` | Wait until the restore finishes. | Зачекайте, доки завершиться відновлення. |
| `wait_until_backup` | Wait until the backup finishes. | Зачекайте, доки завершиться резервне копіювання. |
| `wait_until_change_password` | Wait until the password change finishes. | Зачекайте, доки завершиться зміна пароля. |
| `wait_until_enable_tpm` | Wait until enabling TPM protection finishes. | Зачекайте, доки завершиться увімкнення захисту TPM. |
| `wait_until_disable_tpm` | Wait until disabling TPM protection finishes. | Зачекайте, доки завершиться вимкнення захисту TPM. |
| `settings_enable_capture` | Block Screen Capture | Блокувати захоплення екрана |
| `settings_disable_capture` | Allow Screen Capture | Дозволити захоплення екрана |
| `enable_capture_title` | Block Screen Capture | Блокувати захоплення екрана |
| `disable_capture_title` | Allow Screen Capture | Дозволити захоплення екрана |
| `capture_blocks` | While this vault is open, Windows hides the AgamemLock window from screenshots, screen recording and screen sharing. | Поки це сховище відкрите, Windows ховає вікно AgamemLock від знімків екрана, запису екрана й демонстрації екрана. |
| `capture_limits` | It cannot stop a camera or a phone pointed at the screen. Some systems refuse it — remote desktop, some virtual machines and drivers; the status bar then says so. | Це не зупинить камеру чи телефон, спрямовані на екран. Деякі системи цього не підтримують — віддалений робочий стіл, деякі віртуальні машини й драйвери; тоді про це скаже рядок стану. |
| `capture_stored` | The setting is kept inside the encrypted vault, so it travels with backups. With no vault open, nothing is hidden. | Налаштування зберігається всередині зашифрованого сховища, тож переходить у резервні копії. Коли сховище не відкрите, нічого не ховається. |
| `capture_enter_enable` | Enter master password to block screen capture: | Введіть головний пароль, щоб блокувати захоплення екрана: |
| `capture_on_state` | On — this window is hidden from screen capture | Увімкнено — вікно приховане від захоплення екрана |
| `capture_allowing` | Allowing screen capture lets screenshots, recordings and screen sharing show this window, notes included. | Якщо дозволити захоплення екрана, знімки, записи й демонстрація екрана показуватимуть це вікно разом із нотатками. |
| `capture_enter_disable` | Enter master password to allow screen capture: | Введіть головний пароль, щоб дозволити захоплення екрана: |
| `capture_state_on` | Screen capture is blocked while this vault is open. | Захоплення екрана заблоковано, поки це сховище відкрите. |
| `capture_state_off` | Screen capture is allowed. | Захоплення екрана дозволено. |
| `capture_not_saved` | Not saved: the setting is unchanged. | Не збережено: налаштування не змінилося. |
| `wait_until_enable_capture` | Wait until blocking screen capture finishes. | Зачекайте, доки завершиться блокування захоплення екрана. |
| `wait_until_disable_capture` | Wait until allowing screen capture finishes. | Зачекайте, доки захоплення екрана буде дозволено. |
| `already_running` | AgamemLock is already running. | AgamemLock уже запущено. |
| `already_running_with_file` | AgamemLock is already running. Please open the file from inside AgamemLock. | AgamemLock уже запущено. Відкрийте файл у самому AgamemLock. |
| `selftest_failed` | AgamemLock cannot start: this copy failed its cryptographic self-test, so it could not read or write vaults correctly. Your vault file has not been touched. Reinstall AgamemLock from the Microsoft Store. | AgamemLock не може запуститися: ця копія не пройшла криптографічну самоперевірку, тож не змогла б правильно читати й записувати сховища. Файл вашого сховища не змінено. Перевстановіть AgamemLock із Microsoft Store. |
| `window_failed` | AgamemLock could not open its window and has to close. Restart the computer, install the updates for Windows and for the graphics driver, and try again. Reason: {error} | AgamemLock не вдалося відкрити своє вікно, тому програма закриється. Перезавантажте комп’ютер, установіть оновлення Windows і драйвера відеокарти та спробуйте ще раз. Причина: {error} |
| `file_and_error` | {name}: {error} | {name}: {error} |
| `core_err_auth` | Vault integrity verification failed. | Перевірка цілісності сховища не вдалася. |
| `core_err_malformed` | This file is not a readable AgamemLock vault. It may be damaged, incomplete, or not an AgamemLock file at all. | Цей файл не вдається прочитати як сховище AgamemLock. Можливо, він пошкоджений, неповний або взагалі не є файлом AgamemLock. |
| `core_err_recovery_code_required` | This backup needs its recovery code as well as the password. | Для цієї копії потрібен не лише пароль, а й код відновлення. |
| `core_err_legacy_format` | This vault was created with an older version of AgamemLock and cannot be opened. Please create a new vault. | Це сховище створено старішою версією AgamemLock, його неможливо відкрити. Створіть нове сховище. |
| `core_err_damaged_body` | The password is correct; this vault's contents are damaged. | Пароль правильний; вміст цього сховища пошкоджено. |
| `core_err_vault_damaged` | The password is correct; this vault file's contents are damaged. Recover from an interrupted save or vault-safety copy in the vault folder, or from a backup. | Пароль правильний; вміст цього файлу сховища пошкоджено. Відновіть його з перерваного збереження чи копії vault-safety в теці сховища або з резервної копії. |
| `core_err_wrong_password` | Wrong password. | Неправильний пароль. |
| `core_err_wrong_password_or_code` | The password or the recovery code is wrong. | Пароль або код відновлення неправильний. |
| `core_tpm_key_not_found` | TPM key not found. If the TPM was cleared, this vault cannot be recovered. | Ключ TPM не знайдено. Якщо TPM очищено, це сховище неможливо відновити. |
| `core_hardware_bound` | This vault is hardware-bound to a different machine. | Це сховище апаратно прив’язане до іншого комп’ютера. |
| `core_appdata_not_set` | APPDATA / LOCALAPPDATA environment variable not set | змінну середовища APPDATA / LOCALAPPDATA не задано |
| `core_cannot_read_vault` | cannot read vault: {error} | не вдається прочитати сховище: {error} |
| `core_vault_destroyed` | Not written: a panic wipe has destroyed this vault directory. | Не записано: цю теку сховища знищено екстреним знищенням. |
| `core_destination_is_vault` | Not saved: this file is the vault in use. Choose another name or folder. | Не збережено: цей файл є вашим поточним сховищем. Виберіть іншу назву або теку. |
| `core_copy_needs_name` | a copy needs a file name | копії потрібна назва файлу |
| `core_cannot_create_copy` | cannot create the copy: {error} | не вдається створити копію: {error} |
| `core_cannot_copy` | cannot copy: {error} | не вдається скопіювати: {error} |
| `core_copy_names_taken` | every name for a copy made this second is taken ({n} tried) | усі назви для копії, зробленої в цю секунду, зайняті (спроб: {n}) |
| `core_atomic_rename_failed` | atomic rename failed: {error} | атомарне перейменування не вдалося: {error} |
| `core_cannot_create_vault_dir` | cannot create vault directory: {error} | не вдається створити теку сховища: {error} |
| `core_cannot_set_dir_permissions` | cannot set directory permissions: {error} | не вдається задати дозволи теки: {error} |
| `core_cannot_create_temp` | cannot create temp file: {error} | не вдається створити тимчасовий файл: {error} |
| `core_cannot_write_temp` | cannot write temp file: {error} | не вдається записати тимчасовий файл: {error} |
| `core_fsync_failed` | fsync failed: {error} | fsync не вдався: {error} |
| `core_cannot_create_dir` | cannot create directory: {error} | не вдається створити теку: {error} |
| `core_destination_needs_name` | a destination needs a file name | місцю призначення потрібна назва файлу |
| `core_cannot_create_file` | cannot create file: {error} | не вдається створити файл: {error} |
| `core_cannot_write_file` | cannot write file: {error} | не вдається записати файл: {error} |
| `core_vault_dir_unresolved` | the vault directory did not resolve: {error} | не вдалося визначити теку сховища: {error} |
| `core_vault_file_unreadable` | a vault-format file in the vault directory could not be read | не вдалося прочитати файл формату сховища в теці сховища |
| `core_vault_dir_unlisted` | the vault directory could not be listed: {error} | не вдалося отримати вміст теки сховища: {error} |
| `core_vault_dir_entry_unreadable` | a vault directory entry could not be read: {error} | не вдалося прочитати запис теки сховища: {error} |
| `core_vault_file_bad_header` | a vault-format file in the vault directory has an unreadable header | файл формату сховища в теці сховища має заголовок, який неможливо прочитати |
| `core_vault_rewritten` | Not saved: the vault file was changed after this session opened it (a new password, a TPM change or a restore). Lock and unlock again to continue. | Не збережено: файл сховища змінився після того, як цей сеанс його відкрив (новий пароль, зміна TPM або відновлення). Заблокуйте й розблокуйте, щоб продовжити. |
| `core_not_tpm_protected` | This vault is not TPM-protected. | Це сховище не захищене TPM. |
| `core_invalid_vault_name` | Invalid vault name | Недійсна назва сховища |
| `core_invalid_tpm_key_name` | Invalid TPM key name | Недійсна назва ключа TPM |
| `core_code_and_hardware` | a container cannot require a recovery code and be hardware-bound | контейнер не може водночас вимагати код відновлення й бути апаратно прив’язаним |
| `core_cannot_move_recovered` | cannot move the recovered save: {error} | не вдається перемістити відновлене збереження: {error} |
| `core_cannot_remove_temp` | cannot remove the temp file: {error} | не вдається видалити тимчасовий файл: {error} |
| `core_temp_changed` | the temp file changed after it was read | тимчасовий файл змінився після читання |
| `core_copy_not_read_back` | {why}; the copy at {path} could not be read back | {why}; копію за шляхом {path} не вдалося перечитати |
| `core_copy_kept` | {why}; the copy at {path} was kept: it is the only file holding those bytes | {why}; копію за шляхом {path} залишено: лише в цьому файлі є ці байти |
| `core_interrupted_save_not_moved` | Your password opens a save that was interrupted, but it could not be put in place, so nothing was changed and this attempt was counted. Check that the vault folder can be written, then try again. | Ваш пароль відкриває перерване збереження, але його не вдалося поставити на місце, тож нічого не змінено, а цю спробу зараховано. Перевірте, чи можна записувати в теку сховища, і спробуйте ще раз. |
| `core_interrupted_save_not_promoted` | A save that was interrupted could not be put in place, so your vault was opened as it stands. The interrupted save is still beside it: the next unlock tries again, and a save before then replaces it. | Перерване збереження не вдалося поставити на місце, тож сховище відкрито як є. Перерване збереження й далі лежить поруч: наступне розблокування спробує знову, а збереження до того часу його замінить. |
| `core_promotion_declined` | Nothing was changed: the vault in place was not replaced and the interrupted save was left where it is. Try the password the vault in place opens with. | Нічого не змінено: наявне сховище не замінено, а перерване збереження лишилося на місці. Спробуйте пароль, яким відкривається наявне сховище. |
| `core_interrupted_save_left` | An interrupted save beside your vault could not be moved. Your next save replaces it. | Перерване збереження поруч зі сховищем не вдалося перемістити. Наступне збереження його замінить. |
| `core_recovered_old_kept` | Interrupted save recovered. Old vault kept as {name}. | Перерване збереження відновлено. Старе сховище залишено як {name}. |
| `core_older_save_kept` | An older interrupted save was found; kept as {name}. | Знайдено старіше перерване збереження; його залишено як {name}. |
| `core_unreadable_save_kept` | An unreadable interrupted save was kept as {name}. | Перерване збереження, яке не вдається прочитати, залишено як {name}. |
| `core_save_restored` | A save was interrupted. The complete copy left beside your vault has been restored — enter your password to check it. | Збереження було перервано. Повну копію, що лежала поруч зі сховищем, відновлено — введіть пароль, щоб перевірити її. |
| `core_save_restored_from` | A save was interrupted. The complete copy from {date} has been restored — enter your password to check it. | Збереження було перервано. Повну копію від {date} відновлено — введіть пароль, щоб перевірити її. |
| `core_invalid_public_key` | invalid public key: {error} | недійсний відкритий ключ: {error} |
| `core_signature_failed` | signature verification failed | перевірка підпису не вдалася |
| `core_key_prefix` | Key must start with 'agamem1' | Ключ має починатися з 'agamem1' |
| `core_invalid_base58` | invalid base58: {error} | недійсний base58: {error} |
| `core_key_length` | expected 64 bytes, got {n} | очікувалося 64 байти, отримано {n} |
| `core_not_enough_memory` | Not enough memory to unlock. AgamemLock needs about {mib} MiB free to derive the vault key. Close some applications and try again. | Недостатньо пам’яті для розблокування. AgamemLock потрібно близько {mib} МіБ вільної пам’яті, щоб обчислити ключ сховища. Закрийте деякі програми й спробуйте ще раз. |
| `core_clipboard_access_failed` | clipboard access failed: {error} | доступ до буфера обміну не вдався: {error} |
| `core_clipboard_read_failed` | clipboard read failed: {error} | читання буфера обміну не вдалося: {error} |
| `core_clipboard_clear_failed` | clipboard clear failed: {error} | очищення буфера обміну не вдалося: {error} |
| `core_vault_file_gone` | a vault-format file in the vault directory was gone before it could be read | файл формату сховища в теці сховища зник, перш ніж його вдалося прочитати |
| `core_vault_file_unopened` | a vault-format file in the vault directory could not be opened | не вдалося відкрити файл формату сховища в теці сховища |
| `core_encryption_failed` | encryption failed | шифрування не вдалося |
| `core_tag_mismatch` | decryption failed: authentication tag mismatch | розшифрування не вдалося: тег автентифікації не збігається |
| `core_code_length` | A recovery code has {chars} characters; this one has {found}. | Код відновлення має {chars} символів; цей має {found}. |
| `core_code_symbol` | That is not a recovery code: it contains a character no code uses. | Це не код відновлення: у ньому є символ, якого не містить жоден код. |
| `core_code_not_canonical` | That is not a recovery code this application could have produced. | Це не код відновлення, який могла створити ця програма. |
| `core_code_check` | That recovery code has a typing mistake in it. Check it and try again. | У коді відновлення друкарська помилка. Перевірте його й спробуйте ще раз. |
| `core_vault_full` | Vault is full (max {max} notes). | Сховище заповнене (максимум {max} нотаток). |
| `core_title_too_long` | Title must be {max} characters or fewer. | Назва має містити не більше {max} символів. |
| `core_title_empty` | Title must not be empty. | Назва не може бути порожньою. |
| `core_content_too_long` | Content must be {max} characters or fewer. | Вміст має містити не більше {max} символів. |
| `core_note_not_found` | Note not found. | Нотатку не знайдено. |
| `core_duplicate_title` | A note with this name already exists. | Нотатка з такою назвою вже існує. |
| `core_contacts_full` | Contact book is full (max {max} contacts). | Книга контактів заповнена (максимум {max} контактів). |
| `core_contact_name_too_long` | Contact name must be {max} characters or fewer. | Ім’я контакту має містити не більше {max} символів. |
| `core_tag_name_too_long` | A tag name must be {max} characters or fewer. | Назва мітки має містити не більше {max} символів. |
| `core_duplicate_tag` | Two tags cannot have the same name. | Дві мітки не можуть мати однакову назву. |
| `core_vault_implausibly_large` | vault file is implausibly large | файл сховища неправдоподібно великий |
| `core_cannot_read_vault_file` | cannot read vault file: {error} | не вдається прочитати файл сховища: {error} |
| `core_not_a_container` | the vault file is not a readable container | файл сховища не вдається прочитати як контейнер |
| `core_cannot_open_vault_file` | cannot open vault file: {error} | не вдається відкрити файл сховища: {error} |
| `core_cannot_seek_vault_file` | cannot seek vault file: {error} | не вдається перейти в потрібне місце файлу сховища: {error} |
| `core_cannot_write_trailer` | cannot write counter trailer: {error} | не вдається записати лічильник спроб: {error} |
| `core_cannot_truncate_vault_file` | cannot truncate vault file: {error} | не вдається обрізати файл сховища: {error} |
| `core_fsync_vault_file_failed` | fsync vault file failed: {error} | fsync файлу сховища не вдався: {error} |
| `core_cannot_stat_vault_file` | cannot stat vault file: {error} | не вдається отримати відомості про файл сховища: {error} |
| `core_unchargeable` | The vault file cannot be written, so this attempt cannot be recorded. Restore write access to the vault file, then try again. | У файл сховища не можна записати, тож цю спробу неможливо врахувати. Поверніть доступ на запис до файлу сховища й спробуйте ще раз. |
| `core_not_a_container_long` | The vault file is damaged: it is not a readable AgamemLock vault. Restore from a backup to recover it. | Файл сховища пошкоджено: його не вдається прочитати як сховище AgamemLock. Відновіть його з резервної копії. |
| `core_no_machine_id` | this machine has no stable identifier to key the counter with | цей комп’ютер не має сталого ідентифікатора для ключа лічильника |
| `core_pw_ascii_note` | ASCII only, because a password typed under a different keyboard layout would not match when you need it most. | Лише ASCII, бо пароль, набраний в іншій розкладці клавіатури, не збігся б саме тоді, коли він найпотрібніший. |
| `core_pw_too_short` | Minimum 12 characters, or 20 with no other rules | Мінімум 12 символів або 20 без інших правил |
| `core_pw_not_ascii` | ASCII only (English letters, digits, symbols) | Лише ASCII (англійські літери, цифри, символи) |
| `core_pw_no_upper` | Needs an uppercase letter (A-Z) | Потрібна велика літера (A-Z) |
| `core_pw_no_lower` | Needs a lowercase letter (a-z) | Потрібна мала літера (a-z) |
| `core_pw_no_digit` | Needs a digit (0-9) | Потрібна цифра (0-9) |
| `core_pw_no_special` | Needs a special character (!@# ...) | Потрібен спецсимвол (!@# ...) |
| `core_pw_repeated` | No character 3 times in a row (aaa, 111) | Жодного символу тричі поспіль (aaa, 111) |
| `core_pw_rule_length` | At least 12 characters, or 20 with no other rules | Щонайменше 12 символів або 20 без інших правил |
| `core_pw_rule_upper` | One uppercase letter (A-Z) | Одна велика літера (A-Z) |
| `core_pw_rule_lower` | One lowercase letter (a-z) | Одна мала літера (a-z) |
| `core_pw_rule_digit` | One digit (0-9) | Одна цифра (0-9) |
| `core_pw_rule_special` | One special character  (!@# ...) | Один спецсимвол  (!@# ...) |
| `core_pw_rule_repeat` | No character 3 times in a row | Жодного символу тричі поспіль |
| `core_capture_warning` | Screen capture is not blocked: this window can be captured or shared. Vault still open. | Захоплення екрана не заблоковано: це вікно можна захопити або показати. Сховище досі відкрите. |
| `core_tpm_not_available` | TPM 2.0 is not available on this machine | TPM 2.0 недоступний на цьому комп’ютері |
| `core_tpm_seal_failed` | TPM seal failed: {error} | запечатування TPM не вдалося: {error} |
| `core_hardware_bound_detail` | This vault is hardware-bound to a different machine. ({error}) | Це сховище апаратно прив’язане до іншого комп’ютера. ({error}) |
| `core_tpm_delete_failed` | TPM key deletion failed: {error} | видалення ключа TPM не вдалося: {error} |
| `core_tpm_not_owned` | TPM key left in place: it could not be shown to be one AgamemLock created | Ключ TPM залишено: не вдалося довести, що його створив AgamemLock |
| `core_tpm_unseal_failed` | Decryption failed — wrong machine or TPM cleared | Розшифрування не вдалося — інший комп’ютер або TPM очищено |
| `core_wipe_stat` | wipe: cannot stat: {error} | знищення: не вдається отримати відомості: {error} |
| `core_wipe_delete` | wipe: cannot delete: {error} | знищення: не вдається видалити: {error} |
| `core_wipe_rewind` | wipe: cannot rewind: {error} | знищення: не вдається повернутися на початок: {error} |
| `core_wipe_write` | wipe: write error: {error} | знищення: помилка запису: {error} |
| `core_wipe_flush` | wipe: flush error: {error} | знищення: помилка скидання буфера: {error} |
| `core_wipe_sync` | wipe: sync error: {error} | знищення: помилка синхронізації: {error} |
| `core_wipe_open` | wipe: cannot open: {error} | знищення: не вдається відкрити: {error} |
| `core_cannot_create_safety` | cannot create safety backup: {error} | не вдається створити страхову копію: {error} |
| `core_exchange_too_large` | This exchange file is too large: a single-note .agasec file is at most 1 MiB. | Файл обміну завеликий: файл .agasec з однією нотаткою має не більше 1 МіБ. |
| `core_exchange_decrypt_failed` | decryption failed — wrong key or tampered file | розшифрування не вдалося — неправильний ключ або змінений файл |
| `core_exchange_payload_too_large` | exchange payload too large for a single note | дані обміну завеликі для однієї нотатки |
| `core_exchange_invalid_note` | invalid note: {error} | недійсна нотатка: {error} |
| `core_exchange_old_format` | This file uses the old ZELDASEC format which is no longer supported. Ask the sender to re-send using the updated AgamemLock. | Цей файл має старий формат ZELDASEC, який більше не підтримується. Попросіть відправника надіслати його знову з оновленого AgamemLock. |
| `core_exchange_too_short` | file too short | файл закороткий |
| `core_exchange_file_too_large` | file too large for a single-note exchange file | файл завеликий для обміну однією нотаткою |
| `core_exchange_not_agasec` | not an AGASEC file | це не файл AGASEC |
| `core_exchange_version` | unsupported AGASEC version: {version} | непідтримувана версія AGASEC: {version} |
| `core_exchange_not_addressed` | this file is not addressed to you | цей файл адресовано не вам |
| `core_exchange_replay_window` | message timestamp outside the ±7-day replay window | мітка часу повідомлення поза вікном захисту від повторення (±7 днів) |

## The Store listing

From `packaging/STORE_LISTING.md`: each field in English, then in Українська.

### Copyright and trademark info

English:

```text
© 2026 Roman Ivat. Free software under GPL-3.0-only.
```

Українська:

```text
© 2026 Roman Ivat. Вільне програмне забезпечення за ліцензією GPL-3.0-only.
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

Українська:

```text
AgamemLock — офлайн-блокнот із шифруванням для Windows. Він зберігає те, що ви не хотіли б тримати в хмарному застосунку для нотаток, — паролі, особисті нотатки — в одному зашифрованому файлі на вашому комп’ютері.

Немає облікового запису, входу, хмари й синхронізації. Застосунок не містить мережевого коду: його створено так, щоб він не підключався до інтернету.

За задумом сховище відкривається лише вашим головним паролем, а нотатки розшифровуються лише в пам’яті, поки застосунок відкритий. Якщо ви забудете головний пароль, сховище не відновить ніхто — ні ви, ні автор. Запишіть пароль, зберігайте його в надійному місці й створіть резервну копію.

Що можна робити:
• Писати до 999 нотаток, шукати їх за назвою чи вмістом і впорядковувати сімома кольоровими мітками.
• Надіслати одну нотатку одному контакту як зашифрований файл .agasec. Файл зашифровано лише для цього контакту й підписано вашим ключем ідентичності. Спільний пароль не потрібен, і AgamemLock не надсилає файл за вас: ви передаєте його самі.
• Створити резервну копію всього сховища. Копію зашифровано так, що для її відкриття потрібні і її пароль, і код відновлення, який показується під час її створення.
• За бажанням прив’язати сховище до TPM 2.0 цього комп’ютера, щоб за задумом файл сховища не відкривався на іншому комп’ютері. Це обмежує, де відкривається сховище; це не другий фактор.
• Блокування захоплення екрана, типово ввімкнене: поки сховище відкрите, AgamemLock просить Windows не показувати його вікно на знімках і в записах екрана та під час демонстрації екрана. Вимкнути його можна в Налаштуваннях. Це не зупинить камеру, спрямовану на екран, а деякі системи цього не дозволяють (віддалений робочий стіл, деякі віртуальні машини) — тоді застосунок про це повідомить.
• Сховище блокується само через заданий час після розблокування. AgamemLock, коли це можливо, просить Windows не додавати скопійований текст до журналу буфера обміну й очищає його через 30 секунд або під час блокування сховища, якщо ви тим часом не скопіювали щось інше.
• Екстрене знищення видаляє сховище та його копії з теки застосунку після двох підтверджень.

Чим він не є: AgamemLock — не менеджер паролів. У ньому немає автозаповнення в браузері, вкладень і кодів двофакторної автентифікації. Нотатки китайською, корейською, арабською, івритом, тайською чи гінді зберігаються повністю, але їхні літери показуються квадратиками; японський текст видно в японському інтерфейсі.

AgamemLock не проходив незалежного аудиту безпеки, і для жодного програмного забезпечення не можна гарантувати відсутність вразливостей.

Застосунок безкоштовний і надається без підтримки. Автор не зобов’язаний надавати підтримку, оновлення, виправлення чи будь-яку окрему функцію або зберігати доступність застосунку. Ви відповідаєте за те, щоб володіння програмами шифрування та їх використання були законними там, де ви перебуваєте. Ви відповідаєте за те, що зберігаєте й передаєте за допомогою AgamemLock, і за законність його використання. Автор не має доступу до ваших нотаток і файлів, які ви надсилаєте, і не контролює їх.

AgamemLock — вільне програмне забезпечення з відкритим кодом за ліцензією GNU General Public License версії 3: його вихідний код публічний, і він надається без гарантій.

Видавець не має доступу до ваших нотаток, паролів чи ключів. Якщо ви забудете головний пароль або втратите пароль резервної копії чи її код відновлення, ці дані не зможе відновити ніхто, зокрема й видавець. За безпеку вашого пристрою й облікового запису Windows відповідаєте ви.

Перед видаленням: разом із застосунком видаляється й сховище. Спершу створіть резервну копію й вимкніть захист TPM, якщо його ввімкнено.

Мови: англійська, іспанська, українська, німецька, італійська та японська.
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

Українська:

```text
зашифровані нотатки
офлайн-блокнот
шифрування
приватні нотатки
сховище нотаток
захищені нотатки
безпечний обмін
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

Українська:

```text
Офлайн: без облікового запису, хмари, синхронізації й мережевого коду
Один зашифрований файл сховища на вашому комп’ютері, що за задумом відкривається лише головним паролем
До 999 нотаток, пошук за назвою чи вмістом, сім кольорових міток
Надсилання однієї нотатки одному контакту як підписаного зашифрованого файлу .agasec
Резервні копії, зашифровані паролем і кодом відновлення
Необов’язкова прив’язка до TPM 2.0 цього комп’ютера
Блокування захоплення екрана, поки сховище відкрите: типово ввімкнене, вимикається в Налаштуваннях
Автоблокування й очищення скопійованого тексту з буфера обміну через 30 секунд
Екстрене знищення після двох підтверджень
Англійська, іспанська, українська, німецька, італійська та японська
```

### Short description

English:

```text
An offline encrypted notepad for Windows. Your notes stay in one encrypted file on your own computer: no account, no cloud, no network code. Send one note, encrypted and signed, to one contact, and keep backups protected by a recovery code.
```

Українська:

```text
Офлайн-блокнот із шифруванням для Windows. Ваші нотатки зберігаються в одному зашифрованому файлі на вашому комп’ютері: без облікового запису, хмари й мережевого коду. Шифруйте й підписуйте нотатку для одного контакту, а резервні копії захищайте кодом відновлення.
```

