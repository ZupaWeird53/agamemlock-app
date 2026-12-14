//! Machine-local storage for state that must **not** travel with a file.
//!
//! One consumer today: the Restore attempt counter
//! ([`crate::security::attempts`]). The problem it exists for is stated in
//! full there and in `ARCHITECTURE.md` §6.2; the short form is that a counter kept
//! inside the artifact it prices guesses at is copied along with the artifact,
//! so N copies of one backup are N independent attempt budgets. The vault UUID
//! is identical in every copy, so keying on the UUID and persisting *here* —
//! where no copy of the file can reach — is what collapses those N budgets back
//! into one.
//!
//! ## Where it puts things
//!
//! The Windows registry, under the current user:
//!
//! ```text
//! HKEY_CURRENT_USER\Software\AgamemLock\RestoreAttempts
//! ```
//!
//! One **value** per vault UUID, named by that UUID in lower-case hex, holding
//! a `REG_BINARY` blob. `reg query HKCU\Software\AgamemLock\RestoreAttempts /v
//! <uuid>` is exactly the entry this module writes.
//!
//! **No file is created anywhere.** Not in the vault directory, not in
//! `%APPDATA%`, not in `%LOCALAPPDATA%`. That is not incidental tidiness: a
//! file beside the vault would be copied by the same `xcopy` that copies the
//! backup, which is the bypass being closed, and a file anywhere else would be
//! one more thing a panic wipe has to find. The vault directory is left
//! byte-for-byte as it was.
//!
//! ## What protects the blob
//!
//! DPAPI at current-user scope (`CryptProtectData` / `CryptUnprotectData`, no
//! extra entropy, `CRYPTPROTECT_UI_FORBIDDEN`). Two properties follow, and only
//! the first is a security claim:
//!
//! * The blob cannot be read or rewritten by another Windows account on the
//!   machine, nor carried to another machine, because the DPAPI master key it
//!   is wrapped under is neither.
//! * **DPAPI is also the integrity check on the ciphertext.** A flipped bit
//!   makes `CryptUnprotectData` fail outright rather than yield a corrupted
//!   plaintext. That is what lets the attempts module treat a blob which
//!   *decrypts* but fails its own HMAC as a deliberate substitution rather than
//!   as bit rot — see the tamper policy there.
//!
//! DPAPI is **not** what stops the owner of the account from deleting the
//! entry. Nothing can: it is their own `HKCU`. `ARCHITECTURE.md` §6.2 states that
//! boundary
//! plainly rather than implying a protection that is not there.
//!
//! ## Why the FFI is here and not in `security::attempts`
//!
//! Same rule the rest of this crate follows: Windows APIs live in
//! `platform::windows`, and modules above it ask for a value rather than for a
//! handle. `attempts` never learns that a registry exists.
//!
//! ## Off Windows
//!
//! There is no registry, so [`Scope::Machine`] is served by the same in-process
//! map that scoped test stores use, under a label no test can spell. That is a
//! **development stand-in**, exactly as `security::tpm`'s non-Windows arms are:
//! it gives the module the same interface and the same semantics — absent,
//! present, damaged — so every behavioural test above it runs on the
//! development platform as well as the shipping one. It provides no
//! confidentiality and makes no claim to; nothing ships off Windows.

use std::collections::BTreeMap;
use std::sync::Mutex;

use zeroize::Zeroizing;

/// The registry subkey, under `HKEY_CURRENT_USER`, that holds one value per
/// vault UUID.
///
/// Written out once, here, so the path in `ARCHITECTURE.md` §6.2 and the path the
/// code
/// uses cannot drift; the documentation test reads it from this constant.
// Read only by the Windows arms below and by the documentation test, matching
// how `security::tpm` marks the constants its `cfg(target_os)` blocks own.
#[allow(dead_code)]
pub const RESTORE_ATTEMPTS_SUBKEY: &str = r"Software\AgamemLock\RestoreAttempts";

/// Where a read or a write is directed.
///
/// Not a configuration knob: production is always [`Self::Machine`], and the
/// other arm exists so a test can have a store of its own without going
/// anywhere near the developer's real `HKCU`.
#[derive(Debug, Clone, PartialEq, Eq)]
// `Memory` is constructed under `cfg(test)` and, off Windows, by the stand-in.
// A non-test build on the development platform constructs neither.
#[allow(dead_code)]
pub enum Scope {
    /// The real machine-local store — the registry on Windows.
    Machine,
    /// A private, in-process store under this label. Tests only, and off
    /// Windows also the stand-in for [`Self::Machine`].
    Memory(String),
}

