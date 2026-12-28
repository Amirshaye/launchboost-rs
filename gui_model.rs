//! Front-end request construction and result display, independent of Win32 controls.
use crate::engine::{self, Config, LaunchReport, LaunchStatus};
use std::{ffi::OsString, path::PathBuf, time::{Duration,Instant}};

/// Short-cadence joint standby/cache resource observation. Forced boundaries
/// may never reuse an old pass, including after a fast final cache read.
pub struct JointCacheAdmission { checked:Option<Instant>, allowed:bool }
impl JointCacheAdmission {
    pub fn new()->Self{Self{checked:None,allowed:false}}
    pub fn check(&mut self,now:Instant,force:bool,read:impl FnOnce()->bool)->bool{
        if force||self.checked.map_or(true,|at|now.saturating_duration_since(at)>=Duration::from_millis(250)){
            self.allowed=read();self.checked=Some(now);
        }
        self.allowed
    }
    pub fn last_allowed(&self)->bool{self.allowed}
}
impl Default for JointCacheAdmission{fn default()->Self{Self::new()}}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Measure,
    PrepareAndLaunch,
    PrepareOnly,
    Adaptive,
}
/// Explicit opt-in preparation options. Defaults preserve the current engine
/// limits; baseline launches deliberately ignore preparation-only settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreparationOptions {
    pub assets: Vec<PathBuf>,
    pub neighbors: bool,
    pub budget_mib: u64,
    pub warm_ms: u64,
}
impl Default for PreparationOptions {
    fn default()->Self{Self{assets:vec![],neighbors:false,budget_mib:64,warm_ms:1500}}
}
impl PreparationOptions {
    /// Validate the complete selection before changing the in-memory list.
    /// No files are copied, deleted or modified.
    pub fn append_assets(&mut self, candidates: Vec<PathBuf>)->Result<usize,String>{
        let mut next=self.assets.clone();
        for p in candidates {
            if !p.is_absolute()||!p.is_file(){return Err("Select existing absolute application files.".into());}
            let p=p.canonicalize().map_err(|e|e.to_string())?;
            if !next.contains(&p){next.push(p);}
            if next.len()>127{return Err("Choose at most 127 application files.".into());}
        }
        let added=next.len()-self.assets.len();self.assets=next;Ok(added)
    }
}
#[derive(Debug, Clone)]
pub struct Request {
    pub executable: PathBuf,
    pub arguments: Vec<OsString>,
    pub action: Action,
    pub working_directory: Option<PathBuf>,
    pub window_mode: bool,
    pub responsive_window:bool,
    pub timeout_ms: u64,
    pub policy: Option<PathBuf>,
    pub preparation: PreparationOptions,
}
/// Immutable settings of a measured series, not a security fingerprint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MeasurementContext {
    pub executable: PathBuf,
    pub arguments: Vec<OsString>,
    pub working_directory: Option<PathBuf>,
    pub window_mode: bool,
    pub responsive_window:bool,
    pub timeout_ms: u64,
    pub preparation: PreparationOptions,
}
impl MeasurementContext{
    pub fn readiness(&self)->&'static str{if self.responsive_window{"responsive window"}else if self.window_mode{"first window"}else{"process exit"}}
    pub fn differs_from(&self,current:Option<&Self>)->bool{current!=Some(self)}
}
impl Request {
    pub fn context(&self)->MeasurementContext{MeasurementContext{executable:self.executable.clone(),arguments:self.arguments.clone(),working_directory:self.working_directory.clone(),window_mode:self.window_mode,responsive_window:self.responsive_window,timeout_ms:self.timeout_ms,preparation:self.preparation.clone()}}
    /// Fingerprint the prepared counterpart even for a normal trial, so the
    /// guided sequence tests one fixed target plus the same intended asset set.
    pub fn calibration_identity(&self)->Result<u64,String>{
        let mut prepared=self.clone();
        prepared.action=Action::PrepareAndLaunch;prepared.policy=None;
        engine::profile_fingerprint(&prepared.config()?)
    }
    pub fn config(self) -> Result<Config,String> {
        let mut args: Vec<OsString> = vec![
            "--mode".into(), if self.responsive_window {"responsive"}else if self.window_mode {"window"} else {"exit"}.into(),
            "--timeout-ms".into(), self.timeout_ms.to_string().into(),
        ];
        match self.action {
            Action::Measure => {},
            Action::PrepareAndLaunch => args.push("--warm".into()),
            Action::PrepareOnly => args.push("--prepare-only".into()),
            Action::Adaptive => {
                let policy=self.policy.ok_or("Select a saved policy first.")?;
                if !policy.is_absolute(){return Err("Choose an absolute policy path.".into());}
                args.extend(["--auto".into(),policy.into_os_string()]);
            },
        }
        if self.action!=Action::Measure {
            let p=self.preparation;
            if p.assets.len()>127{return Err("Choose at most 127 application files.".into());}
            args.extend(["--budget-mib".into(),p.budget_mib.to_string().into(),"--warm-ms".into(),p.warm_ms.to_string().into()]);
            if p.neighbors{args.push("--neighbors".into());}
            for asset in p.assets{args.extend(["--asset".into(),asset.into_os_string()]);}
        }
        if let Some(dir)=self.working_directory {
            args.extend(["--cwd".into(),dir.into_os_string()]);
        }
        // Preserve the executable and each argument as separate native strings.
        // Everything after -- belongs to the target, never to the shell or launcher.
        args.extend(["--".into(),self.executable.into_os_string()]);
        args.extend(self.arguments);
        engine::parse(args)
    }
}
/// Compact the fixed native layout when system scaling would exceed the work area.
/// The user retains system text scaling unless it would make controls inaccessible.
pub fn fit_dpi(desired:i32,work_width:i32,work_height:i32)->i32{
    let desired=desired.clamp(96,480);
    if work_width<=0||work_height<=0{return desired;}
    let limit=((work_width as i64*96/1200).min(work_height as i64*96/780)).clamp(56,480) as i32;
    desired.min(limit)
}
pub fn status_text(status: LaunchStatus) -> &'static str {
    match status {
        LaunchStatus::Prepared => "Cache preparation completed. No application was launched.",
        LaunchStatus::NoFilesPrepared => "No file bytes were prepared.",
        LaunchStatus::Timeout => "Readiness was not detected before the deadline. The application was not closed.",
        LaunchStatus::ExitedOk => "Application exited successfully.",
        LaunchStatus::ExitedBeforeReady => "Application exited before readiness was observed.",
        LaunchStatus::FirstVisibleWindow => "First visible window detected. This is not necessarily full application readiness.",
        LaunchStatus::ResponsiveWindow => "Responsive top-level window observed for 200 ms. This is not full application readiness.",
    }
}
pub fn summary(report: &LaunchReport) -> String {
    let timing=report.launch_elapsed.map(|d|format!("{:.1} ms",d.as_secs_f64()*1000.0)).unwrap_or_else(||"Not measured".into());
    let decision=if report.adaptive{if report.warm_enabled{"\r\nProfile: preparation enabled."}else{"\r\nProfile: normal launch (disabled, missing, expired or mismatched)."}}else{""};
    let resource=if report.warm.resource_stop{"\r\nPreparation stopped to preserve available RAM/commit. No application was closed."}else{""};
    let counters=report.metrics.map(|m|format!("\r\n{}",m.display())).unwrap_or_default();
    format!("{}\r\nLaunch: {}\r\nPreparation: {:.1} ms\r\nTotal: {:.1} ms\r\nPrepared: {:.2} MiB ({:} files){}{}{}",
        status_text(report.status), timing,report.warm.elapsed.as_secs_f64()*1000.0,
        report.total_elapsed.as_secs_f64()*1000.0,report.warm.bytes as f64/crate::MIB as f64,report.warm.files,decision,resource,counters)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn settings_are_fingerprinted_like_cli_and_arguments_are_not_launcher_flags() {
        let exe=std::env::current_exe().unwrap();
        let cwd=exe.parent().unwrap().to_path_buf();
        let args:Vec<OsString>=vec!["--warm".into(),"two words".into(),"".into()];
        let config=Request{preparation:PreparationOptions::default(),executable:exe.clone(),arguments:args.clone(),action:Action::Measure,working_directory:Some(cwd.clone()),window_mode:false,responsive_window:false,timeout_ms:120000,policy:None}.config().unwrap();
        let mut cli:Vec<OsString>=vec!["--mode".into(),"exit".into(),"--timeout-ms".into(),"120000".into(),"--cwd".into(),cwd.as_os_str().into(),"--".into(),exe.as_os_str().into()];
        cli.extend(args);
        assert_eq!(engine::profile_fingerprint(&config).unwrap(),engine::profile_fingerprint(&engine::parse(cli).unwrap()).unwrap());
        let changed=Request{preparation:PreparationOptions::default(),executable:exe,arguments:vec![],action:Action::Measure,working_directory:Some(cwd),window_mode:false,responsive_window:false,timeout_ms:120000,policy:None}.config().unwrap();
        assert_ne!(engine::profile_fingerprint(&config).unwrap(),engine::profile_fingerprint(&changed).unwrap());
    }
    #[cfg(unix)]
    #[test]
    fn literal_arguments_reach_target_without_shell() {
        let exe=std::path::Path::new("/usr/bin/test");
        if !exe.is_file(){return}
        let req=Request{preparation:PreparationOptions::default(),executable:exe.into(),arguments:vec!["a & b".into(),"=".into(),"a & b".into()],action:Action::Measure,working_directory:None,window_mode:false,responsive_window:false,timeout_ms:10000,policy:None};
        let r=engine::execute(req.config().unwrap()).unwrap();
        assert!(r.status.success()&&!r.warm_requested);
    }
    #[test]
    fn measured_readiness_does_not_change_when_current_settings_change(){
        let mut r=Request{preparation:PreparationOptions::default(),executable:std::env::current_exe().unwrap(),arguments:vec![],action:Action::Measure,working_directory:None,window_mode:true,responsive_window:false,timeout_ms:60000,policy:None};
        let prior=r.context();assert!(!prior.differs_from(Some(&r.context())));
        r.window_mode=false;assert!(prior.differs_from(Some(&r.context())));assert_eq!(prior.readiness(),"first window");
        r.window_mode=true;r.timeout_ms=120000;assert!(prior.differs_from(Some(&r.context())));
        r.timeout_ms=60000;r.preparation.neighbors=true;assert!(prior.differs_from(Some(&r.context())));
        assert!(prior.differs_from(None));
    }
    #[test]
    fn append_assets_is_atomic_and_deduplicated(){
        let exe=std::env::current_exe().unwrap();let mut p=PreparationOptions::default();
        assert_eq!(p.append_assets(vec![exe.clone(),exe.clone()]).unwrap(),1);
        let before=p.clone();
        assert!(p.append_assets(vec![exe.parent().unwrap().into()]).is_err());
        assert_eq!(p,before);
        assert_eq!(p.append_assets(vec![exe]).unwrap(),0);
    }
    #[test]
    fn asset_and_budget_identity_matches_cli_and_changes(){
        let exe=std::env::current_exe().unwrap();
        let root=std::env::temp_dir().join(format!("lb-gui-assets-{}-{}",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        std::fs::create_dir(&root).unwrap();let asset=root.join("asset data.bin");std::fs::write(&asset,b"data").unwrap();
        let mut req=Request{preparation:PreparationOptions{assets:vec![asset.clone()],neighbors:false,budget_mib:32,warm_ms:750},executable:exe.clone(),arguments:vec![],action:Action::Measure,working_directory:Some(root.clone()),window_mode:false,responsive_window:false,timeout_ms:10000,policy:None};
        let id=req.calibration_identity().unwrap();
        let cli=engine::parse(vec!["--warm".into(),"--asset".into(),asset.as_os_str().into(),"--budget-mib".into(),"32".into(),"--warm-ms".into(),"750".into(),"--cwd".into(),root.as_os_str().into(),"--mode".into(),"exit".into(),"--timeout-ms".into(),"10000".into(),"--".into(),exe.as_os_str().into()]).unwrap();
        assert_eq!(id,engine::profile_fingerprint(&cli).unwrap());
        req.preparation.budget_mib=64;assert_ne!(id,req.calibration_identity().unwrap());
        req.preparation.neighbors=true;assert_ne!(id,req.calibration_identity().unwrap());
        std::fs::remove_file(&asset).unwrap();assert!(req.calibration_identity().is_err());
        std::fs::remove_dir(root).unwrap();
    }
    #[cfg(unix)]
    #[test]
    fn baseline_does_not_read_missing_preparation_assets(){
        let exe=std::path::Path::new("/usr/bin/true");if !exe.is_file(){return}
        let req=Request{preparation:PreparationOptions{assets:vec![std::env::temp_dir().join(format!("lb-missing-{}",std::process::id()))],neighbors:true,budget_mib:32,warm_ms:100},executable:exe.into(),arguments:vec![],action:Action::Measure,working_directory:None,window_mode:false,responsive_window:false,timeout_ms:10000,policy:None};
        assert!(req.calibration_identity().is_err());
        let r=engine::execute(req.config().unwrap()).unwrap();
        assert!(r.status.success()&&!r.warm_requested&&r.warm.bytes==0);
    }
    #[test]
    fn invalid_deadline_is_rejected() {
        let exe=std::env::current_exe().unwrap();
        let req=Request{preparation:PreparationOptions::default(),arguments:vec![],executable:exe,action:Action::Measure,working_directory:None,window_mode:false,responsive_window:false,timeout_ms:0,policy:None};
        assert!(req.config().is_err());
    }
    #[cfg(unix)]
    #[test]
    fn baseline_request_does_not_warm() {
        let exe=std::path::Path::new("/usr/bin/true");
        if !exe.is_file() { return; }
        let req=Request{preparation:PreparationOptions::default(),arguments:vec![],executable:exe.into(),action:Action::Measure,working_directory:None,window_mode:false,responsive_window:false,timeout_ms:10000,policy:None};
        let report=engine::execute(req.config().unwrap()).unwrap();
        assert_eq!(report.status,LaunchStatus::ExitedOk);
        assert!(!report.warm_requested && !report.warm_enabled);
        assert_eq!(report.warm.bytes,0);
    }
    #[test]
    fn prepare_only_returns_typed_result() {
        let exe=std::env::current_exe().unwrap();
        let req=Request{preparation:PreparationOptions::default(),arguments:vec![],executable:exe,action:Action::PrepareOnly,working_directory:None,window_mode:false,responsive_window:false,timeout_ms:10000,policy:None};
        let report=engine::execute(req.config().unwrap()).unwrap();
        // Low physical memory may legitimately disable preparation.
        assert!(matches!(report.status,LaunchStatus::Prepared|LaunchStatus::NoFilesPrepared));
        assert!(report.warm_requested);
        assert!(report.launch_elapsed.is_none());
        assert!(summary(&report).contains("Launch: Not measured"));
    }
    #[test]
    fn timeout_text_never_claims_ready_or_terminated() {
        assert!(status_text(LaunchStatus::Timeout).contains("not closed"));
        assert!(status_text(LaunchStatus::FirstVisibleWindow).contains("not necessarily"));
    }
    #[test] fn compact_scaling_keeps_layout_accessible(){
        assert_eq!(fit_dpi(96,1920,1040),96);
        assert!(fit_dpi(192,1920,1040)<192);
        assert_eq!(fit_dpi(144,0,0),144);
        assert!(fit_dpi(96,800,600)>=56);
    }
    #[cfg(unix)]
    #[test] fn adaptive_missing_profile_is_normal_launch(){
        let exe=std::path::Path::new("/usr/bin/true");
        if !exe.is_file(){return}
        let path=std::env::temp_dir().join(format!("lb-absent-policy-{}",std::process::id()));
        assert!(!path.exists());
        let req=Request{preparation:PreparationOptions::default(),arguments:vec![],executable:exe.into(),action:Action::Adaptive,working_directory:None,window_mode:false,responsive_window:false,timeout_ms:10000,policy:Some(path)};
        let report=engine::execute(req.config().unwrap()).unwrap();
        assert!(report.adaptive&&!report.warm_enabled&&report.status.success());
        assert!(summary(&report).contains("Profile: normal launch"));
    }

}


#[cfg(test)]
mod admission_tests {
    use super::*;
    #[test] fn forced_joint_headroom_never_reuses_previous_pass(){
        let t=Instant::now();let mut check=JointCacheAdmission::new();
        assert!(check.check(t,false,||true));
        assert!(check.check(t+Duration::from_millis(1),false,||panic!("cached probe")));
        assert!(!check.check(t+Duration::from_millis(2),true,||false));
        assert!(!check.last_allowed());
        assert!(!check.check(t+Duration::from_millis(3),false,||panic!("cached rejection")));
        assert!(check.check(t+Duration::from_millis(252),false,||true));
    }
}
