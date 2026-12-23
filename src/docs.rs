//! Invariants of the documents a release ships with.
//!
//! This module contains no production code and is compiled only under `cfg(test)`.
//!
//! Documentation fails differently from code. It does not stop compiling, no test
//! goes red, and nobody finds out until a reader acts on something that stopped
//! being true — which for a security product means acting on a protection that is
//! not there. Nothing here can tell whether a sentence is correct; what these
//! tests catch is a number that no longer matches its constant, a link that
//! leads nowhere, and a text that belongs somewhere else.
//!
//! Two documents stand in the root, and both are written for a user:
//!
//! * `README.md` is the entry point: what the program is, where the official
//!   build comes from, how to build it, whom to write to, and the licence.
//! * `ARCHITECTURE.md` says, in short, how the notes are protected, what the
//!   limits are and what the program does not protect against.
//!
//! The detailed design document, which comments in the sources mention by that
//! name, is not part of this repository. The sources and their tests are the
//! full description of what the program does.

use std::path::PathBuf;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn read(rel: &str) -> String {
    let path = repo_root().join(rel);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("cannot read {rel}: {e}"))
}

/// `text` with every run of whitespace as one space, so that a needle of
/// several words matches through a line break of either kind.
fn flat(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// `text` cut into blank-line-separated paragraphs, each on one line.
///
/// Read with [`str::lines`], because a Windows checkout has `\r\n` throughout
/// and `split("\n\n")` finds nothing there: it yields the whole input as one
/// piece, and a check of paragraphs then passes having checked none.
fn paragraphs(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut current: Vec<&str> = Vec::new();
    for line in text.lines().chain([""]) {
        if !line.trim().is_empty() {
            current.push(line.trim());
        } else if !current.is_empty() {
            out.push(current.join(" "));
            current.clear();
        }
    }
    out
}

/// The only Markdown allowed in the repository root.
const ROOT_MARKDOWN: [&str; 2] = ["ARCHITECTURE.md", "README.md"];

/// Everything written for somebody who uses the program or thinks about it.
const USER_TEXTS: [&str; 4] = [
    "ARCHITECTURE.md",
    "README.md",
    "packaging/PRIVACY.md",
    "packaging/STORE_LISTING.md",
];

/// The repository holds the Markdown it declares and nothing else, outside the
/// vendored dependencies: two documents about one subject come to contradict
/// each other, and a working paper left here by mistake is published.
#[test]
fn the_repository_holds_only_the_declared_documents() {
    fn collect(dir: &std::path::Path, rel: &str, found: &mut Vec<String>) {
        let entries = std::fs::read_dir(dir).expect("the directory is readable");
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let path = entry.path();
            let rel = if rel.is_empty() {
                name.clone()
            } else {
                format!("{rel}/{name}")
            };
            if path.is_dir() {
                if !["vendor", "target", "dist", ".git"].contains(&name.as_str()) {
                    collect(&path, &rel, found);
                }
            } else if path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("md"))
            {
                found.push(rel);
            }
        }
    }
    let mut found = Vec::new();
    collect(&repo_root(), "", &mut found);
    found.sort();
    assert_eq!(
        found, USER_TEXTS,
        "the set of Markdown files changed: declare a new one here with the \
         reason, or keep it outside this repository"
    );
    for name in ROOT_MARKDOWN {
        assert!(USER_TEXTS.contains(&name));
    }
}

