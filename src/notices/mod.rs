//! The third-party notices: the licence texts and copyright lines of every
//! component compiled into the shipped binaries (`LIC-01`, `LIC-02`).
//!
//! # One source
//!
//! [`TEXT`] is `THIRD-PARTY-NOTICES.txt` at the repository root, compiled in
//! with `include_str!`. The same file is copied into the MSIX package by
//! `packaging/msix/build-msix.ps1`, and the About page's **Licences** button
//! opens one continuous scroll over [`lines`], which are wrapped from [`TEXT`]
//! and from nothing else. So the packaged file and the in-app view are one file
//! read two ways and cannot differ
//! (`tests::the_lines_are_the_packaged_file_and_nothing_else`).
//!
//! # Never typed by hand
//!
//! The file, and `assets/fonts/OFL.txt`, are written by [`generate`] from
//! `cargo tree`, the `vendor/` tree and the font files themselves:
//!
//! ```text
//! cargo test --frozen --bin agamemlock -- --ignored regenerate_third_party_notices
//! ```
//!
//! `generate::tests::the_committed_notices_are_what_the_generator_writes` runs
//! the generator on every test run and compares: a change to `Cargo.lock`, to
//! `vendor/` or to the font set that is not followed by a regeneration fails
//! the suite.
//!
//! # One scroll of fixed-width lines
//!
//! The licence texts stay in their original English and are drawn in the
//! monospace face, one line of [`COLS`] characters or fewer per row, in one
//! continuous vertical scroll — the only scrolling window the interface has
//! (`ui::info_screen`, "Licences"). Each line of the file is wrapped at a
//! space to [`COLS`] (a run with no space in it is cut), so no row is wider
//! than the window body and nothing scrolls sideways. The width is fixed
//! because the window is (`main.rs`: 599 × 414, not resizable), and
//! `ui::info_screen::tests::every_licence_line_fits_the_window_width` holds
//! every row to the body.

#[cfg(test)]
mod generate;

/// `THIRD-PARTY-NOTICES.txt`, exactly as packaged.
pub(crate) const TEXT: &str = include_str!("../../THIRD-PARTY-NOTICES.txt");

/// Characters on one row of the licence view.
pub(crate) const COLS: usize = 68;

/// The rows of the licence view: every line of the file wrapped to at most
/// [`COLS`] characters, in the order of the file. Wrapped once, on first use.
pub(crate) fn lines() -> &'static [String] {
    static LINES: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    LINES.get_or_init(|| wrap_all(TEXT))
}

/// Every line of `text` wrapped to [`COLS`]; trailing blank rows dropped, so
/// the scroll ends on the last line of text.
fn wrap_all(text: &str) -> Vec<String> {
    let mut rows: Vec<String> = Vec::new();
    for line in text.lines() {
        wrap_into(line.trim_end(), &mut rows);
    }
    while rows.last().is_some_and(String::is_empty) {
        rows.pop();
    }
    rows
}

/// Wraps one line to [`COLS`] characters: at the last space that fits, or, for
/// a run with no space in it, at the limit. The indentation of the line is kept
/// on its continuation rows.
fn wrap_into(line: &str, rows: &mut Vec<String>) {
    let indent: String = line.chars().take_while(|c| *c == ' ').collect();
    // Indentation deeper than half a line would leave too little room to wrap
    // into; such a line continues at the margin instead.
    let indent = if indent.len() * 2 > COLS {
        String::new()
    } else {
        indent
    };
    let mut rest: Vec<char> = line.chars().collect();
    let mut first = true;
    loop {
        let lead = if first { 0 } else { indent.len() };
        if lead + rest.len() <= COLS {
            let mut row = if first { String::new() } else { indent.clone() };
            row.extend(rest.iter());
            rows.push(row);
            return;
        }
        let room = COLS - lead;
        // The last space inside the room that is not the line's own indentation.
        let skip = if first { indent.len() } else { 0 };
        let cut = rest[..=room]
            .iter()
            .rposition(|c| *c == ' ')
            .filter(|at| *at > skip);
        let (head, tail) = match cut {
            Some(at) => (&rest[..at], &rest[at + 1..]),
            None => (&rest[..room], &rest[room..]),
        };
        let mut row = if first { String::new() } else { indent.clone() };
        row.extend(head.iter());
        rows.push(row.trim_end().to_owned());
        let tail: Vec<char> = tail.iter().copied().skip_while(|c| *c == ' ').collect();
        if tail.is_empty() {
            return;
        }
        rest = tail;
        first = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every row is inside the width, and the view opens on text.
    #[test]
    fn every_line_is_inside_the_width() {
        assert!(!lines().is_empty());
        assert!(
            !lines()[0].trim().is_empty(),
            "the licence view opens on a blank line"
        );
        for (n, line) in lines().iter().enumerate() {
            assert!(
                line.chars().count() <= COLS,
                "row {n}: {} characters: {line:?}",
                line.chars().count()
            );
        }
    }

    /// The rows are the packaged file and nothing else: read in order, they
    /// carry exactly the file's text — every word, in the same order, nothing
    /// added — and the file compiled in is the file on disk that the MSIX
    /// build copies. Wrapping only ever breaks at a space or inside a word, so
    /// the text with its whitespace removed is the same string on both sides.
    #[test]
    fn the_lines_are_the_packaged_file_and_nothing_else() {
        let on_disk = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("THIRD-PARTY-NOTICES.txt"),
        )
        .expect("THIRD-PARTY-NOTICES.txt is readable");
        assert_eq!(
            TEXT.replace("\r\n", "\n"),
            on_disk.replace("\r\n", "\n"),
            "the compiled-in notices are not the file on disk"
        );
        let squeeze = |s: &str| s.split_whitespace().collect::<String>();
        assert_eq!(
            squeeze(&lines().join("\n")),
            squeeze(TEXT),
            "the rows do not carry exactly the packaged file's text"
        );
        // The MSIX build copies this very file into the package root.
        let build = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("packaging/msix/build-msix.ps1"),
        )
        .expect("build-msix.ps1 is readable");
        for packaged in ["THIRD-PARTY-NOTICES.txt", r"assets\fonts\OFL.txt"] {
            assert!(
                build.contains(packaged),
                "build-msix.ps1 no longer copies {packaged} into the package"
            );
        }
    }

    /// A long line wraps at a space and keeps its indentation; a run with no
    /// space is cut at the limit; nothing is lost.
    #[test]
    fn wrapping_keeps_every_character() {
        let long = format!("   {}", ["word"; 40].join(" "));
        let mut rows = Vec::new();
        wrap_into(&long, &mut rows);
        assert!(rows.len() > 1);
        for row in &rows {
            assert!(row.chars().count() <= COLS, "{row:?}");
            assert!(row.starts_with("   word"), "{row:?}");
        }
        let unbroken = "x".repeat(COLS * 2 + 5);
        let mut rows = Vec::new();
        wrap_into(&unbroken, &mut rows);
        assert_eq!(rows.len(), 3);
        assert_eq!(rows.concat(), unbroken);
        let mut rows = Vec::new();
        wrap_into("", &mut rows);
        assert_eq!(rows, vec![String::new()]);
    }

    /// CRLF and LF read the same: a Windows checkout has CRLF in the file.
    #[test]
    fn both_line_endings_wrap_the_same_rows() {
        let lf = "a\n\nb c\n";
        assert_eq!(wrap_all(lf), wrap_all(&lf.replace('\n', "\r\n")));
    }
}
