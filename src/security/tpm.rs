//! TPM 2.0 hardware binding via Windows MS Platform Crypto Provider.
//!
//! Uses NCrypt (RSA-2048, current-user key) to seal/unseal a 32-byte random
//! "supplement" that is mixed into the vault encryption key via HKDF.
//!
//! SECURITY / SCOPE: the key is created in the *current user's* key store, not
//! the machine store. `NCRYPT_MACHINE_KEY_FLAG` requires administrator rights,
//! so a normal Windows account got `NTE_PERM (0x80090010)` — "Access Denied" —
//! and could never enable TPM protection at all. Dropping the flag binds the
//! key to the Windows account *and* the TPM chip: it survives reboots, but it
//! does not survive a Windows reinstall or a different Windows user account.
//! The flag has to be absent from `NCryptOpenKey` too, since that flag selects
//! which store is searched — opening a user key with it set fails outright.
//!
//! FFI OUT-PARAMETERS ARE `&raw mut`, NOT `&mut`. Every NCrypt call below that
//! fills in a local — a provider handle, a key handle, a byte count — is passed
//! `&raw mut local`. That is not a style preference and it is not to be
//! "simplified" back: `&mut local` materialises a real Rust reference and then
//! decays it to a pointer, which asserts uniqueness over the local for as long
//! as the callee holds the pointer, and nothing about a C API's use of an
//! out-parameter is bound by that assertion. `&raw mut` forms the pointer
//! directly and asserts nothing. `clippy::borrow_as_ptr` says the same thing,
//! and as of Rust 1.95 it says it as an error under this crate's
//! `clippy::pedantic` + `-D warnings`.
//!
//! This is Windows-only code, so a Linux `cargo clippy` never sees it. Check it
//! with an explicit target before pushing:
//!
//! ```text
//! cargo clippy --all-targets --frozen --target x86_64-pc-windows-msvc -- -D warnings
//! ```
//!
//! # TWO NAMESPACES, AND WHY CONFUSING THEM DESTROYS DATA
//!
//! There are two names for the same key, and every function in this module
//! takes exactly one of them:
//!
//! * The **vault key id** — a bare UUID v4 string, 36 characters. This is what
//!   the vault header's TPM key-name field holds, byte for byte, offset for
//!   offset, and it is what [`crate::vault::storage::tpm_keys_in_use`] puts in
//!   a [`KeepSet`]. Every public function here takes a vault key id, because
//!   every caller has one and nothing else.
//! * The **store name** — [`STORE_NAME_PREFIX`] followed by the vault key id.
//!   This is the name the NCrypt key actually carries in the Platform Crypto
//!   Provider store. It exists only inside this module.
//!
//! [`store_name`] converts one way and [`vault_key_id_from_store_name`] the
//! other, and they are the only conversion in the codebase. In particular
//! [`list_agamemlock_tpm_keys`] returns **vault key ids**, not store names, so
//! that its output and a [`KeepSet`]'s contents are directly comparable — a
//! sweep that compared a store name against a keep-set of vault key ids would
//! match nothing, classify every live vault's key as an orphan, and delete it.
//!
//! # WHY THE NAME IS THE PROOF OF OWNERSHIP
//!
//! A key under a store name exists only if AgamemLock created it: no other
//! application produces that prefix. That is the entire ownership proof, and it
//! is decided from a string this module built itself — no property is read, no
//! handle is consulted, nothing can silently answer "no".
//!
//! It replaces a custom NCrypt property named `AppTag`. That property was set
//! with its result discarded, on the reasoning that an untagged key is merely
//! never swept. On the Microsoft Platform Crypto Provider the discarded result
//! hid a total failure: the tag was not readable afterwards, so every key
//! failed the ownership gate forever and `delete_tpm_key` refused a key it had
//! created one line earlier. Two rounds of that bug shipped because the gate's
//! evidence came from the provider rather than from this code.

#![allow(unsafe_code)] // NCrypt FFI calls require unsafe

use std::fmt;

/// Errors produced by TPM operations.
#[derive(Debug)]
#[allow(dead_code)] // variants constructed only in Windows cfg blocks
pub enum TpmError {
    /// The TPM cannot be used: this machine has none, it is switched off, it is
    /// refusing work for the moment, or a Windows service in front of it is not
    /// running. Says nothing about any key — see [`the_tpm_is_unusable`].
    NotAvailable,
    /// The NCrypt key with the given name was not found.
    KeyNotFound,
    /// Seal (encrypt) operation failed.
    SealFailed(String),
    /// Unseal (decrypt) operation failed on a TPM that works (wrong machine /
    /// TPM cleared).
    UnsealFailed(String),
    /// Delete key operation failed.
    DeleteFailed(String),
    /// The key was not deleted because it could not be shown to be one
    /// AgamemLock created — see [`delete_tpm_key`]. Not a failure of the
    /// caller's operation: the key is simply left where it is.
    NotOwned,
}

impl fmt::Display for TpmError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TpmError::NotAvailable => write!(f, "TPM 2.0 is not available on this machine"),
            TpmError::KeyNotFound => write!(
                f,
                "TPM key not found. If the TPM was cleared, this vault cannot be recovered."
            ),
            TpmError::SealFailed(msg) => write!(f, "TPM seal failed: {msg}"),
            TpmError::UnsealFailed(msg) => write!(
                f,
                "This vault is hardware-bound to a different machine. ({msg})"
            ),
            TpmError::DeleteFailed(msg) => write!(f, "TPM key deletion failed: {msg}"),
            TpmError::NotOwned => write!(
                f,
                "TPM key left in place: it could not be shown to be one AgamemLock created"
            ),
        }
    }
}

impl std::error::Error for TpmError {}

/// Whether an NCrypt status says that the TPM, or a service in front of it,
/// cannot be used — as opposed to saying something about the key or the blob.
///
/// `BUG-32`. A TPM switched off by a firmware update, one in its time-out after
/// wrong PINs elsewhere, one still testing itself, and a stopped TPM Base Services
/// were all reported as "bound to a different machine", or as a key that is gone
/// so that "this vault cannot be recovered". Both read as an instruction to give
/// up a vault that opens again as soon as the TPM does. Only a status that is
/// about the key may say that.
///
/// The codes are the ones `winerror.h` names for exactly these states ("COM Error
/// Codes (TPM, PLA, FVE)" on learn.microsoft.com, and the `NTE_*` codes of the
/// NCrypt functions). A code that is not listed is reported as it always was.
#[allow(dead_code)] // called from Windows-only cfg blocks and tests
fn the_tpm_is_unusable(status: i32) -> bool {
    matches!(
        status.cast_unsigned(),
        // NTE_NO_MEMORY, NTE_DEVICE_NOT_READY, NTE_DEVICE_NOT_FOUND
        0x8009_000E | 0x8009_0030 | 0x8009_0035
        // TPM_E_DEACTIVATED, _DISABLED, _FAILEDSELFTEST, _IOERROR
        | 0x8028_0006 | 0x8028_0007 | 0x8028_001C | 0x8028_001F
        // TPM_20_E_INITIALIZE, _FAILURE, _DISABLED, _REBOOT, _NEEDS_TEST
        | 0x8028_0100 | 0x8028_0101 | 0x8028_0120 | 0x8028_0130 | 0x8028_0153
        // TPM_E_COMMAND_BLOCKED; TPM_E_RETRY, _NEEDS_SELFTEST, _DOING_SELFTEST,
        // _DEFEND_LOCK_RUNNING
        | 0x8028_0400 | 0x8028_0800..=0x8028_0803
        // The TPM 2.0 "warnings": out of room, testing, retry, TPM_20_E_LOCKOUT
        | 0x8028_0901..=0x8028_0923
        // Every TBS_E_*: TPM Base Services stopped, disabled, or finding no TPM
        | 0x8028_4001..=0x8028_4016
        // TPM_E_PCP_DEVICE_NOT_READY, TPM_E_PCP_AUTHENTICATION_IGNORED,
        // TPM_E_LOCKED_OUT, TPM_E_PCP_KEY_HANDLE_INVALIDATED,
        // TPM_E_PROVISIONING_INCOMPLETE
        | 0x8029_0401 | 0x8029_0409 | 0x8029_041B | 0x8029_0422 | 0x8029_0600
        // E_OUTOFMEMORY; the key isolation service disabled, gone or too busy to
        // answer: ERROR_SERVICE_DISABLED, RPC_S_SERVER_UNAVAILABLE,
        // RPC_S_SERVER_TOO_BUSY, RPC_S_CALL_FAILED, RPC_S_CALL_FAILED_DNE
        | 0x8007_000E | 0x8007_0422 | 0x8007_06BA | 0x8007_06BB | 0x8007_06BE | 0x8007_06BF
    )
}

/// Returns `true` when `id` has the shape of a UUID v4 string (8-4-4-4-12
/// lower-hex groups). This is the only format AgamemLock writes into the vault
/// header's TPM key-name field, and so the only shape a **vault key id** takes.
///
/// It is not, on its own, a statement of ownership: other applications name
/// TPM keys with GUIDs too. What AgamemLock owns is a **store name**, and that
/// is [`is_agamemlock_owned_key`].
///
/// `vault::format` keeps its own copy of this predicate, which governs the
/// header field. That one must not change: the header format does not move.
#[allow(dead_code)] // only called from Windows-only cfg blocks and tests
fn is_uuid_key_name(id: &str) -> bool {
    id.len() == 36
        && id.bytes().enumerate().all(|(i, b)| match i {
            8 | 13 | 18 | 23 => b == b'-',
            _ => b.is_ascii_hexdigit(),
        })
}

/// What every NCrypt key AgamemLock creates is named, before the vault key id.
///
/// Case-sensitive, and compared as a prefix of the whole name — see
/// [`vault_key_id_from_store_name`]. No other application produces it, which is
/// what makes a store name a proof of ownership rather than a hint.
pub(crate) const STORE_NAME_PREFIX: &str = "AgamemLock-";

/// The store name for `vault_key_id`: what the NCrypt key is called in the
/// Platform Crypto Provider store.
///
/// The one place a vault key id becomes a store name. See the module docs for
/// why there is exactly one.
#[allow(dead_code)] // only called from Windows-only cfg blocks and tests
#[must_use]
pub(crate) fn store_name(vault_key_id: &str) -> String {
    format!("{STORE_NAME_PREFIX}{vault_key_id}")
}

/// The vault key id inside `store_name`, or `None` when `store_name` is not a
/// name AgamemLock produces.
///
/// The one place a store name becomes a vault key id, and the inverse of
/// [`store_name`] for every id this application writes into a header.
///
/// Both halves are required: the exact prefix, at the start, and a UUID v4
/// shape after it. `str::strip_prefix` is case-sensitive and anchored, so a
/// differently-cased prefix, a prefix appearing later in the name, and the bare
/// prefix with nothing after it are all `None`.
#[allow(dead_code)] // only called from Windows-only cfg blocks and tests
#[must_use]
pub(crate) fn vault_key_id_from_store_name(store_name: &str) -> Option<&str> {
    let id = store_name.strip_prefix(STORE_NAME_PREFIX)?;
    is_uuid_key_name(id).then_some(id)
}