/// The figures in `ARCHITECTURE.md` and `README.md` are the constants of the
/// code.
#[test]
fn the_figures_in_the_documents_are_the_ones_in_the_code() {
    use crate::notes::model as notes;
    use crate::security::{attempts, clipboard, password};

    let doc = flat(&read("ARCHITECTURE.md"));
    let kdf = crate::crypto::kdf::KdfParams::DEFAULT;
    let options = crate::ui::dialogs::AUTOLOCK_OPTIONS;
    let longest = options.iter().max().expect("there are options");
    let days = crate::backup::secure_exchange::REPLAY_WINDOW_SECS / 86_400;
    let mut needles = vec![
        format!("| Notes in a vault | {} |", notes::MAX_NOTES),
        format!(
            "| A note's title | {} characters, unique",
            notes::MAX_TITLE_LEN
        ),
        format!("| A note's text | {} characters", notes::MAX_CONTENT_LEN),
        format!("| Contacts | {} |", notes::MAX_CONTACTS),
        format!(
            "| Tags | {}, with names of up to {} characters |",
            notes::Section::ALL.len(),
            notes::MAX_SECTION_NAME_LEN
        ),
        format!(
            "**Argon2id** ({} MiB of memory, {} passes)",
            kdf.m_cost / 1024,
            kdf.t_cost
        ),
        format!("at least {} characters with", password::MIN_PASSWORD_LEN),
        format!(
            "at least {} characters of any kind",
            password::MIN_LONG_PASSWORD_LEN
        ),
        format!(
            "from {} seconds to {} hours",
            attempts::delay_secs(1),
            attempts::delay_secs(u32::MAX) / 3600
        ),
        format!("can be opened for {days} days**"),
        format!(
            "from {} minute to {} hours",
            options.iter().min().expect("there are options"),
            longest / 60
        ),
        format!(
            "cleared after {} seconds",
            clipboard::CLIPBOARD_CLEAR_AFTER.as_secs()
        ),
        format!("`{}`", crate::vault::storage::VAULT_FILE),
        format!("`{}`", crate::vault::storage::VAULT_TMP),
        format!("`{}…", crate::backup::restore::SAFETY_PREFIX),
        format!("`{}…", crate::vault::recovery::UNREADABLE_PREFIX),
        format!("`{}`", crate::i18n::pref::FILE),
    ];
    assert_eq!(password::MAX_RUN, 2);
    needles.push("No character may stand three times in a row".to_owned());
    for needle in needles {
        assert!(
            doc.contains(&needle),
            "ARCHITECTURE.md no longer says {needle:?}"
        );
    }

    let readme = flat(&read("README.md"));
    let needle = format!("Up to {} notes", notes::MAX_NOTES);
    assert!(
        readme.contains(&needle),
        "README.md no longer says {needle:?}"
    );
    for lang in crate::i18n::Lang::ALL {
        let name = match lang {
            crate::i18n::Lang::En => "English",
            crate::i18n::Lang::Es => "Spanish",
            crate::i18n::Lang::Uk => "Ukrainian",
            crate::i18n::Lang::De => "German",
            crate::i18n::Lang::It => "Italian",
            crate::i18n::Lang::Ja => "Japanese",
        };
        assert!(readme.contains(name), "README.md does not name {name}");
    }
}

/// What a user has to know before they rely on the program is said in both
/// documents, each time as plainly.
#[test]
fn the_documents_say_what_can_be_lost() {
    for (doc, needles) in [
        (
            "README.md",
            [
                "**If you forget the master password, nobody can recover the vault.**",
                "**Uninstalling the app deletes the vault with it.**",
                "has not undergone an independent security audit",
            ],
        ),
        (
            "ARCHITECTURE.md",
            [
                "**If you forget the master password, nobody can open the vault**",
                "**Uninstalling the app deletes its folder, the vault included.**",
                "has not undergone an independent security audit",
            ],
        ),
    ] {
        let text = flat(&read(doc));
        for needle in needles {
            assert!(text.contains(needle), "{doc} no longer says {needle:?}");
        }
    }
}

/// No text for the user promises more than the program does, names a tool that
/// is not given to users, or carries a note about running the project.
#[test]
fn the_user_texts_promise_nothing_extra_and_hold_no_working_notes() {
    for rel in USER_TEXTS {
        let text = flat(&read(rel)).to_lowercase();
        for needle in [
            // Promises nothing can keep.
            "unbreakable",
            "unhackable",
            "military",
            "100%",
            "100 %",
            "completely secure",
            "absolutely",
            "guaranteed secure",
            "screenshot-proof",
            "securely delete",
            "zero-knowledge",
            "reproducible build",
            "dead drop",
            // A tool the package does not carry.
            "agamemlock-decrypt",
            "emergency decryptor",
            // Notes about running the project.
            "for the owner",
            "owner's",
            "owner-supplied",
            "private repository",
            "release guide",
            "own work",
        ] {
            assert!(!text.contains(needle), "{rel} says {needle:?}");
        }
    }
}

/// A backup is never described as defended by its password alone.
///
/// A backup opens on any computer, so a sentence that puts it in front of
/// somebody who guesses, and names one secret where there are two, is the
/// reader's whole picture of the one file they keep elsewhere.
#[test]
fn a_backup_is_never_defended_by_a_password_alone() {
    let mut about_backups = 0;
    for rel in ROOT_MARKDOWN {
        let doc = read(rel);
        let blocks = paragraphs(&doc);
        assert!(blocks.len() > 10, "{rel} was not read as paragraphs");
        for block in blocks {
            let lower = block.to_lowercase();
            if !(lower.contains("backup") && lower.contains("password")) {
                continue;
            }
            about_backups += 1;
            // The one sentence about a forgotten master password, and the
            // sentence about the vault a restore replaced, are not about what
            // opens a backup.
            let other_subject = lower.contains("master password") || lower.contains("old password");
            assert!(
                other_subject || lower.contains("recovery code") || lower.contains("two secrets"),
                "{rel} names a backup and its password without the recovery \
                 code:\n{block}"
            );
        }
    }
    assert!(about_backups >= 2, "the scan read no paragraph on backups");
}

