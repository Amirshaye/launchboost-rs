//! Live Boost for Windows. No registry entries, injection or executable lists.
//! Observe new interactive children during contention. Own each priority change
//! through a process HANDLE, never through a PID that could later be recycled.
use std::collections::{HashMap, HashSet};
use crate::{live_policy,render_policy,usage_learning::{UsageHistory,LearningSwitch}};
pub use crate::usage_learning::Suggestion;
use std::mem::{size_of, zeroed};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

type Handle = isize;
const NORMAL: u32 = 0x20;
const ABOVE: u32 = 0x8000;
const RECENT: Duration = Duration::from_secs(3);
const MAX_ROOTS: usize = 64;
const WAIT_TIMEOUT: u32 = 258;
const QUERY_SYNC: u32 = 0x101000;

#[repr(C)]
struct Entry {
    size: u32, usage: u32, pid: u32, heap: usize, module: u32, threads: u32,
    parent: u32, base_priority: i32, flags: u32, name: [u16; 260],
}
#[repr(C)]
#[derive(Default, Copy, Clone)]
struct FileTime { low: u32, high: u32 }
impl FileTime {
    fn ticks(self) -> u64 { u64::from(self.low) | (u64::from(self.high) << 32) }
}

#[link(name = "kernel32")]
extern "system" {
    fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> Handle;
    fn Process32FirstW(snapshot: Handle, entry: *mut Entry) -> i32;
    fn Process32NextW(snapshot: Handle, entry: *mut Entry) -> i32;
    fn OpenProcess(access: u32, inherit: i32, pid: u32) -> Handle;
    fn QueryFullProcessImageNameW(process:Handle,flags:u32,path:*mut u16,size:*mut u32)->i32;
    fn GetProcessTimes(h: Handle, born: *mut FileTime, end: *mut FileTime, kernel: *mut FileTime, user: *mut FileTime) -> i32;
    fn GetPriorityClass(h: Handle) -> u32;
    fn SetPriorityClass(h: Handle, class: u32) -> i32;
    fn CloseHandle(h: Handle) -> i32;
    fn GetActiveProcessorGroupCount()->u16;
    fn GetSystemTimes(idle: *mut FileTime, kernel: *mut FileTime, user: *mut FileTime) -> i32;
    fn GetSystemTimePreciseAsFileTime(t: *mut FileTime);
    fn WaitForSingleObject(h: *mut std::ffi::c_void, ms: u32) -> u32;
}
#[link(name = "advapi32")]
extern "system" {
    fn OpenProcessToken(h: Handle, access: u32, token: *mut Handle) -> i32;
    fn GetTokenInformation(h: Handle, class: u32, data: *mut std::ffi::c_void, size: u32, len: *mut u32) -> i32;
}
#[link(name = "user32")]
extern "system" {
    fn GetForegroundWindow() -> Handle;
    fn GetShellWindow() -> Handle;
    fn GetWindowThreadProcessId(window: Handle, pid: *mut u32) -> u32;
}
struct Owned(Handle);
impl Drop for Owned {
    fn drop(&mut self) { unsafe { CloseHandle(self.0); } }
}
impl Owned {
    fn alive(&self) -> bool {
        unsafe { WaitForSingleObject(self.0 as *mut _,0) == WAIT_TIMEOUT }
    }
}

/// A root is the actual process object, not just a reusable PID. Keep a
/// query-only handle to the shell/foreground/launcher and verify its birth.
struct Root { process: Arc<Owned>, created: u64, seen: Instant }
impl Root {
    fn capture(pid: u32, account: (u64,u32,u32), now: Instant) -> Option<Self> {
        if pid == 0 { return None; }
        let h = unsafe { OpenProcess(QUERY_SYNC,0,pid) };
        if h == 0 { return None; }
        let process = Arc::new(Owned(h));
        if !process.alive() || logon(h) != Some(account) { return None; }
        let created = born(h)?;
        Some(Self { process, created, seen: now })
    }
}

fn clock() -> u64 {
    let mut t = FileTime::default();
    unsafe { GetSystemTimePreciseAsFileTime(&mut t); }
    t.ticks()
}
fn born(h: Handle) -> Option<u64> {
    let [mut a,mut b,mut c,mut d] = [FileTime::default(); 4];
    // SAFETY: four independent, initialized FILETIME outputs.
    (unsafe { GetProcessTimes(h,&mut a,&mut b,&mut c,&mut d) } != 0).then_some(a.ticks())
}
pub(crate) fn cpu_time(h: Handle) -> Option<u64> {
    let [mut a,mut b,mut k,mut u] = [FileTime::default(); 4];
    (unsafe { GetProcessTimes(h,&mut a,&mut b,&mut k,&mut u) } != 0)
        .then(|| k.ticks().saturating_add(u.ticks()))
}
fn usage() -> Option<(u64,u64)> {
    let [mut i,mut k,mut u] = [FileTime::default(); 3];
    if unsafe { GetSystemTimes(&mut i,&mut k,&mut u) } == 0 {return None;}
    Some((i.ticks(),k.ticks().checked_add(u.ticks())?))
}
/// Take an independent read-only whole-system CPU sample before a guided
/// trial. Do not count this observation as launch or preparation time.
pub fn guided_prelaunch_cpu()->Option<f64>{
    if unsafe{GetActiveProcessorGroupCount()}!=1{return None;}
    let started=Instant::now();
    let before=usage()?;
    thread::sleep(Duration::from_millis(750));
    let after=usage()?;
    if started.elapsed()>Duration::from_millis(1500){return None;}
    crate::guided::cpu_percentage(before,after)
}
#[cfg(test)]
fn busy(previous:(u64,u64), current:(u64,u64)) -> bool {
    // GetSystemTimes includes idle time in kernel time.
    live_policy::cpu_busy(previous,current)
}

