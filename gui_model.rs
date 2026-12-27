//! Front-end request construction and result display, independent of Win32 controls.
use crate::engine::{self, Config, LaunchReport, LaunchStatus};
use std::{ffi::OsString, path::PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Measure,
    PrepareAndLaunch,
    PrepareOnly,
    Adaptive,
}
#[derive(Debug)]
pub struct Request {
    pub executable: PathBuf,
    pub arguments: Vec<OsString>,
    pub action: Action,
    pub working_directory: Option<PathBuf>,
    pub window_mode: bool,
    pub timeout_ms: u64,
    pub policy: Option<PathBuf>,
}
impl Request {
    pub fn config(self) -> Result<Config,String> {
        let mut args: Vec<OsString> = vec![
            "--mode".into(), if self.window_mode {"window"} else {"exit"}.into(),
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
    }
}
pub fn summary(report: &LaunchReport) -> String {
    let timing=report.launch_elapsed.map(|d|format!("{:.1} ms",d.as_secs_f64()*1000.0)).unwrap_or_else(||"Not measured".into());
    let decision=if report.adaptive{if report.warm_enabled{"\r\nProfile: preparation enabled."}else{"\r\nProfile: normal launch (disabled, missing, expired or mismatched)."}}else{""};
    format!("{}\r\nLaunch: {}\r\nPreparation: {:.1} ms\r\nTotal: {:.1} ms\r\nPrepared: {:.2} MiB ({:} files){}",
        status_text(report.status), timing,report.warm.elapsed.as_secs_f64()*1000.0,
        report.total_elapsed.as_secs_f64()*1000.0,report.warm.bytes as f64/crate::MIB as f64,report.warm.files,decision)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn settings_are_fingerprinted_like_cli_and_arguments_are_not_launcher_flags() {
        let exe=std::env::current_exe().unwrap();
        let cwd=exe.parent().unwrap().to_path_buf();
        let args:Vec<OsString>=vec!["--warm".into(),"two words".into(),"".into()];
        let config=Request{executable:exe.clone(),arguments:args.clone(),action:Action::Measure,working_directory:Some(cwd.clone()),window_mode:false,timeout_ms:120000,policy:None}.config().unwrap();
        let mut cli:Vec<OsString>=vec!["--mode".into(),"exit".into(),"--timeout-ms".into(),"120000".into(),"--cwd".into(),cwd.as_os_str().into(),"--".into(),exe.as_os_str().into()];
        cli.extend(args);
        assert_eq!(engine::profile_fingerprint(&config).unwrap(),engine::profile_fingerprint(&engine::parse(cli).unwrap()).unwrap());
        let changed=Request{executable:exe,arguments:vec![],action:Action::Measure,working_directory:Some(cwd),window_mode:false,timeout_ms:120000,policy:None}.config().unwrap();
        assert_ne!(engine::profile_fingerprint(&config).unwrap(),engine::profile_fingerprint(&changed).unwrap());
    }
    #[cfg(unix)]
    #[test]
    fn literal_arguments_reach_target_without_shell() {
        let exe=std::path::Path::new("/usr/bin/test");
        if !exe.is_file(){return}
        let req=Request{executable:exe.into(),arguments:vec!["a & b".into(),"=".into(),"a & b".into()],action:Action::Measure,working_directory:None,window_mode:false,timeout_ms:10000,policy:None};
        let r=engine::execute(req.config().unwrap()).unwrap();
        assert!(r.status.success()&&!r.warm_requested);
    }
    #[test]
    fn invalid_deadline_is_rejected() {
        let exe=std::env::current_exe().unwrap();
        let req=Request{arguments:vec![],executable:exe,action:Action::Measure,working_directory:None,window_mode:false,timeout_ms:0,policy:None};
        assert!(req.config().is_err());
    }
    #[cfg(unix)]
    #[test]
    fn baseline_request_does_not_warm() {
        let exe=std::path::Path::new("/usr/bin/true");
        if !exe.is_file() { return; }
        let req=Request{arguments:vec![],executable:exe.into(),action:Action::Measure,working_directory:None,window_mode:false,timeout_ms:10000,policy:None};
        let report=engine::execute(req.config().unwrap()).unwrap();
        assert_eq!(report.status,LaunchStatus::ExitedOk);
        assert!(!report.warm_requested && !report.warm_enabled);
        assert_eq!(report.warm.bytes,0);
    }
    #[test]
    fn prepare_only_returns_typed_result() {
        let exe=std::env::current_exe().unwrap();
        let req=Request{arguments:vec![],executable:exe,action:Action::PrepareOnly,working_directory:None,window_mode:false,timeout_ms:10000,policy:None};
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
        let req=Request{arguments:vec![],executable:exe.into(),action:Action::Adaptive,working_directory:None,window_mode:false,timeout_ms:10000,policy:Some(path)};
        let report=engine::execute(req.config().unwrap()).unwrap();
        assert!(report.adaptive&&!report.warm_enabled&&report.status.success());
        assert!(summary(&report).contains("Profile: normal launch"));
    }

}
