//! Opt-in, bounded cache reads of observed executable modules in an explicitly
//! approved local application installation. Never loads code or edits files.
use std::{collections::HashSet, fs::{self, Metadata}, io::{self,Read,Write}, path::{Component, Path, PathBuf}, time::{Duration, Instant, SystemTime, UNIX_EPOCH}};

#[cfg(any(windows,test))]
use std::fs::File;

pub const MIB: u64 = 1024 * 1024;
pub const MAX_MODULES: usize = 64;
pub const MAX_PROFILE_BYTES: usize = 64 * 1024;
pub const MAX_BUDGET: u64 = 64 * MIB;
pub const MAX_FILE_BYTES: u64 = 4 * MIB;
pub const MAX_DURATION: Duration = Duration::from_secs(5);
const MAX_AGE: u64 = 14 * 86400;
const MAX_OBSERVED: usize = 512;
const MAX_PATH_BYTES: usize = 2048;
#[cfg(any(windows,test))]
const READ_CHUNK: usize = 128 * 1024;
#[cfg(any(windows,test))]
const READ_RATE: u64 = 16 * MIB;
const MAGIC: &str = "launchboost-smart-cache-v1";

fn invalid(msg: &'static str) -> io::Error { io::Error::new(io::ErrorKind::InvalidInput,msg) }
fn now_secs() -> io::Result<u64> { SystemTime::now().duration_since(UNIX_EPOCH).map(|d|d.as_secs()).map_err(|_|invalid("clock unavailable")) }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Stamp { len: u64, seconds: u64, nanos: u32 }
impl Stamp {
    fn from_metadata(m: &Metadata) -> io::Result<Self> {
        let d=m.modified()?.duration_since(UNIX_EPOCH).map_err(|_|invalid("unsupported file timestamp"))?;
        Ok(Self{len:m.len(),seconds:d.as_secs(),nanos:d.subsec_nanos()})
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
struct Module { relative: PathBuf, stamp: Stamp }
/// A profile is local to the explicitly selected installation. Paths are
/// relative inside that installation, never a request to read arbitrary files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profile { root: PathBuf, learned: u64, modules: Vec<Module> }
impl Profile {
    pub fn file_count(&self) -> usize { self.modules.len() }
    pub fn executable(&self) -> &Path { &self.modules[0].relative }
    pub fn learned_at_unix_seconds(&self) -> u64 { self.learned }
    /// A local-only profile. The root is private; never publish this string.
    pub fn encode(&self) -> io::Result<String> {
        let mut out=format!("{MAGIC}\n{}\n{}\n",checked_text(&self.root)?,self.learned);
        for m in &self.modules {
            out.push_str(&format!("{}\t{}\t{}\t{}\n",checked_text(&m.relative)?,m.stamp.len,m.stamp.seconds,m.stamp.nanos));
        }
        if out.len()>MAX_PROFILE_BYTES { return Err(invalid("profile too large")); }
        Ok(out)
    }
    /// Root approval is supplied independently, never taken from the profile.
    pub fn decode(text: &str, approved_root: &Path) -> io::Result<Self> {
        if text.len()>MAX_PROFILE_BYTES { return Err(invalid("profile too large")); }
        let root=authorized_root(approved_root)?;
        let mut lines=text.lines();
        if lines.next()!=Some(MAGIC) || lines.next()!=Some(checked_text(&root)?) { return Err(invalid("invalid profile / installation mismatch")); }
        let learned=lines.next().and_then(|v|v.parse::<u64>().ok()).ok_or_else(||invalid("missing learning time"))?;
        validate_age(learned,now_secs()?)?;
        let mut modules=Vec::new(); let mut seen=HashSet::new();
        for line in lines {
            let mut fields=line.split('\t');
            let relative=PathBuf::from(fields.next().ok_or_else(||invalid("missing module"))?);
            validate_relative(&relative)?;
            if !module_extension(&relative) { return Err(invalid("disallowed module extension")); }
            let len=fields.next().and_then(|v|v.parse::<u64>().ok()).ok_or_else(||invalid("invalid size"))?;
            let seconds=fields.next().and_then(|v|v.parse::<u64>().ok()).ok_or_else(||invalid("invalid timestamp"))?;
            let nanos=fields.next().and_then(|v|v.parse::<u32>().ok()).ok_or_else(||invalid("invalid timestamp"))?;
            if fields.next().is_some() || nanos>=1_000_000_000 || len==0 || modules.len()>=MAX_MODULES || !seen.insert(relative_key(&relative)?) {
                return Err(invalid("invalid or duplicate module"));
            }
            modules.push(Module{relative,stamp:Stamp{len,seconds,nanos}});
        }
        if modules.first().map_or(true,|m|!has_extension(&m.relative,"exe")) { return Err(invalid("first module must be the selected executable")); }
        let profile=Self{root,learned,modules};
        // Metadata and handle paths are checked again before the first byte is read.
        validate_profile(&profile,approved_root)?;
        Ok(profile)
    }
}
fn validate_age(learned: u64, now: u64) -> io::Result<()> {
    if now.checked_sub(learned).map_or(true,|age|age>MAX_AGE) { return Err(invalid("profile expired or timestamp in future")); }
    Ok(())
}
fn checked_text(path: &Path) -> io::Result<&str> {
    let t=path.to_str().ok_or_else(||invalid("non-Unicode path unsupported"))?;
    if t.is_empty() || t.len()>MAX_PATH_BYTES || t.chars().any(|c|c.is_control()) { return Err(invalid("invalid path text")); }
    Ok(t)
}
fn normal_name(name: &std::ffi::OsStr) -> io::Result<()> {
    let s=name.to_str().ok_or_else(||invalid("non-Unicode component"))?;
    let stem=s.split('.').next().unwrap_or("").to_ascii_uppercase();
    let reserved=["CON","PRN","AUX","NUL","CONIN$","CONOUT$"].contains(&stem.as_str()) || ["COM","LPT"].iter().any(|prefix| stem.strip_prefix(prefix).map_or(false,|n|matches!(n,"1"|"2"|"3"|"4"|"5"|"6"|"7"|"8"|"9"|"¹"|"²"|"³")));
    if reserved || s.is_empty() || s.chars().any(|c| c.is_control() || matches!(c,':'|'*'|'?'|'"'|'<'|'>'|'|')) || s.ends_with(['.',' ']) {
        return Err(invalid("disallowed path component"));
    }
    Ok(())
}
fn validate_relative(p:&Path) -> io::Result<()> {
    checked_text(p)?;
    let mut count=0;
    for c in p.components() { if let Component::Normal(n)=c { normal_name(n)?;count+=1; } else { return Err(invalid("relative module path required")); } }
    if count==0 { return Err(invalid("empty relative path")); }
    Ok(())
}
fn relative_key(p:&Path) -> io::Result<String> {
    // Deliberately conservative on Windows: fail closed on case variants.
    let key=checked_text(p)?.replace('\\',"/");
    #[cfg(windows)] { return Ok(key.to_lowercase()); }
    #[cfg(not(windows))] { Ok(key) }
}
fn has_extension(p:&Path, ext:&str)->bool { p.extension().and_then(|v|v.to_str()).map_or(false, |v| v.eq_ignore_ascii_case(ext)) }
fn module_extension(p:&Path)->bool { ["exe","dll","ocx","ax","8bf","aex","prm"].iter().any(|ext|has_extension(p,ext)) }
fn reparse(m:&Metadata)->bool {
    #[cfg(windows)] { use std::os::windows::fs::MetadataExt; m.file_attributes()&0x400!=0 || m.file_type().is_symlink() }
    #[cfg(not(windows))] { m.file_type().is_symlink() }
}
/// Check every original component before canonicalizing; do not follow a
/// directory junction, symlink, mount-point reparse or final file reparse.
fn no_reparse(p:&Path) -> io::Result<Metadata> {
    if !p.is_absolute() { return Err(invalid("absolute local path required")); }
    let mut path=PathBuf::new(); let mut result=None;
    for c in p.components() {
        match c {
            Component::Prefix(_) | Component::RootDir=>path.push(c.as_os_str()),
            Component::Normal(name)=>{
                normal_name(name)?;path.push(name);
                let m=fs::symlink_metadata(&path)?;
                if reparse(&m) { return Err(invalid("reparse/symlink path refused")); }
                result=Some(m);
            }
            _=>return Err(invalid("path traversal refused")),
        }
    }
    result.ok_or_else(||invalid("volume root is not an application installation"))
}
fn authorized_root(root:&Path)->io::Result<PathBuf> {
    checked_text(root)?;
    #[cfg(windows)] platform::require_fixed_disk(root)?;
    if !no_reparse(root)?.is_dir() { return Err(invalid("installation root must be a directory")); }
    let canon=fs::canonicalize(root)?;
    checked_text(&canon)?;
    // An approved installation must not be a broad system or user root.
    // Normal applications may be installed under a user's AppData/Programs.
    #[cfg(windows)] platform::require_specific_installation(&canon)?;
    Ok(canon)
}
fn module_at(root:&Path, relative:&Path) -> io::Result<PathBuf> {
    validate_relative(relative)?;
    if !module_extension(relative) {return Err(invalid("disallowed module extension"));}
    let p=root.join(relative);
    let m=no_reparse(&p)?;
    if !m.is_file() || m.len()==0 {return Err(invalid("module must be a nonempty regular file"));}
    let canon=fs::canonicalize(&p)?;
    if !canon.starts_with(root) || canon==root {return Err(invalid("module outside installation"));}
    Ok(canon)
}
fn eligible(root:&Path, approved_root:&Path, path:&Path)->io::Result<Module> {
    if !path.is_absolute() || !module_extension(path) {return Err(invalid("not an absolute executable module"));}
    // Reject untrusted locations before any filesystem metadata lookup.
    // Some Windows tools return the approved root using its existing 8.3
    // alias, while canonicalize expands it. Accept that explicit alias only;
    // never canonicalize an arbitrary outside candidate to guess membership.
    let relative=platform_relative(root,path).or_else(|_|platform_relative(approved_root,path))?;
    let canon=module_at(root,&relative)?;
    let relative=canon.strip_prefix(root).map_err(|_|invalid("module outside installation"))?.to_path_buf();
    validate_relative(&relative)?;
    let m=fs::symlink_metadata(&canon)?;
    if !m.is_file() || reparse(&m) || m.len()==0 {return Err(invalid("invalid module"));}
    Ok(Module{relative,stamp:Stamp::from_metadata(&m)?})
}
fn platform_relative(root:&Path, path:&Path)->io::Result<PathBuf> {
    if let Ok(rel)=path.strip_prefix(root) {validate_relative(rel)?;return Ok(rel.to_path_buf());}
    #[cfg(windows)] { return platform::relative_to_canonical(root,path); }
    #[cfg(not(windows))] { Err(invalid("module outside installation")) }
}
/// Learn only from the caller's observed module paths. This does not walk the
/// installation tree. Observation at any point in startup is only evidence that
/// a module was mapped, not that it was on the critical path or read from SSD.
pub fn learn(approved_root:&Path, executable:&Path, observed:&[PathBuf])->io::Result<Profile> {
    let root=authorized_root(approved_root)?;
    if !has_extension(executable,"exe") {return Err(invalid("selected executable must be .exe"));}
    let first=eligible(&root,approved_root,executable)?;
    let mut seen=HashSet::new();seen.insert(relative_key(&first.relative)?);
    let mut modules=vec![first];
    for path in observed.iter().take(MAX_OBSERVED) {
        if modules.len()>=MAX_MODULES {break;}
        if let Ok(module)=eligible(&root,approved_root,path) {
            if seen.insert(relative_key(&module.relative)?) { modules.push(module); }
        }
    }
    let profile=Profile{root,learned:now_secs()?,modules};
    // Guarantee the in-memory profile can be serialized within its limit.
    profile.encode()?;
    Ok(profile)
}
fn validate_profile(profile:&Profile, approved_root:&Path)->io::Result<()> {
    validate_profile_guarded(profile,approved_root,||None).map(|_|())
}
/// Allow idle/deadline cancellation while walking the bounded metadata list.
/// All metadata still has to verify before the first module byte is read.
fn validate_profile_guarded(profile:&Profile,approved_root:&Path,mut stop:impl FnMut()->Option<Stop>)->io::Result<Option<Stop>>{
    if let Some(reason)=stop(){return Ok(Some(reason));}
    validate_age(profile.learned,now_secs()?)?;
    if profile.root!=authorized_root(approved_root)? {return Err(invalid("approved root changed"));}
    if profile.modules.is_empty() || profile.modules.len()>MAX_MODULES || !has_extension(profile.executable(),"exe") {return Err(invalid("invalid profile"));}
    for m in &profile.modules {
        if let Some(reason)=stop(){return Ok(Some(reason));}
        let p=module_at(&profile.root,&m.relative)?;
        if Stamp::from_metadata(&fs::symlink_metadata(&p)?)?!=m.stamp {return Err(invalid("stale module metadata; relearn"));}
    }
    Ok(None)
}

/// Reuse a profile only for its originally observed executable, after
/// verifying every module and the independently approved installation root.
pub fn matches_executable(profile:&Profile,root:&Path,exe:&Path)->io::Result<bool>{
    validate_profile(profile,root)?;
    let selected=eligible(&profile.root,root,exe)?;
    Ok(relative_key(&selected.relative)?==relative_key(profile.executable())?)
}
fn profile_file_parent(path:&Path)->io::Result<PathBuf>{
    if !path.is_absolute()||!has_extension(path,"lb-cache"){return Err(invalid("choose an absolute .lb-cache file"));}
    normal_name(path.file_name().ok_or_else(||invalid("missing profile name"))?)?;
    let parent=path.parent().ok_or_else(||invalid("missing profile parent"))?;
    if !no_reparse(parent)?.is_dir(){return Err(invalid("profile parent is not a regular directory"));}
    #[cfg(windows)] platform::require_fixed_disk(parent)?;
    fs::canonicalize(parent)
}
/// Explicitly save a new private local profile; never overwrites any file.
pub fn save_local(profile:&Profile,path:&Path)->io::Result<()>{
    let parent=profile_file_parent(path)?;
    let file=parent.join(path.file_name().ok_or_else(||invalid("missing profile name"))?);
    let text=profile.encode()?;
    let mut f=fs::OpenOptions::new().create_new(true).write(true).open(file)?;
    f.write_all(text.as_bytes())?;f.sync_all()
}
/// Strict bounded local reads from an explicit user-selected profile.
pub fn load_local(path:&Path,root:&Path)->io::Result<Profile>{
    let parent=profile_file_parent(path)?;
    let meta=no_reparse(path)?;
    if !meta.is_file()||meta.len()>MAX_PROFILE_BYTES as u64{return Err(invalid("not a bounded regular profile"));}
    let selected=parent.join(path.file_name().ok_or_else(||invalid("missing profile name"))?);
    #[cfg(windows)] let f=platform::open_verified(&parent,&selected)?;
    #[cfg(not(windows))] let f=fs::File::open(selected)?;
    let m=f.metadata()?;
    if !m.is_file()||reparse(&m)||m.len()>MAX_PROFILE_BYTES as u64{return Err(invalid("profile changed before open"));}
    let mut text=String::new();f.take(MAX_PROFILE_BYTES as u64+1).read_to_string(&mut text)?;
    if text.len()>MAX_PROFILE_BYTES{return Err(invalid("profile too large"));}
    Profile::decode(&text,root)
}

/// Explicit experimental allocation policy. Sequential is the established
/// default; coverage gives each observed module a bounded equal share,
/// redistributing bytes left by smaller modules. Neither implies speedup.
#[derive(Debug,Clone,Copy,PartialEq,Eq,Default)]
pub enum Strategy { #[default] Sequential, Coverage }
impl Strategy {
    pub fn label(self)->&'static str { match self {Self::Sequential=>"sequential",Self::Coverage=>"coverage"} }
}
#[cfg(any(windows,test))]
fn coverage_plan(sizes:&[u64],budget:u64)->Vec<u64>{
    let caps:Vec<u64>=sizes.iter().map(|&n|n.min(MAX_FILE_BYTES)).collect();
    let mut plan=vec![0;caps.len()];
    let mut remaining=budget.min(MAX_BUDGET).min(caps.iter().sum());
    // At most one iteration for each saturated smaller module plus the
    // final balanced allocation. No per-chunk reopening or traversing.
    while remaining>0 {
        let active=plan.iter().zip(&caps).filter(|(used,cap)|used<cap).count() as u64;
        if active==0{break;}
        let share=(remaining/active).max(1);
        for (used,cap) in plan.iter_mut().zip(&caps) {
            let add=(*cap-*used).min(share).min(remaining);
            *used+=add;remaining-=add;
            if remaining==0{break;}
        }
    }
    plan
}

#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum Stop { Complete, Budget, Deadline, Busy, Unsupported, NoBudget, Stale, ReadError, Cancelled }
#[derive(Debug)]
pub struct Report { pub files:usize, pub bytes:u64, pub elapsed:Duration, pub budget:u64, pub stop:Stop, pub strategy:Strategy }
impl Report {
    fn new()->Self {Self{files:0,bytes:0,elapsed:Duration::ZERO,budget:0,stop:Stop::Complete,strategy:Strategy::Sequential}}
    /// Local machine-readable preparation observation. Deliberately excludes
    /// paths and never substitutes bytes read for cached pages or speedup.
    pub fn to_json(&self)->String {
        format!("{{\"stop\":\"{:?}\",\"files\":{},\"bytes_read\":{},\"effective_budget_bytes\":{},\"elapsed_ms\":{:.3},\"strategy\":\"{}\"}}",
            self.stop,self.files,self.bytes,self.budget,self.elapsed.as_secs_f64()*1000.,self.strategy.label())
    }
}

#[cfg(any(windows,test))]
fn credible_idle(now:u32, input:u32)->bool {
    // GetLastInputInfo ticks may occasionally be out of order. Implausibly
    // large wrapping intervals are not evidence of an idle workstation.
    (60_000..=7*24*60*60*1000).contains(&now.wrapping_sub(input))
}
#[cfg(any(windows,test))]
fn cache_reserve(physical:u64,commit:u64,load:u32)->Option<u64>{
    let floor=2048*MIB;
    if load>75{return None;}
    let cap=(physical/32).min(physical.checked_sub(floor)?).min(commit.checked_sub(floor)?);
    (cap>0).then_some(cap)
}
/// Read only the bounded Windows idle/CPU/memory gate. Used by explicit
/// one-shot scheduling; no files are read and no application is started.
pub fn idle_ready()->bool{
    #[cfg(windows)] { platform::Gate::acquire().is_some() }
    #[cfg(not(windows))] { false }
}
/// Windows production entry. No worker starts implicitly; the caller must
/// explicitly request preparation. CPU/idle/memory gates are fail-closed and
/// checked throughout. Budgets/time limits are cooperative, synchronous local
/// filesystem reads themselves cannot be interrupted by this component.
pub fn prepare(profile:&Profile, approved_root:&Path, requested:u64, limit:Duration)->io::Result<Report> {
    prepare_cancellable(profile,approved_root,requested,limit,||false)
}
/// The cancellation callback is checked before and between bounded reads.
/// A synchronous local filesystem call can still overrun the cooperative limit.
pub fn prepare_cancellable(profile:&Profile, approved_root:&Path, requested:u64, limit:Duration, cancelled:impl FnMut()->bool)->io::Result<Report> {
    prepare_with_strategy(profile,approved_root,requested,limit,Strategy::Sequential,cancelled)
}
pub fn prepare_with_strategy(profile:&Profile,approved_root:&Path,requested:u64,limit:Duration,strategy:Strategy,mut cancelled:impl FnMut()->bool)->io::Result<Report>{
    let start=Instant::now(); let mut report=Report::new();report.strategy=strategy;
    let limit=limit.min(MAX_DURATION);
    if cancelled(){report.stop=Stop::Cancelled;return Ok(report);}
    if requested==0 || limit.is_zero() {report.stop=Stop::NoBudget;return Ok(report);}
    #[cfg(windows)] {
        // No filesystem warming or stat traversal if host isn't safe to warm.
        let Some(mut gate)=platform::Gate::acquire() else {report.stop=Stop::Busy;report.elapsed=start.elapsed();return Ok(report);};
        let budget=requested.min(MAX_BUDGET).min(gate.budget());
        gate.require_budget(budget);
        let mut r=prepare_inner_strategy(profile,approved_root,budget,limit,start,strategy,||!cancelled()&&gate.ok())?;
        if cancelled(){r.stop=Stop::Cancelled;} Ok(r)
    }
    #[cfg(not(windows))] {
        let _=(profile,approved_root,start);report.stop=Stop::Unsupported;Ok(report)
    }
}

#[cfg(test)]
fn prepare_inner(profile:&Profile, approved_root:&Path, budget:u64, limit:Duration, start:Instant, gate:impl FnMut()->bool)->io::Result<Report> {
    prepare_inner_strategy(profile,approved_root,budget,limit,start,Strategy::Sequential,gate)
}
#[cfg(any(windows,test))]
fn prepare_inner_strategy(profile:&Profile, approved_root:&Path, budget:u64, limit:Duration, start:Instant, strategy:Strategy,mut gate:impl FnMut()->bool)->io::Result<Report> {
    let mut r=Report::new();r.budget=budget.min(MAX_BUDGET);r.strategy=strategy;
    if r.budget==0 {r.stop=Stop::NoBudget;return Ok(r);}
    if let Some(reason)=validate_profile_guarded(profile,approved_root,||{
        if !gate(){Some(Stop::Busy)}else if start.elapsed()>=limit{Some(Stop::Deadline)}else{None}
    })? {r.stop=reason;r.elapsed=start.elapsed();return Ok(r);}
    let mut buf=vec![0u8;READ_CHUNK]; let read_start=Instant::now();
    let sizes:Vec<u64>=profile.modules.iter().map(|m|m.stamp.len).collect();
    let total_eligible=sizes.iter().map(|&n|n.min(MAX_FILE_BYTES)).sum::<u64>();
    let quotas=if strategy==Strategy::Coverage{coverage_plan(&sizes,r.budget)}
        else{sizes.iter().map(|&n|n.min(MAX_FILE_BYTES)).collect()};
    'files: for (m,quota) in profile.modules.iter().zip(quotas) {
        if quota==0{continue;}
        if !gate() {r.stop=Stop::Busy;break;}
        if start.elapsed()>=limit {r.stop=Stop::Deadline;break;}
        if r.bytes>=r.budget {r.stop=Stop::Budget;break;}
        let Ok(path)=module_at(&profile.root,&m.relative) else {r.stop=Stop::Stale;break;};
        let mut f=match checked_open(&profile.root,&path,m.stamp) {Ok(f)=>f,Err(_)=>{r.stop=Stop::Stale;break;}};
        let mut local=0u64;
        while local<quota && local<m.stamp.len {
            if !gate() {r.stop=Stop::Busy;break 'files;}
            if start.elapsed()>=limit {r.stop=Stop::Deadline;break 'files;}
            if r.bytes>=r.budget {r.stop=Stop::Budget;break 'files;}
            // Throttle actual reads rather than burst hundreds of MiB. Sleep
            // in <= 20ms slices so user activity can cancel the next read.
            let entitled=read_start.elapsed().as_nanos().saturating_mul(READ_RATE as u128)/1_000_000_000;
            if (r.bytes as u128)>entitled {std::thread::sleep(Duration::from_millis(5));continue;}
            let n=(r.budget-r.bytes).min(quota-local).min(m.stamp.len-local).min(buf.len() as u64) as usize;
            match f.read(&mut buf[..n]) {
                Ok(0)=>{r.stop=Stop::Stale;break 'files;}
                Ok(n)=>{if local==0 {r.files+=1;}local+=n as u64;r.bytes+=n as u64;}
                Err(e) if e.kind()==io::ErrorKind::Interrupted=>continue,
                Err(_)=>{r.stop=Stop::ReadError;break 'files;}
            }
        }
    }
    if r.stop==Stop::Complete && r.bytes==r.budget && total_eligible>r.budget{r.stop=Stop::Budget;}
    r.elapsed=start.elapsed();Ok(r)
}
#[cfg(any(windows,test))]
fn checked_open(root:&Path,path:&Path,stamp:Stamp)->io::Result<File> {
    let fresh=module_at(root,path.strip_prefix(root).map_err(|_|invalid("module outside installation"))?)?;
    #[cfg(windows)] let f=platform::open_verified(root,&fresh)?;
    #[cfg(not(windows))] let f=File::open(&fresh)?;
    let m=f.metadata()?;
    if !m.is_file() || reparse(&m) || Stamp::from_metadata(&m)?!=stamp {return Err(invalid("module changed before read"));}
    Ok(f)
}

#[cfg(windows)]
pub use platform::{observe_modules,observe_module_series};
#[cfg(not(windows))]
pub fn observe_modules(_approved_root:&Path,_exe:&Path,_pid:u32)->io::Result<Vec<PathBuf>> { Err(io::Error::new(io::ErrorKind::Unsupported,"module observation is Windows-only")) }
#[cfg(not(windows))]
pub fn observe_module_series(_approved_root:&Path,_exe:&Path,_pid:u32,_samples:usize,_cancelled:impl FnMut()->bool)->io::Result<Vec<PathBuf>> {
    Err(io::Error::new(io::ErrorKind::Unsupported,"module observation is Windows-only"))
}

#[cfg(windows)]
mod platform {
    use super::*;
    use std::{ffi::{OsStr,OsString}, os::windows::{ffi::OsStringExt,fs::OpenOptionsExt,io::AsRawHandle}, path::Prefix};
    type Handle=isize;
    const WAIT_TIMEOUT:u32=258;
    const INVALID_HANDLE:Handle=-1;
    const ERROR_NO_MORE_FILES:u32=18;
    const ERROR_BAD_LENGTH:u32=24;
    const FILE_FLAG_OPEN_REPARSE_POINT:u32=0x0020_0000;
    const FILE_FLAG_RANDOM_ACCESS:u32=0x1000_0000;
    const DRIVE_FIXED:u32=3;
    const CPU_SAMPLE:Duration=Duration::from_millis(250);
    #[repr(C)]
    #[derive(Default,Copy,Clone)]
    struct FileTime { low:u32, high:u32 }
    impl FileTime {fn ticks(self)->u64 {u64::from(self.low)|(u64::from(self.high)<<32)}}
    #[repr(C)]
    struct MemoryStatus { length:u32, load:u32, total_phys:u64, avail_phys:u64, total_page:u64, avail_page:u64, total_virtual:u64, avail_virtual:u64, avail_extended:u64 }
    #[repr(C)]
    struct LastInputInfo { size:u32, time:u32 }
    #[repr(C)]
    struct FileInformation { attrs:u32, created:FileTime, accessed:FileTime, written:FileTime, volume:u32, size_high:u32, size_low:u32, links:u32, index_high:u32, index_low:u32 }
    #[repr(C)]
    struct ModuleEntry { size:u32, module_id:u32, process_id:u32, global_usage:u32, process_usage:u32, base:*mut u8, base_size:u32, module:Handle, name:[u16;256], exe_path:[u16;260] }
    #[link(name="kernel32")]
    extern "system" {
        fn GetDriveTypeW(root:*const u16)->u32;
        fn GetFinalPathNameByHandleW(file:Handle,path:*mut u16,size:u32,flags:u32)->u32;
        fn GetFileInformationByHandle(file:Handle,info:*mut FileInformation)->i32;
        fn GetFileType(file:Handle)->u32;
        fn GetTickCount()->u32;
        fn GlobalMemoryStatusEx(status:*mut MemoryStatus)->i32;
        fn GetSystemTimes(idle:*mut FileTime,kernel:*mut FileTime,user:*mut FileTime)->i32;
        fn GetActiveProcessorGroupCount()->u16;
        fn OpenProcess(access:u32,inherit:i32,pid:u32)->Handle;
        fn QueryFullProcessImageNameW(process:Handle,flags:u32,path:*mut u16,size:*mut u32)->i32;
        fn WaitForSingleObject(handle:*mut std::ffi::c_void,timeout:u32)->u32;
        fn CloseHandle(handle:Handle)->i32;
        fn CreateToolhelp32Snapshot(flags:u32,pid:u32)->Handle;
        fn Module32FirstW(snapshot:Handle,entry:*mut ModuleEntry)->i32;
        fn Module32NextW(snapshot:Handle,entry:*mut ModuleEntry)->i32;
        fn GetLastError()->u32;
    }
    #[link(name="advapi32")]
    extern "system" {
        fn OpenProcessToken(h:Handle,access:u32,token:*mut Handle)->i32;
        fn GetTokenInformation(token:Handle,class:u32,data:*mut std::ffi::c_void,bytes:u32,len:*mut u32)->i32;
    }
    #[link(name="user32")]
    extern "system" {fn GetLastInputInfo(info:*mut LastInputInfo)->i32;}
    struct Owned(Handle);
    impl Drop for Owned { fn drop(&mut self) {unsafe{CloseHandle(self.0);}} }
    fn disk_parts(path:&Path)->io::Result<(u8,Vec<OsString>)> {
        let mut components=path.components();
        let drive=match components.next() {
            Some(Component::Prefix(p))=>match p.kind(){Prefix::Disk(d)|Prefix::VerbatimDisk(d)=>d.to_ascii_uppercase(),_=>return Err(invalid("UNC/device paths refused"))},
            _=>return Err(invalid("local drive path required")),
        };
        if components.next()!=Some(Component::RootDir){return Err(invalid("local absolute path required"));}
        let mut names=Vec::new();
        for c in components {if let Component::Normal(n)=c {normal_name(n)?;names.push(n.to_owned());}else{return Err(invalid("path traversal refused"));}}
        Ok((drive,names))
    }
    pub(super) fn require_fixed_disk(root:&Path)->io::Result<()> {
        let (drive,_)=disk_parts(root)?;
        let wide=[u16::from(drive),b':' as u16,b'\\' as u16,0];
        if unsafe{GetDriveTypeW(wide.as_ptr())}!=DRIVE_FIXED {return Err(invalid("only local fixed volumes are supported"));}
        Ok(())
    }
    pub(super) fn require_specific_installation(root:&Path)->io::Result<()> {
        let (_,names)=disk_parts(root)?;
        if names.is_empty(){return Err(invalid("volume root refused"));}
        let names:Vec<String>=names.iter().map(|n|n.to_string_lossy().to_lowercase()).collect();
        let first=names[0].as_str();
        if first=="windows" || (names.len()==1 && ["program files","program files (x86)","programdata","users","perflogs"].contains(&first))
           || (first=="users" && names.len()<=2) || names.iter().any(|n| ["documents","desktop","downloads","pictures","videos","music","onedrive"].contains(&n.as_str()) || n.starts_with("onedrive - ")) {
            return Err(invalid("broad system/user-document root refused"));
        }
        Ok(())
    }
    fn same(a:&OsStr,b:&OsStr)->bool {a.to_string_lossy().to_lowercase()==b.to_string_lossy().to_lowercase()}
    pub(super) fn relative_to_canonical(root:&Path,path:&Path)->io::Result<PathBuf> {
        let (rd,rs)=disk_parts(root)?; let (pd,ps)=disk_parts(path)?;
        if rd!=pd || ps.len()<=rs.len() || !rs.iter().zip(ps.iter()).all(|(a,b)|same(a,b)) {return Err(invalid("module outside installation"));}
        let relative:PathBuf=ps.into_iter().skip(rs.len()).collect();validate_relative(&relative)?;Ok(relative)
    }
    fn same_path(a:&Path,b:&Path)->bool {
        match (disk_parts(a),disk_parts(b)) { (Ok((ad,as_)),Ok((bd,bs)))=>ad==bd&&as_.len()==bs.len()&&as_.iter().zip(bs.iter()).all(|(a,b)|same(a,b)),_=>false }
    }
    pub(super) fn open_verified(root:&Path,path:&Path)->io::Result<File> {
        // FILE_FLAG_OPEN_REPARSE_POINT prevents following a final symlink;
        // a handle-based final path also catches raced parent junctions.
        // This is bounded preloading, not a sequential consumer. Avoid a
        // sequential-scan hint that may aggressively release already-read
        // pages and request extra read-ahead. The OS is free to evict pages.
        let f=fs::OpenOptions::new().read(true).custom_flags(FILE_FLAG_OPEN_REPARSE_POINT|FILE_FLAG_RANDOM_ACCESS).open(path)?;
        let h=f.as_raw_handle() as Handle;
        let mut info:FileInformation=unsafe{std::mem::zeroed()};
        if unsafe{GetFileType(h)}!=1 || unsafe{GetFileInformationByHandle(h,&mut info)}==0
            || info.attrs&0x400!=0 || info.links!=1 {return Err(invalid("not a single-link local regular module"));}
        let mut buf=vec![0u16;32768];
        let n=unsafe{GetFinalPathNameByHandleW(h,buf.as_mut_ptr(),buf.len() as u32,0)} as usize;
        if n==0 || n>=buf.len(){return Err(invalid("could not verify final module path"));}
        let final_path=PathBuf::from(OsString::from_wide(&buf[..n]));
        relative_to_canonical(root,&final_path)?;
        if !same_path(path,&final_path) {return Err(invalid("module path changed during open"));}
        Ok(f)
    }
    fn logon_identity(process:Handle)->Option<(u64,u32,u32)> {
        let mut token=0;
        if unsafe{OpenProcessToken(process,8,&mut token)}==0{return None;}
        let token=Owned(token);
        let query=|class,min|{
            let mut out=[0u64;16];let mut len=0;
            let bytes=if class==10{128}else{4};
            // TOKEN_STATISTICS contains TokenId then AuthenticationId; the
            // fixed session/elevation structures require exactly four bytes.
            (unsafe{GetTokenInformation(token.0,class,out.as_mut_ptr().cast(),bytes,&mut len)}!=0&&len>=min).then_some(out)
        };
        let auth=query(10,16)?[1];
        if matches!(auth,0x3e4|0x3e5|0x3e7){return None;}
        Some((auth,query(12,4)?[0] as u32,query(20,4)?[0] as u32))
    }
    fn idle_ok()->bool {
        let mut info=LastInputInfo{size:std::mem::size_of::<LastInputInfo>() as u32,time:0};
        unsafe{GetLastInputInfo(&mut info)!=0 && credible_idle(GetTickCount(),info.time)}
    }
    fn memory()->Option<u64> {
        let mut m:MemoryStatus=unsafe{std::mem::zeroed()};m.length=std::mem::size_of::<MemoryStatus>() as u32;
        if unsafe{GlobalMemoryStatusEx(&mut m)}==0 {None}else{cache_reserve(m.avail_phys,m.avail_page,m.load)}
    }
    fn cpu()->Option<(u64,u64)> {
        // GetSystemTimes may only cover the calling thread's processor group
        // on larger hosts. This component needs a whole-host CPU gate.
        if unsafe{GetActiveProcessorGroupCount()}!=1{return None;}
        let (mut idle,mut kernel,mut user)=(FileTime::default(),FileTime::default(),FileTime::default());
        if unsafe{GetSystemTimes(&mut idle,&mut kernel,&mut user)}==0 {return None;}
        Some((idle.ticks(),kernel.ticks().checked_add(user.ticks())?))
    }
    // <= 20% aggregate CPU activity. GetSystemTimes kernel time includes idle.
    fn cpu_ok(previous:(u64,u64),current:(u64,u64))->bool {
        let (Some(idle),Some(total))=(current.0.checked_sub(previous.0),current.1.checked_sub(previous.1))else{return false;};
        total>0 && idle<=total && (u128::from(idle)*100>=u128::from(total)*80)
    }
    pub(super) struct Gate { previous:(u64,u64), last:Instant, cap:u64, required:u64 }
    impl Gate {
        pub(super) fn acquire()->Option<Self> {
            if !idle_ok(){return None;}
            let first=cpu()?;let start=Instant::now();let before=memory()?;
            // Deliberate, measured idle observation; abort if user resumes.
            while start.elapsed()<CPU_SAMPLE {std::thread::sleep(Duration::from_millis(25));if !idle_ok(){return None;}}
            let current=cpu()?;let cap=before.min(memory()?);
            if start.elapsed()>CPU_SAMPLE*2 || !cpu_ok(first,current){return None;}
            Some(Self{previous:current,last:Instant::now(),cap,required:cap.min(MAX_BUDGET)})
        }
        pub(super) fn budget(&self)->u64 {self.cap}
        // Retain full actual operation budget, not the unrelated maximum
        // initial system capacity. In particular a 16 MiB request should not
        // stop solely because spare capacity fell from 48 to 47 MiB.
        pub(super) fn require_budget(&mut self,bytes:u64){self.required=bytes.min(self.cap).min(MAX_BUDGET);}
        pub(super) fn ok(&mut self)->bool {
            if !idle_ok(){return false;}
            let elapsed=self.last.elapsed();
            if elapsed<CPU_SAMPLE{return true;}
            if elapsed>CPU_SAMPLE*2{return false;}
            let Some(current)=cpu()else{return false;};
            if memory().map_or(true,|cap|cap<self.required) || !cpu_ok(self.previous,current){return false;}
            self.previous=current;self.last=Instant::now();true
        }
    }
    /// Capture modules from one still-running, explicitly selected executable's
    /// PID. No process memory reads or hooks; Toolhelp returns mapped paths.
    /// Call during startup if the caller wants startup rather than full-session
    /// observations. Else describe the result as a module snapshot only.
    fn verified_observation(approved_root:&Path,exe:&Path,pid:u32)->io::Result<(PathBuf,Owned)> {
        let root=authorized_root(approved_root)?;
        let expected=eligible(&root,approved_root,exe)?;
        if !has_extension(&expected.relative,"exe") || pid==0 {return Err(invalid("invalid selected executable / PID"));}
        let h=unsafe{OpenProcess(0x101000,0,pid)}; // SYNCHRONIZE | QUERY_LIMITED_INFORMATION
        if h==0{return Err(io::Error::last_os_error());}
        // Owning handle pins process object; do not let an exited/reused PID
        // authorize another process snapshot, and recheck after enumeration.
        let process=Owned(h);
        if unsafe{WaitForSingleObject(process.0 as *mut std::ffi::c_void,0)}!=WAIT_TIMEOUT{return Err(invalid("process unavailable"));}
        let Some(current)=logon_identity(-1) else{return Err(invalid("current logon unavailable"));};
        if logon_identity(process.0)!=Some(current){return Err(invalid("different process logon/session/elevation refused"));}
        let mut buf=vec![0u16;32768];let mut len=buf.len() as u32;
        if unsafe{QueryFullProcessImageNameW(process.0,0,buf.as_mut_ptr(),&mut len)}==0 || len==0 || len as usize>=buf.len(){return Err(invalid("could not verify process image"));}
        let actual=PathBuf::from(OsString::from_wide(&buf[..len as usize]));
        let actual=eligible(&root,approved_root,&actual)?;
        if relative_key(&actual.relative)?!=relative_key(&expected.relative)? || actual.stamp!=expected.stamp{return Err(invalid("PID does not belong to selected executable"));}
        Ok((root,process))
    }
    fn snapshot_modules(root:&Path,approved_root:&Path,pid:u32,process:&Owned)->io::Result<Vec<PathBuf>> {
        if unsafe{WaitForSingleObject(process.0 as *mut std::ffi::c_void,0)}!=WAIT_TIMEOUT{return Err(invalid("process unavailable"));}
        let mut snapshot=None;
        for _ in 0..3 {
            let h=unsafe{CreateToolhelp32Snapshot(0x18,pid)}; // SNAPMODULE | SNAPMODULE32
            if h!=INVALID_HANDLE{snapshot=Some(Owned(h));break;}
            if unsafe{GetLastError()}!=ERROR_BAD_LENGTH{break;}
        }
        let snapshot=snapshot.ok_or_else(||invalid("unable to snapshot modules"))?;
        let mut entry:ModuleEntry=unsafe{std::mem::zeroed()};entry.size=std::mem::size_of::<ModuleEntry>() as u32;
        if unsafe{Module32FirstW(snapshot.0,&mut entry)}==0{return Err(invalid("module enumeration unavailable"));}
        let mut out=Vec::new();
        for _ in 0..MAX_OBSERVED {
            if entry.process_id==pid {
                if let Some(n)=entry.exe_path.iter().position(|&x|x==0) {
                    if n>0 && n<entry.exe_path.len()-1 {
                        let path=PathBuf::from(OsString::from_wide(&entry.exe_path[..n]));
                        if let Ok(module)=eligible(root,approved_root,&path) {out.push(root.join(module.relative));}
                    }
                }
            }
            if unsafe{Module32NextW(snapshot.0,&mut entry)}==0 {
                if unsafe{GetLastError()}!=ERROR_NO_MORE_FILES{return Err(invalid("incomplete module enumeration"));}
                break;
            }
        }
        if unsafe{WaitForSingleObject(process.0 as *mut std::ffi::c_void,0)}!=WAIT_TIMEOUT{return Err(invalid("process exited during observation"));}
        Ok(out)
    }
    pub fn observe_modules(approved_root:&Path,exe:&Path,pid:u32)->io::Result<Vec<PathBuf>> {
        let (root,process)=verified_observation(approved_root,exe,pid)?;
        snapshot_modules(&root,approved_root,pid,&process)
    }
    /// Bounded series of module snapshots from the *same* owned process
    /// handle, ordered by first observation, not an ETW I/O trace. Stop if
    /// the selected process exits, enumeration fails or user cancels.
    pub fn observe_module_series(approved_root:&Path,exe:&Path,pid:u32,samples:usize,mut cancelled:impl FnMut()->bool)->io::Result<Vec<PathBuf>> {
        if !(2..=8).contains(&samples){return Err(invalid("module series requires two to eight samples"));}
        if cancelled(){return Err(invalid("module observation cancelled"));}
        let (root,process)=verified_observation(approved_root,exe,pid)?;
        let started=Instant::now();
        let mut out=Vec::new();let mut seen=HashSet::new();
        for index in 0..samples {
            if index>0 {
                for _ in 0..10 {
                    if cancelled(){return Err(invalid("module observation cancelled"));}
                    if started.elapsed()>Duration::from_secs(4){return Err(invalid("module observation deadline"));}
                    std::thread::sleep(Duration::from_millis(25));
                }
            }
            if cancelled(){return Err(invalid("module observation cancelled"));}
            if started.elapsed()>Duration::from_secs(4){return Err(invalid("module observation deadline"));}
            for path in snapshot_modules(&root,approved_root,pid,&process)? {
                let relative=path.strip_prefix(&root).map_err(|_|invalid("observed module outside root"))?;
                if seen.insert(relative_key(relative)?) && out.len()<MAX_OBSERVED {out.push(path);}
            }
        }
        if cancelled(){return Err(invalid("module observation cancelled"));}
        if started.elapsed()>Duration::from_secs(4){return Err(invalid("module observation deadline"));}
        Ok(out)
    }
    #[cfg(test)]
    mod tests {
        use super::*;
        #[test] fn guard_requires_actual_admitted_budget(){
            let mut gate=Gate{previous:(0,0),last:Instant::now(),cap:48*MIB,required:48*MIB};
            gate.require_budget(16*MIB);
            assert_eq!(gate.required,16*MIB);
            gate.require_budget(64*MIB);
            assert_eq!(gate.required,48*MIB);
        }
        #[test] fn cpu_checks_are_fail_closed(){assert!(cpu_ok((0,0),(80,100)));assert!(!cpu_ok((0,0),(79,100)));assert!(!cpu_ok((5,10),(0,100)));assert!(!cpu_ok((0,0),(101,100)));assert!(!cpu_ok((0,0),(0,0)));}
        #[test] fn lexical_path_guards(){let root=Path::new(r"\\?\C:\Program Files\Adobe\Photoshop");assert_eq!(relative_to_canonical(root,Path::new(r"c:\PROGRAM FILES\Adobe\PhotoShop\Plug-ins\x.aex")).unwrap(),PathBuf::from(r"Plug-ins\x.aex"));assert!(relative_to_canonical(root,Path::new(r"C:\Program Files\Adobe\Photoshop2\x.dll")).is_err());assert!(relative_to_canonical(root,Path::new(r"C:\Program Files\Adobe\Photoshop\..\x.dll")).is_err());assert!(disk_parts(Path::new(r"\\server\share\app\x.dll")).is_err());assert!(require_specific_installation(Path::new(r"C:\Users\me\Documents\app")).is_err());assert!(require_specific_installation(Path::new(r"C:\Users\me\AppData\Local\Programs\Editor")).is_ok());}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize,Ordering};
    static ID:AtomicUsize=AtomicUsize::new(0);
    struct Temp(PathBuf);
    impl Temp {
        fn new()->Self {
            // macOS exposes its standard temporary directory via /var ->
            // /private/var. Canonicalize ONLY the synthetic test fixture
            // parent, not production paths or untrusted module observations.
            let p=std::env::temp_dir().canonicalize().unwrap().join(format!("lb-smart-cache-{}-{}",std::process::id(),ID.fetch_add(1,Ordering::Relaxed)));
            fs::create_dir(&p).unwrap();Self(p)
        }
        fn dir(&self,name:&str)->PathBuf {let p=self.0.join(name);fs::create_dir_all(&p).unwrap();p}
        fn file(&self,name:&str,size:usize)->PathBuf {let p=self.0.join(name);fs::write(&p,vec![42u8;size]).unwrap();p}
    }
    impl Drop for Temp {fn drop(&mut self){let _=fs::remove_dir_all(&self.0);}}
    #[test] fn preparation_json_is_observed_data_only(){
        let r=Report{files:2,bytes:512,elapsed:Duration::from_micros(1234),budget:600,stop:Stop::Budget,strategy:Strategy::Sequential};
        assert_eq!(r.to_json(),r#"{"stop":"Budget","files":2,"bytes_read":512,"effective_budget_bytes":600,"elapsed_ms":1.234,"strategy":"sequential"}"#);
    }
    #[test] fn coverage_spreads_bounded_read_budget_and_redistributes_small_files(){
        let plan=coverage_plan(&[4*MIB;64],32*MIB);
        assert!(plan.iter().all(|&n|n==MIB/2));
        assert_eq!(plan.iter().sum::<u64>(),32*MIB);
        assert_eq!(coverage_plan(&[1,10,20],12),vec![1,6,5]);
        assert_eq!(coverage_plan(&[u64::MAX,u64::MAX],u64::MAX),vec![MAX_FILE_BYTES;2]);
        assert_eq!(coverage_plan(&[],64),Vec::<u64>::new());
    }
    #[test] fn actual_small_read_coverage_compared_to_sequential(){
        let t=Temp::new();let root=t.dir("app");let exe=t.file("app/x.exe",1024);
        let y=t.file("app/y.dll",1024);let z=t.file("app/z.dll",1024);let p=learn(&root,&exe,&[y,z]).unwrap();
        let a=prepare_inner(&p,&root,900,MAX_DURATION,Instant::now(),||true).unwrap();
        let b=prepare_inner_strategy(&p,&root,900,MAX_DURATION,Instant::now(),Strategy::Coverage,||true).unwrap();
        assert_eq!((a.bytes,b.bytes),(900,900));assert_eq!((a.files,b.files),(1,3));
        assert_eq!(b.stop,Stop::Budget);assert_eq!(b.strategy,Strategy::Coverage);
    }
    #[test] fn idle_wrap_and_resource_reserve_fail_closed(){
        assert!(!credible_idle(10000,11000));
        assert!(credible_idle(70_000,0));
        assert!(credible_idle(60_000,u32::MAX-1000));
        assert!(!credible_idle(59_999,0));
        assert_eq!(cache_reserve(2048*MIB,4096*MIB,10),None);
        assert_eq!(cache_reserve(8192*MIB,2048*MIB,10),None);
        assert_eq!(cache_reserve(8192*MIB,8192*MIB,76),None);
        assert_eq!(cache_reserve(8192*MIB,2050*MIB,10),Some(2*MIB));
    }
    #[test] fn learn_only_explicitly_observed_approved_modules(){
        let t=Temp::new();let root=t.dir("app");let exe=t.file("app/Editor.exe",1000);let dll=t.file("app/engine.dll",50);let _unobserved=t.file("app/not_seen.dll",70);let user=t.file("app/user.txt",80);let outside=t.file("outside.dll",90);
        let p=learn(&root,&exe,&[dll.clone(),dll,user,outside]).unwrap();
        assert_eq!(p.file_count(),2);assert_eq!(p.executable(),Path::new("Editor.exe"));assert_eq!(p.modules[1].relative,Path::new("engine.dll"));
    }
    #[test] fn saved_session_profiles_never_overwrite_and_match_selected_exe(){
        let t=Temp::new();let root=t.dir("app");let exe=t.file("app/x.exe",512);let other=t.file("app/y.exe",512);
        let profile=learn(&root,&exe,&[]).unwrap();let target=t.0.join("private.lb-cache");
        save_local(&profile,&target).unwrap();
        assert!(save_local(&profile,&target).is_err());
        let loaded=load_local(&target,&root).unwrap();
        assert!(matches_executable(&loaded,&root,&exe).unwrap());
        assert!(!matches_executable(&loaded,&root,&other).unwrap());
    }
    #[test] fn profile_roundtrip_and_root_mismatch(){
        let t=Temp::new();let root=t.dir("app");let exe=t.file("app/x.exe",1000);let observed=t.file("app/y.dll",500);let other=t.dir("other");
        let p=learn(&root,&exe,&[observed]).unwrap();let encoded=p.encode().unwrap();
        assert_eq!(Profile::decode(&encoded,&root).unwrap(),p);assert!(Profile::decode(&encoded,&other).is_err());
    }
    #[test] fn reject_traversal_absolute_and_data_files(){
        let t=Temp::new();let root=t.dir("app");let exe=t.file("app/x.exe",100);let path=t.file("app/y.dll",50);let p=learn(&root,&exe,&[path]).unwrap();let text=p.encode().unwrap();
        for replace in ["../outside.dll","y.txt","C:stream.dll","NUL.dll","y.dll\t999"] {assert!(Profile::decode(&text.replacen("y.dll",replace,1),&root).is_err(),"{replace}");}
        assert!(Profile::decode(&text.replacen("y.dll",t.0.join("absolute.dll").to_str().unwrap(),1),&root).is_err());
    }
    #[test] fn reject_duplicate_invalid_or_oversized_profiles(){
        let t=Temp::new();let root=t.dir("app");let exe=t.file("app/x.exe",50);let p=learn(&root,&exe,&[]).unwrap();let text=p.encode().unwrap();
        let last=text.lines().last().unwrap();assert!(Profile::decode(&(text.clone()+last+"\n"),&root).is_err());
        assert!(Profile::decode(&"x".repeat(MAX_PROFILE_BYTES+1),&root).is_err());
        assert!(Profile::decode(&text.replacen(MAGIC,"unknown-v9",1),&root).is_err());
    }
    #[test] fn expired_and_future_profiles_rejected(){
        assert!(validate_age(2,1).is_err());assert!(validate_age(1,MAX_AGE+2).is_err());assert!(validate_age(1,MAX_AGE+1).is_ok());
    }
    #[test] fn modules_bounded(){
        let t=Temp::new();let root=t.dir("app");let exe=t.file("app/x.exe",50);let observed=(0..100).map(|i|t.file(&format!("app/{i}.dll"),3)).collect::<Vec<_>>();
        assert_eq!(learn(&root,&exe,&observed).unwrap().file_count(),MAX_MODULES);
    }
    #[test] fn modified_module_invalidates_profile(){
        let t=Temp::new();let root=t.dir("app");let exe=t.file("app/x.exe",1000);let dll=t.file("app/y.dll",500);let p=learn(&root,&exe,&[dll.clone()]).unwrap();
        fs::write(dll,b"changed size").unwrap();assert!(Profile::decode(&p.encode().unwrap(),&root).is_err());assert!(prepare_inner(&p,&root,1024,MAX_DURATION,Instant::now(),||true).is_err());
    }
    #[test] fn explicit_cancellation_before_acquire_reads_zero(){
        let t=Temp::new();let root=t.dir("app");let exe=t.file("app/x.exe",512);let p=learn(&root,&exe,&[]).unwrap();
        let r=prepare_cancellable(&p,&root,128,MAX_DURATION,||true).unwrap();
        assert_eq!((r.bytes,r.files,r.stop),(0,0,Stop::Cancelled));
    }
    #[test] fn gate_refusal_reads_zero(){
        let t=Temp::new();let root=t.dir("app");let exe=t.file("app/x.exe",512);let p=learn(&root,&exe,&[]).unwrap();let r=prepare_inner(&p,&root,256,MAX_DURATION,Instant::now(),||false).unwrap();
        assert_eq!((r.bytes,r.files,r.stop),(0,0,Stop::Busy));
    }
    #[test] fn metadata_validation_cancels_before_reading_any_modules(){
        let t=Temp::new();let root=t.dir("app");let exe=t.file("app/x.exe",512);
        let dll=t.file("app/y.dll",512);let profile=learn(&root,&exe,&[dll]).unwrap();
        let mut polls=0;
        let r=prepare_inner(&profile,&root,1024,MAX_DURATION,Instant::now(),||{polls+=1;polls<3}).unwrap();
        assert_eq!((r.bytes,r.files,r.stop),(0,0,Stop::Busy));
        assert_eq!(polls,3);
    }
    #[test] fn budget_precise_and_files_unchanged(){
        let t=Temp::new();let root=t.dir("app");let exe=t.file("app/x.exe",512);let dll=t.file("app/y.dll",512);let p=learn(&root,&exe,&[dll.clone()]).unwrap();let r=prepare_inner(&p,&root,600,MAX_DURATION,Instant::now(),||true).unwrap();
        assert_eq!((r.bytes,r.files,r.stop),(600,2,Stop::Budget));assert_eq!(fs::read(&exe).unwrap(),vec![42;512]);assert_eq!(fs::read(&dll).unwrap(),vec![42;512]);
    }
    #[test] fn input_activity_cancels_between_reads(){
        let t=Temp::new();let root=t.dir("app");let exe=t.file("app/x.exe",3*READ_CHUNK);let p=learn(&root,&exe,&[]).unwrap();let mut polls=0;
        let r=prepare_inner(&p,&root,3*READ_CHUNK as u64,MAX_DURATION,Instant::now(),||{polls+=1;polls<=4}).unwrap();assert_eq!((r.bytes,r.files,r.stop),(READ_CHUNK as u64,1,Stop::Busy));
    }
    #[test] fn zero_and_deadline(){
        let t=Temp::new();let root=t.dir("app");let exe=t.file("app/x.exe",1000);let p=learn(&root,&exe,&[]).unwrap();
        let r=prepare_inner(&p,&root,0,MAX_DURATION,Instant::now(),||true).unwrap();assert_eq!((r.bytes,r.stop),(0,Stop::NoBudget));
        let r=prepare_inner(&p,&root,1000,Duration::ZERO,Instant::now(),||true).unwrap();assert_eq!((r.bytes,r.stop),(0,Stop::Deadline));
    }
    #[cfg(unix)]
    #[test] fn symlink_paths_and_roots_refused(){
        use std::os::unix::fs::symlink;
        let t=Temp::new();let root=t.dir("app");let other=t.dir("other");let _outside=t.file("other/y.dll",500);let exe=t.file("app/x.exe",1000);
        symlink(&other,root.join("junction")).unwrap();symlink(t.0.join("other/y.dll"),root.join("file.dll")).unwrap();
        let p=learn(&root,&exe,&[root.join("junction/y.dll"),root.join("file.dll")]).unwrap();assert_eq!(p.file_count(),1);
        symlink(&root,t.0.join("alias")).unwrap();assert!(learn(&t.0.join("alias"),&exe,&[]).is_err());
    }
    #[cfg(not(windows))]
    #[test] fn production_warming_is_windows_only(){
        let t=Temp::new();let root=t.dir("app");let exe=t.file("app/x.exe",512);let p=learn(&root,&exe,&[]).unwrap();let r=prepare(&p,&root,128,MAX_DURATION).unwrap();
        assert_eq!((r.bytes,r.stop),(0,Stop::Unsupported));
    }
}
