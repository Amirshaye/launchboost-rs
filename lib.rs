//! Bounded opt-in cache preparation. No process injection or system tuning.
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub const MIB: u64 = 1024 * 1024;
const MAX_ENTRIES: usize = 2048;
const MAX_FILES: usize = 128;
const PER_FILE: u64 = 16 * MIB;

#[derive(Debug, Default)]
pub struct WarmReport {
    pub files: usize,
    pub bytes: u64,
    pub failed: usize,
    /// Optional preparation stopped because physical/commit headroom fell.
    pub resource_stop: bool,
    pub elapsed: Duration,
    pub budget: u64,
}
fn regular(p: &Path) -> bool {
    fs::symlink_metadata(p)
        .map(|m| m.file_type().is_file())
        .unwrap_or(false)
}
fn library(p: &Path) -> bool {
    p.extension()
        .and_then(|x| x.to_str())
        .map(|x| x.eq_ignore_ascii_case("dll"))
        .unwrap_or(false)
}

/// Prioritize the explicitly selected executable and assets, then adjacent DLLs.
/// Never recursively traverse the application directory.
pub fn candidates(exe: &Path, assets: &[PathBuf], neighbors: bool) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let mut add = |p: &Path| {
        if out.len() < MAX_FILES && regular(p) {
            if let Ok(c) = p.canonicalize() {
                if seen.insert(c) {
                    out.push(p.to_path_buf());
                }
            }
        }
        out.len() == MAX_FILES
    };
    if add(exe) { return out; }
    for p in assets.iter().take(MAX_FILES) {
        if add(p) { return out; }
    }
    if neighbors {
        if let Some(parent) = exe.parent() {
            if let Ok(entries) = fs::read_dir(parent) {
                let mut files: Vec<_> = entries
                    .take(MAX_ENTRIES)
                    .filter_map(Result::ok)
                    .map(|e| e.path())
                    .filter(|p| library(p))
                    .collect();
                files.sort();
                for p in files {
                    if add(&p) { break; }
                }
            }
        }
    }
    out
}

/// Best-effort synchronous reads; the time limit is cooperative between reads.
/// The OS may evict cached pages at any time. No changes are made to files.
pub fn warm(paths: &[PathBuf], budget: u64, time_limit: Duration) -> WarmReport {
    #[cfg(windows)] {
        let mut last=None;
        warm_with_guard(paths,budget,time_limit,|remaining,force|{
            let now=Instant::now();
            if !force&&last.is_some_and(|at:Instant|now.saturating_duration_since(at)<Duration::from_millis(100)){return true;}
            last=Some(now);
            // Even when all bytes are consumed, zero is not proof of
            // available RAM/commit: require a fresh positive admission.
            let required=remaining.max(1);
            memory_budget(required)==required
        })
    }
    #[cfg(not(windows))] {warm_with_guard(paths,budget,time_limit,|_,_|true)}
}

fn warm_with_guard(paths:&[PathBuf],budget:u64,time_limit:Duration,mut allowed:impl FnMut(u64,bool)->bool)->WarmReport{
    let start = Instant::now();
    let mut report = WarmReport { budget, ..WarmReport::default() };
    if paths.is_empty() || budget == 0 || time_limit.is_zero() { return report; }
    let mut buf = vec![0u8; budget.min(256 * 1024) as usize];
    for path in paths.iter().take(MAX_FILES) {
        if start.elapsed() >= time_limit || report.bytes >= budget { break; }
        if !allowed(budget-report.bytes,false){report.resource_stop=true;break;}
        if !regular(path) { report.failed += 1; continue; }
        let mut file = match File::open(path) {
            Ok(f) => f,
            Err(_) => { report.failed += 1; continue; }
        };
        let mut local = 0;
        let mut failed = false;
        while local < PER_FILE && report.bytes < budget && start.elapsed() < time_limit {
            if !allowed(budget-report.bytes,false){report.resource_stop=true;break;}
            let n = (PER_FILE - local).min(budget - report.bytes).min(buf.len() as u64) as usize;
            match file.read(&mut buf[..n]) {
                Ok(0) => break,
                Ok(n) => { local += n as u64; report.bytes += n as u64; }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(_) => { failed = true; break; }
            }
        }
        if local != 0 { report.files += 1; }
        if failed { report.failed += 1; }
        if report.resource_stop{break;}
    }
    // The final read may finish just after a resource change and before
    // the next scheduled check. A full budget is not a successful training
    // sample if the resource reserve cannot be verified afterwards.
    if report.bytes>0&&!report.resource_stop&&!allowed(budget-report.bytes,true){report.resource_stop=true;}
    report.elapsed = start.elapsed();
    report
}

/// Conservative inline preparation reserve. Commit is distinct from RAM:
/// a low or unavailable counter must not authorize more optional reads.
#[cfg(any(windows,test))]
fn inline_budget(requested:u64,total:u64,physical:u64,commit:u64,load:u32)->u64{
    if total==0||physical>total||load>=90{return 0;}
    let floor=(total/10+u64::from(total%10!=0)).max(1024*MIB);
    requested.min(physical/16)
        .min(physical.saturating_sub(floor)).min(commit.saturating_sub(floor))
}
#[cfg(windows)]
pub fn memory_budget(requested: u64) -> u64 {
    #[repr(C)]
    struct MemoryStatus { length: u32, load: u32, total_phys: u64, avail_phys: u64,
        total_page: u64, avail_page: u64, total_virtual: u64, avail_virtual: u64, avail_extended: u64 }
    #[link(name = "kernel32")]
    extern "system" { fn GlobalMemoryStatusEx(status: *mut MemoryStatus) -> i32; }
    let mut status = MemoryStatus { length: std::mem::size_of::<MemoryStatus>() as u32,
        load: 0, total_phys: 0, avail_phys: 0, total_page: 0, avail_page: 0,
        total_virtual: 0, avail_virtual: 0, avail_extended: 0 };
    // SAFETY: initialized, correctly sized writable structure with Win32 ABI.
    if unsafe { GlobalMemoryStatusEx(&mut status) } != 0 {
        inline_budget(requested,status.total_phys,status.avail_phys,status.avail_page,status.load)
    } else { 0 }
}
#[cfg(not(windows))]
pub fn memory_budget(requested: u64) -> u64 { requested.min(128 * MIB) }

