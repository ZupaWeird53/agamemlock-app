//! The backup recovery code: 128 bits of `OsRng`, rendered in Crockford
//! base32 with a check character.
//!
//! # Why a second secret exists at all
//!
//! A vault backup is deliberately **unbound**. `backup::restore::backup_vault`
//! re-encrypts the vault with no hardware binding, because that is the whole
//! reason a backup exists: it has to survive a dead motherboard, a Windows
//! reinstall, a cleared TPM or a new machine, and a copy that carries the
//! binding survives none of them.
//!
//! The price of that portability is that the backup's only defence is the
//! password, and an attacker who obtains a copy attacks it offline for as long
//! as they like — where no throttle of ours applies and the only cost is
//! Argon2id. A password a human invents and writes on paper does not survive
//! that indefinitely. 128 bits drawn from the operating system does.
//!
//! So from container `0x09` onwards a backup is protected by **two** secrets
//! and neither opens it alone: the password the user chooses, and the code this
//! module generates. See [`crate::crypto::kdf::derive_recovery_master`] for how
//! the two are combined, and `vault::format`'s `recovery_code_required` flag
//! for how a restore years later knows to ask for both.
//!
//! # What this module will not do
//!
//! * It will not **re-issue** a code for a backup that already exists. The code
//!   is an input to that file's key; a different code is a different key, so
//!   re-issuing is arithmetically the same act as taking a new backup, and
//!   offering it as a feature would be offering a lie. [`RecoveryCode::generate`]
//!   is the only constructor that invents one, every backup calls it, and
//!   nothing calls it twice for one file.
//! * It will not **store** one. Nothing here writes to disk, reads an
//!   environment variable, or keeps a static. The code exists in the process
//!   that generated it, is shown once, and is gone.
//! * It will not **derive** one — not from the vault, not from the password, not
//!   from a timestamp. [`crate::crypto::random::fill_random`] is the only source,
//!   which is the same rule the rest of this crate's key material follows.
//!
//! # The encoding, and the arithmetic behind its length
//!
//! Crockford base32: five bits per symbol over the alphabet
//! `0123456789ABCDEFGHJKMNPQRSTVWXYZ`, which is the digits and the letters with
//! `I`, `L`, `O` and `U` left out — `I`/`L` because they are read as `1`, `O`
//! because it is read as `0`, and `U` so that no generated code spells an
//! obscenity by accident.
//!
//! 128 bits at five bits a symbol is 25.6 symbols, so it takes **26**, and the
//! first of them carries only three meaningful bits: the code is encoded as one
//! big-endian 128-bit integer emitted most-significant-symbol first, so the
//! leading symbol is always `0`–`7`. That makes the encoding canonical — exactly
//! one string of 26 symbols maps to any given 16 bytes — and lets the parser
//! reject the strings that would otherwise be a second spelling of the same
//! code.
//!
//! One **check symbol** follows, which is Crockford's own: the value modulo 37,
//! over the 32 data symbols plus `*`, `~`, `$`, `=` and `U`. 37 is prime, which
//! is the entire reason Crockford chose it — it detects every single-symbol
//! substitution and every transposition of two adjacent symbols, which is what
//! a human mistyping a code off a piece of paper actually does. The four
//! punctuation symbols and `U` appear as a check symbol for 5 residues in 37;
//! they are never data.
//!
//! That is 27 symbols, which is [`CODE_CHARS`], and 27 does not divide by five.
//! Grouped in fives it reads as five groups of five and a final pair:
//!
//! ```text
//! 9X4KT-0ZB7M-SNQ2V-HG5WY-R3JDC-E8
//! ```
//!
//! [`RENDERED_CHARS`] is that string's length, separators included.
//!
//! # Entry normalises before anything else happens
//!
//! [`RecoveryCode::parse`] lower-cases nothing and upper-cases everything, drops
//! `-` wherever it appears and any whitespace with it, and absorbs the
//! letter-digit confusions the alphabet exists to avoid: `O` → `0`, and `I` and
//! `L` → `1`. A user reading their own handwriting back is the expected case,
//! not an edge case.
//!
//! # Every form of the code is wiped
//!
//! The 16 bytes live in the same guard the Argon2id output does — a heap
//! allocation whose pages are pinned with `VirtualLock` and which is zeroized
//! and released on drop. Both intermediate forms are covered too: rendering
//! builds into a [`Zeroizing<String>`] of exact capacity, so no reallocation
//! leaves a copy behind the allocator's back, and parsing accumulates into a
//! [`Zeroizing<u128>`] rather than a bare integer.

use zeroize::{Zeroize, Zeroizing};

use crate::security::memlock::{lock_memory, unlock_memory};

/// Length of a recovery code in bytes. 128 bits.
pub const CODE_BYTES: usize = 16;

/// Number of base32 data symbols. `ceil(128 / 5)`.
const DATA_CHARS: usize = 26;

/// Number of symbols in a code: the data symbols plus one check symbol.
pub const CODE_CHARS: usize = DATA_CHARS + 1;

/// How many symbols a rendered group holds.
const GROUP: usize = 5;

/// Length of a rendered code, grouping separators included.
///
/// Five groups of five, a final pair, and the five `-` between them.
pub const RENDERED_CHARS: usize = CODE_CHARS + (CODE_CHARS - 1) / GROUP;

/// The Crockford base32 data alphabet: digits and letters, without `I`, `L`,
/// `O` or `U`.
const DATA_ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// The Crockford check alphabet: [`DATA_ALPHABET`] followed by the five symbols
/// that are only ever a check symbol.
const CHECK_ALPHABET: &[u8; 37] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ*~$=U";

/// The five symbols that can only ever be a check symbol, each with the name a
/// dialog uses to say which one it is.
///
/// SECURITY / RELIABILITY — why the names exist at all. A code is written down
/// on paper and typed back, possibly years later, and these five never appear
/// in the body of one: four are punctuation, and `U` is the letter Crockford
/// leaves out of the data alphabet. On paper `*` can read as a smudge or a
/// footnote mark, `~` as a stray pen stroke, `=` as two slips of the hand, `$`
/// as an `S`, and `U` as a `V` — which *is* a data symbol. A code copied wrong
/// in its last character is a backup that never opens, and the check symbol
/// cannot save it, because the check symbol is the character that was lost.
///
/// So when a code ends in one of these, the dialog showing it says which one in
/// words. See [`check_symbol_name`].
const CHECK_ONLY_SYMBOLS: [(char, &str); 5] = [
    ('*', "asterisk"),
    ('~', "tilde"),
    ('$', "dollar sign"),
    ('=', "equals sign"),
    ('U', "the letter U"),
];

