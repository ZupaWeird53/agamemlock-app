//! `agamemlock-decrypt` — emergency command-line vault decryptor.
//!
//! # Why this binary exists
//!
//! AgamemLock ships through the Microsoft Store as a single GUI executable. If
//! that executable ever stops launching — a Windows update breaks the GPU
//! rendering stack `eframe` sits on, the Store listing is withdrawn, the MSIX
//! package fails to install on a future OS — the vault file on disk is still
//! perfectly good ciphertext with no way to read it. This binary is that way.
//!
//! It therefore has two hard rules:
//!
//! 1. **No GUI dependency.** It pulls in `crypto`, `vault`, `notes`, `platform`
//!    and the four `security` submodules those need (`crash_guard`, `memlock`,
//!    `password`, `tpm`), and nothing else. `egui`, `eframe`,
//!    `arboard`, `rfd` and `image` are not in its dependency graph, so no
//!    breaking change in any UI crate can stop it compiling. That is also why
//!    the modules below are included by `#[path]` rather than through a shared
//!    library: a library holding the whole application would drag the UI stack
//!    back in.
//! 2. **No second implementation of the format.** It calls
//!    [`vault::storage::read_vault_bytes_at`] and [`vault::storage::decode_vault`]
//!    — the exact functions the GUI calls. There is one decoder in this project
//!    and this binary is not a copy of it. A vault that opens in the app opens
//!    here, and a vault that does not open here would not have opened there.
//!
//! # Usage
//!
//! ```text
//! agamemlock-decrypt --vault <PATH> [--format plain|json]
//! ```
//!
//! # Two secrets, for a backup that takes two
//!
//! A full vault backup written by container `0x09` or later is protected by the
//! backup password **and** a 128-bit recovery code, and neither opens it alone
//! — see [`crate::crypto::recovery_code`] for why a backup needs the second
//! secret that a live vault does not.
//!
//! This tool asks for both, and it asks for the second one **only when the file
//! says it needs one**: `recovery_code_required` is a plaintext flag at a fixed
//! offset in the header, so the file itself decides, and an operator restoring
//! something years old does not have to remember what kind of backup it was.
//!
//! Both are read through `rpassword`, straight from the console device with echo
//! disabled. There is deliberately **no `--recovery-code` option**: an option
//! would put a secret in this process's argument list, where any other process
//! on the machine can read it, and in the shell history after that.
//!
//! Entry is forgiving about everything except the code itself — grouping,
//! spacing and case are normalised, and `O`/`I`/`L` are read as `0`/`1`/`1`. A
//! code whose check character does not match is refused locally, before any
//! derivation is attempted, with exit code 2: it is a typing mistake, not a
//! failed authentication, and this tool charges nothing for it because it
//! charges nothing for anything (see below).
//!
//! A wrong password and a wrong recovery code are **one** outcome here, exactly
//! as they are in the application: one key is derived from both, so the tool
//! reports authentication failure and exit code 4 without saying — or being able
//! to say — which of the two was wrong.
//!
//! `--vault` is required and takes no default. This tool is run from outside the
//! package — often against a copy of the vault on another machine entirely — so
//! there is no package identity to resolve a path from, and the packaged and
//! unpackaged locations differ. The GUI's lock screen has a [Copy path] button
//! for exactly this.
//!
//! # Output
//!
//! Decrypted note text goes to **stdout**; every diagnostic goes to **stderr**.
//! The export is everything the vault holds about its notes — including each
//! note's tag (its *section*, in the code) and the vault's seven tag names, which
//! the plain format lists under the header and the JSON format carries as
//! `vault.sections` and per-note `section` / `section_name`.
//! That split is what makes `agamemlock-decrypt --vault v --format json > out.json`
//! produce a clean file while the warnings stay on the terminal.
//!
//! SECURITY: this tool writes plaintext notes to standard output. That is its
//! entire purpose, and it is why nothing equivalent is exposed in the GUI. Run
//! it on a trusted machine, and remember that a redirected file is unencrypted.
//!
//! # The failed-attempt throttle does not apply here
//!
//! Deliberately, and it costs nothing. This binary calls
//! [`vault::storage::decode_vault`] directly and never touches
//! `security::attempts`: it neither reads the counter trailer nor writes one,
//! and it opens the vault file read-only, so a run leaves the file — trailer
//! included — byte-identical. Scripting it is therefore an unthrottled guessing
//! loop against a vault.
//!
//! That grants an attacker nothing, because the throttle never protected
//! against this. It prices guessing *through the application*, on the machine
//! the vault lives on. Anyone who can run this tool against a vault file can
//! equally copy those bytes and mount the same loop with 200 lines of their own
//! code, where no counter of ours applies. What actually bounds an offline
//! attack is Argon2id at the cost the vault file declares — m=256 MiB, t=3, p=4
//! for every file this build's companion writes, one full derivation per guess,
//! memory-hard so the cost cannot be parallelised away — plus the TPM binding
//! when it is on, which keeps the file unopenable off its original machine
//! whatever the password. See `security::attempts`' module documentation, which
//! states the same boundary from the other side.
//!
//! # Exit codes
//!
//! | Code | Meaning                                                      |
//! |------|--------------------------------------------------------------|
//! | 0    | Success — the real vault was decrypted and written to stdout  |
//! | 1    | This binary must not be used, or its output did not land: the |
//! |      | cryptographic self-test failed, or stdout could not be written|
//! | 2    | Usage error (bad or missing arguments, or a mistyped code)    |
//! | 3    | The vault file could not be read                              |
//! | 4    | Authentication failed — the secrets did not open this vault   |
//! | 5    | Not a vault this build can read — an older format, a damaged  |
//! |      | or truncated file, or not an AgamemLock file at all           |
//! | 6    | TPM error — see the message for which one                     |
//! | 7    | Could not read a password from the terminal                   |
//! | 8    | An unexpected internal error from the storage layer           |
//!
//! These are a stable interface. A script branching on `$LASTEXITCODE`
//! is the realistic way this tool gets used years from now, so a code never
//! changes meaning: `the_exit_code_map_is_a_stable_contract` pins every
//! number by value and checks this table names each one.

#![deny(unsafe_code)]
#![warn(clippy::all, clippy::pedantic)]
#![allow(clippy::module_name_repetitions)]
// The included modules carry the whole vault API — encoding, saving, atomic
// writes, TPM sealing, password changes. This binary deliberately uses only the
// read path, so most of it is unreachable *here* while being very much alive in
// the `agamemlock` binary that compiles the same files. Narrowing the shared
// modules to what the decryptor happens to need is exactly the divergence this
// design exists to prevent, so the unused half is allowed rather than removed.
#![allow(dead_code)]
// Justified exactly as in `main.rs`: the prose here names the product and OS
// APIs in running text, and back-ticking every occurrence hurts readability.
#![allow(clippy::doc_markdown)]

