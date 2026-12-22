//! Invariants of the release pipeline, enforced by the test suite.
//!
//! This module contains no production code and is compiled only under `cfg(test)`.
//! It exists because the packaging files — the MSIX manifest, its PowerShell
//! build script and the GitHub Actions workflows — carry decisions that are as
//! load-bearing as anything in `src/`, and nothing else would notice them
//! breaking until a release was already wrong.
//!
//! The three decisions pinned here, and why each needs a test rather than a
//! comment:
//!
//! * **One source of truth for the version.** `Cargo.toml`'s `[package] version`
//!   is what `env!("CARGO_PKG_VERSION")` compiles into the binary. Every
//!   packaging step derives its version from it. The failure a hardcoded literal
//!   produces is not a build error — it is a package that builds, installs and
//!   runs while claiming a version its binary does not report, which is found out
//!   by a user comparing two numbers.
//!
//! * **No signing in CI, and the Store is the only channel.** The Microsoft
//!   Store signs every package it distributes; nothing in this repository signs
//!   anything, so no workflow has a reason to read a signing secret. The
//!   Inno Setup installer and the GPG signing of the pre-Store channel are gone
//!   (`REL-01`, 2026-12-06) and
//!   [`no_installer_or_gpg_remnant_is_referenced_anywhere`] keeps them gone.
//!
//! * **The emergency decryptor is the owner's, never a user's.** It is built
//!   by CI for the owner and uploaded as a build artefact, and it is in no
//!   package and no user-facing text (`REL-01`).
//!
//! * **The Store texts say what the code does.** The privacy text, the Store
//!   listing in every interface language, the licence statements and the
//!   translation-review files are pasted or
//!   read outside the repository, where no compiler sees them: their facts are
//!   checked against the constants they name, their fields against Partner
//!   Center's limits, and the review files against the catalogues they
//!   reproduce (`REL-03`, `REL-05`, `I18N-02`).
//!
//! * **Nothing networks.** The manifest declares `runFullTrust` alone,
//!   `Cargo.lock` holds no networking crate beyond a documented allow-list, and
//!   no application source calls a socket or HTTP API (`TST-01`).
//!
//! * **Nothing from the test harness reaches a release build.** The adversarial
//!   harness of stress runs 01 and 02 put test-only doors into production files —
//!   a decoder that skips the throttle, a vault-directory override, a derivation
//!   counter, a global allocator. Every one was argued safe at the time, and the
//!   argument was always the same word: `#[cfg(test)]`. That argument is correct
//!   and it is also unaudited, because nothing failed when a door was added
//!   without it. The scanners in the last section of this file are that audit,
//!   run on every commit: see [`TEST_ONLY_DOORS`], [`TEST_ONLY_FILES`] and
//!   [`HARNESS_NEEDLES`].
//!
//! Each test reads the real file from `CARGO_MANIFEST_DIR` rather than
//! `include_str!`, so a file deleted or renamed fails loudly instead of failing
//! to compile in a way someone might fix by deleting the test.

use std::path::{Path, PathBuf};

/// The repository root.
fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// Reads a repository file, failing with its path.
fn read(rel: &str) -> String {
    let path = repo_root().join(rel);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("cannot read {rel}: {e}"))
}

/// Every packaging file that could carry a version literal.
///
/// Six until `REL-01` (2026-12-06) removed the Inno Setup script and its two
/// PowerShell companions with the installer channel; these are every packaging
/// file there is.
const PACKAGING_FILES: [&str; 4] = [
    "packaging/msix/AppxManifest.xml",
    "packaging/msix/build-msix.ps1",
    "packaging/check-runtime.ps1",
    ".github/workflows/release.yml",
];

/// `true` if `path` exists in the repository.
fn exists(rel: &str) -> bool {
    Path::new(&repo_root().join(rel)).exists()
}

/// No packaging file carries the crate version as a literal.
///
/// This is the whole "one source of truth" claim, stated as the only thing that
/// can actually be checked: the number in `Cargo.toml` must appear in no other
/// packaging file. A second copy is not wrong on the day it is written — it is
/// wrong on the day the version is bumped and one of the copies is missed, and
/// by then it is a package whose identity and file name disagree with the
/// binary inside it.
///
/// It catches the realistic mistake, which is pasting *today's* version into a
/// script while bumping it. It cannot catch someone hardcoding a version that
/// was never current — but the tag check in the release workflow and its
/// binary cross-check both would.
#[test]
fn no_packaging_file_hardcodes_the_version() {
    let version = env!("CARGO_PKG_VERSION");
    for rel in PACKAGING_FILES {
        let source = read(rel);
        for (i, line) in source.lines().enumerate() {
            assert!(
                !line.contains(version),
                "{rel}:{} hardcodes the version {version:?}. Cargo.toml is the \
                 one source of truth; derive it instead (Get-CrateVersion in the \
                 PowerShell script, __VERSION__ for the MSIX manifest).\n  {line}",
                i + 1
            );
        }
    }
}

/// Every file extension the packaging declares is one the application actually
/// accepts, and the other way round.
///
/// `P-05`. Two places have to agree and nothing made them: `src/main.rs`
/// filters `argv[1]` to one extension, while the MSIX manifest declares its
/// own list. They had drifted — `.agamemlock` and `.zeldasec` were declared in
/// the manifests and filtered out in `main.rs`, so Windows showed the user that
/// those files open with AgamemLock and double-clicking one did **nothing at
/// all**: no window, no message, no dialog. (The Inno Setup script, which was
/// the third place, went with the installer channel: `REL-01`.)
///
/// **Both directions, and the second is the one that will fail next.** A
/// declaration with nothing behind it is what the finding was; an extension the
/// application accepts but nobody declares is the mirror image — the code path
/// is there and the OS never routes a file to it, which looks to a user exactly
/// like the feature is missing. Neither is detectable by running the
/// application, on any platform: the association lives in the registry or the
/// package manifest, and the only machine that could show it is a Windows box
/// with the package installed.
#[test]
fn the_declared_file_associations_match_what_the_application_accepts() {
    /// The extensions `src/main.rs` will take `argv[1]` as.
    ///
    /// Read off the one function that decides it, every string in its body, so
    /// a second accepted extension added there is picked up whatever shape it is
    /// written in — a `matches!` with alternatives, or a second comparison.
    fn accepted() -> Vec<String> {
        // As LF: a Windows checkout has CRLF, where `\n}\n` never matches.
        let source = read("src/main.rs").replace("\r\n", "\n");
        assert!(
            source.contains("std::env::args_os().nth(1).and_then(exchange_file)"),
            "main.rs no longer takes argv[1] through `exchange_file`"
        );
        let body = source
            .split_once("\nfn exchange_file(")
            .and_then(|(_, after)| after.split_once("\n}\n"))
            .expect("main.rs no longer filters argv[1] by extension")
            .0;
        let mut out = Vec::new();
        let mut rest = body;
        while let Some(open) = rest.find('"') {
            rest = &rest[open + 1..];
            let Some(close) = rest.find('"') else { break };
            out.push(rest[..close].to_owned());
            rest = &rest[close + 1..];
        }
        assert!(
            !out.is_empty(),
            "main.rs's extension filter names no extension: {body}"
        );
        out.sort();
        out
    }

    /// The extensions the MSIX manifest declares.
    fn declared_by_the_package() -> Vec<String> {
        let source = read("packaging/msix/AppxManifest.xml");
        let mut out = Vec::new();
        let mut rest = source.as_str();
        while let Some(at) = rest.find("<uap:FileType>.") {
            rest = &rest[at + "<uap:FileType>.".len()..];
            let Some(close) = rest.find('<') else { break };
            out.push(rest[..close].to_owned());
            rest = &rest[close..];
        }
        out.sort();
        out.dedup();
        out
    }

    let accepted = accepted();
    assert_eq!(
        declared_by_the_package(),
        accepted,
        "packaging/msix/AppxManifest.xml declares a different set of file \
         extensions from the one src/main.rs accepts. Either the application \
         must open them or the package must not offer to — see `P-05`."
    );
}

/// No packaging file still claims that an unsupported extension is handled.
///
/// `P-05`'s second half. Removing the association lines is not enough on its
/// own: the installer script carried a comment saying `.zeldasec` "shows a
/// helpful error message", and a comment is what the next person reads before
/// deciding whether something works. The claim is forbidden by its words rather
/// than by its line number, so re-adding the association with its old comment
/// fails here even if the line moves. The manifest is the one packaging file
/// that declares associations since the installer went (`REL-01`).
#[test]
fn no_packaging_comment_claims_a_removed_association_still_works() {
    let rel = "packaging/msix/AppxManifest.xml";
    let source = read(rel).to_lowercase();
    assert!(
        !source.contains("shows a helpful error message"),
        "{rel} still claims an unsupported extension shows a message. It \
         shows nothing at all — no window, no dialog — which is why the \
         association was removed rather than the comment corrected (`P-05`)."
    );
}

/// The packaging script reads the version out of `Cargo.toml`. One script
/// since `REL-01` (2026-12-06) removed `build-release.ps1` and
/// `sign-release.ps1` with the installer and GPG channel.
#[test]
fn the_packaging_scripts_read_the_version_from_cargo_toml() {
    let rel = "packaging/msix/build-msix.ps1";
    let script = read(rel);
    assert!(
        script.contains("function Get-CrateVersion"),
        "{rel} no longer reads the version from Cargo.toml"
    );
    // …from the [package] table specifically. A `version = ` under
    // [dependencies] must not be able to win, and the script parses a TOML
    // file with a hand-rolled line scanner.
    assert!(
        script.contains("'package'"),
        "{rel}'s version parser no longer scopes itself to [package]"
    );
}

/// No workflow in this repository references a signing secret.
///
/// SECURITY: the Microsoft Store signs every package it distributes, so nothing
/// in CI signs anything and no workflow has a reason to read a signing key. A
/// key in GitHub Actions would be a key held by GitHub, by every workflow able
/// to read that secret, and by anyone who can land a workflow change on this
/// repository.
///
/// The release workflow checks this too, but only when a tag is pushed. This
/// runs on every commit, which is when the change would actually be made.
#[test]
fn no_workflow_references_a_signing_secret() {
    // Built by concatenation so the needle does not match this file.
    let prefix = concat!("secret", "s.");
    let signing = ["GPG", "PGP", "SIGN", "CERT", "PFX", "KEY", "TOKEN"];

    let dir = repo_root().join(".github/workflows");
    let mut checked = 0usize;
    for entry in std::fs::read_dir(&dir)
        .expect(".github/workflows must be readable at test time")
        .flatten()
    {
        let path = entry.path();
        if !path.extension().is_some_and(|e| e == "yml" || e == "yaml") {
            continue;
        }
        checked += 1;
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let source = std::fs::read_to_string(&path).expect("workflow must be readable");
        for (i, line) in source.lines().enumerate() {
            // The guard step inside release.yml names these words on purpose.
            if line.contains("secret[s]") || line.trim_start().starts_with('#') {
                continue;
            }
            let upper = line.to_uppercase();
            let Some(at) = upper.find(&prefix.to_uppercase()) else {
                continue;
            };
            let reference: String = upper[at..].chars().take(48).collect();
            for word in signing {
                assert!(
                    !reference.contains(word),
                    "{name}:{} references what looks like a signing secret. \
                     The Microsoft Store signs the packages; CI signs \
                     nothing.\n  {line}",
                    i + 1
                );
            }
        }
    }
    assert!(
        checked >= 3,
        "expected to scan at least three workflows, saw {checked}"
    );
}

/// The GitHub release the tag workflow creates is a draft: the owner's build
/// record, never a distribution channel.
///
/// Replaces `the_release_workflow_does_not_produce_an_unsigned_checksum_file`
/// (intentionally, `REL-01`, 2026-12-06): that test pinned the GPG step's rule
/// that only the owner's signing script wrote checksums, and the GPG step is
/// gone. What it also pinned, and what still matters, is that the release is a
/// draft — the Store is the only channel, the draft carries the owner-only
/// decryptor, and its notes say not to publish it.
#[test]
fn the_release_is_a_draft_build_record() {
    let yml = read(".github/workflows/release.yml");
    // `DEC-9`: created with `gh release create`, so the draft is a flag on that
    // one command — and nothing else in the file may create or publish one.
    let creating: Vec<&str> = yml
        .lines()
        .map(str::trim)
        .filter(|l| !l.starts_with('#'))
        .filter(|l| l.contains("gh release create") || l.contains("action-gh-release"))
        .collect();
    assert_eq!(
        creating,
        ["gh release create \"$GITHUB_REF_NAME\" \\"],
        "the release workflow creates a release some other way than the one draft command"
    );
    assert!(
        yml.contains("--draft") && !yml.contains("draft: false") && !yml.contains("--draft=false"),
        "the release workflow publishes directly; it must create a draft"
    );
    assert!(
        !yml.contains("gh release edit"),
        "the release workflow publishes the draft it created"
    );
    assert!(
        yml.contains("Do not publish this release"),
        "the draft's notes no longer tell the owner not to publish it"
    );
}

/// Neither `Cargo.toml` nor `ci.yml` states a test count (`P-02`).
///
/// Both carried one, both were wrong, and the one `Cargo.toml` called stable was
/// the worse of the two — a figure asserting it had been checked. The fix was to
/// say what determines the number instead, which is the decision
/// [`crate::docs`] had already recorded for exactly this case; this is what
/// keeps it, because a comment is the one thing in a repository that nothing
/// compiles.
///
/// # It looks for a count, not for digits
///
/// Both files are full of legitimate numbers — version requirements, timeouts,
/// an opt-level, a Windows SDK version — so the rule is a **number next to a
/// word that makes it a test count**. That is narrow enough to leave
/// `rust-version = "1.95"` alone and wide enough to catch the shapes somebody
/// would actually write: `354 tests`, `12 passed`, `the ten tests`.
///
/// Spelled-out numbers are in the list because the comment that was removed used
/// one. A count written as a word is harder to notice and exactly as stale.
///
/// # Newline-agnostic by construction
///
/// It reads with [`str::lines`], which strips `\r\n` and `\n` alike, and no
/// needle contains a newline. A Windows checkout of this repository has CRLF
/// throughout `src/` — `.gitattributes` disables translation for `vendor/` only
/// — so a scanner that split on `"\n\n"` or `"\n}\n"` would find nothing there
/// and quietly read the whole file as one piece. See ARCHITECTURE.md §15.
/// Verified by converting both files to CRLF and re-running, not by inspection.
#[test]
fn neither_cargo_toml_nor_ci_states_a_test_count() {
    /// Words that turn an adjacent number into a count of tests.
    const COUNTING: [&str; 6] = ["test", "tests", "passed", "ignored", "filtered", "measured"];
    /// Counts written as words. The removed comment used one of these.
    const SPELLED: [&str; 11] = [
        "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven",
    ];

    for rel in ["Cargo.toml", ".github/workflows/ci.yml"] {
        let source = read(rel);
        for (i, line) in source.lines().enumerate() {
            let lower = line.to_lowercase();
            // Tokens, with punctuation and Markdown-ish decoration off, so that
            // `**354**` and `"ten"` read the same as the bare word.
            let words: Vec<&str> = lower
                .split(|c: char| !c.is_alphanumeric())
                .filter(|w| !w.is_empty())
                .collect();
            for (at, word) in words.iter().enumerate() {
                let is_count = word.chars().all(|c| c.is_ascii_digit()) || SPELLED.contains(word);
                if !is_count {
                    continue;
                }
                // A counting word on either side of it.
                let neighbours = [at.checked_sub(1), Some(at + 1)]
                    .into_iter()
                    .flatten()
                    .filter_map(|n| words.get(n));
                for neighbour in neighbours {
                    assert!(
                        !COUNTING.contains(neighbour),
                        "{rel}:{} states a test count ({word:?} beside \
                         {neighbour:?}). `P-02`: the number is whatever the five \
                         `--skip` prefixes leave and the CI output is where to \
                         read it, so it is not written in a comment — updating \
                         it instead was option B and reproduces the failure the \
                         next time a test is added. ARCHITECTURE.md \u{00A7}15 \
                         carries the measured baseline.\n  {line}",
                        i + 1
                    );
                }
            }
        }
    }
}

/// `L2` (2026-12-14): every Store description makes the user responsible for
/// what they store and share and for lawful use, says the author has no access
/// to and no control over notes and sent files, and says the program is free,
/// open-source software under the GPL, provided without warranty — in each
/// language, in the approved wording.
#[test]
fn l2_every_description_states_the_users_responsibility_for_use_and_the_licence() {
    let expected: [(&str, [&str; 3]); 6] = [
        (
            "en",
            [
                "You are responsible for what you store and share with AgamemLock and for using it lawfully.",
                "The author has no access to, and no control over, your notes or the files you send.",
                "AgamemLock is free and open-source software under the GNU General Public License, version 3: its source code is public, and it is provided without warranty.",
            ],
        ),
        (
            "es",
            [
                "Eres responsable de lo que guardas y compartes con AgamemLock y de usarlo de forma legal.",
                "El autor no tiene acceso ni control sobre tus notas ni sobre los archivos que envías.",
                "AgamemLock es software libre y de código abierto bajo la Licencia Pública General de GNU, versión 3",
            ],
        ),
        (
            "uk",
            [
                "Ви відповідаєте за те, що зберігаєте й передаєте за допомогою AgamemLock, і за законність його використання.",
                "Автор не має доступу до ваших нотаток і файлів, які ви надсилаєте, і не контролює їх.",
                "AgamemLock — вільне програмне забезпечення з відкритим кодом за ліцензією GNU General Public License версії 3",
            ],
        ),
        (
            "de",
            [
                "Sie sind dafür verantwortlich, was Sie mit AgamemLock speichern und weitergeben, und dafür, es rechtmäßig zu nutzen.",
                "Der Autor hat keinen Zugriff auf Ihre Notizen und die Dateien, die Sie senden, und keine Kontrolle darüber.",
                "AgamemLock ist freie Open-Source-Software unter der GNU General Public License, Version 3",
            ],
        ),
        (
            "it",
            [
                "Sei responsabile di ciò che conservi e condividi con AgamemLock e di usarlo in modo legale.",
                "L\u{2019}autore non ha accesso né controllo sulle tue note o sui file che invii.",
                "AgamemLock è software libero e open source con licenza GNU General Public License, versione 3",
            ],
        ),
        (
            "ja",
            [
                "AgamemLock で保存・共有する内容と、その合法的な使用については、ご自身の責任です。",
                "作者は、あなたのメモや送信するファイルにアクセスすることも、それらを管理することもできません。",
                "AgamemLock は GNU General Public License バージョン 3 に基づく、フリーでオープンソースのソフトウェアです。",
            ],
        ),
    ];
    let listings = store_listings();
    for (code, needles) in expected {
        let fields = &listings
            .iter()
            .find(|(c, _)| c == code)
            .unwrap_or_else(|| panic!("no {code} listing"))
            .1;
        let description = fields
            .get("Description")
            .unwrap_or_else(|| panic!("{code}: no description"));
        for needle in needles {
            assert!(
                description.contains(needle),
                "{code}: the description no longer says {needle:?} (L2)"
            );
        }
    }
}

/// `N1` (2026-12-14): a file picked or saved through a native dialog is never
/// added to Windows' recent items, so the name and folder of a backup or an
/// exchange file are not recorded in Recent, Quick Access or a jump list.
///
/// `rfd` creates the dialogs and offers no option for it, so its vendored copy
/// is patched (`.cargo/config.toml`, "LOCAL PATCHES"): every new dialog gets
/// `FOS_DONTADDTORECENT` on top of its default options, and every later
/// `SetOptions` keeps it. A re-vendor silently undoes the patch, which is what
/// this test is for. What the flag does not cover — the dialog's own
/// last-folder memory in the registry — is in ARCHITECTURE.md §9.
#[test]
fn n1_file_dialogs_never_add_to_windows_recent_items() {
    let lock = read("Cargo.lock");
    assert!(
        lock.contains("name = \"rfd\"\nversion = \"0.14.1\"")
            || lock.contains("name = \"rfd\"\r\nversion = \"0.14.1\""),
        "rfd is no longer 0.14.1: re-apply the N1 patch to the new vendored \
         version and point this test at it"
    );
    let ffi = read("vendor/rfd-0.14.1/src/backend/win_cid/file_dialog/dialog_ffi.rs");
    for needle in [
        "wrap_err((v.SetOptions)(d, current | FOS_DONTADDTORECENT))?;",
        "wrap_err((v.SetOptions)(d, opts | FOS_DONTADDTORECENT))",
    ] {
        assert!(
            ffi.contains(needle),
            "vendor/rfd-0.14.1 has lost the N1 patch ({needle:?}): every file \
             dialog would add the chosen file to Windows' recent items again"
        );
    }
    assert!(
        read("vendor/rfd-0.14.1/src/backend/win_cid/file_dialog/com.rs")
            .contains("pub(super) GetOptions:"),
        "vendor/rfd-0.14.1's com.rs has lost the N1 patch (GetOptions is private)"
    );
    // Every native dialog in the application goes through rfd.
    for rel in rust_sources_under_src() {
        if is_test_only(&rel) || rel == "release.rs" {
            continue;
        }
        let source = read(&format!("src/{rel}"));
        for needle in [
            "IFileDialog",
            "IFileSaveDialog",
            "GetSaveFileName",
            "GetOpenFileName",
        ] {
            assert!(
                !source.contains(needle),
                "src/{rel} opens a file dialog without rfd ({needle}), which \
                 the N1 patch does not cover"
            );
        }
    }
}