/// Whether a key in the store is one AgamemLock created, and so one the orphan
/// sweep may delete and [`delete_tpm_key`] may remove.
///
/// Takes a **store name**, never a vault key id — a bare UUID is not ours, and
/// this predicate says so.
///
/// SECURITY — **the name is the proof, and nothing else is.** The proof used to
/// be a custom NCrypt property, `AppTag`, read back off the key's handle. That
/// read does not work on the Microsoft Platform Crypto Provider: the property
/// was written with its result discarded and was never readable afterwards, so
/// this predicate was `false` for every key on real hardware and
/// [`delete_tpm_key`] refused a key AgamemLock had just created. The name
/// cannot fail that way. It is built by [`store_name`] from a string this
/// process already holds, and no provider gets a vote.
///
/// The F-08 defence is unchanged by the switch, and does not depend on the
/// algorithm either — which is why that is no longer asked. A tampered header
/// supplies a UUID; AgamemLock prefixes it; the result names a key that exists
/// only if AgamemLock made it. A .NET `CngKey.Create(.., Guid.NewGuid()..)` key
/// or a certificate enrolment key can never be named, whatever its algorithm,
/// because neither is ever called `AgamemLock-<something>`.
///
/// The asymmetry is the one [`KeepSet`] rests on, and it still points the same
/// way. A genuine AgamemLock orphan left behind costs one unreferenced entry in
/// a key store — invisible and harmless. Another application's key deleted
/// costs its owner their key, with no recovery. So when ownership cannot be
/// shown, the key is not ours.
///
/// The cost, accepted: a vault bound before this change has a bare-UUID key in
/// the store, which this predicate does not own. It is never swept and never
/// deleted, exactly as an untagged key was not. Re-enabling TPM Protection on
/// that vault creates a provably-owned key in its place.
#[allow(dead_code)] // only called from Windows-only cfg blocks and tests
fn is_agamemlock_owned_key(store_name: &str) -> bool {
    vault_key_id_from_store_name(store_name).is_some()
}

/// Whether [`delete_tpm_key`] may delete a key:
/// [`is_agamemlock_owned_key`] — the same rule the orphan sweep applies —
/// turned into the refusal a caller receives.
///
/// Takes a **store name**. Deliberately not a second ownership rule. Two rules
/// that can drift apart is how a deletion path ends up trusting less evidence
/// than the enumeration next to it, which is exactly what F-08 was.
///
/// # Errors
/// [`TpmError::NotOwned`] for every key the predicate does not own.
#[allow(dead_code)] // called from the Windows half of delete_tpm_key and from tests
pub(crate) fn deletion_permitted(store_name: &str) -> Result<(), TpmError> {
    if is_agamemlock_owned_key(store_name) {
        Ok(())
    } else {
        Err(TpmError::NotOwned)
    }
}

/// Returns `true` if TPM 2.0 KSP is present and openable. Never panics.
#[cfg(target_os = "windows")]
pub fn is_tpm_available() -> bool {
    use windows::Win32::Security::Cryptography::{
        NCryptFreeObject, NCryptOpenStorageProvider, MS_PLATFORM_CRYPTO_PROVIDER, NCRYPT_HANDLE,
        NCRYPT_PROV_HANDLE,
    };

    let mut provider = NCRYPT_PROV_HANDLE::default();
    let result =
        unsafe { NCryptOpenStorageProvider(&raw mut provider, MS_PLATFORM_CRYPTO_PROVIDER, 0) };

    if result.is_ok() {
        unsafe {
            let _ = NCryptFreeObject(NCRYPT_HANDLE(provider.0));
        }
        true
    } else {
        false
    }
}

#[cfg(not(target_os = "windows"))]
pub fn is_tpm_available() -> bool {
    false
}

/// Creates a new RSA-2048 current-user key in TPM for `vault_key_id`, encrypts
/// `supplement` with RSA-OAEP-SHA256. `vault_key_id` must be a UUID v4 string
/// (36 chars) — the value the vault header carries. Returns the encrypted blob.
/// Returns `TpmError::SealFailed` if blob > 512 bytes.
///
/// The key is created under [`store_name`]`(vault_key_id)`, not under the id
/// itself. That prefix is the whole of what later proves the key is
/// AgamemLock's — see [`is_agamemlock_owned_key`] — so it is applied here, at
/// the one moment a key comes into existence, and nowhere else.
#[cfg(target_os = "windows")]
#[allow(clippy::too_many_lines)]
pub fn seal_supplement(vault_key_id: &str, supplement: &[u8; 32]) -> Result<Vec<u8>, TpmError> {
    use windows::core::{HSTRING, PCWSTR};
    use windows::Win32::Security::Cryptography::{
        NCryptCreatePersistedKey, NCryptEncrypt, NCryptFinalizeKey, NCryptFreeObject,
        NCryptOpenStorageProvider, NCryptSetProperty, BCRYPT_OAEP_PADDING_INFO,
        BCRYPT_RSA_ALGORITHM, BCRYPT_SHA256_ALGORITHM, CERT_KEY_SPEC, MS_PLATFORM_CRYPTO_PROVIDER,
        NCRYPT_FLAGS, NCRYPT_HANDLE, NCRYPT_KEY_HANDLE, NCRYPT_LENGTH_PROPERTY,
        NCRYPT_OVERWRITE_KEY_FLAG, NCRYPT_PAD_OAEP_FLAG, NCRYPT_PROV_HANDLE,
    };

    let key_name_w = HSTRING::from(store_name(vault_key_id));

    let mut prov = NCRYPT_PROV_HANDLE::default();
    unsafe { NCryptOpenStorageProvider(&raw mut prov, MS_PLATFORM_CRYPTO_PROVIDER, 0) }
        .map_err(|e| TpmError::SealFailed(format!("NCryptOpenStorageProvider: {e}")))?;

    let mut key = NCRYPT_KEY_HANDLE::default();
    let create_result = unsafe {
        NCryptCreatePersistedKey(
            prov,
            &raw mut key,
            BCRYPT_RSA_ALGORITHM,
            PCWSTR(key_name_w.as_ptr()),
            CERT_KEY_SPEC(0),
            // No NCRYPT_MACHINE_KEY_FLAG: a machine key needs administrator
            // rights and failed with NTE_PERM for every ordinary user. See the
            // module docs for what the user-scope key is bound to instead.
            NCRYPT_FLAGS(NCRYPT_OVERWRITE_KEY_FLAG.0),
        )
    };

    if let Err(e) = create_result {
        unsafe {
            let _ = NCryptFreeObject(NCRYPT_HANDLE(prov.0));
        }
        return Err(TpmError::SealFailed(format!(
            "NCryptCreatePersistedKey: {e}"
        )));
    }

    // Set key length to 2048 bits
    let key_size: u32 = 2048u32;
    let set_result = unsafe {
        NCryptSetProperty(
            NCRYPT_HANDLE(key.0),
            NCRYPT_LENGTH_PROPERTY,
            std::slice::from_raw_parts(std::ptr::addr_of!(key_size).cast::<u8>(), 4),
            NCRYPT_FLAGS(0),
        )
    };
    if let Err(e) = set_result {
        unsafe {
            let _ = NCryptFreeObject(NCRYPT_HANDLE(key.0));
            let _ = NCryptFreeObject(NCRYPT_HANDLE(prov.0));
        }
        return Err(TpmError::SealFailed(format!(
            "NCryptSetProperty(length): {e}"
        )));
    }

    let finalize_result = unsafe { NCryptFinalizeKey(key, NCRYPT_FLAGS(0)) };
    if let Err(e) = finalize_result {
        unsafe {
            let _ = NCryptFreeObject(NCRYPT_HANDLE(key.0));
            let _ = NCryptFreeObject(NCRYPT_HANDLE(prov.0));
        }
        return Err(TpmError::SealFailed(format!("NCryptFinalizeKey: {e}")));
    }

    // Nothing is tagged here. The key's own name carries the ownership proof,
    // and it was fixed the moment `NCryptCreatePersistedKey` above accepted it.
    // A custom property used to be written at this point with its result
    // discarded; on the Platform Crypto Provider it was never readable again,
    // which left every ownership gate answering "not ours" forever. See the
    // module docs.

    let oaep_padding = BCRYPT_OAEP_PADDING_INFO {
        pszAlgId: PCWSTR(BCRYPT_SHA256_ALGORITHM.as_ptr()),
        pbLabel: std::ptr::null_mut(),
        cbLabel: 0,
    };

    let mut encrypted_size: u32 = 0;
    let size_result = unsafe {
        NCryptEncrypt(
            key,
            Some(supplement.as_slice()),
            Some(std::ptr::addr_of!(oaep_padding).cast::<std::ffi::c_void>()),
            None,
            &raw mut encrypted_size,
            NCRYPT_PAD_OAEP_FLAG,
        )
    };
    if let Err(e) = size_result {
        unsafe {
            let _ = NCryptFreeObject(NCRYPT_HANDLE(key.0));
            let _ = NCryptFreeObject(NCRYPT_HANDLE(prov.0));
        }
        return Err(TpmError::SealFailed(format!(
            "NCryptEncrypt (size query): {e}"
        )));
    }

    let mut ciphertext = vec![0u8; encrypted_size as usize];
    let mut actual_size: u32 = 0;

    let enc_result = unsafe {
        NCryptEncrypt(
            key,
            Some(supplement.as_slice()),
            Some(std::ptr::addr_of!(oaep_padding).cast::<std::ffi::c_void>()),
            Some(ciphertext.as_mut_slice()),
            &raw mut actual_size,
            NCRYPT_PAD_OAEP_FLAG,
        )
    };

    unsafe {
        let _ = NCryptFreeObject(NCRYPT_HANDLE(key.0));
        let _ = NCryptFreeObject(NCRYPT_HANDLE(prov.0));
    }

    enc_result.map_err(|e| TpmError::SealFailed(format!("NCryptEncrypt: {e}")))?;

    ciphertext.truncate(actual_size as usize);

    if ciphertext.len() > 512 {
        return Err(TpmError::SealFailed(format!(
            "Encrypted blob too large: {} bytes (max 512)",
            ciphertext.len()
        )));
    }

    Ok(ciphertext)
}

#[cfg(not(target_os = "windows"))]
pub fn seal_supplement(_vault_key_id: &str, _supplement: &[u8; 32]) -> Result<Vec<u8>, TpmError> {
    Err(TpmError::NotAvailable)
}

/// Opens the persisted TPM key named `key_name`, trying the current-user store
/// first and the machine store second.
///
/// COMPATIBILITY: keys are created user-scope now (see the module docs), but a
/// vault whose TPM protection was enabled by an administrator on an earlier
/// build has its key in the *machine* store — and `NCRYPT_MACHINE_KEY_FLAG`
/// selects which store `NCryptOpenKey` searches, so a user-scope open would
/// miss it and report the vault as hardware-bound to another machine. Since
/// that vault cannot be decrypted without its key, falling back to the machine
/// store is the difference between opening it and losing it. Reading a machine
/// key needs no administrator rights.
///
/// The caller owns the returned handle and must free it.
///
/// # Errors
/// [`TpmError::KeyNotFound`] when the key is in neither store, and
/// [`TpmError::NotAvailable`] when a store could not be asked (`BUG-32`): a key
/// that was not looked for is not a key that is gone.
#[cfg(target_os = "windows")]
fn open_persisted_key(
    prov: windows::Win32::Security::Cryptography::NCRYPT_PROV_HANDLE,
    key_name: &str,
) -> Result<windows::Win32::Security::Cryptography::NCRYPT_KEY_HANDLE, TpmError> {
    use windows::core::{HSTRING, PCWSTR};
    use windows::Win32::Security::Cryptography::{
        NCryptOpenKey, CERT_KEY_SPEC, NCRYPT_FLAGS, NCRYPT_KEY_HANDLE, NCRYPT_MACHINE_KEY_FLAG,
    };

    let key_name_w = HSTRING::from(key_name);
    let mut why = TpmError::KeyNotFound;

    for flags in [NCRYPT_FLAGS(0), NCRYPT_FLAGS(NCRYPT_MACHINE_KEY_FLAG.0)] {
        let mut key = NCRYPT_KEY_HANDLE::default();
        let result = unsafe {
            NCryptOpenKey(
                prov,
                &raw mut key,
                PCWSTR(key_name_w.as_ptr()),
                CERT_KEY_SPEC(0),
                flags,
            )
        };
        match result {
            Ok(()) => return Ok(key),
            Err(e) if the_tpm_is_unusable(e.code().0) => {
                eprintln!("[debug] the TPM key store cannot be asked: {e}");
                why = TpmError::NotAvailable;
            }
            Err(_) => {}
        }
    }
    Err(why)
}

