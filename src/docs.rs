//! Invariants of the documents a release ships with.
//!
//! This module contains no production code and is compiled only under `cfg(test)`.
//!
//! Documentation fails differently from code. It does not stop compiling, no test
//! goes red, and nobody finds out until a reader acts on something that stopped
//! being true — which for a security product means acting on a protection that is
//! not there. The checks here are deliberately loose: they are *not* a parser and
//! they cannot tell whether a sentence is correct. What they catch is the failure
//! that actually happens to a long-lived document — a section quietly disappearing
//! in an edit, a rename that empties a link, a table that stops matching the code
//! it claims to describe.
//!
//! Four things are pinned:
//!
//! * **The documents are a closed set.** The root holds the documents
//!   [`ROOT_MARKDOWN`] names and nothing else, and the set is *declared* rather
//!   than frozen: adding to it means adding to that constant with the reason,
//!   which is a decision someone made rather than a file someone dropped.
//! * **Every subject `ARCHITECTURE.md` is responsible for is still in it.** A
//!   loose word check, per the rule above.
//! * **The two tables in `ARCHITECTURE.md` that restate the code match it** —
//!   the decryptor's exit codes and the application's keyboard shortcuts. A
//!   documented interface nothing compares against the implementation is a
//!   promise with no keeper.
//! * **`README.md` is held to its own role**, which is a different job from
//!   describing behaviour: the Store identity it carries must match the manifest
//!   it was copied from, and every dependency the build declares must appear in
//!   its inventory.
//!
//! # The boundary these checks exist to keep
//!
//! `README.md` says **what** is used and **where** it is in the repository.
//! `ARCHITECTURE.md` says **how it works, why, and what it does not protect**.
//!
//! That split is the whole reason there are two documents rather than one, and it
//! is why the behaviour pins below read `ARCHITECTURE.md`. They used to read
//! `README.md`, when `README.md` was both things at once — the entry point a
//! newcomer opens *and* the only description of current behaviour. One document
//! doing both jobs is how the entry point came to be 883 lines long, which is
//! long enough that nobody reads it to the end and short enough that the
//! behaviour in it is incomplete.
//!
//! **Nothing was weakened in the move.** The same needles, the same constants,
//! the same strictness, now against the document that owns the subject. A needle
//! dropped here would be a protection a reader can no longer find, which is the
//! whole of what this module is for.
//!
//! `README.md` may still *name* a primitive in its inventory table and link to
//! the section of `ARCHITECTURE.md` that explains it. What it may not do is
//! describe the mechanism, because then there are two descriptions and a reader
//! cannot tell which one was kept current — which is exactly how the five
//! documents named in the test below came to contradict each other and the code.

use std::path::PathBuf;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn read(rel: &str) -> String {
    let path = repo_root().join(rel);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("cannot read {rel}: {e}"))
}

/// `text` cut into blank-line-separated paragraphs, on either line ending.
///
/// **This exists because `split("\n\n")` is a trap, and it is the trap
/// ARCHITECTURE.md §15 names.** A Windows checkout has `\r\n` throughout `src/`
/// and throughout the documents — `.gitattributes` disables translation for
/// `vendor/` only — so a blank line is `\r\n\r\n` and the needle `"\n\n"`
/// matches nowhere in it. `str::split` with no match does not fail; it yields
/// **the whole input as one piece**, so a scanner written that way silently
/// reads the entire document as a single paragraph and passes while checking
/// nothing.
///
/// [`str::lines`] strips both endings, which is the convention this repository
/// settled on, so the paragraph boundary is a line that is empty once trimmed
/// and the result is identical on both platforms. The returned paragraphs are
/// owned rather than borrowed because the line endings are no longer in them.
///
/// It returns no empty paragraph, so a run of blank lines is one boundary
/// rather than several — which matters for the callers' counts, not only for
/// tidiness.
fn paragraphs(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut current: Vec<&str> = Vec::new();
    for line in text.lines() {
        if line.trim().is_empty() {
            if !current.is_empty() {
                out.push(current.join("\n"));
                current.clear();
            }
        } else {
            current.push(line);
        }
    }
    if !current.is_empty() {
        out.push(current.join("\n"));
    }
    out
}

/// The only Markdown allowed in the repository root.
///
/// Entries are paths relative to the repository root, and **the directories the
/// check covers are read out of them**: an entry with no `/` declares a document
/// in the root, and one with a directory prefix would put that directory under
/// the same check. There is deliberately no second constant and no special case
/// for the root — one list, one check, and one place a document is added to with
/// a reason. The set is not frozen; it is declared, so a fifth document means a
/// fifth entry here, with the reason it is here.
///
/// The two, and why each one is:
///
/// * `ARCHITECTURE.md` is **the** reference, and the only document in the
///   repository that describes current behaviour. Everything about mechanism,
///   reasoning and limits is in it, including the two tables below pin against
///   the code. Where any other document disagrees with it about behaviour, it is
///   the one that is right.
/// * `README.md` is the **entry point**, which since the documentation reset is
///   a different job from being the reference. It is the repository map and the
///   inventory of what the product uses now and used before, plus the Store
///   identity and the security contact. The module header above states the
///   boundary it is held to; the two pins at the end of this file are what hold
///   it there.
///
/// The owner's working documents — the release record, the plan of open items,
/// the Store release guide and the hand-run Windows test plan — are kept in the
/// owner's private repository, not here (decided 2026-12-14, when the source
/// was opened under GPL-3.0-only): they are about running the project, not
/// about the program, and nothing in this repository reads them.
///
/// `packaging/PRIVACY.md`, `packaging/STORE_LISTING.md` and the five files of
/// `packaging/translation-review/` are deliberately **not** here, and that is
/// not an oversight either. None is root documentation: the privacy
/// statement and the Store listing are the Partner Center submission's text,
/// pasted into its forms, and live beside the manifest of the package they
/// describe — pinned by `release::the_privacy_text_names_what_the_code_stores`
/// and `release::the_store_listing_fits_the_fields_it_is_pasted_into`; the
/// translation-review files are the catalogues and the listing laid out for a
/// reviewer, generated from them and held to them by
/// `release::the_translation_review_files_are_current`, so they cannot become a
/// second, older copy of the interface text.
///
/// Documents that were here and are gone — `BUGS_AND_OPTIMIZATION.md`,
/// `STRATEGIC_ADVISORY.md` and its Ukrainian translation under `docs/` — are in
/// the README's previously-used inventory with the reason. The directory list
/// above comes out of this declaration, so a document put back under `docs/`
/// would reopen that directory to this check in the same edit that declares it.
const ROOT_MARKDOWN: [&str; 2] = ["ARCHITECTURE.md", "README.md"];

