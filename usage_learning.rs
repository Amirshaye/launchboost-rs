//! Opt-in, session-only suggestions from observed foreground process starts.
//! No process command lines, user documents, network, persistent usage log, or
//! automatic starts. A sampled foreground change is not exhaustive history.
use std::{collections::{HashMap,HashSet},path::{Path,PathBuf}};
const MAX_APPS:usize=32;
const MAX_RECENT_PIDS:usize=512;
const RECENT_TICKS:u64=60*10_000_000;

#[derive(Clone,Debug)]
pub struct Suggestion{
    pub executable:PathBuf,
    pub observed_launches:u32,
    last:u64,
}
/// The low bit is enabled; every transition increments the generation.
/// A rapid off/on between monitor ticks must still start a new session.
#[derive(Default)]
pub(crate) struct LearningSwitch {
    epoch:std::sync::atomic::AtomicU64,
    published:std::sync::Mutex<Vec<Suggestion>>,
}
impl LearningSwitch {
    pub(crate) fn snapshot(&self)->u64 {
        self.epoch.load(std::sync::atomic::Ordering::Acquire)
    }
    pub(crate) fn set_enabled(&self,enabled:bool) {
        let mut rows=self.published.lock().unwrap_or_else(|e|e.into_inner());
        let current=self.snapshot();
        if (current&1!=0)!=enabled {
            rows.clear();
            self.epoch.store(current.wrapping_add(1),std::sync::atomic::Ordering::Release);
        }
    }
    pub(crate) fn publish(&self,epoch:u64,rows:Vec<Suggestion>){
        let mut current=self.published.lock().unwrap_or_else(|e|e.into_inner());
        // Lock serializes publication with toggle. A pre-toggle monitor
        // sample cannot repopulate suggestions after disabling/re-enabling.
        if epoch&1!=0&&epoch==self.snapshot(){*current=rows;}
    }
    pub(crate) fn suggestions(&self)->Vec<Suggestion>{
        let rows=self.published.lock().unwrap_or_else(|e|e.into_inner());
        if self.snapshot()&1!=0{rows.clone()}else{Vec::new()}
    }
}
#[derive(Default)]
pub(crate) struct UsageHistory {
    enabled_since:Option<u64>,
    epoch:u64,
    seen:HashSet<(u32,u64)>,
    apps:HashMap<PathBuf,Suggestion>,
}
impl UsageHistory{
    pub(crate) fn sync_epoch(&mut self,epoch:u64,now:u64)->bool{
        if self.epoch==epoch{return false;}
        self.epoch=epoch;
        self.enabled_since=None;self.apps.clear();self.seen.clear();
        self.set_enabled(epoch&1!=0,now);
        true
    }
    /// Returns true if the public view has changed.
    pub(crate) fn set_enabled(&mut self,enabled:bool,now:u64)->bool{
        match (enabled,self.enabled_since){
            (true,None)=>{self.enabled_since=Some(now);true}
            (false,Some(_))=>{self.enabled_since=None;self.apps.clear();self.seen.clear();true}
            _=>false,
        }
    }
    pub(crate) fn should_query(&mut self,pid:u32,created:u64,now:u64)->bool{
        self.seen.retain(|(_,birth)|now.checked_sub(*birth).is_some_and(|age|age<=RECENT_TICKS));
        pid!=0&&self.enabled_since.is_some_and(|since|created>=since)
            &&now.checked_sub(created).is_some_and(|age|age<=RECENT_TICKS)
            &&!self.seen.contains(&(pid,created))&&self.seen.len()<MAX_RECENT_PIDS
    }
    pub(crate) fn record(&mut self,pid:u32,created:u64,now:u64,exe:PathBuf)->bool{
        if !self.should_query(pid,created,now){return false;}
        // Mark observed even if path is invalid to avoid repeated Win32
        // queries for the same process on every foreground poll.
        self.seen.insert((pid,created));
        if !eligible(&exe){return false;}
        if let Some(entry)=self.apps.get_mut(&exe){
            entry.observed_launches=entry.observed_launches.saturating_add(1);entry.last=now;return true;
        }
        if self.apps.len()>=MAX_APPS{
            if let Some(path)=self.apps.iter().min_by_key(|(_,v)|(v.observed_launches,v.last)).map(|(p,_)|p.clone()){
                self.apps.remove(&path);
            }
        }
        self.apps.insert(exe.clone(),Suggestion{executable:exe,observed_launches:1,last:now});true
    }
    pub(crate) fn summary(&self)->Vec<Suggestion>{
        let mut rows:Vec<_>=self.apps.values().cloned().collect();
        rows.sort_by(|a,b|b.observed_launches.cmp(&a.observed_launches).then_with(||b.last.cmp(&a.last)).then_with(||a.executable.cmp(&b.executable)));
        rows.truncate(8);rows
    }
}
fn eligible(exe:&Path)->bool{
    if !exe.is_absolute()||!exe.extension().and_then(|v|v.to_str()).is_some_and(|v|v.eq_ignore_ascii_case("exe")){return false;}
    #[cfg(windows)] {
        use std::path::{Component,Prefix};
        if !matches!(exe.components().next(),Some(Component::Prefix(p)) if matches!(p.kind(),Prefix::Disk(_)|Prefix::VerbatimDisk(_))){return false;}
    }
    true
}
#[cfg(test)]
mod tests{
    use super::*;
    fn exe(name:&str)->PathBuf{std::env::temp_dir().join(name)}
    #[test] fn optin_unique_observed_launches_not_repeated_focus(){
        let mut h=UsageHistory::default();
        assert!(!h.record(1,10,20,exe("x.exe")));
        h.set_enabled(true,20);
        assert!(!h.record(1,10,25,exe("x.exe")));
        assert!(h.record(2,21,25,exe("x.exe")));
        assert!(!h.record(2,21,26,exe("x.exe")));
        assert!(h.record(2,27,28,exe("x.exe"))); // reused PID, different real birth
        assert_eq!(h.summary()[0].observed_launches,2);
        h.set_enabled(false,30);
        assert!(h.summary().is_empty());
    }
    #[test] fn rapid_toggle_resets_history_and_refuses_stale_publication(){
        let control=LearningSwitch::default();
        let mut h=UsageHistory::default();
        control.set_enabled(true);
        let old=control.snapshot();assert!(h.sync_epoch(old,10));
        assert!(h.record(22,11,12,exe("previous.exe")));
        control.publish(old,h.summary());
        assert_eq!(control.suggestions().len(),1);
        control.set_enabled(false);
        assert!(control.suggestions().is_empty());
        control.set_enabled(true);
        let fresh=control.snapshot();assert_ne!(fresh,old);
        // Old worker finished after two UI transitions.
        control.publish(old,h.summary());
        assert!(control.suggestions().is_empty());
        assert!(h.sync_epoch(fresh,20));
        assert!(h.summary().is_empty());
        assert!(!h.record(22,11,21,exe("previous.exe")));
        assert!(h.record(23,21,22,exe("new.exe")));
        control.publish(fresh,h.summary());
        assert_eq!(control.suggestions()[0].executable,exe("new.exe"));
        control.set_enabled(true);assert_eq!(control.snapshot(),fresh);
        assert!(!h.sync_epoch(fresh,23));
    }
    #[test] fn bounded_and_recent_only(){
        let mut h=UsageHistory::default(); h.set_enabled(true,1);
        assert!(!h.record(1,1,RECENT_TICKS+2,exe("old.exe")));
        for i in 1..50 {assert!(h.record(i,i as u64,100,exe(&format!("x{i}.exe"))));}
        assert_eq!(h.apps.len(),MAX_APPS);
        assert_eq!(h.summary().len(),8);
        assert!(!h.record(200,100,101,PathBuf::from("script.ps1")));
    }
}
