//! Experimental Smart Standby: one explicit, ordinary application start.
//!
//! The operating system only admits a process; this module never asserts
//! application readiness, single-instance reuse, or cold-start speedup.
//! No hidden windows, launch interception, automatic starts, priority changes,
//! process termination, or background restart.
use std::{fmt, io, path::Path};

const GIB: u64 = 1024 * 1024 * 1024;
const MIB: u64 = 1024 * 1024;
pub const MIN_ESTIMATE_BYTES: u64 = 256 * MIB;
pub const MAX_ESTIMATE_BYTES: u64 = 16 * GIB;
pub const DEFAULT_ESTIMATE_BYTES: u64 = 4 * GIB;
pub const MAX_TRACKED_STANDBY: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MemorySnapshot {
    pub total_physical_bytes: u64,
    pub available_physical_bytes: u64,
    pub available_commit_bytes: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MemoryPolicy {
    /// Conservative estimated peak memory of the application, not an
    /// enforced working-set cap. The user can increase it after measurement.
    pub estimated_peak_bytes: u64,
}

impl Default for MemoryPolicy {
    fn default() -> Self {
        Self { estimated_peak_bytes: DEFAULT_ESTIMATE_BYTES }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ResourceObservation {
    pub memory: MemorySnapshot,
    /// Only a new process owned by this controller, never another session's
    /// existing process. None means unavailable, not zero.
    pub process: Option<crate::metrics::ProcessMetrics>,
    pub reserve_at_risk: bool,
}
fn reserve_bytes(total:u64)->u64 {
    (total/5+u64::from(total%5!=0)).max(2*GIB)
}
pub fn reserve_at_risk(memory:MemorySnapshot)->bool{reserve_with_growth_at_risk(memory,0)}

/// Available memory already excludes resident usage; reserve remaining
/// growth and any extra requested headroom without wrapping.
pub fn reserve_with_growth_at_risk(memory:MemorySnapshot,extra:u64)->bool{
    let Some(required)=reserve_bytes(memory.total_physical_bytes).checked_add(extra) else{return true;};
    memory.total_physical_bytes==0||memory.available_physical_bytes>memory.total_physical_bytes
        ||memory.available_physical_bytes<required
        ||memory.available_commit_bytes<required
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Admission {
    Allowed { required_available_bytes: u64 },
    InvalidEstimate,
    InvalidSnapshot,
    InsufficientPhysical { required_bytes: u64, available_bytes: u64 },
    InsufficientCommit { required_bytes: u64, available_bytes: u64 },
}

/// Reserve at least 2 GiB and at least 20% of physical RAM, then add the
/// estimated application peak. Also require this much available commit.
/// Fail closed on missing/corrupt counters or estimates outside bounds.
/// This is an admission check, not a memory guarantee after launch.
pub fn admit(memory: MemorySnapshot, policy: MemoryPolicy) -> Admission {
    admit_reserved(memory,policy,0)
}
/// Also reserve potential remaining growth for the other explicitly
/// tracked, controller-owned standby apps. Current available memory
/// already accounts for their observed usage.
pub fn admit_reserved(memory:MemorySnapshot,policy:MemoryPolicy,reserved_growth:u64)->Admission{
    if !(MIN_ESTIMATE_BYTES..=MAX_ESTIMATE_BYTES).contains(&policy.estimated_peak_bytes)
        ||reserved_growth>MAX_ESTIMATE_BYTES*(MAX_TRACKED_STANDBY as u64-1){
        return Admission::InvalidEstimate;
    }
    if memory.total_physical_bytes == 0
        || memory.available_physical_bytes > memory.total_physical_bytes
    {
        return Admission::InvalidSnapshot;
    }
    // ceil(total/5) without overflowing the total for pathological input.
    let reserve = reserve_bytes(memory.total_physical_bytes);
    let Some(required) = reserve.checked_add(policy.estimated_peak_bytes).and_then(|v|v.checked_add(reserved_growth)) else {
        return Admission::InvalidSnapshot;
    };
    if memory.available_physical_bytes < required {
        return Admission::InsufficientPhysical {
            required_bytes: required, available_bytes: memory.available_physical_bytes,
        };
    }
    if memory.available_commit_bytes < required {
        return Admission::InsufficientCommit {
            required_bytes: required, available_bytes: memory.available_commit_bytes,
        };
    }
    Admission::Allowed { required_available_bytes: required }
}

/// Count only usage evidenced by both the working-set and private-commit
/// counters. Missing counters conservatively reserve the entire estimate.
pub fn remaining_growth(estimate:u64,metrics:Option<crate::metrics::ProcessMetrics>)->u64{
    let observed=metrics.and_then(|m|m.working_set_bytes.zip(m.private_bytes))
        .map_or(0,|(physical,commit)|physical.min(commit));
    estimate.saturating_sub(observed)
}

#[derive(Clone,Debug)]
pub struct TrackedEntry {
    pub name:String,
    pub status:StandbyStatus,
    pub active:bool,
    pub remaining_estimate_bytes:u64,
}

/// All statuses describe an OS process observation, NEVER readiness.
/// ExistingOtherSession is not usable from this desktop by implication.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StandbyStatus {
    Idle,
    AlreadyRunning { pid: u32 },
    ExistingOtherSession { pid: u32 },
    Started { pid: u32 },
    Exited { pid: u32, code: Option<i32> },
}

/// Result of an explicitly requested short generic window probe. It does
/// not verify project, document, plugin, render or editing readiness.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum WindowProbe {
    Responsive { pid:u32, observation_ms:u64 },
    NotObserved { pid:u32 },
    Exited { pid:u32 },
    NotOwned,
    Cancelled,
}

#[derive(Debug)]
pub enum StandbyError {
    UnsupportedPlatform,
    Cancelled,
    InvalidSelection(&'static str),
    /// A live tracked process must be closed normally by the user or
    /// explicitly detached before preparing another selected executable.
    Busy { pid: u32 },
    Capacity,
    Admission(Admission),
    /// An inability to positively confirm the image/session means no start.
    Probe(io::Error),
    Spawn(io::Error),
}

impl fmt::Display for StandbyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedPlatform => write!(f, "Smart Standby is supported only on Windows."),
            Self::Cancelled=>write!(f,"Smart Standby was cancelled before starting the application."),
            Self::InvalidSelection(why) => write!(f, "Smart Standby selection rejected: {why}"),
            Self::Busy { pid } => write!(f, "Standby is tracking PID {pid}; close it normally or explicitly detach tracking first."),
            Self::Capacity=>write!(f,"Up to three explicitly tracked standby applications are allowed. Detach or normally close one first."),
            Self::Admission(reason) => write!(f, "Smart Standby admission refused: {reason:?}"),
            Self::Probe(err) => write!(f, "Smart Standby could not verify process or resource state: {err}"),
            Self::Spawn(err) => write!(f, "Smart Standby could not start the selected application: {err}"),
        }
    }
}