/// The declared directories hold exactly the Markdown files [`ROOT_MARKDOWN`] names.
///
/// **The count belongs in that constant rather than in this sentence.** This line
/// used to spell a number out, and every document added or removed since made it
/// wrong again — twice through runs that each noted it and neither fixed it. A
/// doc comment carrying a number the code next to it already owns is a claim
/// nothing can keep honest, which is the failure this whole module exists to
/// catch, in the one file that should have known better — so it no longer carries
/// one, and a number is not to be put back.
///
/// The merge in the name is history, and it is still the reason this check
/// exists. The root once held nine documents: five of them described overlapping
/// subjects and had drifted, from each other and from the code — a payload
/// version, a format version shown in the UI, what a panic wipe reaches, the name
/// of a Settings row — and two more were audit records whose conclusions already
/// live in code comments and test assertions. What survived that merge was
/// `README.md`, `CHANGELOG.md` and a single reference document; that reference
/// was deleted in its turn with the user-facing half folded into `README.md`,
/// which left the entry point doing two jobs at once.
///
/// **That is the state this declaration ended.** The behaviour half moved out to
/// `ARCHITECTURE.md`, which is the reference now, and `README.md` kept the entry
/// point. So the root grew from three documents to four — briefly five, with a
/// review record that has since taken its way out — and the growth is the point
/// rather than a regression:
/// documents with distinct jobs are not the failure this test guards against. Nine documents with five overlapping
/// subjects was. Every document declared between then and now carried its own
/// reason and its own way out, and every one of them has now taken it.
/// On 2026-12-14 the changelog and the plan left with the owner's other
/// working documents for a private repository, which leaves the two that are
/// about the program itself.
///
/// **It is one check over every declared directory, not one check per directory.**
/// The directories come out of the declaration itself, so opening a directory of
/// documents closes it in the same edit that declares its first document. The
/// alternative, a second constant per directory, would leave each new directory an
/// undeclared set until somebody remembered to declare it, which is precisely
/// what the root was before those five documents were merged.
///
/// What it does **not** reach is a directory no entry names — a document under
/// `packaging/` is invisible here, which is why the documents that live there
/// are named in [`ROOT_MARKDOWN`]'s own comment instead. That is the boundary
/// stated rather than assumed: the check is over the set that is declared, and
/// declaring a document is what puts its directory inside it.
///
/// The failure this guards against is not untidiness. It is the second document
/// about the same subject, which is what makes a contradiction possible at all —
/// and a reader cannot tell which of two documents is the one that was kept
/// current.
#[test]
fn the_root_holds_only_the_documents_that_survived_the_merge() {
    // The directories to scan, read out of the declaration: `""` is the
    // repository root, anything else a declared subdirectory of it.
    let mut directories: Vec<&str> = ROOT_MARKDOWN
        .iter()
        .map(|rel| rel.rsplit_once('/').map_or("", |(dir, _)| dir))
        .collect();
    directories.sort_unstable();
    directories.dedup();

    let mut found: Vec<String> = Vec::new();
    for directory in directories {
        let path = if directory.is_empty() {
            repo_root()
        } else {
            repo_root().join(directory)
        };
        let entries = std::fs::read_dir(&path).unwrap_or_else(|e| {
            panic!(
                "a directory `ROOT_MARKDOWN` declares a document in must be \
                 readable at test time: {} ({e})",
                path.display()
            )
        });
        for name in entries
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|name| {
                std::path::Path::new(name)
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("md"))
            })
        {
            found.push(if directory.is_empty() {
                name
            } else {
                format!("{directory}/{name}")
            });
        }
    }
    found.sort();

    let mut expected: Vec<String> = ROOT_MARKDOWN.iter().map(|s| (*s).to_owned()).collect();
    expected.sort();

    assert_eq!(
        found, expected,
        "the set of declared Markdown files changed. `ARCHITECTURE.md` is the \
         one reference for behaviour, and each of the others has a job none \
         of the rest has; a second document about the *same* subject is how the \
         five that were merged came to contradict each other and the code. If a \
         new document is genuinely wanted, add it here with the reason — and note \
         that a path with a directory in it is what puts that directory under \
         this check."
    );
}

/// Subjects that each need **all** of their words present in `ARCHITECTURE.md`
/// to be being described rather than merely mentioned.
///
/// These were four separate loops inside
/// [`the_architecture_still_covers_every_subject_it_is_responsible_for`], and
/// collapsing them changed no needle and no strictness — it is the same
/// assertion over the same words. What the table adds is that a subject cannot
/// be added without the phrase that says what it is, which is what the failure
/// message is built from. It lives out here rather than in the test because the
/// test is a list of subjects and the list is not the interesting part of it.
///
/// Why each one needs every word it names:
///
/// * **the throttle** — what is counted, what it costs, and who pays;
///   "throttle" on its own appears in sentences that only mention it.
/// * **the clipboard auto-clear** — the mechanism *and* its window, because a
///   document that drops the number leaves a reader to guess it.
/// * **the backup recovery code** — that it exists, that the backup is not
///   written until the box saying it was saved is ticked, and that losing it
///   is final. A
///   backup is the one artefact a user keeps off this machine, so a document
///   that stops describing what opens it is worse here than anywhere else.
/// * **the machine-local Restore counter** — what protects the entry (DPAPI),
///   what it is keyed to, and the duplication it exists to close.
/// * **moving the vault to another machine** — the row in §8's recoverability
///   table, and the instruction in it. `P-10`: that is one of the five
///   scenarios every design in this project is checked against, and it was the
///   only one with no row in the table a reader goes to for exactly this
///   question — the instruction existed as prose in §5.4 and in the Settings
///   TPM row, which are not where somebody asks "does my vault survive this?".
///   **Both needles are shaped so that only the row satisfies them**, which is
///   the whole point of pinning it: `"| moving the vault to another machine |"`
///   is a table cell and cannot be matched by §5.4's sentence, which contains
///   nearly the same words, and `"before you move it"` is the row's own
///   wording rather than §5.4's "before moving the vault". A needle the prose
///   already satisfies would be a needle that passes with the row deleted.
const SUBJECTS: [(&str, &[&str]); 5] = [
    (
        "the failed-attempt throttle",
        &["attempt", "throttle", "charge"],
    ),
    (
        "the clipboard auto-clear window",
        &["clipboard", "30", "second"],
    ),
    (
        "the backup recovery code",
        &["recovery code", "until the box is ticked", "stored nowhere"],
    ),
    (
        "the machine-local Restore counter",
        &["DPAPI", "machine", "duplicat"],
    ),
    (
        "moving the vault to another machine, in \u{00a7}8's recoverability table (`P-10`)",
        &[
            "| moving the vault to another machine |",
            "disable TPM Protection before you move it",
        ],
    ),
];

