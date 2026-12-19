//! The localization's own tests: the catalogues, the plural rules, composition,
//! the preference file, and the messages of the modules outside the interface.
//! The fit test, which paints every screen in a longer pseudo-language, is in
//! `ui::window`'s tests beside the frames it paints.

use super::en::{CORE, EN};
use super::{
    core_message, current, fill, match_template, placeholders, plural, set, translate_core, Lang,
    PluralForm, Text,
};

// ── The catalogues ───────────────────────────────────────────────────────────

/// Every shipped language fills in every string, and every plural form its
/// rule can select. A struct literal guarantees every key exists; this is
/// what a struct cannot see — an entry left empty.
#[test]
fn every_shipped_catalogue_fills_in_every_entry() {
    for lang in Lang::ALL {
        let c = lang.catalogue();
        let english = EN.entries();
        for (k, (key, strings)) in c.entries().into_iter().enumerate() {
            assert_eq!(key, english[k].0, "{lang:?}: entries out of step");
            if english[k].1.len() == 1 {
                assert!(!strings[0].is_empty(), "{lang:?}: {key} is empty");
            } else {
                for form in lang.plural_forms() {
                    let i = match form {
                        PluralForm::One => 0,
                        PluralForm::Few => 1,
                        PluralForm::Many => 2,
                        PluralForm::Other => 3,
                    };
                    assert!(
                        !strings[i].is_empty(),
                        "{lang:?}: {key} has no {form:?} form, which its plural rule uses"
                    );
                }
            }
        }
    }
}

/// Every string of every shipped language has exactly the placeholders of its
/// English source — a renamed or dropped placeholder would print as written,
/// or lose the fact it carried. A plural's `one` form may leave out `{n}`
/// ("one file"), and no other.
#[test]
fn every_translation_keeps_the_english_placeholders() {
    let english = EN.entries();
    for lang in Lang::ALL {
        let c = lang.catalogue();
        for (k, (key, strings)) in c.entries().into_iter().enumerate() {
            let source = &english[k].1;
            let expected = placeholders(source[source.len() - 1]);
            for (i, s) in strings.iter().enumerate() {
                if s.is_empty() {
                    continue;
                }
                let mut found = placeholders(s);
                if source.len() > 1 && i == 0 && !found.contains(&"n".to_owned()) {
                    found.push("n".to_owned());
                    found.sort();
                }
                assert_eq!(found, expected, "{lang:?}: {key} form {i}: {s:?}");
            }
        }
    }
}

/// A word the user types to confirm is named, exactly, by the instruction
/// that asks for it, in every language — it is never translated.
#[test]
fn the_confirm_words_are_named_exactly_in_every_language() {
    for lang in Lang::ALL {
        let c = lang.catalogue();
        for (template, word) in [
            (c.wipe_type_word, crate::ui::dialogs::WIPE_WORD),
            (c.replace_type_word, crate::ui::lock_screen::CONFIRM_WORD),
        ] {
            assert!(template.contains("{word}"), "{lang:?}: {template:?}");
            assert!(fill(template, &[("word", &word)]).contains(word));
        }
    }
}

/// No string ends in a space a concatenation would need: wording is whole in
/// every language. A string starts with
/// spaces only where English does, by the same amount — the indent of
/// `restore_safety_note`, which lines it up under the line above.
#[test]
fn no_string_is_a_fragment() {
    let english = EN.entries();
    for lang in Lang::ALL {
        for (k, (key, strings)) in lang.catalogue().entries().into_iter().enumerate() {
            let source = english[k].1[english[k].1.len() - 1];
            let indent = |s: &str| s.len() - s.trim_start().len();
            for s in strings.iter().filter(|s| !s.is_empty()) {
                assert_eq!(s.trim_end(), *s, "{lang:?}: {key} ends with a space");
                assert_eq!(
                    indent(s),
                    indent(source),
                    "{lang:?}: {key} is indented otherwise"
                );
            }
        }
    }
}

// ── The languages ────────────────────────────────────────────────────────────

