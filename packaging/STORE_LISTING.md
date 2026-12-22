# AgamemLock — Microsoft Store listing, in the six interface languages

The text of every Store-listing field, once per language, ready to paste into
Partner Center: *Store listings → (language)*. Store Policy 10.7 asks for the
listing in each language the product supports, and the package declares six
(`packaging/msix/AppxManifest.xml`, `Resources`), the same six as the
interface (`i18n::Lang::ALL`).

Each listing below is **what goes into the form**: paste each fenced block into
the field named in the heading above it, without the fences. A list block holds
one entry per line — one product feature, or one keyword, per line. Partner
Center bullets the features itself, so the lines carry no bullets
("don't add your own bullets").

`release::the_store_listing_fits_the_fields_it_is_pasted_into` reads this file
and fails if a field is missing, a limit below is exceeded, a description holds
a URL or markup, or a listing claims something the application does not do.
**Change the text here, run the test, then paste** — never edit in Partner
Center alone, or the next submission pastes the old text back.

## For the owner: the fields and their limits

Measured in characters (Unicode scalar values, which is how the test counts
them). Sources, all on learn.microsoft.com, checked 2026-12-06:

- **A** — "Add and edit Store listing info for MSIX app"
  (`windows/apps/publish/publish-your-app/msix/add-and-edit-store-listing-info`,
  last updated 2026-08-24).
- **B** — "Additional information for your MSIX app"
  (`windows/apps/publish/publish-your-app/msix/add-additional-information`,
  2022-10-30).
- **C** — "Microsoft Store Policies" (`windows/apps/publish/store-policies`,
  updated 2026-09-15).

| Field | Limit | Source | Here |
|---|---|---|---|
| Product name | One of the reserved names | A | `AgamemLock` in every language — the manifest's `DisplayName`; no listing renames it |
| Description | Required; up to 10,000 characters of plain text; "Do not include HTML, code snippets, or URLs" | A | Every language under 4,000 |
| What's new in this version | 1,500; "If this is the first time you're submitting your app, leave this field blank" | A | **Blank** on the first submission. For an update, the change in the user's words |
| Product features | Up to 20, "no more than 200 characters per feature"; no bullets of your own | A | 10 per language |
| Short description | 1,000, but "keep your short description under 270 characters" (only the first 270 show in some views); different text from the description | A | Under 270 in every language |
| Short title, Sort title, Voice title | 50 / 255 / 255 — Xbox and search spellings | A | **Not used**: the name has one spelling and the product is not on Xbox |
| Additional system requirements | Up to 11 items × 200 characters, for hardware "beyond" *System requirements* | A | **Not used**: TPM 2.0 is optional and the app works without it |
| Keywords | Up to 7, up to 40 characters each, "no more than 21 unique words across all keywords" | B | 7 per language, at most 13 words |
| Copyright and trademark info | Up to 200 characters | B | **The copyright line and the licence**, in each language's usual words (Japanese listings conventionally keep the English one). No trademark claim and no trademark legend: AgamemLock is not a registered trademark |
| Additional license terms | Up to 10,000 characters of plain text, or a URL | B | **The GPL notice below, the same English text in every language.** Filled in, it replaces the Microsoft Store Standard Application License Terms, which would otherwise apply and which a GPL-3.0 program does not need |
| Screenshots | At least one, four recommended | A | Taken with screen-capture protection **turned off in Settings** (Allow Screen Capture) on the vault used for them: a new vault has it on by default (`N3`), and while it is on, Windows is asked to leave the window out of the capture (ARCHITECTURE.md §6.6) |
| Localization | "Make sure your product's metadata and descriptions are localized for each language you support" | C, 10.7 | Six listings |

