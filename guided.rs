//! Explicit, user-stepped paired calibration for a future desktop workflow.
//! This model never launches, closes, or touches an application by itself.
use crate::{adaptive::{self,Decision,Pair},engine::{LaunchReport,LaunchStatus},gui_model::Action};
use std::{fs::OpenOptions,io::{self,Write},path::Path};

pub const DEFAULT_PAIRS:usize=8;
#[derive(Debug)]
pub struct GuidedCalibration {
    target_pairs:usize,
    window_mode:bool,
    responsive_window:bool,
    identity:u64,
    pairs:Vec<Pair>,
    pending:Option<(f64,f64)>,
    trial:usize,
    cancelled:bool,
}
impl GuidedCalibration {
    pub fn new(target_pairs:usize,window_mode:bool,identity:u64)->Result<Self,&'static str>{
        Self::new_with_readiness(target_pairs,window_mode,false,identity)
    }
    pub fn new_with_readiness(target_pairs:usize,window_mode:bool,responsive_window:bool,identity:u64)->Result<Self,&'static str>{
        if !(8..=40).contains(&target_pairs){return Err("Choose 8 to 40 pairs.")}
        if responsive_window&&!window_mode{return Err("Responsive readiness requires window mode.")}
        Ok(Self{target_pairs,window_mode,responsive_window,identity,pairs:Vec::with_capacity(target_pairs),pending:None,trial:0,cancelled:false})
    }
    /// The user must close the target themselves and explicitly invoke every trial.
    /// Alternate pair order to balance first/second effects; no system cache flush.
    pub fn next_action(&self)->Option<Action>{
        if self.cancelled||self.trial>=self.target_pairs*2{return None;}
        let first_warm=(self.trial/2)%2!=0;
        let warm=if self.trial%2==0{first_warm}else{!first_warm};
        Some(if warm {Action::PrepareAndLaunch}else{Action::Measure})
    }
    pub fn completed_pairs(&self)->usize{self.pairs.len()}
    pub fn measured_pairs(&self)->&[Pair]{&self.pairs}
    pub fn trial_count(&self)->usize{self.trial}
    pub fn target_pairs(&self)->usize{self.target_pairs}
    pub fn cancelled(&self)->bool{self.cancelled}
    pub fn identity(&self)->u64{self.identity}
    pub fn verify_identity(&mut self,current:Option<u64>)->Result<(),&'static str>{
        if current!=Some(self.identity){
            self.cancel();
            return Err("Application or launch settings changed. Restart calibration.");
        }
        Ok(())
    }
    pub fn cancel(&mut self){self.cancelled=true;self.pending=None;}
    /// Check the observed report, rather than trusting elapsed values from the UI.
    /// Failure does not advance a trial: ask the user to retry after closing the target.
    pub fn record(&mut self,report:&LaunchReport,current:Option<u64>)->Result<(),&'static str>{
        self.verify_identity(current)?;
        let action=self.next_action().ok_or("No active trial.")?;
        let expected=if self.responsive_window{LaunchStatus::ResponsiveWindow}else if self.window_mode{LaunchStatus::FirstVisibleWindow}else{LaunchStatus::ExitedOk};
        if report.status!=expected{return Err("Readiness was not observed; repeat this trial.")}
        let warm=action==Action::PrepareAndLaunch;
        if report.warm_requested!=warm || report.adaptive || report.warm_enabled!=warm{
            return Err("Trial mode did not match the calibration step.");
        }
        if warm && report.warm.resource_stop{return Err("Preparation stopped on memory/commit headroom; repeat with sufficient resources.")}
        if warm && report.warm.failed != 0 {
            return Err("Preparation had read errors. Check the files and repeat this trial.");
        }
        if warm&&report.warm.bytes==0{return Err("No files were prepared; cannot evaluate this warmed trial.")}
        let ms=|d:std::time::Duration| d.as_secs_f64()*1000.0;
        let launch=report.launch_elapsed.map(ms).ok_or("No launch time was measured.")?;
        let total=ms(report.total_elapsed);
        if !launch.is_finite()||!total.is_finite()||launch<0.001||total<launch||total>3_600_000.0{
            return Err("Invalid timing; repeat this trial.");
        }
        if self.trial%2==0{self.pending=Some((launch,total));}
        else {
            let first=self.pending.take().ok_or("Missing first measurement.")?;
            let (b,w)=if warm{(first,(launch,total))}else{((launch,total),first)};
            self.pairs.push(Pair{baseline_launch:b.0,warm_launch:w.0,baseline_total:b.1,warm_total:w.1});
        }
        self.trial+=1;
        Ok(())
    }
    pub fn decision(&self)->Option<Decision>{
        if self.cancelled||self.pairs.len()!=self.target_pairs{return None;}
        Some(adaptive::decide(&self.pairs))
    }
    /// Only complete datasets qualify for policy evidence; never overwrite a file.
    pub fn save_evidence(&self,path:&Path)->io::Result<()>{
        if self.decision().is_none(){return Err(io::Error::new(io::ErrorKind::InvalidInput,"calibration incomplete"));}
        let mut file=OpenOptions::new().write(true).create_new(true).open(path)?;
        writeln!(file,"baseline_launch_ms,warm_launch_ms,baseline_total_ms,warm_total_ms")?;
        for p in &self.pairs{
            writeln!(file,"{:.6},{:.6},{:.6},{:.6}",p.baseline_launch,p.warm_launch,p.baseline_total,p.warm_total)?;
        }
        file.sync_all()
    }
    /// Save complete evidence and a matching policy. No overwrite; no policy from a
    /// cancelled session, a changed target, or a failed evidence write.
    pub fn save_profile(&self,evidence:&Path,policy:&Path,current:Option<u64>)->io::Result<Decision>{
        if current!=Some(self.identity){return Err(io::Error::new(io::ErrorKind::InvalidInput,"application/settings changed; recalibrate"));}
        let decision=self.decision().ok_or_else(||io::Error::new(io::ErrorKind::InvalidInput,"calibration incomplete"))?;
        if evidence==policy{return Err(io::Error::new(io::ErrorKind::InvalidInput,"choose two distinct outputs"));}
        for path in [evidence,policy]{
            match std::fs::symlink_metadata(path){
                Ok(_)=>return Err(io::Error::new(io::ErrorKind::AlreadyExists,"choose a new filename")),
                Err(e) if e.kind()==io::ErrorKind::NotFound=>{},
                Err(e)=>return Err(e),
            }
        }
        self.save_evidence(evidence)?;
        adaptive::save_policy(policy,self.identity,&decision)?;
        Ok(decision)
    }

}
#[cfg(test)]
mod tests{
    use super::*;
    use crate::WarmReport;
    use std::time::Duration;
    fn report(warm:bool,total:u64,status:LaunchStatus)->LaunchReport{
        LaunchReport{warm_requested:warm,warm_enabled:warm,adaptive:false,
            warm:WarmReport{bytes:if warm{4096}else{0},..WarmReport::default()},
            launch_elapsed:Some(Duration::from_millis(total-1)),total_elapsed:Duration::from_millis(total),status,metrics:None}
    }
    #[test] fn partial_read_does_not_consume_pending_baseline(){
        let mut cal=GuidedCalibration::new(8,false,123).unwrap();
        cal.record(&report(false,500,LaunchStatus::ExitedOk),Some(123)).unwrap();
        let mut partial=report(true,350,LaunchStatus::ExitedOk);
        partial.warm.failed=1;
        assert!(cal.record(&partial,Some(123)).is_err());
        assert_eq!(cal.trial_count(),1);
        partial.warm.failed=0;partial.warm.resource_stop=true;
        assert!(cal.record(&partial,Some(123)).is_err());
        assert_eq!(cal.trial_count(),1);
        cal.record(&report(true,400,LaunchStatus::ExitedOk),Some(123)).unwrap();
        assert_eq!(cal.measured_pairs()[0].baseline_total,500.0);
        assert_eq!(cal.measured_pairs()[0].warm_total,400.0);
    }
    #[test] fn both_orders_and_complete_decision(){
        let mut cal=GuidedCalibration::new(8,true,123).unwrap();
        assert_eq!(cal.next_action(),Some(Action::Measure));
        for i in 0..16{
            let warm=cal.next_action()==Some(Action::PrepareAndLaunch);
            assert_eq!(warm, [false,true,true,false][i%4]);
            cal.record(&report(warm,if warm{400}else{500},LaunchStatus::FirstVisibleWindow),Some(123)).unwrap();
            assert_eq!(cal.completed_pairs(),(i+1)/2);
            if i<15{assert!(cal.decision().is_none());}
        }
        assert!(cal.decision().unwrap().enable);
        assert!(cal.next_action().is_none());
    }
    #[test] fn responsive_calibration_refuses_visible_only(){
        let mut cal=GuidedCalibration::new_with_readiness(8,true,true,123).unwrap();
        assert!(cal.record(&report(false,500,LaunchStatus::FirstVisibleWindow),Some(123)).is_err());
        assert_eq!(cal.trial_count(),0);
        cal.record(&report(false,500,LaunchStatus::ResponsiveWindow),Some(123)).unwrap();
        assert_eq!(cal.trial_count(),1);
    }
    #[test] fn timeout_and_wrong_mode_do_not_advance(){
        let mut cal=GuidedCalibration::new(8,true,123).unwrap();
        assert!(cal.record(&report(false,500,LaunchStatus::Timeout),Some(123)).is_err());
        assert!(cal.record(&report(true,400,LaunchStatus::FirstVisibleWindow),Some(123)).is_err());
        assert_eq!(cal.trial_count(),0);
        cal.record(&report(false,500,LaunchStatus::FirstVisibleWindow),Some(123)).unwrap();
        let mut r=report(true,400,LaunchStatus::FirstVisibleWindow);r.warm.bytes=0;
        assert!(cal.record(&r,Some(123)).is_err());
        assert_eq!(cal.trial_count(),1);assert_eq!(cal.completed_pairs(),0);
    }
    #[test] fn negative_result_and_cancel_fail_closed(){
        let mut cal=GuidedCalibration::new(8,true,123).unwrap();
        for _ in 0..16 {
            let warm=cal.next_action()==Some(Action::PrepareAndLaunch);
            cal.record(&report(warm,if warm{550}else{500},LaunchStatus::FirstVisibleWindow),Some(123)).unwrap();
        }
        assert!(!cal.decision().unwrap().enable);
        let mut partial=GuidedCalibration::new(8,true,123).unwrap();
        partial.record(&report(false,500,LaunchStatus::FirstVisibleWindow),Some(123)).unwrap();
        partial.cancel();
        assert!(partial.next_action().is_none()&&partial.decision().is_none());
        assert!(partial.save_evidence(Path::new("never-create.csv")).is_err());
    }
    #[test] fn changed_identity_cancels_and_profile_roundtrip(){
        let mut changed=GuidedCalibration::new(8,true,123).unwrap();
        assert!(changed.verify_identity(Some(124)).is_err()&&changed.cancelled());
        assert!(changed.decision().is_none());
        let mut cal=GuidedCalibration::new(8,true,123).unwrap();
        for _ in 0..16{
            let warm=cal.next_action()==Some(Action::PrepareAndLaunch);
            cal.record(&report(warm,if warm{400}else{500},LaunchStatus::FirstVisibleWindow),Some(123)).unwrap();
        }
        let dir=std::env::temp_dir().join(format!("lb-guided-profile-{}-{}",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        std::fs::create_dir(&dir).unwrap();
        let evidence=dir.join("pairs.csv");let policy=dir.join("test.policy");
        assert!(cal.save_profile(&evidence,&policy,Some(124)).is_err());
        assert!(!evidence.exists()&&!policy.exists());
        let d=cal.save_profile(&evidence,&policy,Some(123)).unwrap();
        assert!(d.enable&&adaptive::policy_allows(&policy,123)&&!adaptive::policy_allows(&policy,124));
        assert_eq!(adaptive::read_pairs(&evidence).unwrap().len(),8);
        let before=std::fs::read(&policy).unwrap();
        assert!(cal.save_profile(&evidence,&policy,Some(123)).is_err());
        assert_eq!(std::fs::read(&policy).unwrap(),before);
        std::fs::remove_dir_all(dir).unwrap();
    }

}