fn logon(h: Handle) -> Option<(u64,u32,u32)> {
    let mut raw = 0;
    // SAFETY: TOKEN_QUERY only. The returned handle belongs to this scope.
    if unsafe { OpenProcessToken(h, 8, &mut raw) } == 0 { return None; }
    let token = Owned(raw);
    let query = |class, min| {
        let mut out = [0u64;16];
        let mut len = 0;
        // SAFETY: aligned buffer for the fixed-size TOKEN_STATISTICS, session
        // and elevation queries. Reject unavailable or short records.
        // TokenElevation requires exactly sizeof(TOKEN_ELEVATION), even if
        // the backing allocation is larger (ERROR_BAD_LENGTH on Windows).
        let bytes=if class==10 {size_of::<[u64;16]>() as u32} else {4};
        let ok = unsafe { GetTokenInformation(token.0,class,out.as_mut_ptr().cast(),bytes,&mut len) };
        (ok != 0 && len >= min).then_some(out)
    };
    let auth = query(10,16)?[1]; // AuthenticationId follows TokenId.
    if matches!(auth, 0x3e4 | 0x3e5 | 0x3e7) { return None; } // exclude system/service logons
    Some((auth,query(12,4)?[0] as u32,query(20,4)?[0] as u32))
}

#[derive(Clone,Copy)]
struct ProcessEntry { pid: u32, parent: u32, render_hint: render_policy::RenderKind }
fn processes_into(out:&mut Vec<ProcessEntry>,classify_render:bool) -> bool {
    out.clear();
    let raw = unsafe { CreateToolhelp32Snapshot(2,0) }; // TH32CS_SNAPPROCESS
    if raw == -1 { return false; }
    let snapshot = Owned(raw);
    // SAFETY: C layout consists solely of integers and an initialized WCHAR array.
    let mut e:Entry = unsafe { zeroed() };
    e.size = size_of::<Entry>() as u32;
    if unsafe { Process32FirstW(snapshot.0,&mut e) } == 0 { return false; }
    loop {
        out.push(ProcessEntry{pid:e.pid,parent:e.parent,render_hint:if classify_render{render_policy::render_kind(&e.name)}else{render_policy::RenderKind::None}});
        if unsafe { Process32NextW(snapshot.0,&mut e) } == 0 {
            if std::io::Error::last_os_error().raw_os_error()!=Some(18){out.clear();return false;}
            break;
        }
    }
    true
}
fn processes() -> Option<Vec<ProcessEntry>> {
    let mut out=Vec::with_capacity(256);
    processes_into(&mut out,false).then_some(out)
}

/// Samples exact-image-name, same-logon render candidates; dedicated workers
/// receive early probation while GUI editors must be established.
/// Existing user applications remain untouched; guarding only pauses our
/// own optional priority boosts and releases outstanding leases.
struct RenderProbe { root: Root, cpu: u64, sampled: Instant }
#[derive(Default)]
struct RenderGuard {
    probes: HashMap<u32,RenderProbe>,
    last_sample: Option<Instant>,
    protect_until: Option<Instant>,
}
impl RenderGuard {
    fn active(&self, now: Instant) -> bool {
        self.protect_until.is_some_and(|until|now<until)
    }
    fn due(&self,now:Instant)->bool{
        self.last_sample.map_or(true,|last|now.saturating_duration_since(last)>=render_policy::SAMPLE)
    }
    fn observe(&mut self, list: &[ProcessEntry], account: (u64,u32,u32), now: Instant, current: u64) {
        if !self.due(now){return;}
        self.last_sample=Some(now);
        // Keep only live candidate handles. Bound the guard's handle and CPU
        // cost even on machines that have many renderer processes.
        self.probes.retain(|pid,p|p.root.process.alive() && list.iter().any(|e|e.pid==*pid && e.render_hint.candidate()));
        let mut working=false;
        // Beyond the bounded sample limit we cannot establish that the
        // unsampled render candidates are idle. Prefer protection.
        let mut probation=list.iter().filter(|e|e.render_hint.candidate()).count()>16;
        for e in list.iter().filter(|e|e.render_hint.candidate()).take(16) {
            if let Some(probe)=self.probes.get_mut(&e.pid) {
                let elapsed=now.saturating_duration_since(probe.sampled);
                match cpu_time(probe.root.process.0) {
                    Some(cpu)=> {
                        let delta=cpu.checked_sub(probe.cpu);
                        // A reset or excessively delayed sampling window is
                        // not evidence that an established renderer is idle.
                        if delta.is_none()||elapsed>render_policy::SAMPLE*2{probation=true;}
                        else{working|=render_policy::working(delta,elapsed);}
                        probe.cpu=cpu;
                        probe.sampled=now;
                    }
                    None=> { probation=true; }
                }
            } else if let Some(root)=Root::capture(e.pid,account,now) {
                let age=current.checked_sub(root.created);
                if age.is_none(){probation=true;continue;}
                if !e.render_hint.eligible_age(age) {continue;}
                if let Some(cpu)=cpu_time(root.process.0) {
                    self.probes.insert(e.pid,RenderProbe{root,cpu,sampled:now});
                    // Wait for one sample, rather than take CPU time from a
                    // possibly active renderer during our initial observation.
                    probation=true;
                }else{probation=true;}
            }else{
                // An inaccessible matching renderer is not proof of idle.
                probation=true;
            }
        }
        let delay=if working {Some(render_policy::HOLD)} else if probation {Some(render_policy::SAMPLE)} else {None};
        if let Some(delay)=delay {
            let until=now+delay;
            if self.protect_until.map_or(true,|previous|previous<until) {self.protect_until=Some(until);}
        }
    }
    fn clear(&mut self) {
        self.probes.clear(); self.last_sample=None; self.protect_until=None;
    }
}