/// `CI-05`: the vendored `egui-wgpu` still has its two local patches
/// (`.cargo/config.toml`, "LOCAL PATCHES").
///
/// Neither shows in a build that lost it. Without the first the window flashes
/// when it is activated; without the second a graphics driver update ends the
/// application, with whatever was typed and not saved (`BUG-26`).
/// `ui::device_loss` exercises the second where there is a desktop to do it on;
/// this holds everywhere, and names the file to look at.
#[test]
fn the_painter_keeps_its_two_local_patches() {
    let lock = read("Cargo.lock").replace("\r\n", "\n");
    assert!(
        lock.contains("name = \"egui-wgpu\"\nversion = \"0.36.2\"\n"),
        "egui-wgpu is no longer 0.36.2: re-apply both patches to the new vendored \
         version and point this test at it"
    );
    for (file, needles) in [
        (
            "winit.rs",
            &[
                "if surface_state.configured == Some((width, height)) {",
                "renderer.try_update_buffers(",
                "keep_texture(&mut self.textures, id, image_delta);",
                "for (id, texture) in &self.textures {",
                "if let Some(why) = self.failure() {\n            self.start_over(why);",
                "if render_state.failure.get().is_some() || surface_state.configured.is_none() {",
            ][..],
        ),
        ("renderer.rs", &["pub fn try_update_buffers("][..]),
        ("lib.rs", &["let failure = note_failures_of(&device);"][..]),
    ] {
        let path = format!("vendor/egui-wgpu-0.36.2/src/{file}");
        let source = read(&path).replace("\r\n", "\n");
        for needle in needles {
            assert!(
                source.contains(needle),
                "{path} has lost a local patch: {needle:?} is not in it"
            );
        }
    }
    // The other half of `BUG-26` is on this side: see the comment there.
    assert!(
        read("src/app.rs").contains("frame.wgpu_render_state = None;"),
        "App::logic keeps eframe's handle to the graphics device"
    );
}

/// `BUG-46`: the vendored `winit` still forgets where the pointer was once it has
/// left the window (`.cargo/config.toml`, "LOCAL PATCHES").
///
/// Without that, a click made on the pixel the pointer left from reaches nobody.
/// `ui::device_loss` asks a real window on Windows; this holds everywhere.
#[test]
fn a_pointer_that_comes_back_is_reported_again() {
    let lock = read("Cargo.lock").replace("\r\n", "\n");
    assert!(
        lock.contains("name = \"winit\"\nversion = \"0.30.13\"\n"),
        "winit is no longer 0.30.13: re-apply the BUG-46 patch to the new vendored \
         version, if it still needs it, and point this test at it"
    );
    let path = "vendor/winit-0.30.13/src/platform_impl/windows/event_loop.rs";
    let source = read(path).replace("\r\n", "\n");
    let left = source
        .split("\n        WM_MOUSELEAVE => {\n")
        .nth(1)
        .and_then(|rest| rest.split("\n        },\n").next())
        .unwrap_or_else(|| panic!("{path} no longer answers WM_MOUSELEAVE"));
    assert!(
        left.contains("w.mouse.last_position = None;"),
        "{path} has lost the BUG-46 patch"
    );
}

/// `BUG-53`, `BUG-57`: the vendored `winit` still works the size of a window out from the
/// one it was asked to have, tells Windows this size before the scale changes, and does
/// not push the window back to the screen it comes from (`.cargo/config.toml`, "LOCAL
/// PATCHES").
///
/// Without that, Windows 11 leaves a title bar alone of a window that was minimized while
/// the scale of the screen changed, and one that is dragged to a screen with another
/// scale becomes too small, and larger with every way back. Neither can be mended by
/// hand. `ui::device_loss` asks a real window on Windows; this holds everywhere.
#[test]
fn a_window_keeps_its_size_when_the_scale_changes() {
    let lock = read("Cargo.lock").replace("\r\n", "\n");
    assert!(
        lock.contains("name = \"winit\"\nversion = \"0.30.13\"\n"),
        "winit is no longer 0.30.13: re-apply the BUG-53 and BUG-57 patches to the new \
         vendored version, if it still needs them, and point this test at it"
    );
    let windows = "vendor/winit-0.30.13/src/platform_impl/windows";
    let path = format!("{windows}/event_loop.rs");
    let source = read(&path).replace("\r\n", "\n");
    for (message, needle) in [
        ("WM_SIZE", "w.remember_inner_size(physical_size.into());"),
        (
            "WM_GETDPISCALEDSIZE",
            "window_state.inner_size_at(dpi_to_scale_factor(dpi))",
        ),
        (
            "WM_DPICHANGED",
            "window_state.inner_size_at(new_scale_factor)",
        ),
        (
            "WM_DPICHANGED",
            "MonitorFromRect(&suggested_rect, MONITOR_DEFAULTTONEAREST)",
        ),
    ] {
        let answer = source
            .split(&format!("\n        {message} => {{\n"))
            .nth(1)
            .and_then(|rest| rest.split("\n        },\n").next())
            .unwrap_or_else(|| panic!("{path} no longer answers {message}"));
        assert!(
            answer.contains(needle),
            "{path} has lost a local patch in its answer to {message}: {needle}"
        );
    }
    // The size it is made with, and one it is given later.
    let path = format!("{windows}/window.rs");
    let source = read(&path);
    for window in ["win", "self"] {
        let needle = format!(" {window}.window_state_lock().remember_inner_size(size);");
        assert!(
            source.contains(&needle),
            "{path} has lost a local patch:{needle}"
        );
    }
}

/// `BUG-50`: the vendored `wgpu-hal` still keeps the table a shader looks its sampler
/// up in where a processor can cache it (`.cargo/config.toml`, "LOCAL PATCHES").
///
/// Nothing looks wrong without that: on a machine that has no graphics card, every
/// frame takes about ten times the processor time it has to.
#[test]
fn a_software_renderer_finds_its_samplers_in_cached_memory() {
    let lock = read("Cargo.lock").replace("\r\n", "\n");
    assert!(
        lock.contains("name = \"wgpu-hal\"\nversion = \"30.0.1\"\n"),
        "wgpu-hal is no longer 30.0.1: re-apply the BUG-50 patch to the new vendored \
         version, if it still needs it, and point this test at it"
    );
    let path = "vendor/wgpu-hal-30.0.1/src/dx12/device.rs";
    let source = read(path).replace("\r\n", "\n");
    let table = source
        .split("(Internal Sampler Index Buffer)")
        .nth(1)
        .and_then(|rest| rest.split(".create_buffer(&buffer_desc)").next())
        .unwrap_or_else(|| panic!("{path} no longer makes a sampler index buffer"));
    assert!(
        table.contains(
            "cache_coherent: true,\n                        } => wgt::BufferUses::MAP_READ,"
        ),
        "{path} has lost the BUG-50 patch"
    );
}

/// `BUG-25`: `app::is_a_font` asks a Windows font file the question egui will ask
/// it, which holds only while both use one parser. One `skrifa` in `Cargo.lock`
/// is that: `epaint` and this package then share it.
#[test]
fn the_font_check_uses_the_parser_egui_uses() {
    let lock = read("Cargo.lock").replace("\r\n", "\n");
    assert_eq!(
        lock.matches("name = \"skrifa\"\n").count(),
        1,
        "two versions of skrifa: name the one epaint uses in Cargo.toml"
    );
    for package in ["agamemlock", "epaint"] {
        let entry = lock
            .split("\n[[package]]\n")
            .find(|entry| entry.starts_with(&format!("name = \"{package}\"\n")))
            .unwrap_or_else(|| panic!("{package} is not in Cargo.lock"));
        assert!(
            entry.contains("\n \"skrifa\",\n"),
            "{package} does not use skrifa: app::is_a_font no longer asks what egui asks"
        );
    }
}

/// `N2` (2026-12-14): the window title is "AgamemLock" and nothing else. It
/// carried the vault's name, which the taskbar, Alt+Tab, a screen share and
/// any process reading window titles showed — the taskbar is the shell's
/// window, so screen-capture protection never covered it.
#[test]
fn n2_the_window_title_is_the_product_name_only() {
    assert!(
        read("src/main.rs").contains(".with_title(\"AgamemLock\")"),
        "main.rs no longer opens the window titled exactly \"AgamemLock\""
    );
    for rel in rust_sources_under_src() {
        if is_test_only(&rel) || rel == "release.rs" {
            continue;
        }
        let source = read(&format!("src/{rel}"));
        for (i, line) in source
            .lines()
            .take_while(|line| line.trim() != "#[cfg(test)]")
            .enumerate()
        {
            let code = line.trim_start();
            if code.starts_with("//") {
                continue;
            }
            assert!(
                !code.contains("ViewportCommand::Title("),
                "src/{rel}:{} changes the window title: {}",
                i + 1,
                code.trim()
            );
        }
    }
}

/// `M-18`, closed 2026-12-14: no production code draws randomness in a way
/// that panics.
///
/// `OsRng::fill_bytes`, the dalek generators that take `OsRng`
/// (`SigningKey::generate`, `*Secret::random_from_rng`) and `Uuid::new_v4`
/// all panic when the operating system supplies no entropy, and under
/// `panic = "abort"` a panic ends the process mid-operation. Twelve sites were
/// recorded as a stated boundary, and two `Uuid::new_v4` calls the record had
/// missed; all fourteen now draw through `crypto::random` (`fill_random`,
/// `random_uuid_v4`), which returns the failure, and each caller shows it.
///
/// Production halves only, split at the first `#[cfg(test)]` the way every
/// source scanner here splits, whole-line comments skipped, and
/// `crypto::random` excluded by name: it is the one module that calls
/// `try_fill_bytes` and returns a `Result`. [`str::lines`] strips `\r`, so a
/// CRLF checkout reads the same.
#[test]
fn m_18_no_production_code_draws_randomness_that_can_panic() {
    const PANICKING: [&str; 6] = [
        ".fill_bytes(",
        "random_from_rng(",
        "generate(&mut OsRng)",
        "new_v4(",
        "thread_rng(",
        "rand::random",
    ];
    let mut found: Vec<String> = Vec::new();
    let mut scanned = 0_usize;
    for rel in rust_sources_under_src() {
        if is_test_only(&rel) || rel == "crypto/random.rs" || rel == "release.rs" {
            continue;
        }
        scanned += 1;
        let source = read(&format!("src/{rel}"));
        for (i, line) in source
            .lines()
            .take_while(|line| line.trim() != "#[cfg(test)]")
            .enumerate()
        {
            let code = line.trim_start();
            if code.starts_with("//") || code.starts_with("/*") || code.starts_with('*') {
                continue;
            }
            if PANICKING.iter().any(|needle| code.contains(needle)) {
                found.push(format!("src/{rel}:{}: {}", i + 1, code.trim()));
            }
        }
    }
    assert!(
        scanned >= 40,
        "only {scanned} production files were scanned"
    );
    assert!(
        found.is_empty(),
        "production code draws randomness through a call that panics on an \
         entropy failure, which under `panic = \"abort\"` ends the process \
         (`M-18`). Draw through `crypto::random` instead and handle the error:\n  {}",
        found.join("\n  ")
    );

    let doc = read("ARCHITECTURE.md").replace('*', "");
    let doc: String = doc.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(
        doc.contains("`M-18` | Low, closed"),
        "ARCHITECTURE.md \u{00A7}16 no longer records `M-18` as closed"
    );
}

/// The Store ID and the listing name are checked by hand, and nowhere but
/// `README.md` carries them.
///
/// They are the two figures `docs::the_readme_store_identity_matches_the_manifest`
/// deliberately cannot pin: Partner Center assigns them, nothing in a build
/// reads them, and so there is no second copy to hold them against. That makes
/// the checklist box the only form the check can take — and makes a *third*
/// copy the thing to prevent, because a Store ID in a manifest or a script is a
/// value nothing can check sitting where it reads as configuration.
///
/// The claim that they "appear nowhere in the repository" has been made twice,
/// and it is wrong: `README.md` carries all three rows, tagged
/// *(owner-supplied, verify in Partner Center)*. This asserts what is actually
/// true — that `README.md` is the only place — so the next person gets the
/// correct version from a failing test rather than from the sentence.
#[test]
fn only_the_readme_carries_the_store_id_and_the_listing_name() {
    let readme = read("README.md");
    assert!(
        readme.contains("owner-supplied, verify in Partner Center"),
        "README.md no longer tags the Store identity figures it cannot have \
         checked. That tag is the honest alternative to a test that cannot \
         exist, and without it they read as pinned."
    );

    // The Store ID as `README.md` states it: the value of the `Store ID` row.
    let row = readme
        .lines()
        .find(|line| line.trim_start().starts_with("| Store ID "))
        .expect("README.md must carry a `Store ID` row in its Store identity table");
    let store_id = row
        .split('`')
        .nth(1)
        .expect("the Store ID row states the id in backticks")
        .trim();
    assert!(
        store_id.len() >= 8 && store_id.chars().all(|c| c.is_ascii_alphanumeric()),
        "the Store ID row's value does not look like a Store ID: {store_id:?}"
    );

    // Nowhere a build reads may carry it.
    for rel in PACKAGING_FILES {
        let source = read(rel);
        assert!(
            !source.contains(store_id),
            "{rel} carries the Store ID ({store_id:?}). It has no build-time \
             use \u{2014} the package's identity is `Identity/@Name` and \
             `Publisher` \u{2014} and a copy here is a value nothing can check, \
             sitting where it reads as configuration. It belongs in README.md \
             with its tag, and in Partner Center."
        );
    }
}

/// The tag check gates every build job.
///
/// A mismatch between the tag and `Cargo.toml` mislabels every artefact
/// downstream. Finding out first costs seconds; finding out last costs the
/// Windows jobs and a package with the wrong number on it. The jobs are named
/// for what they build since `REL-01` (2026-12-06) replaced the installer's
/// `build-windows` and `build-windows-arm64` with one `build-exe` matrix.
#[test]
fn the_tag_check_gates_the_release_build() {
    let yml = read(".github/workflows/release.yml");
    assert!(
        yml.contains("verify-tag:"),
        "the release workflow no longer verifies the tag against Cargo.toml"
    );
    for job in ["build-exe:", "build-msix:"] {
        let after = yml
            .split_once(job)
            .unwrap_or_else(|| panic!("{job} is missing from the release workflow"))
            .1;
        // The job's own block, up to the next top-level job.
        let block = after.split("\n  build").next().unwrap_or(after);
        let block = block.split("\n  release:").next().unwrap_or(block);
        assert!(
            block.contains("needs: verify-tag"),
            "{job} does not wait for the tag check, so a mismatched tag still \
             spends a full Windows build before anyone finds out"
        );
    }
}

/// `REL-03`: the privacy text pasted into Partner Center — everything in
/// `packaging/PRIVACY.md` above its first `---` rule — names what the code
/// stores, by the code's own constants, and claims nothing the code dropped.
///
/// What it pins is the part a refactor can silently falsify: the registry
/// path the restore counter is written under, the name a TPM key is given,
/// the clipboard delay, the screen-capture setting being in the vault, and the
/// support address being the one README.md carries. A sentence can still be
/// wrong in ways no string match sees; the file's own table names the source
/// of every claim, for the review a change to any of them deserves.
#[test]
#[allow(clippy::too_many_lines)] // one claim table, checked row by row
fn the_privacy_text_names_what_the_code_stores() {
    // As LF: a Windows checkout is CRLF, and the `---` rule below is matched on
    // LF separators (the same reading as the listing and terms tests).
    let file = read("packaging/PRIVACY.md").replace("\r\n", "\n");
    // Compared with its line breaks folded, as the form shows it.
    let text = file
        .split("\n---\n")
        .next()
        .unwrap_or("")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let registry = crate::platform::machine_store::RESTORE_ATTEMPTS_SUBKEY
        .rsplit_once('\\')
        .map_or("", |(parent, _)| parent);
    let tpm = crate::security::tpm::STORE_NAME_PREFIX;
    // `L3` (2026-12-14): the one responsible for the support address is
    // named, and what happens to a support e-mail is stated.
    for needle in [
        "AgamemLock is published by Roman Ivat, an individual, who is responsible for this policy",
        "deleted once they are no longer needed for that",
        "You can ask at any time for them to be deleted.",
        "AgamemLock is open-source software",
    ] {
        assert!(
            text.contains(needle),
            "the privacy text no longer says {needle:?} (L3)"
        );
    }
    let clear = format!(
        "{} seconds",
        crate::security::clipboard::CLIPBOARD_CLEAR_AFTER.as_secs()
    );
    for (what, needle) in [
        ("the registry key the restore counter lives under", registry),
        ("the TPM key's name", tpm),
        ("the clipboard delay", clear.as_str()),
        (
            "the capture setting inside the vault",
            "whether screen capture is blocked",
        ),
        ("no network code", "no network"),
        (
            "Microsoft's own privacy statement",
            "Microsoft Privacy Statement",
        ),
        ("uninstall deletes the vault", "Uninstalling"),
        // `REL-06`: free, so Microsoft's role is neutral.
        (
            "Microsoft's role",
            "acquisition, download, installation and updates",
        ),
        // `PRIV-01` and D7.
        (
            "the heap left out of crash reports",
            "leave the app's heap memory out of such reports",
        ),
        (
            "the key memory left out",
            "the memory that holds its encryption keys",
        ),
        (
            "the wipe on an error in the app's own code",
            "When the crash is an error in the app's own code",
        ),
        ("no guarantee", "It cannot guarantee that a report"),
        (
            "aggregate statistics only",
            "uses only these aggregate statistics",
        ),
        (
            "no crash dump files opened",
            "does not download or open crash dump (CAB) files",
        ),
        // The support mail, and no promise beyond it.
        (
            "what the support mail is used for",
            "used only to answer you",
        ),
    ] {
        assert!(
            text.contains(needle),
            "packaging/PRIVACY.md's pasted text no longer names {what} ({needle:?})"
        );
    }
    // What the crash paragraph says the app does is what the code does.
    let guard = read("src/security/crash_guard.rs");
    for call in [
        "WerSetFlags(WER_FAULT_REPORTING_FLAG_NOHEAP)",
        "WerRegisterExcludedMemoryBlock(",
        "OWNERS.wipe_for_crash(",
        "REGIONS.wipe_all(",
    ] {
        assert!(
            guard.contains(call),
            "the privacy text describes `{call}`, which crash_guard no longer makes"
        );
    }
    assert!(
        read("src/security/memlock.rs").contains("crash_guard::register_secret("),
        "page-locked key buffers are no longer registered, but the privacy text says key memory is left out"
    );
    // The support address is README.md's security contact, not a second one.
    let address = text
        .split_whitespace()
        .find(|w| w.contains('@'))
        .expect("the privacy text names no support address")
        .trim_end_matches('.');
    assert!(
        read("README.md").contains(address),
        "the privacy text's address {address} is not README.md's"
    );
    // No promise the code does not keep.
    for claim in [
        "always on",
        "screenshot-proof",
        "cloud backup",
        "sync",
        "telemetry is",
        "purchase",
        "never contain",
        "guarantees that",
        "retain",
        "days",
    ] {
        assert!(
            !text.to_lowercase().contains(claim),
            "the privacy text claims {claim:?}"
        );
    }
}

/// The copyright line `COPYRIGHT` opens its notice with, and the English Store
/// listing's copyright field (decided 2026-12-14: GPL-3.0-only).
const COPYRIGHT_LINE: &str = "\u{00A9} 2026 Roman Ivat. Free software under GPL-3.0-only.";

/// The SHA-256 of the GNU GPL version 3 text as the FSF publishes it
/// (`https://www.gnu.org/licenses/gpl-3.0.txt`), LF line endings.
const GPL_3_SHA256: &str = "3972dc9744f6499f0f9b2dbf76696f2ae7ad8af9b23dde66d6af86c9dfb36986";

/// Where the source is published: `Cargo.toml`'s `repository`, `COPYRIGHT`
/// and the Store's *Additional license terms* all name it.
const SOURCE_URL: &str = "https://github.com/ZupaWeird53/agamemlock-app";

/// Every place that states the product's licence says the same thing:
/// GPL-3.0-only, Roman Ivat, 2026, the section 7 additional terms in
/// `COPYRIGHT` (decided 2026-12-14, when the source was opened).
///
/// The places are `LICENSE` (the verbatim GPL text, checked by hash),
/// `COPYRIGHT`, `Cargo.toml`, README, ARCHITECTURE.md, About (through
/// `CARGO_PKG_LICENSE`), the header and part 4 of `THIRD-PARTY-NOTICES.txt`
/// (written by `notices::generate`), the copyright field of every Store
/// listing, and the MSIX, which carries `LICENSE` and `COPYRIGHT` because the
/// GPL asks that a copy of the licence travel with the program. Nothing may
/// still call the product proprietary.
#[test]
#[allow(clippy::too_many_lines)] // one walk through every place the licence is stated
fn every_statement_of_the_licence_agrees() {
    use sha2::Digest as _;
    let licence = read("LICENSE").replace("\r\n", "\n");
    let digest = hex::encode(sha2::Sha256::digest(licence.as_bytes()));
    assert_eq!(
        digest, GPL_3_SHA256,
        "LICENSE is no longer the verbatim GNU GPL version 3 text"
    );

    let copyright = read("COPYRIGHT").replace("\r\n", "\n");
    let flat = copyright.split_whitespace().collect::<Vec<_>>().join(" ");
    for needle in [
        "Copyright \u{00A9} 2026 Roman Ivat",
        "version 3 of the License only",
        "GPL-3.0-only",
        "WITHOUT ANY WARRANTY",
        "section 7(e)",
        "section 7(c)",
        "\"AgamemLock\"",
        "THIRD-PARTY-NOTICES.txt",
        SOURCE_URL,
    ] {
        assert!(flat.contains(needle), "COPYRIGHT no longer says {needle:?}");
    }

    // Cargo.toml, and through it About.
    let manifest = read("Cargo.toml");
    assert!(
        manifest.lines().any(|l| l == "license = \"GPL-3.0-only\""),
        "Cargo.toml's licence is no longer `GPL-3.0-only`"
    );
    assert!(
        manifest
            .lines()
            .any(|l| l == format!("repository = \"{SOURCE_URL}\"")),
        "Cargo.toml's repository is no longer {SOURCE_URL}"
    );
    assert_eq!(env!("CARGO_PKG_LICENSE"), "GPL-3.0-only");
    // About shows the repository (2026-12-19), from this same field, and the
    // address is written out nowhere in the sources but here: a second copy
    // would be one nothing compares against the field.
    assert_eq!(crate::ui::info_screen::SOURCE_URL, SOURCE_URL);
    let written_out: Vec<String> = rust_sources_under_src()
        .into_iter()
        .filter(|rel| rel != "release.rs")
        .filter(|rel| read(&format!("src/{rel}")).contains(SOURCE_URL))
        .collect();
    assert!(
        written_out.is_empty(),
        "the repository address is written out in {written_out:?}"
    );
    assert!(
        crate::i18n::en_catalogue()
            .about_footer
            .contains("Licence: {licence}"),
        "About no longer shows the package's licence"
    );

    // README and ARCHITECTURE.md.
    for doc in ["README.md", "ARCHITECTURE.md"] {
        let text = read(doc).replace("\r\n", "\n");
        let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(
            flat.contains(
                "Free software under the GNU General Public License, version 3 only \
                 (GPL-3.0-only). See [LICENSE](LICENSE) and [COPYRIGHT](COPYRIGHT)."
            ),
            "{doc}'s licence section no longer states GPL-3.0-only"
        );
    }

    // Nothing of ours still calls the product proprietary or reserves all rights.
    for rel in [
        "README.md",
        "ARCHITECTURE.md",
        "COPYRIGHT",
        "Cargo.toml",
        "build.rs",
        "packaging/STORE_LISTING.md",
        "packaging/PRIVACY.md",
        "packaging/msix/AppxManifest.xml",
        "packaging/msix/build-msix.ps1",
    ] {
        let lower = read(rel).to_lowercase();
        for stale in [
            "agamemlock is proprietary",
            "license = \"proprietary\"",
            "all rights reserved",
            "standard application license terms apply",
        ] {
            assert!(
                !lower.contains(stale),
                "{rel} still says {stale:?}; AgamemLock is GPL-3.0-only"
            );
        }
    }

    // The notices: the header names the licence, part 4 carries it in full.
    let notices = read("THIRD-PARTY-NOTICES.txt").replace("\r\n", "\n");
    let header = notices.split("PART 1.").next().unwrap_or("");
    assert!(
        header.contains("(GPL-3.0-only)"),
        "THIRD-PARTY-NOTICES.txt's header no longer names GPL-3.0-only"
    );
    let own = notices
        .split("PART 4. AGAMEMLOCK'S OWN LICENCE")
        .nth(1)
        .expect("THIRD-PARTY-NOTICES.txt has no part 4 with AgamemLock's own licence");
    assert!(
        own.contains("Copyright \u{00A9} 2026 Roman Ivat")
            && own.contains("GNU GENERAL PUBLIC LICENSE")
            && own.contains("END OF TERMS AND CONDITIONS"),
        "part 4 of THIRD-PARTY-NOTICES.txt no longer carries COPYRIGHT and the GPL text"
    );

    // Every Store listing's copyright field: the holder, the year and the
    // licence, and no trademark legend or claim.
    let listings = store_listings();
    assert_eq!(listings.len(), 6, "a listing went missing");
    for (code, fields) in &listings {
        let field = fields
            .get("Copyright and trademark info")
            .unwrap_or_else(|| panic!("{code}: no copyright field"));
        assert!(
            field.starts_with("\u{00A9} 2026 Roman Ivat. ") && field.contains("GPL-3.0-only"),
            "{code}: the copyright field does not state the holder, the year and GPL-3.0-only"
        );
        assert!(
            !field.to_lowercase().contains("trademark"),
            "{code}: the copyright field carries a trademark legend or claim"
        );
        if code == "en" || code == "ja" {
            assert_eq!(field, COPYRIGHT_LINE, "{code}: {field:?}");
        }
    }

    // The package carries the licence with the program.
    let script = read("packaging/msix/build-msix.ps1");
    let copy = script
        .lines()
        .find(|l| l.contains("foreach ($notice in @("))
        .expect("build-msix.ps1 copies the licence files in one loop");
    assert_eq!(
        copy.trim(),
        "foreach ($notice in @(\"LICENSE\", \"COPYRIGHT\", \"THIRD-PARTY-NOTICES.txt\", \"assets\\fonts\\OFL.txt\")) {",
        "build-msix.ps1 no longer packages exactly the four licence files"
    );
}

