# Translation review — 日本語

This file is the 日本語 interface and Store listing laid out for a reviewer:
below the marker, every catalogue key with the English beside it, then the
listing field by field. That part is generated from `src/i18n/ja.rs` and
`packaging/STORE_LISTING.md` and checked against them on every test run
(`release::the_translation_review_files_are_current`); these notes above it
are kept as written. `I18N-02` stays open until a native speaker has read it.

## Review

**2026-12-22, catalogue — two new keys, `lock_title_not_saved` and `lock_file_window_open`.** What the lock screen says when a lock saved the text being edited but could not use its new title (`BUG-35`), and when the vault locked with one of Windows' file windows still open (`SEC-03`). Machine-checked for meaning against the English; terminology from this catalogue; part of the native-speaker review (`I18N-02`).

**2026-12-21, catalogue — two new keys, `window_failed` and `core_destination_is_vault`.** The message box shown when the application's window cannot be created (`BUG-21`), and the refusal to save a backup or an exchange file over the vault in use (`BUG-22`). Machine-checked for meaning against the English; terminology from this catalogue; part of the native-speaker review (`I18N-02`).

**2026-12-15, catalogue and Store listing — screen-capture protection on by default (`N3`, owner's decision of that date).** A new vault now starts with screen-capture protection on, and it can be turned off in Settings; every text that said it was off by default now says so. Changed in the catalogue: `wiki_4_9_text` (the Features wiki's Screenshot prevention line). English: "Off by default; when on, captures leave this window out." → "On by default, can be turned off in Settings; left out of captures." Before: 「既定は無効。有効にするとキャプチャから除外します。」 After: 「既定で有効。設定でオフにできます。キャプチャから除外。」 「キャプチャから除外。」 is the short form of the earlier 「キャプチャから除外します。」, so the line fits one row with the new default and the Settings clause. Changed in the Store listing: the description's screen-capture bullet — now on by default, AgamemLock *asks* Windows to leave its window out (design wording, as the clipboard bullet already said it), and it can be turned off in Settings; the camera and remote-desktop / virtual-machine limits are kept word for word: 「画面キャプチャのブロックは既定で有効です。… AgamemLock は自分のウィンドウをスクリーンショット、画面録画、画面共有から除外するよう Windows に求めます。設定でオフにできます。…」; and the product feature: 「保管庫が開いている間の画面キャプチャのブロック（既定で有効、設定でオフにできます）」. No other key changed. Fits measured (`window::tests::every_shipped_language_fits_every_slot`, every Wiki line one row in all six languages); the listing limits by `release::the_store_listing_fits_the_fields_it_is_pasted_into`. Machine-checked for meaning; part of the native-speaker review (`I18N-02`).

