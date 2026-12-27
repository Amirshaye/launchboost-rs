//! Local, opt-in evidence bank. Stores no application path, arguments or usage
//! history: only configuration fingerprints, timestamps and paired timings.
//! A newer invalid/disabled record never silently resurrects an older policy.
use crate::{adaptive::{self,Decision}, guided::GuidedCalibration};
use std::{fs,io,path::PathBuf,time::{SystemTime,UNIX_EPOCH}};
const MAX_ENTRIES:usize=4096;
fn plain(metadata:&fs::Metadata)->bool{
    if metadata.file_type().is_symlink(){return false;}
    #[cfg(windows)]
    {use std::os::windows::fs::MetadataExt; if metadata.file_attributes()&0x400!=0{return false;}}
    true
}

pub struct LearnedRecord { pub policy:PathBuf, pub decision:Decision }
pub struct Bank { root:PathBuf }
impl Bank {
    pub fn new(root:PathBuf)->io::Result<Self>{
        if !root.is_absolute(){return Err(io::Error::new(io::ErrorKind::InvalidInput,"learning folder must be absolute"));}
        Ok(Self{root})
    }
    #[cfg(windows)]
    pub fn local()->io::Result<Self>{
        let base=std::env::var_os("LOCALAPPDATA").ok_or_else(||io::Error::new(io::ErrorKind::NotFound,"LOCALAPPDATA unavailable"))?;
        Self::new(PathBuf::from(base).join("LaunchBoostRS").join("learning"))
    }
    fn check_root(&self,create:bool)->io::Result<bool>{
        if create {fs::create_dir_all(&self.root)?;}
        match fs::symlink_metadata(&self.root) {
            Ok(m) if m.is_dir()&&plain(&m)=>Ok(true),
            Ok(_)=>Err(io::Error::new(io::ErrorKind::InvalidInput,"learning folder is not a regular directory")),
            Err(e) if e.kind()==io::ErrorKind::NotFound=>Ok(false),
            Err(e)=>Err(e)
        }
    }
    fn prefix(id:u64)->String{format!("{id:016x}-")}
    fn newest(&self,id:u64)->io::Result<Option<PathBuf>>{
        if !self.check_root(false)? {return Ok(None);}
        let prefix=Self::prefix(id);
        let mut latest=None::<String>;
        for (i,e) in fs::read_dir(&self.root)?.enumerate(){
            if i>=MAX_ENTRIES{return Err(io::Error::new(io::ErrorKind::InvalidData,"learning folder limit reached"));}
            let e=e?;
            let Some(name)=e.file_name().to_str().map(str::to_owned) else{continue};
            let Some(stamp)=name.strip_prefix(&prefix).and_then(|s|s.strip_suffix(".policy")) else{continue};
            if stamp.len()!=32||!stamp.bytes().all(|b|b.is_ascii_hexdigit()){continue;}
            if latest.as_ref().map_or(true,|old|name.as_str()>old.as_str()){latest=Some(name);}
        }
        Ok(latest.map(|name|self.root.join(name)))
    }
    pub fn lookup(&self,id:u64)->io::Result<Option<LearnedRecord>>{
        let Some(policy)=self.newest(id)? else{return Ok(None)};
        let evidence=policy.with_extension("csv");
        // Both files must be our complete regular files. Do not follow links
        // or fall back to older records if the latest snapshot is damaged.
        if [&policy,&evidence].iter().any(|p|fs::symlink_metadata(p).map_or(true,|m|!m.file_type().is_file()||!plain(&m))){return Ok(None);}
        let Some((fingerprint,enable))=adaptive::policy_identity(&policy) else{return Ok(None)};
        if fingerprint!=id {return Ok(None);}
        let pairs=match adaptive::read_pairs(&evidence){Ok(p)=>p,Err(_)=>return Ok(None)};
        if pairs.len()<8 || pairs.iter().any(|p| {
            let values=[p.baseline_launch,p.warm_launch,p.baseline_total,p.warm_total];
            values.into_iter().any(|v|!v.is_finite()||!(0.001..=3_600_000.0).contains(&v))
                ||p.baseline_total<p.baseline_launch||p.warm_total<p.warm_launch
        }){return Ok(None);}
        let decision=adaptive::decide(&pairs);
        if decision.enable!=enable{return Ok(None);}
        Ok(Some(LearnedRecord{policy,decision}))
    }
    pub fn learn(&self,cal:&GuidedCalibration,current:Option<u64>)->io::Result<LearnedRecord>{
        if cal.decision().is_none()||current!=Some(cal.identity()){
            return Err(io::Error::new(io::ErrorKind::InvalidInput,"complete matching calibration required"));
        }
        // Check count/correct folder before creating anything. Never overwrite.
        self.check_root(true)?;
        let previous=self.newest(cal.identity())?;
        let stamp=SystemTime::now().duration_since(UNIX_EPOCH)
            .map_err(|_|io::Error::new(io::ErrorKind::InvalidData,"clock unavailable"))?.as_nanos();
        let policy=self.root.join(format!("{}{:032x}.policy",Self::prefix(cal.identity()),stamp));
        // A backwards wall-clock change must not insert an older snapshot
        // behind a newer policy and accidentally keep its old recommendation.
        if previous.as_ref().is_some_and(|p|p.as_os_str()>=policy.as_os_str()){
            return Err(io::Error::new(io::ErrorKind::InvalidData,"learning clock did not advance"));
        }
        let decision=cal.save_profile(&policy.with_extension("csv"),&policy,current)?;
        Ok(LearnedRecord{policy,decision})
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    use crate::{engine::{LaunchReport,LaunchStatus},gui_model::Action,WarmReport};
    use std::{sync::atomic::{AtomicU64,Ordering},time::Duration};
    static COUNTER:AtomicU64=AtomicU64::new(0);
    struct Temp(PathBuf);
    impl Temp {fn new()->Self{Self(std::env::temp_dir().join(format!("lb-bank-{}-{}",std::process::id(),COUNTER.fetch_add(1,Ordering::Relaxed))))}}
    impl Drop for Temp{fn drop(&mut self){let _=fs::remove_dir_all(&self.0);}}
    fn complete(id:u64,prepared:u64)->GuidedCalibration{
        let mut cal=GuidedCalibration::new(8,false,id).unwrap();
        for _ in 0..16{
            let warm=cal.next_action()==Some(Action::PrepareAndLaunch);
            let total=if warm{prepared}else{500};
            let r=LaunchReport{warm_requested:warm,warm_enabled:warm,adaptive:false,warm:WarmReport{bytes:if warm{4096}else{0},..WarmReport::default()},launch_elapsed:Some(Duration::from_millis(total-1)),total_elapsed:Duration::from_millis(total),status:LaunchStatus::ExitedOk};
            cal.record(&r,Some(id)).unwrap();
        }
        cal
    }
    #[test] fn newest_decision_disables_prior_gain_and_never_resurrects(){
        let t=Temp::new();let bank=Bank::new(t.0.clone()).unwrap();
        assert!(bank.lookup(17).unwrap().is_none());
        let first=bank.learn(&complete(17,350),Some(17)).unwrap();
        assert!(first.decision.enable);
        assert!(bank.lookup(17).unwrap().unwrap().decision.enable);
        std::thread::sleep(Duration::from_millis(2));
        let second=bank.learn(&complete(17,550),Some(17)).unwrap();
        assert_ne!(first.policy,second.policy);
        assert!(!bank.lookup(17).unwrap().unwrap().decision.enable);
        assert!(bank.lookup(18).unwrap().is_none());
        fs::write(&second.policy,b"corrupt").unwrap();
        assert!(bank.lookup(17).unwrap().is_none());
    }
    #[test] fn incomplete_and_changed_identity_write_nothing(){
        let t=Temp::new();let bank=Bank::new(t.0.clone()).unwrap();
        assert!(bank.learn(&GuidedCalibration::new(8,false,17).unwrap(),Some(17)).is_err());
        assert!(bank.learn(&complete(17,350),Some(18)).is_err());
        assert!(!t.0.exists());
    }
}
