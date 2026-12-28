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

pub struct LearnedRecord { pub policy:PathBuf, pub decision:Decision, pub baseline_total_ms:f64, pub prepared_total_ms:f64, pub preparation_ms:f64 }
pub struct HistoryEntry { pub recorded_unix_secs:u64, pub record:Option<LearnedRecord> }
fn median(mut values:Vec<f64>)->f64{
    values.sort_by(f64::total_cmp); let i=values.len()/2;
    if values.len()%2==0{(values[i-1]+values[i])/2.0}else{values[i]}
}
fn record(policy:PathBuf,decision:Decision,pairs:&[adaptive::Pair])->LearnedRecord{
    LearnedRecord{policy,decision,baseline_total_ms:median(pairs.iter().map(|p|p.baseline_total).collect()),
        prepared_total_ms:median(pairs.iter().map(|p|p.warm_total).collect()),
        preparation_ms:median(pairs.iter().map(|p|p.warm_total-p.warm_launch).collect())}
}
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
        // Walk from the volume/root toward the private bank. In particular,
        // never create files through a pre-existing symlink/junction parent.
        // This is a conservative local path check, not an isolation boundary
        // against another process running as the same user.
        let parents=self.root.ancestors().collect::<Vec<_>>();
        for path in parents.into_iter().rev() {
            match fs::symlink_metadata(path) {
                Ok(m) if m.is_dir()&&plain(&m)=>{},
                Ok(_)=>return Err(io::Error::new(io::ErrorKind::InvalidInput,"learning folder has a non-regular directory ancestor")),
                Err(e) if e.kind()==io::ErrorKind::NotFound && create=>{
                    match fs::create_dir(path) {
                        Ok(())=>{},
                        Err(e) if e.kind()==io::ErrorKind::AlreadyExists=>{},
                        Err(e)=>return Err(e),
                    }
                    let m=fs::symlink_metadata(path)?;
                    if !m.is_dir()||!plain(&m){return Err(io::Error::new(io::ErrorKind::InvalidInput,"learning folder changed"));}
                }
                Err(e) if e.kind()==io::ErrorKind::NotFound=>return Ok(false),
                Err(e)=>return Err(e),
            }
        }
        Ok(true)
    }
    fn prefix(id:u64)->String{format!("{id:016x}-")}
    fn scan_with_limit(&self,id:u64,limit:usize)->io::Result<(Vec<(u128,PathBuf)>,usize)>{
        if !self.check_root(false)? {return Ok((vec![],0));}
        let prefix=Self::prefix(id);
        let mut files=std::collections::BTreeMap::new();
        let mut count=0;
        for e in fs::read_dir(&self.root)?{
            if count>=limit{return Err(io::Error::new(io::ErrorKind::InvalidData,"learning folder limit reached"));}
            let e=e?;count+=1;
            let Some(name)=e.file_name().to_str().map(str::to_owned) else{continue};
            let Some(stamp)=name.strip_prefix(&prefix).and_then(|s|s.strip_suffix(".policy").or_else(||s.strip_suffix(".csv"))) else{continue};
            if stamp.len()!=32||!stamp.bytes().all(|b|b.is_ascii_hexdigit()){continue;}
            if let Ok(number)=u128::from_str_radix(stamp,16){
                files.insert(number,self.root.join(format!("{prefix}{stamp}.policy")));
            }
        }
        // Seeing either half of a snapshot counts. If the latest write was
        // interrupted after CSV creation, no older decision may be revived.
        Ok((files.into_iter().rev().collect(),count))
    }
    fn snapshots(&self,id:u64)->io::Result<Vec<(u128,PathBuf)>>{
        self.scan_with_limit(id,MAX_ENTRIES).map(|(snapshots,_)|snapshots)
    }
    fn newest(&self,id:u64)->io::Result<Option<PathBuf>>{
        Ok(self.snapshots(id)?.into_iter().next().map(|(_,path)|path))
    }
    fn load(&self,id:u64,policy:PathBuf)->Option<LearnedRecord>{
        let evidence=policy.with_extension("csv");
        // Both files must be our complete regular files. Do not follow links
        // or fall back to older records if the latest snapshot is damaged.
        if [&policy,&evidence].iter().any(|p|fs::symlink_metadata(p).map_or(true,|m|!m.file_type().is_file()||!plain(&m))){return None;}
        let (fingerprint,enable)=adaptive::policy_identity(&policy)?;
        if fingerprint!=id {return None;}
        let pairs=adaptive::read_pairs(&evidence).ok()?;
        if pairs.len()<8 || pairs.iter().any(|p| {
            let values=[p.baseline_launch,p.warm_launch,p.baseline_total,p.warm_total];
            values.into_iter().any(|v|!v.is_finite()||!(0.001..=3_600_000.0).contains(&v))
                ||p.baseline_total<p.baseline_launch||p.warm_total<p.warm_launch
        }){return None;}
        let decision=adaptive::decide(&pairs);
        if decision.enable!=enable{return None;}
        Some(record(policy,decision,&pairs))
    }
    pub fn lookup(&self,id:u64)->io::Result<Option<LearnedRecord>>{
        Ok(self.newest(id)?.and_then(|p|self.load(id,p)))
    }
    /// At most ten historical snapshots for the exact current configuration.
    /// Invalid or expired entries are explicit and never used for launch.
    pub fn history(&self,id:u64)->io::Result<Vec<HistoryEntry>>{
        Ok(self.snapshots(id)?.into_iter().take(10).map(|(stamp,path)|HistoryEntry{
            recorded_unix_secs:(stamp/1_000_000_000).min(u128::from(u64::MAX)) as u64,
            record:self.load(id,path)
        }).collect())
    }
    pub fn learn(&self,cal:&GuidedCalibration,current:Option<u64>)->io::Result<LearnedRecord>{
        self.learn_with_entry_limit(cal,current,MAX_ENTRIES)
    }
    fn learn_with_entry_limit(&self,cal:&GuidedCalibration,current:Option<u64>,limit:usize)->io::Result<LearnedRecord>{
        if cal.decision().is_none()||current!=Some(cal.identity()){
            return Err(io::Error::new(io::ErrorKind::InvalidInput,"complete matching calibration required"));
        }
        // Check count/correct folder before creating anything. Never overwrite.
        self.check_root(true)?;
        // Reserve both new files in the bounded folder before writing the
        // evidence half. At the limit retain old readable records rather
        // than making every future lookup fail. Concurrent external writes
        // are not an atomic filesystem reservation.
        let reserve=limit.checked_sub(2).ok_or_else(||io::Error::new(io::ErrorKind::InvalidInput,"learning limit must allow both files"))?;
        let (snapshots,_)=self.scan_with_limit(cal.identity(),reserve)?;
        let previous=snapshots.into_iter().next().map(|(_,path)|path);
        let stamp=SystemTime::now().duration_since(UNIX_EPOCH)
            .map_err(|_|io::Error::new(io::ErrorKind::InvalidData,"clock unavailable"))?.as_nanos();
        let policy=self.root.join(format!("{}{:032x}.policy",Self::prefix(cal.identity()),stamp));
        // A backwards wall-clock change must not insert an older snapshot
        // behind a newer policy and accidentally keep its old recommendation.
        if previous.as_ref().is_some_and(|p|p.as_os_str()>=policy.as_os_str()){
            return Err(io::Error::new(io::ErrorKind::InvalidData,"learning clock did not advance"));
        }
        let decision=cal.save_profile(&policy.with_extension("csv"),&policy,current)?;
        Ok(record(policy,decision,cal.measured_pairs()))
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    use crate::{engine::{LaunchReport,LaunchStatus},gui_model::Action,WarmReport};
    use std::{sync::atomic::{AtomicU64,Ordering},time::Duration};
    static COUNTER:AtomicU64=AtomicU64::new(0);
    struct Temp(PathBuf);
    impl Temp {fn new()->Self{Self(std::env::temp_dir().canonicalize().unwrap().join(format!("lb-bank-{}-{}",std::process::id(),COUNTER.fetch_add(1,Ordering::Relaxed))))}}
    impl Drop for Temp{fn drop(&mut self){let _=fs::remove_dir_all(&self.0);}}
    fn complete(id:u64,prepared:u64)->GuidedCalibration{
        let mut cal=GuidedCalibration::new(8,false,id).unwrap();
        for _ in 0..16{
            let warm=cal.next_action()==Some(Action::PrepareAndLaunch);
            let total=if warm{prepared}else{500};
            let r=LaunchReport{warm_requested:warm,warm_enabled:warm,adaptive:false,warm:WarmReport{bytes:if warm{4096}else{0},..WarmReport::default()},launch_elapsed:Some(Duration::from_millis(total-1)),total_elapsed:Duration::from_millis(total),status:LaunchStatus::ExitedOk,metrics:None};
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
        assert_eq!(bank.history(17).unwrap().len(),2);
        let recent=bank.history(17).unwrap().remove(0).record.unwrap();
        assert_eq!(recent.baseline_total_ms,500.0);
        assert_eq!(recent.prepared_total_ms,550.0);
        fs::remove_file(&second.policy).unwrap(); // interrupted snapshot
        assert!(bank.lookup(17).unwrap().is_none());
        let history=bank.history(17).unwrap();
        assert!(history[0].record.is_none()&&history[1].record.is_some());
    }
    #[cfg(unix)]
    #[test] fn linked_parent_is_refused_before_any_bank_write(){
        let t=Temp::new();fs::create_dir(&t.0).unwrap();
        let other=t.0.join("other");fs::create_dir(&other).unwrap();
        let link=t.0.join("link");std::os::unix::fs::symlink(&other,&link).unwrap();
        let bank=Bank::new(link.join("learning")).unwrap();
        assert!(bank.lookup(17).is_err());
        assert!(bank.learn(&complete(17,350),Some(17)).is_err());
        assert!(!other.join("learning").exists());
    }
    #[test] fn capacity_reserves_both_files_and_existing_record_remains_readable(){
        let t=Temp::new();let bank=Bank::new(t.0.clone()).unwrap();
        let first=bank.learn(&complete(17,350),Some(17)).unwrap();
        let (_,count)=bank.scan_with_limit(17,MAX_ENTRIES).unwrap();assert_eq!(count,2);
        // Exercise the same reserve scanner with a small deterministic
        // boundary, not thousands of on-disk files.
        assert!(bank.scan_with_limit(17,2).is_ok());
        fs::write(t.0.join("other-record"),b"keep").unwrap();
        assert!(bank.scan_with_limit(17,2).is_err());
        assert!(bank.learn_with_entry_limit(&complete(17,550),Some(17),4).is_err());
        assert_eq!(fs::read_dir(&t.0).unwrap().count(),3);
        assert_eq!(bank.lookup(17).unwrap().unwrap().policy,first.policy);
        assert_eq!(fs::read(t.0.join("other-record")).unwrap(),b"keep");
        assert!(bank.scan_with_limit(17,3).is_ok());
        std::thread::sleep(Duration::from_millis(2));
        let next=bank.learn_with_entry_limit(&complete(17,550),Some(17),5).unwrap();
        assert_eq!(fs::read_dir(&t.0).unwrap().count(),5);
        assert_eq!(bank.lookup(17).unwrap().unwrap().policy,next.policy);
        assert!(!next.decision.enable);
    }
    #[test] fn incomplete_and_changed_identity_write_nothing(){
        let t=Temp::new();let bank=Bank::new(t.0.clone()).unwrap();
        assert!(bank.learn(&GuidedCalibration::new(8,false,17).unwrap(),Some(17)).is_err());
        assert!(bank.learn(&complete(17,350),Some(18)).is_err());
        assert!(!t.0.exists());
    }
}