/// Every subject `ARCHITECTURE.md` is responsible for is still in it.
///
/// A loose word check, not a parse. It cannot tell whether what the document says
/// about Argon2id is *true* — nothing automated can — but it fails when a section
/// is deleted, when a rename empties a heading, or when an edit drops the one
/// paragraph that said what a panic wipe does not reach. That is the failure mode
/// a long-lived document actually has.
///
/// The filenames are taken from the constants that define them rather than
/// written out, so a file kind renamed in the code fails here until the document
/// names the new one.
///
/// It used to read the separate reference document. That document is gone and the
/// subjects below moved into `ARCHITECTURE.md`, so this check reads `ARCHITECTURE.md` now —
/// **the same subjects, against the same constants.** Nothing in it was weakened
/// to survive the move: a needle dropped here would be a protection a reader can
/// no longer find, which is the whole of what this test is for.
#[test]
fn the_architecture_still_covers_every_subject_it_is_responsible_for() {
    let doc = read("ARCHITECTURE.md");
    // Whitespace-collapsed, because the document is hard-wrapped: a needle of
    // more than one word matches here only by luck otherwise, and the luck runs
    // out on whichever edit happens to re-wrap the line it sits on.
    let lower = doc
        .to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");

    let missing = |needle: &str| -> bool { !lower.contains(&needle.to_lowercase()) };

    // The two primitives every other claim rests on.
    for primitive in ["XChaCha20-Poly1305", "Argon2id"] {
        assert!(
            !missing(primitive),
            "ARCHITECTURE.md no longer names {primitive}"
        );
    }

    for (subject, needles) in SUBJECTS {
        for needle in needles {
            assert!(
                !missing(needle),
                "ARCHITECTURE.md no longer describes {subject}: \
                 {needle:?} is missing"
            );
        }
    }

    // Hardware binding, under either name the document uses for it.
    assert!(
        !missing("hardware-bound") || !missing("TPM"),
        "ARCHITECTURE.md no longer covers hardware binding"
    );

    // The panic wipe, and every kind of file it destroys. Naming them from the
    // constants means a file kind added to the wipe and forgotten here fails
    // this test rather than silently making the recoverability table wrong.
    assert!(
        !missing("panic wipe"),
        "ARCHITECTURE.md no longer covers the panic wipe"
    );
    for kind in [
        crate::vault::storage::VAULT_FILE,
        crate::vault::storage::VAULT_TMP,
        crate::backup::restore::SAFETY_PREFIX,
        crate::vault::recovery::UNREADABLE_PREFIX,
    ] {
        assert!(
            !missing(kind),
            "the recoverability table in ARCHITECTURE.md does not mention {kind:?}, \
             which a panic wipe destroys"
        );
    }

    // The decryptor's exit codes, under either name.
    assert!(
        !missing("exit code") || !missing("exit status"),
        "ARCHITECTURE.md no longer documents the decryptor's exit codes"
    );

    // The Windows clipboard history, which the 30-second auto-clear cannot
    // reach and which every copy therefore declares itself excluded from
    // (`M-03`). It has to be written down somewhere a reader can find it for
    // two reasons: the exclusion is best-effort, and §5.3's decision not to
    // give the recovery code a Copy button was argued partly from it.
    assert!(
        !missing("win+v") || !missing("clipboard history"),
        "ARCHITECTURE.md no longer names the Windows Clipboard History \u{2014} \
         which the 30-second auto-clear cannot reach, which is why every copy \
         carries the exclusion formats, and which §5.3 argues from"
    );
    // …and the exclusion itself, by the format Windows registers it under. A
    // document that described the boundary without saying it is now closed in
    // code would send a reader to §16 for a finding that is no longer open.
    assert!(
        !missing("canincludeinclipboardhistory"),
        "ARCHITECTURE.md no longer names the clipboard-history exclusion format \
         every copy carries (`M-03`)"
    );

    // Both password floors, against the constants that enforce them. The
    // document writes each as `NAME` = n, so the pin is the pair rather than
    // the number on its own: a floor raised in the code without the document
    // being touched fails here.
    for (name, value) in [
        (
            "MIN_PASSWORD_LEN",
            crate::security::password::MIN_PASSWORD_LEN,
        ),
        (
            "MIN_LONG_PASSWORD_LEN",
            crate::security::password::MIN_LONG_PASSWORD_LEN,
        ),
    ] {
        let stated = format!("`{name}` = {value}");
        assert!(
            !missing(&stated),
            "ARCHITECTURE.md does not state the password policy as the code \
             enforces it: {stated:?} is missing"
        );
    }

    // The machine-local Restore attempt counter: where it is, what protects it,
    // and — the part a reader is entitled to and a document quietly loses — the
    // boundary of what it defends. Taken from the constant that defines the
    // path, so moving the entries in the code fails here until the document
    // says where they went.
    //
    // Backslashes are doubled in the document's fenced block and inline code
    // the way Markdown requires, so the needle is the tail of the path rather
    // than the whole of it: the subkey name is what a rename would change.
    let subkey = crate::platform::machine_store::RESTORE_ATTEMPTS_SUBKEY;
    let leaf = subkey.rsplit('\\').next().unwrap_or(subkey);
    assert!(
        !missing(leaf),
        "ARCHITECTURE.md does not name the registry subkey the Restore attempt \
         counter lives in ({subkey:?}); the document has to say where state that \
         is not a file is kept"
    );
    // The honest half. A document that describes the defence and drops the
    // sentence saying what it does not reach is worse than one that describes
    // neither, because a reader acts on the first half alone.
    assert!(
        !missing("Argon2id") && !missing("fully control"),
        "ARCHITECTURE.md no longer states the threat-model boundary of the \
         machine-local Restore counter: an attacker who controls the machine \
         can reset it, and Argon2id plus password strength is the defence there"
    );
}