/// The Store gives a customer the program under the same licence as its
/// source (decided 2026-12-14). The listing's *Additional license terms* field
/// carries the GPL notice in every language — filled in, it takes the place of
/// the Store's Standard Application License Terms — and names the source.
/// Nothing ships a separate end-user terms file, and no interface string asks
/// the user to accept terms: the GPL needs no acceptance to use the program.
///
/// Replaces `no_end_user_terms_of_our_own_are_shipped` (the Standard
/// Application License Terms were the licence until the source was opened).
#[test]
fn the_store_licence_is_the_gpl() {
    assert!(
        !exists("packaging/LICENSE-TERMS.txt"),
        "packaging/LICENSE-TERMS.txt is back: the GPL is the licence"
    );
    let listing = read("packaging/STORE_LISTING.md").replace("\r\n", "\n");
    let row = listing
        .lines()
        .find(|l| l.starts_with("| Additional license terms |"))
        .expect("STORE_LISTING.md's table has the Additional license terms row");
    assert!(
        row.contains("**The GPL notice below, the same English text in every language.**"),
        "STORE_LISTING.md no longer says the field carries the GPL notice: {row}"
    );
    let block = listing
        .split("**Additional license terms**")
        .nth(1)
        .and_then(|rest| rest.split_once("```text\n"))
        .and_then(|(_, rest)| rest.split_once("\n```"))
        .map(|(body, _)| body)
        .expect("STORE_LISTING.md has the Additional license terms text block");
    for needle in [
        "GPL-3.0-only",
        "WITHOUT ANY WARRANTY",
        "COPYRIGHT",
        "https://www.gnu.org/licenses/gpl-3.0.txt",
        SOURCE_URL,
        "not licensed for use as a trademark",
    ] {
        assert!(
            block.contains(needle),
            "the Additional license terms text no longer says {needle:?}"
        );
    }
    assert!(
        block.chars().count() <= 10_000,
        "the Additional license terms text is over Partner Center's 10,000 characters"
    );
    for lang in crate::i18n::Lang::ALL {
        for (key, forms) in lang.catalogue().entries() {
            for form in forms {
                let lower = form.to_lowercase();
                assert!(
                    !lower.contains("terms of use")
                        && !lower.contains("licence terms")
                        && !lower.contains("license terms"),
                    "{}: `{key}` presents end-user terms: {form:?}",
                    lang.code()
                );
            }
        }
    }
}

/// "AgamemLock" is not a registered trademark (owner's decision), so nothing
/// the project writes attaches a trademark sign or "trademark of" to it: not the
/// interface in any language, not About, not a Store listing field, not the
/// README, `LICENSE`, the notices header, the manifest or the package
/// metadata. Third-party notices (IBM's "Plex" Reserved Font Name, the
/// licence texts) are quoted, not claims of ours, and stay as they are.
#[test]
fn no_trademark_is_claimed_for_agamemlock() {
    let claims = ['\u{2122}', '\u{00AE}'];
    let mut texts: Vec<(String, String)> = Vec::new();
    for rel in [
        "README.md",
        "ARCHITECTURE.md",
        "LICENSE",
        "Cargo.toml",
        "build.rs",
        "COPYRIGHT",
        "packaging/STORE_LISTING.md",
        "packaging/PRIVACY.md",
        "packaging/msix/AppxManifest.xml",
        "packaging/msix/build-msix.ps1",
    ] {
        texts.push((rel.to_owned(), read(rel)));
    }
    // The notices file is ours only down to its first component.
    let notices = read("THIRD-PARTY-NOTICES.txt");
    let header = notices.split("PART 1.").next().unwrap_or("").to_owned();
    texts.push(("THIRD-PARTY-NOTICES.txt (header)".to_owned(), header));
    for lang in crate::i18n::Lang::ALL {
        for (key, forms) in lang.catalogue().entries() {
            for form in forms {
                texts.push((format!("{}: `{key}`", lang.code()), form.to_owned()));
            }
        }
    }
    for (place, text) in &texts {
        for c in claims {
            assert!(!text.contains(c), "{place} carries {c:?}");
        }
        let lower = text.to_lowercase();
        for claim in [
            "agamemlock is a trademark",
            "agamemlock is a registered trademark",
            "agamemlock trademark",
            "trademark of roman ivat",
            "trademarks of roman ivat",
            "registered trademark of agamemlock",
        ] {
            assert!(
                !lower.contains(claim),
                "{place} attaches a trademark to AgamemLock: {claim:?}"
            );
        }
    }
}

/// No outcome is promised where the design is meant (pre-release audit,
/// 2026-12-07): the interface, in every language, says what a file is
/// encrypted for or what was done to it — never who alone "opens" it, nor that
/// a file was "securely" deleted, which an overwrite on SSD/NVMe cannot promise
/// (`CLM-01`). The English Store listing states design, not outcome. Each
/// phrase is the old wording of a string this audit replaced, in its language.
#[test]
fn no_outcome_is_promised_where_the_design_is_meant() {
    use crate::i18n::Lang;
    let promises: &[(&str, &[&str])] = &[
        (
            "en",
            &[
                "opens only with",
                "opened only with",
                "only with their key",
                "securely deleted",
                "never connects",
            ],
        ),
        ("es", &["solo se abre con", "eliminada de forma segura"]),
        (
            "uk",
            &["відкриває лише", "відкривається лише", "надійно видалено"],
        ),
        (
            "de",
            &["öffnet sich nur mit", "schlüssel lesbar", "sicher gelöscht"],
        ),
        ("it", &["si apre solo", "eliminata in modo sicuro"]),
        (
            "ja",
            &["でのみ開きます", "がないと開けません", "完全削除しました"],
        ),
    ];
    let codes: Vec<&str> = promises.iter().map(|(c, _)| *c).collect();
    let shipped: Vec<&str> = Lang::ALL.iter().map(|l| l.code()).collect();
    assert_eq!(codes, shipped, "one list of old promises per language");
    for lang in Lang::ALL {
        let (_, phrases) = promises
            .iter()
            .find(|(c, _)| *c == lang.code())
            .expect("listed above");
        for (key, forms) in lang.catalogue().entries() {
            for form in forms {
                let lower = form.to_lowercase();
                for phrase in *phrases {
                    assert!(
                        !lower.contains(phrase),
                        "{}: `{key}` promises an outcome ({phrase:?}): {form}",
                        lang.code()
                    );
                }
            }
        }
    }
    let listing = read("packaging/STORE_LISTING.md");
    let english = listing
        .split("\n## ")
        .find(|s| s.starts_with("Listing — en "))
        .expect("the English listing")
        .to_lowercase();
    for promise in [
        "never connects",
        "only that contact can",
        "only you can",
        "a backup opens only with",
        "send one note securely",
        "your data is safe",
    ] {
        assert!(
            !english.contains(promise),
            "the English Store listing promises an outcome: {promise:?}"
        );
    }
}

/// `WF-01` (final pre-release pass, 2026-12-08): a branch or ref name reaches a
/// workflow script only through an environment variable, never interpolated
/// into the script's text. `ci.yml`'s dev build follows the rule
/// (actionlint); a since-removed dev-build workflow interpolated
/// `github.ref_name` into its PowerShell directly. Every line in a workflow that expands one of these
/// names must be an `env:` entry — an upper-case variable name, a colon, the
/// expression.
#[test]
fn wf_01_no_workflow_interpolates_a_ref_name_into_a_script() {
    let names = [
        "github.head_ref",
        "github.ref_name",
        "github.event.pull_request",
    ];
    let mut seen = 0;
    for entry in std::fs::read_dir(repo_root().join(".github/workflows"))
        .expect("the workflows directory")
        .flatten()
    {
        let path = entry.path();
        let text = std::fs::read_to_string(&path).expect("a readable workflow");
        let file = entry.file_name().to_string_lossy().into_owned();
        for (i, line) in text.lines().enumerate() {
            let code = line.trim_start();
            if code.starts_with('#') || !names.iter().any(|n| code.contains(n)) {
                continue;
            }
            seen += 1;
            let is_env_entry = code.split_once(": ${{").is_some_and(|(var, _)| {
                !var.is_empty()
                    && var
                        .chars()
                        .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
            });
            assert!(
                is_env_entry,
                "{file}:{} expands a ref name outside an `env:` entry: {line}",
                i + 1
            );
        }
    }
    assert!(
        seen >= 1,
        "the scan found no use of a ref name at all, not even ci.yml's dev build"
    );
}

/// `CLM-02` (final pre-release pass, 2026-12-08): the Features wiki's Send line
/// said who alone can open an exchange file — "a file only one contact can
/// open" — the outcome promise the audit of 2026-12-07 took out of About
/// (`about_5_text`) and the listing but missed here. It now states the design,
/// "a file encrypted for one contact", in every language; the old wording of
/// each language may not come back anywhere in its catalogue.
#[test]
fn clm_02_the_wiki_promises_no_outcome_for_an_exchange_file() {
    use crate::i18n::Lang;
    let old: &[(&str, &str)] = &[
        ("en", "only one contact can open"),
        ("es", "que solo un contacto puede abrir"),
        ("uk", "який відкриє лише один контакт"),
        ("de", "die nur ein kontakt öffnet"),
        ("it", "che solo un contatto può aprire"),
        ("ja", "連絡先だけが開ける"),
    ];
    let codes: Vec<&str> = old.iter().map(|(c, _)| *c).collect();
    let shipped: Vec<&str> = Lang::ALL.iter().map(|l| l.code()).collect();
    assert_eq!(codes, shipped, "one old wording per language");
    for lang in Lang::ALL {
        let (_, phrase) = old
            .iter()
            .find(|(c, _)| *c == lang.code())
            .expect("listed above");
        for (key, forms) in lang.catalogue().entries() {
            for form in forms {
                assert!(
                    !form.to_lowercase().contains(phrase),
                    "{}: `{key}` promises who alone opens an exchange file: {form}",
                    lang.code()
                );
            }
        }
    }
}

/// The four losses nothing can undo are announced on the screens
/// ARCHITECTURE.md §8 ("Warnings before data loss") names, by the keys it
/// names: a refactor that moves a warning off its screen fails here, and the
/// table has to be read again.
#[test]
fn the_data_loss_warnings_are_on_the_screens_that_promise_them() {
    let table: [(&str, &str, &[&str]); 7] = [
        (
            "src/ui/lock_screen.rs",
            "fn show_create_mode(",
            &["create_warning", "create_understand"],
        ),
        (
            "src/ui/dialogs.rs",
            "pub fn show_change_password_dialog(",
            &["change_pw_warning"],
        ),
        (
            "src/ui/dialogs.rs",
            "pub fn show_backup_password_dialog(",
            &["backup_intro"],
        ),
        (
            "src/ui/dialogs.rs",
            "pub fn show_backup_recovery_code_dialog(",
            &[
                "recovery_code_intro",
                "backup_uninstall_warning",
                "recovery_code_keep_apart",
                "recovery_code_ack",
            ],
        ),
        (
            "src/ui/dialogs.rs",
            "fn enable_tpm_step(",
            &[
                "tpm_binds",
                "tpm_must_disable",
                "tpm_cleared",
                "tpm_backup_first",
                "tpm_account",
                "tpm_backups_unaffected",
            ],
        ),
        (
            "src/ui/dialogs.rs",
            "pub fn show_disable_tpm_dialog(",
            &["tpm_unrecoverable_warning"],
        ),
        ("src/ui/info_screen.rs", "fn ", &["about_1_text"]),
    ];
    let architecture = read("ARCHITECTURE.md");
    for (file, function, keys) in table {
        let source = read(file);
        let body = source
            .split_once(function)
            .unwrap_or_else(|| panic!("{file} has no `{function}`"))
            .1;
        // The function's own text: up to the next item at column 0.
        let end = ["\npub fn ", "\nfn ", "\npub(crate) fn ", "\n#[cfg(test)]"]
            .iter()
            .filter_map(|next| body.find(next))
            .min()
            .unwrap_or(body.len());
        let body = if function == "fn " {
            source.as_str()
        } else {
            &body[..end]
        };
        for key in keys {
            assert!(
                body.contains(&format!("t().{key}")) || body.contains(&format!("c.{key}")),
                "{file} `{function}` no longer draws `{key}`, which ARCHITECTURE.md §8 says it shows"
            );
            assert!(
                architecture.contains(&format!("`{key}`")),
                "ARCHITECTURE.md §8 no longer lists `{key}`"
            );
        }
    }
    // What the five no-recovery keys must still claim is held by
    // `the_no_recovery_claims_are_still_made`.
    let en = crate::i18n::en_catalogue();
    for needle in [
        "Uninstalling AgamemLock deletes the vault",
        "only copy of data you cannot replace",
        "keep a backup somewhere else",
    ] {
        assert!(
            en.backup_uninstall_warning.contains(needle),
            "`backup_uninstall_warning` lost {needle:?}"
        );
    }
    // The uninstall row of §8's table names a screen now, not a gap.
    assert!(
        !architecture.contains("No screen says it in general"),
        "ARCHITECTURE.md §8 still says no screen warns about uninstalling"
    );
}

/// What the decisions of 2026-12-07 made the five no-recovery keys say
/// (`WARN-01`, `WARN-02`, disclaimer 1), in English; every translation was
/// checked against these sentences (`packaging/translation-review/<code>.md`).
///
/// On 2026-12-17 the owner took "not even the author" out of all five: it added
/// nothing to "nobody", which is the claim, and it is the claim these keys are
/// still held to — none of them may stop saying that nobody can open the vault
/// (or the backup, or recover the password) without what the user alone holds.
#[test]
fn the_no_recovery_claims_are_still_made() {
    let en = crate::i18n::en_catalogue();
    for (key, text, claim) in [
        (
            "create_warning",
            en.create_warning,
            "Nobody can open the vault",
        ),
        (
            "create_understand",
            en.create_understand,
            "nobody can recover this vault",
        ),
        (
            "change_pw_warning",
            en.change_pw_warning,
            "Nobody can open the vault",
        ),
        (
            "restore_understand",
            en.restore_understand,
            "nobody can recover this password",
        ),
        (
            "recovery_code_intro",
            en.recovery_code_intro,
            "nobody can open it",
        ),
    ] {
        assert!(
            text.contains(claim),
            "`{key}` no longer says \"{claim}\": {text}"
        );
        assert!(!text.contains(" us."), "`{key}` speaks as \"us\": {text}");
    }
}

/// The fields of one language's Store listing in `packaging/STORE_LISTING.md`:
/// field heading → the fenced block under it.
fn store_listings() -> Vec<(String, std::collections::BTreeMap<String, String>)> {
    // LF throughout: a Windows checkout writes this file with CRLF (only
    // `vendor/**` is exempt in `.gitattributes`), and every separator below is
    // an LF one. Without this the parser found no listing at all on
    // `windows-latest` — Part 3's first CI run.
    let file = read("packaging/STORE_LISTING.md").replace("\r\n", "\n");
    file.split("\n## Listing \u{2014} ")
        .skip(1)
        .map(|section| {
            let code = section.split_whitespace().next().unwrap_or("").to_owned();
            let fields = section
                .split("\n### ")
                .skip(1)
                .filter_map(|field| {
                    let (name, rest) = field.split_once('\n')?;
                    let body = rest.split_once("```text\n")?.1.split_once("\n```")?.0;
                    Some((name.trim().to_owned(), body.to_owned()))
                })
                .collect();
            (code, fields)
        })
        .collect()
}

/// One language's listing against Partner Center's limits and the code's
/// numbers — the per-language half of
/// [`the_store_listing_fits_the_fields_it_is_pasted_into`].
fn check_listing_limits(code: &str, fields: &std::collections::BTreeMap<String, String>) {
    let chars = |s: &str| s.chars().count();
    let field = |name: &str| {
        fields
            .get(name)
            .unwrap_or_else(|| panic!("{code}: no {name:?} field"))
            .as_str()
    };
    let short = field("Short description");
    assert!(
        chars(short) <= 270,
        "{code}: short description {} > 270",
        chars(short)
    );
    let description = field("Description");
    assert!(chars(description) <= 10_000, "{code}: description too long");
    assert_ne!(
        short, description,
        "{code}: the short description repeats the description"
    );
    for markup in ["http", "www.", "<", ">", "](", "**"] {
        assert!(
            !description.contains(markup),
            "{code}: the description holds {markup:?}"
        );
    }
    let features: Vec<&str> = field("Product features").lines().collect();
    assert!(
        (1..=20).contains(&features.len()),
        "{code}: {} features",
        features.len()
    );
    for f in &features {
        assert!(chars(f) <= 200, "{code}: feature over 200 characters: {f}");
        assert!(
            !f.starts_with(['\u{2022}', '-', '*']),
            "{code}: a feature carries its own bullet: {f}"
        );
    }
    let keywords: Vec<&str> = field("Keywords").lines().collect();
    assert!(keywords.len() <= 7, "{code}: {} keywords", keywords.len());
    for k in &keywords {
        assert!(chars(k) <= 40, "{code}: keyword over 40 characters: {k}");
    }
    let words: std::collections::BTreeSet<&str> =
        keywords.iter().flat_map(|k| k.split_whitespace()).collect();
    assert!(words.len() <= 21, "{code}: {} keyword words", words.len());
    let copyright = field("Copyright and trademark info");
    assert!(chars(copyright) <= 200, "{code}: copyright line too long");
    assert!(copyright.starts_with("\u{a9} "), "{code}: {copyright}");
    // The numbers the listing states are the code's.
    let notes = crate::notes::model::MAX_NOTES.to_string();
    let clear = crate::security::clipboard::CLIPBOARD_CLEAR_AFTER
        .as_secs()
        .to_string();
    for (what, number) in [("note limit", &notes), ("clipboard delay", &clear)] {
        assert!(
            description.contains(number.as_str()),
            "{code}: the {what} {number} is not stated"
        );
    }
    assert!(
        description.contains(".agasec"),
        "{code}: the exchange file is not named"
    );
    assert!(
        description.contains("TPM 2.0"),
        "{code}: TPM 2.0 is not named"
    );
}

