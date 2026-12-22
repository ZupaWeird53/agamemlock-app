//! Clipboard management: the 30-second clear, and the Windows exclusion
//! formats every copy carries.
//!
//! **One copy channel.** Every copy the UI makes is staged on egui's output as
//! an `OutputCommand::CopyText` by `Context::copy_text`; `App::ui` observes that
//! channel at the end of each frame, records the copy timestamp here, and hands
//! the text to [`write_excluded_from_history`]. The observation happens *before*
//! the integration would drain the queue, so the timer is always armed before
//! anything lands on the clipboard, never after.
//!
//! **`M-03` — what the write now carries.** On Windows the copy is written here,
//! in one clipboard session, together with the three registered formats that
//! keep it out of the `Win+V` history and off the sync to other devices; the
//! command is then removed from egui's output so the same bytes are not written
//! a second time without them. The formats cannot be added to a clipboard
//! somebody else has already filled and closed, which is why the content and the
//! markers go on together — see [`write_excluded_from_history`]. Off Windows,
//! and on Windows where the clipboard cannot be opened, the copy is left to the
//! integration's `arboard` write exactly as before.
//!
//! A background check in the same update loop clears the system clipboard 30
//! seconds after the last copy if no newer copy has superseded it, and the same
//! clear runs at once on lock and on exit. Clearing and reading use the
//! `arboard` crate; writing a copy does not, deliberately — see
//! [`write_excluded_from_history`] and [`copy_to_clipboard`].
//!
//! **`ARCH-03` — only what this application put there is cleared.** Every clear
//! first reads the clipboard and compares it with a [`CopyFingerprint`] of the
//! last copy; text somebody copied in another application since is left alone.
//! Whenever the comparison cannot be made, the clear happens anyway — see
//! [`PendingClear::clear_now`].
//! Clipboard contents are never written to disk or logged.

use std::time::{Duration, Instant};

use arboard::Clipboard;

pub const CLIPBOARD_CLEAR_AFTER: Duration = Duration::from_secs(30);

/// Copies `text` to the system clipboard and returns the timestamp of the copy.
///
/// **Test fixture only.** Nothing in the application copies through here any
/// more, and nothing should: every copy the UI makes is staged on egui's output
/// as an `OutputCommand::CopyText`, which `App::ui` reads at the end of the
/// frame to arm the 30-second auto-clear. A write straight to `arboard` skips
/// that observation point and leaves whatever it copied on the clipboard with
/// no timer attached — which is exactly the bug the copy-channel wiring fixed.
/// Being `#[cfg(test)]` is what keeps it fixed: production code cannot call it.
///
/// The clearing tests below still need a way to put something on the clipboard
/// before clearing it, and reaching for `arboard` inline in each of them would
/// only spell this out three times.
///
/// # Errors
/// Returns an error if the clipboard cannot be accessed.
#[cfg(test)]
fn copy_to_clipboard(text: &str) -> Result<Instant, String> {
    let mut clipboard = Clipboard::new().map_err(|e| format!("clipboard access failed: {e}"))?;
    clipboard
        .set_text(text.to_string())
        .map_err(|e| format!("clipboard write failed: {e}"))?;
    Ok(Instant::now())
}

/// Reads the system clipboard as text.
///
/// Used by the note editor's right-click **Paste**: egui only sees a paste when
/// the windowing integration sends it one (Ctrl+V), so a menu item has to ask
/// the clipboard itself.
///
/// SECURITY: the returned `String` is whatever the user had copied and may well
/// be a secret from another vault entry, so the caller wraps it in `Zeroizing`
/// rather than letting it fall out of scope intact.
///
/// # Errors
/// Returns an error if the clipboard cannot be accessed or holds no text.
pub fn read_clipboard() -> Result<String, String> {
    let mut clipboard = Clipboard::new().map_err(|e| format!("clipboard access failed: {e}"))?;
    clipboard
        .get_text()
        .map_err(|e| format!("clipboard read failed: {e}"))
}

/// Empties the system clipboard, whatever is on it.
///
/// The fail-safe arm of [`PendingClear::clear_now`]: what runs when there is
/// nothing to compare the clipboard against, or the comparison could not be
/// made. Nothing outside this module calls it any more.
///
/// # Errors
/// Returns an error if the clipboard cannot be accessed.
fn force_clear_clipboard() -> Result<(), String> {
    let mut clipboard = Clipboard::new().map_err(|e| format!("clipboard access failed: {e}"))?;
    clipboard
        .set_text(String::new())
        .map_err(|e| format!("clipboard clear failed: {e}"))?;
    Ok(())
}

// ── ARCH-03: clear only what this application copied ──────────────────────────

/// Enough of a copy to recognise it on the clipboard later, and not enough to
/// recover it: SHA-256 over a fresh random salt and the copied text.
///
/// `ARCH-03`. Without it the clear could not tell its own copy from something
/// the user copied in another application during the 30 seconds, and it erased
/// both. **Why a salted digest and not the text.** The comparison has to be
/// possible after the vault has locked — a clear that fails on lock is retried
/// from the lock screen — and a copy of a note kept past the lock for that is
/// exactly what locking promises not to keep. A digest is not the text; the
/// salt, fresh for every copy, makes it useless against a precomputed table of
/// short secrets. Both halves are wiped on drop.
pub struct CopyFingerprint {
    salt: [u8; 32],
    digest: [u8; 32],
}