impl std::error::Error for StandbyError {}

// Keep the original tracking handle alive across a PID-based, bounded
// observer. A successful snapshot of a reused PID (even the same executable)
// cannot become learning evidence if the original process has exited.
#[cfg(any(windows,test))]
fn observe_while_tracked<T>(mut status:impl FnMut()->io::Result<StandbyStatus>,
                            observe:impl FnOnce(u32)->io::Result<T>)->io::Result<T>{
    let active=|state|match state{
        StandbyStatus::Started{pid}|StandbyStatus::AlreadyRunning{pid}=>Some(pid),
        _=>None,
    };
    let pid=active(status()?).ok_or_else(||io::Error::new(io::ErrorKind::InvalidInput,"no active same-session tracked process"))?;
    let result=observe(pid)?;
    if active(status()?)!=Some(pid){
        return Err(io::Error::new(io::ErrorKind::InvalidData,"original tracked process exited or changed during module observation"));
    }
    Ok(result)
}

/// Independent benchmark preflight. Checks an exact local executable without
/// tracking, launching, closing or modifying any process. Unknown is an error,
/// never evidence of a closed target.
pub fn verify_closed(executable:&Path)->Result<bool,StandbyError>{
    #[cfg(windows)] {native::verify_closed(executable)}
    #[cfg(not(windows))] {let _=executable;Err(StandbyError::UnsupportedPlatform)}
}

/// A per-launcher opt-in controller. Constructing it, observing it, and
/// dropping it have no launch side effects. Keep one controller per GUI.
#[derive(Default)]
pub struct Standby {
    #[cfg(windows)]
    tracked: Option<native::Tracked>,
    #[cfg(windows)]
    parked:Vec<native::Tracked>,
}

impl Standby {
    /// Called only from an explicit user's selection + Standby action.
    /// No arguments or launch redirection are applied to the application.
    pub fn start(&mut self, executable: &Path, policy: MemoryPolicy)
        -> Result<StandbyStatus, StandbyError>
    { self.start_cancellable(executable,policy,||false) }

    /// Check cancellation before all probing and immediately before the
    /// ordinary spawn. As with all OS starts, a concurrent request arriving
    /// inside the spawn call itself cannot undo a process already created.
    pub fn start_cancellable(&mut self,executable:&Path,policy:MemoryPolicy,cancelled:impl FnMut()->bool)
        -> Result<StandbyStatus,StandbyError>
    {self.start_with_mode(executable,policy,false,cancelled)}

    /// Explicit second/third standby only. Never starts an app automatically
    /// merely because the user changes selection.
    pub fn start_additional(&mut self,executable:&Path,policy:MemoryPolicy,cancelled:impl FnMut()->bool)
        ->Result<StandbyStatus,StandbyError>{
        self.start_with_mode(executable,policy,true,cancelled)
    }