/// Nothing in `ARCHITECTURE.md` defends a backup with a password alone.
///
/// This is the one claim three releases' worth of change made false in the most
/// dangerous way available to a document: sentence by sentence, in sections
/// about something else. A backup is unbound by design — it opens on any
/// machine — so until 4.0.0 a human-chosen password and Argon2id were the whole
/// of what stood between an attacker holding a copy and the notes inside it,
/// and that is what the document said, in eight places. A recovery code now
/// stands in front of both, and a reader who finds one of the old sentences
/// acts on a protection model the code stopped having.
///
/// **The rule, and it is deliberately a loose one.** Every paragraph that talks
/// about a backup *and* about what an offline attacker is up against has to name
/// the second secret, under any of the names the document uses for it. It cannot
/// tell whether a paragraph is *correct* — nothing automated can — but it fails
/// on the shape of the sentence that went wrong here, which is the shape a
/// future edit will reach for again.
///
/// Paragraphs are blank-line separated, so a Markdown table is one block: a
/// table naming the code in one row satisfies it for that table, which is the
/// right answer for a table read top to bottom.
///
/// # It split on `"\n\n"`, and on a Windows checkout that matched nothing
///
/// One of the two places ARCHITECTURE.md §15 named as still relying on the
/// lucky form, and the worse-behaved of them. `src/` is CRLF on a Windows
/// checkout — `.gitattributes` disables translation for `vendor/` only — so a
/// blank line there is `\r\n\r\n` and the needle `"\n\n"` occurs **nowhere**.
/// `str::split` with no match yields the whole input, so the document arrived
/// as **one** block: it contained "backup", it contained "argon2id", and it
/// contained "recovery code", so the loop reached `continue` on its first
/// iteration and the test passed having checked nothing at all.
///
/// That is the quiet failure mode, and it is worse than the loud one §15
/// describes: a scanner that `expect`s on a needle it cannot find fails on
/// `windows-latest` and gets fixed, while this one would have gone green on
/// both platforms for as long as the document held the three words anywhere
/// between its first line and its last.
///
/// Paragraphs are now cut at a blank line read through [`str::lines`], which
/// strips `\r\n` and `\n` alike, so the split is the same on both platforms and
/// no needle in this function contains a newline.
#[test]
fn the_architecture_never_defends_a_backup_with_a_password_alone() {
    /// Naming the second secret. Any of these is enough: the document calls it
    /// a recovery code where it is introducing it and "the second secret" or
    /// "two secrets" where it is arguing about it, and all three are the same
    /// claim to a reader.
    const NAMES: [&str; 4] = [
        "recovery code",
        "second secret",
        "two secrets",
        "both secrets",
    ];
    /// What makes a paragraph one about defending a backup rather than one that
    /// merely mentions backups.
    ///
    /// "Guess" is deliberately **not** here. It is in almost every sentence of
    /// the two throttle sections, whose subject is the counter rather than the
    /// file, and a rule that demanded the second secret be named in each of them
    /// would be answered by sprinkling the phrase around rather than by saying
    /// anything true. These three are the words that mark a sentence about what
    /// an attacker holding the file is up against.
    const DEFENCE: [&str; 3] = ["argon2id", "offline", "brute force"];

    let doc = read("ARCHITECTURE.md");
    let mut offenders: Vec<String> = Vec::new();
    let mut considered = 0_usize;
    for block in paragraphs(&doc) {
        considered += 1;
        // Hard-wrapped at about eighty columns, so "recovery code" is routinely
        // split across a line end. Matching the block as written would pass any
        // paragraph unlucky enough to wrap in the middle of the phrase, which is
        // the one kind of false negative a check like this must not have.
        let lower = block
            .to_lowercase()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if !lower.contains("backup") {
            continue;
        }
        if !DEFENCE.iter().any(|needle| lower.contains(needle)) {
            continue;
        }
        if NAMES.iter().any(|name| lower.contains(name)) {
            continue;
        }
        offenders.push(block);
    }
    // The scan read something. A paragraph split that matched nothing would
    // hand this loop one block, and one block containing all three word
    // classes somewhere in it passes by `continue` having checked no paragraph
    // at all — which is exactly what `split("\n\n")` did on a CRLF checkout.
    assert!(
        considered > 1,
        "the paragraph split produced {considered} block(s) for a document of \
         {} lines, so this scan is not reading paragraphs. That is the failure \
         it was rewritten to remove: a split that matches nothing yields the \
         whole input, and the whole input satisfies every needle below.",
        doc.lines().count()
    );
    assert!(
        offenders.is_empty(),
        "ARCHITECTURE.md has {} paragraph(s) that put a backup and an offline \
         attacker in the same breath without naming the second secret that \
         stands in front of the password. A backup opens on any machine, so a \
         sentence like this is a reader\u{2019}s whole threat model for the one \
         file they keep off this machine:\n\n{}",
        offenders.len(),
        offenders.join("\n\n---\n\n")
    );
}