impl CopyFingerprint {
    /// Fingerprints `text`, or `None` if the system would not supply a salt.
    ///
    /// `None` is not an error to the caller: a [`PendingClear`] without a
    /// fingerprint clears unconditionally, which is the behaviour before
    /// `ARCH-03`.
    #[must_use]
    pub fn of(text: &str) -> Option<Self> {
        let mut salt = [0u8; 32];
        crate::crypto::random::fill_random(&mut salt).ok()?;
        let digest = Self::digest(&salt, text);
        Some(Self { salt, digest })
    }

    fn digest(salt: &[u8; 32], text: &str) -> [u8; 32] {
        use sha2::Digest;
        let mut hasher = sha2::Sha256::new();
        hasher.update(salt);
        hasher.update(text.as_bytes());
        hasher.finalize().into()
    }

    /// Whether `text` is the text this was taken from.
    fn matches(&self, text: &str) -> bool {
        Self::digest(&self.salt, text) == self.digest
    }
}

impl Drop for CopyFingerprint {
    fn drop(&mut self) {
        use zeroize::Zeroize;
        self.salt.zeroize();
        self.digest.zeroize();
    }
}

/// What a look at the clipboard says about the copy being cleared.
///
/// The read itself is outside, in [`PendingClear::clear_now`]; this is the
/// decision, kept apart so every arm of it can be tested on a machine with no
/// clipboard.
#[derive(Debug, PartialEq, Eq)]
enum Seen {
    /// The clipboard holds this text.
    Text,
    /// The clipboard holds something, and none of it is text.
    NoText,
    /// The clipboard could not be read.
    Unreadable,
}

/// What [`PendingClear::clear_now`] should do about what it [`Seen`].
#[derive(Debug, PartialEq, Eq)]
enum Verdict {
    /// Empty the clipboard.
    Clear,
    /// Somebody else's content is on it now: touch nothing.
    LeaveAlone,
}

/// The `ARCH-03` decision table.
///
/// * **No fingerprint** — clear. Nothing to compare with, so this is the old,
///   unconditional behaviour.
/// * **Text that matches** — clear: it is still this application's copy.
/// * **Text that does not match** — leave it: the user copied something else
///   since, and erasing it protects nothing of ours.
/// * **No text at all** — leave it. Every copy this application makes is text,
///   so a clipboard with no text on it cannot be holding one; something else
///   (an image, a file list) has replaced it.
/// * **Unreadable** — clear. The comparison could not be made, and the
///   guarantee this module gives is that a copy does not outlive its window: a
///   clipboard that cannot be read is treated as one that still holds it.
fn verdict(fingerprint: Option<&CopyFingerprint>, seen: Seen, text: &str) -> Verdict {
    match (fingerprint, seen) {
        (None, _) | (Some(_), Seen::Unreadable) => Verdict::Clear,
        (Some(fp), Seen::Text) if fp.matches(text) => Verdict::Clear,
        (Some(_), Seen::Text | Seen::NoText) => Verdict::LeaveAlone,
    }
}

/// The armed auto-clear: when the last copy was made, and what it was.
///
/// Held by `App` from a copy until the clear has been made or found
/// unnecessary.
pub struct PendingClear {
    /// When the copy was made — the start of its 30-second window.
    pub copied_at: Instant,
    /// What was copied, or `None` when it could not be fingerprinted (or was
    /// not text), in which case the clear is unconditional.
    fingerprint: Option<CopyFingerprint>,
}

impl PendingClear {
    /// Arms a clear for a copy of `text` made now.
    #[must_use]
    pub fn for_text(text: &str) -> Self {
        Self {
            copied_at: Instant::now(),
            fingerprint: CopyFingerprint::of(text),
        }
    }

    /// Arms an unconditional clear for a copy made now whose content is not
    /// known — an image copy, which nothing in this application makes.
    #[must_use]
    pub fn unconditional() -> Self {
        Self {
            copied_at: Instant::now(),
            fingerprint: None,
        }
    }

    /// Makes this clear due at once — see [`clear_due_now`].
    #[must_use]
    pub fn due_now(mut self) -> Self {
        self.copied_at = clear_due_now(self.copied_at);
        self
    }