/// The selector lists every language, English first — each has a catalogue,
/// and a catalogue exists only complete, since a missing key does not compile.
#[test]
fn the_selector_lists_every_language_english_first() {
    // Part 3 of pre-release prompt 1: every language ships. This test was
    // `the_selector_lists_only_complete_catalogues` and filtered `Lang::ALL`
    // by `catalogue().is_some()`, which Part 2 needed while English alone had
    // a catalogue; `catalogue()` now returns one for every language, so the
    // selector is `Lang::ALL` itself and what is left to pin is its order.
    assert_eq!(Lang::ALL[0], Lang::En);
    assert_eq!(Lang::ALL.len(), 6);
}

/// Each language is listed by its own name, whatever language is in use.
#[test]
fn each_language_is_named_in_itself() {
    let names: Vec<&str> = Lang::ALL.iter().map(|l| l.native_name()).collect();
    assert_eq!(
        names,
        [
            "English",
            "Español",
            "Українська",
            "Deutsch",
            "Italiano",
            "日本語"
        ]
    );
}

/// The codes round-trip, and nothing else names a language.
#[test]
fn a_code_names_one_language_and_nothing_else_does() {
    for lang in Lang::ALL {
        assert_eq!(Lang::from_code(lang.code()), Some(lang));
    }
    // `fr` named a language until `REL-07` (2026-12-06) and is now as unknown
    // as any other code.
    for other in [
        "", "EN", "en-GB", "ar", "he", "english", " en", "fr", "fr-FR",
    ] {
        assert_eq!(Lang::from_code(other), None, "{other:?}");
    }
}

/// Every language can be put in use, and is the one in use afterwards.
#[test]
fn every_language_can_be_put_in_use() {
    // Part 3 of pre-release prompt 1: this was
    // `an_unshipped_language_cannot_be_put_in_use`, which set each language
    // without a catalogue and checked English stayed. There is no such
    // language left (`catalogue()` is total), so that loop would pass over
    // nothing; what `set` must do now is put every language in use.
    for lang in Lang::ALL {
        set(lang);
        assert_eq!(current(), lang);
    }
    set(Lang::En);
}

/// The plural rules, at the numbers where each changes form (CLDR).
#[test]
fn the_plural_rules_pick_the_right_form() {
    use PluralForm::{Few, Many, One, Other};
    let cases: [(Lang, &[(u64, PluralForm)]); 3] = [
        (Lang::En, &[(0, Other), (1, One), (2, Other), (21, Other)]),
        (
            Lang::Uk,
            &[
                (0, Many),
                (1, One),
                (2, Few),
                (4, Few),
                (5, Many),
                (11, Many),
                (12, Many),
                (14, Many),
                (21, One),
                (22, Few),
                (25, Many),
                (101, One),
                (111, Many),
                (1000, Many),
            ],
        ),
        (Lang::Ja, &[(0, Other), (1, Other), (2, Other)]),
    ];
    for (lang, numbers) in cases {
        for (n, form) in numbers {
            assert_eq!(lang.plural_form(*n), *form, "{lang:?} {n}");
        }
    }
    for lang in [Lang::Es, Lang::De, Lang::It] {
        assert_eq!(lang.plural_form(1), One);
        assert_eq!(lang.plural_form(0), Other);
        assert_eq!(lang.plural_form(2), Other);
    }
}

// ── Composition ──────────────────────────────────────────────────────────────

/// A template is filled by name, in any order, and a value is put in as it
/// is — braces in it are not read as placeholders.
#[test]
fn fill_puts_each_value_where_its_name_is() {
    assert_eq!(
        fill("{b} before {a}", &[("a", &1), ("b", &"two")]),
        "two before 1"
    );
    assert_eq!(fill("x {name} y", &[("name", &"{n}")]), "x {n} y");
    assert_eq!(fill("unfilled {gone}", &[]), "unfilled {gone}");
    assert_eq!(fill("no close {", &[]), "no close {");
}