/// Every language's Store listing is there, and every field fits the limit
/// Partner Center puts on it (`REL-05`, 2026-12-06; the limits and their
/// sources are in the file's owner section).
///
/// Characters are counted as Unicode scalar values. The description is plain
/// text with no URL or markup ("Do not include HTML, code snippets, or URLs in
/// the description field"); features and keywords are one per line. The claims
/// the product does not make are refused in every language's English source,
/// and the numbers it does state are the code's own.
#[test]
fn the_store_listing_fits_the_fields_it_is_pasted_into() {
    let listings = store_listings();
    let codes: Vec<&str> = listings.iter().map(|(c, _)| c.as_str()).collect();
    let expected: Vec<&str> = crate::i18n::Lang::ALL.iter().map(|l| l.code()).collect();
    assert_eq!(
        codes, expected,
        "one listing per interface language, in order"
    );

    for (code, fields) in &listings {
        check_listing_limits(code, fields);
    }

    // The English listing claims nothing the product does not do; the
    // translations are reviewed against it (`packaging/translation-review/`).
    let english = &listings[0].1;
    let all: String = english
        .values()
        .cloned()
        .collect::<Vec<_>>()
        .join("\n")
        .to_lowercase();
    for claim in [
        "screenshot-proof",
        "cloud backup",
        "syncs",
        "recover your password",
        "password recovery",
        "two-factor authentication app",
        "military",
        "unbreakable",
        "decryptor",
    ] {
        assert!(!all.contains(claim), "the English listing claims {claim:?}");
    }
    for fact in [
        "no network code",
        "no sync",
        "nobody can recover the vault",
        "not a second factor",
        "cannot stop a camera",
        "deletes the vault",
        "has not undergone an independent security audit",
        "no software can be guaranteed free of vulnerabilities",
    ] {
        assert!(
            all.contains(fact),
            "the English listing no longer says {fact:?}"
        );
    }
    // Disclaimer 2 (2026-12-07) in every language's description, by the words
    // its translation uses for "independent security audit"
    // (`packaging/translation-review/<code>.md` checks the rest of the
    // sentence against the English).
    for (code, audit) in [
        ("en", "independent security audit"),
        ("es", "auditoría de seguridad independiente"),
        ("uk", "незалежного аудиту безпеки"),
        ("de", "unabhängigen Sicherheitsaudit"),
        ("it", "audit di sicurezza indipendente"),
        ("ja", "独立したセキュリティ監査"),
    ] {
        let (_, fields) = listings
            .iter()
            .find(|(c, _)| c == code)
            .unwrap_or_else(|| panic!("no {code} listing"));
        assert!(
            fields.get("Description").is_some_and(|d| d.contains(audit)),
            "{code}: the description no longer says the app is not independently audited"
        );
    }
}

/// The user-responsibility statement (owner's instruction, 2026-12-07) is in
/// every language's Store description, by its three parts: the publisher has
/// no access; a forgotten master password or a lost backup password or
/// recovery code is unrecoverable by anyone, the publisher included; the
/// device and the Windows account are the user's to keep secure.
#[test]
fn every_description_states_the_users_responsibility() {
    let listings = store_listings();
    let codes: Vec<&str> = listings.iter().map(|(c, _)| c.as_str()).collect();
    let expected: Vec<&str> = crate::i18n::Lang::ALL.iter().map(|l| l.code()).collect();
    assert_eq!(codes, expected, "one listing per interface language");
    for (code, parts) in [
        (
            "en",
            [
                "The publisher has no access to your notes, passwords or keys.",
                "cannot be recovered by anyone, including the publisher.",
                "Keeping your device and your Windows account secure is your responsibility.",
            ],
        ),
        (
            "es",
            [
                "El editor no tiene acceso a tus notas, contraseñas ni claves.",
                "nadie podrá recuperar esos datos, tampoco el editor.",
                "Mantener seguros tu dispositivo y tu cuenta de Windows es responsabilidad tuya.",
            ],
        ),
        (
            "uk",
            [
                "Видавець не має доступу до ваших нотаток, паролів чи ключів.",
                "ці дані не зможе відновити ніхто, зокрема й видавець.",
                "За безпеку вашого пристрою й облікового запису Windows відповідаєте ви.",
            ],
        ),
        (
            "de",
            [
                "Der Herausgeber hat keinen Zugriff auf Ihre Notizen, Passwörter oder Schlüssel.",
                "kann niemand diese Daten wiederherstellen, auch nicht der Herausgeber.",
                "Für die Sicherheit Ihres Geräts und Ihres Windows-Kontos sind Sie selbst verantwortlich.",
            ],
        ),
        (
            "it",
            [
                "L\u{2019}editore non ha accesso alle tue note, password o chiavi.",
                "nessuno potrà recuperare quei dati, nemmeno l\u{2019}editore.",
                "La sicurezza del tuo dispositivo e del tuo account Windows è una tua responsabilità.",
            ],
        ),
        (
            "ja",
            [
                "発行元は、あなたのノート、パスワード、鍵にアクセスできません。",
                "そのデータは発行元を含め誰にも復元できません。",
                "お使いのデバイスと Windows アカウントの安全を守るのは、ご自身の責任です。",
            ],
        ),
    ] {
        let description = listings
            .iter()
            .find(|(c, _)| c == code)
            .and_then(|(_, fields)| fields.get("Description"))
            .unwrap_or_else(|| panic!("no {code} description"));
        for part in parts {
            assert!(
                description.contains(part),
                "{code}: the description no longer carries the user-responsibility statement ({part:?})"
            );
        }
    }
}

/// `DIS-01` (owner's decision (a), 2026-12-08): the two disclaimers that lived
/// only in the owner's own terms until `LIC-03` deleted them are stated in
/// every listing description — free and without support or any obligation to
/// update (disclaimer 6), and the lawfulness of encryption software is the
/// user's to check (disclaimer 4). The English is the approved wording of the
/// 2026-12-07 terms, sections 8 and 12, word for word.
#[test]
fn dis_01_every_description_carries_the_two_disclaimers() {
    let listings = store_listings();
    let codes: Vec<&str> = listings.iter().map(|(c, _)| c.as_str()).collect();
    let expected: Vec<&str> = crate::i18n::Lang::ALL.iter().map(|l| l.code()).collect();
    assert_eq!(codes, expected, "one listing per interface language");
    for (code, parts) in [
        (
            "en",
            [
                "The app is free and is provided without support.",
                "The author has no obligation to provide support, updates, fixes or any particular feature, or to keep the app available.",
                "You are responsible for making sure that possessing and using encryption software is lawful where you are.",
            ],
        ),
        (
            "es",
            [
                "La app es gratuita y se ofrece sin soporte.",
                "El autor no tiene obligación de ofrecer soporte, actualizaciones, correcciones",
                "Eres responsable de asegurarte de que poseer y usar software de cifrado es legal donde estás.",
            ],
        ),
        (
            "uk",
            [
                "Застосунок безкоштовний і надається без підтримки.",
                "Автор не зобов\u{2019}язаний надавати підтримку, оновлення, виправлення",
                "Ви відповідаєте за те, щоб володіння програмами шифрування та їх використання були законними",
            ],
        ),
        (
            "de",
            [
                "Die App ist kostenlos und wird ohne Support bereitgestellt.",
                "Der Autor ist nicht verpflichtet, Support, Updates, Fehlerbehebungen",
                "Sie sind dafür verantwortlich, dass Besitz und Nutzung von Verschlüsselungssoftware",
            ],
        ),
        (
            "it",
            [
                "L\u{2019}app è gratuita ed è fornita senza assistenza.",
                "L\u{2019}autore non ha alcun obbligo di fornire assistenza, aggiornamenti, correzioni",
                "Sei responsabile di verificare che possedere e usare software di crittografia sia legale",
            ],
        ),
        (
            "ja",
            [
                "このアプリは無料で、サポートなしで提供されます。",
                "作者には、サポート、更新、修正、特定の機能を提供する義務も",
                "暗号化ソフトウェアの所持と使用があなたのいる場所で合法であることを確認するのは、ご自身の責任です。",
            ],
        ),
    ] {
        let description = listings
            .iter()
            .find(|(c, _)| c == code)
            .and_then(|(_, fields)| fields.get("Description"))
            .unwrap_or_else(|| panic!("no {code} description"));
        for part in parts {
            assert!(
                description.contains(part),
                "{code}: the description no longer carries a DIS-01 disclaimer ({part:?})"
            );
        }
    }
}

/// The line under which a translation-review file is generated; everything
/// above it is the reviewer's notes, kept as written.
const REVIEW_MARKER: &str =
    "<!-- Generated below by release::translation_review; do not edit by hand. -->";

/// A table cell: one line, with the table's own delimiter escaped.
fn review_cell(s: &str) -> String {
    s.replace('|', "\\|").replace('\n', "<br>")
}

/// The generated part of `packaging/translation-review/<code>.md`: every
/// catalogue key with its English and its translation side by side, then the
/// language's Store listing beside the English one.
fn translation_review(lang: crate::i18n::Lang) -> String {
    use std::fmt::Write as _;
    let code = lang.code();
    let english = crate::i18n::en_catalogue().entries();
    let translated = lang.catalogue().entries();
    let mut out = String::new();
    let _ = writeln!(out, "{REVIEW_MARKER}\n");
    let _ = writeln!(
        out,
        "## The catalogue — {} keys\n\nFrom `src/i18n/en.rs` and `src/i18n/{code}.rs`, in catalogue order. \
         A plural lists each form the language uses (one, few, many, other) on a line of its own.\n",
        english.len()
    );
    let _ = writeln!(
        out,
        "| Key | English | {} |\n|---|---|---|",
        lang.native_name()
    );
    for ((key, en), (key2, tr)) in english.iter().zip(&translated) {
        assert_eq!(key, key2, "the catalogues list their keys in one order");
        let join = |forms: &[&str]| {
            if forms.len() == 1 {
                review_cell(forms[0])
            } else {
                ["one", "few", "many", "other"]
                    .iter()
                    .zip(forms)
                    .filter(|(_, f)| !f.is_empty())
                    .map(|(form, f)| format!("*{form}:* {}", review_cell(f)))
                    .collect::<Vec<_>>()
                    .join("<br>")
            }
        };
        let _ = writeln!(out, "| `{key}` | {} | {} |", join(en), join(tr));
    }
    let listings = store_listings();
    let fields = |c: &str| {
        listings
            .iter()
            .find(|(lc, _)| lc == c)
            .map_or_else(|| panic!("no {c} listing"), |(_, f)| f.clone())
    };
    let (en_fields, tr_fields) = (fields("en"), fields(code));
    let _ = writeln!(
        out,
        "\n## The Store listing\n\nFrom `packaging/STORE_LISTING.md`: each field in English, then in {}.\n",
        lang.native_name()
    );
    for (name, en) in &en_fields {
        let tr = tr_fields.get(name).map_or("", String::as_str);
        let _ = writeln!(
            out,
            "### {name}\n\nEnglish:\n\n```text\n{en}\n```\n\n{}:\n\n```text\n{tr}\n```\n",
            lang.native_name()
        );
    }
    out
}

/// The six translation-review files reproduce the catalogues and the Store
/// listing exactly as they stand (`I18N-02`). A string changed in a catalogue
/// or in the listing without regenerating its review file fails here: the
/// file a reviewer reads is the text the user sees, never an older one.
///
/// Regenerate with
/// `AGAMEMLOCK_WRITE_REVIEW=1 cargo test --frozen --bin agamemlock translation_review_files`;
/// the notes above [`REVIEW_MARKER`] are kept.
#[test]
fn the_translation_review_files_are_current() {
    for lang in crate::i18n::Lang::ALL
        .iter()
        .copied()
        .filter(|l| *l != crate::i18n::Lang::En)
    {
        let rel = format!("packaging/translation-review/{}.md", lang.code());
        let generated = translation_review(lang);
        let path = repo_root().join(&rel);
        // Compared as LF, for the reason `store_listings` gives: the generated
        // text is LF, and a Windows checkout of the file is CRLF.
        let existing = std::fs::read_to_string(&path)
            .unwrap_or_default()
            .replace("\r\n", "\n");
        let notes = existing
            .split(REVIEW_MARKER)
            .next()
            .unwrap_or("")
            .to_owned();
        if std::env::var_os("AGAMEMLOCK_WRITE_REVIEW").is_some() {
            let notes = if notes.trim().is_empty() {
                format!("# Translation review — {}\n\n", lang.native_name())
            } else {
                notes
            };
            std::fs::create_dir_all(path.parent().expect("a parent"))
                .expect("the review directory");
            std::fs::write(&path, format!("{notes}{generated}")).expect("the review file");
            continue;
        }
        let tail = existing.find(REVIEW_MARKER).map_or("", |i| &existing[i..]);
        assert!(
            tail == generated,
            "{rel} is not the current catalogue and listing: regenerate it (see this test's docs)"
        );
        assert!(
            notes.contains("## Review"),
            "{rel} has no review notes above the generated part"
        );
    }
}

/// The emergency decryptor is an owner-only artefact: built by CI, uploaded for
/// the owner, and in no package and no user-facing text.
///
/// Replaces `the_emergency_decryptor_ships_in_every_channel` (intentionally,
/// `REL-01`, 2026-12-06). The owner decided that the Microsoft Store is the only
/// channel and that `agamemlock-decrypt.exe` is not distributed to users: no
/// user-facing, Store or privacy text may promise it. So the property inverts
/// for the package and the interface, and what stays is that the owner always
/// gets it — the release workflow uploads it for both architectures, the CI dev
/// build for x64, and it still builds on every commit.
#[test]
fn the_emergency_decryptor_is_an_owner_artefact_only() {
    let decryptor = concat!("agamemlock-", "decrypt");

    // Not in the package: no execution alias, nothing copied into the layout.
    let manifest = read("packaging/msix/AppxManifest.xml");
    for (i, line) in manifest.lines().enumerate() {
        let code = line.trim_start();
        let in_package = (code.starts_with('<') && code.contains(decryptor))
            || code.contains("windows.appExecutionAlias");
        assert!(
            !in_package,
            "AppxManifest.xml:{} puts the decryptor in the package: {line}",
            i + 1
        );
    }
    let script = read("packaging/msix/build-msix.ps1");
    for (i, line) in script.lines().enumerate() {
        if line.trim_start().starts_with('#') {
            continue;
        }
        assert!(
            !line.contains(decryptor),
            "build-msix.ps1:{} copies the decryptor into the package: {line}",
            i + 1
        );
    }

    // In no user-facing text, in any language.
    for lang in crate::i18n::Lang::ALL {
        let code = lang.code();
        let catalogue = read(&format!("src/i18n/{code}.rs"));
        for (i, line) in catalogue.lines().enumerate() {
            if line.trim_start().starts_with("//") {
                continue;
            }
            assert!(
                !line.contains(decryptor),
                "src/i18n/{code}.rs:{} promises the decryptor to users: {line}",
                i + 1
            );
        }
    }
    for store_text in ["packaging/PRIVACY.md", "packaging/STORE_LISTING.md"] {
        assert!(
            !read(store_text).contains(decryptor),
            "{store_text} promises the decryptor to users"
        );
    }

    // …and the owner always gets it, for both architectures.
    let release = read(".github/workflows/release.yml");
    for artefact in ["agamemlock-decrypt-x64.exe", "agamemlock-decrypt-arm64.exe"] {
        assert!(
            release.contains(artefact),
            "the release workflow no longer uploads {artefact} for the owner"
        );
    }
    assert!(
        read(".github/workflows/ci.yml").contains("target/release/agamemlock-decrypt.exe"),
        "the CI dev build no longer uploads the decryptor for the owner"
    );
}

/// The installer channel and the GPG signing are gone, and nothing still names
/// them as if they were there (`REL-01`, 2026-12-06).
///
/// The four files are absent, and no workflow, packaging file, build file or
/// source line names any of them, the installer's output or its compiler. The
/// documents may say that they were removed — the README's previously-used
/// inventory says why — but none may name a file that no longer exists as if
/// it did, so the scan covers them too, apart from that record.
#[test]
fn no_installer_or_gpg_remnant_is_referenced_anywhere() {
    // Built by concatenation so the needles do not match this file.
    let gone = [
        concat!("packaging/windows/", "installer.iss"),
        concat!("packaging/windows/", "build-release.ps1"),
        concat!("packaging/windows/", "sign-release.ps1"),
        concat!("roman_public", ".gpg"),
    ];
    for rel in gone {
        assert!(!exists(rel), "{rel} is back");
    }
    assert!(
        !exists("packaging/windows"),
        "packaging/windows/ is back; the installer channel was removed"
    );
    let needles = [
        concat!("installer", ".iss"),
        concat!("build-release", ".ps1"),
        concat!("sign-release", ".ps1"),
        concat!("roman_public", ".gpg"),
        concat!("setup", ".exe"),
        concat!("ISCC", ".exe"),
        concat!("inno", "setup"),
        concat!("SHA256", "SUMS"),
        concat!("SUS", "-01"),
        concat!("SUS", "-02"),
        concat!("proposed for", " removal"),
    ];
    let mut files: Vec<String> = vec![
        "Cargo.toml".into(),
        "build.rs".into(),
        ".gitignore".into(),
        "README.md".into(),
        "ARCHITECTURE.md".into(),
    ];
    for dir in [".github/workflows", "packaging", "packaging/msix", ".cargo"] {
        for entry in std::fs::read_dir(repo_root().join(dir))
            .expect("directory must be readable")
            .flatten()
        {
            if entry.path().is_file() {
                files.push(format!("{dir}/{}", entry.file_name().to_string_lossy()));
            }
        }
    }
    files.extend(
        rust_sources_under_src()
            .into_iter()
            .filter(|rel| rel != "release.rs")
            .map(|rel| format!("src/{rel}")),
    );
    let mut scanned = 0;
    for rel in &files {
        let Ok(text) = std::fs::read_to_string(repo_root().join(rel)) else {
            continue;
        };
        scanned += 1;
        // The README's previously-used inventory is the record of what was
        // removed and why; it may name the removed channel.
        let text = if rel == "README.md" {
            let lower = text.to_lowercase();
            let start = lower.find("previously used").unwrap_or(text.len());
            let end = text[start..]
                .find("\n## ")
                .map_or(text.len(), |at| start + at);
            format!("{}{}", &text[..start], &text[end..])
        } else {
            text
        };
        let lower = text.to_lowercase();
        for needle in needles {
            assert!(
                !lower.contains(&needle.to_lowercase()),
                "{rel} still names {needle:?}; the installer and the GPG signing \
                 were removed (`REL-01`)"
            );
        }
    }
    assert!(scanned >= 20, "only {scanned} files were scanned");
}

/// Networking crates: every crate whose job is network I/O, sockets, DNS, HTTP
/// or TLS. A name here that appears in `Cargo.lock` fails
/// [`nothing_in_the_application_can_network`] unless [`NETWORK_ALLOWED`] names
/// it with its reason.
const NETWORK_CRATES: [&str; 37] = [
    "async-net",
    "async-tungstenite",
    "attohttpc",
    "curl",
    "curl-sys",
    "h2",
    "h3",
    "hickory-proto",
    "hickory-resolver",
    "http",
    "http-body",
    "httparse",
    "hyper",
    "hyper-rustls",
    "hyper-tls",
    "hyper-util",
    "isahc",
    "mio",
    "minreq",
    "native-tls",
    "openssl",
    "openssl-sys",
    "quinn",
    "reqwest",
    "rustls",
    "socket2",
    "surf",
    "tokio",
    "tokio-rustls",
    "trust-dns-proto",
    "trust-dns-resolver",
    "tungstenite",
    "uds_windows",
    "ureq",
    "url",
    "webbrowser",
    "webpki-roots",
];

/// The networking crates `Cargo.lock` may hold, each with why it cannot reach
/// the network from this application, and whether it is compiled into the
/// shipped binaries (`TST-01`; ARCHITECTURE.md §14 and §16).
///
/// * `url` and `webbrowser` **are** shipped, in the GUI binary: `egui-winit`
///   declares `webbrowser` unconditionally and `url` comes with it. Both are
///   inert — nothing in `src/` hands either a string
///   (`app::tests::nothing_in_this_application_opens_a_url`); `webbrowser`
///   would only start the user's browser, which this application never asks it
///   to, and `url` is a parser that opens nothing.
/// * `async-net` and `uds_windows` are in `Cargo.lock` only through `zbus`, the
///   D-Bus client of the Linux file dialog and accessibility stack, and are
///   compiled into **neither** shipped Windows binary — which the test checks
///   against the shipped set the notices list.
const NETWORK_ALLOWED: [(&str, bool); 4] = [
    ("url", true),
    ("webbrowser", true),
    ("async-net", false),
    ("uds_windows", false),
];

/// `TST-01`: nothing in this application can reach the network, and a change
/// that would let it fails here.
///
/// Three things are scanned, because the rule can be broken in three places:
///
/// * **the MSIX manifest** declares the capability `runFullTrust` and nothing
///   else — no `internetClient`, no `privateNetworkClientServer`, no device
///   capability. The capability list is the part of the package a user can read
///   without trusting the code;
/// * **`Cargo.lock`** holds no crate in [`NETWORK_CRATES`] that
///   [`NETWORK_ALLOWED`] does not name, and the allowed ones that are not meant
///   to ship are absent from the shipped set (the crates the notices list,
///   which `notices::generate` holds to `cargo tree` for both targets);
/// * **the application's own source** — every `.rs` file under `src/`, and
///   `Cargo.toml`'s Windows API features — names no socket or HTTP API:
///   `std::net`, WinSock, WinHTTP, WinINet or the WinRT HTTP client.
#[test]
fn nothing_in_the_application_can_network() {
    // The manifest: exactly one capability.
    let manifest = read("packaging/msix/AppxManifest.xml");
    let mut capabilities = Vec::new();
    for line in manifest.lines() {
        let code = line.trim_start();
        if !code.starts_with('<') || code.starts_with("<!--") {
            continue;
        }
        let tag = code
            .trim_start_matches('<')
            .split(|c: char| c.is_whitespace() || c == '>' || c == '/')
            .next()
            .unwrap_or("");
        if tag.ends_with("Capability") {
            let name = code
                .split("Name=\"")
                .nth(1)
                .and_then(|rest| rest.split('"').next())
                .unwrap_or("");
            capabilities.push(format!("{tag} {name}"));
        }
    }
    assert_eq!(
        capabilities,
        vec!["rescap:Capability runFullTrust".to_owned()],
        "AppxManifest.xml must declare runFullTrust and no other capability"
    );

    // Cargo.lock: no networking crate outside the allow-list.
    let lock = read("Cargo.lock");
    let locked: Vec<&str> = lock
        .lines()
        .filter_map(|l| l.strip_prefix("name = \""))
        .filter_map(|rest| rest.strip_suffix('"'))
        .collect();
    assert!(locked.len() > 100, "Cargo.lock was not read");
    for name in &locked {
        if NETWORK_CRATES.contains(name) {
            assert!(
                NETWORK_ALLOWED.iter().any(|(allowed, _)| allowed == name),
                "Cargo.lock now holds the networking crate {name:?}. AgamemLock has \
                 no network code; a crate that adds some is a decision for the \
                 owner, recorded in NETWORK_ALLOWED with its reason"
            );
        }
    }
    let notices = read("THIRD-PARTY-NOTICES.txt");
    for (name, ships) in NETWORK_ALLOWED {
        let shipped = notices.lines().any(|l| {
            l.strip_prefix(name)
                .and_then(|rest| rest.strip_prefix(' '))
                .is_some_and(|v| v.chars().next().is_some_and(|c| c.is_ascii_digit()))
        });
        assert_eq!(
            shipped, ships,
            "{name}: compiled into the shipped binaries is {shipped}, NETWORK_ALLOWED says {ships}"
        );
    }

    // The source: no socket or HTTP API. Needles built by concatenation so
    // this file does not match itself.
    let apis = [
        concat!("std::", "net"),
        concat!("Tcp", "Stream"),
        concat!("Tcp", "Listener"),
        concat!("Udp", "Socket"),
        concat!("ToSocket", "Addrs"),
        concat!("Win32_", "Networking"),
        concat!("Win32::", "Networking"),
        concat!("WSA", "Startup"),
        concat!("win", "sock"),
        concat!("Win", "Http"),
        concat!("win", "http"),
        concat!("Win", "Inet"),
        concat!("win", "inet"),
        concat!("Internet", "Open"),
        concat!("Web::", "Http"),
        concat!("URLDownload", "ToFile"),
        concat!("ws2", "_32"),
        concat!("ws2", "def"),
    ];
    // This file is left out: it names the APIs to forbid them.
    let mut files: Vec<String> = rust_sources_under_src()
        .into_iter()
        .filter(|rel| rel != "release.rs")
        .map(|rel| format!("src/{rel}"))
        .collect();
    assert!(files.len() > 50, "only {} sources", files.len());
    files.push("Cargo.toml".to_owned());
    files.push("build.rs".to_owned());
    for rel in &files {
        let text = read(rel);
        for (i, line) in text.lines().enumerate() {
            for api in apis {
                assert!(
                    !line.contains(api),
                    "{rel}:{} names {api:?}, a network API. AgamemLock has no \
                     network code (TST-01).\n  {line}",
                    i + 1
                );
            }
        }
    }
}