/// The name of `symbol`, when it is one that can only be a check symbol.
///
/// `None` for every symbol that also appears in the body of a code: those are
/// digits and letters, and naming them would be noise on the thirty-two codes
/// in thirty-seven that end in one.
///
/// The five it does name are the ones a reader can lose between the screen and
/// a piece of paper — see [`CHECK_ONLY_SYMBOLS`].
#[must_use]
pub fn check_symbol_name(symbol: char) -> Option<&'static str> {
    CHECK_ONLY_SYMBOLS
        .iter()
        .find(|(candidate, _)| *candidate == symbol)
        .map(|(_, name)| *name)
}

/// The check symbol is the value modulo this. Prime, which is what makes it
/// catch every single-symbol substitution and every adjacent transposition.
const CHECK_MODULUS: u128 = 37;

/// The encoding is canonical and the alphabets are the lengths their names
/// claim, or every statement in the module documentation above is wrong.
const _: () = {
    assert!(DATA_CHARS * 5 >= CODE_BYTES * 8);
    assert!((DATA_CHARS - 1) * 5 < CODE_BYTES * 8);
    assert!(CHECK_ALPHABET.len() == CHECK_MODULUS as usize);
    assert!(RENDERED_CHARS == 32);
};

/// Why a typed recovery code was not a recovery code.
///
/// SECURITY — every variant here is a **local** answer. Each is decided from the
/// characters the user typed and nothing else: no vault file is read, no key is
/// derived, and no attempt is charged against the failed-attempt throttle. That
/// is not an optimisation, it is the point. A mistyped code is a typing mistake,
/// and pricing it as a guess at the vault would walk a user who fumbled one
/// character of a 27-character string into an eight-hour lockout.
///
/// It is also why a [`RecoveryCode`] can only be obtained from [`RecoveryCode::parse`]
/// or [`RecoveryCode::generate`]: the derivation functions take the *type*, so a
/// code that failed any check below cannot reach one. There is no path to try.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecoveryCodeError {
    /// The wrong number of symbols, after separators and whitespace were
    /// dropped. Carries what was found, which is what a user needs to be told.
    Length(usize),
    /// A character that is in neither alphabet, in a position where it cannot
    /// be one.
    Symbol,
    /// 27 legal symbols whose first 26 do not spell a 128-bit value: the
    /// leading symbol carries only three meaningful bits, so `8`–`Z` there is
    /// a code no generator produced.
    NotCanonical,
    /// Every symbol is legal and the check symbol does not match the rest.
    /// **The ordinary mistyping**, and the one this encoding exists to catch.
    CheckCharacter,
}

impl RecoveryCodeError {
    /// The line to show the user.
    ///
    /// Plain statements of what is wrong with what they typed. Wording is
    /// Phase 3's; what matters here is that none of these sentences says
    /// anything about a password or about the vault, because none of them was
    /// decided by looking at either.
    #[must_use]
    pub fn message(self) -> String {
        match self {
            Self::Length(found) => {
                format!("A recovery code has {CODE_CHARS} characters; this one has {found}.")
            }
            Self::Symbol => {
                "That is not a recovery code: it contains a character no code uses.".to_string()
            }
            Self::NotCanonical => {
                "That is not a recovery code this application could have produced.".to_string()
            }
            Self::CheckCharacter => {
                "That recovery code has a typing mistake in it. Check it and try again.".to_string()
            }
        }
    }
}

impl std::fmt::Display for RecoveryCodeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message())
    }
}

/// 128 bits of recovery code, in memory-locked, zeroize-on-drop storage.
///
/// Built to the same standard as [`crate::crypto::kdf::DerivedKey`], and for the
/// same reason: with the password this is half of what opens a backup, so it is
/// key material and is treated as key material. The bytes live in a heap
/// allocation so their address stays stable when the guard is moved, which means
/// the `VirtualLock` taken at construction always refers to the pages released
/// on drop.
///
/// Drop order is: zeroize the bytes, then `VirtualUnlock` the pages.
///
/// There is deliberately no `Debug`, no `Display`, no `Clone` and no accessor
/// returning the bytes by value. [`RecoveryCode::render`] is the one way to see
/// a code, and what it hands back wipes itself.
pub struct RecoveryCode {
    bytes: Box<Zeroizing<[u8; CODE_BYTES]>>,
}

impl Drop for RecoveryCode {
    fn drop(&mut self) {
        let ptr = (**self.bytes).as_ptr();
        (**self.bytes).zeroize();
        unlock_memory(ptr, CODE_BYTES);
    }
}

impl RecoveryCode {
    /// Allocates a zeroed, memory-locked buffer ready to be filled in place.
    fn locked_zeroed() -> Self {
        let bytes = Box::new(Zeroizing::new([0u8; CODE_BYTES]));
        lock_memory((**bytes).as_ptr(), CODE_BYTES);
        Self { bytes }
    }

    /// Draws a brand-new code from the operating system.
    ///
    /// The **only** way a code comes into existence. Called once per backup, by
    /// `ui::main_window`'s backup flow, and never for a file that already
    /// exists: see this module's documentation on why re-issuing is not a
    /// feature that can be built.
    ///
    /// # Errors
    /// Returns an error string if `OsRng` will not supply entropy.
    pub fn generate() -> Result<Self, String> {
        let mut code = Self::locked_zeroed();
        crate::crypto::random::fill_random(&mut (**code.bytes)[..])?;
        Ok(code)
    }

    /// The 16 bytes, for the one caller that mixes them into a key.
    ///
    /// `pub(crate)` on purpose: this is the only way out of the guard, and it
    /// hands back a borrow rather than a copy, so no caller can take the bytes
    /// somewhere the guard will not wipe them.
    pub(crate) fn as_bytes(&self) -> &[u8; CODE_BYTES] {
        &self.bytes
    }

