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
    if elapsed < SAMPLE { return true; }
    // Probation is a minimum lease when observations are valid, not permission
    // to retain a lease on a reset or an excessively delayed CPU observation.
    if elapsed > SAMPLE * 2 { return false; }
    let Some(ticks)=cpu else {return false;};
    age < MIN_LEASE || u128::from(ticks) >= elapsed.as_nanos() / 1000
}


/// A failed native priority query is not evidence that we still own
/// the priority. Release/retry restoration without discarding the lease.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PriorityObservation { Owned, Changed, Unknown }
pub(crate) fn priority_observation(class: u32, owned_class: u32) -> PriorityObservation {
    if class == 0 { PriorityObservation::Unknown }
    else if class == owned_class { PriorityObservation::Owned }
    else { PriorityObservation::Changed }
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

/// A brokered app can be present in several scans before becoming the
/// foreground owner. Permit only a fresh exact identity, not an established
/// process selected by the user later. Each verified launch gets one
/// admission attempt, regardless of which route discovered it first.
pub(crate) const FRESH_TICKS:u64=10_000_000;
const MAX_ATTEMPTS:usize=256;
#[derive(Default)]
pub(crate) struct RecentAttempts {
    seen:std::collections::HashSet<(u32,u64)>,
}
impl RecentAttempts {
    pub(crate) fn prune(&mut self,now:u64){
        self.seen.retain(|&(_,born)|now.checked_sub(born).is_some_and(|age|age<=FRESH_TICKS));
    }
    pub(crate) fn fresh_foreground(&self,pid:u32,self_pid:u32,parent:u32,born:u64,start:u64,now:u64)->bool{
        pid!=0&&pid!=self_pid&&parent!=0&&parent!=self_pid&&born>=start
            &&now.checked_sub(born).is_some_and(|age|age<=FRESH_TICKS)
            &&self.seen.len()<MAX_ATTEMPTS&&!self.seen.contains(&(pid,born))
    }
    pub(crate) fn claim(&mut self,pid:u32,born:u64,now:u64)->bool{
        if !now.checked_sub(born).is_some_and(|age|age<=FRESH_TICKS)||self.seen.len()>=MAX_ATTEMPTS{return false;}
        self.seen.insert((pid,born))
    }
}

/// Avoid rebuilding the PID membership set when the complete snapshot
/// contains the exact same ordered sequence. A reorder or any entry change
/// falls back to the full membership comparison, not probabilistic hashing.
pub(crate) fn same_pid_sequence(previous:&[u32],current:impl ExactSizeIterator<Item=u32>)->bool {
    previous.len()==current.len() && previous.iter().copied().eq(current)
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
    fn short_probation_and_early_release() {
        assert!(retain(Duration::from_secs(1), true, SAMPLE, Some(0)));
        assert!(!retain(MIN_LEASE, false, SAMPLE, Some(9_000_000)));
        assert!(!retain(MIN_LEASE, true, SAMPLE, Some(499_999)));
        assert!(retain(MIN_LEASE, true, SAMPLE, Some(500_000)));
    }
    #[test]
    fn probation_never_overrides_missing_reset_or_stale_sample() {
        let age=Duration::from_secs(1);
        assert!(retain(age,true,SAMPLE,Some(0)));
        assert!(!retain(age,true,SAMPLE,None));
        assert!(!retain(age,true,SAMPLE*2+Duration::from_millis(1),Some(u64::MAX)));
        assert!(!retain(Duration::from_secs(3),true,SAMPLE*2+Duration::from_millis(1),Some(u64::MAX)));
        assert!(retain(age,true,SAMPLE-Duration::from_millis(1),None)); // not due yet
    }
    #[test]
    fn unknown_priority_stops_retention_without_assuming_external_change() {
        use PriorityObservation::*;
        assert_eq!(priority_observation(0,0x8000),Unknown);
        assert_eq!(priority_observation(0x8000,0x8000),Owned);
        assert_eq!(priority_observation(0x4000,0x8000),Changed);
        assert_eq!(priority_observation(0x20,0x8000),Changed);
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
    fn brokered_foreground_can_be_seen_before_focus_but_never_retry(){
        let mut h=RecentAttempts::default();
        let now=100+FRESH_TICKS/2;
        assert!(h.fresh_foreground(42,1,7,100,99,now));
        assert!(!h.fresh_foreground(42,1,7,98,99,now));
        assert!(!h.fresh_foreground(42,1,7,now+1,99,now));
        assert!(!h.fresh_foreground(42,1,1,100,99,now));
        assert!(!h.fresh_foreground(1,1,7,100,99,now));
        assert!(!h.fresh_foreground(42,1,0,100,99,now));
        assert!(h.claim(42,100,now)); // ancestry or direct admission
        assert!(!h.claim(42,100,now));
        assert!(!h.fresh_foreground(42,1,7,100,99,now));
        assert!(h.fresh_foreground(42,1,7,101,99,now)); // real PID reuse
        h.prune(100+FRESH_TICKS+1);
        assert!(h.seen.is_empty());
        assert!(!h.fresh_foreground(42,1,7,100,99,100+FRESH_TICKS+1));
    }
    #[test]
    fn admission_attempts_fail_closed_at_bound(){
        let mut h=RecentAttempts::default();
        for pid in 1..=MAX_ATTEMPTS as u32{assert!(h.claim(pid,100,101));}
        assert!(!h.fresh_foreground(999,1,7,100,99,101));
        assert!(!h.claim(999,100,101));
        h.prune(100+FRESH_TICKS+1);
        assert!(h.claim(999,100+FRESH_TICKS+1,100+FRESH_TICKS+1));
    }
    #[test]
    fn exact_snapshot_sequence_never_hides_new_or_reordered_pid(){
        let old=[1,4,8,12];
        assert!(same_pid_sequence(&old,old.into_iter()));
        for next in [vec![1,4,12,8],vec![1,4,8,16],vec![1,4,8],vec![1,4,8,12,16],vec![1,4,8,8]] {
            assert!(!same_pid_sequence(&old,next.into_iter()));
        }
        assert!(same_pid_sequence(&[],[].into_iter()));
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
