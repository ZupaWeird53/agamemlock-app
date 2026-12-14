//! The user interface's languages: one catalogue of every user-visible string
//! per language, compiled in, and the one language in use.
//!
//! # What is translated, and what is not
//!
//! Every string the application window shows is a field of [`Catalogue`]:
//! titles, labels, buttons, hints, tooltips, checklists, strength words, status
//! lines, errors, confirmations, shortcut descriptions, the Features Wiki and
//! About. **Not** translated, by design: what the user typed or stored (note
//! titles and text, vault and contact names, tag names they chose), passwords,
//! recovery codes, keys and fingerprints, key names (`Ctrl`, `Esc`), file
//! names, and the words a user types to confirm (`WIPE`, `CONFIRM`) — the
//! translated instruction names them exactly. `agamemlock-decrypt` and every
//! log line stay English: the modules it shares with the application (`vault`,
//! `crypto`, `notes`, `platform`) keep their English messages, and the
//! application translates a message of theirs where it shows it
//! ([`core_message`]).
//!
//! # Why a struct and not a table
//!
//! A catalogue is a struct literal with one field per string. A key missing
//! from a language is a **compile error**, not a fallback found at run time —
//! there is no fallback at all, in release or anywhere else. What a struct
//! cannot check (a string left empty, a placeholder renamed or dropped, a
//! plural form missing for a language whose rule needs it) is checked by this
//! module's tests over every shipped catalogue.
//!
//! # Composition
//!
//! A string with a variable part is one template with named placeholders
//! (`{n}`, `{name}`), filled by [`fill`], so each language puts the variable
//! where its grammar does. Translated fragments are never concatenated. A count
//! goes through [`Plural`] and the language's own plural rule ([`plural`]).
//!
//! # The language in use
//!
//! Process-wide in the application ([`set`], [`current`]); in tests it is per
//! thread, so a test that paints in another language cannot change the
//! language another test is painting in — the same reasoning as
//! `platform::VAULT_DIR_OVERRIDE`.

mod de;
mod en;
mod es;
mod it;
mod ja;
pub mod pref;
mod uk;

pub use en::Catalogue;

/// A plain string.
pub type Text = &'static str;

/// A string that depends on a count. Each form is a template with `{n}` where
/// the number goes, and only the forms the language's rule uses are filled in
/// (English and the Romance and Germanic languages: `one` and `other`;
/// Ukrainian: `one`, `few` and `many`; Japanese: `other`).
#[derive(Debug, Clone, Copy)]
pub struct Plural {
    pub one: Text,
    pub few: Text,
    pub many: Text,
    pub other: Text,
}

impl Plural {
    /// Every form empty: what a language's literal starts from with `..`.
    pub const EMPTY: Self = Self {
        one: "",
        few: "",
        many: "",
        other: "",
    };
}

/// The languages the interface can be in, in the order the selector lists
/// them: English, Spanish, Ukrainian, German, Italian and Japanese.
///
/// A code that names none of these — including one a language removed from
/// this list left in the preference file — starts the interface in English
/// (`pref::load_from`; `REL-07`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Lang {
    En,
    Es,
    Uk,
    De,
    It,
    Ja,
}

impl Lang {
    /// Every language, in the selector's order: English first.
    pub const ALL: [Self; 6] = [Self::En, Self::Es, Self::Uk, Self::De, Self::It, Self::Ja];

    /// The code written to the preference file.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::Es => "es",
            Self::Uk => "uk",
            Self::De => "de",
            Self::It => "it",
            Self::Ja => "ja",
        }
    }

    /// The language's own name for itself, which is how the selector lists it
    /// whatever language is in use.
    #[must_use]
    pub const fn native_name(self) -> &'static str {
        match self {
            Self::En => "English",
            Self::Es => "Espa\u{f1}ol",
            Self::Uk => "\u{423}\u{43a}\u{440}\u{430}\u{457}\u{43d}\u{441}\u{44c}\u{43a}\u{430}",
            Self::De => "Deutsch",
            Self::It => "Italiano",
            Self::Ja => "\u{65e5}\u{672c}\u{8a9e}",
        }
    }

    /// The language a code names, if any.
    #[must_use]
    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|l| l.code() == code)
    }

    /// This language's catalogue. Every language has one, and a catalogue
    /// exists only complete (a missing key does not compile), so every
    /// language can be chosen. Part 2 of pre-release prompt 1 shipped English
    /// alone and this returned an `Option`, `None` for a language still
    /// waiting for its translation; with every language translated there is no such
    /// language left, and the type says so.
    #[must_use]
    pub const fn catalogue(self) -> &'static Catalogue {
        match self {
            Self::En => &en::EN,
            Self::Es => &es::ES,
            Self::Uk => &uk::UK,
            Self::De => &de::DE,
            Self::It => &it::IT,
            Self::Ja => &ja::JA,
        }
    }

    /// The plural category of `n` in this language.
    #[must_use]
    pub const fn plural_form(self, n: u64) -> PluralForm {
        match self {
            // CLDR: "one" is exactly 1.
            Self::En | Self::De | Self::It | Self::Es => {
                if n == 1 {
                    PluralForm::One
                } else {
                    PluralForm::Other
                }
            }
            // CLDR, integers: one = n%10=1 and n%100≠11; few = n%10 in 2..4 and
            // n%100 not in 12..14; many = everything else.
            Self::Uk => {
                let (d, h) = (n % 10, n % 100);
                if d == 1 && h != 11 {
                    PluralForm::One
                } else if d >= 2 && d <= 4 && !(h >= 12 && h <= 14) {
                    PluralForm::Few
                } else {
                    PluralForm::Many
                }
            }
            Self::Ja => PluralForm::Other,
        }
    }

    /// The plural forms this language's rule can select — what the tests hold
    /// every plural entry of its catalogue to filling in.
    #[cfg(test)]
    #[must_use]
    const fn plural_forms(self) -> &'static [PluralForm] {
        match self {
            Self::En | Self::De | Self::It | Self::Es => &[PluralForm::One, PluralForm::Other],
            Self::Uk => &[PluralForm::One, PluralForm::Few, PluralForm::Many],
            Self::Ja => &[PluralForm::Other],
        }
    }
}