/// `crypto/cipher.rs` says both halves of what is true about a nonce (`M-20`).
///
/// Its module header once said that the extended nonce "eliminates
/// nonce-collision risk even if nonces were ever reused", which is false in the
/// direction a reader acts on: it licences a nonce that is not random. 192
/// random bits put an accidental collision out of reach; a (key, nonce) pair
/// used twice still costs the construction its confidentiality. The production
/// half of the file may not use that word at all, in any tense.
#[test]
fn the_nonce_claim_states_both_halves_in_cipher() {
    let cipher = read("src/crypto/cipher.rs");
    let production: Vec<&str> = cipher
        .lines()
        .take_while(|line| line.trim() != "mod tests {")
        .collect();
    assert!(
        production.len() < cipher.lines().count(),
        "src/crypto/cipher.rs has no `mod tests {{` line, so this scan cannot \
         tell its production half from its tests"
    );
    let production: String = production
        .iter()
        .map(|line| line.trim_start().trim_start_matches(['/', '!']))
        .collect::<Vec<_>>()
        .join(" ");
    let production = flat(&production).to_lowercase();
    for needle in ["statistically impossible", "reuse remains catastrophic"] {
        assert!(
            production.contains(needle),
            "src/crypto/cipher.rs no longer says {needle:?} (`M-20`)"
        );
    }
    assert!(
        !production.contains("eliminat"),
        "src/crypto/cipher.rs says again that the extended nonce eliminates a \
         risk (`M-20`): it removes the need to manage a nonce by hand, and \
         reuse is still catastrophic"
    );
}

/// Every link in the root documents to a file of this repository resolves.
#[test]
fn every_link_in_the_root_documents_resolves() {
    for doc_name in ROOT_MARKDOWN {
        let doc = read(doc_name);
        let mut links = 0;
        let mut rest = doc.as_str();
        while let Some(at) = rest.find("](") {
            rest = &rest[at + 2..];
            let Some((target, tail)) = rest.split_once(')') else {
                break;
            };
            rest = tail;
            if target.starts_with("http") || target.starts_with('#') || target.is_empty() {
                continue;
            }
            links += 1;
            let path = target.split('#').next().unwrap_or(target);
            assert!(
                repo_root().join(path).exists(),
                "{doc_name} links to {path:?}, which does not exist"
            );
        }
        assert!(links >= 2, "{doc_name}: the scan found {links} links");
    }
}

/// The Store identity in `README.md` matches `packaging/msix/AppxManifest.xml`.
///
/// Partner Center assigns the three values, and a user can compare them with an
/// installed package, so the copy in the document may not differ from the one
/// the package is built from. The listing name and the Store ID are in no file a
/// build reads; `release::only_the_readme_carries_the_store_id` keeps it so.
#[test]
fn the_readme_store_identity_matches_the_manifest() {
    fn between<'a>(haystack: &'a str, open: &str, close: &str, what: &str) -> &'a str {
        haystack
            .split_once(open)
            .and_then(|(_, rest)| rest.split_once(close))
            .map_or_else(
                || panic!("AppxManifest.xml no longer carries {what} ({open:?})"),
                |(value, _)| value,
            )
    }
    let manifest = read("packaging/msix/AppxManifest.xml");
    // From the element on: the comment above it names the attributes too.
    let identity = manifest
        .split_once("<Identity")
        .map(|(_, rest)| rest)
        .expect("the manifest has an <Identity> element");
    let readme = read("README.md");
    for (what, value) in [
        (
            "Package name",
            between(identity, "Name=\"", "\"", "Identity/@Name"),
        ),
        (
            "Publisher",
            between(identity, "Publisher=\"", "\"", "Identity/@Publisher"),
        ),
        (
            "Publisher display name",
            between(
                &manifest,
                "<PublisherDisplayName>",
                "</PublisherDisplayName>",
                "PublisherDisplayName",
            ),
        ),
    ] {
        let row = format!("| {what} | `{value}` |");
        assert!(readme.contains(&row), "README.md has no row {row:?}");
    }
}