/// A count takes the form its number needs, with the number in it.
#[test]
fn plural_fills_in_the_count() {
    set(Lang::En);
    let p = super::Plural {
        one: "{n} file",
        other: "{n} files",
        ..super::Plural::EMPTY
    };
    assert_eq!(plural(&p, 1), "1 file");
    assert_eq!(plural(&p, 3), "3 files");
}

// ── Messages from outside the interface ─────────────────────────────────────

/// A known message is replaced whole; a message with a detail keeps the detail
/// as it is; a message nothing knows is shown as it is.
#[test]
fn core_messages_are_matched_by_their_fixed_text() {
    set(Lang::En);
    let pseudo: &'static super::Catalogue = Box::leak(Box::new(
        EN.mapped(&|s: Text| Box::leak(format!("<{s}>").into_boxed_str())),
    ));
    assert_eq!(
        translate_core(crate::vault::error::ERR_WRONG_PASSWORD, pseudo),
        "<Wrong password.>"
    );
    assert_eq!(
        translate_core("cannot read vault: Access is denied. (os error 5)", pseudo),
        "<cannot read vault: Access is denied. (os error 5)>"
    );
    // The template with the most fixed text wins, and a known message in one
    // of its parts is translated too.
    assert_eq!(
        translate_core(
            "cannot move the recovered save: x; the copy at C:\\v could not be read back",
            pseudo
        ),
        "<<cannot move the recovered save: x>; the copy at C:\\v could not be read back>",
    );
    assert_eq!(
        translate_core(
            "the temp file changed after it was read; the copy at C:\\v could not be read back",
            pseudo
        ),
        "<<the temp file changed after it was read>; the copy at C:\\v could not be read back>"
    );
    assert_eq!(
        translate_core("NCryptEncrypt: 0x8009", pseudo),
        "NCryptEncrypt: 0x8009"
    );
    // In English the function changes nothing.
    for message in [
        crate::vault::error::ERR_MALFORMED,
        "cannot read vault: denied",
        "anything at all",
    ] {
        assert_eq!(core_message(message), message);
    }
}

/// Two placeholders with nothing between them never match, and a template
/// with none matches only itself.
#[test]
fn a_template_matches_only_what_it_can_tell_apart() {
    assert!(match_template("{a}{b}", "xy").is_none());
    assert!(match_template("plain", "plain").is_some());
    assert!(match_template("plain", "plain and more").is_none());
    let (fixed, parts) = match_template("a {x} b {y}.", "a 1 b 2.").unwrap();
    assert_eq!(fixed, "a  b .".len());
    assert_eq!(parts, [("x", "1"), ("y", "2")]);
}

/// The English text of every entry `core_message` knows is, character for
/// character, a message its module writes — reword one there and this fails,
/// rather than the message going untranslated in silence.
#[test]
fn every_core_entry_is_a_message_some_module_writes() {
    let literals = core_literals();
    for pick in &CORE {
        let template = pick(&EN);
        assert!(
            literals
                .iter()
                .any(|(_, l)| match_template(template, l).is_some()),
            "{template:?} is not written by any module any more"
        );
    }
}

