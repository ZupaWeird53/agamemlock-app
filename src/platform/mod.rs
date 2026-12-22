//! Platform-specific initialisation and path resolution.
//!
//! Two things live here: `init()`, which performs OS-level setup after the
//! window is created, and [`vault_dir`], which decides where the vault file
//! lives. The decision is made once at startup and every other module asks
//! [`crate::vault::storage::vault_dir`], which delegates here.

use std::path::{Path, PathBuf};

/// Performs all platform-specific setup after the window is created.
pub fn init() {
    if let Some(dir) = vault_dir() {
        let _ = std::fs::create_dir_all(&dir);
    }
}

/// The directory the vault lives in, or `None` when nothing resolves.
///
/// Two cases, decided at runtime by asking Windows rather than by guessing:
///
/// 1. **Packaged** (installed from the Microsoft Store, or any MSIX).
///    `%LOCALAPPDATA%\Packages\<package family name>\LocalState\`, which is
///    what a packaged app's `ApplicationData.LocalFolder` resolves to for the
///    current user. The family name comes from the packaging API at runtime —
///    never hardcoded, so it stays correct for any valid package identity,
///    including a re-signed or renamed build.
///
///    This matters beyond tidiness. A packaged process writing to `%APPDATA%`
///    is redirected into the package's own virtualised store by Windows'
///    filesystem redirection, so the vault appears to save and is then
///    somewhere the user cannot find, back up, or copy to another machine —
///    and somewhere an uninstall removes.
///
/// 2. **Unpackaged** (a plain `.exe`, a development build, a portable copy).
///    `%APPDATA%\AgamemLock\`, exactly as every existing installation has it.
#[must_use]
pub fn vault_dir() -> Option<PathBuf> {
    #[cfg(test)]
    if let Some(dir) = VAULT_DIR_OVERRIDE.with(|o| o.borrow().clone()) {
        return Some(dir);
    }
    vault_dir_of(package_family_name(), folder_in_env)
}

/// [`vault_dir`] for the package `family`, or for an unpackaged process.
///
/// `BUG-41`: a packaged process whose environment has lost `%LOCALAPPDATA%` has
/// no vault folder, and the lock screen says so. It used to go on with the
/// unpackaged one, where its vault is not, and offer to create a new vault.
fn vault_dir_of(
    family: Option<String>,
    folder: impl Fn(&str) -> Option<PathBuf>,
) -> Option<PathBuf> {
    Some(match family {
        Some(family) => folder("LOCALAPPDATA")?
            .join(PACKAGES)
            .join(family)
            .join(LOCAL_STATE),
        None => folder("APPDATA")?.join(UNPACKAGED_DIR),
    })
}

/// Where Windows keeps each package's data, under `%LOCALAPPDATA%`.
const PACKAGES: &str = "Packages";
/// A package's `ApplicationData.LocalFolder`, under its folder there.
const LOCAL_STATE: &str = "LocalState";
/// The unpackaged vault folder, under `%APPDATA%`.
const UNPACKAGED_DIR: &str = "AgamemLock";