    fn start_with_mode(&mut self,executable:&Path,policy:MemoryPolicy,additional:bool,mut cancelled:impl FnMut()->bool)
        ->Result<StandbyStatus,StandbyError>{
        if cancelled(){return Err(StandbyError::Cancelled);}
        #[cfg(windows)]{
            self.prune_exited()?;
            if self.activate_tracking(executable)?{return self.observe();}
            if let Some(t)=self.tracked.as_mut(){
                if !additional{
                    let pid=match t.status().map_err(StandbyError::Probe)?{
                        StandbyStatus::Started{pid}|StandbyStatus::AlreadyRunning{pid}|StandbyStatus::ExistingOtherSession{pid}=>pid,
                        _=>return Err(StandbyError::Probe(io::Error::new(io::ErrorKind::Other,"tracked state changed")))
                    };
                    return Err(StandbyError::Busy{pid});
                }
            }
            if self.parked.len()+usize::from(self.tracked.is_some())>=MAX_TRACKED_STANDBY{return Err(StandbyError::Capacity);}
            let mut next=None;
            let result=native::start(&mut next,executable,policy,||
                self.tracked.iter_mut().chain(self.parked.iter_mut())
                    .map(native::Tracked::remaining_growth).sum(),cancelled);
            // Even if a status query fails after an authorized start,
            // retain the new exact process handle rather than forget it.
            if let Some(new)=next{
                if let Some(old)=self.tracked.take(){self.parked.push(old);}
                self.tracked=Some(new);
            }
            result
        }
        #[cfg(not(windows))] {let _=(executable,policy,additional);Err(StandbyError::UnsupportedPlatform)}
    }

    #[cfg(windows)]
    fn prune_exited(&mut self)->Result<(),StandbyError>{
        if let Some(t)=self.tracked.as_mut(){
            if matches!(t.status().map_err(StandbyError::Probe)?,StandbyStatus::Exited{..}){self.tracked=None;}
        }
        let mut i=0;
        while i<self.parked.len(){
            if matches!(self.parked[i].status().map_err(StandbyError::Probe)?,StandbyStatus::Exited{..}){self.parked.remove(i);}
            else{i+=1;}
        }
        // Preserve the single-active invariant even when the previous
        // active app exited but a parked app is still alive.
        if self.tracked.is_none(){self.tracked=self.parked.pop();}
        Ok(())
    }

    /// Switch tracking only to a matching already tracked path. No new
    /// process is created or closed, even when the selection differs.
    pub fn activate_tracking(&mut self,executable:&Path)->Result<bool,StandbyError>{
        #[cfg(windows)]{
            let exe=native::selected_exe(executable)?;
            if self.tracked.as_ref().map(|t|t.matches(&exe)).transpose().map_err(StandbyError::Probe)?.unwrap_or(false){return Ok(true);}
            for i in 0..self.parked.len(){
                if self.parked[i].matches(&exe).map_err(StandbyError::Probe)?{
                    let next=self.parked.remove(i);
                    if let Some(old)=self.tracked.replace(next){self.parked.push(old);}
                    return Ok(true)
                }
            }
            Ok(false)
        }
        #[cfg(not(windows))]{let _=executable;Ok(false)}
    }
    pub fn tracked_list(&mut self)->Result<Vec<TrackedEntry>,StandbyError>{
        #[cfg(windows)]{
            let mut entries=Vec::new();
            for (active,t) in self.tracked.iter_mut().map(|t|(true,t)).chain(self.parked.iter_mut().map(|t|(false,t))){
                let status=t.status().map_err(StandbyError::Probe)?;
                entries.push(TrackedEntry{name:t.name(),status,active,remaining_estimate_bytes:if matches!(status,StandbyStatus::Exited{..}){0}else{t.remaining_growth()}});
            }
            Ok(entries)
        }
        #[cfg(not(windows))]{Ok(Vec::new())}
    }

    /// Check only a previously tracked process. Does not launch/restart it
    /// and does not search for other processes.
    pub fn observe(&mut self) -> Result<StandbyStatus, StandbyError> {
        #[cfg(windows)]
        {
            match &mut self.tracked {
                Some(t) => t.status().map_err(StandbyError::Probe),
                None => Ok(StandbyStatus::Idle),
            }
        }
        #[cfg(not(windows))]
        { Ok(StandbyStatus::Idle) }
    }

    /// Sample only the exact child previously started by this controller.
    /// Pre-existing or other-session apps are never probed. A responsive
    /// titled window is only a generic proxy; this does not prove a valid
    /// document or an application ready for work. Cooperatively bounded.
    pub fn probe_owned_window(&mut self,cancelled:impl FnMut()->bool)->Result<WindowProbe,StandbyError>{
        #[cfg(windows)] {
            match &mut self.tracked{
                Some(t)=>t.probe_owned_window(cancelled).map_err(StandbyError::Probe),
                None=>Ok(WindowProbe::NotOwned),
            }
        }
        #[cfg(not(windows))] {let _=cancelled;Err(StandbyError::UnsupportedPlatform)}
    }
    /// Immediately request focus for one exact, controller-started app.
    /// Must be invoked from the explicit UI click, never an idle task.
    pub fn activate_owned_window(&mut self)->Result<crate::readiness::Activation,StandbyError>{
        #[cfg(windows)] {
            match &mut self.tracked{
                Some(t)=>t.activate_owned_window().map_err(StandbyError::Probe),
                None=>Ok(crate::readiness::Activation::NotOwned),
            }
        }
        #[cfg(not(windows))] {Err(StandbyError::UnsupportedPlatform)}
    }
    /// Observe module paths only for the selected, already tracked process.
    /// Hold its original process handle throughout the bounded observation,
    /// and recheck liveness before accepting the result. No launch or close.
    pub fn observe_tracked_modules(&mut self,root:&Path,exe:&Path,samples:usize,mut cancelled:impl FnMut()->bool)
        ->Result<Vec<std::path::PathBuf>,StandbyError>{
        if cancelled(){return Err(StandbyError::Cancelled);}
        #[cfg(windows)] {
            if !self.activate_tracking(exe)?{
                return Err(StandbyError::InvalidSelection("selected application is not tracked"));
            }
            let t=self.tracked.as_mut().ok_or(StandbyError::InvalidSelection("no tracked process"))?;
            let result=observe_while_tracked(||t.status(),|pid|{
                if cancelled(){return Err(io::Error::new(io::ErrorKind::Interrupted,"module observation cancelled"));}
                if samples==1{crate::smart_cache::observe_modules(root,exe,pid)}
                else{crate::smart_cache::observe_module_series(root,exe,pid,samples,&mut cancelled)}
            }).map_err(StandbyError::Probe)?;
            if cancelled(){return Err(StandbyError::Cancelled);}
            Ok(result)
        }
        #[cfg(not(windows))] {let _=(root,exe,samples);Err(StandbyError::UnsupportedPlatform)}
    }
    /// Read system memory and optional exact owned process counters only.
    /// Memory pressure is advisory: never evict, close or suspend an app.
    pub fn resources(&mut self)->Result<ResourceObservation,StandbyError>{
        #[cfg(windows)] {
            let process=self.tracked.as_mut().and_then(native::Tracked::metrics);
            let growth=self.tracked_list()?.iter().map(|t|t.remaining_estimate_bytes).sum::<u64>();
            // Available RAM/commit must be observed after refreshing tracked
            // growth, not before a potentially slow process-counter scan.
            let memory=native::snapshot_memory().map_err(StandbyError::Probe)?;
            Ok(ResourceObservation{memory,process,reserve_at_risk:reserve_with_growth_at_risk(memory,growth)})
        }
        #[cfg(not(windows))] {Err(StandbyError::UnsupportedPlatform)}
    }
    /// Check headroom for a bounded cache operation as well as future
    /// growth of all tracked apps. No process or application is modified.
    pub fn cache_headroom(&mut self,bytes:u64)->Result<bool,StandbyError>{
        #[cfg(windows)] {
            let growth=self.tracked_list()?.iter().map(|t|t.remaining_estimate_bytes).sum::<u64>();
            // As with final pre-spawn admission, use memory observed after
            // the potentially slower tracked-process refresh.
            let memory=native::snapshot_memory().map_err(StandbyError::Probe)?;
            Ok(growth.checked_add(bytes).is_some_and(|extra|!reserve_with_growth_at_risk(memory,extra)))
        }
        #[cfg(not(windows))] {let _=bytes;Err(StandbyError::UnsupportedPlatform)}
    }
    /// Release process handles only. No process is signaled, closed, or
    /// terminated, even if it was started by this controller.
    pub fn detach_tracking(&mut self) {
        #[cfg(windows)]
        { self.tracked = self.parked.pop(); }
    }
    pub fn detach_all(&mut self){
        #[cfg(windows)]{self.tracked=None;self.parked.clear();}
    }
}

