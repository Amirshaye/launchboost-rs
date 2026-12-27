//! Pure bounded lease policy, shared by Windows monitor and portable tests.
//! No I/O or priority changes take place here.
use std::time::Duration;

pub(crate) const MIN_LEASE: Duration = Duration::from_secs(2);
pub(crate) const MAX_LEASE: Duration = Duration::from_secs(12);
pub(crate) const SAMPLE: Duration = Duration::from_millis(500);

/// Windows process CPU time is in 100ns ticks. A process using less than
/// 10% of one logical CPU in the preceding sample is unlikely to benefit
/// from retaining elevated CPU scheduling priority. Do not equate this
/// with readiness: sleeping, disk-bound and network-bound launches may
/// still be working. Never extend on missing or regressing counters.
pub(crate) fn retain(age: Duration, loaded: bool, elapsed: Duration, cpu: Option<u64>) -> bool {
    if age >= MAX_LEASE || !loaded {
        return false;
    }
    if age < MIN_LEASE || elapsed < SAMPLE {
        return true;
    }
    cpu.is_some_and(|ticks| u128::from(ticks) >= elapsed.as_nanos() / 1000)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn short_probation_and_early_release() {
        assert!(retain(Duration::from_secs(1), true, SAMPLE, Some(0)));
        assert!(!retain(MIN_LEASE, false, SAMPLE, Some(9_000_000)));
        assert!(!retain(MIN_LEASE, true, SAMPLE, Some(499_999)));
        assert!(retain(MIN_LEASE, true, SAMPLE, Some(500_000)));
    }
    #[test]
    fn bounded_and_fail_closed() {
        assert!(retain(Duration::from_secs(11), true, SAMPLE, Some(5_000_000)));
        assert!(!retain(MAX_LEASE, true, SAMPLE, Some(u64::MAX)));
        assert!(!retain(MIN_LEASE, true, SAMPLE, None));
        assert!(retain(MIN_LEASE, true, Duration::from_millis(499), None));
    }
}
