//! Memory locking for key material — Windows only.
//!
//! Wraps `VirtualLock` / `VirtualUnlock` so the 32-byte Argon2id-derived key
//! is never written to the pagefile while it is in use.
//!
//! Scope: the key buffer only. Decrypted note content in RAM during an editing
//! session is deliberately not locked — `VirtualLock` has a per-process working
//! set limit and locking large buffers can fail.
//!
//! Failures are non-fatal and never surfaced to the user: security is reduced,
//! functionality is unchanged.
//!
//! **A locked buffer is also a registered secret** (`PRIV-01`). Every buffer
//! this module locks is key material, so [`lock_memory`] also registers it with
//! `security::crash_guard` — zeroed by the panic wipe, and left out of a Windows
//! Error Reporting dump — and [`unlock_memory`] takes it off again. That makes
//! the crash protection follow the page lock exactly, with no second list of
//! key types to keep in step: `DerivedKey` and `RecoveryCode` lock in their
//! constructor and unlock in their `Drop`, after the wipe and before the free.
//! The registration is attempted on every platform (the panic wipe is not
//! Windows-specific) and is as best-effort as the lock.

/// Locks `len` bytes at `ptr` into physical memory, preventing swap to disk,
/// and registers them with the crash guard.
///
/// The lock is a no-op on non-Windows targets. Failures are logged at debug
/// level only.
///
/// **The caller must call [`unlock_memory`] before the memory is freed**: the
/// crash wipe writes to every registered region, so a region left registered
/// past its free would be written after it.
pub fn lock_memory(ptr: *const u8, len: usize) {
    crate::security::crash_guard::register_secret(ptr, len);
    #[cfg(target_os = "windows")]
    {
        if len == 0 {
            return;
        }
        #[allow(unsafe_code)]
        // SAFETY: `ptr`/`len` describe a live allocation owned by the caller for
        // the duration of the lock. VirtualLock only pins the pages; it neither
        // reads nor writes the buffer, and reports failure via its return value.
        let ok = unsafe { winapi::um::memoryapi::VirtualLock(ptr as *mut _, len) } != 0;
        if !ok {
            eprintln!("[debug] VirtualLock failed: continuing without memory lock");
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (ptr, len);
    }
}

/// Releases a lock previously taken by [`lock_memory`], and the crash guard's
/// registration with it.
///
/// The unlock is a no-op on non-Windows targets. Failures are silent — the
/// pages simply become pageable again when the allocation is dropped.
pub fn unlock_memory(ptr: *const u8, len: usize) {
    crate::security::crash_guard::forget_secret(ptr);
    #[cfg(target_os = "windows")]
    {
        if len == 0 {
            return;
        }
        #[allow(unsafe_code)]
        // SAFETY: same contract as `lock_memory` — the caller guarantees the
        // allocation is still live, and VirtualUnlock does not touch its bytes.
        unsafe {
            winapi::um::memoryapi::VirtualUnlock(ptr as *mut _, len);
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (ptr, len);
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    /// `PRIV-01`: what is locked is registered with the crash guard for
    /// exactly as long as it is locked.
    #[test]
    fn a_locked_buffer_is_a_registered_secret_until_unlocked() {
        let buf = Box::new([0x5Au8; 32]);
        lock_memory(buf.as_ptr(), buf.len());
        assert!(crate::security::crash_guard::is_registered(buf.as_ptr()));
        unlock_memory(buf.as_ptr(), buf.len());
        assert!(!crate::security::crash_guard::is_registered(buf.as_ptr()));
    }

    #[test]
    fn lock_unlock_roundtrip_does_not_panic() {
        let buf = [0u8; 32];
        lock_memory(buf.as_ptr(), buf.len());
        unlock_memory(buf.as_ptr(), buf.len());
    }

    #[test]
    fn zero_length_is_ignored() {
        let buf = [0u8; 32];
        lock_memory(buf.as_ptr(), 0);
        unlock_memory(buf.as_ptr(), 0);
    }

    #[test]
    fn locking_a_large_buffer_never_panics() {
        // VirtualLock is expected to fail for buffers over the working-set
        // limit; the failure must stay silent and non-fatal.
        let buf = vec![0u8; 1 << 20];
        lock_memory(buf.as_ptr(), buf.len());
        unlock_memory(buf.as_ptr(), buf.len());
    }
}