**2026-12-08, Store listing — two disclaimers in the description (`DIS-01`, owner's decision (a)).** A new paragraph after the "not audited" one: the app is free and provided without support or any obligation to update it, and the user is responsible for the lawfulness of encryption software where they are. The English is the approved wording of the 2026-12-07 terms (sections 8 and 12), word for word; the translation uses this listing's own words for the app and the author. Machine-checked for meaning; part of the native-speaker review (`I18N-02`).

**2026-12-08, catalogue — Get takes only `.agasec` (`IMP-01`).** The single-note `.agamemlock` import is gone, and with it 14 keys (the Import note window, its busy and wait lines, its status lines and two core messages). One new key, `status_get_vault_file`: the status line when a vault-format file is picked in Get. English: "This is a vault file, not an .agasec exchange file. To open a backup, use Restore vault." Translation: «これは保管庫のファイルで、.agasec 交換ファイルではありません。バックアップは「保管庫を復元」を使ってください。» `wiki_3_2_text` (the Features wiki's Get line) no longer names an `.agamemlock` note export: English "Opens an .agasec exchange file.", translation «.agasec 交換ファイルを開きます。» Terms from this catalogue (`settings_restore`, `core_exchange_too_large`). Machine-checked for meaning; part of the native-speaker review (`I18N-02`).

**2026-12-08, catalogue — design, not outcome, in `wiki_3_1_text` (`CLM-02`).** The Features wiki's Send line said who alone can open an exchange file; like `about_5_text` on 2026-12-07, it now says what the file is encrypted for. English: "Writes the note to a file only one contact can open." → "Writes the note to a file encrypted for one contact." Before: «ノートを、1人の連絡先だけが開けるファイルにします。» After: «ノートを、1人の連絡先のために暗号化したファイルにします。» Machine-checked for meaning; part of the native-speaker review (`I18N-02`).

**2026-12-07, catalogue — one new key, `selftest_failed`.** The message box a failed startup self-test now shows before the process exits (until then the window vanished without a word). Machine-checked for meaning against the English; terminology from this catalogue (vault, Microsoft Store); part of the native-speaker review.

**2026-12-07, catalogue — button names without "Secure" (owner's decision).** `send_title` ("Send Note"), `safety_secure_delete` ("Delete") and `leftovers_delete_all` ("Delete All") dropped the word for "securely"; each translation now uses this catalogue's own words for "send", "note" and "delete" (`send_button`, `delete_button`), so the same action has the same name everywhere. Fits measured; part of the native-speaker review.

**2026-12-07, catalogue — design, not outcome, in three strings.** On the same instructions, and against the new English: `about_5_text` says an `.agasec` note is encrypted for the contact's key alone (was: opened only with their key); `recovery_code_intro` says the backup is encrypted with its password and this code (was: opens only with them), keeping disclaimer 1's "not even the author"; `status_safety_deleted` says the safety copy was overwritten and deleted (was: securely deleted — on SSD/NVMe the overwrite cannot reach the drive's own older copies, as `CLM-01` already says for notes). Machine-checked for meaning; fits measured by the fit tests; part of the native-speaker review.

**2026-12-07, Store listing — honest claims, user responsibility and copyright only.** On the owner's instructions of that date (pre-release audit), and against the English: (1) sentences that stated who can open a vault, a backup or an `.agasec` file as an outcome now state it as design ("by design", "is encrypted for that contact alone", "is encrypted so that opening it needs both"), and "never connects to the internet" became "is built not to connect"; (2) every description gained the user-responsibility paragraph (the publisher has no access to notes, passwords or keys; a forgotten master password or a lost backup password or recovery code is unrecoverable by anyone, the publisher included; the device and the Windows account are the user's to keep secure), checked in every language by `release::every_description_states_the_users_responsibility`; (3) the copyright field is the copyright line only — the English Windows trademark legend was removed. "Publisher" is rendered as the word the Microsoft Store itself uses for the listing's publisher in this language. These sentences are machine-checked for meaning only and are part of the native-speaker review (`I18N-02`). The security and legal sentences are now checked against `packaging/PRIVACY.md` and the Microsoft Store Standard Application License Terms (`LIC-03`, decision (a)): the product's own end-user terms were withdrawn.

**2026-12-06, fidelity review against the English (outcome 9).** This pass is mandatory before the first submission; under decision `D8`, the native-speaker review follows after it.

Scope: every key in `src/i18n/ja.rs`, 625 strings and 3 plurals, and every field of the listing in `packaging/STORE_LISTING.md`. Each was checked against the English source, without relying on the earlier verdicts below, for:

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

Verdict: Accurate and natural; the polite register is consistent. The faults were dropped clauses (about_3_text «neither opens it alone», «not a backup», «export», «instead»). Four strings keep a note-style ending because the polite form does not fit.

### Changed in the catalogue (2026-12-06)

| Key | Before | After | Why |
|---|---|---|---|
| `err_restore_from_live_vault` | そのファイルは現在の保管庫です。復元するバックアップファイルを選んでください。 | これはバックアップではなく現在の保管庫です。復元元のバックアップを選んでください。 | Dropped 'not a backup'. |
| `recovery_code_not_copied` | コードをコピーできませんでした。書き留めてください。 | コードをコピーできませんでした。かわりに書き留めてください。 | Dropped 'instead'. (Kana かわり: the bundled Japanese subset has no 代.) |
| `wiki_3_2_text` | .agasec ファイルや .agamemlock ノートを開きます。 | .agasec ファイルや、エクスポートした .agamemlock ノートを開きます。 | Dropped 'export'. |
| `about_3_text` | XChaCha20-Poly1305 と Argon2id（試行ごとに256 MiB）。バックアップには専用パスワードと回復コードの両方が必要です。 | XChaCha20-Poly1305 と Argon2id（試行ごとに256 MiB）。バックアップには専用パスワードと回復コードが必要で、どちらか一方だけでは開けません。 | Dropped 'neither opens it alone'. |
| `capture_enter_enable` | 防ぐにはマスターパスワードを入力： | 画面キャプチャを防ぐにはマスターパスワードを入力： | '防ぐには' had no object. |
| `capture_enter_disable` | 許可するにはマスターパスワードを入力： | 画面キャプチャを許可するにはマスターパスワードを入力： | '許可するには' had no object. |
| `capture_allowing` | 許可すると、このウィンドウはノートごとキャプチャや共有が可能になります。 | 許可すると、スクリーンショット、録画、画面共有にこのウィンドウがノートごと表示されます。 | Dropped screenshots, recordings and screen sharing. |
| `core_exchange_replay_window` | タイムスタンプが ±7 日の再送防止期間外です | メッセージのタイムスタンプが ±7 日の再送防止期間外です | Dropped 'message'. |

### Changed in the Store listing (2026-12-06)

| Field | Before | After | Why |
|---|---|---|---|
| Description | コピーしたテキストはクリップボードの履歴に残らず、30 秒後または保管庫のロック時に消去されます。 | AgamemLock はコピーしたテキストをクリップボードの履歴に残さないよう Windows に求め、30 秒後または保管庫のロック時に消去します。 | Same correction as English. |

### Changed in the catalogue (2026-12-07, owner's decisions)

Roman's decisions of 2026-12-07 (`WARN-01` (б), `WARN-02` (б), `CLM-01` (б), `I18N-04` (в) for the status line, disclaimers 1, 3 and 5). Every new or changed string was translated from the new English, checked for the same meaning and measured by the fit tests named above, and fits in full; nothing was shortened away.

| Key | Before | After | Why |
|---|---|---|---|
| `create_warning` | ⚠ パスワードは復元できません。安全な場所に書き留めてください。 | ⚠ パスワードは復元できません。安全な場所に書き留めてください。パスワードがなければ、作者を含め誰も保管庫を開けません。 | `WARN-02` (б): the English adds «Nobody, not even the author, can open the vault without it.» |
| `create_understand` | 理解しました。パスワードを保存しました。 | マスターパスワードがなければ、作者を含め誰もこの保管庫を復元できないことを理解しました。 | Disclaimer 1: the existing acknowledgement box now says «I understand that nobody, not even the author, can recover this vault without the master password.» (owner's choice of 2026-12-07: reword the box rather than add a second one, which the create screen has no room for). |
| `status_outdated_contacts` | ⚠ 古い鍵形式の連絡先があります。ID → 連絡先で追加し直してください。 | ⚠ 古い鍵の連絡先があります。ID → 連絡先で追加し直してください。 | `I18N-04` (в): the English was shortened so the full translation fits the status line, then re-translated. |
| `change_pw_warning` | ⚠ 新しいパスワードは復元できません。安全な場所に書き留めてください。 | ⚠ 新しいパスワードは復元できません。安全な場所に書き留めてください。パスワードがなければ、作者を含め誰も保管庫を開けません。 | `WARN-02` (б): the English adds «Nobody, not even the author, can open the vault without it.» |
| `recovery_code_intro` | バックアップは、そのパスワードとこのコードの両方がないと開けません。どちらかを失うと、誰にも開けません。私たちにもです。 | バックアップは、そのパスワードとこのコードの両方がないと開けません。どちらかを失うと、誰にも開けません。作者にもです。 | `WARN-02` (б): «us» → «the author»; the terms name one individual author. |
| `backup_uninstall_warning` | — | AgamemLock をアンインストールすると保管庫も削除されます。かけがえのないデータを保管庫だけに置かず、バックアップを別の場所に保管してください。 | New key. `WARN-01` (б) and disclaimer 3, on the recovery-code step of *Back up vault* (owner's choice of 2026-12-07: `backup_intro` could not take it without moving its window). |
| `backup_created_notice` | バックアップを作成。これも以前のものも、個別のパスワードとコードで開きます。 | バックアップを作成しました。以前のものも個別のパスワードとコードで開けます。 | `I18N-04` (в): the English was shortened so the full translation fits the status line, then re-translated. «作成しました» now fits: the former slot conflict is closed. |
| `note_deleted_notice` | ノートを削除。SSD/NVMe の消去保証はディスク全体の暗号化（BitLocker）時のみ。 | ノートを削除。SSD/NVMe の古いコピーはディスク全体の暗号化でのみ読めなくなります。 | `CLM-01` (б): no «guaranteed»; full-disk encryption keeps old copies unreadable rather than erasing them. «(BitLocker)» dropped by the owner's choice of 2026-12-07, so every language fits in full. |
| `status_unchargeable` | 保管庫ファイルに書き込めず、この試行は記録されません。アクセスを直して再試行。 | 保管庫に書き込めないため試行は記録されません。アクセスを直して再試行してください。 | `I18N-04` (в): the English was shortened so the full translation fits the status line, then re-translated. The polite full form «再試行してください» now fits: the former slot conflict is closed. |
| `save_session_incomplete` | 保存に失敗：保管庫のセッションが不完全です。ロックして解除し、再試行してください。 | 保存に失敗：保管庫のセッションが不完全です。ロック、解除して再試行してください。 | `I18N-04` (в): the English was shortened so the full translation fits the status line, then re-translated. |
| `send_outdated_key` | 送信できません：連絡先の鍵形式が古いです。ID → 連絡先で追加し直してください。 | 送信できません：連絡先の鍵が古いです。ID → 連絡先で追加し直してください。 | `I18N-04` (в): the English was shortened so the full translation fits the status line, then re-translated. |
| `wiki_3_note` | — | AgamemLock はファイルを一切送信しません。送るのも連絡先の確認もご自身で行います。 | New key. Disclaimer 5, in the Wiki's Exchange section as an unlabelled row (owner's choice of 2026-12-07; the section gap went from 3 to 2 px so the page keeps its sections). |
| `err_backup_job_out_status` | 別の操作がまだ実行中です。終わってから保管庫をバックアップしてください。 | 別の操作を実行中です。終わったら保管庫をバックアップしてください。 | `I18N-04` (в): the English «Another operation is still running. Wait for it to finish, then …» became «Another operation is running. When it finishes, …», so every language fits in full; re-translated. Spacing between kana and Latin kept as elsewhere in the catalogue («終わったら TPM»). |
| `err_change_password_job_out_status` | 別の操作がまだ実行中です。終わってからマスターパスワードを変更してください。 | 別の操作を実行中です。終わったらマスターパスワードを変更してください。 | As above. |
| `err_enable_tpm_job_out_status` | 別の操作がまだ実行中です。終わってから TPM 保護を有効にしてください。 | 別の操作を実行中です。終わったら TPM 保護を有効にしてください。 | As above. |
| `err_disable_tpm_job_out_status` | 別の操作がまだ実行中です。終わってから TPM 保護を無効にしてください。 | 別の操作を実行中です。終わったら TPM 保護を無効にしてください。 | As above. |
| `err_enable_capture_job_out_status` | 別の操作がまだ実行中です。終わってから画面キャプチャを防いでください。 | 別の操作を実行中です。終わったら画面キャプチャを防いでください。 | As above. |
| `err_disable_capture_job_out_status` | 別の操作がまだ実行中です。終わってから画面キャプチャを許可してください。 | 別の操作を実行中です。終わったら画面キャプチャを許可してください。 | As above. |

### Changed in the Store listing (2026-12-07)

| Field | Before | After | Why |
|---|---|---|---|
| Description | — | AgamemLock は独立したセキュリティ監査を受けていません。また、脆弱性がないと保証できるソフトウェアはありません。 | Disclaimer 2: new paragraph after «What it is not», the English «AgamemLock has not undergone an independent security audit, and no software can be guaranteed free of vulnerabilities.» The same sentence is in the warranty section of the terms. |

### Slot conflicts (reported, not shortened)

- `about_2_text`: «通信コード・ネット・アカウント・クラウド・テレメトリなし。» is a telegraphic list. The full sentence takes two lines in About. Not covered by the decision of 2026-12-07, which ruled on the status line and the header buttons only; left for the native-speaker review (`I18N-02`).
- `restore_new_pw_intro`: «以前のままでも可。» is note style. «以前のものでもかまいません» takes two lines where the English takes one. Not covered by the decision of 2026-12-07; left for `I18N-02`.

Closed on 2026-12-07 by `I18N-04` (в): `backup_created_notice` and `status_unchargeable` (see the table above).

### Checked and kept

- The listing's «できないこと» («what it cannot do») for «What it is not» is close but not exact. Left for the native reviewer.
- `wiki_5_2_label` «禁止» (forbidden) for «Never»: the meaning is the same in context.

### Still for a native speaker (`I18N-02`, after the first submission)

- Every conflict above.
- `about_3_text`: the sentence now carries «どちらか一方だけでは開けません» and fits; check that it reads naturally.
- The listing's «できないこと».

**2026-12-06, independent review.** A reviewer with no part in the
translation (a fresh agent) read every key and the listing against the
register and glossary in `src/i18n/ja.rs`, for correctness, natural
phrasing, glossary consistency, plural forms and placeholders, and for every
security or honest-claims sentence keeping the English meaning exactly. The
fixes were applied and the fit, completeness, placeholder and glyph tests run
again (`window::tests::every_shipped_language_fits_every_slot`,
`main_window::tests::every_status_message_fits_one_line`,
`note_list::tests::header_labels_paint_inside_their_buttons_in_every_state`,
`i18n::tests`): all pass.

Verdict: High quality and faithful: every security statement in the interface keeps the English meaning; one wrong word, one self-contradicting status line and two qualifiers dropped in the listing — fixed below.

### Changed in the catalogue

Every string of this language changed in this review pass (against commit
`82529f91`, Part 2 of the release work), with the reason. Strings that grew
were measured by the fit tests.

| Key | Before | After | Why |
|---|---|---|---|
| `tpm_backup_first` | ⚠  有効にする前にバックアップを作成してください。チップを失ったり有効化が中断されたりしたとき、唯一の戻り道です。 | ⚠  有効にする前にバックアップを作成してください。チップを失ったり有効化が中断されたりしたとき、唯一の復旧方法です。 | 戻り道 was unidiomatic |
| `tpm_not_second_factor` | ロック解除で追加の入力はありません。この結び付けは保管庫を開ける場所を制限するもので、第二の要素ではなく、この Windows アカウントで動くどのプログラムも利用できます。 | ロック解除で追加の入力はありません。この結び付けは保管庫を開ける場所を制限するもので、第二の認証要素ではなく、この Windows アカウントで動くどのプログラムも利用できます。 | 要素 alone was vague; the listing says 認証要素 |
| `backup_created_notice` | バックアップを作成。これも以前のものも、各自のパスワードとコードで開きます。 | バックアップを作成。これも以前のものも、個別のパスワードとコードで開きます。 | 各自 means "each person", wrong for files |
| `status_malformed_file` | 読み取れない AgamemLock ファイルです：破損、不完全、または別の種類です。 | AgamemLock ファイルとして読み取れません：破損、不完全、または別の種類です。 | said it *is* an AgamemLock file, then "another kind" |
| `id_contact_name_hint` | 連絡先の名前… | 連絡先の名前（英字、数字） | `I18N-03`: the hint names the characters the field accepts |
| `about_4_text` | 任意。保管庫をこのコンピューターの TPM 2.0 に結び付けます。開ける場所を制限するもので、第二の要素ではありません。 | 任意。保管庫をこのコンピューターの TPM 2.0 に結び付けます。開ける場所を制限するもので、第二の認証要素ではありません。 | same as tpm_not_second_factor |
| `note_save` | — | 保存 | 3.5: new key for the header `[Save]`; short form where the full word overflows |

### Changed in the Store listing

- Short description: the one-note-to-one-contact limit was dropped → 1 件のノートを 1 人の連絡先に.
- Feature 5: "only" was dropped → パスワードと回復コードの両方がないと開かないバックアップ.
- 内容 → 本文 (the interface's word for content); オフ → 無効 (the interface's pair).
- Keywords: オフラインメモ帳 as one keyword; 安全な交換 added.

### Suggested and not applied

- core_interrupted_save_not_moved, wiki_6_2_label/wiki_6_6_label, strength_too_short, restore_new_pw_intro, wiki_1_6_text, shortcut_escape, id_max_contacts, wiki_3_2_text: phrasing, longer, and some need characters the subset font may lack; left for the native reviewer.

### For a native speaker

- メモリー (interface) vs メモリ (listing): pick Microsoft's current term.
- Spacing between half-width and full-width characters, and half- vs full-width parentheses, are mixed in the interface; one convention.
- パスワードは復元できません — 回復 for a forgotten password?
- `strength_fair` まあまあ is colloquial.
- この PC next to コンピューター elsewhere (the English switches too).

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

From `src/i18n/en.rs` and `src/i18n/ja.rs`, in catalogue order. A plural lists each form the language uses (one, few, many, other) on a line of its own.

| Key | English | 日本語 |
|---|---|---|
| `lock_password_hint` | Password | パスワード |
| `lock_open_vault` | Open vault | 保管庫を開く |
| `lock_verifying_notice` | Verifying this build's cryptography before anything is opened. | 何かを開く前に、このビルドの暗号を検証しています。 |
| `lock_verifying_button` | Verifying cryptography… | 暗号を検証中… |
| `lock_restore_from_backup` | Restore from Backup | バックアップから復元 |
| `lock_create_new_vault` | Create New Vault | 新しい保管庫を作成 |
| `lock_enter_password` | Enter password | パスワードを入力してください |
| `lock_vault_not_found` | Vault not found: {error} | 保管庫が見つかりません：{error} |
| `lock_quit` | Quit | 終了 |
| `locking_title` | Locking… | ロック中… |
| `locking_detail` | Waiting for an operation on the vault to finish. The vault locks as soon as it has. | 保管庫の操作が終わるのを待っています。終わりしだいロックされます。 |
| `replace_title` | Replace existing vault | 既存の保管庫を置き換える |
| `replace_exists` | ⚠ A vault already exists. | ⚠ 保管庫はすでに存在します。 |
| `replace_body` | Creating a new vault will REPLACE the current vault. The old vault will be overwritten with zeros and deleted. | 新しい保管庫を作成すると、現在の保管庫が置き換えられます。古い保管庫はゼロで上書きされ、削除されます。 |
| `replace_back_up_first` | Back it up first if you still need its contents. | 中身がまだ必要なら、先にバックアップしてください。 |
| `replace_type_word` | Type {word} to proceed: | 続行するには {word} と入力してください： |
| `replace_delete_and_create` | Delete and Create New | 削除して新規作成 |
| `replace_could_not_remove` | Could not remove vault: {error} | 保管庫を削除できませんでした：{error} |
| `replace_no_vault_folder` | vault directory not found | 保管庫フォルダーが見つかりません |
| `replace_overwrite_failed` | secure overwrite failed: {error} | 安全な上書きに失敗しました：{error} |
| `create_heading` | New vault | 新しい保管庫 |
| `create_name_hint` | Vault name (a–z, A–Z, 0–9, hyphen) | 保管庫名（英字、数字、ハイフン） |
| `create_password_hint` | New password | 新しいパスワード |
| `create_confirm_hint` | Confirm password | パスワードの確認 |
| `create_warning` | ⚠ Your password CANNOT be recovered. Write it down in a safe place. Nobody can open the vault without it. | ⚠ パスワードは復元できません。安全な場所に書き留めてください。パスワードがなければ、誰も保管庫を開けません。 |
| `create_understand` | I understand that nobody can recover this vault without the master password. | マスターパスワードがなければ、誰もこの保管庫を復元できないことを理解しました。 |
| `create_vault_button` | Create vault | 保管庫を作成 |
| `create_back_to_sign_in` | ← Back to sign in | ← サインインに戻る |
| `create_name_required` | Vault name is required | 保管庫名が必要です |
| `create_name_invalid` | Vault name: a–z, A–Z, 0–9, hyphen only (max 20 chars) | 保管庫名：英字、数字、ハイフンのみ（最大20文字） |
| `create_mismatch` | Passwords do not match | パスワードが一致しません |
| `create_exists` | Vault already exists. Unlock it with your password. | 保管庫はすでに存在します。パスワードでロックを解除してください。 |
| `create_failed` | Failed to create vault: {error} | 保管庫を作成できませんでした：{error} |
| `status_vault_created` | Vault created | 保管庫を作成しました |
| `status_outdated_contacts` | ⚠ Some contacts have outdated keys. Re-add them in Identity → Contacts. | ⚠ 古い鍵の連絡先があります。ID → 連絡先で追加し直してください。 |
| `status_cannot_open_file` | Cannot open file: {error} | ファイルを開けません：{error} |
| `status_identity_first` | Set up an identity first to open .agasec files. | .agasec ファイルを開くには、先に ID を設定してください。 |
| `busy_opening` | Opening… | 開いています… |
| `busy_creating` | Creating… | 作成中… |
| `busy_restoring` | Restoring… | 復元中… |
| `busy_encrypting` | Encrypting… | 暗号化中… |
| `busy_changing` | Changing… | 変更中… |
| `busy_enabling` | Enabling… | 有効化中… |
| `busy_disabling` | Disabling… | 無効化中… |
| `password_recommendation` | Recommended: a passphrase of 16+ characters you can remember. | 推奨：覚えられる16文字以上のパスフレーズ。 |
| `settings_title` | Settings | 設定 |
| `delete_leftovers_label` | Delete leftover files | 残存ファイルを削除 |
| `wipe_name` | Wipe | 消去 |
| `delete_confirm_label` | Yes, I understand — this vault will be permanently deleted and cannot be recovered. | はい、理解しました。この保管庫は完全に削除され、復元できません。 |
| `change_password_title` | Change Master Password | マスターパスワードの変更 |
| `change_pw_warning` | ⚠ The new password cannot be recovered. Write it down somewhere safe. Nobody can open the vault without it. | ⚠ 新しいパスワードは復元できません。安全な場所に書き留めてください。パスワードがなければ、誰も保管庫を開けません。 |
| `new_note_empty_title` | Enter a title first. | 先にタイトルを入力してください。 |
| `wipe_title` | ⚠ Panic Wipe | ⚠ 緊急消去 |
| `wipe_final_title` | ⚠ Final Confirmation | ⚠ 最終確認 |
| `tag_names_title` | Tag Names | タグ名 |
| `restore_password_title` | Restoring vault | 保管庫の復元 |
| `restore_empty_password` | Enter the backup's password first. | 先にバックアップのパスワードを入力してください。 |
| `restore_safety_note` |    A safety backup will be created automatically. |    退避コピーが自動的に作成されます。 |
| `restore_new_password_title` | Set new vault password | 保管庫の新しいパスワード |
| `restore_new_pw_intro` | Set the password this device opens the vault with. Reusing the old one is fine. | このデバイスで保管庫を開くパスワードを設定します。以前のままでも可。 |
| `restore_new_pw_warning` | ⚠  This password cannot be recovered. Write it down. | ⚠  このパスワードは復元できません。書き留めてください。 |
| `restore_understand` | I understand that nobody can recover this password. | 誰もこのパスワードを復元できないことを理解しました。 |
| `backup_password_title` | Back up vault | 保管庫のバックアップ |
| `backup_intro` | A backup opens on any computer, so it has no hardware protection: someone with a copy still needs its own password and the recovery code shown next. Reusing your master password is allowed, but anyone who learns it could open your vault as well. | バックアップはどのコンピューターでも開けるため、ハードウェアによる保護はありません。コピーを持つ人には、その専用パスワードと、次に表示される回復コードが必要です。マスターパスワードの再利用もできますが、それを知った人はあなたの保管庫も開けることになります。 |
| `backup_warning` | ⚠  This password cannot be recovered. Write it down. | ⚠  このパスワードは復元できません。書き留めてください。 |
| `backup_continue_label` | Choose location… | 保存先を選択… |
| `recovery_code_title` | Backup recovery code | バックアップの回復コード |
| `recovery_code_intro` | The backup is encrypted with its password and this code. Lose either and nobody can open it. | バックアップは、そのパスワードとこのコードの両方で暗号化されています。どちらかを失うと、誰にも開けません。 |
| `backup_uninstall_warning` | Uninstalling AgamemLock deletes the vault, so the vault should not be the only copy of data you cannot replace: keep a backup somewhere else. | AgamemLock をアンインストールすると保管庫も削除されます。かけがえのないデータを保管庫だけに置かず、バックアップを別の場所に保管してください。 |
| `recovery_code_keep_apart` | Keep the code away from the backup file: stored together, the code protects nothing. | コードはバックアップファイルと別の場所に保管してください。一緒に置くと、コードは何も守りません。 |
| `recovery_code_ack` | I have saved this recovery code somewhere safe, away from the backup file. | 回復コードを、バックアップファイルとは別の安全な場所に保存しました。 |
| `recovery_code_copy_label` | Copy | コピー |
| `create_backup_label` | Create backup | バックアップを作成 |
| `safety_copy_title` | Safety copy | 退避コピー |
| `copy_path_label` | Copy path | パスをコピー |
| `enable_tpm_title` | Enable TPM Protection | TPM 保護を有効にする |
| `disable_tpm_title` | Disable TPM Protection | TPM 保護を無効にする |
| `tpm_unrecoverable_warning` | ⚠  Disable TPM before moving this vault to a different machine, reinstalling Windows or uninstalling. If the TPM key is lost, the vault cannot be recovered. | ⚠  この保管庫を別のコンピューターへ移す前、Windows を再インストールする前、またはアンインストールする前に TPM を無効にしてください。TPM の鍵を失うと、保管庫は復元できません。 |
| `promote_save_title` | Replace the vault? | 保管庫を置き換えますか？ |
| `promote_save_live_shut` | The vault file now in place does not open with the password you typed. | 現在の保管庫ファイルは、入力したパスワードでは開きません。 |
| `promote_save_other_opens` | A file left beside it by a save that was interrupted does open with it. | 中断された保存がその隣に残したファイルは、そのパスワードで開きます。 |
| `promote_save_what_happens` | Continuing puts that file in place as your vault. | 続行すると、そのファイルが保管庫になります。 |
| `promote_save_kept` | The vault now in place is not deleted. It is kept in the same folder as vault-safety-<date-time>.agamemlock, and Restore from Backup (Ctrl+Shift+R) opens it with the password it already had. | 現在の保管庫は削除されません。同じフォルダーに vault-safety-<日時>.agamemlock として残り、「バックアップから復元」（Ctrl+Shift+R）で元のパスワードで開けます。 |
| `promote_save_way_out` | If you did not expect this, choose Cancel. Nothing is changed and you can try another password. | 予期していなかった場合は「キャンセル」を選んでください。何も変更されず、別のパスワードを試せます。 |
| `promote_save_confirm` | Replace the vault | 保管庫を置き換える |
| `promote_save_cancel` | Cancel | キャンセル |
| `strength_very_weak` | Very weak | 非常に弱い |
| `strength_weak` | Weak | 弱い |
| `strength_fair` | Fair | まあまあ |
| `strength_good` | Good | 良い |
| `strength_strong` | Strong | 強い |
| `strength_too_short` | Too short | 短すぎ |
| `strength_medium` | Medium | 普通 |
| `settings_autolock` | Auto-lock timeout: | 自動ロック： |
| `common_save` | Save | 保存 |
| `settings_master_password` | Master Password | マスターパスワード |
| `settings_tpm` | TPM Protection | TPM 保護 |
| `settings_disable_tpm` | Disable TPM | TPM を無効化 |
| `settings_enable_tpm` | Enable TPM | TPM を有効化 |
| `settings_no_tpm` | TPM 2.0 not detected on this machine. | このコンピューターに TPM 2.0 が見つかりません。 |
| `settings_tag_names` | Tag Names | タグ名 |
| `settings_language` | Language: | 言語： |
| `language_hover` | Interface language | 表示言語 |
| `settings_backup` | Backup vault | 保管庫をバックアップ |
| `settings_restore` | Restore vault | 保管庫を復元 |
| `leftovers_none` | Leftover vault files: none beside your vault. | 残存ファイル：保管庫の横にはありません。 |
| `leftovers_restore` | Complete copies open with Restore. | 完全なコピーは「復元」で開けます。 |
| `leftovers_delete_all` | Delete All | すべて削除 |
| `chpw_current` | Current password: | 現在のパスワード： |
| `chpw_current_hint` | Current password… | 現在のパスワード… |
| `common_new_password` | New password: | 新しいパスワード： |
| `common_new_password_hint` | New password… | 新しいパスワード… |
| `chpw_confirm` | Confirm new password: | 新しいパスワードの確認： |
| `chpw_confirm_hint` | Confirm new password… | 新しいパスワードの確認… |
| `chpw_button` | Change Password | パスワードを変更 |
| `delete_title` | Confirmation | 確認 |
| `delete_question` | Delete permanently? | 完全に削除しますか？ |
| `delete_cannot_undo` | This action cannot be undone. | この操作は元に戻せません。 |
| `delete_button` | Delete | 削除 |
| `unsaved_title` | Unsaved Changes | 未保存の変更 |
| `unsaved_question` | Save this note before switching? | 切り替える前にこのノートを保存しますか？ |
| `unsaved_detail` | This note has changes that are not in the vault yet. | このノートには、まだ保管庫にない変更があります。 |
| `unsaved_discard` | Discard | 破棄 |
| `new_note_title` | New note | 新しいノート |
| `new_note_hint` | Title… | タイトル… |
| `new_note_create` | Create | 作成 |
| `wipe_destroys` | This will permanently destroy the vault. | 保管庫を完全に破壊します。 |
| `wipe_what` | Every vault file in the vault folder is destroyed and deleted, whatever its name: the vault, its safety copies, partly written files, and backups saved there. Each is overwritten three times — a very large file, in the part that unlocks it. Other files in the folder are left alone. This cannot be undone: your notes will be gone forever. | 保管庫フォルダー内の保管庫形式のファイルは、名前にかかわらずすべて破壊・削除されます：保管庫、その退避コピー、書きかけのファイル、そこに保存したバックアップ。各ファイルは3回上書きされます（非常に大きなファイルはロックを解除する部分）。フォルダー内のほかのファイルには触れません。元に戻せません。ノートは永久に失われます。 |
| `wipe_not_copies` | ⚠  Copies you saved elsewhere — another folder, a USB stick, cloud storage — are NOT reached. | ⚠  ほかの場所（別のフォルダー、USB メモリー、クラウド）に保存したコピーには及びません。 |
| `wipe_forever` | Wipe Forever | 完全に消去 |
| `wipe_sure` | Are you absolutely sure? | 本当によろしいですか？ |
| `wipe_all_notes` | This will permanently destroy ALL notes in this vault. | この保管庫のすべてのノートを完全に破壊します。 |
| `wipe_cannot_undo` | This action CANNOT be undone. | この操作は元に戻せません。 |
| `wipe_permanently` | ⚠ Permanently Wipe | ⚠ 完全に消去 |
| `name_title` | Name your vault | 保管庫に名前を付ける |
| `name_without` | Your vault was created without a name. | 保管庫は名前なしで作成されました。 |
| `name_give` | Give it a name (a–z, A–Z, 0–9, hyphen, max 20 chars): | 名前を付けてください（a–z、A–Z、0–9、ハイフン、最大20文字）： |
| `name_hint` | Vault name… | 保管庫名… |
| `name_save` | Save name | 名前を保存 |
| `name_skip` | Skip | スキップ |
| `restore_replaces` | ⚠  This will REPLACE your current vault. | ⚠  現在の保管庫が置き換えられます。 |
| `common_backup_password` | Backup password: | バックアップのパスワード： |
| `common_backup_password_hint` | Backup password… | バックアップのパスワード… |
| `restore_code` | Recovery code: | 回復コード： |
| `restore_code_hint` | Recovery code… | 回復コード… |
| `restore_button` | Restore | 復元 |
| `common_confirm_password` | Confirm password: | パスワードの確認： |
| `common_confirm_password_hint` | Confirm password… | パスワードの確認… |
| `safety_kept_here` | The vault you replaced was kept here: | 置き換えた保管庫はここに保存されています： |
| `safety_complete` | ⚠  It is a complete encrypted vault, openable with the old password — including one you have just changed away from. | ⚠  これは完全な暗号化保管庫で、古いパスワード（変更したばかりのものを含む）で開けます。 |
| `safety_keep_until` | Keep it until you have confirmed the restored vault opens and holds what you expect, then delete it. | 復元した保管庫が開き、期待どおりの内容であることを確認するまで保管し、その後削除してください。 |
| `safety_to_open` | To open one: Restore from Backup and pick this file. | 開くには：「バックアップから復元」でこのファイルを選択します。 |
| `safety_secure_delete` | Delete | 削除 |
| `safety_keep` | Keep | 残す |
| `tpm_binds` | TPM Protection binds this vault to this computer's TPM security chip. | TPM 保護は保管庫をこの PC の TPM セキュリティチップに結び付けます。 |
| `tpm_must_disable` | ⚠  You MUST disable TPM Protection before moving this vault to another computer. If you do not, you will be locked out permanently. | ⚠  この保管庫を別のコンピューターへ移す前に、必ず TPM 保護を無効にしてください。そうしないと、永久にアクセスできなくなります。 |
| `tpm_cleared` | ⚠  If the TPM chip is cleared or replaced, the vault cannot be recovered by any means. | ⚠  TPM チップがクリアまたは交換されると、保管庫はどんな方法でも復元できません。 |
| `tpm_backup_first` | ⚠  Make a backup BEFORE you enable this. It is the only way back if the chip is lost or enabling is interrupted. | ⚠  有効にする前にバックアップを作成してください。チップを失ったり有効化が中断されたりしたとき、唯一の復旧方法です。 |
| `tpm_account` | The TPM key is tied to your Windows account and to this chip. It does NOT survive reinstalling Windows or moving to a new Windows account. Disable TPM Protection before either. | TPM の鍵は Windows アカウントとこのチップに結び付いています。Windows の再インストールや新しい Windows アカウントへの移行では失われます。その前に TPM 保護を無効にしてください。 |
| `tpm_not_second_factor` | Unlocking asks for nothing extra: the binding limits where the vault opens, it is not a second factor, and any program running under this Windows account can use it. | ロック解除で追加の入力はありません。この結び付けは保管庫を開ける場所を制限するもので、第二の認証要素ではなく、この Windows アカウントで動くどのプログラムも利用できます。 |
| `tpm_backups_unaffected` | Backups are not affected: every backup is re-encrypted under its own password and its own recovery code, and opens on any computer. | バックアップには影響しません。どのバックアップも専用のパスワードと回復コードで暗号化し直され、どのコンピューターでも開けます。 |
| `tpm_enter_enable` | Enter master password to enable: | 有効にするにはマスターパスワードを入力： |
| `common_master_password_hint` | Master password… | マスターパスワード… |
| `tpm_enabled_state` | Enabled — hardware-bound to this device | 有効：このデバイスのハードウェアに結び付け済み |
| `tpm_disabling_allows` | Disabling TPM Protection allows this vault to be opened on any machine with the correct master password. | TPM 保護を無効にすると、正しいマスターパスワードがあればどのコンピューターでもこの保管庫を開けます。 |
| `tpm_always` | Always do this before transferring the vault to a new laptop. | 保管庫を新しいノート PC へ移す前には、必ずこれを行ってください。 |
| `tpm_enter_disable` | Enter master password to disable: | 無効にするにはマスターパスワードを入力： |
| `save_failed_title` | Save Failed | 保存に失敗しました |
| `save_failed_could_not` | Could not save unsaved changes. | 未保存の変更を保存できませんでした。 |
| `save_failed_lock_anyway` | Lock anyway? Unsaved changes will be lost. | それでもロックしますか？未保存の変更は失われます。 |
| `save_failed_lock_button` | Lock Anyway | それでもロック |
| `common_cancel` | Cancel | キャンセル |
| `wait_seconds` | Wait {s} s… | {s} 秒お待ちください… |
| `wait_minutes` | Wait {m} min… | {m} 分お待ちください… |
| `wait_hours` | Wait {h} h {m} min… | {h} 時間 {m} 分お待ちください… |
| `lockout_remaining` | *one:* {n} attempt remaining before 8-hour lockout.<br>*other:* {n} attempts remaining before 8-hour lockout. | *other:* 8時間ロックまで残り {n} 回です。 |
| `password_hint` | Either {short} characters with an uppercase letter, a lowercase letter, a digit and a special character, or {long} characters with none of those. ASCII only. | 大文字・小文字・数字・記号を含む {short} 文字以上、またはそれらを問わない {long} 文字以上。ASCII のみ。 |
| `autolock_off` | off | オフ |
| `autolock_hours` | {h} h | {h} 時間 |
| `autolock_minutes` | {m} min | {m} 分 |
| `leftovers_found` | *one:* Leftover vault files: {n} file found.<br>*other:* Leftover vault files: {n} files found. | *other:* 残存ファイル：{n} 個見つかりました。 |
| `status_leftovers_deleted` | *one:* {n} leftover file deleted.<br>*other:* {n} leftover files deleted. | *other:* 残存ファイルを {n} 個削除しました。 |
| `new_note_label` | Note title (max {max} characters): | ノートのタイトル（最大 {max} 文字）： |
| `wipe_type_word` | Type {word} to confirm: | 確認のため {word} と入力してください： |
| `tag_names_instruction` | Up to {max} characters each, no two the same; an empty one uses its default. | 各 {max} 文字まで、重複不可。空欄は既定の名前になります。 |
| `restore_vault_in_file` | Vault in file: {name} | ファイル内の保管庫：{name} |
| `restore_file_date` | File date: {date} | ファイルの日付：{date} |
| `restore_backup_opened` | ✓ Backup opened. Vault: {name} | ✓ バックアップを開きました。保管庫：{name} |
| `code_last_character` | The last character is {name}. It is part of the code. | 最後の文字は{name}です。これもコードの一部です。 |
| `symbol_asterisk` | asterisk | アスタリスク |
| `symbol_tilde` | tilde | チルダ |
| `symbol_dollar` | dollar sign | ドル記号 |
| `symbol_equals` | equals sign | 等号 |
| `symbol_letter_u` | the letter U | 英字の U |
| `section_add_label` | + Tag | + タグ |
| `err_restore_from_live_vault` | That file is your current vault, not a backup. Choose a backup file to restore from. | これはバックアップではなく現在の保管庫です。復元元のバックアップを選んでください。 |
| `err_backup_job_out` | another operation is still running. Wait for it to finish, then start the backup again. | 別の操作がまだ実行中です。終わってから、もう一度バックアップを始めてください。 |
| `backup_created_notice` | Backup created. It and older ones each open with their own password and code. | バックアップを作成しました。以前のものも個別のパスワードとコードで開けます。 |
| `err_backup_job_out_status` | Another operation is running. When it finishes, back the vault up. | 別の操作を実行中です。終わったら保管庫をバックアップしてください。 |
| `err_change_password_job_out_status` | Another operation is running. When it finishes, change the master password. | 別の操作を実行中です。終わったらマスターパスワードを変更してください。 |
| `err_enable_tpm_job_out_status` | Another operation is running. When it finishes, turn TPM protection on. | 別の操作を実行中です。終わったら TPM 保護を有効にしてください。 |
| `err_disable_tpm_job_out_status` | Another operation is running. When it finishes, turn TPM protection off. | 別の操作を実行中です。終わったら TPM 保護を無効にしてください。 |
| `err_enable_capture_job_out_status` | Another operation is running. When it finishes, block screen capture. | 別の操作を実行中です。終わったら画面キャプチャを防いでください。 |
| `err_disable_capture_job_out_status` | Another operation is running. When it finishes, allow screen capture. | 別の操作を実行中です。終わったら画面キャプチャを許可してください。 |
| `note_deleted_notice` | Note deleted. On SSD/NVMe, only full-disk encryption keeps old copies unreadable. | ノートを削除。SSD/NVMe の古いコピーはディスク全体の暗号化でのみ読めなくなります。 |
| `status_legacy_file` | This file was made by an older AgamemLock version and cannot be opened. | このファイルは古い AgamemLock で作成されたため、開けません。 |
| `status_malformed_file` | Not a readable AgamemLock file: damaged, incomplete, or another kind of file. | AgamemLock ファイルとして読み取れません：破損、不完全、または別の種類です。 |
| `status_get_vault_file` | This is a vault file, not an .agasec exchange file. To open a backup, use Restore vault. | これは保管庫のファイルで、.agasec 交換ファイルではありません。バックアップは「保管庫を復元」を使ってください。 |
| `vault_folder_copied` | Vault folder path copied. | 保管庫フォルダーのパスをコピーしました。 |
| `tag_change_or_remove` | Change or remove the tag | タグを変更または削除 |
| `tag_add` | Add a tag | タグを追加 |
| `tag_none` | No tag | タグなし |
| `undo_tooltip` | Undo (Ctrl+Z) | 元に戻す (Ctrl+Z) |
| `redo_tooltip` | Redo (Ctrl+Y) | やり直し (Ctrl+Y) |
| `topbar_exchange` | Exchange | 交換 |
| `exchange_send` | Send | 送信 |
| `exchange_get` | Get | 受信 |
| `exchange_my_identity` | My Identity | マイID |
| `exchange_contacts` | Contacts | 連絡先 |
| `exchange_add_contact` | Add Contact | 連絡先を追加 |
| `save_session_incomplete` | Save failed: the vault session is incomplete. Lock, unlock and retry. | 保存に失敗：保管庫のセッションが不完全です。ロック、解除して再試行してください。 |
| `status_saved` | Saved | 保存しました |
| `status_tag_names_saved` | Tag names saved. | タグ名を保存しました。 |
| `status_unsaved_before_backup` | Unsaved changes: save with Ctrl+S first, or the backup will not include them. | 未保存の変更があります。先に Ctrl+S で保存しないとバックアップに含まれません。 |
| `status_unsaved_before_send` | Unsaved changes: save with Ctrl+S first, or the file will not include them. | 未保存の変更があります。先に Ctrl+S で保存しないとファイルに含まれません。 |
| `status_unsaved_before_restore` | Unsaved changes: save with Ctrl+S first, or the restore will discard them. | 未保存の変更があります。先に Ctrl+S で保存しないと、復元で失われます。 |
| `common_passwords_mismatch` | Passwords do not match. | パスワードが一致しません。 |
| `restore_done_enter_new` | Vault restored. Enter your new password. | 保管庫を復元しました。新しいパスワードを入力してください。 |
| `vault_file_filter` | AgamemLock vault | AgamemLock 保管庫 |
| `err_no_vault_open` | No vault is open. | 開いている保管庫がありません。 |
| `err_no_identity` | The open vault has no identity. | 開いている保管庫に ID がありません。 |
| `common_unknown` | Unknown | 不明 |
| `chpw_must_differ` | New password must differ from the current password. | 新しいパスワードは現在のものと異なる必要があります。 |
| `tpm_state_on` | TPM Protection is on: this vault is bound to this PC. | TPM 保護はオンです：この保管庫はこの PC に結び付いています。 |
| `tpm_state_off` | TPM Protection is off: this vault is not bound to this PC. | TPM 保護はオフです：この保管庫はこの PC に結び付いていません。 |
| `status_password_changed` | Password changed. | パスワードを変更しました。 |
| `chpw_wrong_current` | Wrong current password. | 現在のパスワードが違います。 |
| `status_no_identity_found` | No identity found. Open the Identity dialog to generate one. | ID がありません。「ID」ダイアログを開いて生成してください。 |
| `note_name_exists` | A note with this name already exists. | この名前のノートはすでにあります。 |
| `status_note_created` | Note created | ノートを作成しました |
| `common_password_empty` | Password cannot be empty. | パスワードを空にはできません。 |
| `status_settings_saved` | Settings saved. | 設定を保存しました。 |
| `name_empty` | Name must not be empty | 名前を空にはできません |
| `name_invalid` | Use a–z, A–Z, 0–9 or hyphen, max 20 chars. | a–z、A–Z、0–9、ハイフンのみ、最大20文字。 |
| `status_unsaved_quit` | Unsaved changes. Press Ctrl+S to save, or Ctrl+Q again to quit and discard them. | 未保存の変更があります。Ctrl+S で保存、もう一度 Ctrl+Q で破棄して終了します。 |
| `status_safety_path_copied` | Safety copy path copied. | 退避コピーのパスをコピーしました。 |
| `status_safety_deleted` | Safety copy overwritten and deleted. | 退避コピーを上書きして削除しました。 |
| `cleared_on_failure` | All three fields were cleared — please retype them. | 3つの欄はすべて消去されました。もう一度入力してください。 |
| `two_sentences` | {first} {second} | {first}{second} |
| `autolock_countdown_min` | auto-lock: {m} min | 自動ロック：{m} 分 |
| `autolock_countdown_sec` | auto-lock: {s} sec | 自動ロック：{s} 秒 |
| `status_save_error` | Save error: {error} | 保存エラー：{error} |
| `status_content_limit` | Content limit: {max} characters | 本文の上限：{max} 文字 |
| `status_error` | Error: {error} | エラー：{error} |
| `status_delete_failed` | Delete failed: {error} | 削除に失敗しました：{error} |
| `restore_error` | Restore error: {error} | 復元エラー：{error} |
| `status_cannot_read_backup` | Cannot read backup file: {error} | バックアップファイルを読み取れません：{error} |
| `status_leftovers_not_all` | Could not delete every leftover file — {error} | すべての残存ファイルは削除できませんでした：{error} |
| `chpw_rejected` | Password rejected: {reason}. | パスワードが拒否されました：{reason}。 |
| `err_cannot_read_vault` | Cannot read vault: {error} | 保管庫を読み取れません：{error} |
| `err_failed_read_vault` | Failed to read vault: {error} | 保管庫の読み取りに失敗しました：{error} |
| `tpm_state_on_unchanged` | TPM Protection is on: this vault is bound to this PC. It was not changed. | TPM 保護はオンです：この保管庫はこの PC に結び付いています。変更はありません。 |
| `tpm_state_off_unchanged` | TPM Protection is off: this vault is not bound to this PC. It was not changed. | TPM 保護はオフです：この保管庫はこの PC に結び付いていません。変更はありません。 |
| `tpm_state_unreadable` | Vault file unreadable; TPM state unknown, not assumed: {error}. Lock and unlock. | 保管庫を読めず、TPM の状態は不明で推測しません：{error}。ロックして解除してください。 |
| `status_vault_full_import` | Vault is full ({max}/{max}). Delete a note before importing. | 保管庫がいっぱいです（{max}/{max}）。インポートの前にノートを削除してください。 |
| `status_cannot_read_file` | Cannot read file: {error} | ファイルを読み取れません：{error} |
| `status_secure_import_failed` | Secure import failed: {error} | 安全なインポートに失敗しました：{error} |
| `status_vault_named` | Vault named "{name}" | 保管庫の名前を「{name}」にしました |
| `status_safety_not_deleted` | Safety copy not deleted: {error} | 退避コピーは削除されませんでした：{error} |
| `backup_error` | Backup error: {error} | バックアップエラー：{error} |
| `shortcut_new_note` | New note | 新しいノート |
| `shortcut_edit_note` | Edit note | ノートを編集 |
| `shortcut_save_note` | Save note | ノートを保存 |
| `shortcut_delete_note` | Delete note | ノートを削除 |
| `shortcut_search` | Search notes | ノートを検索 |
| `shortcut_backup` | Back up the whole vault to a file | 保管庫全体をファイルにバックアップ |
| `shortcut_import` | Exchange → Get (import) | 交換 → 受信（インポート） |
| `shortcut_restore` | Restore from backup | バックアップから復元 |
| `shortcut_settings` | Settings | 設定 |
| `shortcut_lock` | Lock the vault | 保管庫をロック |
| `shortcut_quit` | Quit | 終了 |
| `shortcut_escape` | Cancel dialog / close search | ダイアログを閉じる / 検索を閉じる |
| `identity_title` | Identity & Contacts | ID と連絡先 |
| `verify_label` | Verify | 確認 |
| `verify_yes` | Yes, matches | はい、一致します |
| `verify_no` | No | いいえ |
| `already_imported` | This note was already imported. | このノートはインポート済みです。 |
| `back_label` | ← Back | ← 戻る |
| `next_label` | Next → | 次へ → |
| `close_window_first` | Close this window first. | 先にこのウィンドウを閉じてください。 |
| `filter_all_label` | All tags | すべてのタグ |
| `save_the_code_first` | Save the recovery code and tick the box first. | 先に回復コードを保存し、チェックを入れてください。 |
| `recovery_code_copied` | Recovery code copied. Clipboard clears in 30 s. | 回復コードをコピーしました。クリップボードは30秒後に消去されます。 |
| `recovery_code_not_copied` | Could not copy the code. Write it down instead. | コードをコピーできませんでした。かわりに書き留めてください。 |
| `job_lost` | That operation failed unexpectedly. Please try again. | 操作が予期せず失敗しました。もう一度お試しください。 |
| `vault_info_heading` | Vault Info | 保管庫の情報 |
| `vault_folder_label` | Vault folder | 保管庫フォルダー |
| `vault_folder_tip` | Copies the vault folder path. Paste it into File Explorer's address bar or a terminal. | 保管庫フォルダーのパスをコピーします。エクスプローラーのアドレスバーやターミナルに貼り付けてください。 |
| `shortcuts_footnote` | Shortcuts follow physical key positions, so they work on any keyboard layout — Cyrillic and Greek included. | ショートカットは物理的なキー位置に従うため、キリル文字やギリシャ文字を含むどのキー配列でも使えます。 |
| `info_notes_used` | Notes used | 使用中のノート |
| `info_contacts` | Contacts | 連絡先 |
| `info_vault_id` | Vault ID | 保管庫 ID |
| `info_created` | Created | 作成日 |
| `info_tpm` | TPM Protection | TPM 保護 |
| `id_public_key_label` | Your public key (share this with contacts): | あなたの公開鍵（連絡先と共有してください）： |
| `id_public_key_copied` | Public key copied. | 公開鍵をコピーしました。 |
| `id_no_contacts` | No contacts yet. | 連絡先はまだありません。 |
| `id_readd` | ⚠ Re-add | ⚠ 再追加 |
| `id_contact_removed_session` | Contact removed in this session only | このセッションでのみ連絡先を削除しました |
| `id_verification_not_saved` | Verification not saved | 確認は保存されていません |
| `id_name_label` | Name: | 名前： |
| `id_contact_name_hint` | Contact name (a–z, A–Z, 0–9) | 連絡先の名前（英字、数字） |
| `id_contact_name_rejected` | Only English letters and digits: a–z, A–Z, 0–9. | 使用できるのは英字と数字だけです（a–z、A–Z、0–9）。 |
| `id_their_key_label` | Their public key (agamem1…): | 相手の公開鍵（agamem1…）： |
| `id_key_hint` | agamem1… | agamem1… |
| `id_add` | Add | 追加 |
| `id_clear` | Clear | クリア |
| `id_contact_not_saved` | Contact not saved | 連絡先は保存されていません |
| `send_title` | Send Note | ノートを送信 |
| `send_independent_of_tpm` | Exchange files use recipient's identity key — independent of TPM binding. | 交換ファイルは受信者の ID 鍵を使います。TPM の結び付けとは無関係です。 |
| `send_no_contacts` | No contacts yet. Add a contact in Identity → Contacts. | 連絡先はまだありません。ID → 連絡先で追加してください。 |
| `send_to` | Send to: | 送信先： |
| `send_not_verified_warning` | ⚠ Selected contact fingerprint not verified.<br>Verify in Identity → Contacts before sending. | ⚠ 選択した連絡先のフィンガープリントは未確認です。<br>送信前に ID → 連絡先で確認してください。 |
| `send_open_within` | The contact must open the file within 7 days. After that it will not open. | 連絡先は 7 日以内にこのファイルを開く必要があります。その後は開けません。 |
| `common_close` | Close | 閉じる |
| `send_button` | Send (save file) | 送信（ファイルを保存） |
| `send_no_identity` | No identity — generate one in the Identity dialog. | ID がありません。「ID」ダイアログで生成してください。 |
| `send_no_contact` | No contact selected. | 連絡先が選択されていません。 |
| `send_verify_first` | Cannot send: verify the contact fingerprint first. | 送信できません：先に連絡先のフィンガープリントを確認してください。 |
| `send_outdated_key` | Not sent: the contact's key is outdated. Re-add the contact in Identity → Contacts. | 送信できません：連絡先の鍵が古いです。ID → 連絡先で追加し直してください。 |
| `exchange_file_filter` | AgamemLock Secure Exchange | AgamemLock セキュア交換 |
| `incoming_unknown_fp` | (unknown) | （不明） |
| `incoming_unknown_sender` | Unknown sender | 不明な送信者 |
| `incoming_title` | Incoming Secure Note | 受信した安全なノート |
| `incoming_verified` | ✓ Signature verified | ✓ 署名を確認しました |
| `incoming_verified_unknown` | ⚠ Signature verified (unknown sender) | ⚠ 署名を確認しました（不明な送信者） |
| `incoming_import` | Import Note | ノートをインポート |
| `err_session_incomplete` | the vault session is incomplete | 保管庫のセッションが不完全です |
| `err_vault_not_open` | the vault is not open | 保管庫が開いていません |
| `id_identity_not_saved` | Identity not saved: {error} | ID は保存されていません：{error} |
| `fingerprint_line` | Fingerprint: {fp} | フィンガープリント：{fp} |
| `id_delete_contact` | Delete {name}? | {name} を削除しますか？ |
| `verify_question` | Verify {name}? | {name} を確認しますか？ |
| `verify_instruction` | Same as in {name}'s My Identity? Check by call or in person. | {name} のマイIDと同じですか？電話か対面で確かめてください。 |
| `id_max_contacts` | Maximum {max} contacts reached. | 連絡先は最大 {max} 件です。 |
| `id_invalid_key` | Invalid key: {error} | 無効な鍵：{error} |
| `id_key_exists` | This key is already saved as "{name}". | この鍵はすでに「{name}」として保存されています。 |
| `send_sending` | Sending: "{title}" | 送信するノート：「{title}」 |
| `send_contact_unverified` | ? {name} (not verified) | ? {name}（未確認） |
| `send_export_failed` | Export failed: {error} | エクスポートに失敗しました：{error} |
| `send_sent` | Sent to {name} — file saved. | {name} に送信しました。ファイルを保存しました。 |
| `send_failed_save` | Failed to save: {error} | 保存に失敗しました：{error} |
| `send_failed_nothing_written` | Failed to save: {error} Nothing was written — any file already at that path is unchanged. | 保存に失敗しました：{error} 何も書き込まれていません。そのパスにあったファイルは変更されていません。 |
| `incoming_from` | From: {name} | 送信者：{name} |
| `incoming_sent` | Sent: {date} | 送信日時：{date} |
| `incoming_note` | Note: "{title}" | ノート：「{title}」 |
| `incoming_imported` | Note "{title}" imported. | ノート「{title}」をインポートしました。 |
| `incoming_imported_session_only` | Note "{title}" imported into this session only — the vault was not saved: {error} | ノート「{title}」はこのセッションにのみインポートされました。保管庫は保存されていません：{error} |
| `incoming_import_failed` | Import failed: {error} | インポートに失敗しました：{error} |
| `context_with_reason` | {context}: {reason} | {context}：{reason} |
| `indicator_not_saved` | ⚠ not saved to disk | ⚠ ディスクに未保存 |
| `indicator_capture` | ⚠ screen capture not blocked | ⚠ 画面キャプチャを防げていません |
| `help_shortcuts` | Shortcuts | ショートカット |
| `help_features` | Features Wiki | 機能ガイド |
| `help_about` | About | このアプリについて |
| `help_licences` | Licences | ライセンス |
| `lock_job_incomplete` | The vault was locked. The operation it waited for did not complete. | 保管庫をロックしました。待っていた操作は完了しませんでした。 |
| `lock_file_window_open` | The vault was locked while a file window was open. No file was saved or opened. | ファイル選択のウィンドウを開いている間に保管庫をロックしました。ファイルは保存も読み込みもされていません。 |
| `lock_unsaved_not_saved` | Your unsaved changes could not be saved before the vault locked. {reason} | ロックの前に未保存の変更を保存できませんでした。{reason} |
| `lock_title_not_saved` | Your text was saved, but the new title was not. {reason} | 本文は保存しましたが、新しいタイトルは保存できませんでした。{reason} |
| `lock_job_incomplete_why` | The vault was locked. The operation it waited for did not complete: {reason} | 保管庫をロックしました。待っていた操作は完了しませんでした：{reason} |
| `wiki_1_title` | Note list | ノート一覧 |
| `wiki_1_1_label` | [+]  New note | [+]  新しいノート |
| `wiki_1_1_text` | Creates a note; greyed out at 999 notes. | ノートを作成。999件で無効になります。 |
| `wiki_1_2_label` | [🔍]  Search | [🔍]  検索 |
| `wiki_1_2_text` | Opens the search bar, which filters the list. | 検索バーを開き、一覧を絞り込みます。 |
| `wiki_1_3_label` | [⇅]  Sort | [⇅]  並べ替え |
| `wiki_1_3_text` | Newest or oldest first, by most recently changed. | 最終変更の新しい順または古い順。 |
| `wiki_1_4_label` | [Edit] / [Save] | [編集] / [保存] |
| `wiki_1_4_text` | Edit the selected note, then save it. | 選んだノートを編集して保存します。 |
| `wiki_1_5_label` | [🗑]  Delete | [🗑]  削除 |
| `wiki_1_5_text` | Deletes the selected note after a confirmation. | 確認のあと、選んだノートを削除します。 |
| `wiki_1_6_label` | Search: titles or content | 検索：タイトルまたは本文 |
| `wiki_1_6_text` | Content reads every note on each keystroke. | 本文はキー入力ごとに全ノートを読みます。 |
| `wiki_2_title` | Editing | 編集 |
| `wiki_2_1_label` | Viewing | 閲覧 |
| `wiki_2_1_text` | A note opens read-only; you can select and copy. | ノートは読み取り専用で開き、選択とコピーができます。 |
| `wiki_2_2_label` | Editing | 編集 |
| `wiki_2_2_text` | Opens the note to edit; one Save writes title and text. | ノートを編集用に開き、1回の保存でタイトルと本文を書き込みます。 |
| `wiki_2_3_label` | [↩] [↪]  Undo and Redo | [↩] [↪]  元に戻す・やり直し |
| `wiki_2_3_text` | Takes back or redoes a change, while editing. | 編集中の変更を取り消し、またはやり直します。 |
| `wiki_2_4_label` | Right-click menu | 右クリックメニュー |
| `wiki_2_4_text` | Copy; Paste too while editing. | コピー。編集中は貼り付けも。 |
| `wiki_2_5_label` | Unsaved Changes | 未保存の変更 |
| `wiki_2_5_text` | Asked before leaving an edited note: save or discard. | 編集したノートを離れる前に、保存か破棄かを尋ねます。 |
| `wiki_3_title` | Exchange | 交換 |
| `wiki_3_1_label` | Send | 送信 |
| `wiki_3_1_text` | Writes the note to a file encrypted for one contact. | ノートを、1人の連絡先のために暗号化したファイルにします。 |
| `wiki_3_2_label` | Get | 受信 |
| `wiki_3_2_text` | Opens an .agasec exchange file. | .agasec 交換ファイルを開きます。 |
| `wiki_3_3_label` | My Identity | マイID |
| `wiki_3_3_text` | Your public key, to share; [Copy] copies it. | 共有用の公開鍵。[コピー] でコピーします。 |
| `wiki_3_4_label` | Contacts | 連絡先 |
| `wiki_3_4_text` | [Verify] asks you to confirm the fingerprint you checked. | [確認] で、確かめたフィンガープリントを確定します。 |
| `wiki_3_5_label` | Add Contact | 連絡先を追加 |
| `wiki_3_5_text` | A name and their agamem1… key. | 名前と相手の agamem1… 鍵。 |
| `wiki_3_note` | AgamemLock never sends files; you pass them on and verify each contact yourself. | AgamemLock はファイルを一切送信しません。送るのも連絡先の確認もご自身で行います。 |
| `wiki_4_title` | Settings | 設定 |
| `wiki_4_1_label` | Auto-lock | 自動ロック |
| `wiki_4_1_text` | A countdown from unlock, not an idle timer. | ロック解除からのカウントダウンで、無操作タイマーではありません。 |
| `wiki_4_2_label` | Master Password | マスターパスワード |
| `wiki_4_2_text` | Changes the password the vault opens with. | 保管庫を開くパスワードを変更します。 |
| `wiki_4_3_label` | TPM Protection | TPM 保護 |
| `wiki_4_3_text` | Ties the vault to this computer's chip. | 保管庫をこのコンピューターのチップに結び付けます。 |
| `wiki_4_4_label` | Backup vault | 保管庫をバックアップ |
| `wiki_4_4_text` | A copy that needs its password and recovery code. | 専用パスワードと回復コードが必要なコピー。 |
| `wiki_4_5_label` | Restore vault | 保管庫を復元 |
| `wiki_4_5_text` | Replaces the vault with a backup. | 保管庫をバックアップで置き換えます。 |
| `wiki_4_6_label` | The flame | 炎 |
| `wiki_4_6_text` | Bottom-right; destroys the vault after two confirmations. | 右下。2回の確認のあと保管庫を破壊します。 |
| `wiki_4_7_label` | Help row | ヘルプ行 |
| `wiki_4_7_text` | Shortcuts, this wiki, and About. | ショートカット、このガイド、このアプリについて。 |
| `wiki_4_8_label` | Vault Info | 保管庫の情報 |
| `wiki_4_8_text` | Usage, vault ID, creation date; copies the folder path. | 使用量、保管庫 ID、作成日。フォルダーのパスをコピー。 |
| `wiki_4_9_label` | Screenshot prevention | スクリーンショット防止 |
| `wiki_4_9_text` | On by default, can be turned off in Settings; left out of captures. | 既定で有効。設定でオフにできます。キャプチャから除外。 |
| `wiki_5_title` | Passwords | パスワード |
| `wiki_5_1_label` | Every new password | 新しいパスワード |
| `wiki_5_1_text` | 12+ with A-Z, a-z, 0-9 and a symbol, or 20+ of anything. | A-Z・a-z・0-9・記号を含む12文字以上か、任意の20文字以上。 |
| `wiki_5_2_label` | Never | 禁止 |
| `wiki_5_2_text` | One character 3 times in a row, or a non-ASCII character. | 同じ文字の3連続、ASCII 以外の文字。 |
| `wiki_6_title` | Status bar and always on | ステータスバーと常時機能 |
| `wiki_6_1_label` | [🔒]  Lock | [🔒]  ロック |
| `wiki_6_1_text` | Locks now and clears the clipboard. | すぐにロックし、クリップボードを消去します。 |
| `wiki_6_2_label` | auto-lock countdown | 自動ロックのカウントダウン |
| `wiki_6_2_text` | Time left before the vault locks itself. | 保管庫が自動でロックされるまでの残り時間。 |
| `wiki_6_3_label` | Clipboard clears itself | クリップボードの自動消去 |
| `wiki_6_3_text` | 30 seconds after a copy, or at once on lock. | コピーの30秒後、またはロック時に即時。 |
| `wiki_6_5_label` | Wrong-password delay | パスワード誤りの待機 |
| `wiki_6_5_text` | Up to eight hours; the count is in the vault. | 最大8時間。回数は保管庫内に記録。 |
| `wiki_6_6_label` | Auto-lock countdown | 自動ロックの残り時間 |
| `wiki_6_6_text` | Turns red in its last minute. | 最後の1分で赤くなります。 |
| `about_1_title` | What it is | これは何か |
| `about_1_text` | An encrypted notepad: your notes in one encrypted file on this computer. Forget the master password and nobody can recover them — not you, not the author. | 暗号化メモ帳です。ノートはこのコンピューター上の1つの暗号化ファイルに入ります。マスターパスワードを忘れると誰にも復元できません。あなたにも、作者にもです。 |
| `about_2_title` | Offline | オフライン |
| `about_2_text` | No network code: no internet access, account, cloud or telemetry. | 通信コード・ネット・アカウント・クラウド・テレメトリなし。 |
| `about_3_title` | Vault and backups | 保管庫とバックアップ |
| `about_3_text` | Argon2id (256 MiB per guess) and XChaCha20-Poly1305. A backup needs its own password and a recovery code; neither opens it alone. | XChaCha20-Poly1305 と Argon2id（試行ごとに256 MiB）。バックアップには専用パスワードと回復コードが必要で、どちらか一方だけでは開けません。 |
| `about_4_title` | TPM binding | TPM の結び付け |
| `about_4_text` | Optional; ties the vault to this computer's TPM 2.0. It limits where the vault opens and is not a second factor. | 任意。保管庫をこのコンピューターの TPM 2.0 に結び付けます。開ける場所を制限するもので、第二の認証要素ではありません。 |
| `about_5_title` | Secure exchange | 安全な交換 |
| `about_5_text` | One note to one contact as an .agasec file: X25519 key agreement, signed with Ed25519, encrypted for their key alone. | 1件のノートを1人の連絡先へ .agasec ファイルで：X25519 鍵合意、Ed25519 署名、相手の鍵だけのために暗号化します。 |
| `info_on` | On | オン |
| `info_off` | Off | オフ |
| `about_footer` | Windows 10/11, x86-64 and ARM64 · Version {version} · Licence: {licence} · Author: Roman Ivat | Windows 10/11、x86-64/ARM64 · バージョン {version} · ライセンス：{licence} · 作者：Roman Ivat |
| `about_legal` | Free software: you may share and change it under GPL-3.0-only. It comes without any warranty and has not been independently audited; how you use it is your responsibility. | GPL-3.0-only のもとで共有・変更できます。保証はなく、外部による検証も受けていません。使い方はあなたに任されています。 |
| `step_label` | Step {x} of {n} | ステップ {x}/{n} |
| `note_edit` | Edit | 編集 |
| `note_save` | Save | 保存 |
| `editor_select_note` | Select a note from the list | 一覧からノートを選んでください |
| `editor_hint` | Edit your note, then press Save. | ノートを編集して「保存」を押してください。 |
| `menu_copy` | Copy | コピー |
| `menu_paste` | Paste | 貼り付け |
| `search_content` | Content | 本文 |
| `search_hint` | Search… | 検索… |
| `filter_tag_tooltip` | Show only the notes with one tag | 1つのタグのノートだけを表示 |
| `filter_clear_tooltip` | Show every tag | すべてのタグを表示 |
| `content_search_notice` | ⚠ Content search active — a copy of every note is held in memory while enabled. | ⚠ 本文検索が有効です。有効な間、すべてのノートのコピーがメモリーに保持されます。 |
| `wait_until_unlock` | Wait until the unlock finishes. | ロック解除が終わるまでお待ちください。 |
| `wait_until_create` | Wait until the new vault finishes. | 新しい保管庫の作成が終わるまでお待ちください。 |
| `wait_until_open_backup` | Wait until opening the backup finishes. | バックアップを開き終わるまでお待ちください。 |
| `wait_until_restore` | Wait until the restore finishes. | 復元が終わるまでお待ちください。 |
| `wait_until_backup` | Wait until the backup finishes. | バックアップが終わるまでお待ちください。 |
| `wait_until_change_password` | Wait until the password change finishes. | パスワードの変更が終わるまでお待ちください。 |
| `wait_until_enable_tpm` | Wait until enabling TPM protection finishes. | TPM 保護の有効化が終わるまでお待ちください。 |
| `wait_until_disable_tpm` | Wait until disabling TPM protection finishes. | TPM 保護の無効化が終わるまでお待ちください。 |
| `settings_enable_capture` | Block Screen Capture | 画面キャプチャを防ぐ |
| `settings_disable_capture` | Allow Screen Capture | 画面キャプチャを許可 |
| `enable_capture_title` | Block Screen Capture | 画面キャプチャを防ぐ |
| `disable_capture_title` | Allow Screen Capture | 画面キャプチャを許可 |
| `capture_blocks` | While this vault is open, Windows hides the AgamemLock window from screenshots, screen recording and screen sharing. | この保管庫が開いている間、Windows は AgamemLock のウィンドウをスクリーンショット、画面録画、画面共有から除外します。 |
| `capture_limits` | It cannot stop a camera or a phone pointed at the screen. Some systems refuse it — remote desktop, some virtual machines and drivers; the status bar then says so. | 画面をカメラやスマートフォンで記録することは防げません。リモートデスクトップや一部の VM、ドライバーでは Windows が拒否することがあり、その場合はステータスバーに表示されます。 |
| `capture_stored` | The setting is kept inside the encrypted vault, so it travels with backups. With no vault open, nothing is hidden. | この設定は暗号化された保管庫の中に保存され、バックアップにも含まれます。保管庫が開いていないときは何も除外しません。 |
| `capture_enter_enable` | Enter master password to block screen capture: | 画面キャプチャを防ぐにはマスターパスワードを入力： |
| `capture_on_state` | On — this window is hidden from screen capture | 有効：このウィンドウは画面キャプチャから除外されています |
| `capture_allowing` | Allowing screen capture lets screenshots, recordings and screen sharing show this window, notes included. | 許可すると、スクリーンショット、録画、画面共有にこのウィンドウがノートごと表示されます。 |
| `capture_enter_disable` | Enter master password to allow screen capture: | 画面キャプチャを許可するにはマスターパスワードを入力： |
| `capture_state_on` | Screen capture is blocked while this vault is open. | この保管庫が開いている間、画面キャプチャを防ぎます。 |
| `capture_state_off` | Screen capture is allowed. | 画面キャプチャを許可しました。 |
| `capture_not_saved` | Not saved: the setting is unchanged. | 保存されませんでした：設定は変わっていません。 |
| `wait_until_enable_capture` | Wait until blocking screen capture finishes. | 画面キャプチャの防止が終わるまでお待ちください。 |
| `wait_until_disable_capture` | Wait until allowing screen capture finishes. | 画面キャプチャの許可が終わるまでお待ちください。 |
| `already_running` | AgamemLock is already running. | AgamemLock はすでに実行中です。 |
| `already_running_with_file` | AgamemLock is already running. Please open the file from inside AgamemLock. | AgamemLock はすでに実行中です。ファイルは AgamemLock の中から開いてください。 |
| `selftest_failed` | AgamemLock cannot start: this copy failed its cryptographic self-test, so it could not read or write vaults correctly. Your vault file has not been touched. Reinstall AgamemLock from the Microsoft Store. | AgamemLock を開始できません。このコピーは暗号のセルフテストに失敗したため、保管庫を正しく読み書きできません。保管庫ファイルは変更されていません。Microsoft Store から AgamemLock を再インストールしてください。 |
| `window_failed` | AgamemLock could not open its window and has to close. Restart the computer, install the updates for Windows and for the graphics driver, and try again. Reason: {error} | AgamemLock はウィンドウを開けなかったため終了します。コンピューターを一度終了し、Windows とグラフィックス ドライバーを更新してから、もう一度お試しください。エラー：{error} |
| `file_and_error` | {name}: {error} | {name}：{error} |
| `core_err_auth` | Vault integrity verification failed. | 保管庫の整合性検証に失敗しました。 |
| `core_err_malformed` | This file is not a readable AgamemLock vault. It may be damaged, incomplete, or not an AgamemLock file at all. | このファイルは読み取れる AgamemLock 保管庫ではありません。破損している、不完全である、またはそもそも AgamemLock のファイルではない可能性があります。 |
| `core_err_recovery_code_required` | This backup needs its recovery code as well as the password. | このバックアップにはパスワードに加えて回復コードが必要です。 |
| `core_err_legacy_format` | This vault was created with an older version of AgamemLock and cannot be opened. Please create a new vault. | この保管庫は古いバージョンの AgamemLock で作成されたため、開けません。新しい保管庫を作成してください。 |
| `core_err_damaged_body` | The password is correct; this vault's contents are damaged. | パスワードは正しいですが、この保管庫の内容が破損しています。 |
| `core_err_vault_damaged` | The password is correct; this vault file's contents are damaged. Recover from an interrupted save or vault-safety copy in the vault folder, or from a backup. | パスワードは正しいですが、この保管庫ファイルの内容が破損しています。保管庫フォルダー内の中断された保存または vault-safety コピー、またはバックアップから復旧してください。 |
| `core_err_wrong_password` | Wrong password. | パスワードが違います。 |
| `core_err_wrong_password_or_code` | The password or the recovery code is wrong. | パスワードまたは回復コードが違います。 |
| `core_tpm_key_not_found` | TPM key not found. If the TPM was cleared, this vault cannot be recovered. | TPM の鍵が見つかりません。TPM がクリアされた場合、この保管庫は復元できません。 |
| `core_hardware_bound` | This vault is hardware-bound to a different machine. | この保管庫は別のコンピューターのハードウェアに結び付いています。 |
| `core_appdata_not_set` | APPDATA / LOCALAPPDATA environment variable not set | 環境変数 APPDATA / LOCALAPPDATA が設定されていません |
| `core_cannot_read_vault` | cannot read vault: {error} | 保管庫を読み取れません：{error} |
| `core_vault_destroyed` | Not written: a panic wipe has destroyed this vault directory. | 書き込みませんでした：緊急消去によってこの保管庫フォルダーは破壊されています。 |
| `core_destination_is_vault` | Not saved: this file is the vault in use. Choose another name or folder. | 保存しませんでした：このファイルは使用中の保管庫です。別の名前またはフォルダーを選んでください。 |
| `core_copy_needs_name` | a copy needs a file name | コピーにはファイル名が必要です |
| `core_cannot_create_copy` | cannot create the copy: {error} | コピーを作成できません：{error} |
| `core_cannot_copy` | cannot copy: {error} | コピーできません：{error} |
| `core_copy_names_taken` | every name for a copy made this second is taken ({n} tried) | この1秒に作成するコピーの名前がすべて使用済みです（{n} 個を試行） |
| `core_atomic_rename_failed` | atomic rename failed: {error} | アトミックな名前変更に失敗しました：{error} |
| `core_cannot_create_vault_dir` | cannot create vault directory: {error} | 保管庫フォルダーを作成できません：{error} |
| `core_cannot_set_dir_permissions` | cannot set directory permissions: {error} | フォルダーのアクセス許可を設定できません：{error} |
| `core_cannot_create_temp` | cannot create temp file: {error} | 一時ファイルを作成できません：{error} |
| `core_cannot_write_temp` | cannot write temp file: {error} | 一時ファイルに書き込めません：{error} |
| `core_fsync_failed` | fsync failed: {error} | fsync に失敗しました：{error} |
| `core_cannot_create_dir` | cannot create directory: {error} | フォルダーを作成できません：{error} |
| `core_destination_needs_name` | a destination needs a file name | 保存先にはファイル名が必要です |
| `core_cannot_create_file` | cannot create file: {error} | ファイルを作成できません：{error} |
| `core_cannot_write_file` | cannot write file: {error} | ファイルに書き込めません：{error} |
| `core_vault_dir_unresolved` | the vault directory did not resolve: {error} | 保管庫フォルダーを特定できませんでした：{error} |
| `core_vault_file_unreadable` | a vault-format file in the vault directory could not be read | 保管庫フォルダー内の保管庫形式のファイルを読み取れませんでした |
| `core_vault_dir_unlisted` | the vault directory could not be listed: {error} | 保管庫フォルダーの一覧を取得できませんでした：{error} |
| `core_vault_dir_entry_unreadable` | a vault directory entry could not be read: {error} | 保管庫フォルダーの項目を読み取れませんでした：{error} |
| `core_vault_file_bad_header` | a vault-format file in the vault directory has an unreadable header | 保管庫フォルダー内の保管庫形式のファイルのヘッダーを読み取れません |
| `core_vault_rewritten` | Not saved: the vault file was changed after this session opened it (a new password, a TPM change or a restore). Lock and unlock again to continue. | 保存されていません：このセッションで開いた後に保管庫ファイルが変更されました（新しいパスワード、TPM の変更、または復元）。続けるには、ロックしてからもう一度解除してください。 |
| `core_not_tpm_protected` | This vault is not TPM-protected. | この保管庫は TPM で保護されていません。 |
| `core_invalid_vault_name` | Invalid vault name | 無効な保管庫名 |
| `core_invalid_tpm_key_name` | Invalid TPM key name | 無効な TPM 鍵名 |
| `core_code_and_hardware` | a container cannot require a recovery code and be hardware-bound | コンテナーが回復コードを要求し、かつハードウェアに結び付くことはできません |
| `core_cannot_move_recovered` | cannot move the recovered save: {error} | 復旧した保存を移動できません：{error} |
| `core_cannot_remove_temp` | cannot remove the temp file: {error} | 一時ファイルを削除できません：{error} |
| `core_temp_changed` | the temp file changed after it was read | 一時ファイルが読み取り後に変更されました |
| `core_copy_not_read_back` | {why}; the copy at {path} could not be read back | {why}。{path} のコピーを読み戻せませんでした |
| `core_copy_kept` | {why}; the copy at {path} was kept: it is the only file holding those bytes | {why}。{path} のコピーは残しました：そのバイトを持つ唯一のファイルです |
| `core_interrupted_save_not_moved` | Your password opens a save that was interrupted, but it could not be put in place, so nothing was changed and this attempt was counted. Check that the vault folder can be written, then try again. | パスワードで中断された保存は開けますが、所定の場所に置けなかったため、何も変更されず、この試行は数えられました。保管庫フォルダーに書き込めるか確認して、もう一度お試しください。 |
| `core_interrupted_save_not_promoted` | A save that was interrupted could not be put in place, so your vault was opened as it stands. The interrupted save is still beside it: the next unlock tries again, and a save before then replaces it. | 中断された保存を所定の場所に置けなかったため、保管庫は現状のまま開かれました。中断された保存は隣に残っています。次のロック解除で再試行し、それまでに保存すれば置き換えられます。 |
| `core_promotion_declined` | Nothing was changed: the vault in place was not replaced and the interrupted save was left where it is. Try the password the vault in place opens with. | 何も変更されていません：現在の保管庫は置き換えられず、中断された保存もそのまま残っています。現在の保管庫を開くパスワードを試してください。 |
| `core_interrupted_save_left` | An interrupted save beside your vault could not be moved. Your next save replaces it. | 保管庫の隣にある中断された保存を移動できませんでした。次の保存で置き換えられます。 |
| `core_recovered_old_kept` | Interrupted save recovered. Old vault kept as {name}. | 中断された保存を復旧しました。古い保管庫は {name} として残しました。 |
| `core_older_save_kept` | An older interrupted save was found; kept as {name}. | より古い中断された保存が見つかりました。{name} として残しました。 |
| `core_unreadable_save_kept` | An unreadable interrupted save was kept as {name}. | 読み取れない中断された保存を {name} として残しました。 |
| `core_save_restored` | A save was interrupted. The complete copy left beside your vault has been restored — enter your password to check it. | 保存が中断されました。保管庫の隣に残っていた完全なコピーを復元しました。パスワードを入力して確認してください。 |
| `core_save_restored_from` | A save was interrupted. The complete copy from {date} has been restored — enter your password to check it. | 保存が中断されました。{date} の完全なコピーを復元しました。パスワードを入力して確認してください。 |
| `core_invalid_public_key` | invalid public key: {error} | 無効な公開鍵：{error} |
| `core_signature_failed` | signature verification failed | 署名の検証に失敗しました |
| `core_key_prefix` | Key must start with 'agamem1' | 鍵は 'agamem1' で始まる必要があります |
| `core_invalid_base58` | invalid base58: {error} | 無効な base58：{error} |
| `core_key_length` | expected 64 bytes, got {n} | 64 バイトのはずが {n} バイトでした |
| `core_not_enough_memory` | Not enough memory to unlock. AgamemLock needs about {mib} MiB free to derive the vault key. Close some applications and try again. | ロック解除に必要なメモリーが足りません。AgamemLock が保管庫の鍵を導出するには約 {mib} MiB の空きが必要です。いくつかのアプリを閉じて、もう一度お試しください。 |
| `core_clipboard_access_failed` | clipboard access failed: {error} | クリップボードへのアクセスに失敗しました：{error} |
| `core_clipboard_read_failed` | clipboard read failed: {error} | クリップボードの読み取りに失敗しました：{error} |
| `core_clipboard_clear_failed` | clipboard clear failed: {error} | クリップボードの消去に失敗しました：{error} |
| `core_vault_file_gone` | a vault-format file in the vault directory was gone before it could be read | 保管庫フォルダー内の保管庫形式のファイルが、読み取る前に消えました |
| `core_vault_file_unopened` | a vault-format file in the vault directory could not be opened | 保管庫フォルダー内の保管庫形式のファイルを開けませんでした |
| `core_encryption_failed` | encryption failed | 暗号化に失敗しました |
| `core_tag_mismatch` | decryption failed: authentication tag mismatch | 復号に失敗しました：認証タグが一致しません |
| `core_code_length` | A recovery code has {chars} characters; this one has {found}. | 回復コードは {chars} 文字ですが、これは {found} 文字です。 |
| `core_code_symbol` | That is not a recovery code: it contains a character no code uses. | これは回復コードではありません：どのコードにも使われない文字が含まれています。 |
| `core_code_not_canonical` | That is not a recovery code this application could have produced. | これはこのアプリが生成しうる回復コードではありません。 |
| `core_code_check` | That recovery code has a typing mistake in it. Check it and try again. | その回復コードには入力ミスがあります。確認して、もう一度お試しください。 |
| `core_vault_full` | Vault is full (max {max} notes). | 保管庫がいっぱいです（最大 {max} 件）。 |
| `core_title_too_long` | Title must be {max} characters or fewer. | タイトルは {max} 文字以内にしてください。 |
| `core_title_empty` | Title must not be empty. | タイトルを空にはできません。 |
| `core_content_too_long` | Content must be {max} characters or fewer. | 本文は {max} 文字以内にしてください。 |
| `core_note_not_found` | Note not found. | ノートが見つかりません。 |
| `core_duplicate_title` | A note with this name already exists. | この名前のノートはすでにあります。 |
| `core_contacts_full` | Contact book is full (max {max} contacts). | 連絡先がいっぱいです（最大 {max} 件）。 |
| `core_contact_name_too_long` | Contact name must be {max} characters or fewer. | 連絡先の名前は {max} 文字以内にしてください。 |
| `core_tag_name_too_long` | A tag name must be {max} characters or fewer. | タグ名は {max} 文字以内にしてください。 |
| `core_duplicate_tag` | Two tags cannot have the same name. | 2つのタグに同じ名前は付けられません。 |
| `core_vault_implausibly_large` | vault file is implausibly large | 保管庫ファイルが不自然に大きすぎます |
| `core_cannot_read_vault_file` | cannot read vault file: {error} | 保管庫ファイルを読み取れません：{error} |
| `core_not_a_container` | the vault file is not a readable container | 保管庫ファイルは読み取れるコンテナーではありません |
| `core_cannot_open_vault_file` | cannot open vault file: {error} | 保管庫ファイルを開けません：{error} |
| `core_cannot_seek_vault_file` | cannot seek vault file: {error} | 保管庫ファイル内を移動できません：{error} |
| `core_cannot_write_trailer` | cannot write counter trailer: {error} | 試行カウンターを書き込めません：{error} |
| `core_cannot_truncate_vault_file` | cannot truncate vault file: {error} | 保管庫ファイルを切り詰められません：{error} |
| `core_fsync_vault_file_failed` | fsync vault file failed: {error} | 保管庫ファイルの fsync に失敗しました：{error} |
| `core_cannot_stat_vault_file` | cannot stat vault file: {error} | 保管庫ファイルの情報を取得できません：{error} |
| `core_unchargeable` | The vault file cannot be written, so this attempt cannot be recorded. Restore write access to the vault file, then try again. | 保管庫ファイルに書き込めないため、この試行を記録できません。保管庫ファイルへの書き込みアクセスを戻してから、もう一度お試しください。 |
| `core_not_a_container_long` | The vault file is damaged: it is not a readable AgamemLock vault. Restore from a backup to recover it. | 保管庫ファイルが破損しています：読み取れる AgamemLock 保管庫ではありません。バックアップから復元してください。 |
| `core_no_machine_id` | this machine has no stable identifier to key the counter with | このコンピューターには、カウンターの鍵に使える安定した識別子がありません |
| `core_pw_ascii_note` | ASCII only, because a password typed under a different keyboard layout would not match when you need it most. | ASCII のみ。別のキー配列で入力したパスワードは、いちばん必要なときに一致しないためです。 |
| `core_pw_too_short` | Minimum 12 characters, or 20 with no other rules | 12文字以上、またはほかの規則なしで20文字以上 |
| `core_pw_not_ascii` | ASCII only (English letters, digits, symbols) | ASCII のみ（英字、数字、記号） |
| `core_pw_no_upper` | Needs an uppercase letter (A-Z) | 大文字が必要です (A-Z) |
| `core_pw_no_lower` | Needs a lowercase letter (a-z) | 小文字が必要です (a-z) |
| `core_pw_no_digit` | Needs a digit (0-9) | 数字が必要です (0-9) |
| `core_pw_no_special` | Needs a special character (!@# ...) | 記号が必要です (!@# ...) |
| `core_pw_repeated` | No character 3 times in a row (aaa, 111) | 同じ文字の3連続は不可 (aaa, 111) |
| `core_pw_rule_length` | At least 12 characters, or 20 with no other rules | 12文字以上、またはほかの規則なしで20文字以上 |
| `core_pw_rule_upper` | One uppercase letter (A-Z) | 大文字1つ (A-Z) |
| `core_pw_rule_lower` | One lowercase letter (a-z) | 小文字1つ (a-z) |
| `core_pw_rule_digit` | One digit (0-9) | 数字1つ (0-9) |
| `core_pw_rule_special` | One special character  (!@# ...) | 記号1つ  (!@# ...) |
| `core_pw_rule_repeat` | No character 3 times in a row | 同じ文字の3連続は不可 |
| `core_capture_warning` | Screen capture is not blocked: this window can be captured or shared. Vault still open. | 画面キャプチャを防げていません：このウィンドウはキャプチャや共有が可能です。保管庫は開いたままです。 |
| `core_tpm_not_available` | TPM 2.0 is not available on this machine | このコンピューターでは TPM 2.0 を利用できません |
| `core_tpm_seal_failed` | TPM seal failed: {error} | TPM による封印に失敗しました：{error} |
| `core_hardware_bound_detail` | This vault is hardware-bound to a different machine. ({error}) | この保管庫は別のコンピューターのハードウェアに結び付いています。（{error}） |
| `core_tpm_delete_failed` | TPM key deletion failed: {error} | TPM の鍵の削除に失敗しました：{error} |
| `core_tpm_not_owned` | TPM key left in place: it could not be shown to be one AgamemLock created | TPM の鍵は残しました：AgamemLock が作成したものと確認できません |
| `core_tpm_unseal_failed` | Decryption failed — wrong machine or TPM cleared | 復号に失敗しました：別のコンピューターか、TPM がクリアされています |
| `core_wipe_stat` | wipe: cannot stat: {error} | 消去：情報を取得できません：{error} |
| `core_wipe_delete` | wipe: cannot delete: {error} | 消去：削除できません：{error} |
| `core_wipe_rewind` | wipe: cannot rewind: {error} | 消去：先頭に戻れません：{error} |
| `core_wipe_write` | wipe: write error: {error} | 消去：書き込みエラー：{error} |
| `core_wipe_flush` | wipe: flush error: {error} | 消去：フラッシュエラー：{error} |
| `core_wipe_sync` | wipe: sync error: {error} | 消去：同期エラー：{error} |
| `core_wipe_open` | wipe: cannot open: {error} | 消去：開けません：{error} |
| `core_cannot_create_safety` | cannot create safety backup: {error} | 退避コピーを作成できません：{error} |
| `core_exchange_too_large` | This exchange file is too large: a single-note .agasec file is at most 1 MiB. | この交換ファイルは大きすぎます：ノート1件の .agasec ファイルは最大 1 MiB です。 |
| `core_exchange_decrypt_failed` | decryption failed — wrong key or tampered file | 復号に失敗しました：鍵が違うか、ファイルが改ざんされています |
| `core_exchange_payload_too_large` | exchange payload too large for a single note | 交換データがノート1件には大きすぎます |
| `core_exchange_invalid_note` | invalid note: {error} | 無効なノート：{error} |
| `core_exchange_old_format` | This file uses the old ZELDASEC format which is no longer supported. Ask the sender to re-send using the updated AgamemLock. | このファイルは古い ZELDASEC 形式で、現在はサポートされていません。最新の AgamemLock で送り直すよう送信者に依頼してください。 |
| `core_exchange_too_short` | file too short | ファイルが短すぎます |
| `core_exchange_file_too_large` | file too large for a single-note exchange file | ノート1件の交換ファイルとしては大きすぎます |
| `core_exchange_not_agasec` | not an AGASEC file | AGASEC ファイルではありません |
| `core_exchange_version` | unsupported AGASEC version: {version} | サポートされていない AGASEC バージョン：{version} |
| `core_exchange_not_addressed` | this file is not addressed to you | このファイルはあなた宛てではありません |
| `core_exchange_replay_window` | message timestamp outside the ±7-day replay window | メッセージのタイムスタンプが ±7 日の再送防止期間外です |

## The Store listing

From `packaging/STORE_LISTING.md`: each field in English, then in 日本語.

### Copyright and trademark info

English:

```text
© 2026 Roman Ivat. Free software under GPL-3.0-only.
```

日本語:

```text
© 2026 Roman Ivat. Free software under GPL-3.0-only.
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

日本語:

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

日本語:

```text
暗号化メモ
オフラインメモ帳
暗号化
プライベートメモ
保管庫
安全なメモ
安全な交換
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

日本語:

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

### Short description

English:

```text
An offline encrypted notepad for Windows. Your notes stay in one encrypted file on your own computer: no account, no cloud, no network code. Send one note, encrypted and signed, to one contact, and keep backups protected by a recovery code.
```

日本語:

```text
Windows 用のオフライン暗号化メモ帳です。ノートはお使いのコンピューター上の 1 つの暗号化ファイルに保存されます。アカウント、クラウド、ネットワーク コードはありません。1 件のノートを暗号化・署名して 1 人の連絡先に送信でき、バックアップは回復コードで保護されます。
```