/// Reuse the read-only render guard for optional idle cache preparation and
/// an armed standby start, independently of whether Live Boost is running.
pub(crate) struct IdleRenderGate {
    guard: RenderGuard,
    account:(u64,u32,u32),
    buffer:Vec<ProcessEntry>,
}
impl IdleRenderGate {
    pub(crate) fn new()->Option<Self>{
        Some(Self{guard:RenderGuard::default(),account:logon(-1)?,buffer:Vec::with_capacity(256)})
    }
    /// A complete snapshot is required at each due observation.
    /// The first sample may be in probation; callers wait one full sample
    /// before admitting optional work. No priority is ever changed here.
    pub(crate) fn sample(&mut self)->Option<bool>{
        self.sample_with(Instant::now(),clock(),|buffer|processes_into(buffer,true))
    }
    fn sample_with(&mut self, now:Instant, current:u64, snapshot:impl FnOnce(&mut Vec<ProcessEntry>)->bool)->Option<bool>{
        if self.guard.due(now){
            if !snapshot(&mut self.buffer){return None;}
            self.guard.observe(&self.buffer,self.account,now,current);
        }
        Some(!self.guard.active(now))
    }
}

struct Lease { process: Arc<Owned>, started: Instant, sampled: Instant, cpu: u64, pending: bool, restoring: bool }
impl Lease {
    fn should_retain(&mut self, now: Instant, loaded: bool) -> bool {
        let age = now.saturating_duration_since(self.started);
        let elapsed = now.saturating_duration_since(self.sampled);
        if !loaded || age >= live_policy::MAX_LEASE { return false; }
        if elapsed < live_policy::SAMPLE { return true; }
        // If another app or the user has since changed the priority, give up
        // ownership. Don't hold a slot or later overwrite their choice.
        let class=unsafe { GetPriorityClass(self.process.0) };
        match live_policy::priority_observation(class,ABOVE) {
            live_policy::PriorityObservation::Owned => {},
            live_policy::PriorityObservation::Changed => {self.pending=false;return false;},
            live_policy::PriorityObservation::Unknown => return false,
        }
        // During probation, refresh the sample too, so continuation is
        // based on current activity and not a burst at process start.
        let Some(cpu) = cpu_time(self.process.0) else { return false; };
        let delta = cpu.checked_sub(self.cpu);
        self.cpu = cpu;
        self.sampled = now;
        live_policy::retain(age, loaded, elapsed, delta)
    }
    fn restore(&mut self) -> bool {
        if !self.pending { return true; }
        let h = self.process.0;
        // Do not overwrite a priority chosen subsequently by the app or user.
        unsafe {
            if WaitForSingleObject(h as *mut _,0) == 0 { self.pending=false; return true; }
            let class = GetPriorityClass(h);
            if class == 0 || (class == ABOVE && SetPriorityClass(h,NORMAL) == 0) { return false; }
        }
        self.pending = false;
        true
    }
}
impl Drop for Lease {
    fn drop(&mut self) { self.restore(); }
}

