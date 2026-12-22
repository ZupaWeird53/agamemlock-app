//! Writes `THIRD-PARTY-NOTICES.txt` and `assets/fonts/OFL.txt` (test-only).
//!
//! Every fact in either file is read, never typed:
//!
//! * **which crates** — `cargo tree --frozen -e normal --target <triple>` for
//!   both shipped targets, the source the README licence table uses; the union,
//!   less procedural macros themselves (they run inside the compiler and are in
//!   neither binary) and this package itself. A procedural macro's own
//!   dependencies — `syn`, `quote`, `proc-macro2` and the like — are **kept**:
//!   `cargo tree -e normal` lists them as ordinary dependencies, so the notices
//!   say "built from", not "compiled into", and listing a crate that only helps
//!   build the program costs nothing a notice is for;
//! * **each crate's licence and authors** — the `license` and `authors` fields
//!   of its own `Cargo.toml` in `vendor/`;
//! * **copyright lines and licence texts** — the licence files at the root of
//!   the crate's directory in `vendor/` (`LICENSE*`, `LICENCE*`, `COPYING*`,
//!   `NOTICE*`, `UNLICENSE*`, `COPYRIGHT*`). The copyright lines are taken out of
//!   each text and listed with the component; the rest of the text is listed
//!   once, under every component that uses it;
//! * **fonts** — the name table of each font file (copyright, trademark,
//!   version) and the licence file beside it.
//!
//! Two things a file cannot state are written here, each with its source: the
//! licence file of each font ([`FONTS`]) and IBM's Reserved Font Name "Plex",
//! which IBM's own licence file declares and the font files do not carry.
//!
//! A crate that ships no licence file of its own is given the most widely used
//! text in `vendor/` for each identifier its `license` field names (the GPL
//! alternative excepted: no crate is used under it).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

/// The generated notices, relative to the repository root.
pub(super) const NOTICES_PATH: &str = "THIRD-PARTY-NOTICES.txt";
/// The generated OFL file beside the bundled fonts.
pub(super) const OFL_PATH: &str = "assets/fonts/OFL.txt";

/// The two shipped targets.
const TARGETS: [&str; 2] = ["x86_64-pc-windows-msvc", "aarch64-pc-windows-msvc"];

/// Where the fonts egui bundles live inside their crate's directory.
const DEFAULT_FONTS_CRATE: &str = "epaint_default_fonts";

/// Every font compiled into the binary: `(file, licence file, Reserved Font
/// Name)`. A file under `assets/fonts/` names its licence file in the egui
/// font crate's `fonts/` folder, which carries the one OFL text in `vendor/`.
///
/// `generate::tests::the_font_table_names_every_font_in_the_binary` holds this
/// list to the font files on disk in both directions, so a font added or
/// removed fails until it is entered here and the notices are regenerated.
///
/// "Plex" is the Reserved Font Name IBM declares in the licence file of the
/// IBM Plex family (`LICENSE.txt` in IBM's `plex` repository: "Copyright © 2017
/// IBM Corp. with Reserved Font Name "Plex""). AgamemLock Sans JP is a subset
/// of IBM Plex Sans JP, renamed for exactly that reason (`app.rs`,
/// `build_font_definitions`).
const FONTS: [(&str, &str, Option<&str>); 9] = [
    (
        "assets/fonts/AgamemLockSansJP-Medium.ttf",
        "OFL.txt",
        Some("Plex"),
    ),
    (
        "assets/fonts/AgamemLockSansJP-Regular.ttf",
        "OFL.txt",
        Some("Plex"),
    ),
    (
        "assets/fonts/IBMPlexMono-Regular.ttf",
        "OFL.txt",
        Some("Plex"),
    ),
    (
        "assets/fonts/IBMPlexSans-Medium.ttf",
        "OFL.txt",
        Some("Plex"),
    ),
    (
        "assets/fonts/IBMPlexSans-Regular.ttf",
        "OFL.txt",
        Some("Plex"),
    ),
    ("fonts/Hack-Regular.ttf", "Hack-Regular.txt", None),
    ("fonts/NotoEmoji-Regular.ttf", "OFL.txt", None),
    ("fonts/Ubuntu-Light.ttf", "UFL.txt", None),
    (
        "fonts/emoji-icon-font.ttf",
        "emoji-icon-font-mit-license.txt",
        None,
    ),
];