/// The nonce claim states **both** of its halves, in every place it is made.
///
/// `M-20` — the finding was one sentence in `crypto/cipher.rs`'s module header:
/// the extended nonce "eliminates nonce-collision risk even if nonces were ever
/// reused". Thirty lines below it, `encrypt_with_nonce`'s own doc comment said
/// the opposite, correctly. The first sentence was the wrong one, and it sat in
/// the file anybody would read before making a nonce deterministic — so what it
/// was wrong about is the one thing a reader would have acted on.
///
/// The code half is fixed: the header now says both true things, and the word
/// "eliminates" is gone. **This is the pin, and the rule in this repository is
/// a fix in the code plus a pin in the tests.** `M-20` was the only closed
/// finding with no pin — `grep -rn 'M-20' src/` returned nothing — while the
/// same claim is now written in **three** places: `crypto/cipher.rs`'s header,
/// `ARCHITECTURE.md` §5.2, and §16's row. Three copies of one claim with
/// nothing comparing them is the configuration this module exists to catch, and
/// it is the configuration that produced the finding in the first place.
///
/// # The two halves, and why neither survives alone
///
/// * **A collision is statistically impossible.** 192 random bits are what make
///   *drawing* a nonce safe with no counter, no sequence number and no state
///   carried between encryptions, which is the whole reason this construction is
///   XChaCha20 rather than ChaCha20.
/// * **Reuse remains catastrophic.** A (key, nonce) pair used twice costs the
///   construction its confidentiality outright: the keystream repeats, so the
///   XOR of two ciphertexts is the XOR of two plaintexts, and the Poly1305 key
///   goes with them.
///
/// A document with the first half alone invites exactly the change the finding
/// was about — a deterministic or derived nonce, which that half appears to
/// licence. One with the second half alone argues for a counter that this
/// construction does not need and that nothing here implements.
///
/// # Why a forbidden *word* rather than a forbidden sentence
///
/// Nothing automated can tell whether a sentence about nonce reuse is true, and
/// a scanner that tried would be answered by rephrasing. So the production half
/// of `crypto/cipher.rs` may not contain `"eliminat"` at all. That is blunter
/// than the finding — "eliminates the need to manage a nonce by hand" would be
/// a true sentence and this test refuses it — and it is deliberate: the file
/// already says exactly that, in those terms, with "removes", so nothing true
/// is unsayable here, and the one word the finding turned on cannot come back
/// in any tense.
///
/// It reads the **production half only**, cut at `mod tests {`: the tests below
/// it are free to name the word, and this very test's own reasoning has to be
/// writable somewhere.
///
/// # Section-scoped, because the copies would cover for each other
///
/// §5.2 is read on its own, from its heading to the next one, and §16's row on
/// its own. A scan over the whole document would pass with §5.2's sentence
/// deleted, because §16's row carries the same two phrases — which is the
/// failure mode of a check over three copies of one claim, and the reason the
/// exit-code scan in this file is narrowed to its table too.
#[test]
fn the_nonce_claim_states_both_halves_in_cipher_and_in_the_architecture() {
    /// The word the production half of `crypto/cipher.rs` may not contain, in
    /// any tense. Matched case-insensitively, as a stem.
    const FORBIDDEN: &str = "eliminat";
    /// The two halves of the claim: what each one says, and the phrase every
    /// copy of it has to carry.
    const HALVES: [(&str, &str); 2] = [
        (
            "that 192 random bits put an accidental collision out of reach",
            "statistically impossible",
        ),
        (
            "that reusing a (key, nonce) pair is still fatal",
            "reuse remains catastrophic",
        ),
    ];

    /// `text` with its whitespace collapsed and folded to lower case, so a
    /// needle of more than one word matches through a hard wrap and through
    /// Markdown's bold markers on either line ending.
    fn flatten(text: &str) -> String {
        text.to_lowercase()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// The body of the section `heading` opens, up to the next heading at any
    /// level. `str::lines` throughout, so CRLF reads the same as LF.
    fn section<'a>(doc: &'a str, heading: &str) -> Vec<&'a str> {
        let mut lines = doc.lines().skip_while(|line| line.trim() != heading);
        assert!(
            lines.next().is_some(),
            "ARCHITECTURE.md no longer carries a section headed {heading:?}. If \
             it has been renumbered or renamed, this scan has to be pointed at \
             the new heading rather than left to read the whole document, where \
             the other copies of the claim would cover for a deleted one."
        );
        // Ended at the next heading at **any** level, not at the next `##`:
        // §5.2 is followed by §5.3, and a scan that read on to §6 would be
        // reading three more sections of nonce-adjacent prose that could
        // satisfy a needle §5.2 had lost.
        let body: Vec<&str> = lines
            .take_while(|line| !line.trim_start().starts_with('#'))
            .collect();
        assert!(!body.is_empty(), "ARCHITECTURE.md's {heading:?} is empty");
        body
    }

    // ── The code half: the forbidden word is not in the production source ───
    let cipher = read("src/crypto/cipher.rs");
    let total = cipher.lines().count();
    let production: Vec<&str> = cipher
        .lines()
        .take_while(|line| line.trim() != "mod tests {")
        .collect();
    assert!(
        production.len() < total,
        "src/crypto/cipher.rs no longer has a `mod tests {{` line, so this scan \
         cannot tell its production half from its tests. A scan that cannot \
         find what it checks has to say so rather than pass."
    );
    let production = flatten(&production.join("\n"));
    // The tripwire first: an empty or wrongly-cut slice contains no forbidden
    // word either, and would report that by passing.
    assert!(
        production.contains("nonce"),
        "this scan has stopped reading the production half of \
         src/crypto/cipher.rs — the half it read does not mention a nonce"
    );
    assert!(
        !production.contains(FORBIDDEN),
        "the production half of src/crypto/cipher.rs contains {FORBIDDEN:?} \
         again (`M-20`). The sentence this closed said the extended nonce \
         \u{201c}eliminates nonce-collision risk even if nonces were ever \
         reused\u{201d}, which is false and is false in the direction a reader \
         acts on: it licences a deterministic nonce. 192 bits make drawing one \
         safe; reuse is still catastrophic. Say \u{201c}removes\u{201d} if what \
         is meant is that the width removes the *need* to manage a nonce by \
         hand \u{2014} the header already does, in those words."
    );

    // ── The document half: §5.2 carries both halves, and so does §16's row ──
    let doc = read("ARCHITECTURE.md");

    let nonces = flatten(&section(&doc, "### 5.2 Nonces").join("\n"));
    for (what, needle) in HALVES {
        assert!(
            nonces.contains(needle),
            "ARCHITECTURE.md \u{00a7}5.2 no longer says {what}: {needle:?} is \
             missing (`M-20`). Both halves or neither \u{2014} the first alone \
             is what licences a deterministic nonce, and the second alone \
             argues for a counter this construction does not need."
        );
    }

    // §16's one-line row for the same finding. The third copy, and the one a
    // reader checking whether `M-20` is really closed reads.
    let Some(row) = doc
        .lines()
        .find(|line| line.trim_start().starts_with("| `M-20` |"))
        .map(flatten)
    else {
        panic!(
            "ARCHITECTURE.md \u{00a7}16 no longer carries a row for `M-20`. A \
             closed finding whose row is gone reads as a finding nobody ever \
             had, and the claim it closed is stated in three places."
        )
    };
    for (what, needle) in HALVES {
        assert!(
            row.contains(needle),
            "ARCHITECTURE.md \u{00a7}16's `M-20` row no longer says {what}: \
             {needle:?} is missing. The row and \u{00a7}5.2 are two copies of \
             one claim, and a row that states half of it says the finding was \
             closed by the half that was wrong."
        );
    }
}

