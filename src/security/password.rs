//! Master password policy enforcement — the single source of truth.
//!
//! A password is accepted on **either** of two routes, identical for the master
//! password, exchange/export passwords, and every password field in the GUI:
//!
//! | Route | Length | Composition |
//! |---|---|---|
//! | Short | [`MIN_PASSWORD_LEN`] (12) characters | one uppercase, one lowercase, one digit, one special |
//! | Long | [`MIN_LONG_PASSWORD_LEN`] (20) characters | none |
//!
//! On both routes: ASCII only, and no character three times in a row
//! ([`MAX_RUN`]) — `"aaa"`, `"111"` and `"!!!"` are refused, `"aa"` is not.
//!
//! ## Why there are two routes
//!
//! Twelve characters across four classes pushes people towards a predictable
//! transformation of a short word — `Correct1!horse` is the shape the rules
//! actively encourage, and its effective entropy is far below what fourteen
//! characters suggests. A long passphrase of plain words is stronger and easier
//! to remember, and under a single-route policy it was *refused*: the rules
//! demanded punctuation and a digit of something that did not need them.
//!
//! The second route is **strictly additive**. Every password the four-class
//! route accepted is still accepted, unchanged, so no existing vault, backup or
//! export is affected and nothing that validated before stops validating.
//!
//! ## One line per rule, and no rule without a line
//!
//! [`Requirements`] is what the GUI renders live as the user types, one line
//! each, and the submit button is enabled on [`Requirements::all_met`]. A rule
//! the checklist did not show would be a button that stays greyed out with
//! every line ticked, which is worse than no checklist at all. So the repeat
//! rule is a line of its own — the sixth — and the long route is **not** one:
//! it is the *length* line, satisfied by either floor, with the four class
//! lines marked [`RuleState::NotRequired`] once the long floor is reached. The
//! repeat line is never waived: it applies on both routes.
//!
//! That third state is what keeps the list honest in both directions. A class
//! line that went green for a password with no uppercase letter would be a lie
//! about the input; one that stayed red over an enabled button would be a lie
//! about the gate. `NotRequired` says the true thing: this rule is not being
//! asked of you.
//!
//! HISTORY — what this replaced, and the trade. The previous policy was eight
//! characters with no composition rules and one extra rule: no run of three or
//! more identical characters. The reasoning for dropping composition rules was
//! sound as far as it went — they push people towards predictable
//! transformations of a short word — but eight characters of anything is inside
//! reach of an offline attack against a file the attacker holds, and Argon2id
//! buys headroom, not immunity. Twelve characters across four classes is the
//! floor this product now sets.
//!
//! The repeat-run rule went with that change and came back in pre-release
//! pass A (owner's decision, item 1.1), this time as a checklist line rather
//! than a hidden refusal: `"Aaaaaaaaaaa1!"` is refused again, and the list says
//! why. That is the one narrowing of the accepted set since the long route was
//! added, and it is safe for the reason below — no existing file is ever
//! re-checked.
//!
//! ASCII-only survives, and is not a strength rule: every password is put
//! through [`normalize_input`] on the way in — printable ASCII, at most
//! [`MAX_PASSWORD_INPUT`] characters — in the GUI's boxes and the decryptor alike,
//! so a non-ASCII character in a password is a character the user cannot retype
//! through this application's own fields. It is not a checklist line either —
//! a rule the field makes unbreakable needs no tick — but it *is* now explained
//! where a password is chosen, by [`ASCII_NOTE`]: the long route invites a
//! passphrase, and a passphrase is exactly where somebody reaches for a
//! character their keyboard layout produces and another does not.
//!
//! SECURITY: unlocking never runs this validator — `lock_screen::attempt_unlock`
//! goes straight to `decode_vault`, and the backup-restore password dialog goes
//! straight to the decoder too. An existing vault or backup whose password
//! predates these rules still opens; its owner is asked for something stronger
//! only if they change it.
//!
//! This module only validates policy; the KDF (Argon2id) in `crypto::kdf`
//! accepts any byte sequence.

/// Minimum accepted password length when the four class rules are met.
pub const MIN_PASSWORD_LEN: usize = 12;

/// Minimum accepted password length with no class requirements.
///
/// Twenty characters of anything printable and ASCII. The number is the
/// trade: long enough that a passphrase of plain words clears the four-class
/// route's effective entropy comfortably, and short enough that four ordinary
/// words reach it.
pub const MIN_LONG_PASSWORD_LEN: usize = 20;

/// The long route has to be longer than the short one, or it would accept
/// passwords the four-class route refuses for being short — which is the one
/// way a "strictly larger accepted set" could fail to be one.
const _: () = assert!(MIN_LONG_PASSWORD_LEN > MIN_PASSWORD_LEN);

/// The longest run of one identical character a password may contain.
///
/// Two: `"aa"` is accepted and `"aaa"` is not. Identical means the same
/// character — case counts, so `"aAa"` is not a run.
pub const MAX_RUN: usize = 2;

/// Why passwords are ASCII only, in the words shown where one is chosen.
///
/// Not a checklist rule: the GUI's password fields filter non-ASCII on the way
/// in, so there is nothing for a user to fail. It is an explanation of a
/// restriction they would otherwise meet as a keystroke that silently did
/// nothing.
pub const ASCII_NOTE: &str = "ASCII only, because a password typed under a different keyboard \
                              layout would not match when you need it most.";