/// The repository root.
fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// One crate: name and version.
type Crate = (String, String);

/// Every crate either shipped binary is built from, sorted — see the module
/// doc for the procedural macros' own dependencies.
pub(super) fn shipped_crates() -> Vec<Crate> {
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let mut set = BTreeSet::new();
    for target in TARGETS {
        // `--color never`, because CI sets `CARGO_TERM_COLOR=always` for the
        // whole job and `cargo tree` honours it on a pipe: the crate names came
        // back wrapped in escape codes, every line parsed differently, and the
        // committed notices failed to match on both CI runners while matching
        // everywhere the variable is unset.
        let out = Command::new(&cargo)
            .current_dir(root())
            .args([
                "tree", "--frozen", "-e", "normal", "--target", target, "--prefix", "none",
                "--color", "never",
            ])
            .output()
            .expect("cargo tree could not be run");
        assert!(
            out.status.success(),
            "cargo tree failed for {target}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        for line in String::from_utf8_lossy(&out.stdout).lines() {
            let line = line.trim().trim_end_matches(" (*)");
            if line.is_empty() || line.ends_with("(proc-macro)") {
                continue;
            }
            let mut words = line.split_whitespace();
            let (Some(name), Some(version)) = (words.next(), words.next()) else {
                continue;
            };
            if name == env!("CARGO_PKG_NAME") {
                continue;
            }
            let version = version.strip_prefix('v').unwrap_or(version);
            set.insert((name.to_owned(), version.to_owned()));
        }
    }
    set.into_iter().collect()
}

/// A crate's directory in `vendor/`.
fn vendor_dir(krate: &Crate) -> PathBuf {
    root()
        .join("vendor")
        .join(format!("{}-{}", krate.0, krate.1))
}

/// Reads a text file as UTF-8 (lossily), with LF line endings.
fn read_text(path: &Path) -> String {
    let bytes = std::fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    String::from_utf8_lossy(&bytes).replace("\r\n", "\n")
}

/// The `[package]` table of a vendored `Cargo.toml`: `(license, authors)`.
fn package_fields(manifest: &str) -> (String, Vec<String>) {
    let mut in_package = false;
    let mut license = String::new();
    let mut authors = Vec::new();
    let mut in_authors = false;
    for line in manifest.lines() {
        let t = line.trim();
        if t.starts_with('[') && !in_authors {
            in_package = t == "[package]";
            continue;
        }
        if !in_package {
            continue;
        }
        if in_authors {
            if t.starts_with(']') {
                in_authors = false;
            } else {
                authors.extend(quoted(t));
            }
            continue;
        }
        if let Some(v) = t.strip_prefix("license = ") {
            license = quoted(v).into_iter().next().unwrap_or_default();
        } else if let Some(v) = t.strip_prefix("authors = ") {
            authors.extend(quoted(v));
            in_authors = !v.contains(']');
        }
    }
    (license, authors)
}

/// The double-quoted strings on one line of TOML.
fn quoted(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = line;
    while let Some(open) = rest.find('"') {
        rest = &rest[open + 1..];
        let Some(close) = rest.find('"') else { break };
        out.push(rest[..close].to_owned());
        rest = &rest[close + 1..];
    }
    out
}

/// Whether a file name at a crate's root is a licence or notice file.
fn is_licence_file(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    ["licen", "copying", "notice", "unlicense", "copyright"]
        .iter()
        .any(|p| lower.starts_with(p))
}

/// The licence files at a crate's root, sorted by name.
fn licence_files(dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(is_licence_file)
        })
        .collect();
    files.sort();
    files
}

