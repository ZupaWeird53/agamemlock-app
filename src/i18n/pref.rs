//! The interface language the user chose, remembered between runs.
//!
//! **Where.** One file, [`FILE`], in the application's own data folder — the
//! folder the vault lives in, resolved the same way
//! (`platform::vault_dir`): the package's `LocalState` folder for the Store
//! (MSIX) build, `%APPDATA%\AgamemLock` for an unpackaged one. Its whole
//! content is the language's code (`en`, `uk`, …); nothing else is in it.
//!
//! **What it is not.** It is a display preference, not security state: it is
//! not inside the vault because it has to be read **before** the vault is open
//! (the unlock screen is painted in it), and nothing about the vault depends on
//! it. Copying, moving or deleting it changes only the language the next start
//! shows.
//!
//! **Failure is English, silently.** A missing file, an unreadable one, one
//! with anything but a language's code in it, or a folder that does not
//! resolve all start the interface in English and say nothing: there is no
//! state a user could fix, and nothing is lost. A write that fails leaves the
//! language changed for this run and the file as it was.
//!
//! **Atomic.** Written through `vault::storage::write_bytes_to`, the one
//! arbitrary-path writer: staged beside the file, flushed, and renamed over it,
//! so a reader sees the old code or the new one, never half of one, and a
//! failed write leaves the old file as it was.

use std::path::Path;

use super::Lang;

/// The preference file's name in the data folder.
pub const FILE: &str = "language";

/// The longest file this reads: a code and a line ending, with room to spare.
/// Anything longer is not a preference this application wrote.
const MAX_LEN: u64 = 16;

/// The language saved in `dir`, or `None` for every way it can be absent or
/// wrong.
#[must_use]
pub fn load_from(dir: &Path) -> Option<Lang> {
    use std::io::Read as _;
    let file = std::fs::File::open(dir.join(FILE)).ok()?;
    let mut text = String::new();
    file.take(MAX_LEN + 1).read_to_string(&mut text).ok()?;
    if text.len() as u64 > MAX_LEN {
        return None;
    }
    Lang::from_code(text.trim())
}

/// Saves `lang` in `dir`, atomically.
///
/// # Errors
/// The I/O error, as text, when the folder cannot be created or written, or
/// when a panic wipe has begun destroying it — nothing is written into a
/// folder being destroyed.
pub fn save_to(dir: &Path, lang: Lang) -> Result<(), String> {
    crate::vault::storage::refuse_if_destroyed(dir)?;
    crate::vault::storage::write_bytes_to(&dir.join(FILE), lang.code().as_bytes())
}

/// The saved language, from the application's data folder; English when there
/// is none (see the module documentation).
#[must_use]
pub fn load() -> Lang {
    crate::platform::vault_dir()
        .and_then(|dir| load_from(&dir))
        .unwrap_or(Lang::En)
}

/// Saves `lang` in the application's data folder.
///
/// # Errors
/// As [`save_to`], or when the folder does not resolve.
pub fn save(lang: Lang) -> Result<(), String> {
    let dir = crate::platform::vault_dir().ok_or_else(|| "no data folder".to_owned())?;
    save_to(&dir, lang)
}
