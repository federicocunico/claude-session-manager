//! Waiting for a stable desktop after login before restoring sessions.

use std::time::Duration;

/// How long the monitor configuration must stay unchanged.
pub const STABLE_FOR: Duration = Duration::from_secs(3);

/// Decision for one observation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Readiness {
    Wait,
    /// Ready; `timed_out` is true if the upper bound was reached first.
    Ready {
        timed_out: bool,
    },
}

/// Tracks observations of (shell ready, monitor fingerprint) over time.
///
/// Ready when the minimum delay has passed, the shell (taskbar) exists and
/// the fingerprint has not changed for [`STABLE_FOR`]; or, regardless, when
/// `max_wait` has elapsed.
#[derive(Debug, Clone)]
pub struct ReadinessTracker {
    min_delay: Duration,
    max_wait: Duration,
    last_fp: Option<String>,
    stable_since: Duration,
}

impl ReadinessTracker {
    pub fn new(min_delay: Duration, max_wait: Duration) -> Self {
        Self {
            min_delay,
            max_wait: max_wait.max(min_delay),
            last_fp: None,
            stable_since: Duration::ZERO,
        }
    }

    /// Feeds an observation taken `elapsed` after the start.
    pub fn observe(
        &mut self,
        elapsed: Duration,
        shell_ready: bool,
        fingerprint: &str,
    ) -> Readiness {
        if self.last_fp.as_deref() != Some(fingerprint) {
            self.last_fp = Some(fingerprint.to_string());
            self.stable_since = elapsed;
        }
        if elapsed >= self.max_wait {
            return Readiness::Ready { timed_out: true };
        }
        let stable = elapsed.saturating_sub(self.stable_since) >= STABLE_FOR;
        if elapsed >= self.min_delay && shell_ready && stable {
            Readiness::Ready { timed_out: false }
        } else {
            Readiness::Wait
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(n: u64) -> Duration {
        Duration::from_secs(n)
    }

    #[test]
    fn waits_for_min_delay_shell_and_stable_monitors() {
        let mut r = ReadinessTracker::new(s(10), s(60));
        assert_eq!(r.observe(s(0), false, "two"), Readiness::Wait);
        // Third monitor shows up after 6 s.
        assert_eq!(r.observe(s(6), true, "three"), Readiness::Wait);
        assert_eq!(r.observe(s(8), true, "three"), Readiness::Wait);
        // 10 s passed and stable since 6 s (≥ 3 s).
        assert_eq!(
            r.observe(s(10), true, "three"),
            Readiness::Ready { timed_out: false }
        );
    }

    #[test]
    fn change_after_min_delay_restarts_stability_window() {
        let mut r = ReadinessTracker::new(s(2), s(60));
        r.observe(s(0), true, "a");
        assert_eq!(r.observe(s(11), true, "b"), Readiness::Wait);
        assert_eq!(r.observe(s(13), true, "b"), Readiness::Wait);
        assert_eq!(
            r.observe(s(14), true, "b"),
            Readiness::Ready { timed_out: false }
        );
    }

    #[test]
    fn missing_shell_blocks_until_timeout() {
        let mut r = ReadinessTracker::new(s(1), s(20));
        assert_eq!(r.observe(s(15), false, "a"), Readiness::Wait);
        assert_eq!(
            r.observe(s(20), false, "a"),
            Readiness::Ready { timed_out: true }
        );
    }

    #[test]
    fn max_wait_never_below_min_delay() {
        let mut r = ReadinessTracker::new(s(30), s(5));
        assert_eq!(r.observe(s(10), true, "a"), Readiness::Wait);
        assert_eq!(
            r.observe(s(30), true, "a"),
            Readiness::Ready { timed_out: true }
        );
    }
}