/// Opens the TPM key `vault_key_id` names, decrypts `blob`, returns the 32-byte
/// supplement. Returns `TpmError::KeyNotFound` if the key does not exist.
/// Returns `TpmError::UnsealFailed` if decryption fails (wrong machine / TPM
/// cleared). Returns `TpmError::NotAvailable` when it is the TPM that failed and
/// not the key — [`the_tpm_is_unusable`], or no provider to open at all.
///
/// COMPATIBILITY — **two names are tried, in this order:**
///
/// 1. [`store_name`]`(vault_key_id)`, which is what every key created since
///    store names were introduced is called.
/// 2. `vault_key_id` itself, bare. A vault bound before that change has a
///    bare-UUID key in the store, and it is the only thing that can decrypt
///    that vault. Without this fallback the user's notes become unreachable on
///    the first launch after upgrading — the key is right there and AgamemLock
///    would be looking for a name it never wrote.
///
/// Unsealing gets the fallback and deletion does not, and the asymmetry is the
/// point. Opening a key the user's own header names and decrypting with it
/// destroys nothing, so a name that proves nothing is still safe to *try*.
/// Deleting is irreversible, so [`delete_tpm_key`] tries the store name alone
/// and refuses a bare-UUID key — see [`is_agamemlock_owned_key`].
#[cfg(target_os = "windows")]
pub fn unseal_supplement(vault_key_id: &str, blob: &[u8]) -> Result<[u8; 32], TpmError> {
    use windows::core::PCWSTR;
    use windows::Win32::Security::Cryptography::{
        NCryptDecrypt, NCryptFreeObject, NCryptOpenStorageProvider, BCRYPT_OAEP_PADDING_INFO,
        BCRYPT_SHA256_ALGORITHM, MS_PLATFORM_CRYPTO_PROVIDER, NCRYPT_HANDLE, NCRYPT_PAD_OAEP_FLAG,
        NCRYPT_PROV_HANDLE,
    };
    use zeroize::Zeroize;

    let mut prov = NCRYPT_PROV_HANDLE::default();
    if let Err(e) =
        unsafe { NCryptOpenStorageProvider(&raw mut prov, MS_PLATFORM_CRYPTO_PROVIDER, 0) }
    {
        eprintln!("[debug] the TPM provider cannot be opened: {e}");
        return Err(TpmError::NotAvailable);
    }

    // The store name first, the bare id second — see the doc comment above for
    // why the legacy name is still tried and why only this function tries it.
    let opened = match open_persisted_key(prov, &store_name(vault_key_id)) {
        Err(TpmError::KeyNotFound) => open_persisted_key(prov, vault_key_id),
        opened => opened,
    };
    let key = match opened {
        Ok(key) => key,
        Err(e) => {
            unsafe {
                let _ = NCryptFreeObject(NCRYPT_HANDLE(prov.0));
            }
            return Err(e);
        }
    };

    let oaep_padding = BCRYPT_OAEP_PADDING_INFO {
        pszAlgId: PCWSTR(BCRYPT_SHA256_ALGORITHM.as_ptr()),
        pbLabel: std::ptr::null_mut(),
        cbLabel: 0,
    };

    let mut plaintext = [0u8; 32];
    let mut actual_size: u32 = 0;

    let dec_result = unsafe {
        NCryptDecrypt(
            key,
            Some(blob),
            Some(std::ptr::addr_of!(oaep_padding).cast::<std::ffi::c_void>()),
            Some(plaintext.as_mut_slice()),
            &raw mut actual_size,
            NCRYPT_PAD_OAEP_FLAG,
        )
    };

    unsafe {
        let _ = NCryptFreeObject(NCRYPT_HANDLE(key.0));
        let _ = NCryptFreeObject(NCRYPT_HANDLE(prov.0));
    }

    // SECURITY: `plaintext` is the TPM-sealed supplement — half of the vault's
    // encryption key. Both error paths below used to drop the buffer with its
    // bytes intact; every success path already zeroizes it in the caller.
    if let Err(e) = dec_result {
        plaintext.zeroize();
        eprintln!("[debug] the TPM did not unseal: {e}");
        if the_tpm_is_unusable(e.code().0) {
            return Err(TpmError::NotAvailable);
        }
        return Err(TpmError::UnsealFailed(
            "Decryption failed — wrong machine or TPM cleared".to_string(),
        ));
    }

    if actual_size as usize != 32 {
        plaintext.zeroize();
        return Err(TpmError::UnsealFailed(format!(
            "Unsealed supplement has unexpected length: {actual_size}"
        )));
    }

    Ok(plaintext)
}

#[cfg(not(target_os = "windows"))]
pub fn unseal_supplement(_vault_key_id: &str, _blob: &[u8]) -> Result<[u8; 32], TpmError> {
    Err(TpmError::NotAvailable)
}

/// Deletes the persistent TPM key `vault_key_id` names — **only if it can be
/// shown to be one AgamemLock created.**
///
/// Idempotent: a key that is not in either store is already gone, and that is
/// `Ok(())`.
///
/// Must only be called AFTER a successful `atomic_write` in the disable flow.
///
/// SECURITY — ownership is proved at the point of deletion (F-08 in
/// `STRESS_REPORT_01.md`, removed in #222). The id comes from a vault header,
/// and the header is
/// read without its HMAC by the panic wipe, so a local user who can write the
/// vault directory could name any UUID-shaped key in this user's store — a VPN
/// or signing key that .NET or certificate enrolment created under a GUID — and
/// the next wipe deleted it, permanently.
///
/// The proof is now the name. [`store_name`] turns the id into the only name
/// AgamemLock ever creates a key under, and [`deletion_permitted`] — which is
/// [`is_agamemlock_owned_key`], the rule the orphan sweep applies — accepts
/// exactly that shape. A forged header still supplies a UUID, and that UUID
/// still gets prefixed, so the name this function opens is one that exists only
/// if AgamemLock created it. The gate runs **before** the key is opened, which
/// it can because the evidence is a string this function built: no property is
/// read off the key, and there is no provider answer that can silently turn a
/// key AgamemLock owns into one it refuses. That is precisely what the
/// `AppTag` property did on real hardware, twice.
///
/// The cost, accepted: a vault bound before store names existed has a
/// bare-UUID key, which is refused and stays in the store — exactly as an
/// untagged key was, so nothing regresses. [`unseal_supplement`] still opens
/// it, so such a vault keeps working; re-enabling TPM Protection replaces it
/// with a provably-owned key. An unreferenced key is harmless; another
/// application's key deleted is not.
///
/// WHERE THE REFUSAL WENT — this is worth stating, because the shape of the
/// defence changed even though the defence did not. A key that is not
/// AgamemLock's is no longer *refused after being looked at*; it is **never
/// addressed**. [`store_name`] can only ever name AgamemLock's own key, so a
/// forged header pointing at another application's bare-UUID key makes this
/// function look for `AgamemLock-<that uuid>`, find nothing, and return
/// `Ok(())` — and the other application's key is not opened, let alone
/// deleted. Structurally stronger than the old gate, and it means
/// [`TpmError::NotOwned`] is **unreachable from production**: every caller's id
/// comes from `format::parse_header`, which already requires a UUID shape, so
/// the store name always passes the gate. `NotOwned` remains the answer the
/// pure gate gives, is still what the orphan sweep's predicate rests on, and is
/// still reachable from tests and from any future caller whose id did not come
/// through the header parser. It is not dead; it is no longer the mechanism.
///
/// A consequence worth knowing when reading logs: `Ok(())` now covers both
/// "the key was deleted" and "there was no key of AgamemLock's to delete" — a
/// legacy bare-UUID key left in the store is silent, where it used to produce a
/// `NotOwned` line on stderr. The key is left in place either way.
///
/// # Errors
/// [`TpmError::NotOwned`] when the key is not provably AgamemLock's — see
/// above for why no production caller can reach it. **Callers treat it as a
/// non-fatal outcome** — the key is left in place, and whatever the caller was
/// doing (disabling TPM, a wipe) has still succeeded. [`TpmError::DeleteFailed`]
/// when the provider cannot be opened or the deletion itself fails. No error
/// names the key.
#[cfg(target_os = "windows")]
pub fn delete_tpm_key(vault_key_id: &str) -> Result<(), TpmError> {
    use windows::Win32::Security::Cryptography::{
        NCryptDeleteKey, NCryptFreeObject, NCryptOpenStorageProvider, MS_PLATFORM_CRYPTO_PROVIDER,
        NCRYPT_HANDLE, NCRYPT_PROV_HANDLE,
    };

    // Ownership before anything else. The store name is built here, so the
    // whole proof is available before a provider is even opened — and a key
    // that is not ours is refused without being touched. The `?` is the
    // refusal: it returns `NotOwned` and nothing below it runs.
    let name = store_name(vault_key_id);
    deletion_permitted(&name)?;

    let mut prov = NCRYPT_PROV_HANDLE::default();
    unsafe { NCryptOpenStorageProvider(&raw mut prov, MS_PLATFORM_CRYPTO_PROVIDER, 0) }
        .map_err(|e| TpmError::DeleteFailed(format!("NCryptOpenStorageProvider: {e}")))?;

    // Deliberately not `unseal_supplement`'s two-name open: the bare id is a
    // legacy name that proves nothing, so it is never a deletion candidate.
    let key = open_persisted_key(prov, &name);

    unsafe {
        let _ = NCryptFreeObject(NCRYPT_HANDLE(prov.0));
    }

    let key = match key {
        Ok(key) => key,
        // Key already gone — idempotent
        Err(TpmError::KeyNotFound) => return Ok(()),
        // Not looked for is not gone: the key is still there (`BUG-32`).
        Err(e) => return Err(TpmError::DeleteFailed(format!("NCryptOpenKey: {e}"))),
    };

    // NCryptDeleteKey frees the key handle on success
    let del_result = unsafe { NCryptDeleteKey(key, 0) };
    if let Err(e) = del_result {
        unsafe {
            let _ = NCryptFreeObject(NCRYPT_HANDLE(key.0));
        }
        return Err(TpmError::DeleteFailed(format!("NCryptDeleteKey: {e}")));
    }

    Ok(())
}

#[cfg(not(target_os = "windows"))]
#[allow(clippy::unnecessary_wraps)] // signature must match the Windows version
pub fn delete_tpm_key(_vault_key_id: &str) -> Result<(), TpmError> {
    Ok(())
}

/// Converts a null-terminated wide-char pointer into a `String`.
///
/// # Safety
/// `ptr` must point to a null-terminated UTF-16 sequence that remains valid
/// for the duration of this call. The backing allocation must not be freed
/// before this function returns.
#[cfg(target_os = "windows")]
unsafe fn pwstr_to_string(ptr: *mut u16) -> Option<String> {
    if ptr.is_null() {
        return None;
    }
    let mut len = 0usize;
    while *ptr.add(len) != 0 {
        len += 1;
    }
    let slice = std::slice::from_raw_parts(ptr, len);
    String::from_utf16(slice).ok()
}

