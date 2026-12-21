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

/// The page size every region is rounded to. Windows uses 4 KiB pages on both
/// architectures this program ships for (x86-64 and ARM64).
const PAGE: usize = 4096;

/// The regions whose pages this process holds locked, as `(address, length)`.
///
/// `SEC-02`: Windows keeps **no lock count** for a page. `VirtualLock` and
/// `VirtualUnlock` both act on every page a range touches, and one
/// `VirtualUnlock` undoes any number of locks. A key here is 32 bytes on the
/// ordinary heap, so two of them can share a page, and dropping the short-lived
/// one (every save of a TPM-bound vault makes and drops such a key) then
/// unlocked the page the session key was still on. So the count is kept here: a
/// page is unlocked only when no other live region touches it.
struct LockedRegions(Vec<(usize, usize)>);

impl LockedRegions {
    /// The pages `len` bytes at `addr` touch, by page number.
    fn pages(addr: usize, len: usize) -> std::ops::RangeInclusive<usize> {
        addr / PAGE..=(addr + (len - 1)) / PAGE
    }

    /// Takes the region at `addr` off the list and returns the addresses of the
    /// pages nothing else on it touches: the ones to unlock. Empty for a region
    /// that is not on the list, which is one whose lock was refused.
    fn release(&mut self, addr: usize, len: usize) -> Vec<usize> {
        let Some(at) = self.0.iter().position(|r| *r == (addr, len)) else {
            return Vec::new();
        };
        self.0.swap_remove(at);
        Self::pages(addr, len)
            .filter(|page| {
                !self
                    .0
                    .iter()
                    .any(|(a, l)| Self::pages(*a, *l).contains(page))
            })
            .map(|page| page * PAGE)
            .collect()
    }
}

/// Held across the system call as well as the list: a lock taken between
/// another thread's "nobody else is on this page" and its `VirtualUnlock` would
/// otherwise be undone by it.
static LOCKED: std::sync::Mutex<LockedRegions> = std::sync::Mutex::new(LockedRegions(Vec::new()));

fn locked_regions() -> std::sync::MutexGuard<'static, LockedRegions> {
    LOCKED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Locks `len` bytes at `ptr` into physical memory, preventing swap to disk,
/// and registers them with the crash guard.
///
/// The lock is a no-op on non-Windows targets. Failures are logged at debug
/// level only.
///
/// **The caller must call [`unlock_memory`] with the same `len` before the
/// memory is freed**: the crash wipe writes to every registered region, so a
/// region left registered past its free would be written after it.
pub fn lock_memory(ptr: *const u8, len: usize) {
    crate::security::crash_guard::register_secret(ptr, len);
    if len == 0 {
        return;
    }
    let mut regions = locked_regions();
    if lock_pages(ptr, len) {
        regions.0.push((ptr as usize, len));
    } else {
        eprintln!("[debug] VirtualLock failed: continuing without memory lock");
    }
}

/// Releases a lock previously taken by [`lock_memory`], and the crash guard's
/// registration with it.
///
/// A page another locked buffer is still on stays locked (`SEC-02`). The
/// unlock is a no-op on non-Windows targets. Failures are silent — the pages
/// simply become pageable again when the allocation is dropped.
pub fn unlock_memory(ptr: *const u8, len: usize) {
    crate::security::crash_guard::forget_secret(ptr);
    let mut regions = locked_regions();
    for page in regions.release(ptr as usize, len) {
        unlock_page(page);
    }
}

/// Locks the pages the region touches; `false` when Windows refuses.
#[cfg(target_os = "windows")]
fn lock_pages(ptr: *const u8, len: usize) -> bool {
    #[allow(unsafe_code)]
    // SAFETY: `ptr`/`len` describe a live allocation owned by the caller for
    // the duration of the lock. VirtualLock only pins the pages; it neither
    // reads nor writes the buffer, and reports failure via its return value.
    unsafe {
        winapi::um::memoryapi::VirtualLock(ptr as *mut _, len) != 0
    }
}

/// Unlocks one page by its address; `false` when it was not locked.
#[cfg(target_os = "windows")]
fn unlock_page(page: usize) -> bool {
    #[allow(unsafe_code)]
    // SAFETY: the page holds an allocation the caller of `unlock_memory` still
    // owns, so it is committed; one byte names the whole page, and
    // VirtualUnlock does not touch its contents.
    unsafe {
        winapi::um::memoryapi::VirtualUnlock(page as *mut _, 1) != 0
    }
}

#[cfg(not(target_os = "windows"))]
fn lock_pages(_ptr: *const u8, _len: usize) -> bool {
    true
}

#[cfg(not(target_os = "windows"))]
fn unlock_page(_page: usize) -> bool {
    true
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

    /// `SEC-02`: a page is released only with the last region on it.
    #[test]
    fn a_page_two_regions_share_is_released_with_the_second() {
        let page = 7 * PAGE;
        let mut regions = LockedRegions(vec![(page + 64, 32), (page + 256, 32)]);
        assert!(
            regions.release(page + 64, 32).is_empty(),
            "dropping one key unlocked the page another is on"
        );
        assert_eq!(regions.release(page + 256, 32), [page]);
        assert!(regions.0.is_empty());
    }

    /// A region over a page boundary holds both pages, and gives back the one
    /// nobody else is on. The last byte is what counts: a region ending exactly
    /// at the boundary is on one page.
    #[test]
    fn a_region_over_a_page_boundary_is_on_both_pages() {
        let page = 7 * PAGE;
        let mut regions = LockedRegions(vec![(page + PAGE - 16, 32), (page + PAGE + 512, 32)]);
        assert_eq!(regions.release(page + PAGE - 16, 32), [page]);
        assert_eq!(regions.release(page + PAGE + 512, 32), [page + PAGE]);

        let mut regions = LockedRegions(vec![(page + PAGE - 32, 32)]);
        assert_eq!(regions.release(page + PAGE - 32, 32), [page]);
    }

    /// A region whose lock was refused is not on the list, so dropping it must
    /// not unlock the page for a neighbour whose lock was granted.
    #[test]
    fn a_region_that_was_never_locked_releases_nothing() {
        let page = 7 * PAGE;
        let mut regions = LockedRegions(vec![(page, 32)]);
        assert!(regions.release(page + 128, 32).is_empty());
        assert_eq!(regions.0, [(page, 32)]);
    }

    /// The same property against Windows itself. `VirtualUnlock` succeeds only
    /// on a locked page, so its answer says whether the page still was one.
    #[cfg(target_os = "windows")]
    #[test]
    fn windows_keeps_the_shared_page_locked_until_the_last_key_goes() {
        let buf = vec![0u8; 3 * PAGE];
        let page = (buf.as_ptr() as usize).next_multiple_of(PAGE);
        let (first, second) = ((page + 64) as *const u8, (page + 256) as *const u8);

        lock_memory(first, 32);
        lock_memory(second, 32);
        unlock_memory(first, 32);
        assert!(unlock_page(page), "the page of a live key was unlocked");

        // Locked again behind the list's back, so the second release is seen
        // to unlock it rather than finding it unlocked by the line above.
        assert!(lock_pages(second, 32));
        unlock_memory(second, 32);
        assert!(!unlock_page(page), "the last key left its page locked");
    }
}