#[cfg(windows)]
mod native {
    use super::*;
    use std::{ffi::OsString, fs, mem::{size_of, zeroed}, os::windows::ffi::{OsStrExt, OsStringExt},
              path::{Component, PathBuf, Prefix}, process::{Child, Command}};

    type Handle = isize;
    const QUERY_SYNC: u32 = 0x101000;
    const SNAPPROCESS: u32 = 2;
    const NO_MORE_FILES: i32 = 18;
    const WAIT_OBJECT_0: u32 = 0;
    const WAIT_TIMEOUT: u32 = 258;
    const DRIVE_FIXED: u32 = 3;

    #[repr(C)]
    struct MemoryStatus {
        length: u32, load: u32, total_phys: u64, avail_phys: u64,
        total_page: u64, avail_page: u64, total_virt: u64, avail_virt: u64, avail_ext: u64,
    }

    #[repr(C)]
    struct Entry {
        size: u32, usage: u32, pid: u32, heap: usize, module: u32,
        threads: u32, parent: u32, priority: i32, flags: u32, name: [u16; 260],
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GlobalMemoryStatusEx(status: *mut MemoryStatus) -> i32;
        fn GetDriveTypeW(root: *const u16) -> u32;
        fn CompareStringOrdinal(a: *const u16, len_a: i32, b: *const u16, len_b: i32, ignore_case: i32) -> i32;
        fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> Handle;
        fn Process32FirstW(snapshot: Handle, entry: *mut Entry) -> i32;
        fn Process32NextW(snapshot: Handle, entry: *mut Entry) -> i32;
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> Handle;
        fn QueryFullProcessImageNameW(process: Handle, flags: u32, path: *mut u16, size: *mut u32) -> i32;
        fn ProcessIdToSessionId(pid: u32, session: *mut u32) -> i32;
        fn WaitForSingleObject(process: *mut std::ffi::c_void, millis: u32) -> u32;
        fn GetExitCodeProcess(process: Handle, code: *mut u32) -> i32;
        fn CloseHandle(handle: Handle) -> i32;
    }

    struct Owned(Handle);
    impl Drop for Owned {
        fn drop(&mut self) {
            unsafe { CloseHandle(self.0); }
        }
    }

    impl Owned {
        fn alive(&self) -> io::Result<bool> {
            match unsafe { WaitForSingleObject(self.0 as *mut std::ffi::c_void, 0) } {
                WAIT_OBJECT_0 => Ok(false),
                WAIT_TIMEOUT => Ok(true),
                _ => Err(io::Error::last_os_error()),
            }
        }
        fn exit_code(&self) -> Option<i32> {
            let mut code = 0;
            (unsafe { GetExitCodeProcess(self.0, &mut code) } != 0).then_some(code as i32)
        }
    }