/// Whether `line` is a copyright statement: it starts with `Copyright` (with a
/// capital, or all capitals) followed by `(c)`, `©`, a year or a name — not a
/// licence's own prose about "copyright notices" or "the copyright holder", and
/// not a template's `Copyright [yyyy] [name of copyright owner]`.
fn is_copyright_line(line: &str) -> bool {
    let t = line
        .trim_start()
        .trim_start_matches(['#', '*', '/', ';'])
        .trim_start();
    let Some(rest) = t
        .strip_prefix("Copyright")
        .or_else(|| t.strip_prefix("COPYRIGHT"))
    else {
        return t.starts_with('\u{00A9}');
    };
    if rest.chars().next().is_some_and(char::is_alphanumeric) {
        // "Copyrights", "COPYRIGHTED".
        return false;
    }
    let next = rest
        .trim_start_matches([':', ' ', '\t'])
        .split_whitespace()
        .next()
        .unwrap_or("");
    if next.is_empty() {
        return false;
    }
    let lower = next.to_lowercase();
    let prose = [
        "notice",
        "holder",
        "owner",
        "law",
        "licen",
        "and",
        "statement",
        "protection",
    ];
    if prose.iter().any(|p| lower.starts_with(p)) {
        return false;
    }
    let template = ["[yyyy]", "{yyyy}", "<year>", "[year]", "<copyright"];
    if template.iter().any(|p| t.to_lowercase().contains(p)) {
        return false;
    }
    let first = next.chars().next().unwrap_or(' ');
    next.starts_with("(c)")
        || next.starts_with("(C)")
        || first == '\u{00A9}'
        || first.is_ascii_digit()
        || first.is_uppercase()
}

/// A licence file split into its copyright lines and the rest of its text.
fn split_copyright(text: &str) -> (Vec<String>, String) {
    let mut copyright = Vec::new();
    let mut body = Vec::new();
    for line in text.lines() {
        if is_copyright_line(line) {
            copyright.push(line.trim().to_owned());
        } else {
            body.push(line.trim_end());
        }
    }
    // No runs of blank lines where a copyright line was, and none at the ends.
    let mut out: Vec<&str> = Vec::new();
    for line in body {
        if line.is_empty() && out.last().is_none_or(|l| l.is_empty()) {
            continue;
        }
        out.push(line);
    }
    while out.last().is_some_and(|l| l.is_empty()) {
        out.pop();
    }
    (copyright, out.join("\n"))
}

/// The key two licence texts are identical under: their words, in order.
fn text_key(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The licence a text is, for the crates that ship no file of their own.
/// `None` for a text that is not one of these (a notice, a dual-licence
/// summary, a licence no file-less crate names).
fn classify(text: &str) -> Option<&'static str> {
    let lines = text.lines().count();
    if text.contains("TERMS AND CONDITIONS FOR USE, REPRODUCTION, AND DISTRIBUTION")
        && text.contains("Apache License")
    {
        Some("Apache-2.0")
    } else if text.contains("Boost Software License - Version 1.0") {
        Some("BSL-1.0")
    } else if text.contains("Permission is hereby granted, free of charge")
        && !text.contains("Bitstream")
        && lines < 30
    {
        Some("MIT")
    } else if text.contains("UNICODE LICENSE V3") {
        Some("Unicode-3.0")
    } else if text.contains("SIL OPEN FONT LICENSE Version 1.1") {
        Some("OFL-1.1")
    } else if text.contains("UBUNTU FONT LICENCE Version 1.0") {
        Some("Ubuntu-font-1.0")
    } else {
        None
    }
}

/// The SPDX identifiers a `license` expression names.
fn identifiers(expression: &str) -> Vec<String> {
    expression
        .replace(['(', ')', '/'], " ")
        .split_whitespace()
        .filter(|w| !matches!(*w, "OR" | "AND" | "WITH"))
        .map(str::to_owned)
        .collect()
}

/// One entry of the notices: a crate or a font.
struct Component {
    /// The heading line.
    heading: String,
    /// `Licence: …` and any other fact lines.
    facts: Vec<String>,
    /// Copyright lines, deduplicated, in the order found.
    copyright: Vec<String>,
    /// Keys of the licence texts it uses, in order.
    texts: Vec<String>,
    /// A note, if any (a file-less crate, an alternative not elected).
    notes: Vec<String>,
}

/// The licence texts, by key: the text itself, and its first source file.
#[derive(Default)]
struct Texts {
    by_key: BTreeMap<String, (String, String)>,
}