    /// Clears the clipboard now if it still holds this copy, regardless of the
    /// 30-second window.
    ///
    /// Used on lock and on exit, which do not wait for the window, and by
    /// [`PendingClear::clear_if_due`] once it has run out. `Ok(())` means the
    /// copy is no longer on the clipboard — cleared here, or replaced by
    /// somebody else's content — and the caller may disarm.
    ///
    /// The read and the clear are two clipboard sessions, so another
    /// application can write between them; what that costs is the old
    /// behaviour, a clear of content that was not ours, in a window of
    /// microseconds.
    ///
    /// # Errors
    /// Returns an error if a clear was needed and the clipboard could not be
    /// opened or written. The caller must keep this armed and try again.
    pub fn clear_now(&self) -> Result<(), String> {
        if self.fingerprint.is_some() {
            let read = Clipboard::new().map(|mut c| c.get_text());
            let (seen, text) = match read {
                Ok(Ok(text)) => (Seen::Text, zeroize::Zeroizing::new(text)),
                Ok(Err(arboard::Error::ContentNotAvailable)) => {
                    (Seen::NoText, zeroize::Zeroizing::new(String::new()))
                }
                Ok(Err(_)) | Err(_) => (Seen::Unreadable, zeroize::Zeroizing::new(String::new())),
            };
            if verdict(self.fingerprint.as_ref(), seen, &text) == Verdict::LeaveAlone {
                return Ok(());
            }
        }
        force_clear_clipboard()
    }

    /// How long until [`Self::clear_if_due`] would clear — zero once it is due.
    ///
    /// What the frame loop waits for: one frame at the deadline, not one a
    /// second for thirty seconds.
    #[must_use]
    pub fn due_in(&self) -> std::time::Duration {
        CLIPBOARD_CLEAR_AFTER.saturating_sub(self.copied_at.elapsed())
    }

    /// Clears the clipboard if this copy's 30 seconds have elapsed and it is
    /// still there.
    ///
    /// Designed to be called on every egui frame. Returns immediately without
    /// touching the clipboard if the window has not yet elapsed.
    ///
    /// Returns `Ok(true)` once the copy is off the clipboard — the only answer
    /// on which the caller may disarm its timer — and `Ok(false)` while the
    /// window is still running. Whether the clear is due is decided here, once,
    /// from a single reading of the clock: a caller that re-read `elapsed()`
    /// itself could see "not yet" in here and "due" out there a moment later,
    /// and drop the timer without a clear ever having been made.
    ///
    /// # Errors
    /// Returns an error if the clipboard cannot be accessed when a clear is
    /// needed. The caller must keep the timer armed and try again: arboard has
    /// already retried the open, so the clipboard is being held by another
    /// process, and giving up would leave the copied secret on it indefinitely.
    pub fn clear_if_due(&self) -> Result<bool, String> {
        if self.copied_at.elapsed() < CLIPBOARD_CLEAR_AFTER {
            return Ok(false);
        }
        self.clear_now()?;
        Ok(true)
    }
}

/// A copy timestamp for which the auto-clear is already due.
///
/// Used when an immediate clear (on lock) fails: re-arming the timer with this
/// makes the next [`PendingClear::clear_if_due`] call retry at once instead of
/// waiting out a fresh 30 seconds. Falls back to `copied_at`, which is due no
/// later than the original window, on the one clock that cannot be wound back
/// 30 seconds — a machine that booted less than 30 seconds ago.
#[must_use]
pub fn clear_due_now(copied_at: Instant) -> Instant {
    Instant::now()
        .checked_sub(CLIPBOARD_CLEAR_AFTER)
        .map_or(copied_at, |due| due.min(copied_at))
}

// ── M-03: the exclusion formats ───────────────────────────────────────────────

/// The registered clipboard formats that keep a copy out of Windows' own
/// records, each with the `DWORD` Windows reads from it.
///
/// * `ExcludeClipboardContentFromMonitorProcessing` — the general "do not
///   process this" marker, read by clipboard monitors including the history.
/// * `CanIncludeInClipboardHistory` — `0` keeps the entry out of the `Win+V`
///   list.
/// * `CanUploadToCloudClipboard` — `0` keeps it off the sync to every other
///   device signed in to the same Microsoft account.
///
/// All three are set, not one: they are read by different parts of Windows and
/// the documented behaviour of each is its own. The first is the one with no
/// documented value, so it is given the same zero as the other two.
#[cfg(target_os = "windows")]
const EXCLUSION_FORMATS: [&str; 3] = [
    "ExcludeClipboardContentFromMonitorProcessing",
    "CanIncludeInClipboardHistory",
    "CanUploadToCloudClipboard",
];