    pub(super) fn snapshot_memory() -> io::Result<MemorySnapshot> {
        let mut m: MemoryStatus = unsafe { zeroed() };
        m.length = size_of::<MemoryStatus>() as u32;
        if unsafe { GlobalMemoryStatusEx(&mut m) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(MemorySnapshot {
            total_physical_bytes: m.total_phys,
            available_physical_bytes: m.avail_phys,
            available_commit_bytes: m.avail_page,
        })
    }

    fn fixed_disk(path: &Path) -> bool {
        if !path.is_absolute() { return false; }
        let drive = match path.components().next() {
            Some(Component::Prefix(prefix)) => match prefix.kind() {
                Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => letter,
                _ => return false,
            },
            _ => return false,
        };
        let root = [u16::from(drive), b':' as u16, b'\\' as u16, 0];
        unsafe { GetDriveTypeW(root.as_ptr()) == DRIVE_FIXED }
    }

    pub(super) fn selected_exe(path: &Path) -> Result<PathBuf, StandbyError> {
        if !fixed_disk(path) || !path.extension().and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
        {
            return Err(StandbyError::InvalidSelection("choose a local fixed-drive absolute .exe path"));
        }
        let exe = fs::canonicalize(path).map_err(StandbyError::Probe)?;
        if !fixed_disk(&exe) || !exe.extension().and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
            || !fs::metadata(&exe).map_err(StandbyError::Probe)?.is_file()
            || exe.parent().is_none()
        {
            return Err(StandbyError::InvalidSelection("resolved selection is not a local regular executable"));
        }
        Ok(exe)
    }

    fn eq_ordinal(a: &[u16], b: &[u16]) -> io::Result<bool> {
        let len_a = i32::try_from(a.len()).map_err(|_| io::ErrorKind::InvalidInput)?;
        let len_b = i32::try_from(b.len()).map_err(|_| io::ErrorKind::InvalidInput)?;
        match unsafe { CompareStringOrdinal(a.as_ptr(), len_a, b.as_ptr(), len_b, 1) } {
            2 => Ok(true),
            1 | 3 => Ok(false),
            _ => Err(io::Error::last_os_error()),
        }
    }

    fn same_path(a: &Path, b: &Path) -> io::Result<bool> {
        eq_ordinal(
            &a.as_os_str().encode_wide().collect::<Vec<_>>(),
            &b.as_os_str().encode_wide().collect::<Vec<_>>(),
        )
    }

    fn image_path(process: &Owned) -> io::Result<PathBuf> {
        let mut buffer = vec![0u16; 32768];
        let mut size = buffer.len() as u32;
        if unsafe { QueryFullProcessImageNameW(process.0, 0, buffer.as_mut_ptr(), &mut size) } == 0 {
            return Err(io::Error::last_os_error());
        }
        if size == 0 || size as usize >= buffer.len() {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "invalid image pathname length"));
        }
        Ok(PathBuf::from(OsString::from_wide(&buffer[..size as usize])))
    }

    fn session(pid: u32) -> io::Result<u32> {
        let mut result = 0;
        if unsafe { ProcessIdToSessionId(pid, &mut result) } == 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(result)
        }
    }

    struct Existing {
        pid: u32,
        other_session: bool,
        process: Owned,
    }

    /// Query only matching basenames; verify exact canonical image path and
    /// process liveness before classifying. Inaccessible matching names are
    /// treated as uncertainty, not permission to spawn a second instance.
    fn find_existing(exe: &Path, current_session: u32) -> io::Result<Option<Existing>> {
        let wanted = exe.file_name().ok_or(io::ErrorKind::InvalidInput)?
            .encode_wide().collect::<Vec<_>>();
        let raw = unsafe { CreateToolhelp32Snapshot(SNAPPROCESS, 0) };
        if raw == -1 { return Err(io::Error::last_os_error()); }
        let snapshot = Owned(raw);
        let mut entry: Entry = unsafe { zeroed() };
        entry.size = size_of::<Entry>() as u32;
        if unsafe { Process32FirstW(snapshot.0, &mut entry) } == 0 {
            return Err(io::Error::last_os_error());
        }
        let mut elsewhere = None;
        let mut uncertain = None;
        loop {
            let len = entry.name.iter().position(|&x| x == 0).unwrap_or(entry.name.len());
            if len != 0 && eq_ordinal(&entry.name[..len], &wanted)? {
                let inspected = (|| -> io::Result<Option<Existing>> {
                    let h = unsafe { OpenProcess(QUERY_SYNC, 0, entry.pid) };
                    if h == 0 { return Err(io::Error::last_os_error()); }
                    let process = Owned(h);
                    if !process.alive()? { return Ok(None); }
                    let actual = image_path(&process)?;
                    // Compare the full image path, not just basename.
                    if !fixed_disk(&actual) {
                        return Err(io::Error::new(io::ErrorKind::InvalidData,
                            "matching process image not on a verifiable fixed drive"));
                    }
                    let actual = fs::canonicalize(actual)?;
                    if !same_path(exe, &actual)? { return Ok(None); }
                    let other_session = session(entry.pid)? != current_session;
                    if !process.alive()? { return Ok(None); }
                    Ok(Some(Existing { pid: entry.pid, other_session, process }))
                })();
                match inspected {
                    Ok(Some(e)) if !e.other_session => return Ok(Some(e)),
                    Ok(Some(e)) => elsewhere = Some(e),
                    Ok(None) => (),
                    Err(e) => uncertain = Some(e),
                }
            }
            if unsafe { Process32NextW(snapshot.0, &mut entry) } == 0 {
                let error = io::Error::last_os_error();
                if error.raw_os_error() != Some(NO_MORE_FILES) { return Err(error); }
                break;
            }
        }
        // An exact instance in another session blocks duplicate starts too.
        if elsewhere.is_some() { return Ok(elsewhere); }
        if let Some(err) = uncertain { return Err(err); }
        Ok(None)
    }

    pub(super) fn verify_closed(executable:&Path)->Result<bool,StandbyError>{
        let exe=selected_exe(executable)?;
        let current=session(std::process::id()).map_err(StandbyError::Probe)?;
        find_existing(&exe,current).map(|p|p.is_none()).map_err(StandbyError::Probe)
    }

    enum Process {
        Existing(Existing),
        Started(Child),
    }

    pub(super) struct Tracked {
        executable: PathBuf,
        process: Process,
        estimate:u64,
    }
    impl Tracked {
        pub(super) fn matches(&self,exe:&Path)->io::Result<bool>{same_path(&self.executable,exe)}
        pub(super) fn name(&self)->String{self.executable.file_name().map(|v|v.to_string_lossy().into_owned()).unwrap_or("Unknown".into())}
        pub(super) fn remaining_growth(&mut self)->u64{remaining_growth(self.estimate,self.metrics())}

        pub(super) fn probe_owned_window(&mut self,mut cancelled:impl FnMut()->bool)->io::Result<WindowProbe>{
            let Process::Started(child)=&mut self.process else{return Ok(WindowProbe::NotOwned);};
            let pid=child.id();let started=std::time::Instant::now();
            let limit=std::time::Duration::from_secs(2);
            let mut stable=crate::readiness::StableWindow::default();
            while started.elapsed()<limit{
                if cancelled(){return Ok(WindowProbe::Cancelled);}
                if child.try_wait()?.is_some(){return Ok(WindowProbe::Exited{pid});}
                let candidate=crate::readiness::responsive_candidate(pid,limit.saturating_sub(started.elapsed()));
                let now=std::time::Instant::now();
                // Recheck the still-owned child before returning a proxy
                // result. Never interact with an exited/reused PID.
                if child.try_wait()?.is_some(){return Ok(WindowProbe::Exited{pid});}
                if cancelled(){return Ok(WindowProbe::Cancelled);}
                if stable.observe(candidate,now)&&started.elapsed()<limit{
                    return Ok(WindowProbe::Responsive{pid,observation_ms:started.elapsed().as_millis() as u64});
                }
                std::thread::sleep(std::time::Duration::from_millis(25).min(limit.saturating_sub(started.elapsed())));
            }
            Ok(WindowProbe::NotObserved{pid})
        }
        pub(super) fn activate_owned_window(&mut self)->io::Result<crate::readiness::Activation>{
            use crate::readiness::{activation,Activation};
            let Process::Started(child)=&mut self.process else{return Ok(Activation::NotOwned);};
            if child.try_wait()?.is_some(){return Ok(Activation::Exited);}
            let Some(h)=activation::target(child.id()) else{return Ok(Activation::NotObserved);};
            if child.try_wait()?.is_some(){return Ok(Activation::Exited);}
            Ok(activation::request(child.id(),h))
        }
        pub(super) fn metrics(&mut self)->Option<crate::metrics::ProcessMetrics>{
            match &mut self.process {
                Process::Started(child)=>if matches!(child.try_wait(),Ok(None)){crate::metrics::collect(child)}else{None},
                _=>None,
            }
        }
        pub(super) fn status(&mut self) -> io::Result<StandbyStatus> {
            match &mut self.process {
                Process::Existing(e) => {
                    if !e.process.alive()? {
                        return Ok(StandbyStatus::Exited { pid: e.pid, code: e.process.exit_code() });
                    }
                    Ok(if e.other_session {
                        StandbyStatus::ExistingOtherSession { pid: e.pid }
                    } else { StandbyStatus::AlreadyRunning { pid: e.pid } })
                }
                Process::Started(child) => {
                    let pid = child.id();
                    match child.try_wait()? {
                        Some(exit) => Ok(StandbyStatus::Exited { pid, code: exit.code() }),
                        None => Ok(StandbyStatus::Started { pid }),
                    }
                }
            }
        }
    }

    pub(super) fn start(tracked: &mut Option<Tracked>, executable: &Path, policy: MemoryPolicy,
                        reserved_growth:impl FnMut()->u64, cancelled:impl FnMut()->bool)
        -> Result<StandbyStatus, StandbyError>
    {
        start_with_memory(tracked,executable,policy,reserved_growth,cancelled,snapshot_memory)
    }

    fn check_admission(policy:MemoryPolicy,reserved_growth:&mut impl FnMut()->u64,
                       memory:&mut impl FnMut()->io::Result<MemorySnapshot>)->Result<(),StandbyError>{
        // Observe remaining growth before the system-wide snapshot, rather
        // than combine a fresh estimate with an older available-memory value.
        let growth=reserved_growth();
        let decision=admit_reserved(memory().map_err(StandbyError::Probe)?,policy,growth);
        if matches!(decision,Admission::Allowed{..}){Ok(())}
        else{Err(StandbyError::Admission(decision))}
    }

    fn start_with_memory(tracked: &mut Option<Tracked>, executable: &Path, policy: MemoryPolicy,
                         mut reserved_growth:impl FnMut()->u64, mut cancelled:impl FnMut()->bool,
                         mut memory:impl FnMut()->io::Result<MemorySnapshot>)->Result<StandbyStatus,StandbyError>{
        let exe = selected_exe(executable)?;
        if let Some(t) = tracked.as_mut() {
            let state = t.status().map_err(StandbyError::Probe)?;
            if let StandbyStatus::Started { pid }
                | StandbyStatus::AlreadyRunning { pid }
                | StandbyStatus::ExistingOtherSession { pid } = state
            {
                if same_path(&t.executable, &exe).map_err(StandbyError::Probe)? {
                    return Ok(state); // no duplicate spawn from this controller
                }
                return Err(StandbyError::Busy { pid });
            }
        }

        // No service/session-zero starts, and never request higher privileges.
        let current_session = session(std::process::id()).map_err(StandbyError::Probe)?;
        if current_session == 0 {
            return Err(StandbyError::InvalidSelection("interactive session required"));
        }
        if let Some(existing) = find_existing(&exe, current_session).map_err(StandbyError::Probe)? {
            let mut t = Tracked { executable: exe, process: Process::Existing(existing),estimate:0 };
            let state = t.status().map_err(StandbyError::Probe)?;
            *tracked = Some(t);
            return Ok(state); // an existing instance is never started again here
        }

        check_admission(policy,&mut reserved_growth,&mut memory)?;
        // Ordinary launch; no shell, injection, arguments, or hide/minimize
        // flags. Application starts visibly according to its own behavior.
        if cancelled(){return Err(StandbyError::Cancelled);}
        // A normal user launch can race the first snapshot while memory
        // admission is evaluated. Recheck exact path/session immediately
        // before spawn. This narrows (but cannot eliminate) the OS race.
        if let Some(existing) = find_existing(&exe,current_session).map_err(StandbyError::Probe)? {
            let mut t=Tracked{executable:exe,process:Process::Existing(existing),estimate:0};
            let state=t.status().map_err(StandbyError::Probe)?;
            *tracked=Some(t);
            return Ok(state);
        }
        if cancelled(){return Err(StandbyError::Cancelled);}
        // Exact process enumeration and user-idle checks can take time.
        // Re-evaluate current physical RAM, commit and all tracked growth
        // after that preflight. There is still no atomic OS memory reservation.
        check_admission(policy,&mut reserved_growth,&mut memory)?;
        if cancelled(){return Err(StandbyError::Cancelled);}
        let child = Command::new(&exe)
            .current_dir(exe.parent().expect("validated executable parent"))
            .spawn().map_err(StandbyError::Spawn)?;
        *tracked = Some(Tracked { executable: exe, process: Process::Started(child),estimate:policy.estimated_peak_bytes });
        tracked.as_mut().expect("just assigned").status().map_err(StandbyError::Probe)
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        #[test]
        fn current_image_is_queryable_without_launch() {
            let pid = std::process::id();
            let raw = unsafe { OpenProcess(QUERY_SYNC, 0, pid) };
            assert_ne!(raw, 0);
            let proc = Owned(raw);
            let expected = fs::canonicalize(std::env::current_exe().unwrap()).unwrap();
            let actual = fs::canonicalize(image_path(&proc).unwrap()).unwrap();
            assert!(same_path(&expected, &actual).unwrap());
            assert!(proc.alive().unwrap());
        }
        #[test]
        fn current_image_is_detected_by_exact_existing_probe() {
            let pid = std::process::id();
            let exe = fs::canonicalize(std::env::current_exe().unwrap()).unwrap();
            let current_session = session(pid).unwrap();
            let existing = find_existing(&exe, current_session).unwrap().unwrap();
            assert!(!existing.other_session);
            assert!(existing.process.alive().unwrap());
            assert!(!verify_closed(&exe).unwrap());
        }
        #[test]
        fn late_pressure_or_missing_memory_refuses_spawn(){
            // A unique, non-executable test file guarantees even a regression
            // cannot run arbitrary code. It is not a real user application.
            if session(std::process::id()).unwrap()==0{return;}
            let unique=format!("launchboost-memory-gate-{}-{}.exe",std::process::id(),
                std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos());
            let path=std::env::temp_dir().join(unique);
            fs::OpenOptions::new().create_new(true).write(true).open(&path).unwrap();
            struct Cleanup(PathBuf);
            impl Drop for Cleanup {fn drop(&mut self){let _=fs::remove_file(&self.0);}}
            let _clean=Cleanup(path.clone());
            let safe=MemorySnapshot{total_physical_bytes:64*GIB,available_physical_bytes:48*GIB,available_commit_bytes:48*GIB};
            let policy=MemoryPolicy::default();
            for late in [Ok(MemorySnapshot{available_physical_bytes:4*GIB,..safe}),
                         Ok(MemorySnapshot{available_commit_bytes:4*GIB,..safe}),
                         Err(io::Error::new(io::ErrorKind::Other,"synthetic missing counters"))]{
                let mut samples=vec![Ok(safe),late].into_iter();
                let mut tracked=None;
                let mut growth_calls=0;
                let result=start_with_memory(&mut tracked,&path,policy,||{growth_calls+=1;0},||false,
                    ||samples.next().expect("two admission snapshots"));
                assert!(matches!(result,Err(StandbyError::Admission(_)|StandbyError::Probe(_))));
                assert_eq!(growth_calls,2);
                assert!(samples.next().is_none());
                assert!(tracked.is_none());
            }
            // Fresh growth estimate may itself prevent otherwise valid RAM.
            let mut tracked=None;
            let mut count=0;
            let tight=MemorySnapshot{available_physical_bytes:20*GIB,available_commit_bytes:20*GIB,..safe};
            let result=start_with_memory(&mut tracked,&path,policy,||{count+=1;if count==1{0}else{8*GIB}},||false,||Ok(tight));
            assert!(matches!(result,Err(StandbyError::Admission(Admission::InsufficientPhysical{..}))));
            assert_eq!(count,2);
            assert!(tracked.is_none());
        }
        #[test]
        fn memory_snapshot_is_sane_without_launch() {
            let m = snapshot_memory().unwrap();
            assert!(m.total_physical_bytes > 0);
            assert!(m.available_physical_bytes <= m.total_physical_bytes);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn memory(total: u64, free: u64, commit: u64) -> MemorySnapshot {
        MemorySnapshot {
            total_physical_bytes: total * GIB,
            available_physical_bytes: free * GIB,
            available_commit_bytes: commit * GIB,
        }
    }

    #[test]
    fn pressure_is_an_observation_not_an_eviction(){
        assert!(!reserve_at_risk(MemorySnapshot{total_physical_bytes:64*GIB,available_physical_bytes:16*GIB,available_commit_bytes:16*GIB}));
        assert!(reserve_at_risk(MemorySnapshot{total_physical_bytes:64*GIB,available_physical_bytes:8*GIB,available_commit_bytes:16*GIB}));
        assert!(reserve_at_risk(MemorySnapshot{total_physical_bytes:64*GIB,available_physical_bytes:16*GIB,available_commit_bytes:8*GIB}));
    }
    #[test]
    fn reserved_growth_and_cache_headroom_are_jointly_checked(){
        let m=memory(16,6,6);
        assert!(!reserve_at_risk(m));
        assert!(!reserve_with_growth_at_risk(m,2*GIB));
        assert!(reserve_with_growth_at_risk(m,3*GIB));
        assert!(reserve_with_growth_at_risk(memory(16,10,5),2*GIB));
        assert!(reserve_with_growth_at_risk(m,u64::MAX));
    }
    #[test]
    fn enough_memory_on_large_system() {
        let result = admit(memory(64, 40, 80), MemoryPolicy::default());
        let r = 64 * GIB / 5 + u64::from((64 * GIB) % 5 != 0) + 4 * GIB;
        assert_eq!(result, Admission::Allowed { required_available_bytes: r });
    }

    #[test]
    fn additional_standby_reserves_outstanding_growth(){
        let policy=MemoryPolicy{estimated_peak_bytes:4*GIB};
        assert_eq!(admit_reserved(memory(16,6,40),policy,2*GIB),Admission::InsufficientPhysical{
            required_bytes:reserve_bytes(16*GIB)+6*GIB,available_bytes:6*GIB});
        assert!(matches!(admit_reserved(memory(64,40,40),policy,4*GIB),Admission::Allowed{..}));
        assert_eq!(admit_reserved(memory(64,40,40),policy,u64::MAX),Admission::InvalidEstimate);
        let sample=crate::metrics::ProcessMetrics{working_set_bytes:Some(2*GIB),private_bytes:Some(3*GIB),..Default::default()};
        assert_eq!(remaining_growth(4*GIB,Some(sample)),2*GIB);
        assert_eq!(remaining_growth(4*GIB,None),4*GIB);
    }
    #[test]
    fn requires_absolute_floor_and_blocks_near_pressure() {
        let p = MemoryPolicy { estimated_peak_bytes: 2 * GIB };
        assert_eq!(admit(memory(8, 4, 6), p), Admission::Allowed { required_available_bytes: 4 * GIB });
        assert_eq!(admit(memory(8, 3, 10), p), Admission::InsufficientPhysical {
            required_bytes: 4 * GIB, available_bytes: 3 * GIB,
        });
        assert_eq!(admit(memory(8, 4, 3), p), Admission::InsufficientCommit {
            required_bytes: 4 * GIB, available_bytes: 3 * GIB,
        });
    }

    #[test]
    fn refuses_unsafe_or_invalid_estimates_and_counters() {
        let m = memory(64, 48, 80);
        for estimate in [0, MIN_ESTIMATE_BYTES - 1, MAX_ESTIMATE_BYTES + 1, u64::MAX] {
            assert_eq!(admit(m, MemoryPolicy { estimated_peak_bytes: estimate }), Admission::InvalidEstimate);
        }
        assert_eq!(admit(memory(0, 0, 0), MemoryPolicy::default()), Admission::InvalidSnapshot);
        assert_eq!(admit(memory(8, 9, 10), MemoryPolicy::default()), Admission::InvalidSnapshot);
        let huge = MemorySnapshot {
            total_physical_bytes: u64::MAX,
            available_physical_bytes: u64::MAX,
            available_commit_bytes: u64::MAX,
        };
        assert!(matches!(admit(huge, MemoryPolicy::default()), Admission::Allowed{..}));
    }

    #[test]
    fn cancellation_precedes_executable_and_os_probe(){
        let mut standby=Standby::default();
        assert!(matches!(standby.start_cancellable(Path::new("not-a-real-executable"),MemoryPolicy::default(),||true),Err(StandbyError::Cancelled)));
        assert_eq!(standby.observe().unwrap(),StandbyStatus::Idle);
    }
    #[test]
    fn module_observations_require_the_original_tracked_process_after_read(){
        let alive=StandbyStatus::Started{pid:42};
        let same=observe_while_tracked(||Ok(alive),|pid|Ok(pid)).unwrap();
        assert_eq!(same,42);
        for final_state in [StandbyStatus::Exited{pid:42,code:Some(0)},StandbyStatus::Idle,
                            StandbyStatus::Started{pid:43},StandbyStatus::ExistingOtherSession{pid:42}]{
            let mut states=[alive,final_state].into_iter();
            assert!(observe_while_tracked(||Ok(states.next().unwrap()),|pid|Ok(pid)).is_err());
        }
        assert!(observe_while_tracked(||Ok(StandbyStatus::ExistingOtherSession{pid:42}),|_|->io::Result<()>{panic!("must not observe a different session")}).is_err());
        let mut standby=Standby::default();
        assert!(matches!(standby.observe_tracked_modules(Path::new("x"),Path::new("y"),1,||true),Err(StandbyError::Cancelled)));
    }

    #[test]
    fn idle_and_detach_have_no_launch_side_effect() {
        let mut standby = Standby::default();
        assert_eq!(standby.observe().unwrap(), StandbyStatus::Idle);
        standby.detach_tracking();
        assert_eq!(standby.observe().unwrap(), StandbyStatus::Idle);
    }

    #[cfg(not(windows))]
    #[test]
    fn unsupported_platform_never_launches() {
        let mut standby = Standby::default();
        assert!(matches!(standby.start(Path::new("/bin/sh"), MemoryPolicy::default()),
            Err(StandbyError::UnsupportedPlatform)));
        assert_eq!(standby.observe().unwrap(), StandbyStatus::Idle);
    }

    #[cfg(windows)]
    #[test]
    fn rejects_relative_selection_without_launch() {
        let mut standby = Standby::default();
        assert!(matches!(standby.start(Path::new("notepad.exe"), MemoryPolicy::default()),
            Err(StandbyError::InvalidSelection(_))));
        assert_eq!(standby.observe().unwrap(), StandbyStatus::Idle);
    }
}