/// What a read found.
#[derive(Debug)]
// `Unreadable` is constructed only by the Windows arms: off Windows the
// stand-in has no DPAPI to refuse and no registry to misread.
#[allow(dead_code)]
pub enum Read {
    /// No such value. The caller has never stored anything under this name on
    /// this machine — which for the attempt counter is a legitimate first
    /// sight of a backup, not a suspicious one.
    Absent,
    /// The value was there and its plaintext came back.
    Present(Zeroizing<Vec<u8>>),
    /// The value is there and could not be turned back into plaintext: DPAPI
    /// refused it, or it is not the type this module writes. The caller
    /// decides what that means; this module does not guess.
    Unreadable(String),
}

/// What [`remove_every_restore_attempt`] managed to do.
///
/// Two counts rather than a `Result`, because the caller is the panic wipe and
/// the panic wipe does not stop: one value that will not go must not spare the
/// rest. See [`crate::security::wipe`].
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Removal {
    /// Values that are gone.
    pub removed: usize,
    /// Values that were found and would not delete.
    pub failed: usize,
}

// ── The in-process store ─────────────────────────────────────────────────────

/// The label [`Scope::Machine`] maps to off Windows.
///
/// A NUL byte, which no test label can contain and no registry value name may
/// hold either, so a scoped test store and the stand-in can never collide.
const MACHINE_LABEL: &str = "\u{0}machine";

/// Every in-process store, keyed by `(scope label, value name)`.
type MemoryMap = BTreeMap<(String, String), Vec<u8>>;

/// Every in-process store, keyed by `(scope label, value name)`.
///
/// Process-global rather than thread-local **on purpose**: a test that
/// simulates relaunching the application builds a second `App` and must find
/// the state the first one wrote, exactly as a relaunched process finds the
/// registry. Isolation between tests comes from the label, which
/// [`redirect_restore_attempts`] makes unique per test.
static MEMORY: Mutex<Option<MemoryMap>> = Mutex::new(None);

/// Takes the in-process store, ignoring a poison left by an earlier failing
/// test — a panic in one test says that test failed, not that the map is
/// unusable for the next one.
fn memory() -> std::sync::MutexGuard<'static, Option<MemoryMap>> {
    MEMORY
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn memory_label(scope: &Scope) -> String {
    match scope {
        Scope::Machine => MACHINE_LABEL.to_string(),
        Scope::Memory(label) => label.clone(),
    }
}

fn memory_read(scope: &Scope, name: &str) -> Read {
    let guard = memory();
    match guard
        .as_ref()
        .and_then(|m| m.get(&(memory_label(scope), name.to_string())))
    {
        Some(bytes) => Read::Present(Zeroizing::new(bytes.clone())),
        None => Read::Absent,
    }
}

fn memory_write(scope: &Scope, name: &str, plaintext: &[u8]) {
    memory()
        .get_or_insert_with(BTreeMap::new)
        .insert((memory_label(scope), name.to_string()), plaintext.to_vec());
}

fn memory_remove(scope: &Scope, name: &str) {
    if let Some(map) = memory().as_mut() {
        map.remove(&(memory_label(scope), name.to_string()));
    }
}

fn memory_remove_all(scope: &Scope) -> Removal {
    let label = memory_label(scope);
    let mut removal = Removal::default();
    if let Some(map) = memory().as_mut() {
        let names: Vec<(String, String)> =
            map.keys().filter(|(l, _)| *l == label).cloned().collect();
        for key in names {
            map.remove(&key);
            removal.removed += 1;
        }
    }
    removal
}

// ── The scope in force ───────────────────────────────────────────────────────

/// The label a test gets when it has not asked for one of its own.
///
/// **A test never reaches [`Scope::Machine`].** Forgetting
/// [`redirect_restore_attempts`] costs a shared store with the other tests that
/// also forgot — an isolation bug, which shows up as a flake — and not a write
/// into the developer's real `HKCU`, which would be a bug in the developer's
/// machine. The first is findable; the second is not the suite's to make.
#[cfg(test)]
const UNSCOPED_TEST_LABEL: &str = "test:unscoped";

