//! When the next background check may run (UI-13 D6). Pure: times are unix seconds.

use std::time::Duration;

/// At most one background request per this long.
pub const INTERVAL: Duration = Duration::from_secs(4 * 60 * 60);
/// First background check after launch.
pub const INITIAL_DELAY: Duration = Duration::from_secs(60);
/// A `x-ratelimit-reset` further away than this is not believed.
pub const MAX_RESET: Duration = Duration::from_secs(24 * 60 * 60);

/// A rate-limit reset time, never more than 24 h from `now`.
pub fn clamp_reset(now: u64, reset: u64) -> u64 {
    reset.min(now.saturating_add(MAX_RESET.as_secs()))
}

/// When a limit ends: the later of `reset` and `now + retry_after`, clamped like a reset.
/// `None` when neither is given or that time is not in the future.
pub fn limited_until(now: u64, reset: Option<u64>, retry_after: Option<u64>) -> Option<u64> {
    let retry = retry_after.map(|secs| now.saturating_add(secs));
    retry
        .max(reset)
        .map(|at| clamp_reset(now, at))
        .filter(|at| *at > now)
}

/// How long until a background check is allowed: 4 h after the last attempt, and not before the
/// rate-limit reset. Zero means now. All arithmetic saturates; the inputs are not trusted.
pub fn due(now: u64, last: Option<u64>, reset: Option<u64>) -> Duration {
    // A last attempt in the future (the clock moved back) waits one interval, not more.
    let by_last = last.map_or(0, |last| {
        last.min(now)
            .saturating_add(INTERVAL.as_secs())
            .saturating_sub(now)
    });
    let by_reset = reset.map_or(0, |reset| clamp_reset(now, reset).saturating_sub(now));
    Duration::from_secs(by_last.max(by_reset))
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 1_800_000_000;

    #[test]
    fn test_due_waits_four_hours_from_the_last_attempt() {
        assert_eq!(
            due(NOW, Some(NOW - 3600), None),
            Duration::from_secs(3 * 3600)
        );
        assert_eq!(due(NOW, Some(NOW - 5 * 3600), None), Duration::ZERO);
        assert_eq!(due(NOW, None, None), Duration::ZERO);
    }

    #[test]
    fn test_due_waits_for_the_rate_limit_reset() {
        assert_eq!(due(NOW, None, Some(NOW + 600)), Duration::from_secs(600));
        // A reset in the past asks for nothing; the 4 h rule still applies.
        assert_eq!(due(NOW, None, Some(NOW - 5)), Duration::ZERO);
        assert_eq!(
            due(NOW, Some(NOW), Some(NOW + 600)),
            Duration::from_secs(4 * 3600)
        );
    }

    #[test]
    fn test_limited_until_reads_the_reset() {
        assert_eq!(
            limited_until(1800000000, Some(1800000600), None),
            Some(1800000600)
        );
    }

    #[test]
    fn test_limited_until_takes_the_later_of_reset_and_retry_after() {
        assert_eq!(limited_until(NOW, None, Some(90)), Some(NOW + 90));
        assert_eq!(limited_until(NOW, Some(NOW + 60), Some(90)), Some(NOW + 90));
        assert_eq!(
            limited_until(NOW, Some(NOW + 600), Some(90)),
            Some(NOW + 600)
        );
    }

    #[test]
    fn test_limited_until_drops_a_time_that_is_not_in_the_future() {
        assert_eq!(limited_until(NOW, Some(NOW - 5), None), None);
        assert_eq!(limited_until(NOW, Some(NOW), None), None);
        assert_eq!(limited_until(NOW, None, None), None);
    }

    #[test]
    fn test_limited_until_clamps_a_huge_retry_after_without_panic() {
        assert_eq!(limited_until(NOW, None, Some(u64::MAX)), Some(NOW + 86400));
    }

    #[test]
    fn test_huge_reset_is_clamped_to_24_hours_without_panic() {
        assert_eq!(due(NOW, None, Some(u64::MAX)), MAX_RESET);
        assert_eq!(clamp_reset(NOW, u64::MAX), NOW + 24 * 3600);
        assert_eq!(clamp_reset(u64::MAX, u64::MAX), u64::MAX);
        // Last attempt in the future (clock moved back): wait at most one interval.
        assert_eq!(due(NOW, Some(u64::MAX), None), INTERVAL);
        // No overflow panic at the end of time.
        let _ = due(u64::MAX, Some(u64::MAX), Some(u64::MAX));
    }
}
