//! The allocation probe: the largest single allocation a closure requests.
//!
//! "No allocation is sized from an unvalidated field" is not observable from a
//! return value — a decoder that reserves `u64::MAX` bytes on a hostile length
//! prefix aborts the process on the release profile, and a decoder that
//! reserves 4 GiB on a machine that overcommits simply succeeds. So the
//! property is measured rather than inferred: this wraps the system allocator,
//! and while a probe is armed **on the current thread** it records the size of
//! every request that thread makes. Other threads, and every test that never
//! arms a probe, pay two thread-local reads per allocation and nothing else.
//!
//! Test-only by construction: the module is under `#[cfg(test)] mod stress`, so
//! the `#[global_allocator]` below exists only in the test binary. The release
//! binary uses the system allocator directly, exactly as before.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

thread_local! {
    // `const` initialisers with `Cell<bool>`/`Cell<usize>`: no lazy init, no
    // destructor to register, and so no allocation from inside the allocator.
    static ARMED: Cell<bool> = const { Cell::new(false) };
    static LARGEST: Cell<usize> = const { Cell::new(0) };
}

fn note(size: usize) {
    // `try_with`: during thread teardown the slot may already be gone, and an
    // allocator must never panic.
    let _ = ARMED.try_with(|armed| {
        if armed.get() {
            let _ = LARGEST.try_with(|largest| {
                if size > largest.get() {
                    largest.set(size);
                }
            });
        }
    });
}

/// The system allocator, observed.
pub(crate) struct ProbeAlloc;

// SAFETY: every method forwards to `System` with the arguments it was given,
// unchanged; `note` touches only two `Cell`s in thread-local storage and neither
// allocates nor panics. The contract `GlobalAlloc` requires is `System`'s.
#[allow(unsafe_code)]
unsafe impl GlobalAlloc for ProbeAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        note(layout.size());
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        note(layout.size());
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        note(new_size);
        unsafe { System.realloc(ptr, layout, new_size) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static GLOBAL: ProbeAlloc = ProbeAlloc;

/// Runs `f` and returns its result together with the largest single allocation
/// (or reallocation target) it requested on this thread, in bytes.
pub(crate) fn largest_allocation_during<R>(f: impl FnOnce() -> R) -> (R, usize) {
    LARGEST.with(|l| l.set(0));
    ARMED.with(|a| a.set(true));
    let out = f();
    ARMED.with(|a| a.set(false));
    (out, LARGEST.with(Cell::get))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The probe has to be able to see an allocation, or every bound asserted
    /// with it is vacuous.
    #[test]
    fn the_probe_sees_a_large_allocation() {
        let ((), largest) = largest_allocation_during(|| {
            let v: Vec<u8> = Vec::with_capacity(3 * 1024 * 1024);
            std::hint::black_box(&v);
        });
        assert!(largest >= 3 * 1024 * 1024, "probe saw only {largest} bytes");
    }

    #[test]
    fn the_probe_ignores_what_happens_outside_it() {
        let _before: Vec<u8> = Vec::with_capacity(8 * 1024 * 1024);
        let ((), largest) = largest_allocation_during(|| {
            std::hint::black_box(Vec::<u8>::with_capacity(16));
        });
        assert!(
            largest < 1024,
            "probe leaked an outside allocation: {largest}"
        );
    }
}