impl Texts {
    /// Records a text from `source`; returns its key.
    fn add(&mut self, text: String, source: &str) -> String {
        let key = text_key(&text);
        self.by_key
            .entry(key.clone())
            .or_insert_with(|| (text, source.to_owned()));
        key
    }
}

/// A font's name table: copyright (0), full name (4), version (5), trademark (7).
struct FontNames {
    copyright: String,
    full_name: String,
    version: String,
    trademark: String,
}

/// Reads the name table of a TrueType/OpenType file: the Windows English
/// record of each name ID, or the Macintosh Roman one if there is none.
fn font_names(bytes: &[u8]) -> FontNames {
    let u16_at = |at: usize| u16::from_be_bytes([bytes[at], bytes[at + 1]]);
    let u32_at =
        |at: usize| u32::from_be_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]);
    let tables = usize::from(u16_at(4));
    let name = (0..tables)
        .map(|i| 12 + 16 * i)
        .find(|at| &bytes[*at..*at + 4] == b"name")
        .map(|at| u32_at(at + 8) as usize)
        .expect("the font has a name table");
    let count = usize::from(u16_at(name + 2));
    let strings = name + usize::from(u16_at(name + 4));
    let mut windows: BTreeMap<u16, String> = BTreeMap::new();
    let mut mac: BTreeMap<u16, String> = BTreeMap::new();
    for i in 0..count {
        let at = name + 6 + 12 * i;
        let (platform, language, id) = (u16_at(at), u16_at(at + 4), u16_at(at + 6));
        let len = usize::from(u16_at(at + 8));
        let off = strings + usize::from(u16_at(at + 10));
        let raw = &bytes[off..off + len];
        if platform == 3 && language == 0x409 {
            let units: Vec<u16> = raw
                .chunks_exact(2)
                .map(|c| u16::from_be_bytes([c[0], c[1]]))
                .collect();
            windows.insert(id, String::from_utf16_lossy(&units));
        } else if platform == 1 && language == 0 {
            mac.insert(id, raw.iter().map(|b| char::from(*b)).collect());
        }
    }
    let get = |id: u16| {
        windows
            .get(&id)
            .or_else(|| mac.get(&id))
            .cloned()
            .unwrap_or_default()
            .trim()
            .to_owned()
    };
    FontNames {
        copyright: get(0),
        full_name: get(4),
        version: get(5),
        trademark: get(7),
    }
}

/// The path of a font in [`FONTS`], resolved: `assets/…` from the root,
/// `fonts/…` inside the egui font crate.
fn font_path(rel: &str, crates: &[Crate]) -> PathBuf {
    if rel.starts_with("assets/") {
        root().join(rel)
    } else {
        vendor_dir(default_fonts_crate(crates)).join(rel)
    }
}

/// The egui font crate in the shipped set.
fn default_fonts_crate(crates: &[Crate]) -> &Crate {
    crates
        .iter()
        .find(|c| c.0 == DEFAULT_FONTS_CRATE)
        .expect("epaint_default_fonts is compiled in")
}

/// Pushes `line` unless it is already there.
fn push_unique(list: &mut Vec<String>, line: String) {
    if !line.is_empty() && !list.contains(&line) {
        list.push(line);
    }
}

/// A crate's facts as read from its own files, before file-less crates are
/// given a text.
struct Raw {
    krate: Crate,
    license: String,
    authors: Vec<String>,
    copyright: Vec<String>,
    texts: Vec<String>,
    notes: Vec<String>,
}