/// The scope this thread's reads and writes go to.
///
/// Production is [`Scope::Machine`] and there is no way to ask for anything
/// else: both arms below are compiled only into the test build.
///
/// Private to this file, which is half of what makes the paragraph above true:
/// nothing outside can ask where a read went, let alone redirect it. The other
/// half is that the `cfg`s are on the two bindings rather than on two copies of
/// the function — a `#[cfg(test)]` on the item itself would make this a
/// test-only door in a production file, which it is not, and the scanner in
/// `release.rs` would rightly say so.
fn scope_in_force() -> Scope {
    #[cfg(test)]
    let scope = Scope::Memory(
        RESTORE_SCOPE_OVERRIDE
            .with(|o| o.borrow().clone())
            .unwrap_or_else(|| UNSCOPED_TEST_LABEL.to_string()),
    );
    #[cfg(not(test))]
    let scope = Scope::Machine;
    scope
}

#[cfg(test)]
thread_local! {
    /// A per-test override of the machine store, consulted by
    /// [`scope_in_force`] before anything else.
    ///
    /// **Thread-local, for the reason `VAULT_DIR_OVERRIDE` is** — `cargo test`
    /// gives each test its own thread, so one test's store cannot be seen by
    /// another. What it addresses is process-global (the [`MEMORY`] map, as
    /// `HKCU` is in production); what is thread-local is only *which* label
    /// this test addresses.
    ///
    /// A test that sets no override gets [`Scope::Machine`], which off Windows
    /// is the shared stand-in and on Windows is the developer's real registry.
    /// **Every test that charges, seeds or clears a Restore counter must set
    /// one**, and the scanner in `security::attempts` fails the build if a test
    /// in this crate calls one of those without it.
    static RESTORE_SCOPE_OVERRIDE: std::cell::RefCell<Option<String>> =
        const { std::cell::RefCell::new(None) };
}

/// Points *this test's* machine store at a private label of its own.
///
/// No lock is needed and none should be taken: the override is thread-local, so
/// the isolation is structural rather than a convention every other test has to
/// keep.
#[cfg(test)]
pub(crate) fn redirect_restore_attempts(label: &str) {
    let label = format!("test:{label}");
    memory_remove_all(&Scope::Memory(label.clone()));
    RESTORE_SCOPE_OVERRIDE.with(|o| *o.borrow_mut() = Some(label));
}

/// This thread's machine-store override, for handing to a worker.
///
/// The Restore counter is only ever touched on the UI thread, so nothing needs
/// this today. It is carried anyway, beside `vault_dir_override`, so that a
/// future worker that does touch it cannot silently write to the wrong store —
/// see `jobs::spawn`.
#[cfg(test)]
#[must_use]
pub(crate) fn restore_attempts_override() -> Option<String> {
    RESTORE_SCOPE_OVERRIDE.with(|o| o.borrow().clone())
}

/// Adopts `label` as this thread's machine-store override.
#[cfg(test)]
pub(crate) fn adopt_restore_attempts_override(label: Option<String>) {
    RESTORE_SCOPE_OVERRIDE.with(|o| *o.borrow_mut() = label);
}

// ── Public API ───────────────────────────────────────────────────────────────

/// Reads the Restore-attempt entry named `name`.
#[must_use]
pub fn read_restore_attempt(name: &str) -> Read {
    let scope = scope_in_force();
    #[cfg(target_os = "windows")]
    if scope == Scope::Machine {
        return super::windows::read_protected_value(RESTORE_ATTEMPTS_SUBKEY, name);
    }
    memory_read(&scope, name)
}

/// Stores `plaintext` as the Restore-attempt entry named `name`, replacing
/// whatever was there.
///
/// # Errors
/// Returns a message if the value cannot be protected or cannot be written.
// The Windows arm is genuinely fallible; off Windows the stand-in cannot fail,
// and the signature must be the same on both. Same reason, and same allow, as
// the non-Windows `security::tpm::delete_tpm_key`.
#[allow(clippy::unnecessary_wraps)]
pub fn write_restore_attempt(name: &str, plaintext: &[u8]) -> Result<(), String> {
    let scope = scope_in_force();
    #[cfg(target_os = "windows")]
    if scope == Scope::Machine {
        return super::windows::write_protected_value(RESTORE_ATTEMPTS_SUBKEY, name, plaintext);
    }
    memory_write(&scope, name, plaintext);
    Ok(())
}