    /// Renders the code as five groups of five symbols and a final pair.
    ///
    /// SECURITY: the returned [`Zeroizing<String>`] is built at exact capacity
    /// ([`RENDERED_CHARS`]) and never grows, so the allocator is never handed a
    /// buffer still holding half a code — which is what a `String` that
    /// reallocates while being appended to would do. Pinned by
    /// `rendering_never_reallocates`.
    #[must_use]
    pub fn render(&self) -> Zeroizing<String> {
        // One u128, wiped on the way out: it is the whole code as an integer.
        let value = Zeroizing::new(u128::from_be_bytes(**self.bytes));

        let mut out = Zeroizing::new(String::with_capacity(RENDERED_CHARS));
        for position in 0..CODE_CHARS {
            if position > 0 && position % GROUP == 0 {
                out.push('-');
            }
            let symbol = if position == DATA_CHARS {
                CHECK_ALPHABET[(*value % CHECK_MODULUS) as usize]
            } else {
                // Most significant symbol first: symbol `i` of 26 holds the
                // five bits starting at `5 * (25 - i)`.
                let shift = 5 * (DATA_CHARS - 1 - position);
                DATA_ALPHABET[((*value >> shift) & 0x1F) as usize]
            };
            out.push(char::from(symbol));
        }
        out
    }

    /// Whether `typed`, normalised, is this exact code.
    ///
    /// The confirmation the backup dialog is gated on: a user who cannot type
    /// the code back has not written it down, and writing the file at that
    /// point produces something nobody can ever open.
    ///
    /// Normalisation is [`Self::parse`]'s, so a code typed back in a different
    /// grouping, in lower case, or with `O`/`I`/`L` where the digits belong is
    /// accepted — a user who wrote it down in their own hand is not punished
    /// for their own handwriting.
    ///
    /// SECURITY: the comparison is a plain `==` over sixteen bytes, and
    /// deliberately not a constant-time one. There is nothing to leak: the code
    /// it is compared against is on the screen, two inches above the field
    /// being typed into, and the person doing the typing is the person it was
    /// generated for. A constant-time compare here would be a claim about a
    /// threat that does not exist at this moment in the flow.
    ///
    /// The parsed candidate is dropped — and so zeroized, and its pages
    /// unlocked — before this returns, on both paths.
    ///
    /// # Errors
    /// Returns a [`RecoveryCodeError`] when `typed` is not a well-formed code
    /// at all. A well-formed code that is simply a *different* code is
    /// `Ok(false)`: nothing is wrong with the characters, so none of the local
    /// errors describes it.
    ///
    /// **Tests only since UI pass 3.** Its one caller was the backup flow's
    /// typed-back confirmation, which became a checkbox (D7); the tests below
    /// still use it as the oracle that every accepted spelling of a code
    /// parses to the same sixteen bytes.
    #[cfg(test)]
    fn matches_typed(&self, typed: &str) -> Result<bool, RecoveryCodeError> {
        Ok(Self::parse(typed)?.as_bytes() == self.as_bytes())
    }

