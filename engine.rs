use crate::adaptive::{self, Settings};
use crate::{candidates, has_visible_window, memory_budget, warm, MIB, WarmReport};
use std::path::PathBuf;
use std::ffi::OsString;
use std::process::Command;
use std::time::{Duration, Instant};
use std::thread;

pub const HELP: &str = concat!("LaunchBoost ", env!("CARGO_PKG_VERSION"), "
Usage: launchboost [--warm] [--prepare-only] [--neighbors] [--asset PATH]...
  [--budget-mib 1..512] [--warm-ms 1..10000] [--timeout-ms 1..600000]
  [--mode window|responsive|exit] [--require-closed] [--cwd ABSOLUTE_DIR] [--auto POLICY | --train PAIRS --policy POLICY | --fingerprint] -- ABSOLUTE_EXE [ARGS...]
Windows window mode measures first visible top-level window of the launched PID.
Responsive mode requires a visible, titled, ownerless responsive window stable for 200ms; still only a readiness proxy.
Exit mode measures successful process completion (not GUI readiness).
--prepare-only warms the cache without starting the application.
--require-closed refuses window measurements if an exact local .exe is open or cannot be verified closed (Windows).
--auto uses a recent matching profile; otherwise starts normally.
--train evaluates paired CSV evidence and writes a NEW policy without launching.
--fingerprint reports the current local configuration ID without warming or launching.
Output: one JSON object. No cache clearing, no injection, no process killing.");

#[derive(Debug)]
pub struct Config { fingerprint_only:bool, warming: bool, prepare: bool, neighbors: bool, assets: Vec<PathBuf>,
    budget: u64, warm_ms: u64, timeout_ms: u64, window: bool, responsive:bool, require_closed:bool, cwd: Option<PathBuf>, exe: PathBuf, args: Vec<OsString>, auto: Option<PathBuf>, train: Option<PathBuf>, policy: Option<PathBuf> }
pub fn parse(args: Vec<OsString>) -> Result<Config,String> {
    let mut c = Config { fingerprint_only:false, warming:false, prepare:false, neighbors:false, assets:vec![],
        budget:64*MIB, warm_ms:1500, timeout_ms:60000, window:cfg!(windows), responsive:false,require_closed:false,cwd:None, exe:PathBuf::new(), args:vec![], auto:None, train:None, policy:None };
    let mut it = args.into_iter();
    while let Some(a) = it.next() {
        match a.to_str() {
            Some("--") => {
                c.exe = it.next().ok_or("missing executable")?.into();
                c.args = it.collect(); break;
            }
            Some("--warm") => c.warming = true,
            Some("--fingerprint") => c.fingerprint_only = true,
            Some("--require-closed")=>c.require_closed=true,
            Some("--prepare-only") => { c.prepare = true; c.warming = true; }
            Some("--neighbors") => c.neighbors = true,
            Some("--cwd") => c.cwd = Some(it.next().ok_or("missing working directory")?.into()),
            Some("--auto") => c.auto = Some(it.next().ok_or("missing policy")?.into()),
            Some("--train") => c.train = Some(it.next().ok_or("missing evidence CSV")?.into()),
            Some("--policy") => c.policy = Some(it.next().ok_or("missing output policy")?.into()),
            Some("--asset") => {
                if c.assets.len() >= 127 { return Err("too many assets".into()); }
                c.assets.push(it.next().ok_or("missing asset")?.into());
            }
            Some("--budget-mib" | "--warm-ms" | "--timeout-ms") => {
                let v = it.next().ok_or("missing numeric value")?;
                let n: u64 = v.to_str().ok_or("invalid numeric value")?.parse().map_err(|_| "invalid numeric value")?;
                match a.to_str() {
                    Some("--budget-mib") if (1..=512).contains(&n) => c.budget = n * MIB,
                    Some("--warm-ms") if (1..=10000).contains(&n) => c.warm_ms = n,
                    Some("--timeout-ms") if (1..=600000).contains(&n) => c.timeout_ms = n,
                    _ => return Err("numeric value out of range".into()),
                }
            }
            Some("--mode") => match it.next().as_deref().and_then(|s| s.to_str()) {
                Some("window") => {c.window=true;c.responsive=false;},
                Some("responsive") => {c.window=true;c.responsive=true;},
                Some("exit") => {c.window=false;c.responsive=false;},
                _ => return Err("mode must be window, responsive or exit".into()),
            },
            _ => return Err(format!("unknown option: {:?}", a)),
        }
    }
    if !c.exe.is_absolute() || !c.exe.is_file() { return Err("provide an absolute path to an existing executable".into()); }
    if c.cwd.as_ref().is_some_and(|p| !p.is_absolute() || !p.is_dir()) { return Err("working directory must be an absolute existing directory".into()); }
    #[cfg(windows)]
    if !c.exe.extension().and_then(|s|s.to_str()).is_some_and(|s|s.eq_ignore_ascii_case("exe") || s.eq_ignore_ascii_case("com")) {
        return Err("select the actual .exe or .com application, not a shortcut or script".into());
    }
    if c.window && !cfg!(windows) && !c.prepare && !c.fingerprint_only { return Err("window mode requires Windows".into()); }
    if !c.warming && c.auto.is_none() && c.train.is_none() && !c.fingerprint_only && (c.neighbors || !c.assets.is_empty()) { return Err("assets/neighbors require --warm or --prepare-only".into()); }
    if c.assets.iter().any(|p| !p.is_absolute() || !p.is_file()) { return Err("assets must be absolute existing file paths".into()); }
    if c.train.is_some() != c.policy.is_some() || (c.auto.is_some() && (c.warming || c.train.is_some())) || (c.train.is_some() && c.warming) {
        return Err("choose --warm, --auto POLICY, or --train PAIRS --policy POLICY; do not combine".into());
    }
    if c.fingerprint_only&&(c.warming||c.prepare||c.auto.is_some()||c.train.is_some()||c.policy.is_some()||c.require_closed){
        return Err("--fingerprint is a read-only configuration query; do not combine with launch or training actions.".into());
    }
    if c.require_closed&&(!cfg!(windows)||!c.window||c.prepare||c.train.is_some()){
        return Err("--require-closed is only for Windows window/responsive launch measurements.".into());
    }
    Ok(c)
}
impl Config {
    pub fn is_training(&self) -> bool { self.train.is_some() }
    pub fn is_fingerprint_query(&self)->bool{self.fingerprint_only}
    pub fn with_closed_preflight(mut self)->Self{self.require_closed=true;self}
}
fn settings(c:&Config, files:Vec<PathBuf>) -> Result<Settings,String>{
    Ok(Settings{exe:c.exe.clone(),args:c.args.clone(),cwd:effective_cwd(c)?,
        files,budget:c.budget,warm_ms:c.warm_ms,timeout_ms:c.timeout_ms,window:c.window,responsive:c.responsive,neighbors:c.neighbors})
}
/// Capture the same application/configuration identity used by an adaptive profile.
/// This is a metadata fingerprint, not a security or signature check.
pub fn profile_fingerprint(c:&Config)->Result<u64,String>{
    adaptive::fingerprint(&settings(c,candidates(&c.exe,&c.assets,c.neighbors))?).map_err(|e|e.to_string())
}
fn effective_cwd(c: &Config) -> Result<PathBuf,String> {
    match &c.cwd {
        Some(p) => p.canonicalize().map_err(|e|e.to_string()),
        None => std::env::current_dir().map_err(|e|e.to_string()),
    }
}
#[cfg(windows)]
fn wait_exit(child:&mut std::process::Child, started:Instant, timeout:Duration)->Result<Option<std::process::ExitStatus>,String>{
    use std::os::windows::io::AsRawHandle;
    #[link(name="kernel32")]
    extern "system"{fn WaitForSingleObject(handle:*mut std::ffi::c_void, milliseconds:u32)->u32;}
    let remaining=timeout.saturating_sub(started.elapsed());
    if remaining.is_zero(){return Ok(None);}
    // Win32 waits whole milliseconds; round up so a sub-millisecond remainder is not a zero wait.
    let millis=((remaining.as_nanos()+999_999)/1_000_000).min(u32::MAX as u128) as u32;
    // SAFETY: live Child owns the process handle for the duration of the wait.
    match unsafe{WaitForSingleObject(child.as_raw_handle(),millis)}{
        0 if started.elapsed() < timeout=>child.try_wait().map_err(|e|e.to_string()),
        0=>Ok(None),
        258=>Ok(None),
        _=>Err(std::io::Error::last_os_error().to_string()),
    }
}
#[cfg(not(windows))]
fn wait_exit(child:&mut std::process::Child, started:Instant, timeout:Duration)->Result<Option<std::process::ExitStatus>,String>{
    loop{
        let remaining=timeout.saturating_sub(started.elapsed());
        if remaining.is_zero(){return Ok(None);}
        if let Some(s)=child.try_wait().map_err(|e|e.to_string())?{
            return Ok(if started.elapsed()<timeout {Some(s)} else {None});
        }
        thread::sleep(Duration::from_millis(1).min(remaining));
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LaunchStatus {
    Prepared,
    NoFilesPrepared,
    Timeout,
    ExitedOk,
    ExitedBeforeReady,
    FirstVisibleWindow,
    ResponsiveWindow,
}
impl LaunchStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Prepared => "prepared",
            Self::NoFilesPrepared => "no_files_prepared",
            Self::Timeout => "timeout",
            Self::ExitedOk => "exited_ok",
            Self::ExitedBeforeReady => "exited_before_ready",
            Self::FirstVisibleWindow => "first_visible_window",
            Self::ResponsiveWindow => "responsive_window",
        }
    }
    pub fn success(self) -> bool {
        matches!(self, Self::Prepared | Self::ExitedOk | Self::FirstVisibleWindow | Self::ResponsiveWindow)
    }
}
#[derive(Debug)]
pub struct LaunchReport {
    pub warm_requested: bool,
    pub warm_enabled: bool,
    pub adaptive: bool,
    pub warm: WarmReport,
    pub launch_elapsed: Option<Duration>,
    pub total_elapsed: Duration,
    pub status: LaunchStatus,
    pub metrics: Option<crate::metrics::ProcessMetrics>,
}
impl LaunchReport {
    pub fn to_json(&self) -> String {
        let ms = |d: Duration| d.as_secs_f64()*1000.0;
        let metrics_json=self.metrics.map(crate::metrics::ProcessMetrics::to_json).unwrap_or("null".into());
        let elapsed_json = self.launch_elapsed.map(|d| format!("{:.3}", ms(d))).unwrap_or_else(||"null".into());
        format!("{{\"schema_version\":2,\"warm_requested\":{},\"warm_enabled\":{},\"warm_applied\":{},\"adaptive\":{},\"warm_files\":{},\"warm_bytes\":{},\"warm_errors\":{},\"warm_resource_stop\":{},\"budget_bytes\":{},\"warm_ms\":{:.3},\"launch_ms\":{},\"total_ms\":{:.3},\"status\":\"{}\",\"process_counters\":{}}}",
            self.warm_requested,self.warm_enabled,self.warm.bytes>0,self.adaptive,self.warm.files,self.warm.bytes,self.warm.failed,self.warm.resource_stop,self.warm.budget,ms(self.warm.elapsed),elapsed_json,ms(self.total_elapsed),self.status.as_str(),metrics_json)
    }
}
pub fn train(c: Config) -> Result<String,String> {
    let paths = candidates(&c.exe,&c.assets,c.neighbors);
    if let (Some(input),Some(output))=(&c.train,&c.policy){
        let pairs=adaptive::read_pairs(input).map_err(|e|e.to_string())?;
        let d=adaptive::decide(&pairs);
        let id=adaptive::fingerprint(&settings(&c,paths)?).map_err(|e|e.to_string())?;
        adaptive::save_policy(output,id,&d).map_err(|e|e.to_string())?;
        return Ok(format!("{{\"enabled\":{},\"pairs\":{},\"wins\":{},\"net_saving_ms\":{:.3},\"median_saving_ms\":{:.3},\"median_saving_pct\":{:.3}}}",d.enable,d.pairs,d.wins,d.net_saving_ms,d.median_saving_ms,d.median_saving_pct));
    }
    Err("training requires evidence and output policy".into())
}
fn ensure_closed(c:&Config)->Result<(),String>{
    if !c.require_closed{return Ok(());}
    if !cfg!(windows)||!c.window||c.prepare{return Err("Closed preflight requires a Windows window measurement.".into());}
    match crate::standby::verify_closed(&c.exe){
        Ok(true)=>Ok(()),
        Ok(false)=>Err("Launch measurement refused: target already running. Close it normally and retry.".into()),
        Err(_)=>Err("Launch measurement refused: could not verify the exact target is closed. No process was started.".into())
    }
}
fn prepare_admitted(requested:u64,admitted:u64,learned:bool,read:impl FnOnce(u64)->WarmReport)->WarmReport{
    let admitted=admitted.min(requested);
    if admitted==0 || (learned&&admitted<requested) {
        // A learned policy describes the calibrated budget, not an
        // arbitrarily reduced one under pressure. Launch normally.
        WarmReport{resource_stop:true,..WarmReport::default()}
    } else {
        let mut r=read(admitted);
        // An explicit manual request may use the admitted smaller budget,
        // but this is not comparable evidence for calibration.
        r.resource_stop|=admitted<requested;
        r
    }
}
pub fn execute(c: Config) -> Result<LaunchReport,String> {
    if c.train.is_some()||c.fingerprint_only { return Err("training and fingerprint queries are not launch operations".into()); }
    let all = Instant::now();
    ensure_closed(&c)?;
    // Read a single policy snapshot. A disabled profile needs no file discovery.
    let expected = c.auto.as_deref().and_then(adaptive::enabled_fingerprint);
    let paths = if c.warming || expected.is_some() { candidates(&c.exe,&c.assets,c.neighbors) } else { vec![] };
    let (paths,allowed) = if let Some(id)=expected {
        match settings(&c,paths) {
            Ok(s) => {
                let matches = adaptive::fingerprint(&s).ok()==Some(id);
                (s.files,matches)
            }
            Err(_) => (Vec::new(),false),
        }
    } else { (paths,false) };
    let enabled=c.warming||allowed;
    let r = if enabled {
        let admitted=memory_budget(c.budget);
        prepare_admitted(c.budget,admitted,allowed,|bytes|warm(&paths,bytes,Duration::from_millis(c.warm_ms)))
    } else { WarmReport::default() };
    let mut elapsed = None;
    let mut metrics=None;
    let mut status = if c.prepare { if r.bytes>0 { LaunchStatus::Prepared } else { LaunchStatus::NoFilesPrepared } } else { LaunchStatus::Timeout };
    if !c.prepare {
        let mut command = Command::new(&c.exe);
        command.args(&c.args).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
        if c.cwd.is_some() {command.current_dir(effective_cwd(&c)?);}
        // An app may have started while optional preparation was running.
        // Confirm again before the requested launch, without closing anything.
        ensure_closed(&c)?;
        let started = Instant::now();
        let mut child = command.spawn().map_err(|e| format!("launch failed: {e}"))?;
        let pid = child.id();
        let timeout=Duration::from_millis(c.timeout_ms);
        if !c.window {
            match wait_exit(&mut child,started,timeout)? {
                Some(exit)=>{
                    let observed=started.elapsed();
                    if observed<timeout {
                        if exit.success(){status=LaunchStatus::ExitedOk;elapsed=Some(observed);}
                        else{status=LaunchStatus::ExitedBeforeReady;}
                    }
                },
                None=>{}
            }
        }else{
            let mut stable=crate::readiness::StableWindow::default();
            loop {
            if started.elapsed() >= timeout {break;}
            if child.try_wait().map_err(|e| e.to_string())?.is_some() {
                if started.elapsed() < timeout { status = LaunchStatus::ExitedBeforeReady; }
                break;
            }
            let ready=if c.responsive{
                let target=crate::readiness::responsive_candidate(pid,timeout.saturating_sub(started.elapsed()));
                stable.observe(target,Instant::now())
            }else{has_visible_window(pid)};
            if ready {
                // A window can disappear while the bounded probe is in
                // progress. Require the exact child still alive before
                // recording its readiness, just as the standby probe does.
                let exited=child.try_wait().map_err(|e|e.to_string())?.is_some();
                let observed=started.elapsed();
                if observed<timeout {
                    if exited{status=LaunchStatus::ExitedBeforeReady;}
                    else{status=if c.responsive{LaunchStatus::ResponsiveWindow}else{LaunchStatus::FirstVisibleWindow};elapsed=Some(observed);}
                }
                break;
            }
            if started.elapsed() >= timeout { break; }
            thread::sleep(Duration::from_millis(if c.responsive{25}else{5}).min(timeout.saturating_sub(started.elapsed())));
        }
        }
        // Read counters after the readiness timestamp, from this exact child only.
        metrics=crate::metrics::collect(&child);
        // Never kill a user's application, even after a timeout.
    }
    Ok(LaunchReport { warm_requested:c.warming||c.auto.is_some(),warm_enabled:enabled,adaptive:c.auto.is_some(),warm:r,launch_elapsed:elapsed,total_elapsed:all.elapsed(),status,metrics })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn adaptive_policy_does_not_read_on_reduced_budget(){
        for admitted in [0,32*MIB]{
            let report=prepare_admitted(64*MIB,admitted,true,|_|panic!("reduced learned budget read"));
            assert!(report.resource_stop);
            assert_eq!(report.bytes,0);
        }
        let report=prepare_admitted(64*MIB,32*MIB,false,|budget|
            WarmReport{budget,bytes:1024,..WarmReport::default()});
        assert!(report.resource_stop);
        assert_eq!((report.budget,report.bytes),(32*MIB,1024));
        let report=prepare_admitted(64*MIB,64*MIB,true,|budget|
            WarmReport{budget,bytes:1024,..WarmReport::default()});
        assert!(!report.resource_stop);
        assert_eq!(report.budget,64*MIB);
    }
}