#[cfg(windows)]
pub fn has_visible_window(pid: u32) -> bool {
    #[link(name = "user32")]
    extern "system" {
        fn EnumWindows(callback: extern "system" fn(isize, isize) -> i32, param: isize) -> i32;
        fn GetWindowThreadProcessId(hwnd: isize, pid: *mut u32) -> u32;
        fn IsWindowVisible(hwnd: isize) -> i32;
    }
    struct Search { pid: u32, found: bool }
    extern "system" fn callback(hwnd: isize, ptr: isize) -> i32 {
        // SAFETY: EnumWindows invokes callbacks synchronously with the live Search pointer.
        let s = unsafe { &mut *(ptr as *mut Search) };
        let mut pid = 0;
        if unsafe { GetWindowThreadProcessId(hwnd, &mut pid) } != 0
            && pid == s.pid && unsafe { IsWindowVisible(hwnd) } != 0 {
            s.found = true;
            0
        } else { 1 }
    }
    let mut s = Search { pid, found: false };
    // SAFETY: pointer remains valid throughout synchronous enumeration.
    unsafe { EnumWindows(callback, &mut s as *mut Search as isize); }
    s.found
}
#[cfg(not(windows))]
pub fn has_visible_window(_: u32) -> bool { false }

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    static ID: AtomicUsize = AtomicUsize::new(0);
    struct Temp(PathBuf);
    impl Temp {
        fn new() -> Self {
            let p = std::env::temp_dir().join(format!("launchboost-{}-{}", std::process::id(), ID.fetch_add(1, Ordering::Relaxed)));
            fs::create_dir(&p).unwrap(); Self(p)
        }
        fn file(&self, name: &str, bytes: usize) -> PathBuf {
            let p = self.0.join(name); fs::write(&p, vec![3u8;bytes]).unwrap(); p
        }
    }
    impl Drop for Temp { fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); } }
    #[test] fn candidate_order_and_dedupe() {
        let t = Temp::new(); let exe = t.file("app.exe", 1); let dll = t.file("a.DLL", 1);
        let other = t.file("other.txt", 1);
        assert_eq!(candidates(&exe, &[other.clone(), exe.clone()], true), vec![exe, other, dll]);
    }
    #[test] fn budget_is_exact() {
        let t = Temp::new(); let a = t.file("a", 1000);
        let r = warm(&[a], 123, Duration::from_secs(3));
        assert_eq!((r.bytes,r.files,r.failed),(123,1,0));
    }
    #[test] fn zero_budget_no_reads() {
        let t = Temp::new(); let a = t.file("a", 1000);
        assert_eq!(warm(&[a], 0, Duration::from_secs(3)).bytes, 0);
    }
    #[test] fn zero_time_no_reads() {
        let t = Temp::new(); let a = t.file("a", 1000);
        assert_eq!(warm(&[a], 1000, Duration::ZERO).bytes, 0);
    }
    #[test] fn missing_path_reported() {
        let t = Temp::new(); let r = warm(&[t.0.join("missing")], 20, Duration::from_secs(3));
        assert_eq!((r.bytes,r.failed),(0,1));
    }
    #[test] fn inline_budget_preserves_physical_and_commit_headroom(){
        let g=1024*MIB;
        assert_eq!(inline_budget(512*MIB,64*g,32*g,32*g,50),512*MIB);
        assert_eq!(inline_budget(64*MIB,8*g,2*g,g,75),0);
        assert_eq!(inline_budget(64*MIB,8*g,g+16*MIB,4*g,75),16*MIB);
        assert_eq!(inline_budget(64*MIB,8*g,4*g,4*g,90),0);
        assert_eq!(inline_budget(64*MIB,0,4*g,4*g,10),0);
    }
    #[test] fn warmed_partial_read_stops_on_resource_gate(){
        let t=Temp::new();let a=t.file("a",768*1024);let mut calls=0;
        let r=warm_with_guard(&[a],768*1024,Duration::from_secs(3),|_,_|{calls+=1;calls<=2});
        assert_eq!((r.bytes,r.files,r.failed,r.resource_stop),(256*1024,1,0,true));
    }
    #[test] fn completed_inline_read_requires_uncached_resource_check(){
        let t=Temp::new();let a=t.file("a",512);
        let mut final_checks=0;
        let r=warm_with_guard(&[a],128,Duration::from_secs(3),|remaining,force|{
            if force{final_checks+=1;assert_eq!(remaining,0);false}else{true}
        });
        assert_eq!((r.bytes,r.files,r.resource_stop),(128,1,true));
        assert_eq!(final_checks,1);
    }
    #[test] fn cap_respected() { assert!(memory_budget(MIB) <= MIB); }
}

pub mod adaptive;

pub mod engine;
pub mod gui_model;
pub mod guided;
pub mod glass;

#[cfg(windows)]
pub mod live;

#[cfg(any(windows, test))]
mod live_policy;

#[cfg(any(windows, test))]
mod render_policy;

pub mod learning;

pub mod standby;

pub mod smart_cache;

pub mod metrics;

#[cfg(any(windows, test))]
mod usage_learning;

pub mod readiness;