/// `ARCHITECTURE.md`'s container-format figures match `vault::format`.
///
/// The document states the header length and the container version byte, and
/// both are the kind of number a format change moves and a document keeps. They
/// were not stated at all until the sweep that added them, which is why they are
/// pinned in the same edit: a figure nothing compares against the code is the
/// failure this module exists for, and `HEADER_LEN` has already moved once in
/// this release — 688 bytes to 702 — when the key-derivation block was added.
#[test]
fn the_architecture_container_format_figures_match_the_code() {
    let doc = read("ARCHITECTURE.md");
    let length = crate::vault::format::HEADER_LEN;
    // **Subject-bound, because a bare numeral cannot fail here.** This was
    // `doc.contains(&length.to_string())`, and `"702"` is a substring of the CI
    // run id `40177670286` that §15 cites — so deleting both real `HEADER_LEN`
    // statements left the assertion passing. The figure is only checkable next
    // to the thing it measures. Bold markers are dropped and whitespace
    // collapsed so `` `HEADER_LEN` = **702** bytes `` matches through its
    // emphasis and across a line wrap, on either line ending.
    let flat = doc.replace('*', "");
    let flat: String = flat.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(
        flat.contains(&format!("{length} bytes")) || flat.contains(&format!("{length}-byte")),
        "ARCHITECTURE.md does not state the header length as {length:?} next to \
         the unit it is in (\u{201c}{length} bytes\u{201d} or \
         \u{201c}{length}-byte\u{201d}); the format description has to match \
         the header it describes, and a loose numeral is not a claim this test \
         can check"
    );
    let version = format!("0x{:02X}", crate::vault::format::FORMAT_VERSION);
    assert!(
        doc.contains(&version),
        "ARCHITECTURE.md does not name the container version byte ({version})"
    );
    let legacy = format!("0x{:02X}", crate::vault::format::LAST_LEGACY_FORMAT_VERSION);
    assert!(
        doc.contains(&legacy),
        "ARCHITECTURE.md does not say that {legacy} and earlier are refused as legacy \
         containers. A user holding a 3.x vault looks here first, and the \
         refusal is deliberate and permanent \u{2014} there is no migration."
    );
}

/// The exit-code table in `ARCHITECTURE.md` matches the constants in the decryptor.
///
/// `src/bin/decrypt.rs` documents its exit codes as a **stable interface**: a
/// script branching on `$LASTEXITCODE` is the realistic way that tool gets used
/// years from now, so a code must never change meaning. Its own module-doc table
/// is already checked against its constants by
/// `the_exit_code_map_is_a_stable_contract`. This checks the *second* copy — the
/// one in `ARCHITECTURE.md`, which is where a user looks — against the same source.
///
/// Read out of the decryptor's source as text rather than imported: `decrypt.rs`
/// is a separate crate root, so its constants are not in scope here. That is also
/// why this check is worth having: nothing else connects the two files.
#[test]
fn the_architecture_exit_code_table_matches_the_decryptor() {
    /// The table header. Unique in the document, and the row the scan ends at.
    const EXIT_TABLE_HEADER: &str = "| Code | Meaning |";

    let decrypt = read("src/bin/decrypt.rs");
    let doc = read("ARCHITECTURE.md");

    // Every `const EXIT_… : u8 = N;` in the decryptor.
    let mut codes: Vec<u8> = Vec::new();
    for line in decrypt.lines() {
        let line = line.trim();
        let Some(rest) = line.strip_prefix("const EXIT_") else {
            continue;
        };
        let Some((_, value)) = rest.split_once('=') else {
            continue;
        };
        let value = value.trim().trim_end_matches(';').trim();
        codes.push(
            value
                .parse::<u8>()
                .unwrap_or_else(|_| panic!("could not read an exit code out of {line:?}")),
        );
    }
    assert!(
        codes.len() >= 7,
        "expected at least seven EXIT_ constants in decrypt.rs, found {}",
        codes.len()
    );

    // 0 and 1 are decided in `main` and `emit` rather than by a constant, and
    // both are part of the same documented interface.
    codes.push(0);
    codes.push(1);
    codes.sort_unstable();
    codes.dedup();

    // The table rows in ARCHITECTURE.md, as `| N |`.
    for code in &codes {
        assert!(
            doc.contains(&format!("| {code} |")),
            "ARCHITECTURE.md's exit-code table has no row for {code}, which \
             src/bin/decrypt.rs can return. That table is documented as a stable \
             interface; a code missing from it is a code a script cannot rely on."
        );
    }

    // …and no row for a code the decryptor cannot return. A table that invents
    // one is worse than a table that omits one: it invites a script to branch on
    // something that will never happen.
    //
    // The table is located by its header line and ended at the first blank line
    // after it, both read through `str::lines()` — the second of the two places
    // ARCHITECTURE.md §15 named as relying on the lucky form. It used to end the
    // table with `split_once("\n\n")`, and on a Windows checkout `src/` and the
    // documents are CRLF, so a blank line is `\r\n\r\n` and that needle matched
    // nowhere; `map_or` then fell back to **the whole rest of the document**.
    // Nothing failed — it read on past the table and held every `| n |` cell in
    // §12's timer table and §16's severity tables against the decryptor's exit
    // codes, which passed only because none of those tables happens to open a
    // row with a bare integer. That is luck, and the next table added anywhere
    // below §11 was the thing that would have broken it, with a failure message
    // about exit codes.
    //
    // A header that cannot be found is still a panic rather than a silent
    // fallback: a scan that cannot find what it checks has to say so, not pass.
    let mut after_header = doc
        .lines()
        .skip_while(|line| line.trim() != EXIT_TABLE_HEADER);
    assert!(
        after_header.next().is_some(),
        "ARCHITECTURE.md no longer carries an exit-code table under the header \
         {EXIT_TABLE_HEADER:?}. If it has moved, this scan has to be pointed at \
         the new header rather than left to read the rest of the document."
    );
    let rows: Vec<&str> = after_header
        .take_while(|line| !line.trim().is_empty())
        .collect();
    assert!(
        !rows.is_empty(),
        "ARCHITECTURE.md's exit-code table has a header and no rows"
    );
    for row in rows {
        let row = row.trim();
        let Some(rest) = row.strip_prefix("| ") else {
            continue;
        };
        let Some((first, _)) = rest.split_once(" |") else {
            continue;
        };
        let Ok(code) = first.trim().parse::<u8>() else {
            continue;
        };
        assert!(
            codes.contains(&code),
            "ARCHITECTURE.md's exit-code table has a row for {code}, which \
             src/bin/decrypt.rs never returns"
        );
    }
}