/// Returns the **vault key ids** of all AgamemLock TPM keys in the current-user
/// store — the bare UUIDs, with [`STORE_NAME_PREFIX`] stripped off.
///
/// CONTRACT — **vault key ids, not store names, and that is load-bearing.** The
/// caller of this function is [`sweep_unreferenced_keys`], which compares each
/// one against a [`KeepSet`] built from vault *headers*, and a header holds a
/// bare UUID. Returning store names here would make every comparison fail: a
/// keep-set entry `<uuid>` does not contain `AgamemLock-<uuid>`, so every key a
/// live vault depends on would be classified as an orphan and deleted, and
/// every TPM-bound vault on the machine would become permanently unopenable.
/// The sweep re-derives the store name with [`store_name`] at the moment it
/// opens and deletes. One namespace for the keep-set, one conversion point.
/// `tests::the_keep_set_and_the_sweep_candidates_share_one_namespace` holds it.
///
/// A key is listed only when [`is_agamemlock_owned_key`] says so: the exact
/// prefix, at the start of the name, followed by a UUID v4 shape. Nothing is
/// opened and no property is read — the name the enumeration hands back is all
/// the evidence there is, and all there needs to be.
#[cfg(target_os = "windows")]
pub fn list_agamemlock_tpm_keys() -> Vec<String> {
    use windows::core::PCWSTR;
    use windows::Win32::Security::Cryptography::{
        NCryptEnumKeys, NCryptFreeBuffer, NCryptFreeObject, NCryptKeyName,
        NCryptOpenStorageProvider, MS_PLATFORM_CRYPTO_PROVIDER, NCRYPT_FLAGS, NCRYPT_HANDLE,
        NCRYPT_PROV_HANDLE, NCRYPT_SILENT_FLAG,
    };

    let mut keys = Vec::new();
    let mut prov = NCRYPT_PROV_HANDLE::default();
    if unsafe { NCryptOpenStorageProvider(&raw mut prov, MS_PLATFORM_CRYPTO_PROVIDER, 0) }.is_err()
    {
        return keys;
    }

    let mut enum_state: *mut std::ffi::c_void = std::ptr::null_mut();
    loop {
        let mut key_name_ptr: *mut NCryptKeyName = std::ptr::null_mut();
        let status = unsafe {
            NCryptEnumKeys(
                prov,
                PCWSTR(std::ptr::null()),
                &raw mut key_name_ptr,
                &raw mut enum_state,
                NCRYPT_FLAGS(NCRYPT_SILENT_FLAG.0),
            )
        };
        if status.is_err() {
            // NTE_NO_MORE_ITEMS ends the enumeration; any other error ends it
            // too. Either way `enum_state` is still ours to free, below.
            break;
        }
        if key_name_ptr.is_null() {
            break;
        }
        // Read the name BEFORE freeing the buffer — the string lives inside the
        // same allocation as the NCryptKeyName struct.
        let name_opt = unsafe { pwstr_to_string((*key_name_ptr).pszName.0) };
        unsafe {
            let _ = NCryptFreeBuffer(key_name_ptr.cast());
        }

        let Some(name) = name_opt else {
            continue;
        };
        // The name is the proof, so the decision is made here and the key is
        // never opened. What goes into `keys` is the vault key id — see this
        // function's CONTRACT.
        if let Some(vault_key_id) = vault_key_id_from_store_name(&name) {
            keys.push(vault_key_id.to_string());
        }
    }

    // Freeing the enumeration state is the caller's job: the documentation of
    // `NCryptEnumKeys`' `ppEnumState` says it "must be freed by passing this
    // pointer to the NCryptFreeBuffer function" once it is no longer needed, and
    // says nothing of NTE_NO_MORE_ITEMS freeing it.
    // Without this, every orphan-key sweep (TPM enable and disable) leaked one
    // provider allocation.
    if !enum_state.is_null() {
        unsafe {
            let _ = NCryptFreeBuffer(enum_state);
        }
    }
    unsafe {
        let _ = NCryptFreeObject(NCRYPT_HANDLE(prov.0));
    }
    keys
}

/// Stub for signature parity. Returns **vault key ids** when it returns
/// anything — see the Windows half's CONTRACT.
#[cfg(not(target_os = "windows"))]
#[allow(dead_code)] // called only via cleanup_orphan_tpm_keys on Windows
pub fn list_agamemlock_tpm_keys() -> Vec<String> {
    Vec::new()
}

/// The TPM keys a sweep must not delete, and whether the sweep may run at all.
///
/// Built by [`crate::vault::storage::tpm_keys_in_use`], which surveys the vault
/// directory; the shape lives here so this module keeps no dependency on the
/// vault format.
///
/// NAMESPACE — **these are vault key ids, bare UUIDs, because that is what a
/// vault header holds.** [`list_agamemlock_tpm_keys`] is in the same namespace
/// for exactly this reason, and [`store_name`] is applied only once a key has
/// been decided about. See the module docs.
///
/// SECURITY — why this type exists, and why it has a second variant.
///
/// The sweep used to take a single `active_key_name` and delete every other
/// AgamemLock key in the store. Both call sites passed `""`, on the reasoning
/// that an unbound vault means every key is an orphan. That is true of the live
/// vault file and **false of copies of it**: a backup taken while bound, or a
/// `vault-safety-*.agamemlock` that a restore left in the vault directory, can
/// still reference one of those keys. One click on "Enable TPM" made every such
/// file permanently undecryptable, with no message and no undo.
///
/// The asymmetry decides the second variant. An undeleted orphan costs one
/// unreferenced entry in a key store — invisible, harmless, and removable
/// later. A wrongly deleted key costs a user their data, permanently and with
/// no recovery of any kind. So when the directory cannot be surveyed
/// exhaustively, nothing is swept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeepSet {
    /// Every vault-format file in the vault directory was read and parsed.
    /// These are the vault key ids those files reference; any other AgamemLock
    /// key in the store is genuinely unreferenced.
    Surveyed(std::collections::BTreeSet<String>),
    /// The directory could not be surveyed exhaustively, so the sweep is
    /// skipped entirely. Carries why, for the diagnostic log.
    Incomplete(String),
}

impl KeepSet {
    /// The keep-set of two folders: a key either of them names is needed, and
    /// when either could not be accounted for, neither can the two together.
    #[must_use]
    pub fn and(self, other: Self) -> Self {
        match (self, other) {
            (Self::Surveyed(mut names), Self::Surveyed(more)) => {
                names.extend(more);
                Self::Surveyed(names)
            }
            (Self::Incomplete(why), _) | (_, Self::Incomplete(why)) => Self::Incomplete(why),
        }
    }

    /// Whether the key `vault_key_id` names must survive the sweep.
    ///
    /// Takes a **vault key id**, never a store name. A store name passed here
    /// matches nothing, which reads as "not protected" and gets the key
    /// deleted — see this type's NAMESPACE note.
    ///
    /// The deletion loop that consults this is Windows-only, so off Windows it
    /// is reached from the tests alone — the same `allow` the platform stubs in
    /// this module already carry, and for the same reason: the signature and
    /// the behaviour are shared, only the caller is gated.
    #[cfg_attr(not(target_os = "windows"), allow(dead_code))]
    #[must_use]
    pub fn protects(&self, vault_key_id: &str) -> bool {
        match self {
            Self::Surveyed(ids) => ids.contains(vault_key_id),
            // Nothing is swept at all in this state, so every key is protected.
            Self::Incomplete(_) => true,
        }
    }
}

/// Deletes every AgamemLock TPM key in the current-user store that `keep` does
/// not protect.
///
/// Does nothing at all when `keep` is [`KeepSet::Incomplete`] — see that type
/// for why that is the safe direction.
///
/// Best-effort otherwise: an error deleting one key is recorded and the loop
/// continues to the next candidate.
///
/// SECURITY: the recorded errors never name the key they concern. They are
/// printed to stderr by both call sites, and a key name is the per-vault
/// identifier that ties a vault file to an entry in this machine's key store —
/// a provider status code belongs in a diagnostic, an identifier does not.
///
/// Returns `(deleted_count, errors)`.
pub fn cleanup_orphan_tpm_keys(keep: &KeepSet) -> (usize, Vec<String>) {
    // The guard lives here rather than inside the platform half so that
    // "an incomplete survey sweeps nothing" holds — and can be asserted —
    // on every platform this code is built for, not only the shipping one.
    if let KeepSet::Incomplete(why) = keep {
        return (0, vec![format!("orphan sweep skipped: {why}")]);
    }
    sweep_unreferenced_keys(keep)
}

/// The platform half of [`cleanup_orphan_tpm_keys`], reached only once the
/// keep-set is known to be complete.
#[cfg(target_os = "windows")]
fn sweep_unreferenced_keys(keep: &KeepSet) -> (usize, Vec<String>) {
    use windows::Win32::Security::Cryptography::{
        NCryptDeleteKey, NCryptFreeObject, NCryptOpenStorageProvider, MS_PLATFORM_CRYPTO_PROVIDER,
        NCRYPT_HANDLE, NCRYPT_PROV_HANDLE,
    };

    let candidates = list_agamemlock_tpm_keys();
    let mut deleted = 0usize;
    let mut errors: Vec<String> = Vec::new();

    let mut prov = NCRYPT_PROV_HANDLE::default();
    if unsafe { NCryptOpenStorageProvider(&raw mut prov, MS_PLATFORM_CRYPTO_PROVIDER, 0) }.is_err()
    {
        return (
            0,
            vec!["cleanup_orphan_tpm_keys: failed to open TPM provider".to_string()],
        );
    }

    // TRAP: `candidates` and `keep` are both vault key ids — that is what makes
    // the line below a comparison and not a guaranteed miss. The store name is
    // derived only once the keep-set has had its say, and only to open the key.
    for vault_key_id in candidates {
        if keep.protects(&vault_key_id) {
            continue;
        }
        match open_persisted_key(prov, &store_name(&vault_key_id)) {
            Err(TpmError::KeyNotFound) => {
                // Key already gone — count as deleted
                deleted += 1;
            }
            Err(e) => errors.push(format!("Failed to open an orphan key: {e}")),
            Ok(key) => {
                // NCryptDeleteKey frees the handle on success
                let del_result = unsafe { NCryptDeleteKey(key, 0) };
                if let Err(e) = del_result {
                    unsafe {
                        let _ = NCryptFreeObject(NCRYPT_HANDLE(key.0));
                    }
                    // The key name is deliberately absent — see the SECURITY
                    // note on this function.
                    errors.push(format!("Failed to delete an orphan key: {e}"));
                } else {
                    deleted += 1;
                }
            }
        }
    }

    unsafe {
        let _ = NCryptFreeObject(NCRYPT_HANDLE(prov.0));
    }
    (deleted, errors)
}