/// Every Partner Center placeholder in the MSIX manifest is one the build script
/// knows how to explain.
///
/// The manifest cannot build as it stands, on purpose: three values belong to the
/// owner's Partner Center account and cannot be invented. What makes that a
/// useful failure rather than an annoying one is that `build-msix.ps1` names each
/// placeholder *and the Partner Center field it comes from* before anything is
/// compiled. A placeholder the script does not know about would produce a
/// makeappx error about malformed XML instead.
///
/// This test keeps working after the owner fills the values in: it asserts that
/// every placeholder present is explained, not that any are present.
#[test]
fn every_identity_placeholder_is_explained_by_the_build_script() {
    let manifest = read("packaging/msix/AppxManifest.xml");
    let script = read("packaging/msix/build-msix.ps1");
    let marker = concat!("__PARTNER", "_CENTER_");

    let mut found = 0usize;
    for line in manifest.lines() {
        let mut rest = line;
        while let Some(at) = rest.find(marker) {
            let token: String = rest[at..]
                .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                .next()
                .unwrap_or_default()
                .to_owned();
            found += 1;
            assert!(
                script.contains(&token),
                "AppxManifest.xml uses {token} but build-msix.ps1 does not \
                 explain it. A placeholder the build script cannot name produces \
                 a makeappx error instead of a sentence telling the owner which \
                 Partner Center field to look at."
            );
            rest = &rest[at + marker.len()..];
        }
    }
    // The gate must actually be wired up, whether or not any placeholder is
    // still outstanding.
    assert!(
        script.contains("$Placeholders") && script.contains("has no identity yet"),
        "build-msix.ps1 no longer refuses to build a package with no identity"
    );
    // A manifest with placeholders left in must have at least the three the
    // Store cannot do without; a manifest with none is a filled-in one.
    assert!(
        found == 0 || found >= 3,
        "expected either no placeholders or all three identity fields, found {found}"
    );
}

/// The package declares exactly the languages the interface can be in.
///
/// The Store reads `<Resources>` as the languages a package supports: it offers
/// a listing for each and lets a shopper filter by them. The manifest declared
/// `en-us` alone after every catalogue had shipped, so the Store would have
/// presented a multilingual application as English-only, and nothing would
/// have noticed the next language added or removed either. Order matters for
/// one entry only: the first is the package's default, and English is the
/// selector's first and the fallback.
#[test]
fn the_manifest_declares_every_interface_language() {
    let manifest = read("packaging/msix/AppxManifest.xml");
    let declared: Vec<String> = manifest
        .lines()
        .filter_map(|l| l.trim_start().strip_prefix("<Resource Language=\""))
        .filter_map(|rest| rest.split('"').next())
        .map(str::to_ascii_lowercase)
        .collect();
    assert_eq!(
        declared.first().map(String::as_str),
        Some("en-us"),
        "the manifest's first <Resource> is the package default and must be English"
    );
    let primary: Vec<&str> = declared
        .iter()
        .map(|tag| tag.split('-').next().unwrap_or(tag))
        .collect();
    let interface: Vec<&str> = crate::i18n::Lang::ALL.iter().map(|l| l.code()).collect();
    assert_eq!(
        primary, interface,
        "AppxManifest.xml's <Resources> must list the interface languages \
         (i18n::Lang::ALL), each once and in the selector's order"
    );
}

/// The two documents that state the version state the one `Cargo.toml` builds.
///
/// `Cargo.toml` is the single source of truth: the MSIX `Identity/@Version`
/// and the release title are derived from it, and
/// `no_packaging_file_hardcodes_the_version` keeps every packaging file free of
/// a literal. `README.md`'s headline and `ARCHITECTURE.md`'s opening line are
/// the two places a person reads the version, and nothing held them to it.
#[test]
fn the_documents_state_the_version_cargo_builds() {
    let version = env!("CARGO_PKG_VERSION");
    let readme = read("README.md");
    let headline = readme
        .lines()
        .find(|l| l.starts_with("**Windows"))
        .expect("README.md's headline line is gone");
    assert!(
        headline.contains(&format!("v{version}**")),
        "README.md's headline does not state v{version}: {headline}"
    );
    assert!(
        read("ARCHITECTURE.md").contains(&format!("Version `{version}`.")),
        "ARCHITECTURE.md's opening line does not state Version `{version}`."
    );
}

// ─────────────────────────────────────────────────────────────────────────────
// The test harness does not reach a release build.
//
// `cargo build --release` never passes `--test`, so `cfg(test)` is false and
// rustc strips every `#[cfg(test)]` item before it type-checks anything. That is
// the whole guarantee, and it is sound. What is *not* guaranteed is that a
// test-only door carries the attribute at all: an ungated helper written for a
// test compiles, works, ships, and nothing in the suite notices. Two
// reconnaissance runs and eleven fix runs added doors of exactly this kind to
// production files, one at a time, each argued safe in its own review — always
// with the same word, and never with a check behind it.
//
// So the scanners below audit the argument rather than repeat it:
//
//   1. the set of doors is declared, and matches the source exactly;
//   2. no production line names the harness;
//   3. no production item is *named* like test scaffolding;
//   4. every test-only file is reached only through a `#[cfg(test)] mod`;
//   5. no Cargo feature can switch any of it on.
//
// Each reads the file **line by line** through `str::lines()`. `.gitattributes`
// exempts only `vendor/**` from end-of-line translation, so `src/` is checked out
// CRLF on Windows: a needle written with a literal newline matches nothing there,
// and three scanners in this repository have already been written that could
// never match on the one platform this application ships to.
// ─────────────────────────────────────────────────────────────────────────────

/// Every file under `src/` that exists only for the test binary, relative to
/// `src/`.
///
/// Declared rather than derived from the filenames, because the naming is a
/// convention and a convention is what the next file will not follow.
/// [`every_test_only_file_is_reached_only_through_a_cfg_test_module`] checks this
/// list against the `#[cfg(test)] mod` declarations in both directions, so a
/// test-only file wired in without the gate fails, and so does a file left here
/// after it became production code.
const TEST_ONLY_FILES: [&str; 23] = [
    "backup/secure_exchange_stress.rs",
    "docs.rs",
    "i18n/tests.rs",
    "notices/generate.rs",
    "release.rs",
    "security/wipe_stress.rs",
    "stress/alloc_probe.rs",
    "stress/config.rs",
    "stress/counters.rs",
    "stress/exchange_io.rs",
    "stress/hostile_fs.rs",
    "stress/jobs.rs",
    "stress/lock_machine.rs",
    "stress/machine_counter.rs",
    "stress/mod.rs",
    "stress/old_files.rs",
    "stress/recovery.rs",
    "stress/replay_and_names.rs",
    "stress/unlock_writes.rs",
    "stress/vault_decode.rs",
    "ui/device_loss.rs",
    "ui/identity_dialog_stress.rs",
    "ui/main_window_stress.rs",
];

/// Every test-only item a **production** file lets another module reach, as
/// `(file relative to src/, name)`.
///
/// The threshold is visibility, and it is the line that matters: a `#[cfg(test)]`
/// helper only its own file can see is a private detail of that file's tests,
/// while one marked `pub` or `pub(crate)` is a door — something another module
/// calls, and therefore something that has to be shown not to be callable from
/// production code. Every entry here is that second kind.
///
/// Six of them earn a word, because they are the ones an audit stops at:
///
/// * `vault::storage::decode_for_stress` — the vault decoder, reached without the
///   failed-attempt throttle. It is in `storage.rs` precisely so that
///   `only_the_authorized_files_call_the_vault_decryptor` does not have to grow
///   its list of authorised files for a test's convenience (#172's precedent,
///   restated by run 01). Being `#[cfg(test)]` is the whole of what keeps it from
///   becoming the unthrottled path that scanner exists to forbid.
/// * `platform::redirect_vault_dir`, `vault_dir_override` and
///   `adopt_vault_dir_override` — the vault directory itself, pointed somewhere
///   else. `vault_dir()` consults the override before anything, from a
///   `#[cfg(test)]` statement inside a production function body.
/// * `platform::machine_store::redirect_restore_attempts`,
///   `restore_attempts_override` and `adopt_restore_attempts_override` — the
///   same three doors, one layer over, for the machine-local store the Restore
///   attempt counter lives in. `machine_store::scope_in_force()` consults the
///   override before anything, from a `#[cfg(test)]` binding inside a
///   production function body — the same shape as `vault_dir()`, and private to
///   its own file, so it is not itself a door. A test build cannot resolve
///   `Scope::Machine` at all, so no test can reach the developer's real `HKCU`
///   even by forgetting to redirect; production has the opposite property and
///   for the same reason, since there is no override to consult and no way to
///   ask for one.
/// * `app::App::with_context` — the application as it stands once the
///   cryptographic self-test has passed, which since `R-06` is **not** what the
///   application constructs. `App::new` builds `App::verifying`, and the two
///   startup steps that open the vault file wait for `App::finish_startup`,
///   which the frame loop reaches after the self-test. A headless test has no
///   frames to wait for, so this gives it both halves at once. What keeps it
///   from being a second constructor nobody checks is that its *whole body* is
///   those two production functions, in that order: every test in this suite
///   therefore exercises exactly what startup runs, and the only thing left
///   untested is eframe's own `logic`-before-`ui` sequencing, which is vendored
///   and documented on the trait. What it must never grow is a third step of
///   its own — that would be production behaviour visible only to tests.
/// * `crypto::kdf::derivations_on_this_thread` — reads a counter that a
///   `#[cfg(test)]` statement in `derive_key` increments, which is the other
///   statement-level door of that shape.
/// * `security::session_lock::signal_session_lock_for_test` — sets the flag the
///   subclassed window procedure sets when Windows reports the session locked.
///   Everything between the Win32 notification and that flag is Windows-only
///   and cannot be executed here at all; what can be is what the application
///   does once it is set, which is the half that decides whether the vault is
///   sealed. Without the door there would be no test of `M-16` on any platform
///   this repository builds on. It sets one bit and reads nothing.
///   `signal_session_end_for_test` beside it is the same door for the end of
///   the session (`BUG-27`).
/// * `security::clipboard::exclusion_writes_on_this_thread` — the same shape
///   again, one layer over: a `#[cfg(test)]` statement inside
///   `write_excluded_from_history` increments a thread-local, and this reads it.
///   It exists because `M-03`'s claim — every write through the copy channel
///   carries the Windows exclusion formats — has a half that can be proved on
///   this platform (the copy reaches the function that sets them) and a half
///   that cannot (that Windows then honours them). The counter is the first
///   half. It counts attempts, never decides anything, and nothing production
///   reads it.
/// * `security::autolock::AUTO_LOCK_TIMEOUT` — the only entry here that is not a
///   function.
/// * `security::crash_guard::is_registered` — whether a buffer is in the table
///   the crash wipe zeroes (`PRIV-01`). Read-only; it opens nothing but the
///   answer, and `#[cfg(test)]` on the function keeps it out of every build that
///   ships. `memlock`'s tests use it to pin that every locked buffer is a
///   registered secret until it is unlocked.
/// * `security::autolock::overdue_for_test` — a countdown that ran out a given
///   while ago. `M-10`'s bound is thirty seconds of real time, so a test that
///   reached it by waiting would be a test nobody runs.
/// * `security::single_instance::Acquisition::into_guard` — collapses the three
///   answers `acquire` returns into an `Option`, discarding *why* there is no
///   guard. What it opens is the one reading production code must never make:
///   `AlreadyRunning` and `Unavailable` mean opposite things to `main()`, which
///   exits on the first and starts on the second, so an `Option` it could reach
///   is how that distinction would go missing with nothing going red. What keeps
///   it shut is `#[cfg(test)]` on the method itself — and `main()` is the only
///   production caller there is, so the compiler enforces it rather than a
///   convention. What it is *for* is the stress harness's child process and the
///   two mutex tests, each of which needs one bit: do I hold it.
/// * `vault::storage::adopt_rewritten` — derives a session key again from a
///   rewritten container's header. Production stopped calling it at `OPT-01`:
///   the three rewrites hand back the key they encoded under, and calling this
///   after them was a second 256 MiB Argon2id run for a key already in hand.
///   What keeps it shut is `#[cfg(test)]` on the function, so a production
///   call does not compile, and
///   `jobs::tests::opt_01_no_rewrite_derives_the_new_key_a_second_time`. Tests
///   use it to model a vault rewritten elsewhere, whose key is not in hand.
/// * `i18n::override_catalogue` — paints the calling thread in a catalogue that
///   is not a shipped language: the fit test's pseudo-locale, a copy of English
///   about 40 % longer with accents. What it opens is a catalogue production
///   never ships; what keeps it shut is `#[cfg(test)]` on the function and the
///   override being thread-local, so it changes nothing outside the test that
///   set it.
/// * `i18n::en_catalogue` — hands a test the English catalogue to compare a
///   language with, or to make the pseudo-language from; read-only, and
///   `#[cfg(test)]` keeps it out of every build that ships.
/// * `ui::file_window::asked_for` — reads which operation is waiting for a file
///   (`SEC-03`). Read-only.
/// * `ui::file_window::answer_for_test` — answers Windows' file window in the
///   user's place. The window itself needs a desktop and somebody at it; what it
///   opens is only the answer, and everything done with one is the production
///   `take_answer`.
const TEST_ONLY_DOORS: [(&str, &str); 32] = [
    ("app.rs", "copied_text_of"),
    ("app.rs", "settle_pending_job"),
    ("app.rs", "settled"),
    ("app.rs", "test_context"),
    ("app.rs", "window_rect"),
    ("app.rs", "with_context"),
    ("crypto/kdf.rs", "derivations_on_this_thread"),
    ("i18n/mod.rs", "en_catalogue"),
    ("i18n/mod.rs", "override_catalogue"),
    ("jobs.rs", "for_test"),
    // `IdentityKeypair::generate`: `try_generate` with the entropy failure
    // turned into a panic, for tests only (`M-18`); production code has no
    // way to call it.
    ("notes/model.rs", "generate"),
    (
        "platform/machine_store.rs",
        "adopt_restore_attempts_override",
    ),
    ("platform/machine_store.rs", "redirect_restore_attempts"),
    ("platform/machine_store.rs", "restore_attempts_override"),
    ("platform/mod.rs", "adopt_vault_dir_override"),
    ("platform/mod.rs", "redirect_vault_dir"),
    ("platform/mod.rs", "vault_dir_override"),
    ("security/autolock.rs", "AUTO_LOCK_TIMEOUT"),
    ("security/autolock.rs", "expired_for_test"),
    ("security/autolock.rs", "overdue_for_test"),
    ("security/clipboard.rs", "exclusion_writes_on_this_thread"),
    (
        "security/clipboard.rs",
        "recovery_code_writes_on_this_thread",
    ),
    ("security/crash_guard.rs", "is_registered"),
    ("security/session_lock.rs", "signal_session_end_for_test"),
    ("security/session_lock.rs", "signal_session_lock_for_test"),
    ("security/single_instance.rs", "into_guard"),
    ("ui/file_window.rs", "answer_for_test"),
    ("ui/file_window.rs", "asked_for"),
    ("ui/note_editor.rs", "editor_id_for_test"),
    ("ui/window.rs", "fit_of"),
    ("vault/storage.rs", "adopt_rewritten"),
    ("vault/storage.rs", "decode_for_stress"),
];

/// Words that mark a name as belonging to the test harness.
///
/// Matched case-insensitively as a substring against a declared item's name, plus
/// a `test_` prefix. This is the half of the audit that catches a door nobody has
/// declared yet: it cannot know what a future helper does, only that a name out
/// of the harness's own vocabulary sitting outside `#[cfg(test)]` is either a door
/// that forgot the gate or a production item that wants a different name.
const HARNESS_VOCABULARY: [&str; 7] = [
    "stress", "probe", "for_test", "fixture", "harness", "mock", "dummy",
];

/// What a production line may not say, however it is reached.
///
/// Every needle is built by `concat!` so that writing the list does not make the
/// scanner find itself — the same device `no_workflow_references_a_signing_secret`
/// and the `src/` scanners use.
fn harness_needles() -> [String; 5] {
    [
        // The harness's environment variables. Reading one from production code
        // would make a release build's behaviour depend on the environment it was
        // started in, which is the one thing a vault must never do.
        concat!("AGAMEMLOCK", "_STRESS").to_owned(),
        // The allocation probe is a `#[global_allocator]`, so were it ever
        // reachable it would sit under *every* allocation the binary makes.
        concat!("alloc", "_probe").to_owned(),
        concat!("largest_allocation", "_during").to_owned(),
        // Any path into the harness module tree.
        concat!("stress", "::").to_owned(),
        // …and the attribute itself, which belongs in exactly one file.
        concat!("#[global", "_allocator]").to_owned(),
    ]
}

/// One `mod …;` declaration, as the scanners need to see it.
struct ModuleDeclaration {
    line: usize,
    name: String,
    /// The `#[path = "…"]` it carries, if any.
    path_attr: Option<String>,
    /// Whether it carries `#[cfg(test)]`.
    gated: bool,
}

/// Tracks whether the scanner is inside a string literal or a block comment, so
/// that braces inside either are not counted.
///
/// This matters far more than it looks. `format!("{x}")`, `"\u{21A9}"` and
/// `assert!(…, "{a} rows")` put unbalanced braces in string literals on hundreds
/// of lines in this tree, and several assertion messages are one string literal
/// continued across lines with a trailing backslash — so the state has to be
/// carried from one line to the next. A brace counter without this would lose its
/// depth at the first `format!` and report the rest of the file as whatever it
/// happened to be at that point.
#[derive(Default)]
struct Literals {
    string: bool,
    /// Inside a raw string (`r"…"`, `r#"…"#`), with the number of `#` that
    /// closes it. A raw string has no escapes, so `r"C:\dir\"` ends at its
    /// last quote; reading it as an ordinary string took that quote for an
    /// escaped one and inverted every line after it (`ui/window.rs`).
    raw: Option<usize>,
    block_comment: bool,
}

impl Literals {
    /// The code part of `line`: comments and the contents of string and character
    /// literals removed, with the state carried into the next line.
    fn code_of(&mut self, line: &str) -> String {
        let chars: Vec<char> = line.chars().collect();
        let mut code = String::new();
        let mut i = 0;
        while i < chars.len() {
            let c = chars[i];
            if self.block_comment {
                if c == '*' && chars.get(i + 1) == Some(&'/') {
                    self.block_comment = false;
                    i += 2;
                } else {
                    i += 1;
                }
                continue;
            }
            if let Some(hashes) = self.raw {
                if c == '"'
                    && chars[i + 1..]
                        .iter()
                        .take(hashes)
                        .filter(|h| **h == '#')
                        .count()
                        == hashes
                {
                    self.raw = None;
                    i += 1 + hashes;
                } else {
                    i += 1;
                }
                continue;
            }
            if self.string {
                if c == '\\' {
                    i += 2;
                    continue;
                }
                if c == '"' {
                    self.string = false;
                }
                i += 1;
                continue;
            }
            if c == '/' && chars.get(i + 1) == Some(&'/') {
                break;
            }
            if c == '/' && chars.get(i + 1) == Some(&'*') {
                self.block_comment = true;
                i += 2;
                continue;
            }
            if c == 'r'
                && !chars[..i]
                    .last()
                    .is_some_and(|p| p.is_alphanumeric() && *p != 'b' || *p == '_')
            {
                let hashes = chars[i + 1..].iter().take_while(|h| **h == '#').count();
                if chars.get(i + 1 + hashes) == Some(&'"') {
                    self.raw = Some(hashes);
                    i += 2 + hashes;
                    continue;
                }
            }
            if c == '"' {
                self.string = true;
                i += 1;
                continue;
            }
            if c == '\'' {
                i += character_literal_len(&chars[i..]);
                continue;
            }
            code.push(c);
            i += 1;
        }
        code
    }
}

/// The length of the character literal starting at `rest[0] == '\''`, or 1 when
/// that quote opens a lifetime rather than a literal.
///
/// `'{'` is a character literal in this tree (`security::tpm`), and a lifetime
/// (`'a`, `'static`) is a bare quote with no partner. Confusing the two would
/// either swallow the rest of a line or count a brace that is not there.
fn character_literal_len(rest: &[char]) -> usize {
    let mut i = 1;
    if rest.get(i) == Some(&'\\') {
        i += 1;
        if rest.get(i) == Some(&'u') {
            // `'\u{21A9}'`: run to the closing brace of the escape.
            while i < rest.len() && rest[i] != '}' {
                i += 1;
            }
        }
    }
    if i < rest.len() {
        i += 1;
    }
    if rest.get(i) == Some(&'\'') {
        i + 1
    } else {
        1
    }
}