// ── Shared core, included from the application's own sources ─────────────────
//
// `src/bin/decrypt.rs` is a separate crate root, so it cannot `use` the modules
// declared in `main.rs`. Re-declaring them by path compiles the very same files
// into this binary: not a copy, not a reimplementation — the same source text
// the GUI is built from, so the two can never drift apart.
//
// `security` is the one exception: it is assembled by hand in
// `decrypt_security/mod.rs` because `security::wipe` reaches into `crate::app`,
// which exists only in the GUI binary. See that file for the details.

#[path = "../crypto/mod.rs"]
mod crypto;
#[path = "../notes/mod.rs"]
mod notes;
// `vault::storage` resolves the default vault directory through
// `platform::vault_dir`. This tool always reads an explicit path, but the
// module still has to be present for `vault` to compile.
#[path = "../platform/mod.rs"]
mod platform;
#[path = "../vault/mod.rs"]
mod vault;

#[path = "decrypt_security/mod.rs"]
mod security;

use std::fmt::Write as _;
use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;

use zeroize::Zeroize;

use crate::crypto::recovery_code::{RecoveryCode, CODE_CHARS as RECOVERY_CODE_CHARS};
use crate::notes::model::{Note, Section, SectionNames, VaultPayload};
use crate::vault::error::UnlockFailure;
use crate::vault::storage;

// ── Exit codes ───────────────────────────────────────────────────────────────

const EXIT_USAGE: u8 = 2;
const EXIT_READ_FAILED: u8 = 3;
const EXIT_AUTH_FAILED: u8 = 4;
/// The file is not a container this build can read — a dropped format version,
/// a damaged or truncated file, or not an AgamemLock file at all.
///
/// `5` was free: it is the one code between "authentication failed" and "TPM
/// error" that no earlier build ever used, so nothing that parses this tool's
/// exit status is given a new meaning for a number it already knew.
const EXIT_UNREADABLE: u8 = 5;
const EXIT_TPM: u8 = 6;
const EXIT_NO_TTY: u8 = 7;
const EXIT_INTERNAL: u8 = 8;

/// The exit code this failure earns.
///
/// One `match`, no string inspection. This binary used to carry its own
/// hand-copied duplicate of the storage layer's private error constant, plus a
/// second independent copy of the lock screen's "is this a TPM message?"
/// substring test — two places for the same idea to drift apart in two
/// binaries. The categories are the classification now, and the compiler
/// requires an answer for each of them.
fn exit_code_for(failure: &UnlockFailure) -> u8 {
    match failure {
        UnlockFailure::Auth => EXIT_AUTH_FAILED,
        UnlockFailure::Hardware(_) => EXIT_TPM,
        // A file this build cannot read at all, and — with `DamagedBody` — a
        // file whose contents this build cannot read. Not an authentication
        // failure: `Legacy` and `Malformed` are decided before any password is
        // used, and `DamagedBody` is decided after the header HMAC has already
        // verified the one that was typed. Telling the operator to try another
        // password would waste their time on a file that will never open under
        // any; `EXIT_AUTH_FAILED` is exactly the answer that would do that, so a
        // damaged body must not share it.
        //
        // It shares `EXIT_UNREADABLE` with the other two rather than claiming a
        // code of its own because the action a script or an operator takes is the
        // same for all three — go to a copy of the vault — and the sentences
        // below say which of the three it was. A new exit code would change what
        // this tool's status means for callers that already know the old set.
        UnlockFailure::DamagedBody | UnlockFailure::Legacy | UnlockFailure::Malformed => {
            EXIT_UNREADABLE
        }
        // A required input the run did not have, which is what code 2 already
        // means — so no number changes meaning and no number is added. In
        // practice `run` reads the header's flag and prompts for the code, so
        // this is unreachable from the command line; it is mapped rather than
        // unreachable because an exhaustive match that cannot be wrong is worth
        // more than an `unreachable!` that can.
        UnlockFailure::RecoveryCodeRequired => EXIT_USAGE,
        UnlockFailure::Internal(_) => EXIT_INTERNAL,
    }
}

const USAGE: &str = "\
agamemlock-decrypt — emergency AgamemLock vault decryptor

USAGE:
    agamemlock-decrypt --vault <PATH> [--format <plain|json>]

OPTIONS:
    --vault <PATH>            Absolute path to vault.agamemlock. Required.
                              A vault, a safety copy, or a backup.
                              An installed-from-the-Store build keeps its vault
                              in the package's own LocalState folder, not in
                              %APPDATA%\\AgamemLock. The lock screen's
                              [Copy path] button gives you the one in use.
    --format <plain|json>     Output format. Default: plain.
    -h, --help                Print this help and exit.

The master password is read from the terminal without echoing it.

A full vault backup also needs the recovery code shown when the backup was
taken. This tool asks for it only when the file says it needs one, reads it
the same way, and accepts it in any grouping or case. There is no option to
pass it on the command line: that would put it in the process argument list.
A wrong password and a wrong recovery code are one outcome, and this tool
cannot tell you which of the two it was.

Decrypted notes are written to stdout; diagnostics go to stderr, so
redirecting stdout captures the export and nothing else.

SECURITY: the output is plaintext. Anything you redirect it into is an
unencrypted copy of your vault.
";

// ── Argument parsing ─────────────────────────────────────────────────────────

/// The output format selected by `--format`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Format {
    Plain,
    Json,
}

/// A fully parsed, validated command line.
struct Args {
    vault: PathBuf,
    format: Format,
}

/// Parses `argv`, minus the program name.
///
/// Hand-rolled rather than delegating to an argument-parsing crate: this binary
/// is the last line of defence for a vault, and two options are not worth a
/// dependency that also has to keep compiling for the next twenty years.
fn parse_args<I: Iterator<Item = String>>(mut args: I) -> Result<Args, String> {
    let mut vault: Option<PathBuf> = None;
    let mut format = Format::Plain;

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--vault" => {
                let value = args
                    .next()
                    .ok_or_else(|| "--vault requires a path argument".to_string())?;
                if vault.is_some() {
                    return Err("--vault given more than once".to_string());
                }
                vault = Some(PathBuf::from(value));
            }
            "--format" => {
                let value = args
                    .next()
                    .ok_or_else(|| "--format requires a value (plain or json)".to_string())?;
                format = match value.as_str() {
                    "plain" => Format::Plain,
                    "json" => Format::Json,
                    other => {
                        return Err(format!(
                            "unknown --format value '{other}' (expected 'plain' or 'json')"
                        ))
                    }
                };
            }
            "-h" | "--help" => return Err(String::new()),
            other => return Err(format!("unexpected argument '{other}'")),
        }
    }

    let vault = vault.ok_or_else(|| "--vault <PATH> is required".to_string())?;
    Ok(Args { vault, format })
}

// ── Timestamps ───────────────────────────────────────────────────────────────

/// Formats a Unix timestamp in seconds as a UTC RFC 3339 string.
///
/// UTC, not local time: an export is a record, and a record whose timestamps
/// depend on the machine that produced it is ambiguous. A timestamp outside the
/// representable range renders as `"unknown"` rather than aborting the export —
/// a corrupt date is no reason to withhold the note it is attached to.
fn format_timestamp(unix_seconds: i64) -> String {
    chrono::DateTime::from_timestamp(unix_seconds, 0)
        .map_or_else(|| "unknown".to_string(), |dt| dt.to_rfc3339())
}