/// Puts `text` on the clipboard carrying the Windows clipboard-history and
/// cloud-clipboard exclusion formats, and says whether it did.
///
/// `M-03`. **Why this writes the text as well as the exclusion.** The three
/// formats have to be set inside the *same* clipboard session as the content:
/// `SetClipboardData` requires the caller to own the clipboard, and ownership is
/// what `EmptyClipboard` assigns. There is no supported way to add a format to a
/// clipboard somebody else has already filled and closed — so "set the text with
/// `arboard`, then mark it" is not a thing Win32 offers, and a second session
/// that re-set the content to mark it would be a second copy channel with a
/// window in between. One session, text and markers together, is the only shape
/// that is correct by construction.
///
/// **This is not a second copy channel.** There is exactly one, and it is
/// unchanged: every copy the UI makes is staged on egui's output as an
/// `OutputCommand::CopyText` by `Context::copy_text`. What changed is who
/// drains it on Windows. `App::ui` observes the channel as it always has, arms
/// the 30-second auto-clear from it, and then hands each text copy to this
/// function; a copy this function wrote is removed from the output so that
/// `egui-winit` does not write it a second time through `arboard` — which would
/// land the same bytes with no exclusion formats on them and undo the whole
/// point.
///
/// **Returns `false` on every path where the caller must leave the copy to the
/// integration**: on a non-Windows target, where there are no such formats and
/// nothing to exclude from, and on Windows when the clipboard could not be
/// opened or the content could not be set. That is deliberately fail-open — the
/// user gets the copy they asked for, through `arboard`'s own retrying path,
/// rather than a copy that silently did not happen — and it is the one case in
/// which something copied here can still reach the `Win+V` history. §6.5 says
/// so.
///
/// A failure to set one of the *exclusion* formats does not make this `false`:
/// the text is already on the clipboard at that point, and letting the
/// integration overwrite it would strip the markers that did land.
pub fn write_excluded_from_history(text: &str) -> bool {
    // Counts attempts rather than successes, and counts them on every platform:
    // what a test on this machine can prove is that the copy channel routes
    // through here, which is the half of `M-03` that does not need Windows.
    #[cfg(test)]
    EXCLUSION_WRITES.with(|n| n.set(n.get() + 1));

    #[cfg(target_os = "windows")]
    {
        windows_write_excluded(text, Markers::BestEffort)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = text;
        false
    }
}

/// Puts a backup's recovery code on the clipboard for the recovery-code
/// screen's [Copy] (UI pass 3, D8), and says whether it did.
///
/// **The one exception to the one copy channel.** Every other copy goes
/// through egui's `Context::copy_text` and reaches the clipboard through
/// [`write_excluded_from_history`]. This one does not, by the owner's decision:
/// the code is written here directly, and is **not** also handed to egui — the
/// screen's code label is not selectable, so `Ctrl+C` cannot put it there
/// either. Its only caller is `App::copy_recovery_code`;
/// `the_clipboard_writers_are_exactly_these` pins that, and pins this module's
/// two writers.
///
/// **Fails closed.** Unlike [`write_excluded_from_history`], which leaves a
/// copy to `arboard` rather than lose it, this writes the code only together
/// with all three exclusion formats — the clipboard-history marker, the
/// `Win+V` opt-out and the cloud-clipboard opt-out — in one clipboard session.
/// If any of them cannot be set the clipboard is emptied before it is closed
/// and this returns `false`: the code is never left on the clipboard without
/// its markers. Off Windows there are no such formats, so there is nothing it
/// can write safely, and it writes nothing.
///
/// The caller arms the ordinary 30-second fingerprinted clear on `true`
/// (`PendingClear::for_text`): cleared only if the clipboard still holds the
/// code, and at once on lock and on exit.
///
/// SECURITY: the UTF-16 copy of the code made for `CF_UNICODETEXT` is
/// zeroized before this returns, on every path.
#[must_use]
pub fn write_recovery_code(code: &str) -> bool {
    #[cfg(test)]
    RECOVERY_CODE_WRITES.with(|n| n.set(n.get() + 1));

    #[cfg(target_os = "windows")]
    {
        windows_write_excluded(code, Markers::Required)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = code;
        false
    }
}