/// The folder an environment variable names, or `None` when it names none.
fn folder_in_env(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

/// The vault folders of AgamemLock's *other* installations under this Windows
/// account: every one there is except `own`, the one this process uses.
///
/// `BUG-33`. A vault folder belongs to one installation — the Store package, a
/// plain executable, a package signed for testing — while the TPM key store
/// belongs to the Windows account and is shared by all of them. Which keys are
/// still needed can therefore only be answered by looking in every folder, which
/// is what `vault::storage::tpm_keys_in_use` does with this.
///
/// A package is taken for AgamemLock's by the name in its folder's name rather
/// than by a hardcoded identity, for the reason [`vault_dir`] hardcodes none:
/// another build may carry another one. A package that merely has the word in its
/// name costs nothing — its folder holds no vault to read.
///
/// # Errors
/// When a folder these could be in cannot be listed or is not known. The caller
/// must not then behave as if there were no others.
pub fn other_vault_dirs(own: &Path) -> std::io::Result<Vec<PathBuf>> {
    let unknown = || std::io::Error::from(std::io::ErrorKind::NotFound);
    other_vault_dirs_under(
        &folder_in_env("APPDATA").ok_or_else(unknown)?,
        &folder_in_env("LOCALAPPDATA").ok_or_else(unknown)?,
        own,
    )
}

/// [`other_vault_dirs`], with the two folders it starts from given.
fn other_vault_dirs_under(
    appdata: &Path,
    local_appdata: &Path,
    own: &Path,
) -> std::io::Result<Vec<PathBuf>> {
    let mut dirs = vec![appdata.join(UNPACKAGED_DIR)];
    match std::fs::read_dir(local_appdata.join(PACKAGES)) {
        Ok(packages) => {
            for package in packages {
                let package = package?;
                let name = package.file_name().to_string_lossy().to_ascii_lowercase();
                if name.contains("agamemlock") {
                    dirs.push(package.path().join(LOCAL_STATE));
                }
            }
        }
        // No packages at all, so none of AgamemLock's.
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    // One that will not say whether it is there counts as there: the caller then
    // fails to read it, and does not go on as if it held nothing.
    dirs.retain(|dir| dir != own && dir.try_exists().unwrap_or(true));
    dirs.sort();
    Ok(dirs)
}

/// The current process's package family name, or `None` when it is not running
/// inside a package.
#[cfg(target_os = "windows")]
fn package_family_name() -> Option<String> {
    windows::package_family_name()
}

/// Off Windows there is no package to be inside, so the unpackaged path is the
/// only one. This exists so [`vault_dir`] compiles — and is testable — on the
/// development platform as well as the shipping one.
#[cfg(not(target_os = "windows"))]
fn package_family_name() -> Option<String> {
    None
}

#[cfg(target_os = "windows")]
mod windows;

/// Machine-local storage for state that must not travel with a file: the
/// Restore attempt counter's home. See the module's own documentation for what
/// goes in it and why it is not a file.
pub mod machine_store;

/// `APPDATA` is process-global, and `cargo test` runs the suite in parallel
/// threads inside one process. The three tests below change it to exercise the
/// real `%APPDATA%` branch, so they take turns with each other.
#[cfg(test)]
static ENV: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Takes the `APPDATA` lock, ignoring a poison left by an earlier failing test
/// — a panic in one of these says that test failed, not that the variable is
/// unusable for the next one.
#[cfg(test)]
fn env_lock() -> std::sync::MutexGuard<'static, ()> {
    ENV.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[cfg(test)]
thread_local! {
    /// A per-test override of the vault directory, consulted by [`vault_dir`]
    /// before anything else.
    ///
    /// **Thread-local, not process-global, and that is the whole point.**
    /// `cargo test` gives each test its own thread, so an override set here
    /// cannot be seen by any other test.
    ///
    /// Redirecting `APPDATA` instead — which is what this replaced — was safe
    /// only while reading the vault directory was a *read*. Startup recovery
    /// made it a mutation: `App::with_context` now moves `vault.agamemlock.tmp`
    /// into place, and every test that builds an `App` does so. One test
    /// pointing the global at its own fixture meant any of the forty-odd other
    /// tests that construct an `App` could consume that fixture from under it,
    /// non-deterministically, depending only on thread scheduling. It surfaced
    /// as a recovery test failing with "the notice is empty" on a run where
    /// nothing about recovery had changed.
    ///
    /// A lock would have fixed it only if all forty-odd readers took it too,
    /// and a reader that forgets is silent. This cannot be forgotten: a test
    /// that sets no override sees the ordinary `%APPDATA%` path, where there is
    /// nothing to recover and recovery is a no-op.
    static VAULT_DIR_OVERRIDE: std::cell::RefCell<Option<PathBuf>> =
        const { std::cell::RefCell::new(None) };
}

/// Points *this test's* vault directory at a fresh, empty directory of its own,
/// and returns it.
///
/// No lock is needed and none should be taken: the override is thread-local, so
/// the isolation is structural rather than a convention every other test has to
/// keep. It is dropped when the test's thread ends.
#[cfg(test)]
pub(crate) fn redirect_vault_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir()
        .join(format!("agamemlock_vaultdir_{label}"))
        .join("AgamemLock");
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    std::fs::create_dir_all(&dir).unwrap();
    VAULT_DIR_OVERRIDE.with(|o| *o.borrow_mut() = Some(dir.clone()));
    // The machine store is the other half of this test's application state —
    // the Restore attempt counter lives there rather than in a file — so it is
    // redirected under the same label and by the same call. A test that takes a
    // private vault directory and then shares a counter store with every other
    // test would be isolated in the half that is easy to see and not in the
    // half that actually decides whether a Restore is locked out.
    machine_store::redirect_restore_attempts(label);
    dir
}

/// This thread's vault-directory override, for handing to a worker.
///
/// In production the vault directory comes from `%APPDATA%`, which is
/// process-global: a worker thread resolves the same directory as the UI thread
/// without anything being passed. Only the *test* override is thread-local — it
/// has to be, so that tests do not tread on each other — so only tests need it
/// carried across, and `jobs::spawn` does that when it creates a worker.
#[cfg(test)]
#[must_use]
pub(crate) fn vault_dir_override() -> Option<PathBuf> {
    VAULT_DIR_OVERRIDE.with(|o| o.borrow().clone())
}

/// Adopts `dir` as this thread's vault-directory override.
#[cfg(test)]
pub(crate) fn adopt_vault_dir_override(dir: Option<PathBuf>) {
    VAULT_DIR_OVERRIDE.with(|o| *o.borrow_mut() = dir);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A test binary is never a packaged app, on any platform, so this also
    /// pins the unpackaged path: `%APPDATA%\AgamemLock`, which is where every
    /// existing installation's vault already is.
    #[test]
    fn an_unpackaged_process_uses_the_appdata_directory() {
        let _guard = env_lock();
        let tmp = std::env::temp_dir().join("agamemlock_platform_appdata");
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        std::env::set_var("APPDATA", tmp.to_str().unwrap());

        assert!(package_family_name().is_none());
        assert_eq!(vault_dir(), Some(tmp.join("AgamemLock")));

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn init_creates_the_directory_and_is_idempotent() {
        let _guard = env_lock();
        let tmp = std::env::temp_dir().join("agamemlock_platform_init");
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        std::env::set_var("APPDATA", tmp.to_str().unwrap());

        init();
        init(); // a second call must not panic

        assert!(tmp.join("AgamemLock").exists());
        let _ = std::fs::remove_dir_all(&tmp);
    }

    /// `BUG-33`: each installation finds the others' vault folders, never its own,
    /// and says so when it could not look.
    #[test]
    fn every_other_installations_vault_folder_is_found() {
        let root = std::env::temp_dir().join("agamemlock_platform_siblings");
        let _ = std::fs::remove_dir_all(&root);
        let (roaming, local) = (root.join("Roaming"), root.join("Local"));
        let plain = roaming.join("AgamemLock");
        let packages = local.join("Packages");
        let store = packages
            .join("Someone.AgamemLockNotes_abc123")
            .join("LocalState");
        let sideloaded = packages.join("test.AGAMEMLOCK_def456").join("LocalState");
        let stranger = packages.join("Someone.Else_abc123").join("LocalState");

        // Nothing installed anywhere, and no `Packages` folder to look in.
        std::fs::create_dir_all(&local).unwrap();
        assert!(other_vault_dirs_under(&roaming, &local, &plain)
            .unwrap()
            .is_empty());

        for dir in [&plain, &store, &sideloaded, &stranger] {
            std::fs::create_dir_all(dir).unwrap();
        }
        // Installed, never run: no `LocalState` yet.
        std::fs::create_dir_all(packages.join("New.AgamemLock_000000")).unwrap();
        for (own, others) in [
            (&plain, [&store, &sideloaded]),
            (&store, [&sideloaded, &plain]),
            (&sideloaded, [&store, &plain]),
        ] {
            let mut expected: Vec<PathBuf> = others.into_iter().cloned().collect();
            expected.sort();
            assert_eq!(
                other_vault_dirs_under(&roaming, &local, own).unwrap(),
                expected,
                "seen from {}",
                own.display()
            );
        }

        // A folder that cannot be asked is not a folder that is not there.
        #[cfg(unix)]
        {
            let endless = packages.join("New.AgamemLock_000000").join("LocalState");
            std::os::unix::fs::symlink("LocalState", &endless).unwrap();
            assert!(other_vault_dirs_under(&roaming, &local, &plain)
                .unwrap()
                .contains(&endless));
        }

        // Not a folder: it cannot be listed, and that is not "there are none".
        std::fs::remove_dir_all(&packages).unwrap();
        std::fs::write(&packages, b"").unwrap();
        assert!(other_vault_dirs_under(&roaming, &local, &plain).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    /// `BUG-33`, end to end: the TPM keys one installation may not sweep include
    /// the one another installation's vault is bound to. Enabling or disabling
    /// TPM Protection in a plain executable used to delete the key of the Store
    /// package's vault, which nothing could then open.
    #[test]
    fn another_installations_tpm_key_is_still_in_use() {
        use crate::vault::storage::{
            encode_vault_with_password, tpm_keys_in_use, EncodeOptions, Tpm, VAULT_FILE,
        };
        const KEY: &str = "7f3d2c1b-0a9e-4d8c-b7a6-958473625140";

        let _guard = env_lock();
        let root = std::env::temp_dir().join("agamemlock_platform_sibling_keys");
        let _ = std::fs::remove_dir_all(&root);
        let (roaming, local) = (root.join("Roaming"), root.join("Local"));
        let store = local
            .join("Packages")
            .join("Someone.AgamemLockNotes_abc123")
            .join("LocalState");
        std::fs::create_dir_all(roaming.join("AgamemLock")).unwrap();
        std::fs::create_dir_all(&store).unwrap();
        let bound = encode_vault_with_password(
            b"Correct-Horse-9!",
            &crate::notes::model::VaultPayload::new(0),
            &EncodeOptions {
                vault_uuid: [1u8; 16],
                vault_name: None,
                tpm: Tpm::Bound {
                    key_name: KEY,
                    blob: &[9u8; 256],
                    supplement: &[7u8; 32],
                },
            },
        )
        .unwrap();
        std::fs::write(store.join(VAULT_FILE), &bound).unwrap();
        let saved = std::env::var("LOCALAPPDATA").ok();
        std::env::set_var("APPDATA", &roaming);
        std::env::set_var("LOCALAPPDATA", &local);

        let keep = tpm_keys_in_use();
        // One that cannot be read may name a key too, so nothing may be swept.
        std::fs::write(store.join(VAULT_FILE), &bound[..100]).unwrap();
        let unreadable = tpm_keys_in_use();

        match saved {
            Some(v) => std::env::set_var("LOCALAPPDATA", v),
            None => std::env::remove_var("LOCALAPPDATA"),
        }
        let _ = std::fs::remove_dir_all(&root);
        assert!(keep.protects(KEY), "{keep:?}");
        assert!(matches!(keep, crate::security::tpm::KeepSet::Surveyed(_)));
        assert!(
            matches!(unreadable, crate::security::tpm::KeepSet::Incomplete(_)),
            "{unreadable:?}"
        );
    }

    /// `BUG-41`: inside a package only the package's own folder will do. With
    /// its variable gone there is none, whatever `APPDATA` says.
    #[test]
    fn a_package_never_falls_back_to_the_unpackaged_folder() {
        let family = || Some(String::from("Example.AgamemLock_abc"));
        let both = |name: &str| Some(PathBuf::from(format!("/{name}")));
        assert_eq!(
            vault_dir_of(family(), both),
            Some(PathBuf::from(
                "/LOCALAPPDATA/Packages/Example.AgamemLock_abc/LocalState"
            ))
        );
        assert_eq!(
            vault_dir_of(None, both),
            Some(PathBuf::from("/APPDATA/AgamemLock"))
        );
        let without_local =
            |name: &str| (name != "LOCALAPPDATA").then(|| PathBuf::from("/roaming"));
        assert_eq!(vault_dir_of(family(), without_local), None);
    }

    /// With no `APPDATA` and no package there is nowhere to put a vault, and
    /// saying so is better than inventing a path.
    #[test]
    fn no_appdata_and_no_package_resolves_to_nothing() {
        let _guard = env_lock();
        let saved = std::env::var("APPDATA").ok();
        std::env::remove_var("APPDATA");
        assert!(vault_dir().is_none());
        if let Some(v) = saved {
            std::env::set_var("APPDATA", v);
        }
    }
}