/// The current time as a UTC RFC 3339 string.
fn now_rfc3339() -> String {
    chrono::Utc::now().to_rfc3339()
}

/// Renders a note's 16-byte UUID as lowercase hyphenated hex.
fn format_uuid(id: &[u8; 16]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    // 32 hex digits plus the four hyphens of the 8-4-4-4-12 grouping.
    let mut out = String::with_capacity(36);
    for (index, byte) in id.iter().enumerate() {
        if matches!(index, 4 | 6 | 8 | 10) {
            out.push('-');
        }
        out.push(HEX[usize::from(byte >> 4)] as char);
        out.push(HEX[usize::from(byte & 0x0F)] as char);
    }
    out
}

// ── Output: plain text ───────────────────────────────────────────────────────

const RULE: &str =
    "================================================================================";
const THIN_RULE: &str =
    "--------------------------------------------------------------------------------";

/// Writes the payload as human-readable text.
fn write_plain<W: Write>(out: &mut W, payload: &VaultPayload) -> std::io::Result<()> {
    writeln!(out, "AgamemLock vault export — {}", now_rfc3339())?;
    writeln!(
        out,
        "Vault created:  {}",
        format_timestamp(payload.created_at)
    )?;
    writeln!(
        out,
        "Vault modified: {}",
        format_timestamp(payload.modified_at)
    )?;
    writeln!(out, "Notes:          {}", payload.notes.len())?;
    // The seven tag names, in their fixed order, each beside the colour it
    // belongs to — the colour key is what identifies a section whatever the
    // owner called it.
    writeln!(out, "Tags:")?;
    for section in Section::ALL {
        writeln!(
            out,
            "  {:<8}{}",
            section.key(),
            payload.section_names.name(section)
        )?;
    }
    writeln!(out)?;

    if payload.notes.is_empty() {
        writeln!(out, "{RULE}")?;
        writeln!(out, "This vault contains no notes.")?;
        writeln!(out, "{RULE}")?;
        return Ok(());
    }

    let total = payload.notes.len();
    for (index, note) in payload.notes.iter().enumerate() {
        writeln!(out, "{RULE}")?;
        writeln!(out, "Note {} of {}", index + 1, total)?;
        writeln!(out, "Title:    {}", note.title)?;
        writeln!(
            out,
            "Tag:      {}",
            plain_section(note.section, &payload.section_names)
        )?;
        writeln!(out, "Created:  {}", format_timestamp(note.created_at))?;
        writeln!(out, "Modified: {}", format_timestamp(note.modified_at))?;
        writeln!(out, "{THIN_RULE}")?;
        writeln!(out, "{}", note.content)?;
    }
    writeln!(out, "{RULE}")?;
    Ok(())
}

/// A note's tag as the plain format writes it: `Battle (blue)`, or `none`.
fn plain_section(section: Option<Section>, names: &SectionNames) -> String {
    section.map_or_else(
        || "none".to_string(),
        |s| format!("{} ({})", names.name(s), s.key()),
    )
}

// ── Output: JSON ─────────────────────────────────────────────────────────────

