//! The one Windows API call the vault path depends on.
//!
//! Screen-capture protection (`SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE)`)
//! is handled separately by `security::screenshot`, not by this module.

/// The current process's package family name, or `None` when it is not running
/// inside a package.
///
/// `GetCurrentPackageFamilyName` answers `APPMODEL_ERROR_NO_PACKAGE` for an
/// ordinary desktop process. That is the "unpackaged" signal rather than a
/// failure to report, and every other error is treated the same way: falling
/// back to `%APPDATA%` is always safe, whereas guessing a package path is not.
///
/// Called once, at startup, through [`super::vault_dir`].
///
/// The FFI needs `unsafe`, which the crate root denies; the allow is scoped to
/// this function, matching how `security::tpm` and `security::single_instance`
/// already reach the Win32 API. Both calls pass a length the callee owns and a
/// buffer this function allocated at exactly that length, so neither can write
/// out of bounds.
#[allow(unsafe_code)]
pub fn package_family_name() -> Option<String> {
    use windows::core::PWSTR;
    use windows::Win32::Foundation::ERROR_INSUFFICIENT_BUFFER;
    use windows::Win32::Storage::Packaging::Appx::GetCurrentPackageFamilyName;

    // Ask for the length first. An unpackaged process fails here with
    // APPMODEL_ERROR_NO_PACKAGE and never reaches the second call.
    let mut len: u32 = 0;
    let probe = unsafe { GetCurrentPackageFamilyName(&raw mut len, PWSTR::null()) };
    if probe != ERROR_INSUFFICIENT_BUFFER || len == 0 {
        return None;
    }

    // `len` counts UTF-16 code units including the terminating NUL.
    let mut buffer = vec![0u16; len as usize];
    let filled = unsafe { GetCurrentPackageFamilyName(&raw mut len, PWSTR(buffer.as_mut_ptr())) };
    if filled.is_err() {
        return None;
    }

    let end = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
    let name = String::from_utf16(&buffer[..end]).ok()?;
    if name.is_empty() {
        None
    } else {
        Some(name)
    }
}

// ── Machine-local storage: the registry, and DPAPI over what goes in it ───────
//
// The *why* — what this stores, where, and what protects it — is in
// `platform::machine_store`. What is here is only the Win32 half of it, kept
// here because that is where this crate puts Windows APIs.
//
// FFI OUT-PARAMETERS ARE `&raw mut`, NOT `&mut`, for the reason
// `security::tpm`'s module docs set out at length: `&mut local` asserts
// uniqueness over the local for as long as the callee holds the pointer, and
// nothing about a C API's use of an out-parameter is bound by that assertion.
// `clippy::borrow_as_ptr` says the same thing and says it as an error here.

/// `dwFlags` for `CryptProtectData` / `CryptUnprotectData`: never put a dialog
/// on screen.
///
/// Not in the generated bindings, so it is written out. DPAPI at current-user
/// scope with no prompt structure would not prompt anyway; the flag makes that
/// a refusal rather than a possibility, because a modal Windows dialog raised
/// from inside a failed-password charge would be a way to stall the UI thread.
const CRYPTPROTECT_UI_FORBIDDEN: u32 = 0x1;

/// Turns a Rust `&str` into the NUL-terminated UTF-16 a `PCWSTR` wants.
///
/// The buffer is returned and must outlive the call that borrows it — every
/// caller below binds it to a local for exactly that reason.
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// DPAPI-protects `plaintext` at current-user scope.
///
/// # Errors
/// Returns a message when `CryptProtectData` fails. It never names the data.
#[allow(unsafe_code)]
fn protect(plaintext: &[u8]) -> Result<Vec<u8>, String> {
    use windows::Win32::Foundation::{LocalFree, HLOCAL};
    use windows::Win32::Security::Cryptography::{CryptProtectData, CRYPT_INTEGER_BLOB};

    // `pbData` is `*mut u8` in the binding although the input is read-only, so
    // the cast is unavoidable. `CryptProtectData` does not write through it.
    let input = CRYPT_INTEGER_BLOB {
        cbData: u32::try_from(plaintext.len()).map_err(|_| "payload too large".to_string())?,
        pbData: plaintext.as_ptr().cast_mut(),
    };
    let mut output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };

    unsafe {
        CryptProtectData(
            &raw const input,
            None,
            None,
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &raw mut output,
        )
    }
    .map_err(|e| format!("DPAPI protect failed: {e}"))?;

    // The callee allocated `pbData` with `LocalAlloc`; it is this side's to
    // copy out of and then free, on every path including an early return.
    let protected = if output.pbData.is_null() {
        Vec::new()
    } else {
        unsafe { std::slice::from_raw_parts(output.pbData, output.cbData as usize) }.to_vec()
    };
    if !output.pbData.is_null() {
        unsafe { LocalFree(HLOCAL(output.pbData.cast())) };
    }

    if protected.is_empty() {
        return Err("DPAPI protect returned nothing".to_string());
    }
    Ok(protected)
}