/// The Rust standard library, which every Rust program carries and no
/// `cargo tree` names (`LIC-04`).
///
/// Its version is the pinned compiler's, so a new toolchain without a
/// regeneration fails the suite like a changed crate does. The copyright lines
/// are those of `COPYRIGHT-library.html`, which comes with the toolchain, for
/// the parts a Windows build contains; `compiler_builtins` is under
/// `Apache-2.0 WITH LLVM-exception`, which asks for no notice in object code.
fn standard_library(text_of: impl Fn(&str) -> String) -> Component {
    let toolchain = read_text(&root().join("rust-toolchain.toml"));
    let version = toolchain
        .lines()
        .find_map(|l| l.strip_prefix("channel = \""))
        .and_then(|rest| rest.strip_suffix('"'))
        .expect("rust-toolchain.toml names a channel");
    Component {
        heading: format!("The Rust standard library {version}"),
        facts: vec!["Licence: (MIT OR Apache-2.0) AND Unicode-3.0".to_owned()],
        copyright: [
            "Copyright (c) The Rust Project Developers (see https://thanks.rust-lang.org)",
            "Copyright (c) 2014 Alex Crichton (library/backtrace, cfg-if, rustc-demangle)",
            "Copyright (c) 2016 Amanieu d'Antras (hashbrown)",
            "Copyright (c) 2019 The Crossbeam Project Developers (library/std/src/sync/mpmc)",
            "Copyright (c) 1991-2024 Unicode, Inc. (library/core/src/unicode/unicode_data.rs)",
        ]
        .map(str::to_owned)
        .to_vec(),
        texts: ["MIT", "Apache-2.0", "Unicode-3.0"].map(text_of).to_vec(),
        notes: Vec::new(),
    }
}

