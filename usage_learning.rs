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
#[derive(Default)]
pub(crate) struct UsageHistory {
    enabled_since:Option<u64>,
    seen:HashSet<(u32,u64)>,
    apps:HashMap<PathBuf,Suggestion>,
}
impl UsageHistory{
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
    #[test] fn bounded_and_recent_only(){
        let mut h=UsageHistory::default(); h.set_enabled(true,1);
        assert!(!h.record(1,1,RECENT_TICKS+2,exe("old.exe")));
        for i in 1..50 {assert!(h.record(i,i as u64,100,exe(&format!("x{i}.exe"))));}
        assert_eq!(h.apps.len(),MAX_APPS);
        assert_eq!(h.summary().len(),8);
        assert!(!h.record(200,100,101,PathBuf::from("script.ps1")));
    }
}