/// What `core_message` leaves as it is, on purpose: diagnostics that name a
/// Windows call, a primitive or an internal invariant, so that a report of one
/// can be searched for as written, and the symbol names the recovery-code
/// screen names in its own catalogue entries (`symbol_*`). Nothing else may be
/// missing from the catalogue.
const UNTRANSLATED: [&str; 45] = [
    "NCryptCreatePersistedKey: {create_result:?}",
    "NCryptFinalizeKey: {finalize_result:?}",
    "NCryptDeleteKey: {del_result:?}",
    "Argon2 params error: {e}",
    "Argon2id derivation failed: {e}",
    "invalid padded length",
    "invalid padding byte",
    "padding underflow",
    "padding bytes are inconsistent",
    "cipher init failed: {e}",
    "Diffie-Hellman produced a degenerate shared secret",
    "HKDF expand failed: {e}",
    "Argon2id cost parameters out of range: m={}, t={}, p={}",
    "OsRng failed: {e}",
    "dollar sign",
    "equals sign",
    "the letter U",
    "payload too large",
    "DPAPI protect failed: {e}",
    "DPAPI protect returned nothing",
    "stored blob too large",
    "DPAPI unprotect failed: {e}",
    "registry read failed: {:#x}",
    "the stored value is empty",
    "cannot open the registry key: {:#x}",
    "cannot write the registry value: {:#x}",
    "cannot delete the registry value: {:#x}",
    "HMAC init failed: {e}",
    "counter decode failed",
    "counter HMAC verification failed",
    "vault body length out of range",
    "this user's SID could not be read",
    "the Global\\ namespace was refused for want of SeCreateGlobalPrivilege",
    "CreateMutexW failed",
    "NCryptSetProperty(length): {set_result:?}",
    "NCryptEncrypt (size query): {size_result:?}",
    "Encrypted blob too large: {} bytes (max 512)",
    "Unsealed supplement has unexpected length: {actual_size}",
    "orphan sweep skipped: {why}",
    "cleanup_orphan_tpm_keys: failed to open TPM provider",
    "Failed to delete an orphan key: {del_result:?}",
    "TPM blob does not fit its slot",
    "Ciphertext too large for header",
    "serialize failed: {e}",
    "serialize failed: empty payload",
];

/// Every message the modules outside the interface can put in front of a user
/// has a catalogue entry `core_message` translates it with — or is one of the
/// [`UNTRANSLATED`] diagnostics, each still written by its module.
#[test]
fn every_message_the_modules_can_show_has_an_entry() {
    let literals = core_literals();
    let mut missing = Vec::new();
    for (place, literal) in &literals {
        // A phrase: two words or more. A single word is a name, an id or a
        // key, never a message.
        let words = literal
            .split(|c: char| !c.is_alphabetic())
            .filter(|w| w.chars().count() >= 2)
            .count();
        if words < 2 || !literal.contains(' ') || UNTRANSLATED.contains(&literal.as_str()) {
            continue;
        }
        // Each `{…}` of a format string stands for a runtime part.
        let sample = {
            let mut out = String::new();
            let mut depth = 0;
            for c in literal.chars() {
                match c {
                    '{' => {
                        if depth == 0 {
                            out.push('\u{1}');
                        }
                        depth += 1;
                    }
                    '}' => depth -= 1,
                    _ if depth == 0 => out.push(c),
                    _ => {}
                }
            }
            out
        };
        if !CORE
            .iter()
            .any(|pick| match_template(pick(&EN), &sample).is_some())
        {
            missing.push(format!("{place}: {literal:?}"));
        }
    }
    assert!(
        missing.is_empty(),
        "messages with no catalogue entry — add a `core_*` entry, or list a \
         diagnostic in UNTRANSLATED:\n{}",
        missing.join("\n")
    );
    for entry in UNTRANSLATED {
        assert!(
            literals.iter().any(|(_, l)| l == entry),
            "{entry:?} is in UNTRANSLATED but no module writes it any more"
        );
    }
}

/// The production string literals of `vault`, `crypto`, `notes`, `platform`,
/// `security` and `backup`, outside diagnostics (`eprintln!`, assertions,
/// `expect`), with where each is.
fn core_literals() -> Vec<(String, String)> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut out = Vec::new();
    for module in ["vault", "crypto", "notes", "platform", "security", "backup"] {
        let mut files: Vec<_> = std::fs::read_dir(root.join(module))
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| {
                p.extension().is_some_and(|e| e == "rs")
                    && !p.to_string_lossy().ends_with("_stress.rs")
            })
            .collect();
        files.sort();
        for path in files {
            let source = std::fs::read_to_string(&path).unwrap();
            for lit in crate::release::production_literals(&source) {
                let diagnostic = [
                    "eprintln!(",
                    "assert",
                    "panic!(",
                    ".expect(",
                    "unreachable!(",
                ]
                .iter()
                .any(|m| lit.before.contains(m));
                if !diagnostic {
                    out.push((format!("{}:{}", path.display(), lit.line + 1), lit.text));
                }
            }
        }
    }
    out
}