/// Error text for a password under [`MIN_PASSWORD_LEN`].
///
/// Names both floors, because a password of 12 characters missing a class is
/// told about the composition rules and one of fewer than 12 has two ways
/// forward.
const TOO_SHORT: &str = "Minimum 12 characters, or 20 with no other rules";
/// Error text for input this application's own fields could not retype.
const NOT_ASCII: &str = "ASCII only (English letters, digits, symbols)";
/// Error text for a password with no uppercase letter.
const NO_UPPER: &str = "Needs an uppercase letter (A-Z)";
/// Error text for a password with no lowercase letter.
const NO_LOWER: &str = "Needs a lowercase letter (a-z)";
/// Error text for a password with no digit.
const NO_DIGIT: &str = "Needs a digit (0-9)";
/// Error text for a password with no special character.
const NO_SPECIAL: &str = "Needs a special character (!@# ...)";
/// Error text for a password with one character three or more times in a row.
const REPEATED: &str = "No character 3 times in a row (aaa, 111)";

/// What one line of the live checklist is saying.
///
/// Three states, not two, and the third is what the second route needs. See
/// this module's documentation: a class line that went green for a password
/// with no uppercase letter would be a lie about the input, and one that stayed
/// red over an enabled button would be a lie about the gate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleState {
    /// The password satisfies this rule.
    Met,
    /// The password does not satisfy this rule, and this rule is being asked of
    /// it. The only state that holds the submit button shut.
    Unmet,
    /// This rule is not being asked of this password, because it is long enough
    /// not to need it. Satisfied, without claiming the password contains
    /// anything it does not.
    NotRequired,
}

impl RuleState {
    /// Whether this line is holding the submit button shut.
    ///
    /// [`Self::Met`] and [`Self::NotRequired`] are both satisfied; only
    /// [`Self::Unmet`] is not. This is the one place that distinction is made,
    /// and [`Requirements::all_met`] is built on it.
    #[must_use]
    pub fn satisfied(self) -> bool {
        matches!(self, Self::Met | Self::NotRequired)
    }
}

/// Which of the six rules a candidate password currently satisfies.
///
/// The GUI renders one line per field, live, as the user types — see
/// `ui::dialogs::draw_password_requirements`. [`check`] is the only thing that
/// computes it, and [`validate`] is [`all_met`](Self::all_met) plus the ASCII
/// filter, so the checklist and the gate cannot disagree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Requirements {
    /// At least [`MIN_PASSWORD_LEN`] characters — the floor both routes share.
    ///
    /// Never [`RuleState::NotRequired`]: there is no route with no length.
    pub length: RuleState,
    /// At least one `A`–`Z`.
    pub uppercase: RuleState,
    /// At least one `a`–`z`.
    pub lowercase: RuleState,
    /// At least one `0`–`9`.
    pub digit: RuleState,
    /// At least one printable ASCII character that is not a letter or a digit.
    pub special: RuleState,
    /// No character more than [`MAX_RUN`] times in a row.
    ///
    /// Never [`RuleState::NotRequired`]: it applies on both routes. Unmet for
    /// the empty password, like every other line, so the list starts with
    /// nothing claimed.
    pub no_repeat: RuleState,
}

impl Default for Requirements {
    /// An empty password: every rule unmet, since nothing has been typed to
    /// satisfy or waive one.
    fn default() -> Self {
        check("")
    }
}

impl Requirements {
    /// The six labels, in the order the GUI lists them.
    ///
    /// The first names both floors, because it is the line the second route
    /// lives on. The four class lines are unchanged: when they are waived, the
    /// mark beside them says so rather than the text changing under the user.
    /// The last is the repeat rule, which no route waives.
    pub const LABELS: [&'static str; 6] = [
        "At least 12 characters, or 20 with no other rules",
        "One uppercase letter (A-Z)",
        "One lowercase letter (a-z)",
        "One digit (0-9)",
        "One special character  (!@# ...)",
        "No character 3 times in a row",
    ];