/// DPAPI-unprotects `blob` at current-user scope.
///
/// # Errors
/// Returns a message when `CryptUnprotectData` fails — which is what a blob
/// belonging to another account, another machine, or a damaged one all look
/// like, and the caller does not need them told apart.
#[allow(unsafe_code)]
fn unprotect(blob: &[u8]) -> Result<zeroize::Zeroizing<Vec<u8>>, String> {
    use windows::Win32::Foundation::{LocalFree, HLOCAL};
    use windows::Win32::Security::Cryptography::{CryptUnprotectData, CRYPT_INTEGER_BLOB};

    let input = CRYPT_INTEGER_BLOB {
        cbData: u32::try_from(blob.len()).map_err(|_| "stored blob too large".to_string())?,
        pbData: blob.as_ptr().cast_mut(),
    };
    let mut output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };

    unsafe {
        CryptUnprotectData(
            &raw const input,
            None,
            None,
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &raw mut output,
        )
    }
    .map_err(|e| format!("DPAPI unprotect failed: {e}"))?;

    // SECURITY: the plaintext is copied into a `Zeroizing` and the buffer
    // Windows allocated is overwritten before it is freed. `LocalFree` returns
    // memory to the heap as it stands, so a plaintext left in it is a plaintext
    // left in the process.
    let plaintext = if output.pbData.is_null() {
        zeroize::Zeroizing::new(Vec::new())
    } else {
        let len = output.cbData as usize;
        let copy = zeroize::Zeroizing::new(
            unsafe { std::slice::from_raw_parts(output.pbData, len) }.to_vec(),
        );
        unsafe { std::ptr::write_bytes(output.pbData, 0, len) };
        copy
    };
    if !output.pbData.is_null() {
        unsafe { LocalFree(HLOCAL(output.pbData.cast())) };
    }
    Ok(plaintext)
}

/// Reads the raw `REG_BINARY` value `name` under `HKCU\{subkey}`.
///
/// Split out of [`read_protected_value`] rather than inlined into it: the
/// self-test in `platform::machine_store` needs to see what the registry
/// actually holds in order to prove DPAPI is doing something, and a second
/// hand-written reader is a second thing that can disagree with this one.
///
/// `Ok(None)` is "no such value", which is not an error anywhere this is used.
///
/// # Errors
/// Returns a message when the value exists and cannot be read.
#[allow(unsafe_code)]
pub fn read_raw_value(subkey: &str, name: &str) -> Result<Option<Vec<u8>>, String> {
    use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_BINARY};

    let subkey_w = wide(subkey);
    let name_w = wide(name);

    // Ask for the size first, then read into a buffer of exactly that size.
    let mut len: u32 = 0;
    let probe = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            windows::core::PCWSTR(subkey_w.as_ptr()),
            windows::core::PCWSTR(name_w.as_ptr()),
            RRF_RT_REG_BINARY,
            None,
            None,
            Some(&raw mut len),
        )
    };
    if probe == ERROR_FILE_NOT_FOUND {
        return Ok(None);
    }
    if probe != ERROR_SUCCESS {
        return Err(format!("registry read failed: {:#x}", probe.0));
    }
    if len == 0 {
        // A zero-length value is not a blob this module wrote. Reporting it as
        // absent would hand back a free reset, so it is reported as present and
        // empty and the caller reads it as damage.
        return Ok(Some(Vec::new()));
    }

    let mut buffer = vec![0u8; len as usize];
    let read = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            windows::core::PCWSTR(subkey_w.as_ptr()),
            windows::core::PCWSTR(name_w.as_ptr()),
            RRF_RT_REG_BINARY,
            None,
            Some(buffer.as_mut_ptr().cast()),
            Some(&raw mut len),
        )
    };
    if read == ERROR_FILE_NOT_FOUND {
        // Deleted between the two calls. Nothing is there now.
        return Ok(None);
    }
    if read != ERROR_SUCCESS {
        return Err(format!("registry read failed: {:#x}", read.0));
    }
    buffer.truncate(len as usize);
    Ok(Some(buffer))
}