/// A string literal of production code, as [`production_literals`] finds it.
pub(crate) struct Literal {
    /// The line it starts on, counted from 0.
    pub line: usize,
    /// Its value: escapes decoded and continued lines joined, as the compiled
    /// program has it.
    pub text: String,
    /// The code of its statement before it — back to the last `;`, `{` or
    /// `}` — with comments and other literals left out: what it is passed to.
    pub before: String,
}

/// Every string literal in `source` outside `#[cfg(test)]` items
/// ([`cfg_test_lines`]), byte strings (`b"…"`) apart: those are bytes, not
/// text. The scanner the localization tests read the source with.
#[allow(clippy::too_many_lines)] // one character scanner, one state machine
pub(crate) fn production_literals(source: &str) -> Vec<Literal> {
    let gated = cfg_test_lines(source);
    let chars: Vec<char> = source.chars().collect();
    let mut out = Vec::new();
    let mut line = 0_usize;
    let mut before = String::new();
    let mut i = 0;
    let ident = |c: Option<&char>| c.is_some_and(|c| c.is_alphanumeric() || *c == '_');
    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        if c == '\n' {
            line += 1;
            before.push(' ');
            i += 1;
        } else if c == '/' && next == Some('/') {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
        } else if c == '/' && next == Some('*') {
            i += 2;
            while i < chars.len() && !(chars[i] == '*' && chars.get(i + 1) == Some(&'/')) {
                line += usize::from(chars[i] == '\n');
                i += 1;
            }
            i += 2;
        } else if c == '\'' {
            i += character_literal_len(&chars[i..]);
        } else if (c == 'r' || c == 'b') && !ident(i.checked_sub(1).and_then(|p| chars.get(p))) && {
            let start = i + 1 + usize::from(c == 'b' && next == Some('r'));
            let hashes = chars[start..].iter().take_while(|h| **h == '#').count();
            chars.get(start + hashes) == Some(&'"')
                && (c == 'r' || next == Some('r') || hashes == 0)
        } {
            // A raw string (`r"…"`, `r#"…"#`), a byte string or a raw byte
            // string: no escapes in the raw ones, and nothing recorded for the
            // byte ones.
            let bytes = c == 'b';
            let raw = c == 'r' || next == Some('r');
            let start = i + 1 + usize::from(bytes && raw);
            let hashes = chars[start..].iter().take_while(|h| **h == '#').count();
            let first = line;
            let mut j = start + hashes + 1;
            let mut text = String::new();
            while j < chars.len() {
                if raw
                    && chars[j] == '"'
                    && chars[j + 1..]
                        .iter()
                        .take(hashes)
                        .filter(|h| **h == '#')
                        .count()
                        == hashes
                {
                    j += 1 + hashes;
                    break;
                }
                if !raw && chars[j] == '\\' {
                    j += 2;
                    continue;
                }
                if !raw && chars[j] == '"' {
                    j += 1;
                    break;
                }
                line += usize::from(chars[j] == '\n');
                text.push(chars[j]);
                j += 1;
            }
            if !bytes && !gated.get(first).copied().unwrap_or(false) {
                out.push(Literal {
                    line: first,
                    text,
                    before: before.trim().to_owned(),
                });
            }
            before.push_str("\"\"");
            i = j;
        } else if c == '"' {
            let first = line;
            let mut j = i + 1;
            let mut text = String::new();
            while j < chars.len() && chars[j] != '"' {
                if chars[j] == '\\' {
                    let e = chars.get(j + 1).copied().unwrap_or('\\');
                    j += 2;
                    match e {
                        // A continued line: `\` at its end, LF or CRLF (the
                        // CRLF's LF is counted with the whitespace after it).
                        '\n' | '\r' => {
                            line += usize::from(e == '\n');
                            while j < chars.len() && chars[j].is_whitespace() {
                                line += usize::from(chars[j] == '\n');
                                j += 1;
                            }
                        }
                        'n' => text.push('\n'),
                        't' => text.push('\t'),
                        'r' => text.push('\r'),
                        '0' => text.push('\0'),
                        'u' => {
                            let close = j + chars[j..].iter().position(|h| *h == '}').unwrap_or(0);
                            let hex: String = chars[j + 1..close].iter().collect();
                            if let Some(ch) =
                                u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32)
                            {
                                text.push(ch);
                            }
                            j = close + 1;
                        }
                        other => text.push(other),
                    }
                    continue;
                }
                line += usize::from(chars[j] == '\n');
                text.push(chars[j]);
                j += 1;
            }
            if !gated.get(first).copied().unwrap_or(false) {
                out.push(Literal {
                    line: first,
                    text,
                    before: before.trim().to_owned(),
                });
            }
            before.push_str("\"\"");
            i = j + 1;
        } else {
            if c == ';' || c == '{' || c == '}' {
                before.clear();
            } else {
                before.push(c);
            }
            i += 1;
        }
    }
    out
}

/// The production literals of the user interface that read like words a user
/// would see — a phrase, or one capitalised word — and are not in a catalogue.
///
/// Part 2 moved every one of them to `i18n`; what is listed in `allowed` is
/// not interface text, each for the reason beside it. A literal that only
/// fills a placeholder's name (`("error", …)`), names an id, or is passed to a
/// diagnostic (`eprintln!`, an assertion) is not text a user reads either and
/// is passed over by its context.
#[test]
fn no_interface_text_is_written_outside_the_catalogue() {
    let allowed: [(&str, &str); 5] = [
        // The Windows font folder's name, a path component.
        ("app.rs", "Fonts"),
        // The measuring string for the status bar's line height: never drawn.
        ("ui/main_window.rs", "Hd"),
        // A key's name in the shortcut list: key names are not translated.
        ("ui/main_window.rs", "Escape"),
        // The window title: the product's name, and a vault name (data).
        ("app.rs", "AgamemLock \u{2014} {name}"),
        ("app.rs", "AgamemLock"),
    ];
    let diagnostic = |before: &str| {
        [
            "eprintln!(",
            "assert",
            "panic!(",
            ".expect(",
            "unreachable!(",
            "frame_trace",
            // Why egui is asked to redo a pass: a developer's reason, read by
            // nobody but the frame trace.
            "request_discard(",
        ]
        .iter()
        .any(|m| before.contains(m))
    };
    let mut found = Vec::new();
    for rel in rust_sources_under_src() {
        let ui = rel == "app.rs" || rel == "jobs.rs" || rel.starts_with("ui/");
        if !ui || is_test_only(&rel) || rel.ends_with("frame_trace.rs") {
            continue;
        }
        let source = read(&format!("src/{rel}"));
        let lines: Vec<&str> = source.lines().collect();
        for lit in production_literals(&source) {
            // A placeholder's name, filling a template.
            if lit.before.ends_with('(') && lit.before.trim_end_matches('(').ends_with('[')
                || lit.before.ends_with(", (")
                || lit.before.ends_with("[(")
            {
                continue;
            }
            // Behind the frame-trace feature: a developer's evidence log.
            let gate = lines[lit.line.saturating_sub(6)..=lit.line]
                .iter()
                .any(|l| l.contains("feature = \"frame-trace\""));
            if gate || diagnostic(&lit.before) {
                continue;
            }
            let bare: String = {
                let mut out = String::new();
                let mut depth = 0;
                for ch in lit.text.chars() {
                    match ch {
                        '{' => depth += 1,
                        '}' => depth -= 1,
                        _ if depth == 0 => out.push(ch),
                        _ => {}
                    }
                }
                out
            };
            let words: Vec<&str> = bare
                .split(|ch: char| !ch.is_alphabetic())
                .filter(|w| w.chars().count() >= 2)
                .collect();
            let phrase = words.len() >= 2 && bare.trim().contains(' ');
            // `…` is end punctuation like the other four: a placeholder such as
            // "Search…" is one capitalised word, and it was passed over here
            // because the ellipsis made it fail the all-lowercase test (the
            // search box's hint stayed English in every language).
            let mut cs = bare
                .trim()
                .trim_end_matches(['.', ':', '!', '?', '\u{2026}'])
                .chars();
            let title_word = cs.next().is_some_and(char::is_uppercase)
                && cs.clone().count() >= 1
                && cs.all(char::is_lowercase);
            if (phrase || title_word) && !allowed.contains(&(rel.as_str(), lit.text.as_str())) {
                found.push(format!("src/{rel}:{}: {:?}", lit.line + 1, lit.text));
            }
        }
    }
    assert!(
        found.is_empty(),
        "interface text written in the code rather than in `i18n` — move each to the \
         catalogue, or list it in `allowed` with the reason it is not interface text:\n{}",
        found.join("\n")
    );
}

/// For every line of `source`, whether it is inside a `#[cfg(test)]` item.
///
/// Built from `str::lines()`, so it reads a CRLF checkout and an LF one the same
/// way; `the_cfg_test_scanner_ignores_literals_and_reads_both_line_endings`
/// proves it.
///
/// The rule it implements is rustc's: `#[cfg(test)]` gates the item that follows
/// it, through the attributes, doc comments and blank lines in between. An item
/// that opens a brace block is gated until its depth comes back; one that ends in
/// a semicolon — `mod stress;` — is gated on its own line. Gates nest, because a
/// `#[cfg(test)] fn` inside a `#[cfg(test)] mod tests` is the ordinary shape here.
pub(crate) fn cfg_test_lines(source: &str) -> Vec<bool> {
    let lines: Vec<&str> = source.lines().collect();
    let mut gated = vec![false; lines.len()];
    let mut literals = Literals::default();
    let mut depth: i32 = 0;
    let mut open_gates: Vec<i32> = Vec::new();
    let mut pending = false;

    for (i, line) in lines.iter().enumerate() {
        let code = literals.code_of(line);
        let opens = i32::try_from(code.matches('{').count()).unwrap_or(i32::MAX);
        let closes = i32::try_from(code.matches('}').count()).unwrap_or(i32::MAX);
        let delta = opens - closes;
        let trimmed = line.trim();

        if !open_gates.is_empty() {
            gated[i] = true;
        }

        if trimmed == "#[cfg(test)]" {
            pending = true;
            gated[i] = true;
            depth += delta;
            continue;
        }

        // Attributes, doc comments and blank lines sit between the attribute and
        // the item it gates, and do not end the wait for it.
        let between = trimmed.is_empty()
            || trimmed.starts_with("//")
            || trimmed.starts_with('*')
            || trimmed.starts_with("#[")
            || trimmed.starts_with("#![");
        if between {
            if pending {
                gated[i] = true;
            }
            depth += delta;
            continue;
        }

        if pending {
            gated[i] = true;
            if delta > 0 {
                open_gates.push(depth);
            }
            pending = false;
        }
        depth += delta;
        while open_gates
            .last()
            .is_some_and(|opened_at| depth <= *opened_at)
        {
            open_gates.pop();
        }
    }
    gated
}

/// The name a `fn` / `const` / `static` / `mod` line declares, and whether
/// anything outside its own file can see it.
///
/// `None` for every other line, which is most of them. Deliberately a token
/// scanner rather than anything that understands Rust: it has to answer one
/// question — "does this line introduce a named item, and is it visible?" — and a
/// parser would be a second implementation of the language to keep correct.
fn declared_item(line: &str) -> Option<(&str, bool)> {
    let mut visible = false;
    let mut after_keyword = false;
    for token in line.split_whitespace().take(6) {
        if after_keyword {
            // `const fn foo` and `unsafe fn foo` put the keyword second.
            if token == "fn" {
                continue;
            }
            let name = token
                .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                .next()?;
            if name.is_empty() {
                return None;
            }
            return Some((name, visible));
        }
        if token == "pub" || token.starts_with("pub(") {
            visible = true;
            continue;
        }
        if token == "unsafe" || token == "async" || token == "extern" {
            continue;
        }
        if matches!(token, "fn" | "const" | "static" | "mod") {
            after_keyword = true;
            continue;
        }
        return None;
    }
    None
}

/// Whether the item declared at `lines[at]` carries a `#[cfg(test)]` of its own,
/// rather than merely sitting inside a gated module.
///
/// Walks back over its attributes and doc comments only. Nothing else may
/// intervene: a blank line or a statement between the attribute and the item means
/// the attribute belongs to something else.
fn carries_its_own_cfg_test(lines: &[&str], at: usize) -> bool {
    let mut i = at;
    while i > 0 {
        i -= 1;
        let trimmed = lines[i].trim();
        if trimmed == "#[cfg(test)]" {
            return true;
        }
        if trimmed.starts_with("#[") || trimmed.starts_with("///") || trimmed.starts_with("//!") {
            continue;
        }
        return false;
    }
    false
}

/// Every `.rs` file under `src/`, relative to it, with forward slashes.
fn rust_sources_under_src() -> Vec<String> {
    fn walk(dir: &Path, root: &Path, out: &mut Vec<String>) {
        let entries = std::fs::read_dir(dir).expect("src/ must be readable at test time");
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, root, out);
            } else if path.extension().is_some_and(|e| e == "rs") {
                out.push(
                    path.strip_prefix(root)
                        .expect("every file walked sits under src/")
                        .to_string_lossy()
                        .replace('\\', "/"),
                );
            }
        }
    }
    let root = repo_root().join("src");
    let mut out = Vec::new();
    walk(&root, &root, &mut out);
    out.sort();
    out
}

/// Whether `rel` is one of the files that exist only for the test binary.
pub(crate) fn is_test_only(rel: &str) -> bool {
    TEST_ONLY_FILES.contains(&rel)
}

/// Every `mod …;` declaration in `source`.
fn module_declarations(source: &str) -> Vec<ModuleDeclaration> {
    let mut out = Vec::new();
    let lines: Vec<&str> = source.lines().collect();
    for (i, line) in lines.iter().enumerate() {
        let trimmed = line.trim();
        if !trimmed.ends_with(';') || !trimmed.split_whitespace().any(|t| t == "mod") {
            continue;
        }
        let Some((name, _)) = declared_item(line) else {
            continue;
        };
        let mut gated = false;
        let mut path_attr = None;
        let mut j = i;
        while j > 0 {
            j -= 1;
            let above = lines[j].trim();
            if above == "#[cfg(test)]" {
                gated = true;
                continue;
            }
            if let Some(rest) = above.strip_prefix("#[path = \"") {
                path_attr = rest.strip_suffix("\"]").map(str::to_owned);
                continue;
            }
            if above.starts_with("#[") || above.starts_with("//") {
                continue;
            }
            break;
        }
        out.push(ModuleDeclaration {
            line: i + 1,
            name: name.to_owned(),
            path_attr,
            gated,
        });
    }
    out
}

/// The file `mod name;` declared in `rel` resolves to, relative to `src/`.
///
/// `#[path]` wins where it is given; otherwise the two places rustc looks, in the
/// order it looks in them — and for a `mod` declared inside `foo.rs` rather than a
/// `mod.rs`, the directory is `foo/`. `None` for a module whose file is not under
/// `src/`, which cannot happen here, and for one that does not exist.
fn resolve_module(
    rel: &str,
    declaration: &ModuleDeclaration,
    sources: &[String],
) -> Option<String> {
    let dir = rel.rsplit_once('/').map_or("", |(d, _)| d);
    let join = |base: &str, tail: &str| -> String {
        let joined = if base.is_empty() {
            tail.to_owned()
        } else {
            format!("{base}/{tail}")
        };
        // Collapse the `..` a `#[path]` may use, so the result stays relative to
        // `src/`.
        let mut parts: Vec<&str> = Vec::new();
        for part in joined.split('/') {
            match part {
                "." | "" => {}
                ".." => {
                    parts.pop();
                }
                other => parts.push(other),
            }
        }
        parts.join("/")
    };

    let name = declaration.name.as_str();
    let candidates = if let Some(path) = declaration.path_attr.as_deref() {
        vec![join(dir, path)]
    } else {
        let own_dir = rel.strip_suffix(".rs").unwrap_or(rel);
        let mut candidates = Vec::new();
        if !rel.ends_with("/mod.rs") && rel != "main.rs" {
            candidates.push(join("", &format!("{own_dir}/{name}.rs")));
            candidates.push(join("", &format!("{own_dir}/{name}/mod.rs")));
        }
        candidates.push(join(dir, &format!("{name}.rs")));
        candidates.push(join(dir, &format!("{name}/mod.rs")));
        candidates
    };
    candidates
        .into_iter()
        .find(|candidate| sources.iter().any(|source| source == candidate))
}

/// The declared set of test-only doors is exactly what the source has.
///
/// Both directions, because each catches a different failure. A door **found and
/// not declared** is a new `pub(crate)` test-only item nobody reviewed as one —
/// which is how all sixteen of them arrived. A door **declared and not found** is
/// either a rename or, far worse, a `#[cfg(test)]` deleted: the item is then an
/// ordinary production item, compiled into the shipped binary, and this assertion
/// is the only thing that would have said so.
#[test]
fn every_test_only_door_in_a_production_file_is_declared() {
    let mut found: Vec<(String, String)> = Vec::new();
    for rel in rust_sources_under_src() {
        if is_test_only(&rel) {
            continue;
        }
        let source = read(&format!("src/{rel}"));
        let lines: Vec<&str> = source.lines().collect();
        let gated = cfg_test_lines(&source);
        for (i, line) in lines.iter().enumerate() {
            let Some((name, visible)) = declared_item(line) else {
                continue;
            };
            if visible && gated[i] && carries_its_own_cfg_test(&lines, i) {
                found.push((rel.clone(), name.to_owned()));
            }
        }
    }
    found.sort();

    let declared: Vec<(String, String)> = TEST_ONLY_DOORS
        .iter()
        .map(|(file, name)| ((*file).to_owned(), (*name).to_owned()))
        .collect();

    let undeclared: Vec<&(String, String)> = found
        .iter()
        .filter(|door| !declared.contains(door))
        .collect();
    assert!(
        undeclared.is_empty(),
        "A test-only item in a production file is reachable from other modules \
         and is not in `TEST_ONLY_DOORS`: {undeclared:?}.\n\
         Add it there, with what it opens and what keeps it shut, or make it \
         private to its own file. A door nobody declared is how the harness of \
         runs 01 and 02 came to have sixteen of them."
    );

    let vanished: Vec<&(String, String)> = declared
        .iter()
        .filter(|door| !found.contains(door))
        .collect();
    assert!(
        vanished.is_empty(),
        "`TEST_ONLY_DOORS` lists an item that is no longer a visible \
         `#[cfg(test)]` item: {vanished:?}.\n\
         A rename or a change of visibility belongs in the list. **If the \
         `#[cfg(test)]` was removed, that item is now compiled into the shipped \
         binary** — put it back, or, if it has genuinely become production code, \
         take it off this list deliberately."
    );
}

/// No production line names the stress harness.
///
/// The compiler already refuses a production item that calls into
/// `crate::stress`, because in a release build that module does not exist. What it
/// cannot refuse is the shape that would not be a compile error: reading one of
/// the harness's environment variables from production code, or installing its
/// `#[global_allocator]` somewhere that is not behind the gate. Both would change
/// the shipped binary, and neither would fail anything else.
///
/// Whole-line comments are exempt: several of them explain exactly these names,
/// and a scanner that could not tell prose from code would drive the explanations
/// out of the files that need them.
#[test]
fn no_production_line_names_the_stress_harness() {
    let needles = harness_needles();
    for rel in rust_sources_under_src() {
        if is_test_only(&rel) {
            continue;
        }
        let source = read(&format!("src/{rel}"));
        let gated = cfg_test_lines(&source);
        for (i, line) in source.lines().enumerate() {
            if gated[i] {
                continue;
            }
            let trimmed = line.trim_start();
            if trimmed.starts_with("//") || trimmed.starts_with('*') {
                continue;
            }
            for needle in &needles {
                assert!(
                    !line.contains(needle.as_str()),
                    "src/{rel}:{} names {needle:?} outside `#[cfg(test)]`. The \
                     stress harness is test code only, and a release build is \
                     byte-identical with or without it — which stops being true \
                     the moment a production line reaches into it.\n  {line}",
                    i + 1
                );
            }
        }
    }
}

// ── P-07: one arbitrary-path writer, and no truncating write beside it ───────

/// The production files that may create or replace a file on disk.
///
/// One file, and it is the one that owns the write path:
///
/// * `vault/storage.rs` holds `atomic_write` (the vault's own fixed name, via
///   `vault.agamemlock.tmp`), `write_bytes_to` (arbitrary bytes to an arbitrary
///   destination the user chose, via `<name>.tmp`) and `claim_a_name_and_write`
///   (the safety and recovery copies, which claim a free name with `create_new`
///   and therefore never replace anything). Every creating open in it is on a
///   temp path or a name nothing else holds; none is on a path a user picked.
///
/// The set is **declared rather than frozen**, the way
/// `stress::machine_counter::FILES_THAT_MAY_NAME_THE_MACHINE_COUNTER` is: a
/// second entry means somebody decided to add one and wrote down why. What it
/// stops is `P-07` coming back — a `std::fs::write` or a `truncate(true)` on a
/// path out of a file picker, in a module that has nothing to do with the write
/// path and whose author had no reason to know the rule.
///
/// * `ui/frame_trace.rs` is the second, and it is not in any shipped binary: the
///   development frame trace creates the one file the owner named in
///   `AGAMEMLOCK_FRAME_TRACE`, in a build with the `frame-trace` feature, which
///   cannot be built without debug assertions
///   (`the_frame_trace_is_absent_from_every_release_artefact`). It writes no
///   vault data and replaces nothing the application owns.
const FILES_THAT_MAY_CREATE_A_FILE: [&str; 2] = ["vault/storage.rs", "ui/frame_trace.rs"];