    /// Each rule as `(state, label)`, in the order the GUI lists them.
    #[must_use]
    pub fn lines(self) -> [(RuleState, &'static str); 6] {
        [
            (self.length, Self::LABELS[0]),
            (self.uppercase, Self::LABELS[1]),
            (self.lowercase, Self::LABELS[2]),
            (self.digit, Self::LABELS[3]),
            (self.special, Self::LABELS[4]),
            (self.no_repeat, Self::LABELS[5]),
        ]
    }

    /// True when every line is satisfied — met, or not required.
    ///
    /// Built from [`RuleState::satisfied`] over [`Self::lines`], so the gate is
    /// computed from the very list the GUI draws. There is no second expression
    /// of the policy for the checklist to drift from.
    #[must_use]
    pub fn all_met(self) -> bool {
        self.lines().iter().all(|(state, _)| state.satisfied())
    }
}

/// Checks `password` against each of the six rules independently.
///
/// Never short-circuits: the GUI needs the state of *every* rule, not the first
/// one that failed.
///
/// The four class rules are waived — [`RuleState::NotRequired`] — once the
/// password reaches [`MIN_LONG_PASSWORD_LEN`], and a class that is *present* is
/// still reported as [`RuleState::Met`] even then, so the list never erases
/// something the user did.
#[must_use]
pub fn check(password: &str) -> Requirements {
    let length = password.chars().count();
    // The long route waives the class rules. It does not waive the length rule,
    // which it satisfies outright: 20 is past 12.
    let waived = length >= MIN_LONG_PASSWORD_LEN;
    let class = |present: bool| {
        if present {
            RuleState::Met
        } else if waived {
            RuleState::NotRequired
        } else {
            RuleState::Unmet
        }
    };
    Requirements {
        length: if length >= MIN_PASSWORD_LEN {
            RuleState::Met
        } else {
            RuleState::Unmet
        },
        uppercase: class(password.chars().any(|c| c.is_ascii_uppercase())),
        lowercase: class(password.chars().any(|c| c.is_ascii_lowercase())),
        digit: class(password.chars().any(|c| c.is_ascii_digit())),
        special: class(password.chars().any(is_special)),
        no_repeat: if length > 0 && longest_run(password) <= MAX_RUN {
            RuleState::Met
        } else {
            RuleState::Unmet
        },
    }
}

/// The length of the longest run of one identical character in `password`.
///
/// Characters, not bytes, and compared exactly: `'a'` and `'A'` are different
/// characters. Zero for the empty password.
#[must_use]
pub fn longest_run(password: &str) -> usize {
    let mut longest = 0;
    let mut run = 0;
    let mut previous = None;
    for c in password.chars() {
        run = if previous == Some(c) { run + 1 } else { 1 };
        longest = longest.max(run);
        previous = Some(c);
    }
    longest
}

/// True for a printable ASCII character that is neither a letter nor a digit.
///
/// The space is included: it is printable, it is not alphanumeric, and a
/// passphrase that uses spaces should not be told it needs punctuation.
/// Control characters are not, and never reach a password: [`normalize_input`]
/// drops them on the way in.
#[must_use]
pub fn is_special(c: char) -> bool {
    c.is_ascii() && !c.is_ascii_alphanumeric() && !c.is_ascii_control()
}

/// Validates `password` against the policy.
///
/// # Errors
/// Returns a short, user-facing description of the first violated requirement,
/// in the order the GUI's checklist lists them.
pub fn validate(password: &str) -> Result<(), &'static str> {
    if !password.is_ascii() {
        // Reported before the composition rules: a non-ASCII password fails
        // them for a reason that has nothing to do with its shape, and
        // "needs an uppercase letter" would be a lie about "ПАРОЛЬ".
        //
        // Length is still reported first when it is also wrong, because length
        // is the line the checklist lists first — and the long route is a way
        // forward that "ASCII only" alone would not suggest.
        if password.chars().count() < MIN_PASSWORD_LEN {
            return Err(TOO_SHORT);
        }
        return Err(NOT_ASCII);
    }
    // The checklist, in the order the GUI draws it, reporting the first line
    // that is holding the button shut. Built from `lines()` rather than from
    // five field reads, so a rule added to the list is reported here without
    // this function being touched — and a rule the list waives is never
    // reported, which is what made the second route possible without a line
    // of its own.
    let messages = [
        TOO_SHORT, NO_UPPER, NO_LOWER, NO_DIGIT, NO_SPECIAL, REPEATED,
    ];
    for (index, (state, _)) in check(password).lines().iter().enumerate() {
        if !state.satisfied() {
            return Err(messages[index]);
        }
    }
    Ok(())
}

/// Byte-slice form of [`validate`], for callers that hold raw password bytes.
///
/// # Errors
/// Returns the same messages as [`validate`], plus an ASCII error for input
/// that is not valid UTF-8 (and therefore cannot be ASCII either).
// Reached in production only through `backup::restore::validate_exchange_password`,
// which is itself unused today, so the compiler sees no live caller. Kept as
// the byte-slice half of this module's one password policy: the callers that
// hold raw bytes must not have to re-implement it against `&str`.
/// The longest password any password field takes, in characters — and the
/// emergency decryptor's prompt takes no more (`DEC-4`).
pub const MAX_PASSWORD_INPUT: usize = 150;

/// Whether `c` survives [`normalize_input`]: printable ASCII, space to tilde.
#[must_use]
pub fn is_password_input_char(c: char) -> bool {
    (' '..='~').contains(&c)
}

/// `DEC-4`, `DEC-5` (the owner's decisions of 2026-12-21): the one rule every
/// typed or pasted password goes through, in the GUI's password boxes
/// (`ui::dialogs::sanitize_password_input`) and at `agamemlock-decrypt`'s
/// prompt alike.
///
/// * **Printable ASCII only.** Anything else is dropped: a non-ASCII character,
///   which a different keyboard layout could not retype, and a control
///   character — a pasted TAB above all, which the GUI could never retype either,
///   since Tab moves the focus.
/// * **At most [`MAX_PASSWORD_INPUT`] characters**; the rest is dropped.
///
/// One rule in both places is the point. The GUI cut a long password at the cap
/// while the decryptor read it whole, so a password pasted at creation past the
/// cap opened in the application and failed, as a wrong password, in the very
/// tool meant for the day the application cannot run.
///
/// In place, so the secret is never copied: `retain` shifts the kept bytes
/// within the buffer and `truncate` only shortens it.
pub fn normalize_input(buf: &mut String) {
    if !buf.chars().all(is_password_input_char) {
        buf.retain(is_password_input_char);
    }
    if buf.len() > MAX_PASSWORD_INPUT {
        buf.truncate(MAX_PASSWORD_INPUT);
    }
}

#[allow(dead_code)]
pub fn validate_bytes(password: &[u8]) -> Result<(), &'static str> {
    let s = std::str::from_utf8(password).map_err(|_| NOT_ASCII)?;
    validate(s)
}

#[cfg(test)]
mod tests {