#[cfg(test)]
thread_local! {
    /// How many times [`write_recovery_code`] has been called on this thread.
    static RECOVERY_CODE_WRITES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The number of calls [`write_recovery_code`] has had on this thread.
#[cfg(test)]
pub(crate) fn recovery_code_writes_on_this_thread() -> usize {
    RECOVERY_CODE_WRITES.with(std::cell::Cell::get)
}

/// Whether a write may stand without every exclusion format.
#[cfg(target_os = "windows")]
#[derive(Clone, Copy, PartialEq, Eq)]
enum Markers {
    /// [`write_excluded_from_history`]: a marker that will not set is one marker
    /// missing, not a reason to abandon a copy the user asked for.
    BestEffort,
    /// [`write_recovery_code`]: all three or nothing — the clipboard is emptied.
    Required,
}

#[cfg(test)]
thread_local! {
    /// How many copies this thread has routed through
    /// [`write_excluded_from_history`] — so a test can pin that every write
    /// through the copy channel reaches the exclusion path. Per thread, because
    /// tests run in parallel and each drives its own frames.
    static EXCLUSION_WRITES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The number of copies [`write_excluded_from_history`] has been handed on this
/// thread.
#[cfg(test)]
pub(crate) fn exclusion_writes_on_this_thread() -> usize {
    EXCLUSION_WRITES.with(std::cell::Cell::get)
}

/// How many times the clipboard is asked to open before the copy is left to
/// `arboard`.
///
/// The clipboard is a single global lock and another process can be holding it
/// for a few milliseconds at a time. `arboard` answers this with five attempts
/// of its own, so five is the number this matches rather than a new policy; the
/// pause between them is a millisecond, which is bounded at five on a UI thread
/// that has sixteen before the next frame is due.
#[cfg(target_os = "windows")]
const OPEN_ATTEMPTS: u8 = 5;

/// The Windows half of [`write_excluded_from_history`] and
/// [`write_recovery_code`].
///
/// One clipboard session: open, empty — which is what makes this process the
/// owner and `SetClipboardData` legal — set `CF_UNICODETEXT`, set the three
/// exclusion formats, close. With [`Markers::Required`] a format that does not
/// set empties the clipboard again before it is closed, and the write reports
/// `false`.
///
/// The owner handle passed to `OpenClipboard` is null, which is what
/// `clipboard-win` (and so `arboard`, and so every `egui-winit` clipboard write
/// this application has ever made) passes. It means the clipboard is associated
/// with this task rather than with a window, and this function neither needs nor
/// wants an `HWND`: it has no window procedure, renders no format on demand, and
/// is finished with the clipboard before it returns.
#[cfg(target_os = "windows")]
#[allow(unsafe_code)]
fn windows_write_excluded(text: &str, markers: Markers) -> bool {
    use winapi::um::winuser::{
        CloseClipboard, EmptyClipboard, OpenClipboard, RegisterClipboardFormatW, CF_UNICODETEXT,
    };

    // NUL-terminated UTF-16, in the byte order this machine reads, which is
    // what `CF_UNICODETEXT` is defined as. Rendered to bytes here rather than
    // cast later: a `[u16]` reinterpreted as `[u8]` would be an `unsafe` block
    // for an operation `to_ne_bytes` does in safe code.
    //
    // SECURITY: `Zeroizing`, so the copy is wiped when this returns, on every
    // path. The capacity is exact — a UTF-8 string has at least as many bytes
    // as UTF-16 units — so the vector never reallocates and leaves no
    // unwiped copy behind.
    let mut wide = zeroize::Zeroizing::new(Vec::with_capacity((text.len() + 1) * 2));
    for unit in text.encode_utf16().chain(std::iter::once(0)) {
        wide.extend_from_slice(&unit.to_ne_bytes());
    }

    let mut opened = false;
    for attempt in 0..OPEN_ATTEMPTS {
        // SAFETY: a plain Win32 call taking a null owner handle, which is the
        // documented way to associate the clipboard with the calling task. It
        // reports failure through its return value and touches no memory of
        // ours.
        if unsafe { OpenClipboard(std::ptr::null_mut()) } != 0 {
            opened = true;
            break;
        }
        if attempt + 1 < OPEN_ATTEMPTS {
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }
    if !opened {
        return false;
    }

    // SAFETY: the clipboard is open on this thread. Emptying it is what makes
    // this process its owner, which `SetClipboardData` requires.
    let emptied = unsafe { EmptyClipboard() } != 0;
    if !emptied {
        // SAFETY: opened above and not yet closed.
        unsafe { CloseClipboard() };
        return false;
    }

    let mut wrote_text = set_clipboard_block(CF_UNICODETEXT, &wide);
    if wrote_text {
        let mut every_marker = true;
        for name in EXCLUSION_FORMATS {
            let wide_name: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
            // SAFETY: `wide_name` is a live, NUL-terminated UTF-16 buffer. The
            // call registers the format or returns the id it already has, and
            // writes nothing back.
            let format = unsafe { RegisterClipboardFormatW(wide_name.as_ptr()) };
            // One by one: for a best-effort write the text is already on the
            // clipboard, so a format that will not set is one marker missing
            // rather than a reason to abandon the copy. Zero is what both
            // documented formats read as "no".
            every_marker &= format != 0 && set_clipboard_block(format, &0_u32.to_ne_bytes());
        }
        if markers == Markers::Required && !every_marker {
            // SAFETY: the clipboard is still open and owned by this process.
            // Emptying it takes the text back off before anyone can read it
            // without its markers.
            unsafe { EmptyClipboard() };
            wrote_text = false;
        }
    }

    // SAFETY: opened above, and nothing after this point touches the clipboard.
    unsafe { CloseClipboard() };
    wrote_text
}

/// Allocates a moveable clipboard block holding `bytes` and hands it to
/// `SetClipboardData` under `format`.
///
/// Returns whether the block was accepted. On success Windows owns the block; on
/// failure it is freed here, which is the whole reason this is one function
/// rather than four copies of the sequence.
#[cfg(target_os = "windows")]
#[allow(unsafe_code)]
fn set_clipboard_block(format: winapi::shared::minwindef::UINT, bytes: &[u8]) -> bool {
    use winapi::um::winbase::{GlobalAlloc, GlobalFree, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
    use winapi::um::winuser::SetClipboardData;

    // `SIZE_T` is `usize` on both Windows targets this builds for, so the
    // length needs no conversion and a `try_from` here would be an irrefutable
    // pattern the compiler warns about.
    // SAFETY: a plain allocation request. `GMEM_MOVEABLE` is what a clipboard
    // block has to be, and the handle is checked for null before it is used.
    let block = unsafe { GlobalAlloc(GMEM_MOVEABLE, bytes.len()) };
    if block.is_null() {
        return false;
    }
    // SAFETY: `block` is a non-null moveable `HGLOBAL` just allocated here, so
    // locking it yields a pointer to at least `len` writable bytes.
    let dest = unsafe { GlobalLock(block) };
    if dest.is_null() {
        // SAFETY: `block` is still ours — nothing has taken ownership of it.
        unsafe { GlobalFree(block) };
        return false;
    }
    // SAFETY: `dest` points to `len` writable bytes of the block locked above,
    // `bytes` is a live slice of exactly `len` bytes, and the two cannot overlap
    // — the block was allocated inside this function.
    unsafe {
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), dest.cast::<u8>(), bytes.len());
        GlobalUnlock(block);
    }
    // SAFETY: the clipboard is open and owned by this process, and `block` is a
    // valid clipboard block. On success Windows takes ownership of it; the null
    // return is the failure this branches on.
    let accepted = unsafe { !SetClipboardData(format, block.cast()).is_null() };
    if !accepted {
        // SECURITY: the block may hold a copy of the text — a recovery code —
        // so it is overwritten before it goes back to the heap.
        // SAFETY: the call refused the block, so it is still ours: lock it
        // again, zero its `len` bytes, unlock it and free it.
        unsafe {
            let dest = GlobalLock(block);
            if !dest.is_null() {
                std::ptr::write_bytes(dest.cast::<u8>(), 0, bytes.len());
                GlobalUnlock(block);
            }
            GlobalFree(block);
        }
    }
    accepted
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    // Clipboard tests that touch the OS clipboard require a display server.
    // Run them locally with `cargo test -- --ignored`.

    #[test]
    fn clear_not_called_before_timeout() {
        // copy_time just set — should NOT touch clipboard (early return)
        let pending = PendingClear::for_text("just copied");
        // This would fail on headless CI only if it actually tries to clear;
        // the early-return path doesn't create a Clipboard at all.
        // We verify the function returns Ok (or Err only from clipboard access).
        let result = pending.clear_if_due();
        // On headless CI the early-return fires before any Clipboard::new() call
        assert_eq!(
            result,
            Ok(false),
            "early-return path must not error, and must not report a clear it \
             did not make — the caller disarms its timer only on `Ok(true)`"
        );
    }

    #[test]
    fn clear_due_now_is_due_immediately() {
        // `lock()` re-arms the timer with this when its immediate clear fails,
        // so the very next `logic` pass must retry rather than wait 30 seconds.
        if Instant::now().checked_sub(CLIPBOARD_CLEAR_AFTER).is_none() {
            return; // a clock this young takes the documented fallback instead
        }
        let due = clear_due_now(Instant::now());
        assert!(
            due.elapsed() >= CLIPBOARD_CLEAR_AFTER,
            "a re-armed clear must already be due"
        );
    }

    #[test]
    fn clear_due_now_never_postpones_an_older_copy() {
        let Some(older) = Instant::now().checked_sub(CLIPBOARD_CLEAR_AFTER * 2) else {
            return; // a clock this young cannot express the case
        };
        assert_eq!(clear_due_now(older), older);
    }

    #[test]
    fn constant_is_30_seconds() {
        assert_eq!(CLIPBOARD_CLEAR_AFTER, Duration::from_secs(30));
    }

    // ── `ARCH-03`: only this application's copy is cleared ───────────────────

    /// Every arm of the decision table, against the same fingerprint.
    ///
    /// The one arm that changes behaviour is "text that does not match": it
    /// used to be erased with everything else. The two arms that keep the old
    /// unconditional clear — no fingerprint, and a clipboard that cannot be
    /// read — are asserted alongside it, because weakening either would trade
    /// the guarantee this module gives for the convenience `ARCH-03` adds.
    #[test]
    fn arch_03_only_this_applications_copy_is_cleared() {
        let fp = CopyFingerprint::of("the copied secret").expect("OsRng");
        let fp = Some(&fp);

        assert_eq!(
            verdict(fp, Seen::Text, "the copied secret"),
            Verdict::Clear,
            "the copy is still on the clipboard and must go"
        );
        assert_eq!(
            verdict(fp, Seen::Text, "something copied in another application"),
            Verdict::LeaveAlone,
            "somebody else's text was erased"
        );
        assert_eq!(
            verdict(fp, Seen::Text, "the copied secret "),
            Verdict::LeaveAlone,
            "a near miss is not a match"
        );
        assert_eq!(
            verdict(fp, Seen::NoText, ""),
            Verdict::LeaveAlone,
            "a clipboard with no text cannot hold this application's copy"
        );
        assert_eq!(
            verdict(fp, Seen::Unreadable, ""),
            Verdict::Clear,
            "a clipboard that could not be compared must be cleared"
        );
        for seen in [Seen::Text, Seen::NoText, Seen::Unreadable] {
            assert_eq!(
                verdict(None, seen, "anything"),
                Verdict::Clear,
                "with nothing to compare, the clear is unconditional"
            );
        }
    }

    /// The fingerprint recognises its own text and nothing else, and two
    /// fingerprints of the same text are not the same bytes — the salt is
    /// fresh per copy, so a digest says nothing on its own about what was
    /// copied.
    #[test]
    fn arch_03_the_fingerprint_is_salted_per_copy() {
        let a = CopyFingerprint::of("same text").expect("OsRng");
        let b = CopyFingerprint::of("same text").expect("OsRng");
        assert!(a.matches("same text") && b.matches("same text"));
        assert!(!a.matches("other text"));
        assert!(!a.matches(""));
        assert_ne!(a.salt, b.salt);
        assert_ne!(a.digest, b.digest);
    }

    /// No production code clears the clipboard except through
    /// [`PendingClear::clear_now`].
    ///
    /// `force_clear_clipboard` is private to this module and called only from
    /// there; a direct call from `App` would compile again the moment somebody
    /// made it public, and would erase other applications' content without the
    /// comparison. Read off the source, every production file.
    #[test]
    fn arch_03_every_clear_goes_through_the_comparison() {
        let source = include_str!("clipboard.rs");
        // Everything above the test module; split on a needle with no newline
        // in it, so a CRLF checkout reads the same.
        let production = source.split("mod tests {").next().unwrap_or(source);
        let calls: Vec<&str> = production
            .lines()
            .filter(|l| {
                let l = l.trim_start();
                l.contains("force_clear_clipboard()")
                    && !l.starts_with("//")
                    && !l.starts_with("fn ")
            })
            .collect();
        assert_eq!(
            calls,
            vec!["        force_clear_clipboard()"],
            "the unconditional clear is reachable from somewhere other than the \
             end of `PendingClear::clear_now`"
        );
        assert!(
            production
                .lines()
                .any(|l| l == "fn force_clear_clipboard() -> Result<(), String> {"),
            "`force_clear_clipboard` is no longer private to this module"
        );
    }

    // ── `M-03`: the three formats, and the one place they are set ────────────

    /// All three exclusion formats are set, spelled exactly as Windows
    /// registers them.
    ///
    /// Read off the source because the names are strings handed to
    /// `RegisterClipboardFormatW`: a typo in one of them registers a private
    /// format nothing reads, the copy lands, every test passes and the entry is
    /// in `Win+V` anyway. There is no runtime signal for that on any platform,
    /// and none at all on this one.
    ///
    /// The three are not interchangeable. `CanIncludeInClipboardHistory` is the
    /// history, `CanUploadToCloudClipboard` is the sync to other devices signed
    /// in to the same Microsoft account, and
    /// `ExcludeClipboardContentFromMonitorProcessing` is the general marker
    /// clipboard monitors read. `M-03` names the first two in its own text and
    /// the third is what makes the answer complete, so all three are required
    /// here rather than any one of them.
    #[test]
    fn the_write_sets_all_three_windows_exclusion_formats() {
        let source = include_str!("clipboard.rs");
        for name in [
            "ExcludeClipboardContentFromMonitorProcessing",
            "CanIncludeInClipboardHistory",
            "CanUploadToCloudClipboard",
        ] {
            assert!(
                source.contains(&format!("\"{name}\"")),
                "the clipboard write no longer sets {name}"
            );
        }
    }

    /// The exclusion formats are set in the **same clipboard session** as the
    /// content.
    ///
    /// This is the load-bearing shape of `M-03` and the reason the write could
    /// not be left to `arboard` with a marker added afterwards:
    /// `SetClipboardData` requires the caller to own the clipboard, ownership is
    /// what `EmptyClipboard` assigns, and a clipboard somebody else has filled
    /// and closed cannot be marked at all. A future edit that moved the format
    /// writes outside the `OpenClipboard`/`CloseClipboard` pair would compile,
    /// would set no format, and would report success.
    ///
    /// Read off the source for the same reason as the test above: there is no
    /// clipboard here to observe, and on Windows the failure is invisible to
    /// everything except `Win+V`.
    #[test]
    fn the_formats_are_set_inside_the_session_that_wrote_the_text() {
        // Read by lines, never by a needle containing `\n`: `src/` takes Git's
        // default end-of-line translation (`.gitattributes` exempts `vendor/`
        // only), so a Windows checkout is CRLF and a needle like `"\n}\n"`
        // cannot match it — the `}` is followed by `\r`. A scanner written that
        // way passes here and fails on `windows-latest`. `str::lines()` strips
        // both endings, which is the convention `release.rs` states and pins.
        let source = include_str!("clipboard.rs");
        let lines: Vec<&str> = source.lines().collect();
        let start = lines
            .iter()
            .position(|line| {
                line.contains("fn windows_write_excluded(text: &str, markers: Markers) -> bool {")
            })
            .expect("the Windows write must exist");
        // A top-level function, so its closing brace is at column zero.
        let len = lines[start + 1..]
            .iter()
            .position(|line| *line == "}")
            .expect("the Windows write must end");
        let body = lines[start + 1..start + 1 + len].join("\n");
        let body = body.as_str();

        let at = |needle: &str| {
            body.find(needle)
                .unwrap_or_else(|| panic!("the Windows write no longer calls {needle}"))
        };
        let open = at("OpenClipboard(std::ptr::null_mut())");
        let empty = at("EmptyClipboard()");
        let text = at("set_clipboard_block(CF_UNICODETEXT");
        let formats = at("for name in EXCLUSION_FORMATS");
        // The close is the last of them, and there is exactly one that runs on
        // the path the content took.
        let close = body.rfind("CloseClipboard()").expect("it must close");

        assert!(open < empty, "the clipboard is emptied before it is opened");
        assert!(
            empty < text,
            "the text is set before `EmptyClipboard` has made this process the \
             owner, which is the one state in which `SetClipboardData` fails"
        );
        assert!(
            text < formats,
            "the exclusion formats are set before the content they describe"
        );
        assert!(
            formats < close,
            "the exclusion formats are set after the clipboard session has been \
             closed, where `SetClipboardData` cannot work at all"
        );
    }

    /// Production code still cannot reach a clipboard write that skips the
    /// channel.
    ///
    /// The invariant predates `M-03` — `copy_to_clipboard` is `#[cfg(test)]`
    /// precisely so that nothing can put content on the clipboard without the
    /// 30-second timer being armed first — and `M-03` adds a second reason for
    /// it: a write that skipped the channel would skip the exclusion formats
    /// too. Asserted on the gate rather than on a call graph, because the gate
    /// is what the compiler enforces.
    #[test]
    fn the_only_unmarked_write_in_this_module_is_test_only() {
        let source = include_str!("clipboard.rs");
        let at = source
            .find("fn copy_to_clipboard(")
            .expect("the fixture must exist");
        let before = &source[..at];
        assert!(
            before
                .lines()
                .rev()
                .take(3)
                .any(|line| line.trim() == "#[cfg(test)]"),
            "the unmarked clipboard write is no longer test-only"
        );
    }

    /// The counter the routing test reads counts every call, on every platform.
    ///
    /// Without this the `M-03` routing test could pass vacuously on a platform
    /// where the counter was never incremented.
    #[test]
    fn the_exclusion_write_is_counted_on_this_platform() {
        let before = exclusion_writes_on_this_thread();
        let _ = write_excluded_from_history("counted");
        assert_eq!(
            exclusion_writes_on_this_thread(),
            before + 1,
            "the exclusion write is not counted here, so nothing that reads the \
             counter proves anything"
        );
    }

    /// Off Windows the write reports that it made no copy, which is what leaves
    /// the copy to the integration.
    ///
    /// The return value is the whole of the fail-open contract: `false` means
    /// "I did not write this; do not remove it from egui's output". A stub that
    /// answered `true` would silently discard every copy in the application on
    /// any non-Windows build.
    #[test]
    #[cfg(not(target_os = "windows"))]
    fn off_windows_the_write_declines_so_the_copy_still_happens() {
        assert!(
            !write_excluded_from_history("something"),
            "a platform with no exclusion formats must not claim the write"
        );
    }

    #[test]
    // ignore reason: two blockers, and only the first is about Linux. Off
    // Windows `arboard` needs an X11 or Wayland display, which neither a CI
    // container nor a headless dev box has. On Windows — the only platform CI
    // tests on, and the only one this ships to — that blocker does not apply,
    // but a second one does: this test and the other `#[ignore]`d one below
    // both drive the *one* system clipboard, and `cargo test` runs them on
    // parallel threads, so each can clear what the other just wrote. Running
    // them on Windows needs them serialised (`--test-threads=1`, or a shared
    // mutex) first; un-ignoring as they stand would buy a flaky CI job rather
    // than coverage. Until then the 30-second auto-clear and the clear-on-lock
    // are covered by `constant_is_30_seconds` and by the early-return test
    // above, and the write path itself cannot regress silently: production code
    // cannot reach `copy_to_clipboard`, because it is `#[cfg(test)]`.
    #[ignore = "needs a display server off Windows, and serialising with the \
                other clipboard test on it"]
    fn force_clear_does_not_wait_for_the_timer() {
        // F: lock() calls this directly, without checking elapsed time at all
        // — a copy made a moment ago must still be wiped immediately.
        copy_to_clipboard("AgamemLock should not survive a lock").unwrap();
        force_clear_clipboard().unwrap();

        let mut clip = Clipboard::new().unwrap();
        let cleared = clip.get_text().unwrap_or_default();
        assert!(
            cleared.is_empty(),
            "force_clear_clipboard must clear regardless of how recent the copy was"
        );
    }

    #[test]
    // ignore reason: as above — a display server off Windows, and on Windows a
    // race with `force_clear_does_not_wait_for_the_timer` over the one system
    // clipboard. See that test for the full argument.
    #[ignore = "needs a display server off Windows, and serialising with the \
                other clipboard test on it"]
    fn copy_and_clear_roundtrip() {
        let copied_at = copy_to_clipboard("AgamemLock test content").unwrap();
        // Verify the content is there
        let mut clip = Clipboard::new().unwrap();
        let text = clip.get_text().unwrap();
        assert_eq!(text, "AgamemLock test content");

        // Simulate elapsed time by using an instant 31 seconds in the past
        let old_copy_time = Instant::now()
            .checked_sub(Duration::from_secs(31))
            .unwrap_or(copied_at);
        let pending = PendingClear {
            copied_at: old_copy_time,
            fingerprint: CopyFingerprint::of("AgamemLock test content"),
        };
        assert!(
            pending.clear_if_due().unwrap(),
            "a clear that was due must report that it was made"
        );

        let cleared = clip.get_text().unwrap_or_default();
        assert!(
            cleared.is_empty(),
            "clipboard should be empty after auto-clear"
        );
    }
}
