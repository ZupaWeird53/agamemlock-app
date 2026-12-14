//! Fixed-countdown auto-lock timer.
//!
//! Locks the vault a fixed time after it was unlocked. The timeout is per-vault
//! and configurable in Settings (1, 5, 15, 30, 60, 240 or 480 minutes — the last
//! two shown as 4 h and 8 h); 15 minutes is the default for a new vault.
//!
//! SECURITY: this is a countdown from the moment the timer was created — the
//! unlock — and **not** an inactivity timer. Nothing the user does extends it.
//! An inactivity timer keeps a vault open indefinitely for as long as someone is
//! typing in front of it, which is precisely the session an attacker who has
//! walked up to an unlocked machine is in; and on Windows it was reset by input
//! the user never deliberately produced. A fixed countdown gives the session a
//! ceiling that no amount of activity can raise, so a vault opened at 09:00 with
//! a 15-minute timeout is sealed by 09:15 whatever happened in between. The
//! countdown restarts only on a fresh unlock, or when the timeout is changed in
//! Settings (`AutoLockTimer::new_with_minutes`).
//!
//! On lock, `App` zeroizes all decrypted note data and returns to the lock
//! screen, after one best-effort save of anything still in the editor.

use std::time::{Duration, Instant};

#[cfg(test)]
pub const AUTO_LOCK_TIMEOUT: Duration = Duration::from_mins(15);

/// `M-10` — how far past its deadline the auto-lock may be deferred behind a
/// background operation that does **not** write.
///
/// The deferral itself is not new and is not a defect: an operation cannot be
/// cancelled once it has started, and locking in the middle of one that is
/// writing the vault contradicts §6.7 and §7.3 and leads to corruption. What was
/// missing was a ceiling on the cases where that argument does not apply, and
/// `jobs::Kind::writes` is what says which those are — today exactly one of the
/// nine.
///
/// **Thirty seconds**, measured from the moment the countdown ran out rather
/// than from the start of the job, so the quantity the bound controls is the one
/// the user chose: how long past "15 minutes" a vault may still be open. The
/// shortest auto-lock offered is one minute, so the worst overrun this permits
/// is half of it; and the operation it bounds is one Argon2id derivation and a
/// decode, which is under a second on a desk machine and a few seconds on the
/// weakest ARM64 tablet the Store reaches. A job still running after thirty
/// seconds is not a job about to finish.
pub const MAX_LOCK_DEFERRAL: Duration = Duration::from_secs(30);

/// Counts down from the moment the vault was unlocked.
pub struct AutoLockTimer {
    /// When the countdown started — the unlock, or the last timeout change.
    started_at: Instant,
    timeout: Duration,
}

impl AutoLockTimer {
    /// Creates a timer with the default 15-minute timeout.
    #[must_use]
    pub fn new() -> Self {
        Self::new_with_minutes(15)
    }

    /// Creates a timer with a configurable timeout in minutes.
    ///
    /// The countdown starts now: this is called on unlock, and again when the
    /// user commits a new timeout in Settings.
    ///
    /// `u16`, because the longest offered timeout is 8 hours — 480 minutes,
    /// which does not fit a byte.
    #[must_use]
    pub fn new_with_minutes(minutes: u16) -> Self {
        Self {
            started_at: Instant::now(),
            timeout: Duration::from_secs(u64::from(minutes) * 60),
        }
    }

    /// Returns `true` once the full timeout has elapsed since the vault opened.
    #[must_use]
    pub fn should_lock(&self) -> bool {
        self.started_at.elapsed() >= self.timeout
    }

    /// A timer whose countdown has already run out.
    ///
    /// Tests only, and it exists so the deferral rules around a background job
    /// can be exercised without a test that sleeps for a minute.
    #[cfg(test)]
    #[must_use]
    pub(crate) fn expired_for_test() -> Self {
        Self {
            started_at: Instant::now(),
            timeout: Duration::ZERO,
        }
    }

    /// How long the countdown has been past its deadline, saturating at zero
    /// before it.
    ///
    /// `M-10`'s clock. The mirror of [`Self::time_until_lock`], and measured on
    /// the same monotonic `Instant` for the same reason: a bound an attacker
    /// could widen by changing the system clock would not be a bound. Reading it
    /// changes nothing — there is no operation on this timer that puts time back
    /// on it.
    #[must_use]
    pub fn overdue_by(&self) -> Duration {
        self.started_at.elapsed().saturating_sub(self.timeout)
    }