/// The keyboard-shortcut table in `ARCHITECTURE.md` matches `SHORTCUTS`.
///
/// There are three copies of that table and only two of them can drift. The
/// application dispatches from `main_window::SHORTCUTS`; **Settings →
/// Shortcuts renders from the same constant**, so that copy cannot disagree with
/// it by construction, and `main_window`'s own
/// `every_dispatched_shortcut_is_documented` and
/// `every_documented_shortcut_is_dispatched` tie the constant to the dispatcher
/// in both directions. `ARCHITECTURE.md`'s table is the third copy and the only one
/// nothing compared against anything — which matters because it is read by
/// somebody who has **not** launched the application yet, and so cannot check it
/// against the Shortcuts page.
///
/// Modelled on [`the_architecture_exit_code_table_matches_the_decryptor`], and like
/// it, this is the check that connects a document to a constant nothing else
/// connects it to.
///
/// # It compares the keys, not the actions
///
/// Deliberately, and this is not laxness. `SHORTCUTS` carries
/// `("Ctrl+Q", "Quit")` because the Shortcuts page's column is narrow; the table's
/// row reads `Quit (asks once if there are unsaved edits)` because a document can
/// afford the clause and a reader who has not launched the application needs it.
/// Both are true, and a test that demanded the strings match would be demanding
/// that the document say less. What must not differ is the **binding**: a key in
/// one and not the other is a shortcut a reader cannot press, or one the
/// application answers to and nobody documented.
#[test]
fn the_architecture_shortcut_table_matches_the_application() {
    /// The table header. Unique in the document, and the row the scan starts at.
    const HEADER: &str = "| Keys | Action |";

    // The keys cell of one row: the first cell, with its backticks taken off. A
    // row this cannot read is a failure rather than a row to skip — skipping is
    // how a scan comes to check nothing and say so by passing.
    fn keys_of(row: &str) -> String {
        let Some((first, _)) = row
            .trim()
            .strip_prefix("| ")
            .and_then(|rest| rest.split_once(" |"))
        else {
            panic!(
                "ARCHITECTURE.md's shortcut table has a row this scan cannot \
                 read: {row:?}"
            )
        };
        let Some(keys) = first
            .trim()
            .strip_prefix('`')
            .and_then(|keys| keys.strip_suffix('`'))
        else {
            panic!(
                "ARCHITECTURE.md's shortcut table has a row whose first cell is not \
                 keys in backticks: {row:?}"
            )
        };
        keys.to_owned()
    }

    let doc = read("ARCHITECTURE.md");

    // Located by that header and ended at the blank line after it, with
    // `str::lines()` so a CRLF checkout reads the same as an LF one — and with a
    // panic rather than the silent fallback of scanning the whole document.
    //
    // The narrowing is load-bearing, not tidiness: a timer table elsewhere in
    // the document can carry a row whose first cell begins `Ctrl+Q`, naming the
    // double-press window, and a scan over the whole file would hold it against
    // `SHORTCUTS` and fail.
    let mut lines = doc.lines();
    assert!(
        lines.any(|line| line.trim() == HEADER),
        "ARCHITECTURE.md no longer carries a keyboard-shortcut table under the \
         header {HEADER:?}. The table is the third copy of `SHORTCUTS` and the \
         only one nothing else checks; if it has moved, this scan has to be \
         pointed at the new header rather than left to scan the whole document."
    );
    let rows: Vec<&str> = lines
        .take_while(|line| !line.trim().is_empty())
        .filter(|line| !line.trim().starts_with("|---"))
        .collect();
    assert!(
        !rows.is_empty(),
        "ARCHITECTURE.md's keyboard-shortcut table has a header and no rows"
    );

    let documented: Vec<String> = rows.iter().map(|row| keys_of(row)).collect();

    // Every binding the application has is in the table…
    for (keys, action) in &crate::ui::main_window::shortcuts() {
        assert!(
            documented.iter().any(|row_keys| row_keys == keys),
            "ARCHITECTURE.md's shortcut table has no row for {keys:?} ({action:?}), \
             which `main_window::SHORTCUTS` dispatches. A reader of it has not \
             launched the application and cannot find it any other way."
        );
    }

    // …and the table claims no binding the application does not have. This is
    // the worse direction of the two: a row for a key that does nothing sends a
    // user to press it, which is how three strings came to promise F7.
    for keys in &documented {
        assert!(
            crate::ui::main_window::shortcuts()
                .iter()
                .any(|(k, _)| k == keys),
            "ARCHITECTURE.md's shortcut table has a row for {keys:?}, which is not \
             in `main_window::SHORTCUTS` and so is bound to nothing"
        );
    }
}

/// Every repository-relative Markdown link in the declared documents resolves.
///
/// A link to a file that no longer exists is the most common way a document
/// starts lying, and it is the cheapest to catch. Seven documents were deleted in
/// the merge this module is named after, and eight more when the root was reduced
/// to three; every pointer at one of them had to go with it.
///
/// **It iterates [`ROOT_MARKDOWN`] rather than a list of its own.** A second list
/// of documents next to the declaration is the same failure as a second document
/// next to the reference: it was three names long while the declaration grew past
/// it, so six of the documents this test was supposed to be checking were not
/// being checked at all — and nothing said so. It is right again now by
/// construction rather than by coincidence. Iterating the declaration also
/// makes this test the insurance for a move: a document that changes directory
/// changes one entry there, and its links are re-checked at the new path on the
/// next run.
#[test]
fn every_link_in_the_root_documents_resolves() {
    for doc_name in ROOT_MARKDOWN {
        let doc = read(doc_name);
        let mut rest = doc.as_str();
        while let Some(at) = rest.find("](") {
            rest = &rest[at + 2..];
            let Some((target, tail)) = rest.split_once(')') else {
                break;
            };
            rest = tail;
            // External links and pure in-page anchors are not this test's
            // business; it checks files this repository is responsible for.
            if target.starts_with("http") || target.starts_with('#') || target.is_empty() {
                continue;
            }
            let path = target.split('#').next().unwrap_or(target);
            if path.is_empty() {
                continue;
            }
            assert!(
                repo_root().join(path).exists(),
                "{doc_name} links to {path:?}, which does not exist"
            );
        }
    }
}