#[derive(Clone,Copy,Default)]
pub struct Stats {
    pub active: usize, pub boosted: u64, pub scans: u64, pub errors: u64,
    pub busy: bool, pub running: bool, pub render_guard: bool,
    pub foreground_boosted:u64, pub ticks: u64, pub busy_ticks: u64, pub guarded_ticks: u64,
    pub delayed_samples: u64, pub max_sample_gap_ms: u64, pub max_scan_ms: u64,
    pub render_samples:u64,
    pub uptime_ms: u64,
}
impl Stats {
    pub fn session_summary(self)->String{
        format!("Live monitor: {} | {:.1}s observed | {} active / {} total leases ({} foreground) | {} scans | {} errors\r\n{} CPU samples, {} busy, {} render-guarded; {} renderer checks; {} late (>500 ms) samples\r\nMaximum sample gap {} ms | Maximum scan time {} ms — not a measured launch speedup.",
            if self.running{"running"}else{"stopped"},self.uptime_ms as f64/1000.,
            self.active,self.boosted,self.foreground_boosted,self.scans,self.errors,self.ticks,self.busy_ticks,self.guarded_ticks,self.render_samples,
            self.delayed_samples,self.max_sample_gap_ms,self.max_scan_ms)
    }
}
struct Watch {
    account: (u64,u32,u32),
    start: u64,
    me: u32,
    parent: Option<(u32,Root)>,
    known: HashSet<u32>,
    next_known: HashSet<u32>,
    scan_buffer:Vec<ProcessEntry>,
    roots: HashMap<u32,Root>,
    attempts:live_policy::RecentAttempts,
    leases: Vec<Lease>,
    max_active: usize,
    render_guard: RenderGuard,
    usage_history:UsageHistory,
    usage_changed:bool,
    stats: Stats,
}
impl Watch {
    fn new() -> Result<Self,&'static str> {
        let me = std::process::id();
        let account = logon(-1).ok_or("Unable to verify interactive logon.")?;
        let list = processes().ok_or("Windows process enumeration unavailable.")?;
        let parent = list.iter().find(|p|p.pid==me).and_then(|p|
            Root::capture(p.parent,account,Instant::now()).map(|r|(p.parent,r)));
        let list_capacity=list.capacity();
        let known = list.iter().map(|p|p.pid).collect();
        let max_active=live_policy::lease_slots(thread::available_parallelism().map_or(1,|n|n.get()));
        Ok(Self { account,start:clock(),me,parent,known,next_known:HashSet::with_capacity(list_capacity),
            scan_buffer:Vec::with_capacity(list_capacity),roots:HashMap::new(),attempts:live_policy::RecentAttempts::default(),
            leases:Vec::with_capacity(max_active),max_active,render_guard:RenderGuard::default(),usage_history:UsageHistory::default(),usage_changed:false,stats:Stats{running:true,..Stats::default()} })
    }
    fn insert_root(&mut self, pid: u32, root: Root) {
        if self.roots.len() >= MAX_ROOTS && !self.roots.contains_key(&pid) {
            if let Some(oldest) = self.roots.iter().min_by_key(|(_,r)|r.seen).map(|(p,_)|*p) {
                self.roots.remove(&oldest);
            }
        }
        self.roots.insert(pid,root);
    }
    fn remember(&mut self, window: Handle, now:Instant)->Option<u32> {
        let mut pid = 0;
        if window == 0 || unsafe { GetWindowThreadProcessId(window,&mut pid) } == 0
            || pid == 0 || pid == self.me { return None; }
        if let Some(root) = self.roots.get_mut(&pid) {
            if root.process.alive() { root.seen = now; return Some(pid); }
        }
        if let Some(root) = Root::capture(pid,self.account,now) { self.insert_root(pid,root);Some(pid) }else{None}
    }
    fn observe_foreground_launch(&mut self,pid:u32,now:u64){
        use std::os::windows::ffi::OsStringExt;
        let Some(root)=self.roots.get(&pid) else{return};
        if !root.process.alive()||!self.usage_history.should_query(pid,root.created,now){return;}
        let mut buffer=vec![0u16;32768];let mut len=buffer.len() as u32;
        // Query the already same-logon verified live process object, never
        // read its command line, memory, or any of its documents.
        let exe=if unsafe{QueryFullProcessImageNameW(root.process.0,0,buffer.as_mut_ptr(),&mut len)}!=0
            &&len>0&&(len as usize)<buffer.len(){
            std::path::PathBuf::from(std::ffi::OsString::from_wide(&buffer[..len as usize]))
        }else{std::path::PathBuf::new()};
        self.usage_changed|=self.usage_history.record(pid,root.created,now,exe);
    }
    fn root_birth(&self, pid: u32) -> Option<u64> {
        if let Some((id,parent)) = &self.parent {
            if *id == pid && parent.process.alive() { return Some(parent.created); }
        }
        self.roots.get(&pid).filter(|r|r.process.alive()).map(|r|r.created)
    }
    fn boost(&mut self, pid:u32, now:Instant, parent_birth:Option<u64>) {
        self.boost_checked(pid,now,parent_birth,None);
    }
    fn boost_checked(&mut self,pid:u32,now:Instant,parent_birth:Option<u64>,expected_birth:Option<u64>)->bool{
        if pid==0 || pid==self.me {return false;}
        // SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SET_INFORMATION.
        // No memory access, debug privilege or escalation if access is denied.
        let h = unsafe { OpenProcess(0x101200,0,pid) };
        if h==0 { return false; }
        let process = Arc::new(Owned(h));
        let Some(created) = born(h) else { return false };
        let current=clock();
        if !process.alive() || created < self.start
            || parent_birth.is_some_and(|parent|created<parent)
            || expected_birth.is_some_and(|expected|created!=expected)
            || !matches!(current.checked_sub(created),Some(age) if age <= live_policy::FRESH_TICKS)
            || logon(h) != Some(self.account) {return false;}
        // Register eligible descendants even when the lease cap is reached.
        // Later children may still be useful, but they never exceed the CPU-scaled cap.
        self.insert_root(pid,Root{process:Arc::clone(&process),created,seen:now});
        if !self.attempts.claim(pid,created,current) || self.leases.len() >= self.max_active {return false;}
        // SAFETY: only touch new, same-logon, normal-class children.
        let Some(cpu) = cpu_time(h) else { return false; };
        if now.elapsed()<=Duration::from_millis(250) && unsafe { GetPriorityClass(h) == NORMAL && SetPriorityClass(h,ABOVE) != 0 } {
            self.leases.push(Lease{process,started:now,sampled:now,cpu,pending:true,restoring:false});
            self.stats.boosted+=1;
            true
        }else{false}
    }
    fn tick(&mut self, loaded:bool, learning_epoch:u64) {
        let now = Instant::now();
        self.stats.busy=loaded;
        if loaded{self.stats.busy_ticks=self.stats.busy_ticks.saturating_add(1);}
        // Reuse two buffers rather than allocate a new process vector and
        // hash table on every 50ms contention scan.
        let mut buffer=std::mem::take(&mut self.scan_buffer);
        // The guard samples at 500 ms, while launch discovery must still
        // scan every 50 ms during contention. Do not compare every image
        // name against renderer hints on the nine intervening scans.
        let render_due=loaded&&self.render_guard.due(now);
        let snapshot=if loaded {
            let start=Instant::now();
            let complete=processes_into(&mut buffer,render_due);
            self.stats.max_scan_ms=self.stats.max_scan_ms.max(start.elapsed().as_millis().min(u128::from(u64::MAX)) as u64);
            complete.then_some(buffer.as_slice())
        } else {None};
        if loaded {
            if let Some(list)=snapshot {
                self.stats.scans+=1;
                if render_due{
                    self.stats.render_samples=self.stats.render_samples.saturating_add(1);
                    self.render_guard.observe(list,self.account,now,clock());
                }
            } else {
                self.stats.errors+=1;
            }
        } else {
            self.render_guard.clear();
        }
        let guarded=loaded && self.render_guard.active(now);
        self.stats.render_guard=guarded;
        if guarded{self.stats.guarded_ticks=self.stats.guarded_ticks.saturating_add(1);}
        // A failed process snapshot also fails closed for lease extension.
        let safe_to_boost=loaded && !guarded && snapshot.is_some() && now.elapsed()<=Duration::from_millis(250);
        self.leases.retain_mut(|lease| {
            if unsafe { WaitForSingleObject(lease.process.0 as *mut _,0) }==0 {lease.pending=false; return false;}
            if !lease.restoring && lease.should_retain(now, safe_to_boost) {return true;}
            lease.restoring=true;
            if lease.restore() {return false;}
            self.stats.errors+=1;
            true
        });
        self.roots.retain(|_,r|now.saturating_duration_since(r.seen)<RECENT && r.process.alive());
        if self.parent.as_ref().is_some_and(|(_,r)|!r.process.alive()) { self.parent=None; }
        let current=clock();
        if loaded{self.attempts.prune(current);}
        self.usage_changed|=self.usage_history.sync_epoch(learning_epoch,current);
        let learning=learning_epoch&1!=0;
        let foreground_window=unsafe{GetForegroundWindow()};
        let foreground=self.remember(foreground_window,now);
        if let Some(pid)=foreground{
            if learning{self.observe_foreground_launch(pid,current);}
        }
        if loaded {
            let _=self.remember(unsafe{GetShellWindow()},now);
            if let Some(list)=snapshot {
                self.next_known.clear();
                self.next_known.extend(list.iter().map(|e|e.pid));
                // A brokered app may appear in an earlier snapshot before
                // becoming visible. Check its fresh exact identity once;
                // recheck foreground and birth before touching priority.
                let mut direct=None;
                if safe_to_boost && now.elapsed()<=Duration::from_millis(250) && foreground_window==unsafe{GetForegroundWindow()} {
                    if let Some(pid)=foreground {
                        if let Some(entry)=list.iter().find(|e|e.pid==pid) {
                            if let Some(birth)=self.root_birth(pid){
                                if self.attempts.fresh_foreground(pid,self.me,entry.parent,birth,self.start,current){
                                    direct=Some(pid);
                                    if self.boost_checked(pid,now,None,Some(birth)){
                                        self.stats.foreground_boosted=self.stats.foreground_boosted.saturating_add(1);
                                    }
                                }
                            }
                        }
                    }
                }
                // No candidate collection when Render Guard or a stale scan
                // disallows admissions. Keep the known set current either way.
                if safe_to_boost && now.elapsed()<=Duration::from_millis(250) {
                    let candidates=list.iter().filter(|e|
                        Some(e.pid)!=direct&&!self.known.contains(&e.pid)&&e.parent!=0&&e.parent!=self.me).map(|e|(e.pid,e.parent)).collect();
                    // Snapshot order is unspecified; resolve descendants with
                    // a fixed generation limit.
                    live_policy::visit_launch_tree(candidates, |pid,parent| {
                        if now.elapsed()>Duration::from_millis(250){return true;}
                        if let Some(created)=self.root_birth(parent) {
                            self.boost(pid,now,Some(created));
                            true
                        } else { false }
                    });
                }
                std::mem::swap(&mut self.known,&mut self.next_known);
            }
        }
        self.scan_buffer=buffer;
        self.stats.active=self.leases.len();
    }
}

