//! Explicit, user-stepped paired calibration for a future desktop workflow.
//! This model never launches, closes, or touches an application by itself.
use crate::{adaptive::{self,Decision,Pair},engine::{LaunchReport,LaunchStatus},gui_model::Action};
use std::{fs::OpenOptions,io::{self,Write},path::Path};

pub const DEFAULT_PAIRS:usize=8;
#[derive(Debug)]
pub struct GuidedCalibration {
    target_pairs:usize,
    window_mode:bool,
    pairs:Vec<Pair>,
    pending:Option<(f64,f64)>,
    trial:usize,
    cancelled:bool,
}
impl GuidedCalibration {
    pub fn new(target_pairs:usize,window_mode:bool)->Result<Self,&'static str>{
        if !(8..=40).contains(&target_pairs){return Err("Choose 8 to 40 pairs.")}
        Ok(Self{target_pairs,window_mode,pairs:Vec::with_capacity(target_pairs),pending:None,trial:0,cancelled:false})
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
    pub fn trial_count(&self)->usize{self.trial}
    pub fn target_pairs(&self)->usize{self.target_pairs}
    pub fn cancelled(&self)->bool{self.cancelled}
    pub fn cancel(&mut self){self.cancelled=true;self.pending=None;}
    /// Check the observed report, rather than trusting elapsed values from the UI.
    /// Failure does not advance a trial: ask the user to retry after closing the target.
    pub fn record(&mut self,report:&LaunchReport)->Result<(),&'static str>{
        let action=self.next_action().ok_or("No active trial.")?;
        let expected=if self.window_mode{LaunchStatus::FirstVisibleWindow}else{LaunchStatus::ExitedOk};
        if report.status!=expected{return Err("Readiness was not observed; repeat this trial.")}
        let warm=action==Action::PrepareAndLaunch;
        if report.warm_requested!=warm || report.adaptive || report.warm_enabled!=warm{
            return Err("Trial mode did not match the calibration step.");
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
}
#[cfg(test)]
mod tests{
    use super::*;
    use crate::WarmReport;
    use std::time::Duration;
    fn report(warm:bool,total:u64,status:LaunchStatus)->LaunchReport{
        LaunchReport{warm_requested:warm,warm_enabled:warm,adaptive:false,
            warm:WarmReport{bytes:if warm{4096}else{0},..WarmReport::default()},
            launch_elapsed:Some(Duration::from_millis(total-1)),total_elapsed:Duration::from_millis(total),status}
    }
    #[test] fn both_orders_and_complete_decision(){
        let mut cal=GuidedCalibration::new(8,true).unwrap();
        assert_eq!(cal.next_action(),Some(Action::Measure));
        for i in 0..16{
            let warm=cal.next_action()==Some(Action::PrepareAndLaunch);
            assert_eq!(warm, [false,true,true,false][i%4]);
            cal.record(&report(warm,if warm{400}else{500},LaunchStatus::FirstVisibleWindow)).unwrap();
            assert_eq!(cal.completed_pairs(),(i+1)/2);
            if i<15{assert!(cal.decision().is_none());}
        }
        assert!(cal.decision().unwrap().enable);
        assert!(cal.next_action().is_none());
    }
    #[test] fn timeout_and_wrong_mode_do_not_advance(){
        let mut cal=GuidedCalibration::new(8,true).unwrap();
        assert!(cal.record(&report(false,500,LaunchStatus::Timeout)).is_err());
        assert!(cal.record(&report(true,400,LaunchStatus::FirstVisibleWindow)).is_err());
        assert_eq!(cal.trial_count(),0);
        cal.record(&report(false,500,LaunchStatus::FirstVisibleWindow)).unwrap();
        let mut r=report(true,400,LaunchStatus::FirstVisibleWindow);r.warm.bytes=0;
        assert!(cal.record(&r).is_err());
        assert_eq!(cal.trial_count(),1);assert_eq!(cal.completed_pairs(),0);
    }
    #[test] fn negative_result_and_cancel_fail_closed(){
        let mut cal=GuidedCalibration::new(8,true).unwrap();
        for _ in 0..16 {
            let warm=cal.next_action()==Some(Action::PrepareAndLaunch);
            cal.record(&report(warm,if warm{550}else{500},LaunchStatus::FirstVisibleWindow)).unwrap();
        }
        assert!(!cal.decision().unwrap().enable);
        let mut partial=GuidedCalibration::new(8,true).unwrap();
        partial.record(&report(false,500,LaunchStatus::FirstVisibleWindow)).unwrap();
        partial.cancel();
        assert!(partial.next_action().is_none()&&partial.decision().is_none());
        assert!(partial.save_evidence(Path::new("never-create.csv")).is_err());
    }
}