    /// `DEC-4`, `DEC-5`: the input rule keeps printable ASCII and nothing else —
    /// a pasted TAB, a newline and a non-ASCII letter go — and cuts at the cap.
    #[test]
    fn the_input_rule_keeps_printable_ascii_up_to_the_cap() {
        let mut typed = "Correct\thorse\nbattery \u{0456}staple~".to_owned();
        normalize_input(&mut typed);
        assert_eq!(typed, "Correcthorsebattery staple~");

        let mut long = "Ab1!".repeat(60);
        normalize_input(&mut long);
        assert_eq!(long.len(), MAX_PASSWORD_INPUT);
        assert!("Ab1!".repeat(60).starts_with(&long));

        let mut already = "Plain-Passw0rd!".to_owned();
        normalize_input(&mut already);
        assert_eq!(
            already, "Plain-Passw0rd!",
            "a password the rule allows is changed"
        );
    }
    use super::*;

    /// A password that satisfies all six rules on the short route.
    const GOOD: &str = "Correct1!horse";

    /// Twenty lowercase letters: the long route, and nothing else.
    const LONG: &str = "correcthorsebatterys";

    /// Everything the four-class route accepted before this module grew a
    /// second one. Used in both directions: each must still be accepted, and
    /// each must still light the checklist the same way.
    ///
    /// Changed intentionally in pre-release pass A (1.1): `"Aaaaaaaaaaa1!"`
    /// was on this list and is now refused by the repeat rule, so it moved to
    /// `the_repeat_rule_refuses_three_in_a_row_on_both_routes`. That is the one
    /// narrowing the owner decided on; every other entry is still accepted.
    const PREVIOUSLY_ACCEPTED: [&str; 6] = [
        "Correct1!horse",
        "Abcdefghij1!",
        "Correct horse1",
        "aB3$aB3$aB3$",
        "Zz9!Zz9!Zz9!Zz9!",
        "P@ssw0rd!2026xyz",
    ];

    #[test]
    fn the_two_floors_are_twelve_and_twenty() {
        assert_eq!(MIN_PASSWORD_LEN, 12);
        assert_eq!(MIN_LONG_PASSWORD_LEN, 20);
        // That the long floor is the *higher* of the two is pinned at compile
        // time, by the `const _: () = assert!(..)` beside the constants: a
        // build in which the long route accepted shorter passwords than the
        // short route would not link, let alone reach a test.
    }

    #[test]
    fn a_password_meeting_every_rule_is_accepted() {
        assert_eq!(validate(GOOD), Ok(()));
        assert!(check(GOOD).all_met());
        assert!(validate_bytes(GOOD.as_bytes()).is_ok());
    }

    #[test]
    fn empty_password_rejected() {
        assert_eq!(validate(""), Err(TOO_SHORT));
        assert!(validate_bytes(b"").is_err());
        assert!(!check("").lines().iter().any(|(state, _)| state.satisfied()));
    }

    // ── The second route ─────────────────────────────────────────────────────

    /// Twenty characters of one class is accepted, and the four class rules
    /// read as not required rather than as met.
    ///
    /// The second half is the whole of why there is a third state: the
    /// password contains no uppercase letter, no digit and no special
    /// character, and the checklist must not claim otherwise while the button
    /// is enabled.
    ///
    /// This is also the **pin for M-12**, a finding of an earlier review,
    /// and for
    /// B-02's option B, which are the same decision from two sides: the finding
    /// was that mandatory composition classes on top of a twelve-character floor
    /// refuse `correct horse battery staple` while accepting `P@ssw0rd!`, and so
    /// push users towards the weaker secret on the one file an attacker can
    /// grind offline. Option A of M-12 — twelve with the classes **or** twenty
    /// of anything ASCII — is what this module now implements, and this test is
    /// what keeps it implemented. The charter, recorded in `src/docs.rs`, is
    /// that a finding is resolved by a fix in the code plus a pin in the tests
    /// — and the plan entry's status then says so. M-12 is recorded there as
    /// `Частково`: this half is done, the ASCII-only half is not.
    ///
    /// What it does **not** resolve is the rest of M-12's option A text about
    /// the checklist's shape, which was a layout judgement left to the owner;
    /// `the_gate_and_the_checklist_agree_over_every_shape` pins the shape that
    /// was built.
    #[test]
    fn twenty_lowercase_characters_are_accepted_and_the_class_lines_say_why() {
        assert_eq!(LONG.chars().count(), 20);
        assert_eq!(validate(LONG), Ok(()));
        assert!(check(LONG).all_met());

        let r = check(LONG);
        assert_eq!(r.length, RuleState::Met, "20 is past 12");
        assert_eq!(r.uppercase, RuleState::NotRequired);
        assert_eq!(r.digit, RuleState::NotRequired);
        assert_eq!(r.special, RuleState::NotRequired);
        // …and a class that *is* present is still reported as met, so the list
        // never erases something the user did.
        assert_eq!(r.lowercase, RuleState::Met);
    }

    /// Eleven characters meeting all four classes is still refused.
    ///
    /// The short route's floor did not move, and the long route does not reach
    /// down to it: 11 is below both.
    #[test]
    fn eleven_characters_with_every_class_is_still_refused() {
        let eleven = "Abcdefghi1!";
        assert_eq!(eleven.chars().count(), 11);
        assert_eq!(validate(eleven), Err(TOO_SHORT));
        assert!(!check(eleven).all_met());
        assert_eq!(check(eleven).length, RuleState::Unmet);
        // Every class is present, so the class lines are met — and the one
        // unmet line is the length.
        for (state, label) in check(eleven).lines().iter().skip(1) {
            assert_eq!(*state, RuleState::Met, "{label}");
        }
    }