/// Reads and DPAPI-unprotects the value `name` under `HKCU\{subkey}`.
pub fn read_protected_value(subkey: &str, name: &str) -> super::machine_store::Read {
    use super::machine_store::Read;

    let blob = match read_raw_value(subkey, name) {
        Ok(Some(blob)) => blob,
        Ok(None) => return Read::Absent,
        Err(e) => return Read::Unreadable(e),
    };
    if blob.is_empty() {
        return Read::Unreadable("the stored value is empty".to_string());
    }
    match unprotect(&blob) {
        Ok(plaintext) => Read::Present(plaintext),
        Err(e) => Read::Unreadable(e),
    }
}

/// Writes `bytes` as the `REG_BINARY` value `name` under `HKCU\{subkey}`,
/// creating the subkey if it is not there.
///
/// Split out of [`write_protected_value`] for the reason [`read_raw_value`] is
/// split out of [`read_protected_value`], and used by the same self-test to put
/// bytes DPAPI never produced where a protected blob is expected.
///
/// # Errors
/// Returns a message if the key cannot be created or the value cannot be
/// written.
#[allow(unsafe_code)]
pub fn write_raw_value(subkey: &str, name: &str, bytes: &[u8]) -> Result<(), String> {
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE,
        REG_BINARY, REG_OPTION_NON_VOLATILE,
    };

    let subkey_w = wide(subkey);
    let name_w = wide(name);

    let mut key = HKEY::default();
    let created = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            windows::core::PCWSTR(subkey_w.as_ptr()),
            0,
            windows::core::PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            None,
            &raw mut key,
            None,
        )
    };
    if created != ERROR_SUCCESS {
        return Err(format!("cannot open the registry key: {:#x}", created.0));
    }

    let set = unsafe {
        RegSetValueExW(
            key,
            windows::core::PCWSTR(name_w.as_ptr()),
            0,
            REG_BINARY,
            Some(bytes),
        )
    };
    // Nothing to do about a handle that will not close, and the value written
    // is what the caller asked about.
    let _ = unsafe { RegCloseKey(key) };

    if set == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(format!("cannot write the registry value: {:#x}", set.0))
    }
}

/// DPAPI-protects `plaintext` and writes it as the value `name` under
/// `HKCU\{subkey}`.
///
/// # Errors
/// Returns a message if the protect or the write fails.
pub fn write_protected_value(subkey: &str, name: &str, plaintext: &[u8]) -> Result<(), String> {
    let protected = protect(plaintext)?;
    write_raw_value(subkey, name, &protected)
}

/// Deletes the value `name` under `HKCU\{subkey}`.
///
/// A value that is not there — or a subkey that is not there — is already
/// deleted, and that is `Ok`.
///
/// # Errors
/// Returns a message when the value exists and will not delete.
#[allow(unsafe_code)]
pub fn remove_value(subkey: &str, name: &str) -> Result<(), String> {
    use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND, ERROR_SUCCESS};
    use windows::Win32::System::Registry::{RegDeleteKeyValueW, HKEY_CURRENT_USER};

    let subkey_w = wide(subkey);
    let name_w = wide(name);
    let deleted = unsafe {
        RegDeleteKeyValueW(
            HKEY_CURRENT_USER,
            windows::core::PCWSTR(subkey_w.as_ptr()),
            windows::core::PCWSTR(name_w.as_ptr()),
        )
    };
    if deleted == ERROR_SUCCESS
        || deleted == ERROR_FILE_NOT_FOUND
        || deleted == ERROR_PATH_NOT_FOUND
    {
        Ok(())
    } else {
        Err(format!(
            "cannot delete the registry value: {:#x}",
            deleted.0
        ))
    }
}