/// A plural category (CLDR's names).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PluralForm {
    One,
    Few,
    Many,
    Other,
}

impl Plural {
    /// The form for `form`.
    #[must_use]
    pub const fn form(&self, form: PluralForm) -> Text {
        match form {
            PluralForm::One => self.one,
            PluralForm::Few => self.few,
            PluralForm::Many => self.many,
            PluralForm::Other => self.other,
        }
    }
}

// ── The language in use ──────────────────────────────────────────────────────

#[cfg(not(test))]
static CURRENT: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

#[cfg(test)]
thread_local! {
    static CURRENT: std::cell::Cell<Lang> = const { std::cell::Cell::new(Lang::En) };
    /// A catalogue painted instead of the current language's: the
    /// pseudo-locale of the fit test.
    static OVERRIDE: std::cell::Cell<Option<&'static Catalogue>> =
        const { std::cell::Cell::new(None) };
}

/// The language in use.
#[must_use]
pub fn current() -> Lang {
    #[cfg(not(test))]
    {
        Lang::ALL[usize::from(CURRENT.load(std::sync::atomic::Ordering::Relaxed))
            .min(Lang::ALL.len() - 1)]
    }
    #[cfg(test)]
    {
        CURRENT.with(std::cell::Cell::get)
    }
}

/// Puts the interface in `lang`. It takes effect from the next frame.
pub fn set(lang: Lang) {
    #[cfg(not(test))]
    {
        let i = Lang::ALL.iter().position(|l| *l == lang).unwrap_or(0);
        #[allow(clippy::cast_possible_truncation)] // six languages
        CURRENT.store(i as u8, std::sync::atomic::Ordering::Relaxed);
    }
    #[cfg(test)]
    CURRENT.with(|c| c.set(lang));
}

/// The catalogue of the language in use.
#[must_use]
pub fn t() -> &'static Catalogue {
    #[cfg(test)]
    if let Some(c) = OVERRIDE.with(std::cell::Cell::get) {
        return c;
    }
    current().catalogue()
}

/// The English catalogue, for the tests that compare a language with it.
#[cfg(test)]
#[must_use]
pub fn en_catalogue() -> &'static Catalogue {
    &en::EN
}

/// Paints this thread in `catalogue` instead of the current language's, until
/// called with `None`.
#[cfg(test)]
pub fn override_catalogue(catalogue: Option<&'static Catalogue>) {
    OVERRIDE.with(|o| o.set(catalogue));
}

// ── Composition ──────────────────────────────────────────────────────────────

/// `template` with each `{name}` replaced by its value from `args`.
///
/// A placeholder with no value is left as it is — a test checks that every
/// language's template has exactly the English template's placeholders, so this
/// does not happen with a shipped catalogue.
#[must_use]
pub fn fill(template: &str, args: &[(&str, &dyn std::fmt::Display)]) -> String {
    let mut out = String::with_capacity(template.len() + 16);
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let Some(close) = after.find('}') else {
            out.push_str(&rest[open..]);
            return out;
        };
        let name = &after[..close];
        if let Some((_, value)) = args.iter().find(|(n, _)| *n == name) {
            use std::fmt::Write as _;
            let _ = write!(out, "{value}");
        } else {
            out.push_str(&rest[open..=open + 1 + close]);
        }
        rest = &after[close + 1..];
    }
    out.push_str(rest);
    out
}

/// The form of `p` for `n` in the language in use, with `{n}` filled in.
#[must_use]
pub fn plural(p: &Plural, n: u64) -> String {
    plural_with(p, n, &[])
}