/// Escapes `s` into a JSON string literal, including the surrounding quotes.
///
/// Written out by hand instead of adding a JSON crate: this binary's whole value
/// is that it still builds when nothing else does, and every dependency is one
/// more thing that has to survive the next twenty years. Note titles and content
/// are arbitrary user text, so the escaping has to be complete — quotes,
/// backslashes, the named control escapes, and a `\u00XX` fallback for every
/// remaining C0 control character. Everything above U+001F other than `"` and
/// `\` is emitted as-is, which is valid UTF-8 JSON.
fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0C}' => out.push_str("\\f"),
            c if c < '\u{20}' => {
                // Writing into the `String` directly rather than allocating a
                // temporary through `format!`.
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Writes the payload as a single well-formed JSON object.
///
/// Shape:
///
/// ```json
/// {
///   "exported_at": "...",
///   "vault": {
///     "created_at": 0, "created_at_utc": "...", ..., "note_count": 0,
///     "sections": [ { "section": "red", "name": "Richard" }, ... ]
///   },
///   "notes": [
///     { "id": "...", "title": "...", "section": "blue", "section_name": "Battle",
///       ..., "content": "..." }
///   ]
/// }
/// ```
///
/// Each note carries both the raw Unix seconds and the rendered UTC string, so
/// an importing tool can sort on the integer without reparsing dates.
///
/// `vault.sections` always has seven entries, in the fixed order red, orange,
/// yellow, green, blue, indigo, violet; `name` is the name the vault shows,
/// which is the default mnemonic word where the owner set none. A note's
/// `section` is one of those seven keys and `section_name` its name, or both are
/// `null` for a note in no section.
fn write_json<W: Write>(out: &mut W, payload: &VaultPayload) -> std::io::Result<()> {
    writeln!(out, "{{")?;
    writeln!(out, "  \"exported_at\": {},", json_escape(&now_rfc3339()))?;
    writeln!(out, "  \"vault\": {{")?;
    writeln!(out, "    \"created_at\": {},", payload.created_at)?;
    writeln!(
        out,
        "    \"created_at_utc\": {},",
        json_escape(&format_timestamp(payload.created_at))
    )?;
    writeln!(out, "    \"modified_at\": {},", payload.modified_at)?;
    writeln!(
        out,
        "    \"modified_at_utc\": {},",
        json_escape(&format_timestamp(payload.modified_at))
    )?;
    writeln!(out, "    \"note_count\": {},", payload.notes.len())?;
    writeln!(out, "    \"sections\": [")?;
    for section in Section::ALL {
        let comma = if section == Section::Violet { "" } else { "," };
        writeln!(
            out,
            "      {{ \"section\": {}, \"name\": {} }}{comma}",
            json_escape(section.key()),
            json_escape(payload.section_names.name(section))
        )?;
    }
    writeln!(out, "    ]")?;
    writeln!(out, "  }},")?;
    writeln!(out, "  \"notes\": [")?;

    let last = payload.notes.len().saturating_sub(1);
    for (index, note) in payload.notes.iter().enumerate() {
        write_json_note(out, note, &payload.section_names)?;
        if index == last {
            writeln!(out)?;
        } else {
            writeln!(out, ",")?;
        }
    }

    writeln!(out, "  ]")?;
    writeln!(out, "}}")?;
    Ok(())
}

/// Writes one note object, indented into the `notes` array and without a
/// trailing newline so the caller can place the separating comma.
fn write_json_note<W: Write>(
    out: &mut W,
    note: &Note,
    names: &SectionNames,
) -> std::io::Result<()> {
    writeln!(out, "    {{")?;
    writeln!(
        out,
        "      \"id\": {},",
        json_escape(&format_uuid(&note.id))
    )?;
    writeln!(out, "      \"title\": {},", json_escape(&note.title))?;
    let (key, name) = note.section.map_or_else(
        || ("null".to_string(), "null".to_string()),
        |s| (json_escape(s.key()), json_escape(names.name(s))),
    );
    writeln!(out, "      \"section\": {key},")?;
    writeln!(out, "      \"section_name\": {name},")?;
    writeln!(out, "      \"created_at\": {},", note.created_at)?;
    writeln!(
        out,
        "      \"created_at_utc\": {},",
        json_escape(&format_timestamp(note.created_at))
    )?;
    writeln!(out, "      \"modified_at\": {},", note.modified_at)?;
    writeln!(
        out,
        "      \"modified_at_utc\": {},",
        json_escape(&format_timestamp(note.modified_at))
    )?;
    writeln!(out, "      \"content\": {}", json_escape(&note.content))?;
    write!(out, "    }}")
}

// ── Main ─────────────────────────────────────────────────────────────────────

fn main() -> ExitCode {
    // `PRIV-01`, as in `main.rs`: no heap in a Windows crash report, and in a
    // release build the panic wipe of every registered key buffer before the
    // abort. This tool holds no `App`, so the registered regions are all it
    // wipes; it prints plaintext only where the owner asks it to.
    security::crash_guard::install();

    // The same gate `main.rs` applies, through the same entry points: a build
    // whose cryptography no longer matches the pinned vectors cannot be trusted
    // to decrypt a vault, and a recovery tool that silently produces wrong
    // plaintext is worse than one that refuses to run.
    //
    // `M-05` — six primitives, not two. The four added are HMAC-SHA256
    // (RFC 4231), HKDF-SHA256 (RFC 5869), X25519 (RFC 7748) and Ed25519
    // (RFC 8032). This binary needs the first two directly: the header MAC key
    // is HMAC-SHA256 over the master key, and a vault it is asked to open may
    // be hardware-bound or recovery-code protected, both of which mix their
    // second secret in with HKDF-SHA256. The curve pair it does not use on this
    // path, and it runs them anyway — this is the recovery tool, and the whole
    // reason it exists is to be the binary that tells you whether the
    // cryptography in front of you is sound.
    //
    // `BUG-29` — a machine without the memory for one derivation is told that,
    // not that this binary is broken. There is nothing to run it for either way.
    let argon2id = crypto::kdf::known_answers();
    if let crypto::kdf::KnownAnswers::NotEnoughMemory(message) = &argon2id {
        eprintln!("agamemlock-decrypt: {message}");
        return ExitCode::from(1);
    }
    if argon2id != crypto::kdf::KnownAnswers::Matched
        || !crypto::cipher::selftest()
        || !crypto::kdf::hmac_selftest()
        || !crypto::kdf::hkdf_selftest()
        || !crypto::ecdh::selftest()
        || !crypto::identity::selftest()
    {
        eprintln!("agamemlock-decrypt: CRYPTOGRAPHIC SELF-TEST FAILED");
        eprintln!();
        eprintln!("This binary does not reproduce the known-answer test vectors for");
        eprintln!("one or more of Argon2id, XChaCha20-Poly1305, HMAC-SHA256,");
        eprintln!("HKDF-SHA256, X25519 and Ed25519, so it cannot correctly decrypt");
        eprintln!("a vault written by a correct build. It refuses to run.");
        eprintln!();
        eprintln!("Rebuild from a clean checkout with the toolchain pinned in");
        eprintln!("rust-toolchain.toml. Your vault file has not been touched.");
        return ExitCode::from(1);
    }

    let args = match parse_args(std::env::args().skip(1)) {
        Ok(args) => args,
        Err(message) => {
            if message.is_empty() {
                // `--help`: usage on stdout, success.
                print!("{USAGE}");
                return ExitCode::SUCCESS;
            }
            eprintln!("agamemlock-decrypt: {message}");
            eprintln!();
            eprint!("{USAGE}");
            return ExitCode::from(EXIT_USAGE);
        }
    };

    run(&args)
}

/// The typed password, put through the application's password input rule
/// (`security::password::normalize_input`, `DEC-4`): printable ASCII, at most
/// 150 characters. Every password box in the application applies the same
/// function as it is typed or pasted into, so a vault's password is always one
/// this rule leaves unchanged — and a password pasted here whole, past the cap
/// or with a stray TAB, opens what it opened there.
fn as_the_application_takes_it(mut typed: String) -> String {
    security::password::normalize_input(&mut typed);
    typed
}

/// Reads a recovery code from the terminal and parses it.
///
/// Called only when the container's own header says it needs one — see [`run`].
///
/// SECURITY: read through `rpassword`, straight from the console device with
/// echo disabled, exactly as the password is. A recovery code is key material:
/// it must not reach the terminal, the shell history or this process's argument
/// list, which is why there is no option to pass it on the command line. The
/// typed buffer is zeroized before this function returns on every path,
/// including the two failures.
///
/// # Errors
/// Returns the [`ExitCode`] to exit with: [`EXIT_NO_TTY`] when the terminal
/// will not give a line, and [`EXIT_USAGE`] when what was typed is not a code.
/// The second is a **local** refusal — the check character, the length or a
/// symbol no code uses — so nothing was derived, no vault byte was read, and
/// nothing is said or implied about the password.
fn prompt_recovery_code() -> Result<RecoveryCode, ExitCode> {
    eprintln!();
    eprintln!("This backup needs its recovery code as well as the password.");
    eprintln!("It is the {RECOVERY_CODE_CHARS}-character code shown when the backup was");
    eprintln!("taken. Grouping, spacing and case do not matter.");

    let mut typed = match rpassword::prompt_password("Recovery code: ") {
        Ok(typed) => typed,
        Err(e) => {
            eprintln!("agamemlock-decrypt: could not read a recovery code from the terminal: {e}");
            return Err(ExitCode::from(EXIT_NO_TTY));
        }
    };
    let parsed = RecoveryCode::parse(&typed);
    typed.zeroize();
    drop(typed);

    parsed.map_err(|e| {
        eprintln!();
        eprintln!("agamemlock-decrypt: {e}");
        eprintln!("Nothing was decrypted and your vault file has not been touched.");
        ExitCode::from(EXIT_USAGE)
    })
}

fn run(args: &Args) -> ExitCode {
    // Read the file before asking for the password: there is no point making
    // someone type a master password to be told the path was wrong. This also
    // applies the storage layer's size cap before anything is allocated.
    let bytes = match storage::read_vault_bytes_at(&args.vault) {
        Ok(bytes) => bytes,
        Err(e) => {
            eprintln!(
                "agamemlock-decrypt: cannot read vault at {}",
                args.vault.display()
            );
            eprintln!("  {e}");
            return ExitCode::from(EXIT_READ_FAILED);
        }
    };

    // `ARCH-04`: and check that it is a vault before asking for the password,
    // for the same reason. A file that is not a container, or is one an older
    // build wrote, gets its answer — exit code 5 and `vault::error`'s sentence —
    // without anyone typing a secret for it. Nothing about a password decides
    // this, so answering early says nothing a wrong password could not.
    //
    // The same header also says whether this is a two-secret backup:
    // `recovery_code_required` is a plaintext flag at a fixed offset, read here
    // once. The decode below parses it again itself; anything the header passes
    // here and the container then fails on is still reported through the one
    // error path at the end of this function.
    let needs_code = match vault::format::parse_header(&bytes) {
        Ok(header) => header.recovery_code_required,
        Err(e) => {
            eprintln!("Vault: {}", args.vault.display());
            return report_failure(&UnlockFailure::from(e), false);
        }
    };

    eprintln!("Vault: {}", args.vault.display());
    eprintln!("SECURITY: decrypted notes will be written to standard output.");

    // `rpassword` reads straight from the console device with echo disabled, so
    // the password never reaches the terminal, the shell history, or a process
    // argument list.
    let mut password = match rpassword::prompt_password("Master password: ") {
        Ok(password) => as_the_application_takes_it(password),
        Err(e) => {
            eprintln!("agamemlock-decrypt: could not read a password from the terminal: {e}");
            return ExitCode::from(EXIT_NO_TTY);
        }
    };

    // A two-secret backup takes the recovery code as well, and which kind of
    // file this is came from the file's own header, above.
    let code = if needs_code {
        match prompt_recovery_code() {
            Ok(code) => Some(code),
            Err(exit) => {
                password.zeroize();
                return exit;
            }
        }
    } else {
        None
    };

    // The one decode call, in its one-secret and two-secret forms. `result`
    // owns its contents, so the borrow of `password` ends here and the buffer is
    // wiped on the next line whatever the outcome — success, wrong password,
    // wrong recovery code, or TPM failure.
    //
    // Both arms return the payload alone. This tool prints the notes and exits,
    // so the key the vault was opened under has no second use here — unlike the
    // application, which keeps it for the next save.
    let result = match &code {
        Some(code) => {
            storage::decode_vault_real_with_recovery_code(password.as_bytes(), code, &bytes)
        }
        None => storage::decode_vault_real(password.as_bytes(), &bytes),
    };
    password.zeroize();
    drop(password);
    drop(code);

    match result {
        Ok(payload) => emit(args.format, &payload),
        Err(failure) => report_failure(&failure, needs_code),
    }
}

/// Prints what went wrong and returns the exit code it earns.
///
/// Every sentence the first line prints comes from `vault::error`, which is the
/// one place the wording lives. Nothing here rewords anything: a second copy of
/// a sentence in a second binary is a second thing to drift.
///
/// `needs_code` says whether the container declared a recovery code, which
/// decides only how the authentication failure is *phrased* — it never says
/// which secret was wrong, because nothing here knows. One key is derived from
/// both.
fn report_failure(failure: &UnlockFailure, needs_code: bool) -> ExitCode {
    eprintln!();
    eprintln!("agamemlock-decrypt: {failure}");
    match failure {
        UnlockFailure::Auth => {
            // Deliberately uninformative: a wrong password, a wrong
            // recovery code and an edited header are one outcome with
            // one message. Which of the secrets was wrong is not
            // something this tool knows — one key is derived from both
            // — and it is not something it would say if it did.
            if needs_code {
                eprintln!(
                    "The password was wrong, or the recovery code was, or this \
                         vault's header has been altered."
                );
            } else {
                eprintln!("The password was wrong, or this vault's header has been altered.");
            }
        }
        UnlockFailure::DamagedBody => {
            // The sentence above — `vault::error`'s own — has already said
            // the password is right and the contents are not. The header
            // HMAC verified under it, so the operator must not be sent
            // looking for another password; what is left to try is
            // another copy of the vault, and this tool reads any of them.
            eprintln!("No password will open this copy of the vault.");
            eprintln!(
                "Try the same password on another: vault.agamemlock.tmp, a \
                     vault-safety-<timestamp>.agamemlock file in the vault folder, or a \
                     backup."
            );
        }
        UnlockFailure::Hardware(h) => {
            eprintln!(
                "This vault is hardware-bound (TPM). It can only be decrypted on the \
                     machine whose TPM sealed it, with that TPM's key still present."
            );
            let detail = h.detail();
            if !detail.is_empty() {
                eprintln!("  platform detail: {detail}");
            }
        }
        UnlockFailure::Legacy => {
            eprintln!("No password will open it. Use the AgamemLock build that wrote it.");
        }
        UnlockFailure::Malformed => {
            eprintln!("No password will open it. Check that --vault names the right file.");
        }
        UnlockFailure::RecoveryCodeRequired => {
            // Unreachable from the command line: `run` reads the
            // header's flag and prompts for the code before decoding.
            eprintln!(
                "This file is a backup that takes two secrets. Run this tool again \
                     against it; it will ask for the recovery code after the password."
            );
        }
        UnlockFailure::Internal(_) => {
            eprintln!("This is an internal error, not a wrong password. Your vault file has");
            eprintln!("not been modified — this tool only ever reads it.");
        }
    }
    ExitCode::from(exit_code_for(failure))
}

/// Writes `payload` to stdout in `format`.
fn emit(format: Format, payload: &VaultPayload) -> ExitCode {
    let stdout = std::io::stdout();
    let mut out = std::io::BufWriter::new(stdout.lock());

    let written = match format {
        Format::Plain => write_plain(&mut out, payload),
        Format::Json => write_json(&mut out, payload),
    };

    // The flush matters: a `BufWriter` dropped with a full buffer swallows the
    // write error, and a truncated export that reports success is exactly the
    // failure this tool exists to prevent.
    if let Err(e) = written.and_then(|()| out.flush()) {
        eprintln!("agamemlock-decrypt: failed to write output: {e}");
        return ExitCode::FAILURE;
    }

    eprintln!("Decrypted {} note(s).", payload.notes.len());
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {

    /// `DEC-4`: the prompt takes a password exactly as the application's boxes
    /// do. A password pasted whole — past the 150-character cap, with a stray
    /// TAB — becomes the one the application stored.
    #[test]
    fn the_prompt_takes_a_password_as_the_application_does() {
        let pasted = format!("{}\t", "Ab1!".repeat(60));
        let mut as_the_box_took_it = pasted.clone();
        security::password::normalize_input(&mut as_the_box_took_it);
        assert_eq!(as_the_application_takes_it(pasted), as_the_box_took_it);
        assert_eq!(as_the_box_took_it.len(), 150);
    }
    use super::*;

    #[test]
    fn parses_vault_and_default_format() {
        let args = parse_args(
            ["--vault", "C:\\v\\vault.agamemlock"]
                .iter()
                .map(|s| (*s).to_string()),
        )
        .unwrap();
        assert_eq!(args.vault, PathBuf::from("C:\\v\\vault.agamemlock"));
        assert!(args.format == Format::Plain);
    }

    #[test]
    fn parses_json_format() {
        let args = parse_args(
            ["--vault", "v", "--format", "json"]
                .iter()
                .map(|s| (*s).to_string()),
        )
        .unwrap();
        assert!(args.format == Format::Json);
    }

    #[test]
    fn vault_is_required() {
        assert!(parse_args(["--format", "json"].iter().map(|s| (*s).to_string())).is_err());
    }

    #[test]
    fn rejects_unknown_format() {
        assert!(parse_args(
            ["--vault", "v", "--format", "yaml"]
                .iter()
                .map(|s| (*s).to_string())
        )
        .is_err());
    }

    /// The one note the payload fixtures carry, in a section.
    fn fixture_note() -> Note {
        let mut note = Note::new([7u8; 16], "Old note", "old secret", 1_700_000_000).unwrap();
        note.section = Some(Section::Blue);
        note
    }

    /// A current payload: one note in a section, one in none, and two of the
    /// seven tag names changed.
    fn fixture_payload() -> VaultPayload {
        let mut p = VaultPayload::new(1_700_000_000);
        p.modified_at = 1_700_000_001;
        p.autolock_minutes = 480;
        p.notes = vec![fixture_note()];
        p.add_note([8u8; 16], "Loose", "no tag", 1_700_000_002)
            .unwrap();
        let mut names: [String; crate::notes::model::SECTION_COUNT] = Default::default();
        names[4] = "Work".to_owned();
        names[0] = "Do \"it\"".to_owned();
        p.rename_sections(&names, 1_700_000_003).unwrap();
        p
    }

    /// This binary reads the payload version the library writes, and refuses
    /// every older one as **legacy** — through the library's own code.
    ///
    /// `decrypt.rs` is a separate crate root, so it has no library to link
    /// against: it re-declares `crypto`, `notes`, `platform` and `vault` by
    /// `#[path]` from the same source files the GUI compiles. It therefore
    /// carries no payload decode of its own — `storage::decode_vault` calls
    /// `format::deserialize_payload`, and that is the one and only decode in this
    /// binary too, which is exactly why it cannot fall behind.
    ///
    /// The older layouts have no read path anywhere any more (see
    /// `notes::model::PAYLOAD_VERSION`), so the hand-serialised fixtures this
    /// test used to carry for versions 1 to 4 went with them. What is left to
    /// assert is the refusal and its category: `Legacy`, which exits
    /// `EXIT_UNREADABLE` and prints the older-version sentence — never the
    /// wrong-password one.
    #[test]
    fn this_binary_reads_the_current_payload_and_refuses_every_older_one() {
        use crate::notes::model::{LAST_LEGACY_PAYLOAD_VERSION, PAYLOAD_VERSION};
        use crate::vault::format::{deserialize_payload, serialize_payload};

        let bytes = serialize_payload(&fixture_payload()).unwrap();
        assert_eq!(bytes[0], PAYLOAD_VERSION);
        let payload = deserialize_payload(&bytes).expect("the current payload must open");
        let mut out = Vec::new();
        write_plain(&mut out, &payload).unwrap();
        let text = String::from_utf8(out).unwrap();
        assert!(text.contains("Old note"), "{text}");
        assert!(text.contains("old secret"), "{text}");

        for version in 1..=LAST_LEGACY_PAYLOAD_VERSION {
            let mut old = bytes.clone();
            old[0] = version;
            let failure = UnlockFailure::from(deserialize_payload(&old).unwrap_err());
            assert_eq!(failure, UnlockFailure::Legacy, "payload v{version}");
            assert_eq!(exit_code_for(&failure), EXIT_UNREADABLE);
            assert_ne!(exit_code_for(&failure), EXIT_AUTH_FAILED);
            assert!(failure.to_string().contains("older version"), "{failure}");
        }
    }

    /// The plain export names every note's tag and lists the vault's seven
    /// names, in order, beside their colours.
    #[test]
    fn the_plain_export_reports_tags_and_tag_names() {
        let mut out = Vec::new();
        write_plain(&mut out, &fixture_payload()).unwrap();
        let text = String::from_utf8(out).unwrap();

        let listing = [
            "  red     Do \"it\"",
            "  orange  Of",
            "  yellow  York",
            "  green   Gave",
            "  blue    Work",
            "  indigo  In",
            "  violet  Vain",
        ]
        .join("\n");
        assert!(text.contains(&format!("Tags:\n{listing}\n")), "{text}");
        assert!(
            text.contains("Title:    Old note\nTag:      Work (blue)\n"),
            "{text}"
        );
        assert!(text.contains("Title:    Loose\nTag:      none\n"), "{text}");
    }

    /// The JSON export carries the documented shape: `vault.sections` with all
    /// seven entries, and `section` / `section_name` on every note — strings
    /// for a tagged note, `null` for one in no section — with names escaped.
    #[test]
    fn the_json_export_carries_sections_in_the_documented_shape() {
        let mut out = Vec::new();
        write_json(&mut out, &fixture_payload()).unwrap();
        let json = String::from_utf8(out).unwrap();

        assert!(
            json.contains("\"note_count\": 2,\n    \"sections\": ["),
            "{json}"
        );
        assert!(
            json.contains("{ \"section\": \"red\", \"name\": \"Do \\\"it\\\"\" },"),
            "{json}"
        );
        assert!(
            json.contains("{ \"section\": \"blue\", \"name\": \"Work\" },"),
            "{json}"
        );
        // The last of the seven carries no trailing comma.
        assert!(
            json.contains("{ \"section\": \"violet\", \"name\": \"Vain\" }\n    ]"),
            "{json}"
        );
        assert_eq!(json.matches("{ \"section\": ").count(), 7);
        assert!(
            json.contains("\"section\": \"blue\",\n      \"section_name\": \"Work\","),
            "{json}"
        );
        assert!(
            json.contains("\"section\": null,\n      \"section_name\": null,"),
            "{json}"
        );
        // Balanced, which a hand-written emitter can get wrong.
        assert_eq!(json.matches('{').count(), json.matches('}').count());
        assert_eq!(json.matches('[').count(), json.matches(']').count());

        // The documentation of `write_json` states the shape this emits. Read
        // from above the test module, or the needles would find themselves.
        let source = include_str!("decrypt.rs")
            .split_once("#[cfg(test)]")
            .expect("the production half precedes the tests")
            .0;
        for needle in [
            "\"sections\": [ { \"section\": \"red\", \"name\": \"Richard\" }",
            "\"section_name\"",
        ] {
            assert!(
                source.contains(needle),
                "the documented shape lacks {needle}"
            );
        }
    }

    /// This binary opens a two-secret backup, and will not open it with either
    /// secret alone.
    ///
    /// The emergency decryptor is the last way into a vault, so "a backup needs
    /// two secrets" is only true if this tool honours both. It goes through
    /// `storage::decode_vault_real_with_recovery_code` — the same function the
    /// application's Restore flow calls, from the same source file — so what is
    /// tested here is the wiring rather than a second implementation.
    ///
    /// The terminal prompts are not exercised: they need a console device. What
    /// they produce is a `RecoveryCode`, and that is what this hands over.
    #[test]
    fn this_binary_opens_a_two_secret_backup() {
        use crate::crypto::kdf::SessionKey;
        use crate::crypto::recovery_code::RecoveryCode;
        use crate::vault::storage::{encode_vault, EncodeOptions};

        const PASSWORD: &[u8] = b"BackupPass1!Safe";
        const UUID: [u8; 16] = [0x7Au8; 16];

        let mut payload = VaultPayload::new(1_700_000_000);
        payload
            .add_note([0x01u8; 16], "Recovered", "two secrets", 1_700_000_000)
            .unwrap();

        let code = RecoveryCode::generate().unwrap();
        let bytes = encode_vault(
            &SessionKey::fresh_with_recovery_code(PASSWORD, &code, &UUID).unwrap(),
            &payload,
            &EncodeOptions::plain(UUID, Some("Backup")),
        )
        .unwrap();

        // The header says, in the clear, that two secrets are needed — which is
        // what `run` reads to decide whether to prompt for the second one.
        let header = crate::vault::format::parse_header(&bytes).unwrap();
        assert!(
            header.recovery_code_required,
            "the fixture backup does not declare a recovery code"
        );

        // Both secrets: the notes come out, and they render.
        let opened =
            storage::decode_vault_real_with_recovery_code(PASSWORD, &code, &bytes).unwrap();
        assert_eq!(opened.notes.len(), 1);
        assert_eq!(opened.notes[0].content, "two secrets");
        let mut out = Vec::new();
        write_plain(&mut out, &opened).unwrap();
        assert!(String::from_utf8(out).unwrap().contains("two secrets"));

        // The password alone — the one-secret path this tool takes for every
        // other file — is refused before any key is derived, and earns the
        // usage code rather than the authentication one.
        let failure = storage::decode_vault_real(PASSWORD, &bytes).unwrap_err();
        assert_eq!(failure, UnlockFailure::RecoveryCodeRequired);
        assert_eq!(exit_code_for(&failure), EXIT_USAGE);

        // A wrong code is one indistinguishable authentication failure, with the
        // same exit code a wrong password earns.
        let other = RecoveryCode::generate().unwrap();
        let wrong_code =
            storage::decode_vault_real_with_recovery_code(PASSWORD, &other, &bytes).unwrap_err();
        let wrong_password =
            storage::decode_vault_real_with_recovery_code(b"WrongPass1!xyz", &code, &bytes)
                .unwrap_err();
        assert_eq!(wrong_code, UnlockFailure::Auth);
        assert_eq!(wrong_password, UnlockFailure::Auth);
        assert_eq!(wrong_code, wrong_password);
        assert_eq!(exit_code_for(&wrong_code), exit_code_for(&wrong_password));
        assert_eq!(exit_code_for(&wrong_code), EXIT_AUTH_FAILED);
        assert_eq!(wrong_code.to_string(), wrong_password.to_string());
    }

    /// A mistyped recovery code never reaches a decode in this binary.
    ///
    /// `run` parses what was typed before it calls anything in `storage`, and
    /// `RecoveryCode::parse` is the only way to a `RecoveryCode` — so a code
    /// with a bad check character cannot be handed to the two-secret entry
    /// point at all. Read off the source, because what matters is the order.
    /// `ARCH-04`: a file that is not a vault is answered before the password is
    /// asked for.
    ///
    /// The header is parsed — and a failure reported, with its exit code —
    /// ahead of the prompt, so nobody types a master password at a path that
    /// names the wrong file. Read off the source, because the prompt needs a
    /// console device and cannot run here; the half that can run is asserted
    /// too: what a non-vault and a legacy file are reported as.
    #[test]
    fn arch_04_the_file_is_checked_before_the_password_is_asked_for() {
        let source = include_str!("decrypt.rs");
        let body = source
            .split_once("fn run(args: &Args) -> ExitCode {")
            .expect("run must exist")
            .1;
        let at = |needle: &str| {
            body.find(needle)
                .unwrap_or_else(|| panic!("run no longer contains {needle:?}"))
        };
        assert!(
            at("vault::format::parse_header(&bytes)") < at("prompt_password("),
            "the password is asked for before the file is known to be a vault"
        );
        assert!(
            at("report_failure(&UnlockFailure::from(e), false)") < at("prompt_password("),
            "a header that will not parse is not reported before the prompt"
        );

        let not_a_vault = b"this is a text file, not a vault".to_vec();
        let failure = UnlockFailure::from(
            crate::vault::format::parse_header(&not_a_vault).expect_err("not a vault"),
        );
        assert_eq!(exit_code_for(&failure), EXIT_UNREADABLE);
    }

    #[test]
    fn a_mistyped_recovery_code_is_refused_before_any_decode() {
        let source = include_str!("decrypt.rs");
        // `run` reads the flag, asks for the code, and only then decodes. The
        // parse itself lives in `prompt_recovery_code`, checked below.
        let body = source
            .split_once("fn run(args: &Args) -> ExitCode {")
            .expect("run must exist")
            .1;
        let at = |needle: &str| {
            body.find(needle)
                .unwrap_or_else(|| panic!("run no longer contains {needle:?}"))
        };
        assert!(
            at("recovery_code_required") < at("prompt_recovery_code()"),
            "the file's own flag must decide whether a code is asked for"
        );
        assert!(
            at("prompt_recovery_code()") < at("let result = match &code"),
            "the code must be read and parsed before any decode is attempted"
        );
        // `run` itself never parses a code, so there is no second route that
        // could reach a decode with an unchecked one.
        assert!(
            !body.contains(concat!("RecoveryCode::", "parse(")),
            "the parse belongs in prompt_recovery_code, which is the only way in"
        );

        // …and the prompt parses what was typed and returns an exit code on
        // failure, without ever reaching `storage`.
        let prompt = source
            .split_once("fn prompt_recovery_code() -> Result<RecoveryCode, ExitCode> {")
            .expect("prompt_recovery_code must exist")
            .1;
        let prompt = prompt.split_once("\n}").expect("the function must end").0;
        assert!(
            prompt.contains(concat!("RecoveryCode::", "parse(")),
            "the prompt must parse what was typed"
        );
        assert!(
            !prompt.contains("storage::"),
            "the prompt must not reach the vault: a mistyped code costs nothing"
        );
        // The refusal is the usage code, and it says nothing was decrypted.
        assert!(
            prompt.contains("Nothing was decrypted and your vault file has not been touched."),
            "a local refusal must say that nothing was attempted"
        );
        assert!(
            prompt.contains("EXIT_USAGE"),
            "a mistyped code must earn the usage code, not the authentication one"
        );
        // The typed buffer is wiped before the function returns, on every path.
        assert!(
            prompt.contains("typed.zeroize();"),
            "the typed recovery code must be wiped"
        );
        // …and `parse_args` takes no option for the code, which would put a
        // secret in the process argument list.
        //
        // Scanned over the argument parser's own body, and with the needle
        // built by `concat!`: written out whole it would match this very line,
        // and the module documentation above says in prose that no such option
        // exists, which is a sentence rather than an option.
        let parser = source
            .split_once("fn parse_args<I: Iterator<Item = String>>(")
            .expect("parse_args must exist")
            .1;
        let parser = parser.split_once("\n}").expect("the function must end").0;
        assert!(
            !parser.contains(concat!("--recovery", "-code")),
            "a recovery code must never be passable as an argument"
        );
        // The needle is the real spelling, or this proves nothing.
        assert_eq!(concat!("--recovery", "-code"), "--recovery-code");
        // And the only two options the parser knows are still the two it knew.
        assert!(parser.contains("\"--vault\""));
        assert!(parser.contains("\"--format\""));
    }

    #[test]
    fn json_escape_covers_quotes_backslashes_and_controls() {
        assert_eq!(json_escape("a\"b"), "\"a\\\"b\"");
        assert_eq!(json_escape("a\\b"), "\"a\\\\b\"");
        assert_eq!(json_escape("a\nb"), "\"a\\nb\"");
        assert_eq!(json_escape("a\u{1}b"), "\"a\\u0001b\"");
        assert_eq!(json_escape("héllo ✓"), "\"héllo ✓\"");
    }

    /// Every category earns its own exit code, and no two outcomes that need
    /// different action share one.
    ///
    /// This replaces a pair of tests over a substring predicate that no longer
    /// exists. The predicate was the thing being tested; what actually matters
    /// — and what a script wrapping this tool depends on — is that the status
    /// it exits with tells the outcomes apart.
    #[test]
    fn every_failure_category_has_its_own_exit_code() {
        use crate::vault::error::HardwareFailure;

        let cases = [
            (UnlockFailure::Auth, EXIT_AUTH_FAILED),
            // A proven password over a damaged body is never the wrong-password
            // code: a script that retries on `EXIT_AUTH_FAILED` would retry a
            // password that was already right.
            (UnlockFailure::DamagedBody, EXIT_UNREADABLE),
            (
                UnlockFailure::Hardware(HardwareFailure::KeyNotFound),
                EXIT_TPM,
            ),
            (UnlockFailure::Legacy, EXIT_UNREADABLE),
            (UnlockFailure::Malformed, EXIT_UNREADABLE),
            (
                UnlockFailure::Internal("Argon2 params error: invalid m_cost".into()),
                EXIT_INTERNAL,
            ),
        ];
        for (failure, expected) in &cases {
            assert_eq!(
                exit_code_for(failure),
                *expected,
                "{failure:?} exits with the wrong code"
            );
        }

        // The cases the hand-written predicate used to get wrong. An internal
        // cryptographic failure must never be reported as a hardware binding,
        // which would send the operator looking for a machine that does not
        // exist; and a file this build cannot read is not a wrong password,
        // which would send them retyping one that was right.
        for internal in [
            "HKDF expand failed: invalid length",
            "HMAC init failed: invalid key length",
            "Argon2 params error: invalid m_cost",
        ] {
            let failure = UnlockFailure::Internal(internal.to_string());
            assert_eq!(exit_code_for(&failure), EXIT_INTERNAL);
            assert_ne!(exit_code_for(&failure), EXIT_TPM);
            assert_ne!(exit_code_for(&failure), EXIT_AUTH_FAILED);
        }
        assert_ne!(exit_code_for(&UnlockFailure::Malformed), EXIT_AUTH_FAILED);
        assert_ne!(exit_code_for(&UnlockFailure::Legacy), EXIT_AUTH_FAILED);
    }

    /// The exit-code map is a stable public interface, pinned by value.
    ///
    /// This binary is the emergency recovery path, and the realistic way it is
    /// used in five years is from a script somebody wrote once and did not
    /// revisit — `if ($LASTEXITCODE -eq 4) { ... }`. A code that silently
    /// changes meaning is worse than one that never existed: the script keeps
    /// running and now does the wrong thing.
    ///
    /// So the numbers are asserted literally rather than derived from the
    /// constants. Changing one of these is a breaking change to a documented
    /// interface, and this test is where that decision has to be made
    /// deliberately instead of by accident.
    #[test]
    fn the_exit_code_map_is_a_stable_contract() {
        assert_eq!(EXIT_USAGE, 2, "usage error");
        assert_eq!(EXIT_READ_FAILED, 3, "the vault file could not be read");
        assert_eq!(EXIT_AUTH_FAILED, 4, "the password did not open the vault");
        assert_eq!(EXIT_UNREADABLE, 5, "not a vault this build can read");
        assert_eq!(EXIT_TPM, 6, "hardware binding");
        assert_eq!(EXIT_NO_TTY, 7, "no terminal to read a password from");
        assert_eq!(EXIT_INTERNAL, 8, "an internal failure in this process");
        // 0 is success. 1 carries two meanings, both decided outside this
        // function: the cryptographic self-test failing in `main`, and `emit`
        // failing to write or flush stdout. They are not split, because they
        // say the same thing to a script — the run produced no trustworthy
        // output — and splitting one out later would give a number a meaning it
        // did not have. Neither 0 nor 1 may be reused.
        let codes = [
            EXIT_USAGE,
            EXIT_READ_FAILED,
            EXIT_AUTH_FAILED,
            EXIT_UNREADABLE,
            EXIT_TPM,
            EXIT_NO_TTY,
            EXIT_INTERNAL,
        ];
        assert!(codes.iter().all(|c| *c > 1));

        let mut sorted = codes.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), codes.len(), "two exit codes are the same");

        // The table in this file's module documentation is what a reader of the
        // source finds first, so it has to name every code the binary can
        // actually return.
        let source = include_str!("decrypt.rs");
        let header = source
            .split_once("#![deny(unsafe_code)]")
            .expect("the module docs precede the lints")
            .0;
        for code in codes {
            assert!(
                header.contains(&format!("| {code}    |")),
                "exit code {code} is not in the table in the module documentation"
            );
        }
    }

    /// The wording the operator sees comes from `vault::error` and nowhere
    /// else. There is no second copy of any of these strings in this binary.
    ///
    /// The duplicate this replaces was a `const` holding a byte-for-byte copy
    /// of a private constant in `vault::storage`, compared against with `==`.
    /// Nothing enforced that the two stayed equal.
    #[test]
    fn no_error_wording_is_duplicated_in_this_binary() {
        let source = include_str!("decrypt.rs");
        // Built by concatenation on purpose: written out whole, each needle
        // would match this very line and the scanner would find itself. The
        // same trick keeps `attempts`' decoder call-site scanner honest.
        let needles = [
            concat!("Vault integrity ", "verification failed."),
            concat!("hardware-bound ", "to a different machine"),
            concat!("TPM key ", "not found"),
        ];
        for phrase in needles {
            assert!(
                !source.contains(phrase),
                "{phrase:?} is spelled out here as well as in vault::error"
            );
        }
        // The needles have to be the real strings, or this test proves nothing.
        assert_eq!(needles[0], crate::vault::error::ERR_AUTH);
        assert!(
            crate::vault::error::HardwareFailure::NotThisMachine(String::new())
                .to_string()
                .contains(needles[1])
        );
        assert!(crate::vault::error::HardwareFailure::KeyNotFound
            .to_string()
            .contains(needles[2]));
    }

    #[test]
    fn uuid_is_hyphenated_hex() {
        let id = [
            0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0xcd, 0xef, 0x01, 0x23, 0x45, 0x67, 0x89, 0xab,
            0xcd, 0xef,
        ];
        assert_eq!(format_uuid(&id), "01234567-89ab-cdef-0123-456789abcdef");
    }
}
