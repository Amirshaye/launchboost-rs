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


/// Set a conservative global cap on simultaneous priority leases. Smaller
/// CPUs have fewer independent scheduling slots to spare.
pub(crate) fn lease_slots(logical_cpus: usize) -> usize {
    (logical_cpus / 4).clamp(1,4)
}

/// Counter resets, suspend/resume and malformed deltas are not CPU pressure.
/// Do integer arithmetic wide enough to tolerate long sampling gaps.
pub(crate) fn cpu_busy(previous: (u64,u64), current: (u64,u64)) -> bool {
    let (Some(idle),Some(total))=(current.0.checked_sub(previous.0),current.1.checked_sub(previous.1)) else { return false; };
    total>0 && u128::from(idle)*100 <= u128::from(total)*35
}

/// A short rolling contention gate; a delayed, missing or malformed CPU
/// sample must never extend a lease. Following a gap, establish a fresh
/// baseline before considering another boost.
#[derive(Default)]
pub(crate) struct PressureGate {
    previous: Option<(Duration,(u64,u64))>,
    last_busy: Option<Duration>,
}
impl PressureGate {
    pub(crate) fn update(&mut self, now: Duration, counters: Option<(u64,u64)>) -> bool {
        let old=self.previous.take();
        self.previous=counters.map(|c|(now,c));
        let valid=old.zip(counters).filter(|((at,p),c)| {
            now.checked_sub(*at).is_some_and(|elapsed|!elapsed.is_zero() && elapsed<=Duration::from_millis(500))
                && c.1.checked_sub(p.1).is_some_and(|total|total>0 &&
                    c.0.checked_sub(p.0).is_some_and(|idle|idle<=total))
        });
        let Some(((_,p),c))=valid else {self.last_busy=None;return false;};
        if cpu_busy(p,c) {self.last_busy=Some(now);}
        self.last_busy.is_some_and(|at|now.checked_sub(at).is_some_and(|age|age<Duration::from_millis(600)))
    }
}

/// During sustained contention without a new launch or active lease,
/// tolerate at most 100 ms between scans instead of 50 ms. Return to the
/// faster cadence immediately on evidence of a launch, and leave the
/// idle-system cadence unchanged. This is a bounded experimental tradeoff,
/// not an assertion that any application will launch faster.
pub(crate) fn scan_interval_ms(busy:bool,active:usize,quiet_for:Duration)->u64{
    if !busy{160}
    else if active!=0||quiet_for<Duration::from_secs(1){50}
    else{100}
}

/// A direct foreground observation may cover a brokered app whose parent
/// is not a recent shell root. Still require an exact new process in a
/// complete snapshot; the Windows layer verifies birth/logon/handle again.
pub(crate) fn new_foreground(pid:u32,self_pid:u32,parent:u32,known:bool,present:bool)->bool{
    pid!=0&&pid!=self_pid&&parent!=0&&parent!=self_pid&&!known&&present
}