/// The Store identity in `README.md` matches `packaging/msix/AppxManifest.xml`.
///
/// `README.md` carries the Partner Center identity so that the owner has it in
/// one place at submission time. That makes it a **second copy** of three values
/// whose first copy is the manifest the package is actually built from — and a
/// second copy of a value nothing compares is the failure this module exists
/// for.
///
/// These three in particular are worth the check because of how they fail. They
/// are not free text: Partner Center assigns them, the package is rejected if
/// they disagree with the account, and the rejection arrives at submission, which
/// is the latest and most expensive moment to discover a typo. A reader who
/// trusts `README.md` and retypes `CN=…` from it would not find out until then.
///
/// The manifest is read as **text**, deliberately: an XML parser would be a new
/// dependency for one assertion, and the three values are attribute and element
/// literals that a substring search locates exactly. The check is one-directional
/// — every value the manifest declares must appear somewhere in `README.md` —
/// because `README.md` also carries two owner-supplied figures (the Store ID and
/// the listing name) that are **not** in this repository at all and so cannot be
/// pinned here. Those two are marked in the document as owner-supplied, which is
/// the honest alternative to a check that cannot exist.
#[test]
fn the_readme_store_identity_matches_the_manifest() {
    /// The text between `open` and the next `close` in `haystack`.
    ///
    /// A value this cannot find is a failure rather than a value to skip:
    /// skipping is how a scan comes to check nothing and say so by passing.
    fn between<'a>(haystack: &'a str, open: &str, close: &str, what: &str) -> &'a str {
        let Some(rest) = haystack.split_once(open).map(|(_, rest)| rest) else {
            panic!(
                "packaging/msix/AppxManifest.xml no longer carries {what} \
                 (looked for {open:?}). This scan has to be pointed at the new \
                 spelling rather than left to pass on a value it cannot find."
            )
        };
        let Some((value, _)) = rest.split_once(close) else {
            panic!("packaging/msix/AppxManifest.xml's {what} is not terminated by {close:?}")
        };
        value
    }

    let manifest = read("packaging/msix/AppxManifest.xml");
    let doc = read("README.md");

    // `Identity` is one element with its attributes on separate lines, so each
    // attribute is located on its own rather than by parsing the element.
    let name = between(&manifest, r#"Name=""#, "\"", "Identity/@Name");
    let publisher = between(&manifest, r#"Publisher=""#, "\"", "Identity/@Publisher");
    let publisher_display = between(
        &manifest,
        "<PublisherDisplayName>",
        "</PublisherDisplayName>",
        "Properties/PublisherDisplayName",
    );

    for (field, value) in [
        ("Package/Identity/Name", name),
        ("Package/Identity/Publisher", publisher),
        ("Package/Properties/PublisherDisplayName", publisher_display),
    ] {
        assert!(
            doc.contains(value),
            "README.md's Store identity does not match the manifest: \
             {field} is {value:?} in packaging/msix/AppxManifest.xml and that \
             string is not in README.md. Partner Center assigns these and \
             rejects a package whose values disagree with the account, so a \
             stale copy here is found at submission time."
        );
    }
}

/// Every dependency the build declares appears in `README.md`'s inventory.
///
/// This is the pin for the half of `README.md`'s new role that a reader cannot
/// check for themselves. The inventory's claim is that it is **complete** — that
/// a reader asking "what third-party code is in this product?" gets the whole
/// answer there — and an inventory that is merely *mostly* complete is worse than
/// none, because it invites the conclusion that an absent crate is not present.
///
/// It reads `Cargo.toml` as text and takes the name from every entry in **every**
/// table whose name contains `dependencies`, which is what makes it survive a
/// table being added: the two target-specific tables, `[build-dependencies]` and
/// `[dev-dependencies]` are all covered today without being named here, and a
/// `[target.'cfg(…)'.dev-dependencies]` added tomorrow would be covered too.
///
/// It checks the **name only**, and not the version. The inventory does state
/// versions, and they come from `Cargo.lock` rather than from `Cargo.toml` — a
/// requirement of `"0.5"` resolving to `0.5.3` — so holding the document to the
/// requirement string would demand that it print the less useful of the two
/// numbers. The version is left to a reader with `Cargo.lock` open; what cannot
/// be recovered by a reader is a crate nobody mentioned.
#[test]
fn every_dependency_is_in_the_readme_inventory() {
    let cargo = read("Cargo.toml");
    let doc = read("README.md").to_lowercase();

    let mut names: Vec<&str> = Vec::new();
    let mut in_dependency_table = false;
    for line in cargo.lines() {
        let trimmed = line.trim();
        if let Some(header) = trimmed.strip_prefix('[') {
            // `[target.'cfg(…)'.dependencies]` counts; `[profile.…]` does not.
            in_dependency_table = header.contains("dependencies");
            continue;
        }
        if !in_dependency_table || trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let Some((name, _)) = trimmed.split_once('=') else {
            continue;
        };
        let name = name.trim();
        // A continuation line of a multi-line table entry (`"Win32_…",`) has no
        // `=` and is skipped above; a key with a quote or a dot is not a crate.
        if name.is_empty() || name.contains(['"', '\'', '.', ' ']) {
            continue;
        }
        names.push(name);
    }

    assert!(
        names.len() >= 20,
        "expected at least twenty dependencies in Cargo.toml, found {} — this \
         scan has stopped reading the file it is supposed to read: {names:?}",
        names.len()
    );

    for name in names {
        assert!(
            doc.contains(&name.to_lowercase()),
            "README.md's current-technology inventory does not name {name:?}, \
             which Cargo.toml declares as a dependency. That inventory claims to \
             be the complete answer to \u{201c}what third-party code is in this \
             product\u{201d}, and a crate missing from it reads as a crate that \
             is not there."
        );
    }
}

/// `README.md` still carries the two sections its role rests on.
///
/// A loose heading check, and loose on purpose — it cannot tell whether the
/// repository map is *accurate*, only whether somebody deleted it. Those are the
/// two sections that make `README.md` an entry point rather than a short
/// behaviour document, and they are the two most likely to be quietly dropped in
/// an edit, because both are long tables that a writer tidying the file would
/// find tempting.
///
/// The previously-used inventory earns its pin for a reason the repository map
/// does not: it is the only record outside git history of **why** a primitive,
/// a format version or a dependency was removed. A duress password, a destroy
/// password, an external `.counter` file, a licence system — each was taken out
/// for a reason that is still an argument against putting it back, and a reader
/// who cannot find that reason has to re-derive it or, worse, re-make the
/// decision.
#[test]
fn the_readme_keeps_its_repository_map_and_its_history() {
    let doc = read("README.md").to_lowercase();

    for (what, needles) in [
        (
            "the repository map",
            [
                "how to read this repository",
                "modules and their entry points",
            ],
        ),
        (
            "the previously-used inventory",
            ["previously used", "removed"],
        ),
    ] {
        for needle in needles {
            assert!(
                doc.contains(needle),
                "README.md no longer carries {what}: {needle:?} is missing. \
                 That section is what makes this document the entry point; \
                 without it a newcomer has nowhere to start and the reason a \
                 removed mechanism was removed lives only in git history."
            );
        }
    }
}
