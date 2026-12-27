//! Standalone explicit Smart Cache entry. Build with rustc; integration can
//! register this file as a Cargo binary. No scheduler or autostart is created.
use launchboost::smart_cache;
use std::{env,fs,io::{self,Read,Write},path::Path,time::Duration};

fn usage() {
    eprintln!("LaunchBoost Smart Cache (Windows, opt-in)\n\n  smart-cache learn <install-root> <exe-path> <pid> <new-profile>\n  smart-cache warm <install-root> <profile> [budget-MiB:1..64] [deadline-seconds:1..5]\n\nLearn captures currently mapped modules in the selected process, not its critical path.\nWarm never launches the app; it skips unless idle/CPU/memory guards pass.\nProfile files contain local installation paths. Do not share them publicly.");
}
fn invalid(s:&'static str)->io::Error {io::Error::new(io::ErrorKind::InvalidInput,s)}
fn read_profile(path:&Path)->io::Result<String> {
    fn regular(m:&fs::Metadata)->bool {
        #[cfg(windows)] {use std::os::windows::fs::MetadataExt; m.is_file() && m.file_attributes()&0x400==0}
        #[cfg(not(windows))] {m.is_file() && !m.file_type().is_symlink()}
    }
    let meta=fs::symlink_metadata(path)?;
    if !regular(&meta) || meta.len()>smart_cache::MAX_PROFILE_BYTES as u64 {return Err(invalid("not a bounded regular profile"));}
    let mut opt=fs::OpenOptions::new();opt.read(true);
    #[cfg(windows)] {use std::os::windows::fs::OpenOptionsExt;opt.custom_flags(0x0020_0000);}
    let file=opt.open(path)?;
    if !regular(&file.metadata()?){return Err(invalid("profile changed during open"));}
    let mut text=String::new();file.take(smart_cache::MAX_PROFILE_BYTES as u64+1).read_to_string(&mut text)?;
    if text.len()>smart_cache::MAX_PROFILE_BYTES{return Err(invalid("profile too large"));}Ok(text)
}
fn run()->io::Result<()> {
    let args:Vec<_>=env::args_os().skip(1).collect();
    let Some(command)=args.first().and_then(|a|a.to_str()) else{usage();return Err(invalid("missing command"));};
    if ["-h","--help","help"].contains(&command) && args.len()==1 {usage();return Ok(());}
    if ["-V","--version"].contains(&command)&&args.len()==1{println!("LaunchBoost Smart Cache {}",env!("CARGO_PKG_VERSION"));return Ok(());}
    if !cfg!(windows) {return Err(io::Error::new(io::ErrorKind::Unsupported,"Smart Cache CLI is Windows-only"));}
    let path=|i:usize|args.get(i).map(Path::new).ok_or_else(||invalid("missing path"));
    let num=|i:usize|args.get(i).and_then(|v|v.to_str()).and_then(|v|v.parse::<u64>().ok()).ok_or_else(||invalid("invalid number"));
    match command {
        "learn" if args.len()==5 => {
            let root=path(1)?;let exe=path(2)?;let pid=u32::try_from(num(3)?).map_err(|_|invalid("invalid PID"))?;
            let output=path(4)?;
            if output.exists(){return Err(invalid("choose a new profile filename"));}
            let observed=smart_cache::observe_modules(root,exe,pid)?;
            let profile=smart_cache::learn(root,exe,&observed)?;
            // Refuse to overwrite any existing local file. Caller chooses
            // private location; no sharing of paths or profile contents.
            let encoded=profile.encode()?;
            let mut f=fs::OpenOptions::new().create_new(true).write(true).open(output)?;
            f.write_all(encoded.as_bytes())?;f.sync_all()?;
            println!("Saved local module snapshot: {} eligible files; learned at UNIX {}. No acceleration measured.",profile.file_count(),profile.learned_at_unix_seconds());
            // Keep fields platform-tested and accessible to integration.
            debug_assert!(!profile.executable().as_os_str().is_empty());
            Ok(())
        }
        "warm" if (3..=5).contains(&args.len())=>{
            let root=path(1)?;let profile_text=read_profile(path(2)?)?;
            let profile=smart_cache::Profile::decode(&profile_text,root)?;
            let budget=if args.len()>=4{num(3)?}else{32};let deadline=if args.len()>=5{num(4)?}else{5};
            if !(1..=64).contains(&budget)||!(1..=5).contains(&deadline){return Err(invalid("budget/deadline outside accepted range"));}
            let report=smart_cache::prepare(&profile,root,budget*smart_cache::MIB,Duration::from_secs(deadline))?;
            println!("Stop: {:?}; files: {}; bytes read: {}; effective budget: {}; elapsed ms: {}. Cached pages / launch benefit not guaranteed.",report.stop,report.files,report.bytes,report.budget,report.elapsed.as_millis());
            Ok(())
        }
        _=>{usage();Err(invalid("unknown command or incorrect argument count"))}
    }
}
fn main(){if let Err(e)=run(){eprintln!("Smart Cache stopped: {e}");std::process::exit(1);}}