    /// A timer whose countdown ran out `overdue` ago.
    ///
    /// Tests only, and it exists for the same reason [`Self::expired_for_test`]
    /// does: `M-10`'s bound is thirty seconds of real time, and a test that
    /// waited for it would be a test nobody runs.
    #[cfg(test)]
    #[must_use]
    pub(crate) fn overdue_for_test(overdue: Duration) -> Self {
        Self {
            started_at: Instant::now()
                .checked_sub(overdue)
                .unwrap_or_else(Instant::now),
            timeout: Duration::ZERO,
        }
    }

    /// F17 — how long remains before the vault auto-locks.
    ///
    /// Saturates at zero once the threshold has passed, so callers can render
    /// the countdown without handling a negative duration.
    #[must_use]
    pub fn time_until_lock(&self) -> Duration {
        self.timeout.saturating_sub(self.started_at.elapsed())
    }
}

impl Default for AutoLockTimer {
    fn default() -> Self {
        Self::new()
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_timer_does_not_lock() {
        let timer = AutoLockTimer::new();
        assert!(!timer.should_lock(), "fresh timer must not trigger lock");
    }

    /// The whole point of the change: the countdown runs from the unlock, so
    /// there is no operation on the timer that can put time back on it. Reading
    /// it repeatedly — which is what a busy UI does — only ever shortens it.
    #[test]
    fn nothing_a_running_timer_does_puts_time_back_on_it() {
        let timer = AutoLockTimer::new();
        let first = timer.time_until_lock();
        std::thread::sleep(Duration::from_millis(20));
        let second = timer.time_until_lock();
        std::thread::sleep(Duration::from_millis(20));
        let third = timer.time_until_lock();
        assert!(second < first, "the countdown must not go back up");
        assert!(third < second, "the countdown must not go back up");
    }

    /// A timer with no time on it locks straight away, which is what makes the
    /// countdown a real ceiling rather than a suggestion.
    #[test]
    fn a_zero_minute_timeout_locks_immediately() {
        let timer = AutoLockTimer::new_with_minutes(0);
        assert!(timer.should_lock());
        assert_eq!(timer.time_until_lock(), Duration::ZERO);
    }

    /// Only a fresh timer restarts the countdown — that is the unlock, or a new
    /// timeout committed in Settings.
    #[test]
    fn a_new_timer_restarts_the_countdown() {
        let old = AutoLockTimer::new();
        std::thread::sleep(Duration::from_millis(20));
        let fresh = AutoLockTimer::new();
        assert!(
            fresh.time_until_lock() > old.time_until_lock(),
            "replacing the timer is the only way the countdown starts again"
        );
    }

    #[test]
    fn the_timeout_comes_from_the_minutes_it_was_built_with() {
        for minutes in [1_u16, 5, 15, 30, 60, 240, 480] {
            let timer = AutoLockTimer::new_with_minutes(minutes);
            let full = Duration::from_secs(u64::from(minutes) * 60);
            let remaining = timer.time_until_lock();
            assert!(remaining <= full);
            assert!(
                remaining + Duration::from_secs(1) > full,
                "a brand-new {minutes} minute timer must report close to {full:?}"
            );
        }
    }

    // ── F17: countdown ────────────────────────────────────────────────────────

    #[test]
    fn fresh_timer_counts_down_from_the_full_timeout() {
        let timer = AutoLockTimer::new();
        let remaining = timer.time_until_lock();
        assert!(remaining <= AUTO_LOCK_TIMEOUT);
        assert!(
            remaining + Duration::from_secs(1) > AUTO_LOCK_TIMEOUT,
            "a brand-new timer must report close to the full timeout"
        );
    }

    #[test]
    fn time_until_lock_shrinks_as_time_passes() {
        let timer = AutoLockTimer::new();
        let first = timer.time_until_lock();
        std::thread::sleep(Duration::from_millis(20));
        assert!(
            timer.time_until_lock() < first,
            "remaining time must decrease"
        );
    }

    #[test]
    fn the_default_timer_matches_new() {
        let default = AutoLockTimer::default();
        assert!(!default.should_lock());
        assert!(default.time_until_lock() + Duration::from_secs(1) > AUTO_LOCK_TIMEOUT);
    }

    /// The constant is written in minutes, so this states the same quantity in
    /// seconds — which is what makes it an assertion rather than a restatement.
    /// `clippy::duration_suboptimal_units` would have it say `from_mins(15)`,
    /// at which point it would compare the constant's definition with itself
    /// and check nothing at all.
    #[test]
    #[allow(clippy::duration_suboptimal_units)]
    fn constant_is_fifteen_minutes() {
        assert_eq!(AUTO_LOCK_TIMEOUT, Duration::from_secs(900));
    }

    #[test]
    fn countdown_advances_with_real_time() {
        let timer = AutoLockTimer::new();
        std::thread::sleep(Duration::from_millis(10));
        assert!(
            timer.time_until_lock() <= AUTO_LOCK_TIMEOUT.saturating_sub(Duration::from_millis(10)),
            "the countdown must advance with real time"
        );
    }
    // ── The clock every countdown reads ──────────────────────────────────────

    /// [`AutoLockTimer`] measures with a monotonic [`Instant`], not a wall clock.
    ///
    /// SECURITY: the distinction is the whole reason `started_at` is an `Instant`.
    /// `Instant` is monotonic and has no timezone, no daylight-saving step and no
    /// relation to what the operating system thinks the date is, so nothing a user
    /// or an attacker does to the system clock can extend or shorten the wait —
    /// not moving it forward to make the vault lock early, and not moving it back
    /// to keep an unlocked vault open past its timeout.
    ///
    /// Asserted on the type rather than by moving a clock, which a test cannot do:
    /// `Instant::elapsed` is the only thing `should_lock` and `time_until_lock`
    /// consult, and an `Instant` cannot be compared with a wall-clock time at all.
    /// What this pins is that it is still that type — a change to
    /// `chrono::Utc::now()` would compile and would pass every other test in this
    /// module.
    #[test]
    fn the_autolock_countdown_is_measured_on_a_monotonic_clock() {
        let timer = AutoLockTimer::new_with_minutes(1);
        // The field is an `Instant`: this only compiles while that is true.
        let started_at: Instant = timer.started_at;
        assert!(started_at.elapsed() < Duration::from_secs(1));

        // …and the countdown it drives moves with elapsed real time.
        let before = timer.time_until_lock();
        std::thread::sleep(Duration::from_millis(10));
        assert!(timer.time_until_lock() < before);
    }

    /// No security countdown, throttle or replay window reads a timezone.
    ///
    /// SECURITY: this is the invariant the display-timezone setting was removed
    /// without touching, and it was true before that removal too — the offset was
    /// only ever read by `dialogs::display_time`, which renders dates on the note
    /// titlebar and in Vault Info and decides nothing.
    ///
    /// The four modules scanned are the ones that own a time-based protection:
    /// this one (the auto-lock countdown, `Instant`), `security::attempts` (the
    /// persisted lockout, Unix seconds in UTC), `security::clipboard` (the
    /// 30-second auto-clear, `Instant`) and `backup::secure_exchange` (the ±7-day
    /// `.agasec` replay window, Unix seconds in UTC). None may consult local time:
    /// a timezone-aware countdown would be a countdown an attacker can move by
    /// changing a setting in Windows, and one whose length would change twice a
    /// year on its own.
    ///
    /// Read off the source, because there is no runtime signal for it: a timer
    /// that read `chrono::Local` would compile and would pass, and this is what
    /// notices. `chrono::Local` is expected in exactly one production file —
    /// `ui/dialogs.rs`, which is where `display_time` lives.
    #[test]
    fn no_security_timer_reads_a_timezone() {
        // Built by concatenation on purpose: written out whole, the needle would
        // match this file and make the scanner find itself.
        let needle = concat!("chrono::", "Local");
        let short = concat!("Local", "::now");

        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let reads_local = |rel: &str| -> bool {
            let source = std::fs::read_to_string(root.join(rel))
                .unwrap_or_else(|e| panic!("cannot read {rel}: {e}"));
            source.lines().any(|line| {
                // Whole-line comments are prose about a timezone, not a read of
                // one. A trailing comment still counts: the scanner errs towards
                // flagging.
                let trimmed = line.trim_start();
                if trimmed.starts_with("//")
                    || trimmed.starts_with("/*")
                    || trimmed.starts_with('*')
                {
                    return false;
                }
                line.contains(needle) || line.contains(short)
            })
        };

        for module in [
            "security/autolock.rs",
            "security/attempts.rs",
            "security/clipboard.rs",
            "backup/secure_exchange.rs",
        ] {
            assert!(
                !reads_local(module),
                "{module} reads local time. Every countdown, throttle and replay \
                 window in this application is measured on a monotonic `Instant` \
                 or on Unix seconds, which are UTC. A timezone-aware one could be \
                 moved by a Windows setting and would change length twice a year."
            );
        }

        // …and the one place that does read it is the one place that renders a
        // date for a person to look at.
        assert!(
            reads_local("ui/dialogs.rs"),
            "`display_time` no longer renders in this machine's local time"
        );
    }
}