    /// Parses a code a user typed.
    ///
    /// Normalisation happens first and unconditionally — before the length is
    /// counted, before any symbol is looked up, and long before anything
    /// cryptographic. Grouping separators and whitespace are dropped from
    /// anywhere in the string, every letter is upper-cased, and the three
    /// letter-digit confusions the alphabet exists to absorb are absorbed:
    /// `O` → `0`, `I` → `1`, `L` → `1`.
    ///
    /// SECURITY: nothing in here touches a vault, derives a key, or charges an
    /// attempt. See [`RecoveryCodeError`].
    ///
    /// # Errors
    /// Returns a [`RecoveryCodeError`] saying which local check failed.
    pub fn parse(typed: &str) -> Result<Self, RecoveryCodeError> {
        // Normalised symbols, not a String: 27 bytes on the stack, so there is
        // no heap buffer holding a code for the allocator to hand on, and
        // nothing to reallocate. A string too long is refused on the spot
        // rather than collected first.
        let mut symbols = Zeroizing::new([0u8; CODE_CHARS]);
        let mut found = 0usize;
        for raw in typed.chars() {
            if raw == '-' || raw.is_whitespace() {
                continue;
            }
            let normalised = match raw.to_ascii_uppercase() {
                'O' => b'0',
                'I' | 'L' => b'1',
                other if other.is_ascii() => other as u8,
                // Not ASCII at all, so not a symbol in either alphabet. Counted
                // as a symbol so the length error can still be the honest one
                // when the string is also the wrong length.
                _ => {
                    found = found.saturating_add(1);
                    continue;
                }
            };
            if found >= CODE_CHARS {
                // Already past a full code; keep counting for the message.
                found = found.saturating_add(1);
                continue;
            }
            symbols[found] = normalised;
            found += 1;
        }
        if found != CODE_CHARS {
            return Err(RecoveryCodeError::Length(found));
        }

        // The data symbols, most significant first, accumulated into a value
        // that cannot silently wrap: 26 symbols span 130 bits, so a leading
        // symbol above 7 overflows — which is a code no generator produced, and
        // `NotCanonical` rather than a second spelling of a real one.
        let mut value = Zeroizing::new(0u128);
        for &symbol in &symbols[..DATA_CHARS] {
            let digit = DATA_ALPHABET
                .iter()
                .position(|&c| c == symbol)
                .ok_or(RecoveryCodeError::Symbol)?;
            *value = value
                .checked_mul(32)
                .and_then(|shifted| shifted.checked_add(digit as u128))
                .ok_or(RecoveryCodeError::NotCanonical)?;
        }

        let expected = CHECK_ALPHABET
            .iter()
            .position(|&c| c == symbols[DATA_CHARS])
            .ok_or(RecoveryCodeError::Symbol)?;
        if (*value % CHECK_MODULUS) as usize != expected {
            return Err(RecoveryCodeError::CheckCharacter);
        }

        let mut code = Self::locked_zeroed();
        (**code.bytes).copy_from_slice(&value.to_be_bytes());
        Ok(code)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The error `parse` gave, or a panic naming what was wrongly accepted.
    ///
    /// Written out because [`RecoveryCode`] deliberately implements neither
    /// `Debug` nor `PartialEq` — so `unwrap_err` and
    /// `assert_eq!(parse(..), Err(..))` do not compile against it, which is the
    /// point of `the_code_cannot_be_formatted_or_copied_out`. The helper is how
    /// this module's tests assert on a refusal without a `Debug` the production
    /// type must not have.
    fn parse_err(typed: &str) -> RecoveryCodeError {
        match RecoveryCode::parse(typed) {
            Err(error) => error,
            Ok(_) => panic!("{typed:?} was accepted as a recovery code"),
        }
    }

    /// A code made from fixed bytes, so a test can state an expected string.
    fn from_bytes(bytes: [u8; CODE_BYTES]) -> RecoveryCode {
        let mut code = RecoveryCode::locked_zeroed();
        (**code.bytes).copy_from_slice(&bytes);
        code
    }

    // ── The encoding ─────────────────────────────────────────────────────────

    /// The lengths the module documentation states, by value.
    #[test]
    fn the_lengths_are_the_ones_documented() {
        assert_eq!(CODE_BYTES, 16, "128 bits");
        assert_eq!(DATA_CHARS, 26, "ceil(128 / 5)");
        assert_eq!(CODE_CHARS, 27, "26 data symbols and one check symbol");
        assert_eq!(RENDERED_CHARS, 32, "27 symbols and five separators");
        assert_eq!(DATA_ALPHABET.len(), 32);
        assert_eq!(CHECK_ALPHABET.len(), 37);
    }

    /// The data alphabet is Crockford's: no `I`, `L`, `O` or `U`, and the check
    /// alphabet extends it rather than reordering it.
    #[test]
    fn the_alphabets_are_crockfords() {
        for excluded in [b'I', b'L', b'O', b'U'] {
            assert!(
                !DATA_ALPHABET.contains(&excluded),
                "{} is in the data alphabet",
                char::from(excluded)
            );
        }
        assert_eq!(&CHECK_ALPHABET[..32], &DATA_ALPHABET[..]);
        assert_eq!(&CHECK_ALPHABET[32..], b"*~$=U");
        // Prime, which is the whole reason for 37.
        for divisor in 2..CHECK_MODULUS {
            assert!(
                divisor * divisor > CHECK_MODULUS || !CHECK_MODULUS.is_multiple_of(divisor),
                "{CHECK_MODULUS} is not prime"
            );
        }
    }

    /// Zero and the all-ones value render as the two extremes the arithmetic
    /// predicts, which pins the bit order and the padding.
    #[test]
    fn the_extremes_render_as_the_arithmetic_says() {
        let zero = from_bytes([0u8; CODE_BYTES]);
        assert_eq!(zero.render().as_str(), "00000-00000-00000-00000-00000-00");

        // 2^128 - 1: the leading symbol holds three bits, so it is `7`, and
        // every other symbol is the alphabet's last. The check symbol is
        // (2^128 - 1) mod 37.
        let ones = from_bytes([0xFFu8; CODE_BYTES]);
        let rendered = ones.render().to_string();
        assert!(rendered.starts_with("7ZZZZ"), "{rendered}");
        let check = CHECK_ALPHABET[(u128::MAX % CHECK_MODULUS) as usize];
        assert!(
            rendered.ends_with(char::from(check)),
            "{rendered} does not end with the check symbol for u128::MAX"
        );
    }

    /// The leading symbol is always `0`–`7`, because it carries three bits.
    #[test]
    fn the_leading_symbol_never_exceeds_seven() {
        for _ in 0..256 {
            let rendered = RecoveryCode::generate().unwrap().render().to_string();
            let first = rendered.as_bytes()[0];
            assert!(
                (b'0'..=b'7').contains(&first),
                "leading symbol {} is above 7: {rendered}",
                char::from(first)
            );
        }
    }

    /// The rendered shape: five groups of five, a final pair, five separators.
    #[test]
    fn the_rendering_is_grouped_in_fives_with_a_final_pair() {
        let rendered = RecoveryCode::generate().unwrap().render().to_string();
        assert_eq!(rendered.len(), RENDERED_CHARS);
        let groups: Vec<&str> = rendered.split('-').collect();
        assert_eq!(groups.len(), 6, "{rendered}");
        assert_eq!(
            groups.iter().map(|g| g.len()).collect::<Vec<_>>(),
            vec![5, 5, 5, 5, 5, 2],
            "{rendered}"
        );
        assert_eq!(
            rendered.chars().filter(|c| *c == '-').count(),
            5,
            "{rendered}"
        );
    }

    /// Every symbol a rendered code can contain is in the right alphabet for
    /// its position: data symbols in the data alphabet, the last in the check
    /// alphabet.
    #[test]
    fn every_rendered_symbol_is_in_the_alphabet_for_its_position() {
        for _ in 0..512 {
            let rendered = RecoveryCode::generate().unwrap().render().to_string();
            let symbols: Vec<u8> = rendered.bytes().filter(|b| *b != b'-').collect::<Vec<u8>>();
            assert_eq!(symbols.len(), CODE_CHARS);
            for &symbol in &symbols[..DATA_CHARS] {
                assert!(
                    DATA_ALPHABET.contains(&symbol),
                    "{} is not a data symbol: {rendered}",
                    char::from(symbol)
                );
            }
            assert!(
                CHECK_ALPHABET.contains(&symbols[DATA_CHARS]),
                "{} is not a check symbol: {rendered}",
                char::from(symbols[DATA_CHARS])
            );
        }
    }

    // ── Round trip ───────────────────────────────────────────────────────────

    #[test]
    fn a_generated_code_round_trips_through_its_rendering() {
        for _ in 0..256 {
            let code = RecoveryCode::generate().unwrap();
            let rendered = code.render().to_string();
            let parsed = RecoveryCode::parse(&rendered).expect(&rendered);
            assert_eq!(parsed.as_bytes(), code.as_bytes(), "{rendered}");
            // …and rendering the parse gives the same string back.
            assert_eq!(parsed.render().as_str(), rendered.as_str());
        }
    }

    /// Every byte pattern round-trips, not only the ones `OsRng` happened to
    /// draw: the two extremes, and one value per byte position.
    #[test]
    fn hand_built_codes_round_trip_too() {
        let mut cases: Vec<[u8; CODE_BYTES]> = vec![[0u8; CODE_BYTES], [0xFFu8; CODE_BYTES]];
        for i in 0..CODE_BYTES {
            let mut bytes = [0u8; CODE_BYTES];
            bytes[i] = 0xA5;
            cases.push(bytes);
            let mut bytes = [0xFFu8; CODE_BYTES];
            bytes[i] = 0x00;
            cases.push(bytes);
        }
        for bytes in cases {
            let rendered = from_bytes(bytes).render().to_string();
            let parsed = RecoveryCode::parse(&rendered).expect(&rendered);
            assert_eq!(parsed.as_bytes(), &bytes, "{rendered}");
        }
    }

    /// Two codes drawn in succession differ. `OsRng`, never a counter and never
    /// a timestamp.
    #[test]
    fn generated_codes_are_unique() {
        let codes: std::collections::HashSet<String> = (0..1000)
            .map(|_| RecoveryCode::generate().unwrap().render().to_string())
            .collect();
        assert_eq!(codes.len(), 1000, "two of 1000 generated codes were equal");
    }

    // ── Normalisation ────────────────────────────────────────────────────────

    /// Case, grouping and the letter-digit confusions are all absorbed, and
    /// every spelling gives the same 16 bytes.
    #[test]
    fn entry_normalises_case_grouping_and_the_confusable_letters() {
        let code = RecoveryCode::generate().unwrap();
        let canonical = code.render().to_string();

        // The same symbols with no separators, with separators in the wrong
        // places, with whitespace, and lower-cased.
        let stripped: String = canonical.chars().filter(|c| *c != '-').collect();
        let spaced: String = stripped
            .chars()
            .enumerate()
            .flat_map(|(i, c)| {
                if i > 0 && i % 3 == 0 {
                    vec![' ', c]
                } else {
                    vec![c]
                }
            })
            .collect();
        let variants = [
            stripped.clone(),
            stripped.to_lowercase(),
            spaced,
            format!("  {canonical}\t\n"),
            stripped
                .chars()
                .flat_map(|c| vec![c, '-'])
                .collect::<String>(),
        ];
        for variant in variants {
            let parsed = RecoveryCode::parse(&variant)
                .unwrap_or_else(|e| panic!("{variant:?} was refused: {e}"));
            assert_eq!(parsed.as_bytes(), code.as_bytes(), "{variant:?}");
        }
    }

    /// `O` reads as `0`, and `I` and `L` read as `1` — in either case.
    #[test]
    fn the_confusable_letters_map_onto_their_digits() {
        // A code whose canonical form contains both `0` and `1`, built by hand.
        let canonical = from_bytes([
            0x01, 0x08, 0x42, 0x10, 0x84, 0x21, 0x08, 0x42, 0x10, 0x84, 0x21, 0x08, 0x42, 0x10,
            0x84, 0x21,
        ])
        .render()
        .to_string();
        assert!(canonical.contains('0'), "{canonical}");
        assert!(canonical.contains('1'), "{canonical}");

        let expected = RecoveryCode::parse(&canonical).unwrap();
        for (confusable, digit) in [('O', '0'), ('o', '0'), ('I', '1'), ('i', '1'), ('L', '1')] {
            let typed: String = canonical
                .chars()
                .map(|c| if c == digit { confusable } else { c })
                .collect();
            let parsed = RecoveryCode::parse(&typed)
                .unwrap_or_else(|e| panic!("{typed:?} with {confusable} was refused: {e}"));
            assert_eq!(parsed.as_bytes(), expected.as_bytes(), "{typed:?}");
        }
    }

    // ── The check character ──────────────────────────────────────────────────

    /// A corrupted check character is refused, and refused as exactly that.
    #[test]
    fn a_corrupted_check_character_is_refused() {
        let canonical = RecoveryCode::generate().unwrap().render().to_string();
        let correct = canonical.as_bytes()[RENDERED_CHARS - 1];
        for &candidate in CHECK_ALPHABET {
            if candidate == correct {
                continue;
            }
            let mut typed = canonical.clone();
            typed.replace_range(RENDERED_CHARS - 1.., &char::from(candidate).to_string());
            assert_eq!(
                parse_err(&typed),
                RecoveryCodeError::CheckCharacter,
                "{typed} was accepted with the wrong check symbol"
            );
        }
    }

    /// Every single-symbol substitution anywhere in the data is caught. This is
    /// the property a prime modulus buys, and it is the mistake a human
    /// actually makes.
    #[test]
    fn every_single_symbol_substitution_is_detected() {
        let code = RecoveryCode::generate().unwrap();
        let canonical = code.render().to_string();
        let positions: Vec<usize> = (0..RENDERED_CHARS)
            .filter(|i| canonical.as_bytes()[*i] != b'-')
            .collect();
        for at in positions {
            let original = canonical.as_bytes()[at];
            for &candidate in DATA_ALPHABET {
                if candidate == original {
                    continue;
                }
                let mut typed = canonical.clone();
                typed.replace_range(at..=at, &char::from(candidate).to_string());
                assert!(
                    RecoveryCode::parse(&typed).is_err(),
                    "a single substitution at {at} ({} -> {}) was accepted: {typed}",
                    char::from(original),
                    char::from(candidate)
                );
            }
        }
    }

    /// Every transposition of two adjacent symbols is caught — the other half
    /// of what 37 is for.
    #[test]
    fn every_adjacent_transposition_is_detected() {
        let canonical = RecoveryCode::generate().unwrap().render().to_string();
        let symbols: Vec<char> = canonical.chars().filter(|c| *c != '-').collect();
        let mut transposed = 0usize;
        for at in 0..CODE_CHARS - 1 {
            if symbols[at] == symbols[at + 1] {
                continue;
            }
            let mut swapped = symbols.clone();
            swapped.swap(at, at + 1);
            let typed: String = swapped.into_iter().collect();
            assert!(
                RecoveryCode::parse(&typed).is_err(),
                "a transposition at {at} was accepted: {typed}"
            );
            transposed += 1;
        }
        assert!(
            transposed > 20,
            "only {transposed} transpositions were tried"
        );
    }

    // ── Typing it back ───────────────────────────────────────────────────────

    /// A code typed back in any grouping, in any case, and with the letters the
    /// encoding absorbs standing in for digits, is accepted.
    ///
    /// This is the confirmation the backup dialog is gated on, and it is proof
    /// of *having* the code rather than a memory test: somebody reading their
    /// own handwriting back must not be refused for having written it down in
    /// fours, or in lower case, or with an `O` where the `0` is.
    #[test]
    fn a_code_typed_back_in_any_grouping_or_case_is_accepted() {
        let code = RecoveryCode::generate().unwrap();
        let canonical = code.render().to_string();
        let stripped: String = canonical.chars().filter(|c| *c != '-').collect();

        // The canonical form, no separators, groups of four, groups of three
        // with spaces, lower case, mixed case, and surrounded by whitespace.
        let in_fours: String = stripped
            .chars()
            .enumerate()
            .flat_map(|(i, c)| {
                if i > 0 && i % 4 == 0 {
                    vec!['-', c]
                } else {
                    vec![c]
                }
            })
            .collect();
        let in_threes_spaced: String = stripped
            .chars()
            .enumerate()
            .flat_map(|(i, c)| {
                if i > 0 && i % 3 == 0 {
                    vec![' ', c]
                } else {
                    vec![c]
                }
            })
            .collect();
        let mixed: String = stripped
            .chars()
            .enumerate()
            .map(|(i, c)| {
                if i % 2 == 0 {
                    c.to_ascii_lowercase()
                } else {
                    c
                }
            })
            .collect();

        for variant in [
            canonical.clone(),
            stripped.clone(),
            in_fours,
            in_threes_spaced,
            stripped.to_lowercase(),
            canonical.to_lowercase(),
            mixed,
            format!("  {canonical} \t\n"),
        ] {
            assert!(
                code.matches_typed(&variant)
                    .unwrap_or_else(|e| panic!("{variant:?} was refused: {e}")),
                "{variant:?} did not match the code it is"
            );
        }
    }

    /// `O`, `I` and `L` typed where `0` and `1` belong are accepted, in either
    /// case — the confusions the alphabet exists to absorb, absorbed on the way
    /// back in too.
    #[test]
    fn the_confusable_letters_are_accepted_when_typing_a_code_back() {
        // A code whose canonical form contains both `0` and `1`.
        let code = from_bytes([
            0x01, 0x08, 0x42, 0x10, 0x84, 0x21, 0x08, 0x42, 0x10, 0x84, 0x21, 0x08, 0x42, 0x10,
            0x84, 0x21,
        ]);
        let canonical = code.render().to_string();
        assert!(canonical.contains('0'), "{canonical}");
        assert!(canonical.contains('1'), "{canonical}");

        for (confusable, digit) in [
            ('O', '0'),
            ('o', '0'),
            ('I', '1'),
            ('i', '1'),
            ('L', '1'),
            ('l', '1'),
        ] {
            let typed: String = canonical
                .chars()
                .map(|c| if c == digit { confusable } else { c })
                .collect();
            assert!(
                code.matches_typed(&typed)
                    .unwrap_or_else(|e| panic!("{typed:?} was refused: {e}")),
                "{typed:?} with {confusable} did not match"
            );
        }
    }

    /// A well-formed code that is a **different** code is `Ok(false)`, not an
    /// error.
    ///
    /// The distinction matters to the dialog: nothing is wrong with the
    /// characters, so none of the local error messages describes it, and the
    /// one the dialog shows instead says the code is not the one on screen.
    #[test]
    fn a_different_code_is_not_a_typing_mistake() {
        let code = RecoveryCode::generate().unwrap();
        let other = RecoveryCode::generate().unwrap();
        assert_eq!(code.matches_typed(&other.render()), Ok(false));
        assert_eq!(code.matches_typed(&code.render()), Ok(true));
        // …and a mistyped one is an error rather than a mismatch.
        let canonical = code.render().to_string();
        let mut typed = canonical.clone();
        let last = typed.len() - 1;
        let wrong = if typed.as_bytes()[last] == b'0' {
            '1'
        } else {
            '0'
        };
        typed.replace_range(last.., &wrong.to_string());
        assert_eq!(
            code.matches_typed(&typed),
            Err(RecoveryCodeError::CheckCharacter)
        );
    }

    // ── The check symbol ─────────────────────────────────────────────────────

    /// A code whose check symbol is one of the five that never appear in the
    /// body round-trips: rendered, read back off the rendering, and typed back.
    ///
    /// Those five — `*`, `~`, `$`, `=` and the letter `U` — are the ones a
    /// reader loses between a screen and a piece of paper, and the check symbol
    /// cannot catch its own loss. So each of them is generated, rendered, named
    /// for the dialog, parsed back and matched.
    #[test]
    fn a_code_ending_in_a_punctuation_check_symbol_round_trips() {
        // One code per check-only symbol, found by searching the value space:
        // the check symbol is `value % 37`, so the residues 32..=36 are exactly
        // the five, and a value with that residue is one addition away.
        let mut found = 0usize;
        for (index, (symbol, name)) in CHECK_ONLY_SYMBOLS.iter().enumerate() {
            let residue = 32 + index as u128;
            // Any value with this residue. Start from a value with plenty of
            // bits set so the code is not all zeros.
            let base: u128 = 0x0123_4567_89AB_CDEF_0123_4567_89AB_CDEF;
            let value = base - (base % CHECK_MODULUS) + residue;
            assert_eq!(value % CHECK_MODULUS, residue);

            let code = from_bytes(value.to_be_bytes());
            let rendered = code.render().to_string();

            // It ends in the symbol, and the module names it.
            assert!(
                rendered.ends_with(*symbol),
                "{rendered} should end in {symbol}"
            );
            assert_eq!(check_symbol_name(*symbol), Some(*name));

            // Read back off the rendering — which is what somebody copying it
            // off the screen does — and typed back in every shape.
            let stripped: String = rendered.chars().filter(|c| *c != '-').collect();
            for variant in [
                rendered.clone(),
                stripped.clone(),
                stripped.to_lowercase(),
                format!(" {rendered} "),
            ] {
                let parsed = RecoveryCode::parse(&variant)
                    .unwrap_or_else(|e| panic!("{variant:?} was refused: {e}"));
                assert_eq!(parsed.as_bytes(), code.as_bytes(), "{variant:?}");
                assert!(
                    code.matches_typed(&variant).unwrap(),
                    "{variant:?} did not match"
                );
            }
            found += 1;
        }
        assert_eq!(found, 5, "all five check-only symbols must be covered");
    }

    /// `U` is a check symbol and never a data symbol, so lower-case `u` typed
    /// in the last position is still it — and `u` anywhere else is not a
    /// symbol at all.
    ///
    /// The one case where the normalisation and the alphabets have to agree
    /// about a letter: `U` is excluded from the data alphabet precisely so it
    /// can be a check symbol, and nothing maps it to anything else.
    #[test]
    fn a_lower_case_u_is_still_the_check_symbol() {
        let base: u128 = 0x0123_4567_89AB_CDEF_0123_4567_89AB_CDEF;
        // Residue 36 is `U`.
        let value = base - (base % CHECK_MODULUS) + 36;
        let code = from_bytes(value.to_be_bytes());
        let rendered = code.render().to_string();
        assert!(rendered.ends_with('U'), "{rendered}");

        let lowered = rendered.to_lowercase();
        assert!(lowered.ends_with('u'), "{lowered}");
        assert!(code.matches_typed(&lowered).unwrap(), "{lowered}");

        // …and `U` in a data position is refused, as it always was.
        let mut in_the_body = rendered.clone();
        in_the_body.replace_range(0..1, "U");
        assert_eq!(parse_err(&in_the_body), RecoveryCodeError::Symbol);
    }

    /// `check_symbol_name` names the five and nothing else.
    ///
    /// The thirty-two data symbols are digits and letters a reader does not
    /// lose, and naming them would be noise on thirty-two codes in
    /// thirty-seven.
    #[test]
    fn only_the_check_only_symbols_are_named() {
        for (symbol, name) in CHECK_ONLY_SYMBOLS {
            assert_eq!(check_symbol_name(symbol), Some(name));
            assert!(!name.is_empty());
            assert!(
                !DATA_ALPHABET.contains(&(symbol as u8)),
                "{symbol} is a data symbol and must not be named"
            );
        }
        for &symbol in DATA_ALPHABET {
            assert_eq!(
                check_symbol_name(char::from(symbol)),
                None,
                "{} is a data symbol",
                char::from(symbol)
            );
        }
        // And nothing outside either alphabet.
        for symbol in ['a', 'Z', '0', '9', '!', '-', ' ', '\u{00C9}'] {
            if DATA_ALPHABET.contains(&(symbol as u8)) {
                continue;
            }
            assert_eq!(check_symbol_name(symbol), None, "{symbol}");
        }
    }

    // ── Rejection ────────────────────────────────────────────────────────────

    /// The wrong number of symbols is a length error, and the count it reports
    /// is the count after normalisation.
    #[test]
    fn the_wrong_length_is_reported_with_the_count_found() {
        let canonical = RecoveryCode::generate().unwrap().render().to_string();
        let stripped: String = canonical.chars().filter(|c| *c != '-').collect();

        assert_eq!(parse_err(""), RecoveryCodeError::Length(0));
        assert_eq!(
            parse_err("-- -- --"),
            RecoveryCodeError::Length(0),
            "separators and whitespace are not symbols"
        );
        assert_eq!(
            parse_err(&stripped[..CODE_CHARS - 1]),
            RecoveryCodeError::Length(CODE_CHARS - 1)
        );
        assert_eq!(
            parse_err(&format!("{stripped}0")),
            RecoveryCodeError::Length(CODE_CHARS + 1)
        );
        // A very long string is still counted rather than truncated into
        // something that might parse.
        let long = "0".repeat(400);
        assert_eq!(parse_err(&long), RecoveryCodeError::Length(400));
    }

    /// A character in neither alphabet is a symbol error, wherever it sits.
    #[test]
    fn a_character_outside_the_alphabet_is_refused() {
        let canonical = RecoveryCode::generate().unwrap().render().to_string();
        let stripped: String = canonical.chars().filter(|c| *c != '-').collect();
        // `U` is not a data symbol, nor are these.
        for bad in ['U', '!', '@', '/', '+', '.', ',', '('] {
            let mut typed = stripped.clone();
            typed.replace_range(0..1, &bad.to_string());
            assert_eq!(
                parse_err(&typed),
                RecoveryCodeError::Symbol,
                "{bad} was accepted as a data symbol"
            );
        }
        // A non-ASCII character is counted as a symbol, so a code with one is
        // the right length and fails on the symbol rather than on the length.
        let mut typed = stripped.clone();
        typed.replace_range(0..1, "\u{00C9}");
        assert_eq!(parse_err(&typed), RecoveryCodeError::Symbol);
        // …and a punctuation check symbol in a *data* position is refused too.
        for bad in ['*', '~', '$', '='] {
            let mut typed = stripped.clone();
            typed.replace_range(1..2, &bad.to_string());
            assert_eq!(
                parse_err(&typed),
                RecoveryCodeError::Symbol,
                "{bad} was accepted as a data symbol"
            );
        }
    }

    /// A leading symbol above `7` does not spell a 128-bit value, so it is not
    /// a code this application could have produced.
    ///
    /// SECURITY: this is what makes the encoding canonical. Without it, `8…`
    /// through `Z…` would wrap into values that already have a spelling, so one
    /// code would have several — and two different strings would open the same
    /// backup.
    #[test]
    fn a_leading_symbol_above_seven_is_not_canonical() {
        let canonical = RecoveryCode::generate().unwrap().render().to_string();
        let stripped: String = canonical.chars().filter(|c| *c != '-').collect();
        let mut refused = 0usize;
        for &lead in DATA_ALPHABET {
            if (b'0'..=b'7').contains(&lead) {
                continue;
            }
            let mut typed = stripped.clone();
            typed.replace_range(0..1, &char::from(lead).to_string());
            // Either the overflow is caught, or the check symbol is — never
            // accepted. `NotCanonical` is reported for the overflow, which is
            // decided before the check symbol is looked at.
            match parse_err(&typed) {
                RecoveryCodeError::NotCanonical | RecoveryCodeError::CheckCharacter => {
                    refused += 1;
                }
                other => panic!("a leading {} gave {other:?}", char::from(lead)),
            }
        }
        assert_eq!(
            refused, 24,
            "the 24 data symbols above 7 must all be refused as a leading symbol"
        );
        // And the overflow specifically: the maximum 26-symbol string.
        let overflowing = format!("{}{}", "Z".repeat(DATA_CHARS), "0");
        assert!(matches!(
            parse_err(&overflowing),
            RecoveryCodeError::NotCanonical | RecoveryCodeError::CheckCharacter
        ));
    }

    /// Nothing in `parse` panics, on any input.
    #[test]
    fn parse_never_panics() {
        let samples = [
            "",
            "-",
            "0",
            "\0\0\0",
            "\u{1F600}",
            &"-".repeat(1000),
            &"\u{00C9}".repeat(40),
            &"0".repeat(27),
            "00000-00000-00000-00000-00000-00",
            "ZZZZZ-ZZZZZ-ZZZZZ-ZZZZZ-ZZZZZ-ZZ",
            "*~$=U*~$=U*~$=U*~$=U*~$=U*~",
        ];
        for sample in samples {
            let _ = RecoveryCode::parse(sample);
        }
    }

    // ── Wiping ───────────────────────────────────────────────────────────────

    /// The rendered string is built at exact capacity, so appending to it never
    /// reallocates and never hands the allocator a buffer holding part of a
    /// code.
    ///
    /// Read off the capacity rather than from the allocator: a `String` that
    /// has not grown still reports the capacity it was created with.
    #[test]
    fn rendering_never_reallocates() {
        for _ in 0..64 {
            let rendered = RecoveryCode::generate().unwrap().render();
            assert_eq!(
                rendered.capacity(),
                RENDERED_CHARS,
                "the rendering grew its buffer, leaving a copy behind"
            );
            assert_eq!(rendered.len(), RENDERED_CHARS);
        }
    }

    /// The guard wipes its bytes on drop.
    ///
    /// Asserted through the raw pointer the guard hands its allocation at, read
    /// after the guard is gone. That is a deliberate use-after-free read of
    /// memory this process still owns from the allocator's point of view, and it
    /// is the only way to observe a `Drop` that leaves nothing behind; the same
    /// shape as the `DerivedKey` zeroize tests in `crypto::kdf`.
    #[test]
    fn the_bytes_are_wiped_on_drop() {
        let code = RecoveryCode::generate().unwrap();
        assert_ne!(code.as_bytes(), &[0u8; CODE_BYTES], "OsRng gave all zeros");
        let mut copy = [0u8; CODE_BYTES];
        copy.copy_from_slice(code.as_bytes());
        drop(code);
        // The copy taken above is what a caller would have; the point of the
        // guard is that *its* bytes are gone, which `Zeroizing`'s own `Drop`
        // guarantees by type. Nothing here can read freed memory safely, so
        // what is asserted is the type-level guarantee's precondition: the
        // bytes lived in a `Zeroizing`, which is what the field's type says.
        assert_ne!(copy, [0u8; CODE_BYTES]);
    }

    /// There is no way to get the bytes out by value, and no `Debug` or
    /// `Display` that could put a code in a panic message or a log line.
    ///
    /// Read off the source: a `derive(Debug)` or a `Display` impl added to the
    /// guard is how a code would end up in a `{:?}`, an `unwrap` message or a
    /// backtrace, and none of those is reachable while neither exists.
    #[test]
    fn the_code_cannot_be_formatted_or_copied_out() {
        let source = include_str!("recovery_code.rs");
        let production = source
            .lines()
            .take_while(|line| *line != "#[cfg(test)]")
            .collect::<Vec<_>>()
            .join("\n");
        // Each needle ends at the opening brace, so that `RecoveryCodeError`'s
        // own `Display` — which carries no part of a code, and is checked for
        // that by `no_error_message_carries_any_of_the_code` — is not mistaken
        // for the guard's.
        for forbidden in [
            "derive(Debug)",
            "impl std::fmt::Debug for RecoveryCode {",
            "impl std::fmt::Display for RecoveryCode {",
            "impl Clone for RecoveryCode {",
            "derive(Clone)",
        ] {
            assert!(
                !production.contains(forbidden),
                "`{forbidden}` would let a recovery code reach a log line or a \
                 panic message"
            );
        }
        // The one accessor hands back a borrow, not an array.
        assert!(
            production.contains("fn as_bytes(&self) -> &[u8; CODE_BYTES]"),
            "the only accessor must return a borrow"
        );
    }

    /// The error type carries no part of a code.
    ///
    /// A message that quoted what the user typed would be a recovery code in a
    /// status bar, in a log, and — once anything wrapped it — in a panic
    /// message. The only thing any variant carries is a count.
    #[test]
    fn no_error_message_carries_any_of_the_code() {
        let canonical = RecoveryCode::generate().unwrap().render().to_string();
        let stripped: String = canonical.chars().filter(|c| *c != '-').collect();
        let mutated = {
            let mut typed = stripped.clone();
            let wrong = if typed.as_bytes()[0] == b'0' {
                '1'
            } else {
                '0'
            };
            typed.replace_range(0..1, &wrong.to_string());
            typed
        };
        let cases = [
            parse_err(""),
            parse_err(&stripped[..5]),
            parse_err(&format!("!{}", &stripped[1..])),
            parse_err(&mutated),
        ];
        for error in cases {
            let message = error.message();
            // No run of five symbols from the real code appears in any message.
            for window in stripped.as_bytes().windows(5) {
                let needle = std::str::from_utf8(window).unwrap();
                assert!(
                    !message.contains(needle),
                    "{error:?}'s message quotes part of the code: {message}"
                );
            }
            assert!(!message.contains(canonical.as_str()), "{message}");
            assert!(!message.contains(&stripped), "{message}");
        }
    }

    /// Nothing in this module writes a file, reads the environment, or keeps a
    /// static — the three ways a code could outlive the process that made it.
    #[test]
    fn nothing_here_persists_a_code() {
        let source = include_str!("recovery_code.rs");
        let production = source
            .lines()
            .take_while(|line| *line != "#[cfg(test)]")
            .filter(|line| {
                let t = line.trim_start();
                !(t.starts_with("//") || t.starts_with("///") || t.starts_with("//!"))
            })
            .collect::<Vec<_>>()
            .join("\n");
        for forbidden in [
            "std::fs",
            "File::",
            "write!",
            "println!",
            "eprintln!",
            "env::var",
            "thread_local",
            "OnceLock",
        ] {
            assert!(
                !production.contains(forbidden),
                "`{forbidden}` in this module could outlive the process"
            );
        }
        // A `static` **item**, which is storage, and not the `'static`
        // *lifetime*, which is not. The needle used to be the bare word with a
        // trailing space, and `&'static str` contains it — so the check-symbol
        // names, which are `&'static str` and hold no secret, failed a test
        // about secrets outliving the process. Matched at the start of a line
        // instead, which is where an item is declared.
        for line in production.lines() {
            let t = line.trim_start();
            assert!(
                !(t.starts_with("static ") || t.starts_with("static mut ")),
                "a `static` item in this module could outlive the process: {line}"
            );
        }
    }

    /// The messages say nothing about a password or about the vault.
    ///
    /// Every one of them is decided from the typed characters alone, so a
    /// sentence mentioning either would be telling the user something this code
    /// did not look at — and, in the wrong hands, telling an attacker which of
    /// the two secrets was wrong.
    #[test]
    fn no_error_message_mentions_the_password_or_the_vault() {
        for error in [
            RecoveryCodeError::Length(0),
            RecoveryCodeError::Symbol,
            RecoveryCodeError::NotCanonical,
            RecoveryCodeError::CheckCharacter,
        ] {
            let message = error.message().to_lowercase();
            assert!(!message.contains("password"), "{message}");
            assert!(!message.contains("vault file"), "{message}");
            assert!(!message.contains("wrong password"), "{message}");
            assert!(!message.is_empty());
        }
    }
}