/// Deletes every value under `HKCU\{subkey}`, then the now-empty subkey.
///
/// Each value is deleted on its own and a failure is counted rather than
/// returned, because the one caller is the panic wipe: one value that will not
/// go must not spare the rest.
///
/// The names are enumerated into a list **before** any deletion. Deleting while
/// enumerating renumbers the indices `RegEnumValueW` hands out, which silently
/// skips entries — and a sweep that skips is a sweep that leaves residue.
#[allow(unsafe_code)]
pub fn remove_every_value(subkey: &str) -> super::machine_store::Removal {
    use super::machine_store::Removal;
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegDeleteKeyExW, RegEnumValueW, RegOpenKeyExW, HKEY, HKEY_CURRENT_USER,
        KEY_READ, KEY_SET_VALUE,
    };

    let mut removal = Removal::default();
    let subkey_w = wide(subkey);

    let mut key = HKEY::default();
    let opened = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            windows::core::PCWSTR(subkey_w.as_ptr()),
            0,
            windows::Win32::System::Registry::REG_SAM_FLAGS(KEY_READ.0 | KEY_SET_VALUE.0),
            &raw mut key,
        )
    };
    if opened != ERROR_SUCCESS {
        // No such key is nothing to remove, which is the answer the wipe wants.
        return removal;
    }

    // 16 383 is the documented maximum length of a registry value name, plus
    // the terminating NUL.
    let mut names: Vec<String> = Vec::new();
    let mut index: u32 = 0;
    loop {
        let mut buffer = vec![0u16; 16_384];
        let mut len: u32 = u32::try_from(buffer.len()).unwrap_or(16_384);
        let step = unsafe {
            RegEnumValueW(
                key,
                index,
                windows::core::PWSTR(buffer.as_mut_ptr()),
                &raw mut len,
                None,
                None,
                None,
                None,
            )
        };
        if step != ERROR_SUCCESS {
            break;
        }
        let end = usize::try_from(len).unwrap_or(0).min(buffer.len());
        if let Ok(name) = String::from_utf16(&buffer[..end]) {
            names.push(name);
        } else {
            // A name this side cannot spell cannot be deleted by name either.
            removal.failed += 1;
        }
        index += 1;
    }
    // Nothing to do about a handle that will not close, and the value written
    // is what the caller asked about.
    let _ = unsafe { RegCloseKey(key) };

    for name in names {
        if remove_value(subkey, &name).is_ok() {
            removal.removed += 1;
        } else {
            removal.failed += 1;
        }
    }

    // The container itself, once it is empty. Best-effort and deliberately not
    // counted: an empty key is not residue about any vault, and a key that
    // will not go while every value in it did has cost the wipe nothing.
    if removal.failed == 0 {
        let _ = unsafe {
            RegDeleteKeyExW(
                HKEY_CURRENT_USER,
                windows::core::PCWSTR(subkey_w.as_ptr()),
                0,
                0,
            )
        };
    }

    removal
}

/// `MachineGuid` from `HKLM\SOFTWARE\Microsoft\Cryptography`, or `None`.
///
/// Windows writes this once at install time and does not change it, which is
/// exactly the stability the attempt counter's HMAC key needs — see
/// [`super::machine_store::machine_id`] for what it is and is not for.
///
/// `RRF_SUBKEY_WOW6464KEY` is load-bearing: without it a 32-bit build on 64-bit
/// Windows is redirected into `Wow6432Node`, where the value is absent or
/// different, and the same machine would key its entries two ways depending on
/// which build wrote them.
#[allow(unsafe_code)]
pub fn machine_guid() -> Option<String> {
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{
        RegGetValueW, HKEY_LOCAL_MACHINE, REG_ROUTINE_FLAGS, RRF_RT_REG_SZ, RRF_SUBKEY_WOW6464KEY,
    };

    let subkey_w = wide(r"SOFTWARE\Microsoft\Cryptography");
    let name_w = wide("MachineGuid");
    let flags = REG_ROUTINE_FLAGS(RRF_RT_REG_SZ.0 | RRF_SUBKEY_WOW6464KEY.0);

    let mut len: u32 = 0;
    let probe = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            windows::core::PCWSTR(subkey_w.as_ptr()),
            windows::core::PCWSTR(name_w.as_ptr()),
            flags,
            None,
            None,
            Some(&raw mut len),
        )
    };
    if probe != ERROR_SUCCESS || len == 0 {
        return None;
    }

    // `len` is a byte count; the value is UTF-16, so round up to whole units.
    let mut buffer = vec![0u16; (len as usize).div_ceil(2)];
    let read = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            windows::core::PCWSTR(subkey_w.as_ptr()),
            windows::core::PCWSTR(name_w.as_ptr()),
            flags,
            None,
            Some(buffer.as_mut_ptr().cast()),
            Some(&raw mut len),
        )
    };
    if read != ERROR_SUCCESS {
        return None;
    }

    let end = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
    let guid = String::from_utf16(&buffer[..end]).ok()?;
    if guid.is_empty() {
        None
    } else {
        Some(guid)
    }
}