**Honest claims.** Every sentence is a fact the code establishes, from the same
sources as `packaging/PRIVACY.md`'s table: no network code (`TST-01`), one
encrypted vault file (ARCHITECTURE.md §4), the capacity limits (§1 "Capacity
limits"), the backup's two secrets (§5.3), TPM as a location restriction and not
a second factor (§5.4), the `.agasec` exchange signed with the sender's identity
key and carried by the user (§5.5), auto-lock as a countdown from the unlock
(§6.3), the clipboard (§6.5), screen-capture exclusion and its limits (§6.6),
the Panic Wipe's two confirmations (§6.7), and what the product is not (§1). The
listings say what uninstalling deletes, because a Store customer cannot read the
privacy text before they install. They do not mention the emergency decryptor
(an owner-only tool, `REL-01`), and they do not call screen-capture blocking a
guarantee: they say it is on by default and can be turned off in Settings (`N3`,
2026-12-15 — what a new vault's payload holds, ARCHITECTURE.md §6.6), and that
AgamemLock asks Windows to leave the window out. Where a sentence describes what the encryption is for — who can open
a vault, a backup or an `.agasec` file — it says so as design ("by design", "is
encrypted for"), not as a promise of an outcome: the product has not been
independently audited, and the listings say that too. They also carry the two
disclaimers the owner's terms used to state (`DIS-01`, 2026-12-08): the app is
free and provided without support or any obligation to update it, and the user
is responsible for the lawfulness of encryption software where they are
(`release::dis_01_every_description_carries_the_two_disclaimers`).

**Copyright line and licence.** AgamemLock is free software under the GNU
General Public License, version 3 only, with the additional terms in
`COPYRIGHT` (decided 2026-12-14, when the source was opened). The copyright
field is "© 2026 Roman Ivat." and the licence in each language's words; it
claims copyright only, and no trademark symbol and no "trademark of" wording is
attached to AgamemLock anywhere
(`release::no_trademark_is_claimed_for_agamemlock`). It agrees with `LICENSE`
(the GPL-3.0 text), `COPYRIGHT`, `Cargo.toml`'s `license = "GPL-3.0-only"`,
the README, About and the header of `THIRD-PARTY-NOTICES.txt` —
`release::every_statement_of_the_licence_agrees` fails if any of them drifts.

**Additional license terms**, pasted as it is into that field of every
listing language. With the field filled in, the Store shows these terms rather
than its Standard Application License Terms, so the program a Store customer
receives is under the same licence as its source:

```text
AgamemLock is free software: you can redistribute it and/or modify it under the terms of the GNU General Public License, version 3 only (GPL-3.0-only), with the additional terms in its COPYRIGHT file. It is provided as is, WITHOUT ANY WARRANTY, to the extent permitted by applicable law; see sections 15 and 16 of the licence. Licence: https://www.gnu.org/licenses/gpl-3.0.txt. Source code, licence and additional terms: https://github.com/ZupaWeird53/agamemlock-app. The name AgamemLock and its logo are not licensed for use as a trademark.
```

**Third-party names.** The listings name one third-party mark, *Windows*, as a
plain descriptive reference ("for Windows", "your Windows account") in text,
never as a logo and never more prominently than AgamemLock — the truthful
referential use Microsoft's "Trademark and Brand Guidelines" (microsoft.com,
`legal/intellectualproperty/trademarks/usage/general`, read 2026-12-06) allow.
The copyright field carries no trademark legend: the field is the product's
copyright line only (owner's instruction, 2026-12-07). The listings name no
other mark: *TPM 2.0* is the name of a standard, and no font, font foundry or
other brand (IBM Plex, Ubuntu, Noto, Bitstream, Hack) is named.

**What the user is responsible for.** Every description carries, in its own
language, the statement that the publisher has no access to the user's notes,
passwords or keys; that a forgotten master password, or a lost backup password
or recovery code, makes that data unrecoverable by anyone, the publisher
included; and that keeping the device and the Windows account secure is the
user's responsibility. `release::every_description_states_the_users_responsibility`
checks it in every language. There is no separate terms document, consent
screen or first-run dialog: the GPL is the licence, and About states it.

Translations follow the glossary in each language's catalogue
(`src/i18n/<code>.rs`), the vocabulary the user meets in the application. The
review of every listing beside its catalogue is in
`packaging/translation-review/<code>.md`.

---

## Listing — en (English)

### Short description

```text
An offline encrypted notepad for Windows. Your notes stay in one encrypted file on your own computer: no account, no cloud, no network code. Send one note, encrypted and signed, to one contact, and keep backups protected by a recovery code.
```

### Description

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

### Product features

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

### Keywords

```text
encrypted notes
offline notepad
secure notes
encryption
private notes
note vault
secure exchange
```

### Copyright and trademark info

```text
© 2026 Roman Ivat. Free software under GPL-3.0-only.
```

## Listing — es (Español)

### Short description

```text
Un bloc de notas cifrado y sin conexión para Windows. Tus notas quedan en un único archivo cifrado en tu propio equipo: sin cuenta, sin nube y sin código de red. Envía una nota cifrada y firmada a un contacto y protege tus copias con un código de recuperación.
```

### Description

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

### Product features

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

### Keywords

```text
notas cifradas
bloc de notas sin conexión
cifrado
notas privadas
bóveda
notas seguras
intercambio seguro
```

### Copyright and trademark info

```text
© 2026 Roman Ivat. Software libre bajo GPL-3.0-only.
```

## Listing — uk (Українська)

### Short description

```text
Офлайн-блокнот із шифруванням для Windows. Ваші нотатки зберігаються в одному зашифрованому файлі на вашому комп’ютері: без облікового запису, хмари й мережевого коду. Шифруйте й підписуйте нотатку для одного контакту, а резервні копії захищайте кодом відновлення.
```

### Description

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

### Product features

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

### Keywords

```text
зашифровані нотатки
офлайн-блокнот
шифрування
приватні нотатки
сховище нотаток
захищені нотатки
безпечний обмін
```

### Copyright and trademark info

```text
© 2026 Roman Ivat. Вільне програмне забезпечення за ліцензією GPL-3.0-only.
```

## Listing — de (Deutsch)

### Short description

```text
Ein verschlüsselter Offline-Notizblock für Windows. Ihre Notizen bleiben in einer verschlüsselten Datei auf Ihrem Computer: kein Konto, keine Cloud, kein Netzwerkcode. Senden Sie eine Notiz verschlüsselt an einen Kontakt; Sicherungen schützt ein Wiederherstellungscode.
```

### Description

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

### Product features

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

### Keywords

```text
verschlüsselte Notizen
Offline-Notizblock
Verschlüsselung
private Notizen
Tresor
sichere Notizen
sicherer Austausch
```

### Copyright and trademark info

```text
© 2026 Roman Ivat. Freie Software unter GPL-3.0-only.
```

## Listing — it (Italiano)

### Short description

```text
Un blocco note cifrato e offline per Windows. Le tue note restano in un unico file cifrato sul tuo computer: nessun account, nessun cloud, nessun codice di rete. Invia una nota cifrata e firmata a un contatto e proteggi i backup con un codice di recupero.
```

### Description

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

### Product features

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

### Keywords

```text
note cifrate
blocco note offline
crittografia
note private
cassaforte
note sicure
scambio sicuro
```

### Copyright and trademark info

```text
© 2026 Roman Ivat. Software libero con licenza GPL-3.0-only.
```

## Listing — ja (日本語)

### Short description

```text
Windows 用のオフライン暗号化メモ帳です。ノートはお使いのコンピューター上の 1 つの暗号化ファイルに保存されます。アカウント、クラウド、ネットワーク コードはありません。1 件のノートを暗号化・署名して 1 人の連絡先に送信でき、バックアップは回復コードで保護されます。
```

### Description

```text
AgamemLock は Windows 用のオフライン暗号化メモ帳です。クラウドのメモ アプリには置きたくないもの（パスワード、個人的なメモなど）を、お使いのコンピューター上の 1 つの暗号化ファイルに保管します。

アカウントもサインインも、クラウドも同期もありません。アプリにはネットワーク コードが含まれておらず、インターネットに接続しない設計です。

保管庫はマスターパスワードでのみ開く設計で、ノートはアプリが開いている間だけメモリ上で復号されます。マスターパスワードを忘れると、保管庫は誰にも復元できません（あなたにも作者にもできません）。パスワードを書き留めて安全な場所に保管し、バックアップを作成してください。

できること:
• 最大 999 件のノートを書き、タイトルや本文で検索し、7 色のタグで整理できます。
• 1 件のノートを暗号化された .agasec ファイルとして 1 人の連絡先に送信できます。ファイルはその連絡先のためだけに暗号化され、あなたの ID 鍵で署名されます。共有パスワードは不要です。AgamemLock がファイルを送るわけではなく、ファイルはご自身で渡します。
• 保管庫全体をバックアップできます。バックアップは、開くのにそのパスワードと作成時に表示される回復コードの両方が必要になるよう暗号化されます。
• 必要に応じて、保管庫をこのコンピューターの TPM 2.0 に結び付け、保管庫ファイルが設計上、他のコンピューターで開かないようにできます。これは保管庫を開ける場所を制限するもので、2 つ目の認証要素ではありません。
• 画面キャプチャのブロックは既定で有効です。保管庫が開いている間、AgamemLock は自分のウィンドウをスクリーンショット、画面録画、画面共有から除外するよう Windows に求めます。設定でオフにできます。画面に向けたカメラは防げず、一部の環境（リモート デスクトップ、一部の仮想マシン）では利用できません。その場合はアプリが通知します。
• 保管庫はロック解除から設定した時間が経つと自動でロックされます。AgamemLock は可能な場合、コピーしたテキストをクリップボードの履歴に残さないよう Windows に求め、30 秒後または保管庫のロック時に消去します（その間に別のものをコピーした場合を除きます）。
• 緊急消去は、2 回の確認の後、保管庫とそのコピーをアプリのフォルダーから削除します。

できないこと: AgamemLock はパスワード マネージャーではありません。ブラウザーの自動入力、添付ファイル、2 段階認証コードの機能はありません。韓国語、アラビア語、ヘブライ語、タイ語、ヒンディー語のノートや、中国語の一部の文字は、そのまま保存されますが、画面では四角で表示されます。

AgamemLock は独立したセキュリティ監査を受けていません。また、脆弱性がないと保証できるソフトウェアはありません。

このアプリは無料で、サポートなしで提供されます。作者には、サポート、更新、修正、特定の機能を提供する義務も、アプリを提供し続ける義務もありません。暗号化ソフトウェアの所持と使用があなたのいる場所で合法であることを確認するのは、ご自身の責任です。AgamemLock で保存・共有する内容と、その合法的な使用については、ご自身の責任です。作者は、あなたのメモや送信するファイルにアクセスすることも、それらを管理することもできません。

AgamemLock は GNU General Public License バージョン 3 に基づく、フリーでオープンソースのソフトウェアです。ソースコードは公開されており、無保証で提供されます。

発行元は、あなたのノート、パスワード、鍵にアクセスできません。マスターパスワードを忘れた場合や、バックアップのパスワードまたは回復コードを失った場合、そのデータは発行元を含め誰にも復元できません。お使いのデバイスと Windows アカウントの安全を守るのは、ご自身の責任です。

アンインストールの前に: アプリをアンインストールすると保管庫も削除されます。先にバックアップを作成し、TPM 保護が有効な場合は無効にしてください。

対応言語: 英語、スペイン語、ウクライナ語、ドイツ語、イタリア語、日本語。
```

### Product features

```text
オフライン: アカウント、クラウド、同期、ネットワーク コードなし
お使いのコンピューター上の 1 つの暗号化された保管庫ファイル。マスターパスワードでのみ開く設計
最大 999 件のノート、タイトルと本文の検索、7 色のタグ
署名付きの暗号化 .agasec ファイルで、1 件のノートを 1 人の連絡先に送信
パスワードと回復コードで暗号化されたバックアップ
このコンピューターの TPM 2.0 への結び付け（任意）
保管庫が開いている間の画面キャプチャのブロック（既定で有効、設定でオフにできます）
自動ロックと、コピーしたテキストの 30 秒後のクリップボードからの消去
2 回の確認による緊急消去
英語、スペイン語、ウクライナ語、ドイツ語、イタリア語、日本語
```

### Keywords

```text
暗号化メモ
オフラインメモ帳
暗号化
プライベートメモ
保管庫
安全なメモ
安全な交換
```

### Copyright and trademark info

```text
© 2026 Roman Ivat. Free software under GPL-3.0-only.
```