/// Visit a bounded number of generations of an unordered process snapshot.
/// A visitor returns true when its parent is an already verified live root;
/// false leaves the candidate available for the next pass.
pub(crate) fn visit_launch_tree(mut candidates: Vec<(u32,u32)>, mut visit: impl FnMut(u32,u32)->bool) {
    for _ in 0..8 {
        let before=candidates.len();
        candidates.retain(|&(pid,parent)| !visit(pid,parent));
        if candidates.is_empty() || candidates.len()==before { break; }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scan_cadence_keeps_active_and_recent_launches_fast(){
        let ms=Duration::from_millis;
        assert_eq!(scan_interval_ms(false,0,ms(99999)),160);
        assert_eq!(scan_interval_ms(true,0,ms(999)),50);
        assert_eq!(scan_interval_ms(true,0,ms(1000)),100);
        assert_eq!(scan_interval_ms(true,4,ms(99999)),50);
        assert_eq!(scan_interval_ms(true,0,ms(0)),50);
    }
    #[test]
    fn short_probation_and_early_release() {
        assert!(retain(Duration::from_secs(1), true, SAMPLE, Some(0)));
        assert!(!retain(MIN_LEASE, false, SAMPLE, Some(9_000_000)));
        assert!(!retain(MIN_LEASE, true, SAMPLE, Some(499_999)));
        assert!(retain(MIN_LEASE, true, SAMPLE, Some(500_000)));
    }
    #[test]
    fn bounded_slots_for_slow_and_fast_cpus() {
        for (cpu,expected) in [(0,1),(2,1),(4,1),(8,2),(12,3),(16,4),(24,4),(128,4)] {
            assert_eq!(lease_slots(cpu),expected);
        }
    }
    #[test]
    fn rejects_reset_and_supports_large_deltas() {
        assert!(cpu_busy((100,200),(135,300)));
        assert!(!cpu_busy((100,200),(136,300)));
        assert!(!cpu_busy((100,200),(0,300)));
        assert!(!cpu_busy((100,200),(100,199)));
        assert!(!cpu_busy((0,0),(0,0)));
        assert!(cpu_busy((0,0),(0,u64::MAX)));
    }
    #[test]
    fn pressure_gate_rejects_stale_missing_and_invalid_counters() {
        let mut gate=PressureGate::default();
        let ms=Duration::from_millis;
        assert!(!gate.update(ms(0),Some((0,100))));
        assert!(gate.update(ms(160),Some((10,200))));
        assert!(!gate.update(ms(800),Some((10,300)))); // stalled monitor
        assert!(gate.update(ms(960),Some((20,400))));
        assert!(!gate.update(ms(1010),None)); // missing sample
        assert!(!gate.update(ms(1060),Some((20,500))));
        assert!(gate.update(ms(1110),Some((30,600))));
        assert!(!gate.update(ms(1160),Some((500,650)))); // impossible idle delta
        assert!(!gate.update(ms(1210),Some((500,600)))); // reset
        assert!(gate.update(ms(1260),Some((505,700))));
        assert!(gate.update(ms(1420),Some((605,800)))); // short idle hysteresis
        assert!(!gate.update(ms(1860),Some((705,900))));
    }
    #[test]
    fn brokered_foreground_must_be_new_present_and_not_own_child(){
        assert!(new_foreground(42,1,7,false,true));
        assert!(!new_foreground(42,1,7,true,true));
        assert!(!new_foreground(42,1,7,false,false));
        assert!(!new_foreground(42,1,1,false,true));
        assert!(!new_foreground(1,1,7,false,true));
        assert!(!new_foreground(42,1,0,false,true));
    }
    #[test]
    fn resolves_child_before_parent_without_unrelated_processes() {
        let mut roots=std::collections::HashSet::from([1]);
        let mut visited=Vec::new();
        visit_launch_tree(vec![(4,3),(3,2),(2,1),(8,9),(9,8),(10,100)], |pid,parent| {
            if roots.contains(&parent) { roots.insert(pid); visited.push(pid); true } else { false }
        });
        assert_eq!(visited,vec![2,3,4]);
    }
    #[test]
    fn generation_bound_holds() {
        let mut root=1;
        visit_launch_tree((2..=20).rev().map(|pid|(pid,pid-1)).collect(), |pid,parent| {
            if parent==root {root=pid;true} else {false}
        });
        assert_eq!(root,9);
    }
    #[test]
    fn bounded_and_fail_closed() {
        assert!(retain(Duration::from_secs(11), true, SAMPLE, Some(5_000_000)));
        assert!(!retain(MAX_LEASE, true, SAMPLE, Some(u64::MAX)));
        assert!(!retain(MIN_LEASE, true, SAMPLE, None));
        assert!(retain(MIN_LEASE, true, Duration::from_millis(499), None));
    }
}