pub struct Monitor {
    stats: Arc<Mutex<Stats>>,
    stop: mpsc::Sender<()>,
    thread: Option<thread::JoinHandle<Stats>>,
    learning:Arc<LearningSwitch>,
}
impl Monitor {
    pub fn start() -> Result<Self,&'static str> {
        // GetSystemTimes may be scoped to one processor group on machines
        // above 64 logical CPUs. Do not act on a partial load estimate.
        if unsafe{GetActiveProcessorGroupCount()}!=1{return Err("Live Boost cannot verify whole-system CPU load on this processor-group configuration.");}
        let mut watch=Watch::new()?;
        let stats=Arc::new(Mutex::new(watch.stats));
        let state=Arc::clone(&stats);
        let (stop,rx)=mpsc::channel();
        let learning=Arc::new(LearningSwitch::default());let learn=Arc::clone(&learning);
        let initial=usage().ok_or("CPU sampling unavailable.")?;
        let worker=thread::Builder::new().name("launchboost-live".into()).spawn(move || {
            let start=Instant::now();
            let mut gate=live_policy::PressureGate::default();
            gate.update(Duration::ZERO,Some(initial));
            let mut last_sample=Duration::ZERO;
            loop {
                let wait=if watch.stats.busy {50} else {160};
                if !matches!(rx.recv_timeout(Duration::from_millis(wait)),Err(mpsc::RecvTimeoutError::Timeout)) {break;}
                let sample=usage();
                let now=start.elapsed();
                let gap=now.saturating_sub(last_sample);
                last_sample=now;
                watch.stats.ticks=watch.stats.ticks.saturating_add(1);
                watch.stats.uptime_ms=now.as_millis().min(u128::from(u64::MAX)) as u64;
                watch.stats.max_sample_gap_ms=watch.stats.max_sample_gap_ms.max(gap.as_millis().min(u128::from(u64::MAX)) as u64);
                if gap>Duration::from_millis(500){watch.stats.delayed_samples=watch.stats.delayed_samples.saturating_add(1);}
                if sample.is_none(){watch.stats.errors=watch.stats.errors.saturating_add(1);}
                let epoch=learn.snapshot();
                watch.tick(gate.update(now,sample),epoch);
                if std::mem::take(&mut watch.usage_changed) {
                    learn.publish(epoch,watch.usage_history.summary());
                }
                if let Ok(mut out)=state.lock(){*out=watch.stats;}
            }
            // A transient Windows API error at shutdown should not leak a
            // priority lease. Retry boundedly; never block the UI indefinitely.
            for attempt in 0..5 {
                watch.leases.retain_mut(|lease| !lease.restore());
                if watch.leases.is_empty() { break; }
                if attempt<4 { thread::sleep(Duration::from_millis(20)); }
            }
            watch.stats.active=watch.leases.len();
            watch.stats.errors=watch.stats.errors.saturating_add(watch.stats.active as u64);
            watch.stats.running=false;
            watch.stats.uptime_ms=start.elapsed().as_millis().min(u128::from(u64::MAX)) as u64;
            if let Ok(mut out)=state.lock(){*out=watch.stats;}
            watch.stats
        }).map_err(|_|"Could not start Live Boost.")?;
        Ok(Self{stats,stop,thread:Some(worker),learning})
    }
    pub fn set_learning(&self,enabled:bool){
        self.learning.set_enabled(enabled);
    }
    pub fn suggestions(&self)->Vec<Suggestion>{
        self.learning.suggestions()
    }
    pub fn status(&self) -> Stats {
        let mut s=self.stats.lock().map(|v|*v).unwrap_or_default();
        s.running=self.thread.as_ref().is_some_and(|h|!h.is_finished());
        s
    }
    pub fn stop(&mut self) -> Stats {
        let _=self.stop.send(());
        self.thread.take().and_then(|t|t.join().ok()).unwrap_or_else(|| Stats{errors:1,..Stats::default()})
    }
}
impl Drop for Monitor {
    fn drop(&mut self) { if self.thread.is_some(){self.stop();} }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn load_threshold_uses_kernel_including_idle() {
        assert!(busy((100,200),(135,300)));
        assert!(!busy((100,200),(136,300)));
        assert!(!busy((100,200),(100,200)));
    }
    #[test]
    fn render_classification_due_only_on_guard_cadence(){
        let now=Instant::now();let mut guard=RenderGuard::default();
        assert!(guard.due(now));guard.last_sample=Some(now);
        assert!(!guard.due(now+Duration::from_millis(499)));
        assert!(guard.due(now+Duration::from_millis(500)));
        guard.clear();assert!(guard.due(now));
    }
    #[test]
    fn native_snapshot_reuses_the_caller_buffer() {
        let mut buffer=Vec::with_capacity(16384);
        assert!(processes_into(&mut buffer,false));
        assert!(buffer.iter().any(|entry|entry.pid==std::process::id()));
        let capacity=buffer.capacity();
        assert!(processes_into(&mut buffer,false));
        assert!(buffer.iter().any(|entry|entry.pid==std::process::id()));
        assert_eq!(buffer.capacity(),capacity);
    }
    #[test]
    fn session_summary_reports_observed_counters_not_savings() {
        let s=Stats{running:true,ticks:9,busy_ticks:4,guarded_ticks:2,delayed_samples:1,
            max_sample_gap_ms:550,max_scan_ms:17,uptime_ms:2000,..Stats::default()};
        let text=s.session_summary();
        assert!(text.contains("9 CPU samples, 4 busy, 2 render-guarded"));
        assert!(text.contains("Maximum sample gap 550 ms | Maximum scan time 17 ms"));
        assert!(text.contains("not a measured launch speedup"));
    }
    #[test]
    fn controlled_priority_roundtrip() {
        use std::process::{Command, Stdio};
        use std::os::windows::process::CommandExt;
        let mut watch=Watch::new().unwrap();
        let mut child=Command::new(std::env::var_os("ComSpec").unwrap())
            .creation_flags(NORMAL).args(["/d","/q","/c","set /p gate="])
            .stdin(Stdio::piped()).stdout(Stdio::null()).spawn().unwrap();
        let pid=child.id();
        let h=unsafe {OpenProcess(0x101200,0,pid)};
        assert_ne!(h,0,"{}",std::io::Error::last_os_error());
        let process=Owned(h);
        assert!(processes().unwrap().iter().any(|e|e.pid==pid&&e.parent==watch.me));
        assert!(logon(h)==Some(watch.account));
        let class=unsafe{GetPriorityClass(h)};
        eprintln!("test child class {class}, parent present {}, age {:?}",watch.parent.is_some(),clock().checked_sub(born(h).unwrap()));
        assert_eq!(class,NORMAL);
        {
            std::thread::sleep(Duration::from_millis(70));
            let exact_birth=born(h).unwrap();
            assert!(!watch.boost_checked(pid,Instant::now(),None,Some(exact_birth.saturating_sub(1))));
            assert_eq!(unsafe{GetPriorityClass(h)},NORMAL);
            assert!(watch.boost_checked(pid,Instant::now(),None,Some(exact_birth)));
            assert_eq!(watch.stats.boosted,1,"{}",std::io::Error::last_os_error());
            assert_eq!(unsafe{GetPriorityClass(h)},ABOVE);
            // A load drop must release the lease without waiting 12 seconds.
            watch.tick(false,0);
            assert_eq!(watch.stats.active,0);
            assert_eq!(unsafe{GetPriorityClass(h)},NORMAL);
            // A previously admitted identity cannot be boosted again, even
            // after the lease was released. A distinct owned launch can be.
            watch.boost(pid,Instant::now(),None);
            assert_eq!(unsafe{GetPriorityClass(h)},NORMAL);
            let mut other=Command::new(std::env::var_os("ComSpec").unwrap())
                .creation_flags(NORMAL).args(["/d","/q","/c","set /p gate="])
                .stdin(Stdio::piped()).stdout(Stdio::null()).spawn().unwrap();
            let other_handle=Owned(unsafe{OpenProcess(0x101200,0,other.id())});
            assert_ne!(other_handle.0,0);
            watch.boost(other.id(),Instant::now(),None);
            assert_eq!(unsafe{GetPriorityClass(other_handle.0)},ABOVE);
            drop(watch);
            assert_eq!(unsafe{GetPriorityClass(other_handle.0)},NORMAL);
            drop(other.stdin.take());other.wait().unwrap();
        }
        drop(process);
        drop(child.stdin.take());
        child.wait().unwrap();
    }
    #[test]
    fn user_priority_change_survives_lease_release() {
        use std::{process::{Command,Stdio},os::windows::process::CommandExt};
        const BELOW:u32=0x4000;
        let mut watch=Watch::new().unwrap();
        let mut child=Command::new(std::env::var_os("ComSpec").unwrap())
            .creation_flags(NORMAL).args(["/d","/q","/c","set /p gate="])
            .stdin(Stdio::piped()).stdout(Stdio::null()).spawn().unwrap();
        let h=Owned(unsafe{OpenProcess(0x101200,0,child.id())});
        assert_ne!(h.0,0);
        assert!(watch.boost_checked(child.id(),Instant::now(),None,None));
        assert_eq!(unsafe{GetPriorityClass(h.0)},ABOVE);
        assert_ne!(unsafe{SetPriorityClass(h.0,BELOW)},0);
        // An external priority change at a due observation relinquishes
        // ownership. The monitor must not subsequently restore NORMAL.
        let lease=watch.leases.first_mut().unwrap();
        let due=lease.sampled+live_policy::SAMPLE;
        assert!(!lease.should_retain(due,true));
        assert!(!lease.pending);
        drop(watch);
        assert_eq!(unsafe{GetPriorityClass(h.0)},BELOW);
        drop(child.stdin.take());child.wait().unwrap();
    }
    #[test]
    fn captured_root_stops_authorizing_on_process_exit() {
        use std::{process::{Command, Stdio},os::windows::process::CommandExt};
        let account=logon(-1).unwrap();
        let mut child=Command::new(std::env::var_os("ComSpec").unwrap())
            .creation_flags(NORMAL).args(["/d","/q","/c","set /p gate="])
            .stdin(Stdio::piped()).stdout(Stdio::null()).spawn().unwrap();
        let root=Root::capture(child.id(),account,Instant::now()).unwrap();
        assert!(root.process.alive());
        assert_eq!(born(root.process.0),Some(root.created));
        drop(child.stdin.take()); child.wait().unwrap();
        assert!(!root.process.alive());
    }
    #[test]
    fn render_guard_probes_real_process_and_expires_when_idle() {
        use std::{process::{Command, Stdio},os::windows::process::CommandExt};
        let account=logon(-1).unwrap();
        let mut child=Command::new(std::env::var_os("ComSpec").unwrap())
            .creation_flags(NORMAL).args(["/d","/q","/c","set /p gate="])
            .stdin(Stdio::piped()).stdout(Stdio::null()).spawn().unwrap();
        // Name/age flags are injected test inputs; CPU and liveness are
        // measured from this explicitly owned ordinary waiting process.
        std::thread::sleep(Duration::from_millis(100));
        let now=Instant::now();
        let mut guard=RenderGuard::default();
        let list=[ProcessEntry{pid:child.id(),parent:std::process::id(),render_hint:render_policy::RenderKind::Editor}];
        let current=clock();
        guard.observe(&list,account,now,current);
        assert!(!guard.active(now)); // fresh GUI editor is not treated as an established render
        assert!(guard.probes.is_empty());
        guard.clear();
        let worker=[ProcessEntry{render_hint:render_policy::RenderKind::Worker,..list[0]}];
        guard.observe(&worker,account,now,current);
        assert!(guard.active(now));
        assert!(guard.probes.contains_key(&child.id()));
        guard.clear();
        let clock_after_age=current+render_policy::ESTABLISHED_TICKS;
        guard.observe(&list,account,now,clock_after_age);
        assert!(guard.active(now));
        std::thread::sleep(render_policy::SAMPLE);
        let later=now+render_policy::SAMPLE;
        guard.observe(&list,account,later,clock_after_age+5_000_000);
        assert!(!guard.active(later));
        // A delayed sample cannot be treated as evidence of idle workload.
        let stale=later+render_policy::SAMPLE*3;
        guard.observe(&list,account,stale,clock_after_age+20_000_000);
        assert!(guard.active(stale));
        drop(child.stdin.take()); child.wait().unwrap();
        guard.clear();
        assert!(guard.probes.is_empty());
    }
    #[test]
    fn read_only_idle_render_gate_requires_complete_worker_observations() {
        use std::{process::{Command, Stdio},os::windows::process::CommandExt};
        let mut child=Command::new(std::env::var_os("ComSpec").unwrap())
            .creation_flags(NORMAL).args(["/d","/q","/c","set /p gate="])
            .stdin(Stdio::piped()).stdout(Stdio::null()).spawn().unwrap();
        let h=Owned(unsafe{OpenProcess(QUERY_SYNC,0,child.id())});
        assert_ne!(h.0,0);
        std::thread::sleep(Duration::from_millis(100));
        let now=Instant::now();let current=clock();
        let mut gate=IdleRenderGate::new().unwrap();
        let worker=ProcessEntry{pid:child.id(),parent:std::process::id(),render_hint:render_policy::RenderKind::Worker};
        let snapshot=|buffer:&mut Vec<ProcessEntry>|{buffer.clear();buffer.push(worker);true};
        assert_eq!(gate.sample_with(now,current,snapshot),Some(false));
        // No early sample or optional admission while probation is active.
        assert_eq!(gate.sample_with(now+Duration::from_millis(250),current+2_500_000,|_|panic!("not due")),Some(false));
        std::thread::sleep(render_policy::SAMPLE);
        let later=now+render_policy::SAMPLE;
        assert_eq!(gate.sample_with(later,current+5_000_000,|_|false),None);
        assert_eq!(gate.sample_with(later,current+5_000_000,snapshot),Some(true));
        assert_eq!(unsafe{GetPriorityClass(h.0)},NORMAL);
        drop(child.stdin.take());child.wait().unwrap();
    }
    #[test]
    fn learning_queries_owned_process_once_and_clears_on_optout() {
        use std::{process::{Command, Stdio},os::windows::process::CommandExt};
        let mut watch=Watch::new().unwrap();
        watch.usage_history.set_enabled(true,clock().saturating_sub(live_policy::FRESH_TICKS));
        let mut child=Command::new(std::env::var_os("ComSpec").unwrap())
            .creation_flags(NORMAL).args(["/d","/q","/c","set /p gate="])
            .stdin(Stdio::piped()).stdout(Stdio::null()).spawn().unwrap();
        let pid=child.id();
        let root=Root::capture(pid,watch.account,Instant::now()).unwrap();
        watch.insert_root(pid,root);
        // Owned process observation through the same query function used by
        // foreground sampling; no user launch and no focus stealing.
        watch.observe_foreground_launch(pid,clock());
        watch.observe_foreground_launch(pid,clock());
        let rows=watch.usage_history.summary();
        assert_eq!(rows.len(),1);
        assert_eq!(rows[0].observed_launches,1);
        assert!(rows[0].executable.extension().and_then(|ext|ext.to_str()).is_some_and(|ext|ext.eq_ignore_ascii_case("exe")));
        watch.usage_history.set_enabled(false,clock());
        assert!(watch.usage_history.summary().is_empty());
        drop(child.stdin.take());child.wait().unwrap();
    }
    #[test]
    fn current_token_is_queryable() {
        let mut token = 0;
        assert_ne!(unsafe { OpenProcessToken(-1, 8, &mut token) },0);
        let token=Owned(token);
        for class in [10,12,20] {
            let mut buffer=[0u64;16];
            let mut len=0;
            let ok=unsafe {GetTokenInformation(token.0,class,buffer.as_mut_ptr().cast(),if class==10 {128} else {4},&mut len)};
            assert_ne!(ok,0,"token class {class} failed: {}",std::io::Error::last_os_error());
            if class==10 {
                assert!(len>=16);
                if matches!(buffer[1],0x3e4|0x3e5|0x3e7) {
                    eprintln!("service token detected");
                    assert!(logon(-1).is_none());
                    return;
                }
            }
        }
        assert!(logon(-1).is_some());
    }
    #[test]
    fn snapshot_includes_this_process() {
        assert!(processes().unwrap().iter().any(|e|e.pid==std::process::id()));
        assert!(born(-1).unwrap()<=clock());
    }
}