/// [`plural`] with more placeholders than `{n}`.
#[must_use]
pub fn plural_with(p: &Plural, n: u64, args: &[(&str, &dyn std::fmt::Display)]) -> String {
    let form = p.form(current().plural_form(n));
    let mut all: Vec<(&str, &dyn std::fmt::Display)> = vec![("n", &n)];
    all.extend_from_slice(args);
    fill(form, &all)
}

/// The placeholders of a template, in order of first appearance.
#[cfg(test)]
#[must_use]
fn placeholders(template: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        let after = &rest[open + 1..];
        let Some(close) = after.find('}') else { break };
        let name = after[..close].to_owned();
        if !out.contains(&name) {
            out.push(name);
        }
        rest = &after[close + 1..];
    }
    out.sort();
    out
}

// ── Messages from the shared modules ─────────────────────────────────────────

/// A message from a module outside the user interface, in the language in use.
///
/// The modules `agamemlock-decrypt` shares (`vault`, `crypto`, `notes`,
/// `platform`) keep their English text, because the command-line tool and the
/// log are English; `security` and `backup` keep theirs too, so that one rule
/// covers every message that arrives as a `String` or an error. The interface
/// shows each of them through this function, which knows them by their English
/// text ([`en::CORE`]):
///
/// - a message that is exactly one of them is replaced by its entry;
/// - a message with a runtime part (`cannot read vault: <reason>`) is matched
///   against the template's fixed text, and each part is put into the entry of
///   the language in use — itself translated first, when it is a known message
///   too, so `reason; the copy at …` translates both halves;
/// - a part nothing knows — a reason the operating system wrote, a file name,
///   a count — is kept exactly as it is: Windows already gives its reasons in
///   the user's language, and a name is data.
///
/// A message this function does not know is shown as it is.
/// `every_message_the_modules_can_show_has_an_entry` holds every message those
/// modules write to having an entry, so that set is empty for user-facing
/// messages; what is left are diagnostics that name a Windows call or a
/// primitive (`NCryptEncrypt: …`), which stay as written so that a report of
/// one can be searched for.
#[must_use]
pub fn core_message(english: &(impl std::fmt::Display + ?Sized)) -> String {
    translate_core(&english.to_string(), t())
}

/// [`core_message`] into `into`: the best match among [`en::CORE`] — the one
/// with the most fixed text — with its parts translated in turn.
fn translate_core(message: &str, into: &Catalogue) -> String {
    // (fixed text matched, which template, each placeholder's part)
    type Match<'m> = (usize, usize, Vec<(&'static str, &'m str)>);
    let mut best: Option<Match<'_>> = None;
    for (i, pick) in en::CORE.iter().enumerate() {
        let template = pick(&en::EN);
        if let Some((fixed, parts)) = match_template(template, message) {
            if best.as_ref().is_none_or(|(f, _, _)| fixed > *f) {
                best = Some((fixed, i, parts));
            }
        }
    }
    let Some((_, i, parts)) = best else {
        return message.to_owned();
    };
    let translated: Vec<(&str, String)> = parts
        .into_iter()
        .map(|(name, part)| (name, translate_core(part, into)))
        .collect();
    let args: Vec<(&str, &dyn std::fmt::Display)> = translated
        .iter()
        .map(|(name, value)| (*name, value as &dyn std::fmt::Display))
        .collect();
    fill(en::CORE[i](into), &args)
}

/// Whether `message` is `template` with something in each placeholder: the
/// length of the template's fixed text, and each placeholder's name with what
/// stood in it. A placeholder takes the shortest text up to the fixed text
/// after it, and the last one takes everything up to the template's ending.
/// Two placeholders with nothing between them never match: there would be no
/// telling where one ends.
fn match_template<'m>(
    template: &'static str,
    message: &'m str,
) -> Option<(usize, Vec<(&'static str, &'m str)>)> {
    // Split the template into fixed pieces and the placeholders between them.
    let mut fixed: Vec<&'static str> = Vec::new();
    let mut names: Vec<&'static str> = Vec::new();
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        let close = open + rest[open..].find('}')?;
        fixed.push(&rest[..open]);
        names.push(&rest[open + 1..close]);
        rest = &rest[close + 1..];
    }
    fixed.push(rest);

    let mut remaining = message.strip_prefix(fixed[0])?;
    let mut parts = Vec::with_capacity(names.len());
    for (k, name) in names.iter().enumerate() {
        let after = fixed[k + 1];
        if k + 1 == names.len() {
            let part = remaining.strip_suffix(after)?;
            parts.push((*name, part));
            remaining = "";
        } else {
            if after.is_empty() {
                return None;
            }
            let at = remaining.find(after)?;
            parts.push((*name, &remaining[..at]));
            remaining = &remaining[at + after.len()..];
        }
    }
    if !remaining.is_empty() {
        return None;
    }
    Some((fixed.iter().map(|f| f.len()).sum(), parts))
}

#[cfg(test)]
mod tests;