/// Removes the Restore-attempt entry named `name`. A value that is not there is
/// already removed, and that is success.
///
/// # Errors
/// Returns a message if the value exists and will not delete.
#[allow(clippy::unnecessary_wraps)] // fallible on Windows; see `write_restore_attempt`
pub fn remove_restore_attempt(name: &str) -> Result<(), String> {
    let scope = scope_in_force();
    #[cfg(target_os = "windows")]
    if scope == Scope::Machine {
        return super::windows::remove_value(RESTORE_ATTEMPTS_SUBKEY, name);
    }
    memory_remove(&scope, name);
    Ok(())
}

/// Removes **every** Restore-attempt entry, reporting how many went and how
/// many would not.
///
/// Called by the panic wipe. Each value is attempted on its own, so one that
/// will not delete does not spare the others — see [`Removal`].
#[must_use]
pub fn remove_every_restore_attempt() -> Removal {
    let scope = scope_in_force();
    #[cfg(target_os = "windows")]
    if scope == Scope::Machine {
        return super::windows::remove_every_value(RESTORE_ATTEMPTS_SUBKEY);
    }
    memory_remove_all(&scope)
}

/// A stable identifier for this machine, or `None` when one cannot be read.
///
/// On Windows this is `MachineGuid` from
/// `HKLM\SOFTWARE\Microsoft\Cryptography` — the value Windows itself generates
/// once at install time and does not change afterwards. It is readable by any
/// account without elevation, and it is explicitly read from the 64-bit view so
/// a 32-bit build sees the same string a 64-bit one does.
///
/// It is **not** a secret: it is world-readable on the machine, and it is not
/// treated as one. Its job in the attempt counter's HMAC key is to stop an
/// entry being lifted from one machine's registry hive and replayed into
/// another's, which a UUID-only key could not distinguish from a genuine entry.
/// Confidentiality is DPAPI's job, not this value's.
///
/// `None` is a real answer and the caller must handle it rather than
/// substituting a default: an entry keyed under a *changing* identifier would
/// fail its own tag on the next read, which the tamper policy would then read
/// as hostile. Refusing to key is honest; inventing a key is not.
#[must_use]
// `None` is reachable on Windows, where the value is read from `HKLM`. Off
// Windows the stand-in is a constant and the `Option` is always `Some`; the
// signature must still be the one the callers handle.
#[allow(clippy::unnecessary_wraps)]
pub fn machine_id() -> Option<Zeroizing<Vec<u8>>> {
    #[cfg(target_os = "windows")]
    {
        super::windows::machine_guid().map(|s| Zeroizing::new(s.into_bytes()))
    }
    #[cfg(not(target_os = "windows"))]
    {
        // The development stand-in. Fixed, so an entry written by one test run
        // verifies in the next, exactly as a real `MachineGuid` does.
        Some(Zeroizing::new(b"agamemlock-development-machine".to_vec()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The three outcomes a read can have, over the interface every platform
    /// presents.
    #[test]
    fn a_value_round_trips_and_a_missing_one_is_absent() {
        redirect_restore_attempts("machine_store_round_trip");

        assert!(matches!(read_restore_attempt("aa"), Read::Absent));

        write_restore_attempt("aa", b"payload").unwrap();
        match read_restore_attempt("aa") {
            Read::Present(bytes) => assert_eq!(&*bytes, b"payload"),
            other => panic!("expected Present, got {other:?}"),
        }

        remove_restore_attempt("aa").unwrap();
        assert!(matches!(read_restore_attempt("aa"), Read::Absent));
        // Removing what is not there is success, not an error.
        remove_restore_attempt("aa").unwrap();
    }

    /// The wipe's sweep takes every value in the scope and reports the count.
    #[test]
    fn removing_every_value_empties_the_scope() {
        redirect_restore_attempts("machine_store_remove_all");

        for name in ["one", "two", "three"] {
            write_restore_attempt(name, b"x").unwrap();
        }
        let removal = remove_every_restore_attempt();
        assert_eq!(removal.removed, 3);
        assert_eq!(removal.failed, 0);
        for name in ["one", "two", "three"] {
            assert!(matches!(read_restore_attempt(name), Read::Absent));
        }
        // Idempotent: a second sweep finds nothing and says so.
        assert_eq!(remove_every_restore_attempt(), Removal::default());
    }

    /// Two tests' stores cannot see each other, which is what makes the
    /// override safe to use from forty places at once.
    #[test]
    fn a_redirected_store_is_private_to_its_label() {
        redirect_restore_attempts("machine_store_private_a");
        write_restore_attempt("shared-name", b"a").unwrap();

        // Same thread, a different label: a fresh, empty store.
        redirect_restore_attempts("machine_store_private_b");
        assert!(matches!(read_restore_attempt("shared-name"), Read::Absent));
    }

    /// The registry and DPAPI code itself, on the only platform that has
    /// either.
    ///
    /// `scope_in_force` never returns [`Scope::Machine`] under `cfg(test)`, so
    /// nothing else in the suite reaches these functions — which is exactly the
    /// property that keeps the suite out of the developer's real `HKCU`, and
    /// also the reason the Win32 half would otherwise be compiled by CI and
    /// executed by nothing. This calls them directly, against a subkey of its
    /// own that is **not** the production one, and removes it afterwards.
    ///
    /// It asserts the two things only a real DPAPI round trip can: that what
    /// the registry holds is not the plaintext, and that bytes DPAPI did not
    /// produce come back as [`Read::Unreadable`] rather than as
    /// plausible-looking rubbish — which is the property the attempts module's
    /// tamper policy rests on.
    ///
    /// The `windows` crate and `platform::windows` share a name, so everything
    /// here is spelled out in full rather than imported.
    #[cfg(target_os = "windows")]
    #[test]
    fn the_registry_and_dpapi_round_trip_a_value() {
        const SELF_TEST_SUBKEY: &str = r"Software\AgamemLock\RestoreAttemptsSelfTest";
        const NAME: &str = "0123456789abcdef0123456789abcdef";
        const PLAINTEXT: &[u8] = b"forty-four-ish bytes of counter payload";

        // Whatever an interrupted earlier run left behind.
        let _ = crate::platform::windows::remove_every_value(SELF_TEST_SUBKEY);

        assert!(
            matches!(
                crate::platform::windows::read_protected_value(SELF_TEST_SUBKEY, NAME),
                Read::Absent
            ),
            "a value that was never written must read as Absent, not as damage"
        );

        crate::platform::windows::write_protected_value(SELF_TEST_SUBKEY, NAME, PLAINTEXT)
            .expect("writing a protected value must succeed under HKCU");

        match crate::platform::windows::read_protected_value(SELF_TEST_SUBKEY, NAME) {
            Read::Present(got) => assert_eq!(&*got, PLAINTEXT),
            other => panic!("expected Present, got {other:?}"),
        }

        // DPAPI is doing something: what the registry holds is longer than the
        // plaintext and does not contain it.
        let stored = crate::platform::windows::read_raw_value(SELF_TEST_SUBKEY, NAME)
            .expect("the raw read must succeed")
            .expect("the value is there");
        assert!(
            stored.len() > PLAINTEXT.len(),
            "a protected blob is not a copy"
        );
        assert!(
            !stored.windows(PLAINTEXT.len()).any(|w| w == PLAINTEXT),
            "the plaintext must not appear in the stored blob"
        );

        // Bytes DPAPI never made must be refused, not guessed at.
        crate::platform::windows::write_raw_value(SELF_TEST_SUBKEY, "bad", &[0x5Au8; 64]).unwrap();
        assert!(
            matches!(
                crate::platform::windows::read_protected_value(SELF_TEST_SUBKEY, "bad"),
                Read::Unreadable(_)
            ),
            "a blob DPAPI did not produce must be Unreadable, never Present"
        );

        let removal = crate::platform::windows::remove_every_value(SELF_TEST_SUBKEY);
        assert_eq!(removal.failed, 0, "every self-test value must delete");
        assert_eq!(removal.removed, 2);
        assert!(matches!(
            crate::platform::windows::read_protected_value(SELF_TEST_SUBKEY, NAME),
            Read::Absent
        ));
    }

    /// **Forced** (Windows). Stress run 03 — DPAPI protects and hands back
    /// **any** bytes this user gives it, so it is not a check on the contents.
    ///
    /// This is the premise the whole tamper policy rests on, and it was the half
    /// nobody had checked. `the_registry_and_dpapi_round_trip_a_value` above
    /// shows that bytes DPAPI *never made* come back [`Read::Unreadable`] — the
    /// integrity check on the ciphertext. What it cannot show, because it never
    /// offers them, is that bytes DPAPI *did* make come back verbatim however
    /// wrong their contents are. Those are what an attacker who can run as this
    /// user plants, and `CryptProtectData` will wrap them without a murmur.
    ///
    /// `attempts::MachineState::as_state` draws the right conclusion from
    /// exactly this — "a blob that *decrypts* and then fails its own HMAC was
    /// written by something that could call `CryptProtectData` as this user and
    /// chose to put the wrong contents in it. That is not bit rot." — and the
    /// other half of that sentence, the HMAC refusing such a blob, is asserted
    /// in `stress::machine_counter`, where it needs no DPAPI at all. **The split
    /// is not a preference:** `src/bin/decrypt.rs` re-declares this file by
    /// `#[path]`, and that binary has neither `security::attempts` nor the
    /// stress harness, so a test here that named either would not compile for
    /// it.
    ///
    /// The fixture is a counter-shaped 44 bytes — a zero count, a real
    /// timestamp, and a tag that is wrong — because that is the blob the policy
    /// is about, and a zero count is what a reset looks like.
    #[cfg(target_os = "windows")]
    #[test]
    fn a_protected_blob_is_not_a_checked_blob() {
        const SELF_TEST_SUBKEY: &str = r"Software\AgamemLock\RestoreAttemptsStress03";
        const NAME: &str = "d3d3d3d3d3d3d3d3d3d3d3d3d3d3d3d3";

        // Forty-four bytes in the counters' shared layout, with a tag that is
        // not the tag over them: `count` 0, `last_fail_at` a real
        // moment, then thirty-two bytes that are not an HMAC of anything.
        let mut forged = [0u8; 44];
        forged[4..12].copy_from_slice(&1_700_000_000i64.to_le_bytes());
        forged[12..44].copy_from_slice(&[0x5A; 32]);

        // Whatever an interrupted earlier run left behind.
        let _ = crate::platform::windows::remove_every_value(SELF_TEST_SUBKEY);

        crate::platform::windows::write_protected_value(SELF_TEST_SUBKEY, NAME, &forged)
            .expect("DPAPI must protect any bytes this user hands it");

        match crate::platform::windows::read_protected_value(SELF_TEST_SUBKEY, NAME) {
            Read::Present(handed_back) => assert_eq!(
                &*handed_back,
                &forged[..],
                "DPAPI changed the contents it was given, which nothing may rely on"
            ),
            other => panic!(
                "DPAPI refused bytes it had just protected: {other:?}. The tamper \
                 policy's premise is that it does not — that a blob which \
                 decrypts and then fails its own HMAC was deliberately written \
                 by this user — so if this ever holds, that reasoning has to be \
                 revisited rather than this test relaxed."
            ),
        }

        // Stored, it is not the plaintext: the confidentiality claim, over a
        // blob whose contents are an attacker's rather than the module's.
        let stored = crate::platform::windows::read_raw_value(SELF_TEST_SUBKEY, NAME)
            .expect("the raw read must succeed")
            .expect("the value is there");
        assert!(
            !stored.windows(forged.len()).any(|w| w == forged),
            "the forged plaintext appears in the stored blob"
        );

        let removal = crate::platform::windows::remove_every_value(SELF_TEST_SUBKEY);
        assert_eq!(removal.failed, 0, "every self-test value must delete");
        assert_eq!(removal.removed, 1);
    }

    /// The machine identifier is stable across calls. A value that changed
    /// between two reads would make every stored entry fail its own tag.
    #[test]
    fn the_machine_identifier_does_not_change_between_reads() {
        let first = machine_id();
        let second = machine_id();
        assert_eq!(
            first.as_deref(),
            second.as_deref(),
            "machine_id must be stable, or every stored counter fails its tag"
        );
        // Off Windows the stand-in is always available; on Windows `None` is a
        // real possibility and the callers handle it, so this asserts only the
        // property that matters either way.
        if let Some(id) = first {
            assert!(!id.is_empty(), "an empty identifier is not an identifier");
        }
    }
}