// ── The preference file ──────────────────────────────────────────────────────

fn pref_dir(label: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("agamemlock_i18n_pref_{label}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Every way the file can be absent or wrong reads as no preference — English,
/// silently: missing, empty, unknown, too
/// long, not text, or not a file at all.
#[test]
fn a_missing_or_unusable_preference_is_no_preference() {
    use super::pref::{load_from, FILE};
    let dir = pref_dir("unusable");
    assert_eq!(load_from(&dir), None, "missing");
    let bad: Vec<Vec<u8>> = vec![
        b"".to_vec(),
        b"xx".to_vec(),
        b"EN".to_vec(),
        b"en en".to_vec(),
        b"en\0".to_vec(),
        vec![b' '; 15].into_iter().chain(*b"en").collect(),
        vec![0xFF, 0xFE, b'e', b'n'],
    ];
    // Part 3 of pre-release prompt 1: the codes of languages without a
    // catalogue were added to `bad` here. Every language has one now, so
    // there are none to add, and every code reads back (the round-trip test).
    for content in bad {
        std::fs::write(dir.join(FILE), &content).unwrap();
        assert_eq!(load_from(&dir), None, "{content:?}");
    }
    std::fs::remove_file(dir.join(FILE)).unwrap();
    std::fs::create_dir(dir.join(FILE)).unwrap();
    assert_eq!(load_from(&dir), None, "a folder by that name");
    let _ = std::fs::remove_dir_all(&dir);
}

/// What `save_to` writes, `load_from` reads back — with or without the line
/// ending an editor would add — and the file holds the code and nothing else.
#[test]
fn a_saved_language_is_read_back_and_is_only_its_code() {
    use super::pref::{load_from, save_to, FILE};
    let dir = pref_dir("roundtrip");
    for lang in Lang::ALL {
        save_to(&dir, lang).unwrap();
        assert_eq!(
            std::fs::read(dir.join(FILE)).unwrap(),
            lang.code().as_bytes()
        );
        assert_eq!(load_from(&dir), Some(lang));
        std::fs::write(dir.join(FILE), format!("{}\r\n", lang.code())).unwrap();
        assert_eq!(load_from(&dir), Some(lang));
    }
    // A save over a file replaces it, and leaves nothing staged beside it.
    std::fs::write(dir.join(FILE), "garbage that is too long to be a code").unwrap();
    save_to(&dir, Lang::En).unwrap();
    assert_eq!(load_from(&dir), Some(Lang::En));
    let names: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(names, [std::ffi::OsString::from(FILE)]);
    // A folder that does not exist yet is created, as the vault's is.
    let deeper = dir.join("not-yet");
    save_to(&deeper, Lang::En).unwrap();
    assert_eq!(load_from(&deeper), Some(Lang::En));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Nothing is written into a folder a panic wipe has begun destroying — the
/// rule every other writer keeps.
#[test]
fn no_preference_is_written_into_a_folder_being_destroyed() {
    let dir = crate::platform::redirect_vault_dir("i18n_pref_destroyed");
    crate::vault::storage::begin_vault_destruction();
    assert_eq!(
        super::pref::save(Lang::En),
        Err(crate::vault::storage::ERR_VAULT_DESTROYED.to_owned())
    );
    assert!(!dir.join(super::pref::FILE).exists());
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// The preference is resolved like the vault: the file sits in the vault's
/// own folder, whatever that folder is for this build, and a folder with no
/// file in it starts the interface in English.
#[test]
fn the_preference_lives_beside_the_vault() {
    let dir = crate::platform::redirect_vault_dir("i18n_pref_beside");
    assert_eq!(super::pref::load(), Lang::En);
    super::pref::save(Lang::En).unwrap();
    assert!(dir.join(super::pref::FILE).is_file());
    assert_eq!(super::pref::load(), Lang::En);
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// `REL-07` (2026-12-06): a preference file a 4.0.0 pre-release build left
/// saying `fr`, a language the interface no longer has — with or without a
/// line ending, as the app wrote it or as an editor might — starts the
/// interface in English, exactly as any unknown code does. It is never an error and never a panic:
/// `main` runs `i18n::set(i18n::pref::load())` before the first frame, so this
/// is the whole of the start-up path the stale file can reach. The file is
/// left as it is, and the next language the user picks replaces it.
#[test]
fn a_saved_french_preference_starts_the_interface_in_english() {
    let dir = crate::platform::redirect_vault_dir("i18n_pref_french");
    for stale in ["fr", "fr\r\n", "fr\n", "fr-FR"] {
        std::fs::write(dir.join(super::pref::FILE), stale).unwrap();
        assert_eq!(super::pref::load_from(&dir), None, "{stale:?}");
        // What `main` does with it, on this thread's language.
        set(Lang::Uk);
        set(super::pref::load());
        assert_eq!(current(), Lang::En, "{stale:?} did not start in English");
        assert!(
            std::fs::read(dir.join(super::pref::FILE)).unwrap() == stale.as_bytes(),
            "reading the stale preference rewrote it"
        );
    }
    // The next pick replaces it.
    super::pref::save(Lang::Es).unwrap();
    assert_eq!(super::pref::load(), Lang::Es);
    set(Lang::En);
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// A language picked in the interface is in use at once and saved for the
/// next start; picking the one in use writes nothing.
#[test]
fn picking_a_language_applies_it_and_saves_it() {
    let dir = crate::platform::redirect_vault_dir("i18n_pick");
    let ctx = crate::app::test_context();
    let mut app = crate::app::App::with_context(&ctx, None);
    set(Lang::En);
    app.set_language(Lang::En);
    assert!(
        !dir.join(super::pref::FILE).exists(),
        "the language in use was picked again: nothing to save"
    );
    // Part 3 of pre-release prompt 1: this loop picked each language without
    // a catalogue and checked English stayed. There is none left, so it picks
    // each language and checks it is in use and saved.
    for lang in Lang::ALL.into_iter().filter(|l| *l != Lang::En) {
        app.set_language(lang);
        assert_eq!(current(), lang);
        assert_eq!(super::pref::load(), lang);
    }
    app.set_language(Lang::En);
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

// ── The faces that draw the catalogues ───────────────────────────────────────

/// The codepoints a TrueType font maps, read from its `cmap` table (the
/// Windows Unicode subtables: format 12, or format 4 if there is none). Enough
/// of the format for the bundled faces, and no crate for it.
fn cmap(font: &[u8]) -> std::collections::BTreeSet<char> {
    let u16_at = |o: usize| u16::from_be_bytes([font[o], font[o + 1]]);
    let u32_at = |o: usize| u32::from_be_bytes([font[o], font[o + 1], font[o + 2], font[o + 3]]);
    let tables = usize::from(u16_at(4));
    let cmap = (0..tables)
        .map(|i| 12 + 16 * i)
        .find(|&r| &font[r..r + 4] == b"cmap")
        .map(|r| u32_at(r + 8) as usize)
        .expect("a font with no cmap table");
    let subtables: Vec<(u16, u16, usize)> = (0..usize::from(u16_at(cmap + 2)))
        .map(|i| {
            let r = cmap + 4 + 8 * i;
            (u16_at(r), u16_at(r + 2), cmap + u32_at(r + 4) as usize)
        })
        .collect();
    let mut chars = std::collections::BTreeSet::new();
    if let Some(&(_, _, t)) = subtables
        .iter()
        .find(|s| (s.0, s.1) == (3, 10) && u16_at(s.2) == 12)
    {
        for g in 0..u32_at(t + 12) as usize {
            let (start, end) = (u32_at(t + 16 + 12 * g), u32_at(t + 20 + 12 * g));
            chars.extend((start..=end).filter_map(char::from_u32));
        }
        return chars;
    }
    let &(_, _, t) = subtables
        .iter()
        .find(|s| (s.0, s.1) == (3, 1) && u16_at(s.2) == 4)
        .expect("a font with no Windows Unicode cmap");
    let segments = usize::from(u16_at(t + 6)) / 2;
    for s in 0..segments {
        let end = u16_at(t + 14 + 2 * s);
        let start = u16_at(t + 16 + 2 * segments + 2 * s);
        let delta = u16_at(t + 16 + 4 * segments + 2 * s);
        let range_at = t + 16 + 6 * segments + 2 * s;
        let range = usize::from(u16_at(range_at));
        for c in start..=end {
            if c == 0xFFFF {
                continue;
            }
            let glyph = if range == 0 {
                c.wrapping_add(delta)
            } else {
                let g = u16_at(range_at + range + 2 * usize::from(c - start));
                if g == 0 {
                    0
                } else {
                    g.wrapping_add(delta)
                }
            };
            if glyph != 0 {
                chars.extend(char::from_u32(u32::from(c)));
            }
        }
    }
    chars
}

const PLEX_SANS: &[u8] = include_bytes!("../../assets/fonts/IBMPlexSans-Regular.ttf");
const PLEX_SANS_MEDIUM: &[u8] = include_bytes!("../../assets/fonts/IBMPlexSans-Medium.ttf");
const JAPANESE: &[u8] = include_bytes!("../../assets/fonts/AgamemLockSansJP-Regular.ttf");
const JAPANESE_MEDIUM: &[u8] = include_bytes!("../../assets/fonts/AgamemLockSansJP-Medium.ttf");

/// Every character a catalogue paints, with the language names the selector
/// paints in every language.
fn painted_chars(lang: Lang) -> std::collections::BTreeSet<char> {
    let mut chars: std::collections::BTreeSet<char> = lang
        .catalogue()
        .entries()
        .into_iter()
        .flat_map(|(_, strings)| strings)
        .flat_map(str::chars)
        .filter(|c| *c != '\n')
        .collect();
    if lang == Lang::Ja {
        chars.extend(Lang::Ja.native_name().chars());
    } else {
        for l in Lang::ALL.into_iter().filter(|l| *l != Lang::Ja) {
            chars.extend(l.native_name().chars());
        }
    }
    chars
}

/// IBM Plex Sans, in both weights the interface uses, carries every letter
/// and mark of the Latin and Cyrillic languages: accents, `ñ ß œ ç`, `ї є ґ`,
/// `« » „ “ ’` and the no-break space. The only characters it leaves to
/// another face are the symbols English already uses (`⚠`, `🔍`, `⇅`, …),
/// drawn as they were before the translations.
#[test]
fn plex_carries_every_latin_and_cyrillic_character() {
    let english = painted_chars(Lang::En);
    for face in [PLEX_SANS, PLEX_SANS_MEDIUM] {
        let plex = cmap(face);
        for lang in Lang::ALL.into_iter().filter(|l| *l != Lang::Ja) {
            let missing: String = painted_chars(lang)
                .into_iter()
                .filter(|c| !plex.contains(c) && !english.contains(c))
                .collect();
            assert!(missing.is_empty(), "{lang:?}: Plex has no {missing:?}");
        }
    }
}

/// The Japanese face carries every character of the Japanese catalogue that
/// Plex does not, apart from the symbols English already uses — and, since it
/// is consulted only after every other face, that is all it ever draws.
#[test]
fn the_japanese_face_carries_the_japanese_catalogue() {
    let (plex, japanese) = (cmap(PLEX_SANS), cmap(JAPANESE));
    let english = painted_chars(Lang::En);
    let missing: String = painted_chars(Lang::Ja)
        .into_iter()
        .filter(|c| !plex.contains(c) && !japanese.contains(c) && !english.contains(c))
        .collect();
    assert!(missing.is_empty(), "no bundled face draws {missing:?}");
    assert_eq!(
        japanese,
        cmap(JAPANESE_MEDIUM),
        "the two weights cover different text"
    );
}

/// The Japanese face changes no other text: it maps no character another
/// language paints, nothing Plex already draws, and nothing below U+3000 —
/// no Latin, no Cyrillic, no punctuation or symbol a note in any language
/// could have been drawing with another face.
#[test]
fn the_japanese_face_draws_nothing_another_language_uses() {
    let (plex, japanese) = (cmap(PLEX_SANS), cmap(JAPANESE));
    for lang in Lang::ALL.into_iter().filter(|l| *l != Lang::Ja) {
        let shared: String = painted_chars(lang)
            .into_iter()
            .filter(|c| japanese.contains(c))
            .collect();
        assert!(
            shared.is_empty(),
            "{lang:?} paints {shared:?}, which the Japanese face maps"
        );
    }
    let overlap: String = japanese.intersection(&plex).collect();
    assert!(
        overlap.is_empty(),
        "the Japanese face maps {overlap:?}, which Plex draws"
    );
    assert!(
        japanese.iter().all(|c| u32::from(*c) >= 0x3000),
        "{japanese:?}"
    );
}

/// Both Japanese faces are in every family after every bundled face and
/// before the system fallback, the medium cut in the medium family.
#[test]
fn the_japanese_face_comes_after_every_bundled_face() {
    use crate::app::{
        build_font_definitions, JAPANESE_FONT, JAPANESE_FONT_MEDIUM, SYSTEM_FALLBACK_FONT,
    };
    let stand_in = PLEX_SANS.to_vec();
    let fonts = build_font_definitions(Some(stand_in), true);
    for (family, faces) in &fonts.families {
        let medium =
            *family == eframe::egui::FontFamily::Name(crate::ui::theme::FONT_MEDIUM.into());
        let want = if medium {
            JAPANESE_FONT_MEDIUM
        } else {
            JAPANESE_FONT
        };
        let n = faces.len();
        assert_eq!(faces[n - 1], SYSTEM_FALLBACK_FONT, "{family:?}");
        assert_eq!(faces[n - 2], want, "{family:?}: {faces:?}");
    }
}

/// The vault-name hint and error on the create screen name the characters the
/// field accepts, in every language: a–z, A–Z and 0–9 (Japanese: 英字, Latin
/// letters). The field silently drops everything else, so a hint that says
/// "letters" in a language whose letters are Cyrillic or accented promised what
/// the field refuses (global review, Part 1). The rename dialog's
/// `name_invalid` already said it this way.
///
/// `I18N-03` (2026-12-06) adds the Add Contact name hint: that field keeps
/// only ASCII letters and digits (`identity_dialog::sanitize_contact_name`),
/// and dropped everything else without a word. It names no hyphen, because
/// the contact field accepts none.
#[test]
fn the_vault_name_strings_name_the_characters_the_field_accepts() {
    for lang in Lang::ALL {
        let c = lang.catalogue();
        for (key, text) in [
            ("create_name_hint", c.create_name_hint),
            ("create_name_invalid", c.create_name_invalid),
            ("name_invalid", c.name_invalid),
            ("id_contact_name_hint", c.id_contact_name_hint),
            ("id_contact_name_rejected", c.id_contact_name_rejected),
        ] {
            let latin = if lang == Lang::Ja && text.contains('\u{82f1}') {
                true
            } else {
                text.contains("a\u{2013}z") && text.contains("A\u{2013}Z")
            };
            assert!(
                latin && (text.contains("0\u{2013}9") || lang == Lang::Ja),
                "{lang:?}: {key} = {text:?} does not name the accepted characters"
            );
        }
    }
}

/// Help's entry for the note-list buttons shows them as they are painted:
/// `[Edit] / [Save]`, or a language's short forms where the full word does not
/// fit the 40 px button (`note_list::tests::the_header_row_labels_fit_their_buttons`).
/// A label that said "[Редагувати]" beside a button that says "Редаг." would
/// send the user looking for a button that is not there.
#[test]
fn help_names_the_header_buttons_as_they_are_painted() {
    for lang in Lang::ALL {
        let c = lang.catalogue();
        assert_eq!(
            c.wiki_1_4_label,
            format!("[{}] / [{}]", c.note_edit, c.note_save),
            "{lang:?}"
        );
    }
}