    /// The second route is **strictly additive**: everything the four-class
    /// route accepted is still accepted — except a run of three, which the
    /// repeat rule (1.1) now refuses on both routes; see `PREVIOUSLY_ACCEPTED`.
    #[test]
    fn nothing_that_was_accepted_before_is_refused_now() {
        for pw in PREVIOUSLY_ACCEPTED {
            assert_eq!(validate(pw), Ok(()), "{pw:?} stopped validating");
            assert!(check(pw).all_met(), "{pw:?}");
        }
    }

    /// Both boundaries, from both sides, in both directions — and the
    /// checklist agreeing with the gate at every one of them.
    ///
    /// The four lengths that matter: 11 and 12 across the short route's floor,
    /// 19 and 20 across the long route's. Each is tested with every class
    /// present and with none, which is the full table.
    #[test]
    fn the_checklist_and_the_gate_agree_at_both_boundaries() {
        // `pad` keeps the classes a case needs while reaching a length.
        let classful = |len: usize| {
            let mut pw = String::from("Ab1!");
            // "xy" alternately, not "x" repeated: no run of three (1.1).
            let mut next = 'x';
            while pw.chars().count() < len {
                pw.push(next);
                next = if next == 'x' { 'y' } else { 'x' };
            }
            pw
        };
        // One class and no run of three (1.1): "ab" repeated, not "a".
        let plain = |len: usize| "ab".repeat(len).chars().take(len).collect::<String>();

        let cases: [(&str, String, bool); 8] = [
            ("11, every class", classful(11), false),
            ("12, every class", classful(12), true),
            ("19, every class", classful(19), true),
            ("20, every class", classful(20), true),
            ("11, one class", plain(11), false),
            ("12, one class", plain(12), false),
            ("19, one class", plain(19), false),
            ("20, one class", plain(20), true),
        ];
        for (label, pw, accepted) in cases {
            assert_eq!(pw.chars().count(), {
                let n: usize = label
                    .split(',')
                    .next()
                    .unwrap()
                    .parse()
                    .expect("the label names the length");
                n
            });
            assert_eq!(
                validate(&pw).is_ok(),
                accepted,
                "{label}: the gate is wrong for {pw:?}"
            );
            assert_eq!(
                check(&pw).all_met(),
                accepted,
                "{label}: the checklist and the gate disagree for {pw:?}"
            );
            // …and no line claims a class the password does not have.
            let r = check(&pw);
            for (state, label_text) in r.lines().iter().skip(1) {
                if *state == RuleState::Met {
                    let present = match *label_text {
                        l if l.contains("uppercase") => pw.chars().any(|c| c.is_ascii_uppercase()),
                        l if l.contains("lowercase") => pw.chars().any(|c| c.is_ascii_lowercase()),
                        l if l.contains("digit") => pw.chars().any(|c| c.is_ascii_digit()),
                        l if l.contains("in a row") => longest_run(&pw) <= MAX_RUN,
                        _ => pw.chars().any(is_special),
                    };
                    assert!(present, "{label}: {label_text:?} is ticked and is not true");
                }
            }
        }
    }

    /// One character short of the long floor, with no classes, is refused —
    /// and refused on the *classes*, not on the length, because 19 is past 12.
    #[test]
    fn nineteen_characters_of_one_class_is_refused_on_the_classes() {
        // "ab" cycled rather than "a" repeated since 1.1, so that the repeat
        // rule is not what refuses it.
        let nineteen: String = "ab".repeat(10).chars().take(19).collect();
        assert_eq!(validate(&nineteen), Err(NO_UPPER));
        assert_eq!(check(&nineteen).length, RuleState::Met);
        assert_eq!(check(&nineteen).uppercase, RuleState::Unmet);
    }

    /// `RuleState::satisfied` is the one place "met or waived" is decided, and
    /// it is what the gate is built on.
    #[test]
    fn only_an_unmet_rule_holds_the_button_shut() {
        assert!(RuleState::Met.satisfied());
        assert!(RuleState::NotRequired.satisfied());
        assert!(!RuleState::Unmet.satisfied());
    }

    // ── The short route, unchanged ───────────────────────────────────────────

    #[test]
    fn the_length_boundary_sits_at_exactly_twelve_characters() {
        // Eleven characters, every class present.
        assert_eq!(validate("Abcdefghi1!"), Err(TOO_SHORT));
        // Twelve, and it is accepted.
        assert_eq!(validate("Abcdefghij1!"), Ok(()));
    }

    /// The old policy's minimum. Everything it used to accept at eight
    /// characters is now too short — on both routes.
    #[test]
    fn the_old_eight_character_minimum_is_no_longer_enough() {
        for pw in ["Abcdef1!", "Passw0r!", "aB3$aB3$"] {
            assert_eq!(validate(pw), Err(TOO_SHORT), "{pw:?}");
        }
    }

    #[test]
    fn each_composition_rule_is_required_below_the_long_floor() {
        // Long enough for the short route, short of the long one, with exactly
        // one class missing each time.
        assert_eq!(validate("abcdefghij1!"), Err(NO_UPPER));
        assert_eq!(validate("ABCDEFGHIJ1!"), Err(NO_LOWER));
        assert_eq!(validate("Abcdefghijk!"), Err(NO_DIGIT));
        assert_eq!(validate("Abcdefghijk1"), Err(NO_SPECIAL));
        for pw in [
            "abcdefghij1!",
            "ABCDEFGHIJ1!",
            "Abcdefghijk!",
            "Abcdefghijk1",
        ] {
            assert!(pw.chars().count() < MIN_LONG_PASSWORD_LEN, "{pw:?}");
        }
    }