#[cfg(not(target_os = "windows"))]
fn sweep_unreferenced_keys(_keep: &KeepSet) -> (usize, Vec<String>) {
    (0, vec![])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Everything in `source` before the first `#[cfg(test)]` at column 0.
    ///
    /// Line-based, and that is not a style choice. `.gitattributes` exempts only
    /// `vendor/**` from end-of-line translation, so Git checks this file out
    /// with CRLF on Windows and `include_str!` hands a Windows build a string
    /// whose line endings are `\r\n`. A needle written with `\n` matches
    /// nothing there, and a scanner that then falls back to the whole file goes
    /// on to find its own needles in its own test module. Two scanners in this
    /// repository did exactly that: green here, red on Windows CI.
    ///
    /// The panic is the point. A scanner that cannot find its boundary must
    /// fail loudly rather than quietly search everything and pass.
    fn production_half(source: &str) -> Vec<&str> {
        let mut code = Vec::new();
        for line in source.lines() {
            if line == "#[cfg(test)]" {
                return code;
            }
            code.push(line);
        }
        panic!("no `#[cfg(test)]` at column 0: this scanner would have searched its own tests")
    }

    #[test]
    fn tpm_error_display() {
        assert!(TpmError::NotAvailable.to_string().contains("not available"));
        assert!(TpmError::KeyNotFound
            .to_string()
            .contains("TPM key not found"));
        assert!(TpmError::SealFailed("x".into())
            .to_string()
            .contains("seal failed"));
        assert!(TpmError::UnsealFailed("y".into())
            .to_string()
            .contains("different machine"));
        assert!(TpmError::DeleteFailed("z".into())
            .to_string()
            .contains("deletion failed"));
    }

    /// `BUG-32`: a TPM that is off, busy, locked out or behind a stopped service
    /// is told apart from a key that is gone or a blob another TPM sealed — and
    /// only the second kind may tell the owner that the vault belongs to another
    /// machine or cannot be recovered.
    #[test]
    fn a_tpm_that_cannot_be_used_is_not_a_missing_or_foreign_key() {
        for unusable in [
            0x8009_0030_u32, // NTE_DEVICE_NOT_READY
            0x8009_0035,     // NTE_DEVICE_NOT_FOUND
            0x8028_0007,     // TPM_E_DISABLED
            0x8028_0803,     // TPM_E_DEFEND_LOCK_RUNNING
            0x8028_090A,     // TPM_20_E_TESTING
            0x8028_0921,     // TPM_20_E_LOCKOUT
            0x8028_0922,     // TPM_20_E_RETRY
            0x8028_4008,     // TBS_E_SERVICE_NOT_RUNNING
            0x8028_400F,     // TBS_E_TPM_NOT_FOUND
            0x8028_4010,     // TBS_E_SERVICE_DISABLED
            0x8029_0401,     // TPM_E_PCP_DEVICE_NOT_READY
            0x8029_041B,     // TPM_E_LOCKED_OUT
            0x8007_06BA,     // RPC_S_SERVER_UNAVAILABLE
        ] {
            assert!(
                the_tpm_is_unusable(unusable.cast_signed()),
                "{unusable:#010X} is about the TPM"
            );
        }
        for about_the_key in [
            0x8009_0016_u32, // NTE_BAD_KEYSET: no such key
            0x8009_0011,     // NTE_NOT_FOUND
            0x8009_0010,     // NTE_PERM
            0x8009_0029,     // NTE_NOT_SUPPORTED
            0x8009_002C,     // NTE_DECRYPTION_FAILURE
            0x8028_0013,     // TPM_E_NOTSEALED_BLOB
            0x8028_0095,     // TPM_20_E_SIZE
            0x8028_009F,     // TPM_20_E_INTEGRITY: sealed by another TPM
            0x8029_040E,     // TPM_E_PCP_WRONG_PARENT: the TPM was cleared
            0,
        ] {
            assert!(
                !the_tpm_is_unusable(about_the_key.cast_signed()),
                "{about_the_key:#010X} is not about the TPM"
            );
        }
        // What the user is then told, through the category the lock screen shows.
        let shown = crate::vault::error::HardwareFailure::from(TpmError::NotAvailable).to_string();
        assert_eq!(shown, "TPM 2.0 is not available on this machine");
    }

    /// The numbers above are the ones `winerror.h` gives those names, read off the
    /// `windows` crate, which is generated from it.
    #[cfg(target_os = "windows")]
    #[test]
    fn the_unusable_codes_are_the_named_ones() {
        use windows::Win32::Foundation as named;

        for (code, name) in [
            (named::NTE_NO_MEMORY, "NTE_NO_MEMORY"),
            (named::NTE_DEVICE_NOT_READY, "NTE_DEVICE_NOT_READY"),
            (named::NTE_DEVICE_NOT_FOUND, "NTE_DEVICE_NOT_FOUND"),
            (named::TPM_E_DEACTIVATED, "TPM_E_DEACTIVATED"),
            (named::TPM_E_DISABLED, "TPM_E_DISABLED"),
            (named::TPM_E_FAILEDSELFTEST, "TPM_E_FAILEDSELFTEST"),
            (named::TPM_E_IOERROR, "TPM_E_IOERROR"),
            (named::TPM_20_E_INITIALIZE, "TPM_20_E_INITIALIZE"),
            (named::TPM_20_E_FAILURE, "TPM_20_E_FAILURE"),
            (named::TPM_20_E_DISABLED, "TPM_20_E_DISABLED"),
            (named::TPM_20_E_REBOOT, "TPM_20_E_REBOOT"),
            (named::TPM_20_E_NEEDS_TEST, "TPM_20_E_NEEDS_TEST"),
            (named::TPM_E_COMMAND_BLOCKED, "TPM_E_COMMAND_BLOCKED"),
            (named::TPM_E_RETRY, "TPM_E_RETRY"),
            (
                named::TPM_E_DEFEND_LOCK_RUNNING,
                "TPM_E_DEFEND_LOCK_RUNNING",
            ),
            (named::TPM_20_E_CONTEXT_GAP, "TPM_20_E_CONTEXT_GAP"),
            (named::TPM_20_E_LOCKOUT, "TPM_20_E_LOCKOUT"),
            (named::TPM_20_E_NV_UNAVAILABLE, "TPM_20_E_NV_UNAVAILABLE"),
            (named::TBS_E_INTERNAL_ERROR, "TBS_E_INTERNAL_ERROR"),
            (
                named::TBS_E_PROVISIONING_INCOMPLETE,
                "TBS_E_PROVISIONING_INCOMPLETE",
            ),
            (
                named::TPM_E_PCP_DEVICE_NOT_READY,
                "TPM_E_PCP_DEVICE_NOT_READY",
            ),
            (
                named::TPM_E_PCP_AUTHENTICATION_IGNORED,
                "TPM_E_PCP_AUTHENTICATION_IGNORED",
            ),
            (named::TPM_E_LOCKED_OUT, "TPM_E_LOCKED_OUT"),
            (
                named::TPM_E_PCP_KEY_HANDLE_INVALIDATED,
                "TPM_E_PCP_KEY_HANDLE_INVALIDATED",
            ),
            (
                named::TPM_E_PROVISIONING_INCOMPLETE,
                "TPM_E_PROVISIONING_INCOMPLETE",
            ),
            (named::E_OUTOFMEMORY, "E_OUTOFMEMORY"),
            (
                named::ERROR_SERVICE_DISABLED.to_hresult(),
                "ERROR_SERVICE_DISABLED",
            ),
        ] {
            assert!(the_tpm_is_unusable(code.0), "{name} = {:#010X}", code.0);
        }
        for (code, name) in [
            (named::NTE_BAD_KEYSET, "NTE_BAD_KEYSET"),
            (named::NTE_DECRYPTION_FAILURE, "NTE_DECRYPTION_FAILURE"),
            (named::TPM_E_NOTSEALED_BLOB, "TPM_E_NOTSEALED_BLOB"),
            (named::TPM_20_E_INTEGRITY, "TPM_20_E_INTEGRITY"),
            (named::TPM_E_PCP_WRONG_PARENT, "TPM_E_PCP_WRONG_PARENT"),
        ] {
            assert!(!the_tpm_is_unusable(code.0), "{name} = {:#010X}", code.0);
        }
    }

    #[test]
    fn is_tpm_available_does_not_panic() {
        let _ = is_tpm_available(); // just call it; no assertion on the bool
    }

    #[test]
    #[ignore = "requires real TPM hardware"]
    fn seal_unseal_roundtrip() {
        use rand::RngCore;
        let mut supplement = [0u8; 32];
        rand::rngs::OsRng.fill_bytes(&mut supplement);
        let vault_key_id = uuid::Uuid::new_v4().to_string();

        let blob = seal_supplement(&vault_key_id, &supplement).expect("seal failed");
        let unsealed = unseal_supplement(&vault_key_id, &blob).expect("unseal failed");
        assert_eq!(unsealed, supplement);

        let mut s = supplement;
        s.fill(0);

        delete_tpm_key(&vault_key_id).expect("delete failed");
    }

    #[test]
    #[ignore = "requires real TPM hardware"]
    fn unseal_wrong_name_returns_key_not_found() {
        let result = unseal_supplement("nonexistent-key-that-does-not-exist-00000", &[0u8; 256]);
        assert!(matches!(
            result,
            Err(TpmError::KeyNotFound | TpmError::UnsealFailed(_))
        ));
    }

    #[test]
    fn is_uuid_key_name_accepts_valid_uuids() {
        assert!(is_uuid_key_name("550e8400-e29b-41d4-a716-446655440000"));
        assert!(is_uuid_key_name("a3bb189e-8bf9-3888-9912-ace4e6543002"));
        assert!(is_uuid_key_name("00000000-0000-0000-0000-000000000000"));
    }

    #[test]
    fn is_uuid_key_name_rejects_non_uuids() {
        assert!(!is_uuid_key_name("not-a-uuid"));
        assert!(!is_uuid_key_name("Claude-HwKey-12345678901234567890123456"));
        assert!(!is_uuid_key_name("550e8400-e29b-41d4-a716-44665544000")); // 35 chars
        assert!(!is_uuid_key_name("550e8400-e29b-41d4-a716-4466554400000")); // 37 chars
        assert!(!is_uuid_key_name("550e8400-e29b-41d4-a716-44665544000g")); // non-hex char
        assert!(!is_uuid_key_name("550e8400xe29b-41d4-a716-446655440000")); // wrong separator
    }

    // ── The two namespaces ────────────────────────────────────────────────────

    /// A vault key id: what a vault header holds, and what a [`KeepSet`] holds.
    const VAULT_KEY_ID: &str = "550e8400-e29b-41d4-a716-446655440000";

    /// The same key's store name: what the NCrypt store calls it.
    const OWNED_STORE_NAME: &str = "AgamemLock-550e8400-e29b-41d4-a716-446655440000";

    /// A vault key id becomes a store name and comes back the same id.
    ///
    /// The round trip is the whole of the scheme: the header is never rewritten,
    /// so whatever [`store_name`] adds, [`vault_key_id_from_store_name`] must
    /// take away exactly.
    #[test]
    fn a_vault_key_id_round_trips_through_its_store_name() {
        for id in [
            VAULT_KEY_ID,
            "00000000-0000-0000-0000-000000000000",
            "ffffffff-ffff-ffff-ffff-ffffffffffff",
            "a3bb189e-8bf9-3888-9912-ace4e6543002",
        ] {
            let name = store_name(id);
            assert_eq!(name, format!("{STORE_NAME_PREFIX}{id}"));
            assert_eq!(
                vault_key_id_from_store_name(&name),
                Some(id),
                "{id} did not survive the round trip through {name}"
            );
        }
        assert_eq!(store_name(VAULT_KEY_ID), OWNED_STORE_NAME);
    }

    /// The store name AgamemLock produces is the one thing it owns.
    #[test]
    fn a_prefixed_uuid_name_is_ours() {
        assert!(is_agamemlock_owned_key(OWNED_STORE_NAME));
        assert!(is_agamemlock_owned_key(&store_name(VAULT_KEY_ID)));
    }

    /// SECURITY — the whole of the F-08 defence, and the reason the prefix
    /// exists rather than a property.
    ///
    /// Each of these is a name some other application, or a forged header, could
    /// produce. None of them is AgamemLock's.
    #[test]
    fn nothing_but_an_exact_prefix_at_the_start_is_ours() {
        for name in [
            // A bare UUID — a vault key id, and exactly what .NET's
            // `CngKey.Create(.., Guid.NewGuid().ToString(), ..)` and
            // certificate enrolment name a TPM key. Also what a vault bound
            // before store names existed still has in the store.
            VAULT_KEY_ID,
            "00000000-0000-0000-0000-000000000000",
            // The prefix alone, with no id after it.
            STORE_NAME_PREFIX,
            "AgamemLock-",
            // The prefix with a tail that is not a UUID.
            "AgamemLock-not-a-uuid",
            "AgamemLock-550e8400-e29b-41d4-a716-44665544000", // 35-char tail
            "AgamemLock-550e8400-e29b-41d4-a716-4466554400000", // 37-char tail
            "AgamemLock-550e8400-e29b-41d4-a716-44665544000g", // non-hex
            "AgamemLock-550e8400xe29b-41d4-a716-446655440000", // wrong separator
            // A differently-cased prefix. The comparison is case-sensitive, so
            // `AGAMEMLOCK-` is another application's business.
            "agamemlock-550e8400-e29b-41d4-a716-446655440000",
            "AGAMEMLOCK-550e8400-e29b-41d4-a716-446655440000",
            "Agamemlock-550e8400-e29b-41d4-a716-446655440000",
            // The prefix anywhere but the start.
            "X-AgamemLock-550e8400-e29b-41d4-a716-446655440000",
            " AgamemLock-550e8400-e29b-41d4-a716-446655440000",
            "550e8400-e29b-41d4-a716-446655440000-AgamemLock-",
            "AgamemLock-AgamemLock-550e8400-e29b-41d4-a716-446655440000",
            // A near-miss prefix.
            "AgamemLoc-550e8400-e29b-41d4-a716-446655440000",
            "AgamemLock_550e8400-e29b-41d4-a716-446655440000",
            "AgamemLock550e8400-e29b-41d4-a716-446655440000",
            // Nothing at all.
            "",
        ] {
            assert!(
                !is_agamemlock_owned_key(name),
                "{name:?} was taken for a name AgamemLock produces"
            );
            assert!(
                vault_key_id_from_store_name(name).is_none(),
                "{name:?} yielded a vault key id"
            );
        }
    }

    /// TRAP 1 — **the one that destroys data.**
    ///
    /// The keep-set is built from vault headers, which hold vault key ids. The
    /// sweep's candidates come from [`list_agamemlock_tpm_keys`]. If those two
    /// were ever in different namespaces, `protects` would match nothing, every
    /// key a live vault depends on would be classified as an orphan, and every
    /// TPM-bound vault on the machine would become permanently unopenable.
    ///
    /// So: take an id as a header supplies it, put it in a keep-set, then take
    /// the *store* name that id's key actually carries and run it back through
    /// the conversion the enumeration applies. What comes out must be what the
    /// keep-set protects.
    ///
    /// `vault::storage::tests::the_keep_set_is_in_the_sweeps_namespace` does the
    /// same thing starting from a real encoded header.
    #[test]
    fn the_keep_set_and_the_sweep_candidates_share_one_namespace() {
        let from_header = VAULT_KEY_ID;
        let keep = KeepSet::Surveyed([from_header.to_string()].into_iter().collect());

        // What the store holds for that vault, and what the enumeration reports
        // for it — `list_agamemlock_tpm_keys`' conversion, applied to the name
        // `seal_supplement` created.
        let in_store = store_name(from_header);
        let as_enumerated = vault_key_id_from_store_name(&in_store)
            .expect("the enumeration must recognise a name seal_supplement created");

        assert!(
            keep.protects(as_enumerated),
            "TRAP 1: the sweep would treat a live vault's key as an orphan"
        );
        assert!(
            !keep.protects(&in_store),
            "the keep-set is in the vault-key-id namespace, and this pins it: a \
             sweep that compared store names would match nothing and delete \
             every key in use"
        );
    }

    /// TRAP 3, the deletion half — a legacy bare-UUID key is refused by the
    /// gate, and is never a sweep candidate either.
    ///
    /// A vault bound before store names existed has a bare-UUID key. It is not
    /// provably AgamemLock's, so it is left in place: that is what
    /// `delete_tpm_key` did with an untagged key before this change, so nothing
    /// regresses. `unseal_supplement` still opens it, which is what keeps that
    /// vault working — the ignored `unseal_supplement_falls_back_to_a_legacy_bare_uuid_key`
    /// shows that on hardware.
    ///
    /// Layer: the pure gate. This is where `NotOwned` still comes from.
    /// `delete_tpm_key` does not reach it for such a key — it builds the store
    /// name, finds nothing under it, and returns `Ok(())` without touching the
    /// bare key at all. Same outcome for the key, arrived at earlier; see that
    /// function's doc comment, and
    /// `delete_tpm_key_leaves_a_key_it_did_not_name_alone` for it on hardware.
    #[test]
    fn a_legacy_bare_uuid_key_is_refused_and_never_swept() {
        assert!(
            matches!(deletion_permitted(VAULT_KEY_ID), Err(TpmError::NotOwned)),
            "a bare-UUID key must not be deletable"
        );
        assert!(
            !is_agamemlock_owned_key(VAULT_KEY_ID),
            "a bare-UUID key must not be a sweep candidate"
        );
        // And it is not one in the only way it could become one: the
        // enumeration converts, and a bare UUID does not convert.
        assert!(vault_key_id_from_store_name(VAULT_KEY_ID).is_none());

        // The sweep's candidate list is what `list_agamemlock_tpm_keys` returns,
        // and a bare-UUID key never reaches it — asserted on the enumeration's
        // filter, since the enumeration itself is Windows FFI.
        let code = production_half(include_str!("tpm.rs"));
        assert!(
            code.iter()
                .any(|l| l.trim()
                    == "if let Some(vault_key_id) = vault_key_id_from_store_name(&name) {"),
            "the enumeration must filter by the store-name conversion"
        );
    }

    // ── Deletion requires ownership (F-08) ────────────────────────────────────

    /// The gate `delete_tpm_key` consults is the ownership predicate, not a
    /// second rule: it permits exactly what the predicate owns and refuses
    /// everything else with `NotOwned`.
    ///
    /// Layer: the pure decision only. Whether the Windows half actually builds
    /// the store name and calls this before deleting is asserted from the
    /// source below, and on hardware by the ignored test after it.
    #[test]
    fn the_deletion_gate_is_the_ownership_predicate() {
        assert!(deletion_permitted(OWNED_STORE_NAME).is_ok());

        let refused = [
            // A bare vault key id: a legacy key, or another application's.
            VAULT_KEY_ID,
            // The prefix without an id, and with a tail that is not one.
            STORE_NAME_PREFIX,
            "AgamemLock-not-a-uuid",
            // Wrong case, and the prefix out of position.
            "agamemlock-550e8400-e29b-41d4-a716-446655440000",
            "X-AgamemLock-550e8400-e29b-41d4-a716-446655440000",
            // Names of other shapes entirely.
            "not-a-uuid",
            "Claude-HwKey-12345678901234567890123456",
            "",
        ];
        for name in refused {
            assert_eq!(
                is_agamemlock_owned_key(name),
                deletion_permitted(name).is_ok(),
                "the gate and the predicate disagree about {name:?}"
            );
            assert!(
                matches!(deletion_permitted(name), Err(TpmError::NotOwned)),
                "{name:?} would have been deleted"
            );
        }
    }

    /// `delete_tpm_key` proves ownership **before** it calls `NCryptDeleteKey`,
    /// and returns on refusal.
    ///
    /// Read off the source because the Windows half is FFI a test on another
    /// platform cannot reach, and because an edit that moved the check after the
    /// delete — or dropped it — would still compile.
    ///
    /// The guarantee this pins is the same one it always pinned, in the shape the
    /// evidence now takes. It used to run `open < gate < refuse < delete`,
    /// because the proof was a property read off the open handle. The proof is
    /// now the store name, which this function builds itself, so the gate moved
    /// *in front of* the open: `name < gate < open < delete`. Strictly
    /// stronger — a key that is not ours is refused without being touched —
    /// and the part that matters is unchanged: nothing reaches
    /// `NCryptDeleteKey` without passing [`deletion_permitted`] first.
    ///
    /// The refusal is a `?` rather than an `if let Err(..) { return }`, which is
    /// what `clippy::question_mark` requires of a gate in this position. That
    /// makes "a refusal returns" a property of the operator rather than of a
    /// line below it, so what is asserted here is that the gate's result is
    /// **not discarded** — a bare `let _ = deletion_permitted(..)` is the
    /// mistake that shape invites, and it is the same mistake as the discarded
    /// `NCryptSetProperty` that caused all of this.
    #[test]
    fn delete_tpm_key_proves_ownership_before_deleting() {
        let source = include_str!("tpm.rs");
        let code = production_half(source);
        let start = code
            .iter()
            .position(|l| {
                *l == "pub fn delete_tpm_key(vault_key_id: &str) -> Result<(), TpmError> {"
            })
            .expect("the Windows delete_tpm_key must exist");
        let len = code[start..]
            .iter()
            .position(|l| *l == "}")
            .expect("delete_tpm_key must end");
        let body = &code[start..start + len];

        let find = |needle: &str| {
            body.iter()
                .position(|l| l.contains(needle) && !l.trim_start().starts_with("//"))
                .unwrap_or_else(|| panic!("delete_tpm_key no longer contains {needle:?}"))
        };
        let name = find("let name = store_name(vault_key_id);");
        let gate = find("deletion_permitted(&name)");
        let open = find("open_persisted_key(prov, &name)");
        let delete = find("NCryptDeleteKey(key, 0)");
        assert!(
            name < gate,
            "the store name must be built before it can be judged"
        );
        assert!(
            gate < open,
            "the proof is the name, so a key that is not ours is never opened"
        );
        assert!(
            open < delete,
            "the key must be opened before it can be deleted"
        );
        assert_eq!(
            body[gate].trim(),
            "deletion_permitted(&name)?;",
            "the gate's refusal must propagate, not be bound or discarded"
        );
        // And no property read came back: the `AppTag` carrier is gone, and a
        // replacement that read any property would be the same defect again.
        assert!(
            !body.iter().any(|l| l.contains("NCryptGetProperty")),
            "delete_tpm_key must not decide ownership from a property read"
        );
    }

    /// Nothing in this module reads a key property any more.
    ///
    /// SECURITY — this is TRAP 2, closed by construction. The helper that read
    /// properties had a 64-byte buffer; a store name is 96 bytes as UTF-16 with
    /// its NUL, so a read of `NCRYPT_NAME_PROPERTY` through it would have
    /// returned a silent `None` that every gate reads as "not ours". There is
    /// no buffer left to get wrong. If a property read ever comes back, it
    /// needs a buffer sized for the longest value it can see and a test that
    /// covers a name at full length.
    #[test]
    fn no_ownership_decision_reads_a_key_property() {
        let code = production_half(include_str!("tpm.rs"));
        // The old tag constants' shared prefix is spelled in two pieces on
        // purpose. The release check that the carrier is gone is a grep for
        // that prefix across `src/`, and it must not be satisfied by this
        // test's own needle.
        for forbidden in [
            "NCryptGetProperty",
            "NCRYPT_NAME_PROPERTY",
            concat!("APP", "_TAG"),
        ] {
            assert!(
                !code.iter().any(|l| {
                    let t = l.trim_start();
                    !t.starts_with("//") && l.contains(forbidden)
                }),
                "{forbidden} is back in tpm.rs: see TRAP 2 on this test"
            );
        }
    }

    /// The refusal names no key. `NotOwned` carries no data at all, so there is
    /// nothing for a caller's diagnostic to leak.
    #[test]
    fn a_refusal_names_no_key() {
        let shown = TpmError::NotOwned.to_string();
        assert!(!shown.contains('{'), "{shown}");
        assert!(!is_uuid_key_name(&shown));
        assert!(shown.contains("left in place"), "{shown}");
    }

    /// A key AgamemLock created is deleted — the test Phase 8's Windows pass
    /// failed, and the reason this scheme exists.
    ///
    /// `seal_supplement` creates the key under `AgamemLock-<vault key id>`;
    /// `delete_tpm_key` builds the same name from the same id and deletes it.
    /// Nothing between the two reads a property, so there is no provider
    /// behaviour left for this to be wrong about — which is exactly what the
    /// `AppTag` property was, twice, on this machine.
    #[test]
    #[ignore = "requires real TPM hardware"]
    fn delete_tpm_key_deletes_a_key_agamemlock_created() {
        use rand::RngCore;
        let mut supplement = [0u8; 32];
        rand::rngs::OsRng.fill_bytes(&mut supplement);
        let vault_key_id = uuid::Uuid::new_v4().to_string();
        let blob = seal_supplement(&vault_key_id, &supplement).expect("seal failed");

        delete_tpm_key(&vault_key_id)
            .expect("a key AgamemLock created under its own store name must be deleted");
        assert!(unseal_supplement(&vault_key_id, &blob).is_err());
        // Idempotent.
        delete_tpm_key(&vault_key_id).expect("a key already gone is Ok");
    }

    /// A bare-UUID RSA key — what another application's key looks like, and what
    /// a vault bound before store names existed still has — **survives**
    /// `delete_tpm_key`.
    ///
    /// SECURITY — this is F-08 on hardware, and the guarantee it pins is
    /// survival, which is what F-08 was ever about. What changed with store
    /// names is *how* survival is achieved, and the assertions below say so
    /// exactly rather than restating the old mechanism:
    ///
    /// * The old gate opened the key the header named and refused it with
    ///   `NotOwned`. This one never names it: `delete_tpm_key` looks for
    ///   `AgamemLock-<id>`, which is absent here, so it returns `Ok(())` having
    ///   touched nothing. The bare key is not opened, not read, not deleted.
    /// * So `Ok(())` is asserted **together with** the key still being in the
    ///   store and no store-named key ever having existed. Those three together
    ///   are a stronger statement than `Err(NotOwned)` was: the old one meant
    ///   "it was examined and spared", this one means "it was unreachable".
    /// * `NotOwned` itself is still asserted, at the layer that can still
    ///   produce it — the pure gate on the bare name. See
    ///   `a_legacy_bare_uuid_key_is_refused_and_never_swept` and
    ///   `delete_tpm_key`'s doc comment on where the refusal went.
    ///
    /// The key is created under the bare id deliberately: that is the name a
    /// forged header can reach for, and the one `delete_tpm_key` must not
    /// touch. It is also the legacy case, which this test therefore covers from
    /// the deletion side; `unseal_supplement_falls_back_to_a_legacy_bare_uuid_key`
    /// covers it from the opening side.
    #[cfg(target_os = "windows")]
    #[test]
    #[ignore = "requires real TPM hardware"]
    fn delete_tpm_key_leaves_a_key_it_did_not_name_alone() {
        use windows::core::{HSTRING, PCWSTR};
        use windows::Win32::Security::Cryptography::{
            NCryptCreatePersistedKey, NCryptDeleteKey, NCryptFinalizeKey, NCryptFreeObject,
            NCryptOpenStorageProvider, BCRYPT_RSA_ALGORITHM, CERT_KEY_SPEC,
            MS_PLATFORM_CRYPTO_PROVIDER, NCRYPT_FLAGS, NCRYPT_HANDLE, NCRYPT_KEY_HANDLE,
            NCRYPT_OVERWRITE_KEY_FLAG, NCRYPT_PROV_HANDLE,
        };

        let vault_key_id = uuid::Uuid::new_v4().to_string();
        // The bare id, with no `AgamemLock-` prefix: not a name this
        // application ever creates a key under.
        let name_w = HSTRING::from(vault_key_id.as_str());
        let mut prov = NCRYPT_PROV_HANDLE::default();
        unsafe { NCryptOpenStorageProvider(&raw mut prov, MS_PLATFORM_CRYPTO_PROVIDER, 0) }
            .expect("provider");
        let mut key = NCRYPT_KEY_HANDLE::default();
        unsafe {
            NCryptCreatePersistedKey(
                prov,
                &raw mut key,
                BCRYPT_RSA_ALGORITHM,
                PCWSTR(name_w.as_ptr()),
                CERT_KEY_SPEC(0),
                NCRYPT_FLAGS(NCRYPT_OVERWRITE_KEY_FLAG.0),
            )
        }
        .expect("create");
        unsafe { NCryptFinalizeKey(key, NCRYPT_FLAGS(0)) }.expect("finalize");
        unsafe {
            let _ = NCryptFreeObject(NCRYPT_HANDLE(key.0));
        }

        // The precondition: nothing exists under the name `delete_tpm_key`
        // would build, so whatever it does below cannot be about that key.
        assert!(
            matches!(
                open_persisted_key(prov, &store_name(&vault_key_id)),
                Err(TpmError::KeyNotFound)
            ),
            "the fixture must not have a store-named key, or this proves nothing"
        );
        // The pure gate still refuses the bare name — the layer `NotOwned`
        // still comes from.
        assert!(matches!(
            deletion_permitted(&vault_key_id),
            Err(TpmError::NotOwned)
        ));
        // And the call itself touches nothing: there is no key of AgamemLock's
        // to delete, which is `Ok(())` by the same idempotence that makes a
        // second delete of a real key succeed.
        assert!(
            delete_tpm_key(&vault_key_id).is_ok(),
            "a name AgamemLock never created a key under is simply absent"
        );
        let survivor =
            open_persisted_key(prov, &vault_key_id).expect("the unprefixed key must survive");

        // Clean up directly, outside the gate.
        unsafe {
            let _ = NCryptDeleteKey(survivor, 0);
            let _ = NCryptFreeObject(NCRYPT_HANDLE(prov.0));
        }
    }

    /// TRAP 3 — a vault bound before store names existed still unseals.
    ///
    /// Written without a real legacy vault, and it does not need one: what the
    /// fallback has to find is a bare-UUID key in the store holding a blob
    /// sealed under it, and that is exactly what this test builds with the same
    /// NCrypt calls `seal_supplement` used to make. The vault file around it
    /// contributes nothing — `unseal_supplement` takes the id and the blob and
    /// never sees a header.
    ///
    /// If this passes and `delete_tpm_key_leaves_a_key_it_did_not_name_alone` also
    /// passes, the legacy asymmetry is shown on hardware in both directions:
    /// such a key opens and is not deleted.
    #[cfg(target_os = "windows")]
    #[test]
    #[ignore = "requires real TPM hardware"]
    fn unseal_supplement_falls_back_to_a_legacy_bare_uuid_key() {
        use rand::RngCore;
        use windows::core::{HSTRING, PCWSTR};
        use windows::Win32::Security::Cryptography::{
            NCryptCreatePersistedKey, NCryptDeleteKey, NCryptEncrypt, NCryptFinalizeKey,
            NCryptFreeObject, NCryptOpenStorageProvider, NCryptSetProperty,
            BCRYPT_OAEP_PADDING_INFO, BCRYPT_RSA_ALGORITHM, BCRYPT_SHA256_ALGORITHM, CERT_KEY_SPEC,
            MS_PLATFORM_CRYPTO_PROVIDER, NCRYPT_FLAGS, NCRYPT_HANDLE, NCRYPT_KEY_HANDLE,
            NCRYPT_LENGTH_PROPERTY, NCRYPT_OVERWRITE_KEY_FLAG, NCRYPT_PAD_OAEP_FLAG,
            NCRYPT_PROV_HANDLE,
        };

        let mut supplement = [0u8; 32];
        rand::rngs::OsRng.fill_bytes(&mut supplement);
        let vault_key_id = uuid::Uuid::new_v4().to_string();

        // A key under the BARE id — what every build before this change
        // created, and what a vault bound then still names.
        let name_w = HSTRING::from(vault_key_id.as_str());
        let mut prov = NCRYPT_PROV_HANDLE::default();
        unsafe { NCryptOpenStorageProvider(&raw mut prov, MS_PLATFORM_CRYPTO_PROVIDER, 0) }
            .expect("provider");
        let mut key = NCRYPT_KEY_HANDLE::default();
        unsafe {
            NCryptCreatePersistedKey(
                prov,
                &raw mut key,
                BCRYPT_RSA_ALGORITHM,
                PCWSTR(name_w.as_ptr()),
                CERT_KEY_SPEC(0),
                NCRYPT_FLAGS(NCRYPT_OVERWRITE_KEY_FLAG.0),
            )
        }
        .expect("create");
        let key_size: u32 = 2048u32;
        unsafe {
            NCryptSetProperty(
                NCRYPT_HANDLE(key.0),
                NCRYPT_LENGTH_PROPERTY,
                std::slice::from_raw_parts(std::ptr::addr_of!(key_size).cast::<u8>(), 4),
                NCRYPT_FLAGS(0),
            )
        }
        .expect("length");
        unsafe { NCryptFinalizeKey(key, NCRYPT_FLAGS(0)) }.expect("finalize");

        // …and a blob sealed under it, the way the old seal did.
        let oaep_padding = BCRYPT_OAEP_PADDING_INFO {
            pszAlgId: PCWSTR(BCRYPT_SHA256_ALGORITHM.as_ptr()),
            pbLabel: std::ptr::null_mut(),
            cbLabel: 0,
        };
        let mut blob_len: u32 = 0;
        unsafe {
            NCryptEncrypt(
                key,
                Some(supplement.as_slice()),
                Some(std::ptr::addr_of!(oaep_padding).cast::<std::ffi::c_void>()),
                None,
                &raw mut blob_len,
                NCRYPT_PAD_OAEP_FLAG,
            )
        }
        .expect("encrypt size");
        let mut blob = vec![0u8; blob_len as usize];
        let mut written: u32 = 0;
        unsafe {
            NCryptEncrypt(
                key,
                Some(supplement.as_slice()),
                Some(std::ptr::addr_of!(oaep_padding).cast::<std::ffi::c_void>()),
                Some(blob.as_mut_slice()),
                &raw mut written,
                NCRYPT_PAD_OAEP_FLAG,
            )
        }
        .expect("encrypt");
        blob.truncate(written as usize);
        unsafe {
            let _ = NCryptFreeObject(NCRYPT_HANDLE(key.0));
        }

        // No key exists under the store name, so this can only have come back
        // through the legacy fallback.
        assert!(
            matches!(
                open_persisted_key(prov, &store_name(&vault_key_id)),
                Err(TpmError::KeyNotFound)
            ),
            "the fixture must not have a store-named key, or the fallback is untested"
        );
        let unsealed =
            unseal_supplement(&vault_key_id, &blob).expect("a legacy key must still unseal");
        assert_eq!(
            unsealed, supplement,
            "the fallback opened something, but not the right key"
        );

        // …and deletion still leaves it alone, so the asymmetry holds on
        // hardware and not only in the predicate. `Ok(())` because there is no
        // store-named key to delete — see
        // `delete_tpm_key_leaves_a_key_it_did_not_name_alone`.
        assert!(delete_tpm_key(&vault_key_id).is_ok());

        // Clean up directly, outside the gate.
        let survivor = open_persisted_key(prov, &vault_key_id).expect("the legacy key survives");
        unsafe {
            let _ = NCryptDeleteKey(survivor, 0);
            let _ = NCryptFreeObject(NCRYPT_HANDLE(prov.0));
        }
        supplement.fill(0);
    }

    /// The enumeration's namespace contract, on hardware: what it returns are
    /// **vault key ids**, bare UUIDs, directly comparable with a keep-set.
    ///
    /// This is the hardware half of TRAP 1. A build that returned store names
    /// would fail here on the first `AgamemLock-`-prefixed key in the store,
    /// before a sweep ever got the chance to delete a live vault's key.
    #[test]
    #[ignore = "requires real TPM hardware"]
    fn list_agamemlock_tpm_keys_only_returns_uuid_keys() {
        let keys = list_agamemlock_tpm_keys();
        for key in &keys {
            assert!(
                is_uuid_key_name(key),
                "Listed key '{key}' is not a bare vault key id"
            );
            assert!(
                !key.starts_with(STORE_NAME_PREFIX),
                "Listed key '{key}' is a store name: the sweep would not match the keep-set"
            );
        }
    }

    // ── The keep-set ──────────────────────────────────────────────────────────

    /// An incomplete survey protects every key, so nothing can be swept.
    ///
    /// SECURITY: this is the fail-closed rule, and it is asserted twice over —
    /// once on the guard in [`cleanup_orphan_tpm_keys`], and once on
    /// [`KeepSet::protects`], which is what the deletion loop consults. Either
    /// one alone would keep the keys; requiring both means removing the guard
    /// by mistake still cannot delete anything.
    #[test]
    fn an_incomplete_survey_sweeps_nothing() {
        let keep = KeepSet::Incomplete("the directory could not be listed".to_string());

        for name in [
            "12345678-1234-1234-1234-123456789abc",
            "ffffffff-ffff-ffff-ffff-ffffffffffff",
            "",
        ] {
            assert!(
                keep.protects(name),
                "an incomplete survey must protect every key, including {name:?}"
            );
        }

        let (deleted, errors) = cleanup_orphan_tpm_keys(&keep);
        assert_eq!(deleted, 0, "nothing may be deleted on an incomplete survey");
        assert_eq!(errors.len(), 1, "the skip is reported, not silent");
        assert!(errors[0].contains("skipped"), "{:?}", errors[0]);
    }

    /// TRAP 1 in the FFI half: the sweep asks the keep-set about a **vault key
    /// id** and derives the store name only to open the key.
    ///
    /// Read off the source because `sweep_unreferenced_keys` is Windows-only
    /// NCrypt code. An edit that handed `protects` a store name — the obvious
    /// "simplification" once both halves of the loop need the prefixed name —
    /// would compile, would match nothing, and would delete the live key of
    /// every TPM-bound vault on the machine.
    #[test]
    fn the_sweep_asks_the_keep_set_in_the_keep_sets_namespace() {
        let code = production_half(include_str!("tpm.rs"));
        let start = code
            .iter()
            .position(|l| {
                *l == "fn sweep_unreferenced_keys(keep: &KeepSet) -> (usize, Vec<String>) {"
            })
            .expect("the Windows sweep_unreferenced_keys must exist");
        let len = code[start..]
            .iter()
            .position(|l| *l == "}")
            .expect("sweep_unreferenced_keys must end");
        let body = &code[start..start + len];

        let find = |needle: &str| {
            body.iter()
                .position(|l| l.contains(needle) && !l.trim_start().starts_with("//"))
                .unwrap_or_else(|| panic!("sweep_unreferenced_keys no longer contains {needle:?}"))
        };
        let protects = find("keep.protects(&vault_key_id)");
        let open = find("open_persisted_key(prov, &store_name(&vault_key_id))");
        assert!(
            protects < open,
            "the keep-set must have its say before a store name is derived"
        );
        assert!(
            !body.iter().any(|l| l.contains("keep.protects(&store_name")),
            "the keep-set is in the vault-key-id namespace; a store name matches nothing"
        );
    }

    /// A complete survey protects exactly the names it found, and nothing else.
    #[test]
    fn a_complete_survey_protects_only_what_it_found() {
        let referenced = "12345678-1234-1234-1234-123456789abc";
        let keep = KeepSet::Surveyed([referenced.to_string()].into_iter().collect());

        assert!(keep.protects(referenced));
        assert!(!keep.protects("ffffffff-ffff-ffff-ffff-ffffffffffff"));

        // An empty survey — a directory holding one unbound vault and nothing
        // else — protects nothing, which is what lets the sweep do its job.
        let empty = KeepSet::Surveyed(std::collections::BTreeSet::new());
        assert!(!empty.protects(referenced));
    }

    /// No `TpmError` detail string carries the vault's TPM key name.
    ///
    /// SECURITY: these details reach two places that are not screen-capture
    /// protected — the dialog line a user may be screen-sharing, and stderr.
    /// The key name is a per-vault identifier: it is the one field of the
    /// header that names *this* vault's key in the machine's key store, and it
    /// has no business travelling with an error message. A provider status
    /// code is fine; an identifier is not.
    ///
    /// Read off the source because the strings are built inside
    /// `#[cfg(target_os = "windows")]` FFI blocks that a test on any other
    /// platform cannot reach. What is checked is the only way one could get in:
    /// a `format!` inside a `TpmError` constructor that interpolates the name.
    #[test]
    fn no_tpm_error_detail_carries_the_key_name() {
        let source = include_str!("tpm.rs");
        let code = production_half(source);

        for (i, line) in code.iter().enumerate() {
            let trimmed = line.trim_start();
            if trimmed.starts_with("//") || trimmed.starts_with("///") {
                continue;
            }
            if !line.contains("TpmError::") {
                continue;
            }
            // The constructor and its `format!` are on the same line in every
            // case here; the interpolation may trail onto the next, so the
            // following line is checked too.
            let next = code.get(i + 1).copied().unwrap_or("");
            for candidate in [*line, next] {
                // Every spelling the name goes by in this module: the vault key
                // id, the store name built from it, and the historical
                // parameter name a future edit might reintroduce.
                for identifier in ["{key_name", "{vault_key_id", "{name", "{store_name"] {
                    assert!(
                        !candidate.contains(identifier),
                        "line {} builds a TpmError carrying the key name: {}",
                        i + 1,
                        candidate.trim()
                    );
                }
            }
        }
    }

    /// The two places `cleanup_orphan_tpm_keys` is called from, and why there is
    /// no third.
    ///
    /// There is deliberately **no** "Clean up orphan TPM keys" button: it asked
    /// the user to understand a failure mode of the platform key store, and it
    /// did the same sweep these two paths now do for them. The
    /// `SettingsAction::CleanupOrphanTpmKeys` variant and its handler arm are
    /// gone with it.
    ///
    /// * **Enable** — `vault::storage::enable_tpm_on_vault` sweeps with `""`
    ///   *before* creating the new key. The password is verified and the vault
    ///   is not bound yet, so every AgamemLock key in the store is an orphan: a
    ///   leftover from a failed enable, or from a vault replaced from a backup
    ///   while bound. Sweeping after would delete the key just created.
    /// * **Disable** — `jobs::disable_tpm` sweeps *after* `delete_tpm_key` and
    ///   only after the rewritten vault is safely on disk. The live vault is
    ///   unbound at that point, so every key the keep-set does not name is an
    ///   orphan. Sweeping before the write would strand a vault that still
    ///   needs its key if the write then failed.
    ///
    ///   That arm used to be inline in `ui::main_window`; it moved to `jobs`
    ///   when the three derivations a TPM toggle performs were collapsed into
    ///   one background operation. **The order is what this test pins, and the
    ///   order did not change** — only which file and which thread it runs on.
    ///
    /// Checked against the source rather than described in prose alone: a call
    /// that moved to the wrong side of the key creation would still compile, and
    /// would quietly delete the key it had just made.
    #[test]
    fn the_enable_flow_sweeps_orphans_before_creating_the_new_key() {
        let source = include_str!("../vault/storage.rs");
        let body = source
            .split_once("pub fn enable_tpm_on_vault")
            .expect("enable_tpm_on_vault must exist")
            .1;
        let sweep = body
            .find("cleanup_orphan_tpm_keys")
            .expect("the enable flow must sweep orphans");
        let create = body
            .find("let key_name = crate::crypto::random::random_uuid_v4()")
            .expect("the enable flow must create a key");
        assert!(
            sweep < create,
            "the sweep runs after the key is created, so it deletes it"
        );
    }

    /// …and the disable flow sweeps after deleting the active key.
    #[test]
    fn the_disable_flow_sweeps_orphans_after_deleting_the_active_key() {
        let source = include_str!("../jobs.rs");
        let delete = source
            .find("delete_tpm_key(&tpm_key_name)")
            .expect("the disable flow must delete the bound key");
        let sweep = source[delete..]
            .find("cleanup_orphan_tpm_keys")
            .expect("the disable flow must sweep orphans afterwards");
        assert!(sweep > 0);

        // …and the write comes before both, or a failed write would leave a
        // bound vault whose key had already been destroyed.
        // Read inside `disable_tpm` itself: since `OPT-01` every rewrite writes
        // `&rewrite.bytes`, so a search of the whole file would find the
        // password change's write and pass on it.
        let disable = source
            .find("fn disable_tpm(")
            .expect("the disable flow must exist");
        let write = disable
            + source[disable..]
                .find(
                    "storage::write_vault_bytes(&rewrite.bytes).map_err(UnlockFailure::Internal)?;",
                )
                .expect("the disable flow must write the unbound vault");
        assert!(
            write < delete,
            "the key is deleted before the rewritten vault is on disk"
        );
    }

    /// The Settings dialog offers no orphan-cleanup button, and `SettingsAction`
    /// carries no variant for one.
    #[test]
    fn there_is_no_orphan_cleanup_button() {
        let dialogs = include_str!("../ui/dialogs.rs");
        assert!(!dialogs.contains("CleanupOrphanTpmKeys"));
        // The only mention left is the comment recording why it went.
        assert!(!dialogs.contains(r#"button(RichText::new("Clean up orphan"#));
    }

    #[test]
    #[ignore = "requires real TPM hardware"]
    fn cleanup_orphan_tpm_keys_skips_active_key() {
        use rand::RngCore;
        let mut supplement = [0u8; 32];
        rand::rngs::OsRng.fill_bytes(&mut supplement);
        let vault_key_id = uuid::Uuid::new_v4().to_string();

        let blob = seal_supplement(&vault_key_id, &supplement).expect("seal failed");

        // A key the keep-set protects must survive cleanup. The keep-set is
        // built from the vault key id, which is the namespace the enumeration
        // reports in — TRAP 1, on hardware: a mismatch here deletes the key the
        // line below then expects to unseal with.
        let keep = KeepSet::Surveyed([vault_key_id.clone()].into_iter().collect());
        let (_deleted, errors) = cleanup_orphan_tpm_keys(&keep);
        assert!(errors.is_empty(), "cleanup errors: {errors:?}");
        let unsealed = unseal_supplement(&vault_key_id, &blob).expect("active key should survive");
        assert_eq!(unsealed, supplement);

        // An empty keep-set — our key is now an orphan and should be deleted.
        let _ = cleanup_orphan_tpm_keys(&KeepSet::Surveyed(std::collections::BTreeSet::new()));
        assert!(matches!(
            unseal_supplement(&vault_key_id, &blob),
            Err(TpmError::KeyNotFound | TpmError::UnsealFailed(_))
        ));
    }
}