/// `P-07` — no production code writes over a file in one shot, and only the
/// write path creates files at all.
///
/// # The finding
///
/// The `.agasec` export was `std::fs::write(&path, &bytes)` against a path the
/// user picked in a save dialog. `std::fs::write` opens with `truncate(true)`,
/// so the file already at that path — a file this application did not write and
/// cannot reproduce — was destroyed by the first byte of the export, and a
/// write that then failed left neither. It was the only production `fs::write`
/// in `src/`, which is exactly the shape this scan now refuses: the rule is
/// easy to state, impossible to see at a call site, and there is no reason a
/// module author would know it.
///
/// # Two halves
///
/// **No one-shot write at all.** `fs::write` takes a path and replaces what is
/// there, with no temp file, no fsync and no way for a caller to be careful.
/// Nothing in production may call it; the count is zero rather than a declared
/// set, because there is no destination for which it is the right answer.
///
/// **Every creating open is in a declared file.**
/// [`FILES_THAT_MAY_CREATE_A_FILE`] names it, and both directions are checked:
/// a new file that creates one fails, and a listed file that has stopped
/// creating one fails too, so the list stays a description rather than a
/// historical note.
///
/// # Newline-agnostic, and it proves it before it scans
///
/// [`str::lines`] throughout and no needle spans a line, so a CRLF checkout —
/// which is what `src/` is on Windows, `.gitattributes` exempting `vendor/**`
/// only — reads identically. Asserted below rather than argued, the way
/// `stress::machine_counter`'s scanner asserts it. The needles are built by
/// `concat!` so that writing them here does not make the scanner find itself.
#[test]
fn no_production_line_writes_a_file_in_one_shot() {
    /// Replacing a path's contents in one call. Never allowed.
    const ONE_SHOT: [&str; 1] = [concat!("fs::", "write(")];
    /// Opening a path in a way that creates or empties it.
    const CREATING: [&str; 3] = [
        concat!("File::", "create("),
        concat!(".truncate", "(true)"),
        concat!(".create_new", "(true)"),
    ];

    /// Whether a line is code that carries one of `needles`.
    fn carries(line: &str, needles: &[&str]) -> bool {
        let trimmed = line.trim_start();
        if trimmed.starts_with("//") || trimmed.starts_with("/*") || trimmed.starts_with('*') {
            return false;
        }
        needles.iter().any(|needle| line.contains(needle))
    }

    // The end-of-line check, before the scan that depends on it.
    let probe = concat!("    std::fs::", "write(&path, &bytes)?;");
    for (ending, what) in [("\n", "LF"), ("\r\n", "CRLF")] {
        let source = format!("fn f() {{{ending}{probe}{ending}}}{ending}");
        assert!(
            source.lines().any(|line| carries(line, &ONE_SHOT)),
            "this scanner cannot see a one-shot write under {what} line endings, \
             so on the one platform this product ships to it would check nothing \
             and say so by passing"
        );
        assert!(
            !format!("    // {probe}{ending}")
                .lines()
                .any(|line| carries(line, &ONE_SHOT)),
            "this scanner reads a whole-line comment as a call under {what} line \
             endings"
        );
    }

    let mut one_shot: Vec<String> = Vec::new();
    let mut creating: Vec<String> = Vec::new();

    for rel in rust_sources_under_src() {
        if is_test_only(&rel) {
            continue;
        }
        let source = read(&format!("src/{rel}"));
        let gated = cfg_test_lines(&source);
        for (i, line) in source.lines().enumerate() {
            if gated[i] {
                continue;
            }
            if carries(line, &ONE_SHOT) {
                one_shot.push(format!("src/{rel}:{}", i + 1));
            }
            if carries(line, &CREATING) && !creating.contains(&rel) {
                creating.push(rel.clone());
            }
        }
    }
    creating.sort();

    assert!(
        one_shot.is_empty(),
        "P-07: production code writes a file in one shot at {one_shot:?}.\n\
         `fs::write` opens the destination with `truncate(true)`, so the file \
         already at that path is destroyed before the new bytes are known to be \
         writable \u{2014} and at a path out of a file picker that file belongs \
         to the user and cannot be reproduced. Write through \
         `vault::storage::write_bytes_to`, which stages beside the destination, \
         fsyncs, and replaces it by a rename; a failed write then leaves what \
         was there byte for byte as it was. It is the one arbitrary-path writer \
         in this codebase and a second one is the defect, not the fix."
    );

    let expected: Vec<String> = FILES_THAT_MAY_CREATE_A_FILE
        .iter()
        .map(|s| (*s).to_string())
        .collect();
    let unexpected: Vec<&String> = creating.iter().filter(|f| !expected.contains(f)).collect();
    assert!(
        unexpected.is_empty(),
        "P-07: a production file outside the write path creates or truncates a \
         file: {unexpected:?}.\n\
         Every file this application writes goes through `vault::storage` \u{2014} \
         `atomic_write` for the vault's own name, `write_bytes_to` for a \
         destination the user chose. A creating open anywhere else is a second \
         write path, which is what `R-05` was decided to prevent and how `P-07` \
         happened. Review the call, then add the file to \
         `FILES_THAT_MAY_CREATE_A_FILE` with the reason.\n\
         Allowed: {expected:?}"
    );
    let missing: Vec<&String> = expected.iter().filter(|f| !creating.contains(f)).collect();
    assert!(
        missing.is_empty(),
        "P-07: the allowed set lists a file that no longer creates one: \
         {missing:?}. Remove it, so the list stays an exact description of where \
         files are created rather than a note about where they once were."
    );
}

/// `P-07` — there is exactly one arbitrary-path writer, and the `.agasec`
/// export does not reach the vault's own.
///
/// # Why the wrong fix has to fail too
///
/// The plan stated option A as "route the export through
/// `vault::storage::atomic_write`", and the owner corrected that wording on
/// 2026-11-09 (`P-07`). Taken literally it is the wrong fix twice
/// over: `atomic_write` takes a **directory** and writes `vault.agamemlock`
/// into it, so an export routed through it lands at the vault's name rather
/// than the user's chosen one; and it zero-overwrites the outgoing file before
/// its rename (F12), which at an export path means scrubbing a file belonging
/// to the user — the destruction `P-07` exists to prevent, made worse rather
/// than closed.
///
/// Nothing about the old finding would go red for either of those, so this
/// stands next to the behavioural half
/// (`stress::hostile_fs::an_agasec_export_writes_the_chosen_name_and_never_the_vaults_own`):
/// the export's module may not name `atomic_write` at all.
///
/// # And exactly one of it
///
/// The second assertion is requirement two of the finding, stated as the only
/// thing a scan can check: one `fn write_bytes_to(` in the whole of `src/`.
/// Copying it, re-implementing it or wrapping a second variant around it is
/// what `R-05` was decided to prevent, and a copy is how both halves of the
/// sequence — the retry on the transient Windows codes and the directory fsync
/// — come to exist in one caller and not the other.
#[test]
fn the_agasec_export_does_not_reach_the_vaults_own_atomic_write() {
    /// Where the one arbitrary-path writer is defined, and who calls it.
    /// `i18n/pref.rs` writes the interface-language preference beside the
    /// vault: not a path the user picked, but a file that must be replaced
    /// whole or not at all, which is what this writer is for.
    const CALLERS: [&str; 3] = ["backup/restore.rs", "i18n/pref.rs", "ui/identity_dialog.rs"];
    const HOME: &str = "vault/storage.rs";

    let production = |rel: &str| -> Vec<String> {
        let source = read(&format!("src/{rel}"));
        let gated = cfg_test_lines(&source);
        source
            .lines()
            .enumerate()
            .filter(|(i, line)| {
                let trimmed = line.trim_start();
                !gated[*i]
                    && !trimmed.starts_with("//")
                    && !trimmed.starts_with("/*")
                    && !trimmed.starts_with('*')
            })
            .map(|(_, line)| line.to_string())
            .collect()
    };

    // The export reaches the arbitrary-path writer…
    let export = production("ui/identity_dialog.rs");
    assert!(
        export.iter().any(|l| l.contains("write_bytes_to(")),
        "P-07: the `.agasec` export no longer calls \
         `vault::storage::write_bytes_to`. It is the one function that writes \
         arbitrary bytes to a path the user chose without destroying what is \
         already there."
    );
    // …and not the one that writes the vault's own name and scrubs.
    let wrong: Vec<&String> = export
        .iter()
        .filter(|l| l.contains("atomic_write"))
        .collect();
    assert!(
        wrong.is_empty(),
        "P-07: the `.agasec` export reaches `vault::storage::atomic_write`: \
         {wrong:?}.\n\
         That function takes a directory and writes `vault.agamemlock` into it, \
         and it zero-overwrites the outgoing file before its rename. At an \
         export path the outgoing file is the user's own, so routing the export \
         through it writes the wrong name and scrubs a file this application \
         did not write \u{2014} which is the finding made worse, not closed. The \
         plan's option-A wording said to do exactly this and was corrected by \
         the owner on 2026-11-09."
    );

    // Exactly one implementation, in its declared home, with its callers named.
    let mut definitions: Vec<String> = Vec::new();
    let mut names: Vec<String> = Vec::new();
    for rel in rust_sources_under_src() {
        if is_test_only(&rel) {
            continue;
        }
        let lines = production(&rel);
        if lines.iter().any(|l| l.contains("fn write_bytes_to(")) {
            definitions.push(rel.clone());
        }
        if lines.iter().any(|l| l.contains("write_bytes_to")) {
            names.push(rel);
        }
    }
    assert_eq!(
        definitions,
        vec![HOME.to_string()],
        "P-07: \"atomically write arbitrary bytes to an arbitrary destination\" \
         must have exactly one implementation, in {HOME}. A second one is how \
         `R-04`'s rename retry and `R-05`'s directory fsync come to be in one \
         write path and missing from the other."
    );
    let mut expected: Vec<String> = CALLERS.iter().map(|s| (*s).to_string()).collect();
    expected.push(HOME.to_string());
    expected.sort();
    names.sort();
    assert_eq!(
        names, expected,
        "P-07: the set of production files that name the one arbitrary-path \
         writer changed. Every file this application writes to a path the user \
         picked goes through it, so a new name here is a new such file and is \
         worth reading before it is added to `CALLERS`."
    );
}

/// A name out of the harness's vocabulary, outside `#[cfg(test)]`, fails.
///
/// The half of this audit that can catch a door before anyone has declared one. It
/// knows nothing about what an item does; it knows that `…_for_test`, `…_fixture`,
/// `probe…` and `test_…` are what this repository calls test-only things, and that
/// one of those names on an item a release build compiles is worth a look.
///
/// It is deliberately allowed to be wrong in the harmless direction. A production
/// item that genuinely wants one of these words fails this test until it is
/// renamed or the vocabulary is revisited — a minute's work, and a cheap price for
/// catching the other direction, which ships.
#[test]
fn no_production_item_is_named_like_test_scaffolding() {
    for rel in rust_sources_under_src() {
        if is_test_only(&rel) {
            continue;
        }
        let source = read(&format!("src/{rel}"));
        let gated = cfg_test_lines(&source);
        for (i, line) in source.lines().enumerate() {
            if gated[i] {
                continue;
            }
            let Some((name, _)) = declared_item(line) else {
                continue;
            };
            let lower = name.to_lowercase();
            let scaffolding = lower.starts_with("test_")
                || HARNESS_VOCABULARY.iter().any(|word| lower.contains(word));
            assert!(
                !scaffolding,
                "src/{rel}:{} declares {name:?}, which is named like test \
                 scaffolding and is not `#[cfg(test)]`. Gate it, or give it a name \
                 that says what it does in production.\n  {line}",
                i + 1
            );
        }
    }
}

/// Every test-only file is reached only through a `#[cfg(test)] mod`.
///
/// The one in this section that matters most, because it is the only failure here
/// that would put whole files into the shipped binary rather than one item.
/// `src/stress/alloc_probe.rs` holds a `#[global_allocator]`: with the gate on
/// `mod stress;` in `main.rs` removed it would be compiled in, and every
/// allocation the application makes would run through the probe's thread-local
/// bookkeeping. Nothing else in the suite would notice — the probe forwards to the
/// system allocator, so the application would still work.
///
/// Both directions again, and `#[path]` is honoured, because four of the seven
/// gated declarations use it to reach a `…_stress.rs` sibling.
#[test]
fn every_test_only_file_is_reached_only_through_a_cfg_test_module() {
    let sources = rust_sources_under_src();
    let mut reached: Vec<String> = Vec::new();
    let mut ungated: Vec<String> = Vec::new();

    for rel in &sources {
        let source = read(&format!("src/{rel}"));
        for declaration in module_declarations(&source) {
            let Some(target) = resolve_module(rel, &declaration, &sources) else {
                continue;
            };
            if declaration.gated {
                if !reached.contains(&target) {
                    reached.push(target);
                }
            } else if is_test_only(&target) && !is_test_only(rel) {
                // A plain `mod` inside a file that is *already* test-only is
                // correct — `stress/mod.rs` reaches the rest of the harness that
                // way, and the gate on `mod stress;` in `main.rs` covers all of
                // it. Only a production file naming one of these is the fault.
                ungated.push(format!("src/{rel}:{} -> {target}", declaration.line));
            }
        }
    }

    assert!(
        ungated.is_empty(),
        "A test-only file is declared without `#[cfg(test)]`, which compiles it \
         into the shipped binary: {ungated:?}"
    );

    // Everything those files declare among themselves is test-only too, whatever
    // gate it carries: `stress/mod.rs` reaches the rest of the harness with
    // ordinary `mod` declarations.
    let mut frontier = reached.clone();
    while let Some(rel) = frontier.pop() {
        let source = read(&format!("src/{rel}"));
        for declaration in module_declarations(&source) {
            if let Some(target) = resolve_module(&rel, &declaration, &sources) {
                if !reached.contains(&target) {
                    reached.push(target.clone());
                    frontier.push(target);
                }
            }
        }
    }
    reached.sort();

    let mut declared: Vec<String> = TEST_ONLY_FILES.iter().map(|f| (*f).to_owned()).collect();
    declared.sort();
    assert_eq!(
        reached, declared,
        "the set of files reachable only through a `#[cfg(test)] mod` is not the \
         set `TEST_ONLY_FILES` declares. A file that appeared there without being \
         listed has not been reviewed as test-only; one listed and no longer \
         reachable that way is either renamed or now production code."
    );
}

/// The trimmed lines of the TOML table whose header line is `header`, up to the
/// next header. Read line by line ([`str::lines`]), so a CRLF checkout — which
/// is what Windows CI has — reads exactly as an LF one; empty when the table is
/// absent.
fn toml_table<'a>(manifest: &'a str, header: &str) -> Vec<&'a str> {
    manifest
        .lines()
        .map(str::trim)
        .skip_while(|l| *l != header)
        .skip(1)
        .take_while(|l| !l.starts_with('['))
        .collect()
}