    /// The rules are reported in the order the GUI lists them, so the inline
    /// error and the checklist never point at different lines.
    #[test]
    fn the_first_unmet_rule_is_the_one_reported() {
        // Short *and* missing three classes: length is reported first.
        assert_eq!(validate("abc"), Err(TOO_SHORT));
        // Long enough, missing uppercase and digit: uppercase is reported.
        assert_eq!(validate("abcdefghijk!"), Err(NO_UPPER));
    }

    /// `check` reports every rule independently — the checklist has to light
    /// some lines green while others are still red.
    #[test]
    fn check_never_short_circuits() {
        let r = check("abcdefghijk1");
        assert_eq!(r.length, RuleState::Met);
        assert_eq!(r.uppercase, RuleState::Unmet);
        assert_eq!(r.lowercase, RuleState::Met);
        assert_eq!(r.digit, RuleState::Met);
        assert_eq!(r.special, RuleState::Unmet);
        assert_eq!(r.no_repeat, RuleState::Met);
        assert!(!r.all_met());
        // Four since 1.1: length, lowercase, digit, and the repeat rule.
        assert_eq!(
            r.lines()
                .iter()
                .filter(|(state, _)| state.satisfied())
                .count(),
            4
        );
    }

    #[test]
    fn what_counts_as_a_special_character() {
        for c in [
            '!', '@', '#', '$', '%', '^', '&', '*', '(', ')', '-', '_', '=', '+', '.', ' ',
        ] {
            assert!(is_special(c), "{c:?} should count as special");
        }
        for c in ['a', 'Z', '0', '9'] {
            assert!(!is_special(c), "{c:?} should not count as special");
        }
        // A space is special, so a passphrase is not told it needs punctuation.
        assert_eq!(validate("Correct horse1"), Ok(()));
        // Control characters are not printable and never reach the fields.
        assert!(!is_special('\n'));
        assert!(!is_special('\t'));
    }

    #[test]
    fn non_ascii_rejected() {
        // Long enough for the short route, so the ASCII rule is what it fails
        // on rather than the length.
        assert_eq!(
            validate("\u{3b1}\u{3b2}\u{3b3}\u{3b4}\u{3b5}\u{3b6}\u{3b7}\u{3b8}\u{3b9}\u{3ba}\u{3bb}\u{3bc}A1!"),
            Err(NOT_ASCII)
        );
        assert!(validate_bytes("Passw\u{3b1}rd123!".as_bytes()).is_err());
    }

    /// ASCII-only applies to the long route too: twenty non-ASCII characters
    /// are refused, and refused for being non-ASCII rather than for a class
    /// the long route does not ask for.
    #[test]
    fn the_long_route_is_ascii_only_as_well() {
        let twenty = "\u{3b1}".repeat(20);
        assert_eq!(twenty.chars().count(), MIN_LONG_PASSWORD_LEN);
        assert_eq!(validate(&twenty), Err(NOT_ASCII));
    }

    /// A short non-ASCII password is reported as short, not as non-ASCII:
    /// either is true, and length is the rule the checklist lists first.
    #[test]
    fn a_short_non_ascii_password_is_reported_as_short() {
        assert_eq!(validate("\u{3b1}\u{3b2}"), Err(TOO_SHORT));
    }

    #[test]
    fn invalid_utf8_rejected() {
        assert_eq!(validate_bytes(&[0xFF, 0xFE, 0xFD]), Err(NOT_ASCII));
    }

    /// The six labels and the six fields are one list. A rule added to one
    /// and not the other is a checklist that lies about the gate.
    ///
    /// Changed intentionally in pre-release pass A: five became six when the
    /// repeat rule (1.1) became a line of its own.
    #[test]
    fn the_labels_and_the_rules_are_the_same_six() {
        let r = check(GOOD);
        assert_eq!(r.lines().len(), Requirements::LABELS.len());
        assert_eq!(
            Requirements::LABELS.len(),
            6,
            "six lines: the repeat rule is one"
        );
        for (i, (_, label)) in r.lines().iter().enumerate() {
            assert_eq!(*label, Requirements::LABELS[i]);
            assert!(!label.is_empty());
        }
    }

    /// Every label names the rule it gates, in the words the user reads — and
    /// the first names **both** floors, because it is the line the long route
    /// lives on rather than a line of its own.
    #[test]
    fn the_labels_describe_the_rules_they_gate() {
        assert!(Requirements::LABELS[0].contains("12"));
        assert!(
            Requirements::LABELS[0].contains("20"),
            "the length line must name the long route: {:?}",
            Requirements::LABELS[0]
        );
        assert!(Requirements::LABELS[1].to_lowercase().contains("uppercase"));
        assert!(Requirements::LABELS[2].to_lowercase().contains("lowercase"));
        assert!(Requirements::LABELS[3].to_lowercase().contains("digit"));
        assert!(Requirements::LABELS[4].to_lowercase().contains("special"));
        assert_eq!(Requirements::LABELS[5], "No character 3 times in a row");
    }