/// The two generated files: `(THIRD-PARTY-NOTICES.txt, assets/fonts/OFL.txt)`.
#[allow(clippy::too_many_lines)] // one document, written top to bottom
pub(super) fn generate() -> (String, String) {
    let crates = shipped_crates();
    let fonts_dir = vendor_dir(default_fonts_crate(&crates)).join("fonts");
    let mut texts = Texts::default();
    // How many components use each text: the most used of a kind is the one
    // a file-less crate is given.
    let mut uses: BTreeMap<String, usize> = BTreeMap::new();

    // ── Fonts ──
    let mut fonts = Vec::new();
    for (rel, licence_file, reserved) in FONTS {
        let path = font_path(rel, &crates);
        let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let names = font_names(&bytes);
        let licence_path = fonts_dir.join(licence_file);
        let (copyright_in_file, body) = split_copyright(&read_text(&licence_path));
        let source = format!(
            "vendor/{}-{}/fonts/{licence_file}",
            DEFAULT_FONTS_CRATE,
            default_fonts_crate(&crates).1
        );
        let key = texts.add(body, &source);
        *uses.entry(key.clone()).or_default() += 1;
        let file = rel.rsplit('/').next().unwrap_or(rel);
        let mut copyright = Vec::new();
        if names.copyright.is_empty() {
            copyright.push("(the font file states no copyright line)".to_owned());
        } else {
            push_unique(&mut copyright, names.copyright.clone());
        }
        for line in copyright_in_file {
            push_unique(&mut copyright, line);
        }
        let mut facts = vec![
            format!("File: {file}"),
            format!("Version: {}", names.version),
        ];
        if let Some(rfn) = reserved {
            facts.push(format!(
                "Reserved Font Name: \"{rfn}\" (declared by IBM Corp. for IBM Plex)"
            ));
        }
        if !names.trademark.is_empty() {
            facts.push(format!("Trademark: {}", names.trademark));
        }
        fonts.push((
            rel,
            names.copyright.clone(),
            reserved,
            Component {
                heading: names.full_name,
                facts,
                copyright,
                texts: vec![key],
                notes: Vec::new(),
            },
        ));
    }

    // ── Crates, first pass: their own files ──
    let mut raws = Vec::new();
    for krate in &crates {
        let dir = vendor_dir(krate);
        let (license, authors) = package_fields(&read_text(&dir.join("Cargo.toml")));
        let mut raw = Raw {
            krate: krate.clone(),
            license,
            authors,
            copyright: Vec::new(),
            texts: Vec::new(),
            notes: Vec::new(),
        };
        for file in licence_files(&dir) {
            let name = file.file_name().and_then(|n| n.to_str()).unwrap_or("");
            let (copyright, body) = split_copyright(&read_text(&file));
            if body.contains("GNU GENERAL PUBLIC LICENSE") {
                raw.notes.push(format!(
                    "{name} (GPL-2.0) is not reproduced: the crate is offered under \
                     {} and is used under Apache-2.0.",
                    raw.license
                ));
                continue;
            }
            for line in copyright {
                push_unique(&mut raw.copyright, line);
            }
            if !body.trim().is_empty() {
                let source = format!("vendor/{}-{}/{name}", krate.0, krate.1);
                let key = texts.add(body, &source);
                *uses.entry(key.clone()).or_default() += 1;
                if !raw.texts.contains(&key) {
                    raw.texts.push(key);
                }
            }
        }
        raws.push(raw);
    }

    // The most used text of each kind, for the crates that ship none.
    let mut canonical: BTreeMap<&'static str, (usize, String)> = BTreeMap::new();
    for (key, (text, _)) in &texts.by_key {
        if let Some(kind) = classify(text) {
            let n = uses.get(key).copied().unwrap_or(0);
            let slot = canonical.entry(kind).or_insert((0, String::new()));
            if n > slot.0 {
                *slot = (n, key.clone());
            }
        }
    }

    // ── Crates, second pass ──
    let mut components = Vec::new();
    for mut raw in raws {
        if raw.texts.is_empty() {
            for id in identifiers(&raw.license) {
                if id.starts_with("GPL") {
                    continue;
                }
                let (_, key) = canonical
                    .get(id.as_str())
                    .unwrap_or_else(|| panic!("no licence text in vendor/ for {id}"));
                if !raw.texts.contains(key) {
                    raw.texts.push(key.clone());
                }
            }
            raw.notes.push(
                "The crate ships no licence file; the standard text of each licence its \
                 Cargo.toml names is given."
                    .to_owned(),
            );
        }
        if raw.copyright.is_empty() {
            raw.copyright.push(if raw.authors.is_empty() {
                "(no copyright line in the crate's files)".to_owned()
            } else {
                format!(
                    "(no copyright line in the crate's files; authors per its Cargo.toml: {})",
                    raw.authors.join(", ")
                )
            });
        }
        components.push(Component {
            heading: format!("{} {}", raw.krate.0, raw.krate.1),
            facts: vec![format!("Licence: {}", raw.license)],
            copyright: raw.copyright,
            texts: raw.texts,
            notes: raw.notes,
        });
    }

    let std_lib = standard_library(|id| canonical[id].1.clone());

    // Number the texts in order of first use: fonts, then crates, then the
    // standard library, all of whose texts a crate has used by then.
    let mut numbers: BTreeMap<String, usize> = BTreeMap::new();
    let mut order: Vec<String> = Vec::new();
    let all = || {
        fonts
            .iter()
            .map(|f| &f.3)
            .chain(components.iter())
            .chain(std::iter::once(&std_lib))
    };
    for c in all() {
        for key in &c.texts {
            if !numbers.contains_key(key) {
                order.push(key.clone());
                numbers.insert(key.clone(), order.len());
            }
        }
    }
    let mut used_by: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for c in all() {
        let short = c
            .facts
            .iter()
            .find_map(|f| f.strip_prefix("File: "))
            .map_or_else(|| c.heading.clone(), str::to_owned);
        for key in &c.texts {
            used_by.entry(key.clone()).or_default().push(short.clone());
        }
    }

    let rule = "=".repeat(68);
    let thin = "-".repeat(68);
    let mut out = String::new();
    let mut line = |s: &str| {
        out.push_str(s);
        out.push('\n');
    };
    line("AgamemLock \u{2014} third-party notices");
    line(&rule);
    line("");
    line("AgamemLock is free software by Roman Ivat, licensed under the GNU");
    line("General Public License, version 3 only (GPL-3.0-only), with the");
    line("additional terms in its COPYRIGHT file; part 4 gives both in full.");
    line("It is built with the third-party components below, each under its");
    line("own licence, and every one of them permits that use.");
    line("");
    line(&format!(
        "Part 1 lists the {} fonts in the program, part 2 the {} Rust crates",
        fonts.len(),
        components.len()
    ));
    line("it is built from, each with its version, licence and copyright lines");
    line("(all but a few are compiled into it; those few generate code while it");
    line("is compiled) and the Rust standard library, which every Rust program");
    line("contains.");
    line(&format!(
        "Part 3 gives the full text of each of the {} licence texts, once, with",
        order.len()
    ));
    line("every component that uses it. Part 4 is AgamemLock's own licence.");
    line("");
    line("This file is generated from Cargo.lock, the vendored sources and the");
    line("font files; it is not edited by hand.");
    line("");
    line("");
    line("PART 1. FONTS");
    line(&rule);
    for (_, _, _, c) in &fonts {
        write_component(&mut line, c, &numbers, &thin);
    }
    line("");
    line("PART 2. RUST CRATES");
    line(&rule);
    for c in components.iter().chain(std::iter::once(&std_lib)) {
        write_component(&mut line, c, &numbers, &thin);
    }
    line("");
    line("PART 3. LICENCE TEXTS");
    line(&rule);
    for key in &order {
        let (text, source) = &texts.by_key[key];
        line("");
        line(&thin);
        line(&format!("[T{}] from {source}", numbers[key]));
        line(&format!("Used by: {}", used_by[key].join(", ")));
        line(&thin);
        line("");
        for l in text.lines() {
            line(l);
        }
    }
    line("");
    line("PART 4. AGAMEMLOCK'S OWN LICENCE");
    line(&rule);
    line("");
    for l in read_text(&root().join("COPYRIGHT")).lines() {
        line(l.trim_end());
    }
    line("");
    line(&thin);
    line("");
    for l in read_text(&root().join("LICENSE")).lines() {
        line(l.trim_end());
    }
    let notices = out;

    // ── assets/fonts/OFL.txt ──
    let mut ofl = String::new();
    let mut put = |s: &str| {
        ofl.push_str(s);
        ofl.push('\n');
    };
    put("The fonts in this folder are licensed under the SIL Open Font License,");
    put("Version 1.1, whose full text follows.");
    put("");
    for (rel, copyright, reserved, c) in fonts.iter().filter(|f| f.0.starts_with("assets/")) {
        let file = rel.rsplit('/').next().unwrap_or(rel);
        put(&format!("{file} \u{2014} {}", c.heading));
        put(&format!("  {copyright}"));
        if let Some(rfn) = reserved {
            put(&format!("  with Reserved Font Name \"{rfn}\"."));
        }
    }
    put("");
    put("AgamemLock Sans JP is a subset of IBM Plex Sans JP, a Modified Version");
    put("under the licence below. It carries a different name because \"Plex\"");
    put("is a Reserved Font Name.");
    put("");
    put(&thin);
    put("");
    let ofl_source = read_text(&fonts_dir.join("OFL.txt"));
    for l in ofl_source.lines() {
        put(l.trim_end());
    }

    (notices, ofl)
}