/// `BUG-42`: the shipped executables start on a computer that has Windows and
/// nothing else.
///
/// An MSVC build imports `VCRUNTIME140.dll` unless the C runtime is linked in, and
/// Windows does not include it. Neither did the package, nor did its manifest
/// name the framework that brings it, and nothing here could have noticed: every
/// computer that builds or certifies AgamemLock has the DLL. So what is held is
/// that both architectures link it in, that nothing replaces those flags — a
/// `RUSTFLAGS` variable does, silently — and that the executables themselves are
/// looked at wherever one is built to be handed out.
#[test]
fn the_shipped_executables_need_nothing_that_windows_lacks() {
    let config = read(".cargo/config.toml");
    for triple in ["x86_64-pc-windows-msvc", "aarch64-pc-windows-msvc"] {
        let table = toml_table(&config, &format!("[target.{triple}]"));
        assert!(
            table.contains(&r#"rustflags = ["-C", "target-feature=+crt-static"]"#),
            ".cargo/config.toml no longer links the C runtime into the {triple} \
             executables: they would need VCRUNTIME140.dll, which is not part of \
             Windows"
        );
    }

    for (rel, check) in [
        (
            "packaging/msix/build-msix.ps1",
            r#"& "packaging\check-runtime.ps1" "target\$Triple\release\agamemlock.exe""#,
        ),
        (
            ".github/workflows/release.yml",
            r#".\packaging\check-runtime.ps1 "target\$env:TRIPLE\release\agamemlock.exe" "target\$env:TRIPLE\release\agamemlock-decrypt.exe""#,
        ),
        (
            ".github/workflows/ci.yml",
            r".\packaging\check-runtime.ps1 target\release\agamemlock.exe target\release\agamemlock-decrypt.exe",
        ),
    ] {
        let source = read(rel);
        assert!(
            source.contains(check),
            "{rel} hands out an executable nobody checked for DLLs that Windows \
             does not have"
        );
        assert!(
            !source.contains("RUSTFLAGS"),
            "{rel} sets RUSTFLAGS, which replaces the flags in .cargo/config.toml"
        );
    }
}

/// Whether some line of `text` is `first` (trimmed) and the line after it
/// starts with `then` — line by line, for the same CRLF reason as
/// [`toml_table`].
fn line_then(text: &str, first: &str, then: &str) -> bool {
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    lines
        .windows(2)
        .any(|w| w[0] == first && w[1].starts_with(then))
}

/// The files that may name the `frame-trace` feature: the module itself, where
/// it is declared, and the four call sites that install it or feed it.
const FRAME_TRACE_FILES: [&str; 5] = [
    "main.rs",
    "app.rs",
    "ui/mod.rs",
    "ui/frame_trace.rs",
    "security/session_lock.rs",
];

/// The files that may name the `crash-drill` feature: where the module is
/// declared and the one call site that feeds it (`PRIV-01`,
/// `security::crash_drill`).
const CRASH_DRILL_FILES: [&str; 2] = ["app.rs", "security/mod.rs"];

/// No Cargo feature can switch test-only code on.
///
/// `#[cfg(test)]` is false in every build that is not a test build, and that is
/// the guarantee this whole section rests on. A `[features]` table would put a
/// second switch beside it — `#[cfg(feature = "…")]` is true in a release build
/// whenever the feature is enabled, and a door written that way would ship to
/// whoever built with it.
///
/// **Two features exist, and neither is a door into test code.** `frame-trace`
/// is the development frame trace (`ui::frame_trace`), which the owner asked for
/// as a non-default feature so it can be built on Windows and kept out of every
/// release. `crash-drill` is the development crash drill
/// (`security::crash_drill`, `PRIV-01`), which crashes the application on
/// purpose so a real Windows Error Reporting dump can be searched for a note's
/// text. They are held here to exactly that: the table declares `default = []`,
/// `frame-trace = []` and `crash-drill = []` and nothing else, every
/// `cfg(feature = …)` in `src/` names one of the two and sits in that feature's
/// file list ([`FRAME_TRACE_FILES`], [`CRASH_DRILL_FILES`]), and each module
/// refuses to compile without debug assertions — which no release build has —
/// so neither feature can open anything in a shipped binary
/// (`the_frame_trace_is_absent_from_every_release_artefact`,
/// `the_crash_drill_is_absent_from_every_release_artefact`).
#[test]
fn no_cargo_feature_can_switch_test_code_on() {
    let manifest = read("Cargo.toml");
    let table: Vec<&str> = toml_table(&manifest, "[features]")
        .into_iter()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect();
    assert_eq!(
        table,
        ["default = []", "frame-trace = []", "crash-drill = []"],
        "Cargo.toml's [features] table is not exactly the development frame trace and \
         crash drill. \
         `#[cfg(test)]` is the only gate this crate's test-only code may use, \
         because a feature is a gate a release build can be asked to open."
    );
    assert_eq!(
        manifest
            .lines()
            .filter(|l| l.trim() == "[features]")
            .count(),
        1,
        "a second [features] table"
    );
    // …and nothing in `src/` gates anything on any other.
    let needle = concat!("cfg(feature", " =");
    let trace = concat!("cfg(feature", " = \"frame-trace\")");
    let drill = concat!("cfg(feature", " = \"crash-drill\")");
    for rel in rust_sources_under_src() {
        let source = read(&format!("src/{rel}"));
        for (i, line) in source.lines().enumerate() {
            let trimmed = line.trim_start();
            if trimmed.starts_with("//") || trimmed.starts_with('*') {
                continue;
            }
            let gates = line.matches(needle).count();
            let on_the_trace =
                gates == line.matches(trace).count() && FRAME_TRACE_FILES.contains(&rel.as_str());
            let on_the_drill =
                gates == line.matches(drill).count() && CRASH_DRILL_FILES.contains(&rel.as_str());
            assert!(
                gates == 0 || on_the_trace || on_the_drill,
                "src/{rel}:{} gates code on a Cargo feature.\n  {line}",
                i + 1
            );
        }
    }
}

/// The scanner reads a CRLF checkout the same way it reads an LF one, and is not
/// fooled by braces inside literals.
///
/// Both halves have cost this repository a CI round before. The line-ending half
/// is why every scanner here uses `str::lines()`; the literal half is new, and it
/// is what makes the brace depth in [`cfg_test_lines`] mean anything at all in a
/// tree where `format!` strings and `\u{…}` escapes appear on hundreds of lines.
/// The literal scanner reads a CRLF checkout — what Git on Windows gives —
/// exactly as an LF one: a message continued over two lines with a trailing
/// `\\` is one message either way, with the same value, and the escapes,
/// raw strings and byte strings come out the same.
#[test]
fn the_literal_scanner_reads_both_line_endings() {
    let lf = concat!(
        "fn f() -> String {\n",
        "    let _ = b\"bytes\";\n",
        "    let _ = r\"C:\\dir\\\";\n",
        "    format!(\"one message \\\n",
        "             continued, {e} \\u{2014} \\\"quoted\\\"\")\n",
        "}\n",
        "#[cfg(test)]\n",
        "mod tests { const T: &str = \"test only\"; }\n",
    );
    let crlf = lf.replace('\n', "\r\n");
    let read = |source: &str| -> Vec<(usize, String)> {
        production_literals(source)
            .into_iter()
            .map(|l| (l.line, l.text))
            .collect()
    };
    let expected = vec![
        (2, "C:\\dir\\".to_owned()),
        (
            3,
            "one message continued, {e} \u{2014} \"quoted\"".to_owned(),
        ),
    ];
    assert_eq!(read(lf), expected);
    assert_eq!(read(&crlf), expected);
}

#[test]
fn the_cfg_test_scanner_ignores_literals_and_reads_both_line_endings() {
    let fixture = concat!(
        "fn production() {\n",
        "    let s = format!(\"{a} and an unbalanced {\");\n",
        "    let glyph = \"\\u{21A9}\";\n",
        "    let brace = '{';\n",
        "    let long = \"one \\\n",
        "                 {two\";\n",
        "}\n",
        "#[cfg(test)]\n",
        "#[allow(dead_code)]\n",
        "/// A door.\n",
        "pub(crate) fn a_door() -> u8 {\n",
        "    1\n",
        "}\n",
        "fn production_again() -> u8 {\n",
        "    2\n",
        "}\n",
        "#[cfg(test)]\n",
        "mod tests {\n",
        "    fn inside() {}\n",
        "}\n",
    );

    let lf = fixture.replace("\r\n", "\n");
    let crlf = lf.replace('\n', "\r\n");
    assert_ne!(lf, crlf, "the fixture must actually differ");
    assert_eq!(
        cfg_test_lines(&lf),
        cfg_test_lines(&crlf),
        "the gate scan must not depend on how the file was checked out"
    );

    let gated = cfg_test_lines(&lf);
    let lines: Vec<&str> = lf.lines().collect();
    let gated_at = |needle: &str| -> bool {
        let at = lines
            .iter()
            .position(|line| line.contains(needle))
            .unwrap_or_else(|| panic!("the fixture must contain {needle:?}"));
        gated[at]
    };

    // The production half stays ungated, unbalanced braces in literals and all.
    assert!(!gated_at("fn production()"));
    assert!(!gated_at("unbalanced"));
    assert!(!gated_at("let brace"));
    assert!(!gated_at("{two"));
    // …and, crucially, the line *after* the gated function is ungated again: a
    // depth lost inside a literal would have swallowed it.
    assert!(!gated_at("fn production_again()"));
    // The door, its attributes and its doc comment are gated, and so is a nested
    // module.
    assert!(gated_at("pub(crate) fn a_door"));
    assert!(gated_at("/// A door."));
    assert!(gated_at("mod tests {"));
    assert!(gated_at("fn inside()"));

    // …and the door is what `declared_item` reports, with its visibility.
    assert_eq!(
        declared_item("pub(crate) fn a_door() -> u8 {"),
        Some(("a_door", true))
    );
    assert_eq!(declared_item("    fn inside() {}"), Some(("inside", false)));
    assert_eq!(
        declared_item("pub const fn width() -> f32 {"),
        Some(("width", true))
    );
    assert_eq!(declared_item("    let x = 1;"), None);
    assert_eq!(declared_item("#[path = \"wipe_stress.rs\"]"), None);
}

// ── `M-02` — a derived subkey lives for one operation ─────────────────────────

/// The name of the function whose body contains `lines[at]`: the last `fn`
/// declaration above it.
///
/// A token scan, like [`declared_item`], which it defers to rather than
/// re-parsing — the question is only "which function is this line in", and the
/// files scanned below declare their functions one per line.
fn enclosing_fn(lines: &[&str], at: usize) -> String {
    for line in lines[..=at].iter().rev() {
        if !line.contains("fn ") {
            continue;
        }
        if let Some((name, _)) = declared_item(line.trim_start()) {
            return name.to_string();
        }
    }
    String::new()
}

/// Every production consumer of `SessionKey::subkeys`, as `(file, function)`.
///
/// The set is the finding's answer, written down. `M-02` option B — hold the
/// master key and derive the subkeys per operation — is what the code already
/// does, and what makes it true is not a mechanism but a *shape*: each consumer
/// binds the pair as a local in one function and the `Zeroizing` wipes it when
/// that function returns. There is nothing to break except by adding a third
/// consumer or by moving one of these two out of a single scope, and neither
/// would fail any other test in this repository.
///
/// So the set is closed here. A new production consumer fails this test, which
/// is the point: adding one is a decision about how long an AEAD key and a
/// header-MAC key live, and it should cost a conversation rather than a review
/// nod.
const SUBKEY_CONSUMERS: [(&str, &str); 2] = [
    ("vault/storage.rs", "encode_vault"),
    ("vault/storage.rs", "open_with_session"),
];

/// `M-02` — no production code holds a derived subkey past one operation.
///
/// The two subkeys are the bytes that encrypt the vault and authenticate its
/// header: closer to the data than the master key is, because they need no
/// derivation to be used. They exist for the length of one encode or one
/// decode, and this is what keeps that true.
///
/// Three things are asserted, and the first two are the ones a future change
/// would trip over:
///
/// * the set of production call sites is exactly [`SUBKEY_CONSUMERS`];
/// * each call site **binds** the pair — `let (…, …) = ….subkeys()` — rather
///   than storing it into a field or a longer-lived structure;
/// * `crypto::kdf` still says what the pair is and re-derives it per call,
///   which is pinned next to the type by
///   `crypto::kdf::tests::nothing_caches_a_derived_subkey`.
///
/// Whole-line comments are exempt, as in the scanners above: the prose that
/// explains this property names the call it describes.
#[test]
fn no_production_code_holds_a_derived_subkey_past_one_operation() {
    let needle = concat!(".sub", "keys()");
    let mut found: Vec<(String, String)> = Vec::new();

    for rel in rust_sources_under_src() {
        if is_test_only(&rel) {
            continue;
        }
        let source = read(&format!("src/{rel}"));
        let gated = cfg_test_lines(&source);
        let lines: Vec<&str> = source.lines().collect();
        for (i, line) in lines.iter().enumerate() {
            if gated[i] {
                continue;
            }
            let trimmed = line.trim_start();
            if trimmed.starts_with("//") || trimmed.starts_with('*') {
                continue;
            }
            if !line.contains(needle) {
                continue;
            }
            assert!(
                trimmed.starts_with("let "),
                "src/{rel}:{} takes the derived subkeys without binding them as \
                 a local. `M-02`: the pair exists for one operation because a \
                 `let` in one function scope is all that holds it, and a \
                 `Zeroizing` wipes it when that scope ends.\n  {line}",
                i + 1
            );
            found.push((rel.clone(), enclosing_fn(&lines, i)));
        }
    }

    found.sort();
    let expected: Vec<(String, String)> = SUBKEY_CONSUMERS
        .iter()
        .map(|(f, n)| ((*f).to_string(), (*n).to_string()))
        .collect();
    assert_eq!(
        found, expected,
        "`M-02`: the set of production consumers of the derived subkeys \
         changed. Each one decides how long an AEAD key and a header-MAC key \
         sit in unlocked, pageable memory, so the set is pinned rather than \
         left to review. If the change is deliberate, say so in \
         `SUBKEY_CONSUMERS` and in ARCHITECTURE.md §6.4."
    );
}

/// No production line reaches the `argon2` entry point that allocates its own
/// block array.
///
/// `P-06`, and the plan names this pin in as many words: the non-with-memory
/// derivation call must be gone from production code. The finding was that
/// `hash_password_into` allocates the 256 MiB working set as a plain
/// `Vec<Block>` and the crate never wipes it, so the whole of the fix is that
/// **this project owns that buffer** — `crypto::kdf::Argon2Arena`, handed to
/// `hash_password_into_with_memory` and wiped on the way out. One call back to
/// the allocating entry point puts the residue straight back, changes no derived
/// byte, and fails nothing else: every Known-Answer Test still matches, every
/// vault still opens. Which is exactly the shape of regression a pin exists for.
///
/// Three names, not one. `hash_password_into` is the direct route;
/// `hash_password` and `hash_password_customized` are the `PasswordHasher`
/// surface, and both end up calling it, so forbidding only the first would
/// leave two doors open. `fill_memory` is **not** forbidden — it takes the
/// caller's buffer like the entry point this project uses.
///
/// The second assertion is the non-vacuity half: production has to reach
/// Argon2id *somewhere*, through the owned-memory entry point, exactly once.
/// Without it this test would pass on a tree that had stopped deriving keys at
/// all, and it is also the pin on there being **one** derivation site — the
/// `M-02`-shaped property, for the buffer rather than for the subkeys.
#[test]
fn no_production_code_calls_the_allocating_argon2_entry_point() {
    // Built by concatenation so this test does not find its own source.
    let forbidden = [
        concat!("hash_password_", "into("),
        concat!("hash_", "password("),
        concat!("hash_password_", "customized("),
    ];
    let owned = concat!("hash_password_", "into_with_memory(");

    let mut offenders: Vec<String> = Vec::new();
    let mut owned_calls: Vec<String> = Vec::new();

    for rel in rust_sources_under_src() {
        if is_test_only(&rel) {
            continue;
        }
        let source = read(&format!("src/{rel}"));
        let gated = cfg_test_lines(&source);
        for (i, line) in source.lines().enumerate() {
            if gated[i] {
                continue;
            }
            let trimmed = line.trim_start();
            if trimmed.starts_with("//") || trimmed.starts_with("/*") || trimmed.starts_with('*') {
                continue;
            }
            if line.contains(owned) {
                owned_calls.push(format!("src/{rel}:{}", i + 1));
                continue;
            }
            if forbidden.iter().any(|needle| line.contains(needle)) {
                offenders.push(format!("src/{rel}:{}", i + 1));
            }
        }
    }

    assert!(
        offenders.is_empty(),
        "`P-06`: production code calls an `argon2` entry point that allocates \
         the Argon2id working set itself: {offenders:?}.\n\
         That array is 256 MiB at the default profile, the crate's `zeroize` \
         feature does not reach it, and it is dropped intact — the last block of \
         each lane is in it and the vault key's pre-image is the XOR of exactly \
         those blocks. Derive through `crypto::kdf::derive_key`, which owns the \
         buffer and wipes it."
    );
    assert_eq!(
        owned_calls.len(),
        1,
        "`P-06`: expected exactly one production derivation, through the \
         owned-memory entry point, and found {}: {owned_calls:?}.\n\
         None means nothing derives a key and the check above passed \
         vacuously. More than one means there is a second place where the \
         working set's lifetime is decided, and the wipe is only as good as the \
         least careful of them.",
        owned_calls.len()
    );
}

/// The development frame trace (`ui::frame_trace`, cargo feature
/// `frame-trace`) can reach no release, MSIX or installer artefact.
///
/// Four facts, each read off the file that decides it:
///
/// * the feature is not a default feature, so a build that does not name it
///   does not carry it;
/// * no workflow and no packaging script names it, so no artefact the pipeline
///   produces is built with it;
/// * the module refuses to compile without debug assertions, and the release
///   profile does not turn them on — so even a hand-typed
///   `cargo build --release --features frame-trace` fails instead of producing
///   a binary;
/// * the module is declared only behind the feature.
#[test]
fn the_frame_trace_is_absent_from_every_release_artefact() {
    let manifest = read("Cargo.toml");
    let features = toml_table(&manifest, "[features]");
    let default_line = features
        .iter()
        .find(|l| l.starts_with("default"))
        .expect("the default feature set is written out");
    assert!(
        !default_line.contains("frame-trace"),
        "the frame trace is a default feature: {default_line}"
    );
    let release_profile = toml_table(&manifest, "[profile.release]");
    assert!(
        !release_profile.is_empty(),
        "Cargo.toml has no release profile"
    );
    assert!(
        !release_profile
            .iter()
            .any(|l| l.contains("debug-assertions")),
        "the release profile turns debug assertions on, which would let the trace compile"
    );

    let mut scanned = 0;
    for dir in [".github/workflows", "packaging/msix"] {
        for entry in std::fs::read_dir(repo_root().join(dir)).expect("directory must be readable") {
            let path = entry.expect("entry").path();
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            scanned += 1;
            assert!(
                !text.contains("frame-trace") && !text.contains("frame_trace"),
                "{} builds with the development frame trace",
                path.display()
            );
        }
    }
    assert!(scanned >= 5, "only {scanned} pipeline files were scanned");

    let module = read("src/ui/frame_trace.rs");
    assert!(
        line_then(&module, "#[cfg(not(debug_assertions))]", "compile_error!("),
        "the trace no longer refuses a build without debug assertions"
    );
    let ui_mod = read("src/ui/mod.rs");
    assert!(
        line_then(
            &ui_mod,
            concat!("#[cfg(feature", " = \"frame-trace\")]"),
            "pub(crate) mod frame_trace;"
        ),
        "the trace module is declared outside its feature"
    );
}

/// The development crash drill (`security::crash_drill`, cargo feature
/// `crash-drill`, `PRIV-01`) can reach no release, MSIX or installer artefact.
///
/// The spec for the crash-report protection asks for exactly this: the method
/// that proves a note's text is absent from a real dump "must not ship in the
/// release binary; a test must pin that it is absent from release builds".
/// Four facts, each read off the file that decides it:
///
/// * the feature is not a default feature;
/// * no workflow and no packaging script names it;
/// * the module refuses to compile without debug assertions, and the release
///   profile does not turn them on, so `cargo build --release --features
///   crash-drill` fails instead of producing a binary;
/// * the module is declared only behind the feature, and its one call site is
///   behind it too.
#[test]
fn the_crash_drill_is_absent_from_every_release_artefact() {
    let manifest = read("Cargo.toml");
    let features = toml_table(&manifest, "[features]");
    let default_line = features
        .iter()
        .find(|l| l.starts_with("default"))
        .expect("the default feature set is written out");
    assert!(
        !default_line.contains("crash-drill"),
        "the crash drill is a default feature: {default_line}"
    );
    assert!(
        !toml_table(&manifest, "[profile.release]")
            .iter()
            .any(|l| l.contains("debug-assertions")),
        "the release profile turns debug assertions on, which would let the probe compile"
    );

    let mut scanned = 0;
    for dir in [".github/workflows", "packaging/msix"] {
        for entry in std::fs::read_dir(repo_root().join(dir)).expect("directory must be readable") {
            let path = entry.expect("entry").path();
            let script = path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| matches!(e, "yml" | "yaml" | "ps1" | "xml" | "cmd" | "bat"));
            if !script {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            scanned += 1;
            assert!(
                !text.contains("crash-drill")
                    && !text.contains("crash_drill")
                    && !text.contains("AGAMEMLOCK_CRASH_DRILL"),
                "{} builds or runs the development crash drill",
                path.display()
            );
        }
    }
    assert!(scanned >= 5, "only {scanned} pipeline files were scanned");

    let module = read("src/security/crash_drill.rs");
    assert!(
        line_then(&module, "#[cfg(not(debug_assertions))]", "compile_error!("),
        "the crash drill no longer refuses a build without debug assertions"
    );
    assert!(
        line_then(
            &read("src/security/mod.rs"),
            concat!("#[cfg(feature", " = \"crash-drill\")]"),
            "pub(crate) mod crash_drill;"
        ),
        "the crash drill module is declared outside its feature"
    );
    assert!(
        line_then(
            &read("src/app.rs"),
            concat!("#[cfg(feature", " = \"crash-drill\")]"),
            "crate::security::crash_drill::tick(ctx, self.vault.as_ref());"
        ),
        "the crash drill is fed outside its feature"
    );
    // The decryptor shares `security/` by path and must not pick it up.
    assert!(
        !read("src/bin/decrypt_security/mod.rs").contains("crash_drill"),
        "the standalone decryptor declares the crash drill"
    );
}

/// The crash-report protection (`PRIV-01`, `security::crash_guard`) is wired
/// the way ARCHITECTURE.md §6.4 describes, and the termination it rides on is
/// unchanged. Every property is a one-line edit away from being lost, so each
/// is read off the file that decides it:
///
/// * the release profile still aborts on a panic — the protection adds a wipe
///   before the abort and must never become a way to keep running;
/// * `crash_guard::install()` is the first statement of both binaries' `main`,
///   so a panic in anything after it is covered;
/// * the hook is installed only where a panic aborts (`cfg(panic = "abort")`),
///   chains the hook that was there before (the standard message still
///   reaches stderr), and neither catches nor swallows the panic;
/// * the application is registered as the owner as soon as eframe builds it,
///   and every call eframe makes into it — `logic`, `ui`, `raw_input_hook`,
///   `on_exit`, `clear_color` and `Drop` — holds the owner's turn.
#[test]
fn the_crash_report_protection_is_wired_and_terminates_as_before() {
    let manifest = read("Cargo.toml");
    assert!(
        toml_table(&manifest, "[profile.release]").contains(&"panic = \"abort\""),
        "the release profile no longer aborts on a panic"
    );
    for bin in ["src/main.rs", "src/bin/decrypt.rs"] {
        let source = read(bin);
        let body = source
            .split_once("fn main()")
            .unwrap_or_else(|| panic!("{bin} has no main"))
            .1;
        let first = body
            .lines()
            .skip(1)
            .map(str::trim)
            .find(|l| !l.is_empty() && !l.starts_with("//"))
            .unwrap_or_default();
        assert_eq!(
            first, "security::crash_guard::install();",
            "{bin}: the crash guard is not the first thing main does"
        );
    }

    // As LF: on a Windows (CRLF) checkout `\n}\n` would never match and the
    // body below would silently widen to the rest of the file.
    let guard = read("src/security/crash_guard.rs").replace("\r\n", "\n");
    let install = guard
        .split_once("pub fn install()")
        .expect("crash_guard::install exists")
        .1
        .split("\n}\n")
        .next()
        .unwrap_or_default();
    assert!(
        install.contains("#[cfg(panic = \"abort\")]"),
        "the panic hook is no longer limited to builds where a panic aborts"
    );
    assert!(
        install.contains("std::panic::take_hook()") && install.contains("previous(info)"),
        "the panic hook no longer chains the hook it replaced"
    );
    for forbidden in ["catch_unwind", "resume_unwind", "process::exit", "loop {"] {
        assert!(
            !install.contains(forbidden),
            "the crash guard's install uses `{forbidden}`: it must wipe and let the abort happen"
        );
    }

    let main = read("src/main.rs");
    assert!(
        main.contains("security::crash_guard::register_owner(&mut *app);"),
        "main no longer registers the application with the crash guard"
    );
    let app = read("src/app.rs");
    let turn = "let _turn = crate::security::crash_guard::turn(self);";
    for entry in [
        "fn logic(&mut self",
        "fn ui(&mut self",
        "fn raw_input_hook(&mut self",
        "fn on_exit(&mut self",
        "fn clear_color(&self",
        "fn drop(&mut self)",
    ] {
        let after = app
            .split_once(entry)
            .unwrap_or_else(|| panic!("src/app.rs has no `{entry}`"))
            .1;
        let first = after
            .lines()
            .skip(1)
            .map(str::trim)
            .find(|l| !l.is_empty() && !l.starts_with("//"))
            .unwrap_or_default();
        assert_eq!(
            first, turn,
            "src/app.rs `{entry}` does not take the owner's turn first"
        );
    }
}

/// Every production write to the system clipboard, as `(needle, file,
/// function)`: the set UI pass 3 (D8) closed.
///
/// * `SetClipboardData` is called in one place, the helper that hands Windows a
///   block of a single format.
/// * The Windows write that carries the exclusion formats has exactly two
///   callers: the copy channel's [`write_excluded_from_history`] (best effort,
///   every ordinary copy) and the recovery code's [`write_recovery_code`]
///   (all three formats or nothing).
/// * The copy channel is drained in one place, `take_over_text_copies`.
/// * The recovery code's write has **one** caller, `App::copy_recovery_code`:
///   it is the narrow exception to "every copy goes through egui's channel",
///   and nothing else may use it.
/// * `arboard`'s `set_text` writes only the empty string that clears.
///
/// [`write_excluded_from_history`]: crate::security::clipboard::write_excluded_from_history
/// [`write_recovery_code`]: crate::security::clipboard::write_recovery_code
const CLIPBOARD_WRITERS: [(&str, &str, &str); 6] = [
    (
        "SetClipboardData(",
        "security/clipboard.rs",
        "set_clipboard_block",
    ),
    (
        "windows_write_excluded(",
        "security/clipboard.rs",
        "write_excluded_from_history",
    ),
    (
        "windows_write_excluded(",
        "security/clipboard.rs",
        "write_recovery_code",
    ),
    (
        "write_excluded_from_history(",
        "app.rs",
        "take_over_text_copies",
    ),
    ("write_recovery_code(", "app.rs", "copy_recovery_code"),
    (
        ".set_text(",
        "security/clipboard.rs",
        "force_clear_clipboard",
    ),
];

/// D8 — the clipboard writers are exactly [`CLIPBOARD_WRITERS`].
///
/// A new caller of any of the needles fails this test, and so does a writer
/// that went away: the set is the decision, written down. Declarations and
/// whole-line comments are not calls and are skipped; test code is skipped by
/// [`cfg_test_lines`].
#[test]
fn the_clipboard_writers_are_exactly_these() {
    // Built by concatenation so this test does not find its own source.
    let needles = [
        concat!("SetClipboard", "Data("),
        concat!("windows_write_", "excluded("),
        concat!("write_excluded_from_", "history("),
        concat!("write_recovery_", "code("),
        concat!(".set_", "text("),
    ];
    let mut found: Vec<(String, String, String)> = Vec::new();
    for rel in rust_sources_under_src() {
        if is_test_only(&rel) || rel == "release.rs" {
            continue;
        }
        let source = read(&format!("src/{rel}"));
        let gated = cfg_test_lines(&source);
        let lines: Vec<&str> = source.lines().collect();
        for (i, line) in lines.iter().enumerate() {
            if gated[i] {
                continue;
            }
            let trimmed = line.trim_start();
            if trimmed.starts_with("//") || trimmed.starts_with('*') {
                continue;
            }
            for needle in needles {
                let Some(at) = line.find(needle) else {
                    continue;
                };
                // `fn name(` is the declaration, and a `use` brings the name
                // into scope; neither writes anything.
                if line[..at].trim_end().ends_with("fn") || trimmed.starts_with("use ") {
                    continue;
                }
                found.push((needle.to_owned(), rel.clone(), enclosing_fn(&lines, i)));
            }
        }
    }
    found.sort();
    found.dedup();
    let mut expected: Vec<(String, String, String)> = CLIPBOARD_WRITERS
        .iter()
        .map(|(n, f, func)| ((*n).to_owned(), (*f).to_owned(), (*func).to_owned()))
        .collect();
    expected.sort();
    assert_eq!(
        found, expected,
        "the set of clipboard writers changed. Every write either goes through \
         egui's copy channel and `write_excluded_from_history`, or is the \
         recovery code's one exception (D8); a new writer is a decision about \
         what reaches the clipboard without the exclusion formats or the \
         30-second clear, so it is pinned rather than left to review."
    );
}

/// A raw string ending in a backslash ends at its quote: the scanner used to
/// read `\"` there as an escaped quote and see every later line inside out,
/// which put most of `ui/window.rs`'s test module outside its gate.
#[test]
fn a_raw_string_ending_in_a_backslash_does_not_invert_the_scan() {
    let fixture = concat!(
        "fn production() {\n",
        "    let a = r\"C:\\dir\\\";\n",
        "    let b = r#\"a \"quoted\" { brace\"#;\n",
        "    let c = br\"bytes\\\";\n",
        "}\n",
        "#[cfg(test)]\n",
        "mod tests {\n",
        "    fn inside() { let _ = \"{\"; }\n",
        "    fn also_inside() {}\n",
        "}\n",
    );
    let gated = cfg_test_lines(fixture);
    let lines: Vec<&str> = fixture.lines().collect();
    for (i, line) in lines.iter().enumerate() {
        assert_eq!(gated[i], i >= 5, "line {}: {line:?}", i + 1);
    }
}
