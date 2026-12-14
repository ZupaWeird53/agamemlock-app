//! Platform-specific initialisation and path resolution.
//!
//! Two things live here: `init()`, which performs OS-level setup after the
//! window is created, and [`vault_dir`], which decides where the vault file
//! lives. The decision is made once at startup and every other module asks
//! [`crate::vault::storage::vault_dir`], which delegates here.

use std::path::PathBuf;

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
    if let Some(family) = package_family_name() {
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            if !local.is_empty() {
                return Some(
                    PathBuf::from(local)
                        .join("Packages")
                        .join(family)
                        .join("LocalState"),
                );
            }
        }
    }
    let appdata = std::env::var("APPDATA").ok()?;
    if appdata.is_empty() {
        return None;
    }
    Some(PathBuf::from(appdata).join("AgamemLock"))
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