/// Writes one component's entry.
fn write_component(
    line: &mut impl FnMut(&str),
    c: &Component,
    numbers: &BTreeMap<String, usize>,
    thin: &str,
) {
    line("");
    line(&c.heading);
    line(&thin[..c.heading.chars().count().min(thin.len())]);
    for f in &c.facts {
        line(&format!("  {f}"));
    }
    let refs: Vec<String> = c
        .texts
        .iter()
        .map(|k| format!("[T{}]", numbers[k]))
        .collect();
    line(&format!("  Licence text: {}", refs.join(" ")));
    for cl in &c.copyright {
        line(&format!("  {cl}"));
    }
    for n in &c.notes {
        line(&format!("  Note: {n}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The committed notices and OFL file are exactly what the generator writes
    /// now. A change to `Cargo.lock`, to `vendor/` or to the font set that is
    /// not followed by a regeneration fails here, naming the command.
    #[test]
    fn the_committed_notices_are_what_the_generator_writes() {
        let (notices, ofl) = generate();
        for (rel, generated) in [(NOTICES_PATH, &notices), (OFL_PATH, &ofl)] {
            let committed = read_text(&root().join(rel));
            assert!(
                committed == *generated,
                "{rel} is not what the generator writes from the current Cargo.lock, \
                 vendor/ and font set. Regenerate it:\n  cargo test --frozen --bin \
                 agamemlock -- --ignored regenerate_third_party_notices"
            );
        }
    }

    /// Writes both files. Run after any change to `Cargo.lock`, `vendor/` or
    /// the fonts; README.md, "Third-party licences", names the command.
    #[test]
    #[ignore = "writes THIRD-PARTY-NOTICES.txt and assets/fonts/OFL.txt"]
    fn regenerate_third_party_notices() {
        let (notices, ofl) = generate();
        std::fs::write(root().join(NOTICES_PATH), notices).expect("write the notices");
        std::fs::write(root().join(OFL_PATH), ofl).expect("write the OFL file");
    }

    /// The font table names every font file compiled in — every `.ttf` under
    /// `assets/fonts/` and in the egui font crate — and nothing else.
    #[test]
    fn the_font_table_names_every_font_in_the_binary() {
        let crates = shipped_crates();
        let mut on_disk = Vec::new();
        for (dir, prefix) in [
            (root().join("assets/fonts"), "assets/fonts/"),
            (
                vendor_dir(default_fonts_crate(&crates)).join("fonts"),
                "fonts/",
            ),
        ] {
            for entry in std::fs::read_dir(&dir).expect("font folder").flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                if std::path::Path::new(&name)
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("ttf") || e.eq_ignore_ascii_case("otf"))
                {
                    on_disk.push(format!("{prefix}{name}"));
                }
            }
        }
        on_disk.sort();
        let mut table: Vec<String> = FONTS.iter().map(|f| f.0.to_owned()).collect();
        table.sort();
        assert_eq!(
            table, on_disk,
            "the fonts in the binary changed; enter them in FONTS and regenerate the notices"
        );
        // Every font the application registers is one of them.
        let app = std::fs::read_to_string(root().join("src/app.rs")).expect("app.rs");
        for line in app.lines() {
            if let Some(at) = line.find("assets/fonts/") {
                let file = line[at..].split('"').next().unwrap_or("");
                assert!(
                    table.iter().any(|t| t == file),
                    "app.rs compiles in {file}, which the notices do not cover"
                );
            }
        }
    }

    /// How many crates the notices cover is the generator's output and is not
    /// asserted; what is asserted is that every crate in it has a vendored
    /// directory, a licence and at least one text.
    #[test]
    fn every_crate_has_a_licence_and_a_text() {
        let (notices, _) = generate();
        let crates = shipped_crates();
        assert!(crates.len() > 100, "only {} crates", crates.len());
        for (name, version) in &crates {
            let heading = format!("\n{name} {version}\n");
            let at = notices
                .find(&heading)
                .unwrap_or_else(|| panic!("{name} {version} is not in the notices"));
            let entry = &notices[at + heading.len()..];
            let entry = &entry[..entry.find("\n\n").unwrap_or(entry.len())];
            assert!(entry.contains("Licence: "), "{name}: {entry}");
            assert!(entry.contains("Licence text: [T"), "{name}: {entry}");
        }
        // No procedural macro and not this package.
        assert!(!notices.contains("\nserde_derive "));
        assert!(!notices.contains(concat!("\n", env!("CARGO_PKG_NAME"), " ")));
    }

    /// The copyright scanner takes statements and leaves licence prose.
    #[test]
    fn the_copyright_scanner_takes_statements_only() {
        for yes in [
            "Copyright (c) 2014 The Rust Project Developers",
            "Copyright 2018 IBM Corp. All rights reserved.",
            "Copyright \u{00A9} 1991-2024 Unicode, Inc.",
            "  Copyright (C) 2016 Someone",
            "COPYRIGHT (c) 2020 Someone",
            "Copyright: 2019 Someone",
            "Copyright The Rand Project Developers",
        ] {
            assert!(is_copyright_line(yes), "{yes}");
        }
        for no in [
            "      copyright notice that is included in or attached to the work",
            "      copyright, patent, trademark, and attribution notices from the Source",
            "   Copyright [yyyy] [name of copyright owner]",
            "COPYRIGHT AND PERMISSION NOTICE",
            "Copyright Holder(s) under this licence",
            "Copyrights in the Rand project are retained by their contributors.",
            "The above copyright notice and this permission notice shall be included",
            "Copyright (c) <year> <copyright holders>",
        ] {
            assert!(!is_copyright_line(no), "{no}");
        }
    }
}