    /// `validate` is `all_met` plus the ASCII filter, and nothing else. If the
    /// two ever disagree, the GUI shows six ticks over a disabled button.
    #[test]
    fn validate_agrees_with_the_checklist_on_every_ascii_password() {
        for pw in [
            "",
            "a",
            "Abcdefghij1!",
            "Abcdefghi1!",
            "abcdefghij1!",
            "ABCDEFGHIJ1!",
            "Abcdefghijk!",
            "Abcdefghijk1",
            "Correct horse1",
            "Aaaaaaaaaaa1!",
            "Aabcdefghij1!",
            "correcthorsebatterys",
            "correcthorsebattery",
            "aaaaaaaaaaaaaaaaaaaa",
            "AAAAAAAAAAAAAAAAAAAA",
            "12345678901234567890",
            "!!!!!!!!!!!!!!!!!!!!",
            &"x".repeat(200),
        ] {
            assert_eq!(
                validate(pw).is_ok(),
                check(pw).all_met(),
                "{pw:?}: the gate and the checklist disagree"
            );
        }
    }

    /// Exhaustive over a generated table: for every length from 0 to 25 and
    /// every subset of the four classes, the gate and the checklist agree.
    ///
    /// The boundaries are the dangerous part of a two-route policy, and a
    /// hand-written list of cases is how one of the sixteen class subsets gets
    /// missed. This generates all of them.
    #[test]
    fn the_gate_and_the_checklist_agree_over_every_shape() {
        for len in 0..=25usize {
            for mask in 0..16u8 {
                let mut pw = String::new();
                if mask & 1 != 0 {
                    pw.push('A');
                }
                if mask & 2 != 0 {
                    pw.push('a');
                }
                if mask & 4 != 0 {
                    pw.push('1');
                }
                if mask & 8 != 0 {
                    pw.push('!');
                }
                if pw.chars().count() > len {
                    continue;
                }
                // Pad with a character that adds no class the mask did not ask
                // for, so the shape under test is the shape intended.
                let filler = if mask & 2 != 0 { 'a' } else { '\u{7F}' };
                if filler == '\u{7F}' && pw.chars().count() < len {
                    // A DEL is ASCII, is not alphanumeric, and `is_special`
                    // excludes control characters — so it adds no class.
                    assert!(!is_special(filler));
                }
                while pw.chars().count() < len {
                    pw.push(filler);
                }
                assert_eq!(pw.chars().count(), len);
                assert_eq!(
                    validate(&pw).is_ok(),
                    check(&pw).all_met(),
                    "len {len}, classes {mask:#06b}: gate and checklist disagree"
                );
                // And the rule the gate applies is the one documented.
                let classes_present =
                    (mask & 1 != 0) && (mask & 2 != 0) && (mask & 4 != 0) && (mask & 8 != 0);
                // Since 1.1 the repeat rule applies on both routes, and the
                // filler is one repeated character, so any shape padded past a
                // run of two is refused — the table now pins that too.
                let expected = ((len >= MIN_PASSWORD_LEN && classes_present)
                    || len >= MIN_LONG_PASSWORD_LEN)
                    && longest_run(&pw) <= MAX_RUN;
                assert_eq!(
                    validate(&pw).is_ok(),
                    expected,
                    "len {len}, classes {mask:#06b}: {pw:?} is on the wrong side of the policy"
                );
            }
        }
    }

    /// Replaces `a_long_run_of_one_character_is_no_longer_refused`
    /// (intentionally, pre-release pass A, 1.1): the repeat rule is back. Three
    /// identical characters in a row are refused on both routes — letters,
    /// digits and specials alike — and two are not.
    #[test]
    fn the_repeat_rule_refuses_three_in_a_row_on_both_routes() {
        // The short route: every class present, a run of three somewhere.
        for pw in [
            "Aaaaaaaaaaa1!",
            "Abcdefgh1!aaa",
            "Abcdefgh111!x",
            "Abcdefgh1!!!x",
            "AAAbcdefgh1!x",
            "Abc   defgh1!",
        ] {
            assert_eq!(validate(pw), Err(REPEATED), "{pw:?}");
            assert_eq!(check(pw).no_repeat, RuleState::Unmet, "{pw:?}");
            assert!(!check(pw).all_met(), "{pw:?}");
        }
        // The long route: twenty characters, a run of three — the repeat line
        // is never waived.
        let long = "correcthorsebatteryyy";
        assert!(long.chars().count() >= MIN_LONG_PASSWORD_LEN);
        assert_eq!(validate(long), Err(REPEATED));
        assert_eq!(check(long).no_repeat, RuleState::Unmet);
        assert_eq!(validate(&"a".repeat(20)), Err(REPEATED));
        // Two in a row is allowed, on both routes.
        for pw in ["Abcdefgh1!aa", "Abcdefgh11!!", "correcthorsebatteryy"] {
            assert_eq!(validate(pw), Ok(()), "{pw:?}");
            assert_eq!(check(pw).no_repeat, RuleState::Met, "{pw:?}");
        }
        // Identical means identical: case counts.
        assert_eq!(validate("Abcdefgh1!aAa"), Ok(()));
        assert_eq!(longest_run("aAa"), 1);
        assert_eq!(longest_run(""), 0);
        assert_eq!(longest_run("abbccc"), 3);
        assert_eq!(MAX_RUN, 2);
    }

    /// The repeat rule is reported only when it is the first unmet line, so the
    /// inline error and the checklist agree on what to fix first.
    #[test]
    fn the_repeat_rule_is_the_last_line_reported() {
        assert_eq!(validate("aaa"), Err(TOO_SHORT));
        assert_eq!(validate("aaabcdefghijk"), Err(NO_UPPER));
        assert_eq!(validate("Aaabcdefghij1!!!"), Err(REPEATED));
    }

