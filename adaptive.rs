//! Conservative performance policy: preparation is opt-in and evidence-gated.
use std::{fs, io::{self, Read, Write}, path::{Path, PathBuf}, time::{SystemTime, UNIX_EPOCH}, collections::hash_map::DefaultHasher, hash::{Hash, Hasher}, ffi::OsString};

const MAX_AGE_SECS: u64 = 14 * 86400;
const MAX_EVIDENCE: u64 = 64 * 1024;
// The CLI and calibration CSV measure milliseconds to three decimal places.
// Smaller positive inputs cannot be represented by the measurement format.
const MIN_MEASURED_MS: f64 = 0.001;
fn open_regular(path: &Path) -> io::Result<fs::File> {
    // Reject pipes, devices and directories before opening: these can block or
    // return an unbounded stream. Recheck the opened handle as a best effort.
    if !fs::metadata(path)?.is_file() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput,"expected a regular file"));
    }
    let f=fs::File::open(path)?;
    if !f.metadata()?.is_file() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput,"expected a regular file"));
    }
    Ok(f)
}
#[derive(Debug, Clone, Copy)]
pub struct Pair {
    pub baseline_launch: f64,
    pub warm_launch: f64,
    pub baseline_total: f64,
    pub warm_total: f64,
}
#[derive(Debug, PartialEq)]
pub struct Decision {
    pub enable: bool,
    pub pairs: usize,
    pub wins: usize,
    pub net_saving_ms: f64,
    pub median_saving_ms: f64,
    pub median_saving_pct: f64,
}
fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(|a,b| a.total_cmp(b));
    if v.is_empty() { return 0.0; }
    let i = v.len()/2;
    if v.len()%2==0 { (v[i-1]+v[i])/2.0 } else { v[i] }
}
/// Minimum eight paired measurements; at least 75% wins and a meaningful
/// median END-TO-END improvement (>= 5% and >= 10 ms).
pub fn decide(pairs: &[Pair]) -> Decision {
    let valid = pairs.iter().all(|p| [p.baseline_launch,p.warm_launch,p.baseline_total,p.warm_total]
        .into_iter().all(|v| v.is_finite() && v>=MIN_MEASURED_MS && v<=3_600_000.0)
        && p.baseline_total >= p.baseline_launch && p.warm_total >= p.warm_launch);
    if !valid || pairs.len()>100 { return Decision{enable:false,pairs:pairs.len(),wins:0,net_saving_ms:0.0,median_saving_ms:0.0,median_saving_pct:0.0}; }
    let savings: Vec<f64> = pairs.iter().map(|p|p.baseline_total-p.warm_total).collect();
    let wins = savings.iter().filter(|s|**s>0.0).count();
    // A few slow trials can erase all gains despite a positive median.
    let net_saving_ms = savings.iter().sum::<f64>();
    let saving_ms = median(savings);
    let saving_pct = median(pairs.iter().map(|p|100.0*(p.baseline_total-p.warm_total)/p.baseline_total).collect());
    let severe_regression = pairs.iter().any(|p| p.warm_total > p.baseline_total * 1.25 && p.warm_total-p.baseline_total > 30.0);
    Decision{enable:pairs.len()>=8 && wins*4>=pairs.len()*3 && saving_ms>=10.0 && saving_pct>=5.0 && net_saving_ms>0.0 && !severe_regression,
        pairs:pairs.len(),wins,net_saving_ms,median_saving_ms:saving_ms,median_saving_pct:saving_pct}
}
pub fn read_pairs(path: &Path) -> io::Result<Vec<Pair>> {
    let mut s=String::new(); open_regular(path)?.take(MAX_EVIDENCE+1).read_to_string(&mut s)?;
    if s.len() as u64 > MAX_EVIDENCE { return Err(io::Error::new(io::ErrorKind::InvalidData,"evidence too large")); }
    let mut rows=Vec::new();
    for (i,line) in s.lines().enumerate() {
        if i==0 && line.trim()=="baseline_launch_ms,warm_launch_ms,baseline_total_ms,warm_total_ms" {continue;}
        if line.trim().is_empty(){continue;}
        let v:Vec<_>=line.split(',').map(|x|x.trim().parse::<f64>()).collect::<Result<_,_>>().map_err(|_|io::Error::new(io::ErrorKind::InvalidData,"invalid evidence number"))?;
        if v.len()!=4 || rows.len()>=100 {return Err(io::Error::new(io::ErrorKind::InvalidData,"expected 4 columns and at most 100 pairs"));}
        rows.push(Pair{baseline_launch:v[0],warm_launch:v[1],baseline_total:v[2],warm_total:v[3]});
    }
    Ok(rows)
}
fn now() -> Option<u64> { SystemTime::now().duration_since(UNIX_EPOCH).ok().map(|d|d.as_secs()) }
#[derive(Hash)]
pub struct Settings { pub exe: PathBuf, pub args: Vec<OsString>, pub cwd: PathBuf, pub files: Vec<PathBuf>, pub budget: u64, pub warm_ms: u64, pub timeout_ms: u64, pub window: bool, pub responsive:bool, pub neighbors: bool }
/// A non-cryptographic local configuration identifier, not an authentication mechanism.
/// Refuses to authorize warming when file identity or metadata is unavailable.
pub fn fingerprint(settings: &Settings) -> io::Result<u64> {
    fingerprint_for_build(settings, env!("LB_POLICY_BUILD_ID"))
}
fn fingerprint_for_build(settings: &Settings, build_id: &str) -> io::Result<u64> {
    let mut h=DefaultHasher::new();
    build_id.hash(&mut h);
    env!("CARGO_PKG_VERSION").hash(&mut h);
    std::env::consts::OS.hash(&mut h);
    std::env::consts::ARCH.hash(&mut h);
    settings.hash(&mut h);
    for p in std::iter::once(&settings.exe).chain(settings.files.iter()) {
        p.canonicalize()?.hash(&mut h);
        let m=fs::metadata(p)?;
        m.len().hash(&mut h); m.modified()?.hash(&mut h);
    }
    Ok(h.finish())
}
// Do not expose a potentially valid-looking policy before its contents are
// fully written and synced. Publishing by a same-directory hard link is
// atomic and cannot replace an existing destination (including a symlink).
// Filesystems without hard links fail closed.
fn publish_policy(path:&Path,write:impl FnOnce(&mut fs::File)->io::Result<()>)->io::Result<()>{
    use std::sync::atomic::{AtomicU64,Ordering};
    static NEXT:AtomicU64=AtomicU64::new(0);
    let parent=path.parent().filter(|p|!p.as_os_str().is_empty()).unwrap_or_else(||Path::new("."));
    let stamp=SystemTime::now().duration_since(UNIX_EPOCH).map_err(|_|io::Error::new(io::ErrorKind::InvalidData,"clock unavailable"))?.as_nanos();
    // create_new is the ownership boundary: never delete a pre-existing
    // pending file. The temporary filename is deliberately not a policy.
    let (temp,mut f)=(0..16).find_map(|_|{
        let n=NEXT.fetch_add(1,Ordering::Relaxed);
        let temp=parent.join(format!(".lb-policy-pending-{}-{stamp:x}-{n:x}",std::process::id()));
        match fs::OpenOptions::new().create_new(true).write(true).open(&temp){
            Ok(f)=>Some(Ok((temp,f))),
            Err(e) if e.kind()==io::ErrorKind::AlreadyExists=>None,
            Err(e)=>Some(Err(e)),
        }
    }).unwrap_or_else(||Err(io::Error::new(io::ErrorKind::AlreadyExists,"cannot reserve policy staging file")))?;
    let result=write(&mut f).and_then(|_|f.sync_all());
    // Close the writing handle before linking, notably on Windows.
    drop(f);
    let result=result.and_then(|_|fs::hard_link(&temp,path));
    let _=fs::remove_file(&temp);
    result
}
pub fn save_policy(path:&Path, fingerprint:u64, decision:&Decision)->io::Result<()> {
    let t=now().ok_or_else(||io::Error::new(io::ErrorKind::InvalidData,"clock unavailable"))?;
    publish_policy(path,|f|writeln!(f,"launchboost-policy-v1\n{fingerprint:016x}\n{t}\n{}",u8::from(decision.enable)))
}
fn read_policy(path:&Path)->Option<(u64,bool)> {
    let read=||->Option<(u64,bool)>{
        let mut s=String::new();open_regular(path).ok()?.take(1025).read_to_string(&mut s).ok()?;
        if s.len()>1024 {return None;}
        let mut lines=s.lines();
        if lines.next()? != "launchboost-policy-v1" {return None;}
        let id=u64::from_str_radix(lines.next()?,16).ok()?;
        let t=lines.next()?.parse::<u64>().ok()?;let age=now()?.checked_sub(t)?;
        if age>MAX_AGE_SECS{return None;}
        let enable=match lines.next()?{"0"=>false,"1"=>true,_=>return None};
        if lines.next().is_some(){return None;}
        Some((id,enable))
    };
    read()
}
pub(crate) fn policy_identity(path:&Path)->Option<(u64,bool)> {read_policy(path)}
pub fn enabled_fingerprint(path:&Path)->Option<u64> {
    read_policy(path).and_then(|(id,enabled)| enabled.then_some(id))
}
pub fn policy_may_enable(path:&Path)->bool { read_policy(path).map(|(_,enable)|enable).unwrap_or(false) }
pub fn policy_allows(path:&Path,fingerprint:u64)->bool {read_policy(path)==Some((fingerprint,true))}
#[cfg(test)]
mod tests{
    use super::*;
    fn p(b:f64,w:f64)->Pair{Pair{baseline_launch:b,warm_launch:w,baseline_total:b,warm_total:w}}
    #[test] fn enables_consistent_meaningful_savings(){assert!(decide(&[p(500.0,400.0);8]).enable);}
    #[test] fn denies_too_few(){assert!(!decide(&[p(500.0,400.0);7]).enable);}
    #[test] fn losses_can_outweigh_six_wins(){
        let mut v=[p(1000.0,940.0);8];
        v[0]=p(1000.0,1200.0);
        v[1]=p(1000.0,1200.0);
        let d=decide(&v);
        assert_eq!(d.wins,6);
        assert_eq!(d.net_saving_ms,-40.0);
        assert!(!d.enable);
        v[1]=p(1000.0,1160.0);
        assert!(!decide(&v).enable);
        v[1]=p(1000.0,1150.0);
        assert!(decide(&v).enable);
    }
    #[test] fn denies_noise(){assert!(!decide(&[p(100.0,99.0);8]).enable);}
    #[test] fn denies_inline_overhead(){let v=Pair{baseline_launch:100.0,warm_launch:80.0,baseline_total:100.0,warm_total:110.0};assert!(!decide(&[v;8]).enable);}
    #[test] fn denies_severe_regression(){let mut v=[p(500.0,400.0);8];v[0]=p(500.0,800.0);assert!(!decide(&v).enable);}
    #[test] fn denies_invalid_numbers(){assert!(!decide(&[p(f64::NAN,1.0);8]).enable);}
    #[test] fn denies_sub_resolution_values_without_nonfinite_json(){
        let d=decide(&[p(1e-308,10.0);8]);
        assert!(!d.enable);assert!(d.median_saving_ms.is_finite());assert!(d.median_saving_pct.is_finite());
    }
    #[test] fn rejects_directory_as_policy_or_evidence(){
        let p=std::env::temp_dir();assert!(!policy_may_enable(&p));assert!(read_pairs(&p).is_err());
    }
    #[cfg(unix)]
    #[test] fn rejects_fifo_without_blocking(){
        let path=std::env::temp_dir().join(format!("lb-policy-fifo-{}-{}",std::process::id(),now().unwrap()));
        assert!(std::process::Command::new("mkfifo").arg(&path).status().unwrap().success());
        let (tx,rx)=std::sync::mpsc::channel();let worker_path=path.clone();
        let worker=std::thread::spawn(move||{let ok=!policy_may_enable(&worker_path)&&read_pairs(&worker_path).is_err();let _=tx.send(ok);});
        let result=rx.recv_timeout(std::time::Duration::from_secs(2));
        fs::remove_file(path).unwrap();
        assert_eq!(result,Ok(true));worker.join().unwrap();
    }
    #[test] fn policy_is_not_reused_by_same_version_different_build(){
        let exe=std::env::current_exe().unwrap();
        let settings=Settings{exe:exe.clone(),args:vec![],cwd:exe.parent().unwrap().into(),files:vec![exe],budget:4096,warm_ms:100,timeout_ms:5000,window:false,responsive:false,neighbors:false};
        let first=fingerprint_for_build(&settings,"build-a").unwrap();
        assert_ne!(first,fingerprint_for_build(&settings,"build-b").unwrap());
        assert_eq!(fingerprint(&settings).unwrap(),fingerprint_for_build(&settings,env!("LB_POLICY_BUILD_ID")).unwrap());
    }
    #[test] fn policy_publication_is_staged_and_never_replaces(){
        let root=std::env::temp_dir().join(format!("lb-policy-staged-{}-{}",std::process::id(),SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()));
        fs::create_dir(&root).unwrap();
        let path=root.join("launch.policy");
        let body=format!("launchboost-policy-v1\n{:016x}\n{}\n1\n",123,now().unwrap());
        // Even a full syntactically valid enabled record must be invisible
        // while the writer has not yet been acknowledged as successful.
        let failure=publish_policy(&path,|f|{
            f.write_all(body.as_bytes())?;
            assert!(!path.exists());
            assert!(!policy_allows(&path,123));
            Err(io::Error::new(io::ErrorKind::Other,"simulated write failure"))
        });
        assert!(failure.is_err());
        assert_eq!(fs::read_dir(&root).unwrap().count(),0);
        publish_policy(&path,|f|{
            f.write_all(body.as_bytes())?;
            assert!(!path.exists());
            Ok(())
        }).unwrap();
        assert!(policy_allows(&path,123));
        assert!(publish_policy(&path,|f|f.write_all(b"replacement")).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(),body);
        assert_eq!(fs::read_dir(&root).unwrap().count(),1);
        fs::write(&path,body.replace("\n1\n","\nunknown\n")).unwrap();
        assert_eq!(policy_identity(&path),None);
        fs::remove_dir_all(root).unwrap();
    }
    #[test] fn policy_roundtrip(){let path=std::env::temp_dir().join(format!("lb-policy-{}-{}",std::process::id(),now().unwrap()));
        let d=decide(&[p(500.0,400.0);8]);save_policy(&path,123,&d).unwrap();assert!(policy_allows(&path,123));assert!(!policy_allows(&path,124));assert!(save_policy(&path,123,&d).is_err());fs::remove_file(path).unwrap();}
}