    /// Every error message describes a rule the validator actually enforces,
    /// and none describes one it does not.
    #[test]
    fn the_error_messages_match_the_rules() {
        assert!(TOO_SHORT.contains("12"));
        assert!(
            TOO_SHORT.contains("20"),
            "the length error must name the long route: {TOO_SHORT:?}"
        );
        // Changed intentionally in pre-release pass A: the repeat rule is
        // back (1.1), so exactly one message describes it.
        for msg in [
            TOO_SHORT, NOT_ASCII, NO_UPPER, NO_LOWER, NO_DIGIT, NO_SPECIAL,
        ] {
            let lower = msg.to_lowercase();
            assert!(
                !lower.contains("identical") && !lower.contains("in a row"),
                "{msg:?} describes the repeat rule, which has its own message"
            );
        }
        assert!(REPEATED.contains("3 times in a row"));
    }

    /// The ASCII note is the owner's sentence, word for word, and says nothing
    /// about a rule the user can fail.
    #[test]
    fn the_ascii_note_is_the_sentence_it_is_supposed_to_be() {
        assert_eq!(
            ASCII_NOTE,
            "ASCII only, because a password typed under a different keyboard layout would not \
             match when you need it most."
        );
        // Not a checklist line: it is not in `LABELS`, and no label is it.
        assert!(!Requirements::LABELS.contains(&ASCII_NOTE));
    }

    /// Every production caller of the policy, listed (1.1: "applies to all
    /// callers of the shared policy … never applied when opening an existing
    /// vault or backup").
    ///
    /// Choosing a new password — all held to the repeat rule:
    /// * `lock_screen::show_create_mode` (the Create button's gate) and
    ///   `lock_screen::attempt_create` — a new vault;
    /// * `main_window::apply_password_change` — Change Master Password;
    /// * `main_window::apply_backup_password` — a backup's own password;
    /// * `main_window::render_restore_dialogs` — the password a restored vault
    ///   is re-encrypted under;
    /// * `dialogs::password_requirements_met` (three submit gates: Change
    ///   Master Password, Set new vault password, Back up vault) and
    ///   `dialogs::draw_password_requirements` — the checklist;
    /// * `dialogs::password_strength` — the four-segment meter — and
    ///   `dialogs::master_password_score` — Change Master Password's
    ///   eight-segment one, which rates a refused password at its lowest
    ///   (`DEC-7`);
    /// * `backup::restore::validate_exchange_password` — no live caller.
    ///
    /// Opening an existing file — never held to it: unlocking and the
    /// backup-restore password run no policy at all.
    ///
    /// A new call anywhere changes a count here, and so has to be put on one
    /// side of that line by whoever adds it.
    #[test]
    fn every_caller_of_the_policy_is_on_the_list() {
        // Line endings normalised first: a Windows checkout has CRLF, and
        // the cut below is on whole lines.
        fn production(src: &str) -> String {
            let src = src.replace("\r\n", "\n");
            let end = src.find("\n#[cfg(test)]\nmod ").unwrap_or(src.len());
            src[..end].to_owned()
        }
        fn calls(src: &str, name: &str) -> usize {
            production(src)
                .lines()
                .map(str::trim)
                .filter(|l| !l.starts_with("//") && !l.contains(&format!("fn {name}")))
                .map(|l| l.matches(name).count())
                .sum()
        }
        let files: [(&str, &str); 4] = [
            ("ui/main_window.rs", include_str!("../ui/main_window.rs")),
            ("ui/lock_screen.rs", include_str!("../ui/lock_screen.rs")),
            ("ui/dialogs.rs", include_str!("../ui/dialogs.rs")),
            ("backup/restore.rs", include_str!("../backup/restore.rs")),
        ];
        let expected: [(&str, &str, usize); 7] = [
            ("ui/main_window.rs", "validate_password(", 3),
            ("ui/lock_screen.rs", "validate_password(", 2),
            // `password_strength` and, since `DEC-7`, `master_password_score`.
            ("ui/dialogs.rs", "validate_password(", 2),
            ("ui/dialogs.rs", "password::validate(", 1),
            ("ui/dialogs.rs", "password_requirements_met(", 3),
            ("ui/dialogs.rs", "password::check(", 2),
            ("backup/restore.rs", "validate_bytes(", 1),
        ];
        for (file, name, count) in expected {
            let src = files.iter().find(|(f, _)| *f == file).unwrap().1;
            assert_eq!(calls(src, name), count, "{file}: calls of {name}");
        }
        // The unlock path never runs the policy: an existing vault opens
        // under whatever password it was created with.
        let lock = production(include_str!("../ui/lock_screen.rs"));
        let unlock = &lock[lock
            .find("fn attempt_unlock")
            .expect("attempt_unlock exists")..];
        let unlock = &unlock[..unlock[1..].find("\nfn ").map_or(unlock.len(), |i| i + 1)];
        assert!(
            !unlock.contains("validate"),
            "attempt_unlock runs the policy"
        );
    }

    /// `Default` is the empty password's state, which is what a dialog shows
    /// before anything is typed: nothing satisfied, and nothing waived.
    #[test]
    fn the_default_requirements_are_an_empty_password() {
        assert_eq!(Requirements::default(), check(""));
        for (state, label) in Requirements::default().lines() {
            assert_eq!(state, RuleState::Unmet, "{label}");
        }
    }
}
