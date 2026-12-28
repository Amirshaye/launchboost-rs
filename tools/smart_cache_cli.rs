//! Standalone explicit Smart Cache entry. Build with rustc; integration can
//! register this file as a Cargo binary. No scheduler or autostart is created.
use launchboost::smart_cache;
use std::{env,io::{self},path::Path,time::Duration};

fn usage() {
    eprintln!("LaunchBoost Smart Cache (Windows, opt-in)\n\n  smart-cache learn <install-root> <exe-path> <pid> <new-profile>\n  smart-cache learn-series <install-root> <exe-path> <pid> <new-profile> [samples:2..8]\n  smart-cache check-for <install-root> <exe-path> <profile>\n  smart-cache warm <install-root> <profile> [budget-MiB:1..64] [deadline-seconds:1..5]\n  smart-cache warm-for <install-root> <exe-path> <profile> [budget-MiB:1..64] [deadline-seconds:1..5] [sequential|coverage|image-sections]\n\nWarm-for requires exact executable/profile match and emits JSON (no paths).\nLearn captures currently mapped modules in the selected process, not its critical path.\nWarm never launches the app; it skips unless idle/CPU/memory guards pass.\nProfile files contain local installation paths. Do not share them publicly.");
}
fn invalid(s:&'static str)->io::Error {io::Error::new(io::ErrorKind::InvalidInput,s)}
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
            smart_cache::save_local(&profile,output)?;
            println!("Saved local module snapshot: {} eligible files; learned at UNIX {}. No acceleration measured.",profile.file_count(),profile.learned_at_unix_seconds());
            // Keep fields platform-tested and accessible to integration.
            debug_assert!(!profile.executable().as_os_str().is_empty());
            Ok(())
        }
        "learn-series" if (5..=6).contains(&args.len())=>{
            let root=path(1)?;let exe=path(2)?;let pid=u32::try_from(num(3)?).map_err(|_|invalid("invalid PID"))?;
            let output=path(4)?;let samples=if args.len()==6{usize::try_from(num(5)?).map_err(|_|invalid("invalid sample count"))?}else{4};
            if output.exists(){return Err(invalid("choose a new profile filename"));}
            let observed=smart_cache::observe_module_series(root,exe,pid,samples,||false)?;
            let profile=smart_cache::learn(root,exe,&observed)?;
            smart_cache::save_local(&profile,output)?;
            println!("Saved local module series: {} eligible files; {} snapshots. No acceleration measured.",profile.file_count(),samples);
            Ok(())
        }
        "check-for" if args.len()==4=>{
            let root=path(1)?;let exe=path(2)?;
            let profile=smart_cache::load_local(path(3)?,root)?;
            if !smart_cache::matches_executable(&profile,root,exe)?{return Err(invalid("profile does not match the selected executable"));}
            println!("{{\"status\":\"matching_profile\",\"files\":{}}}",profile.file_count());
            Ok(())
        }
        "warm-for" if (4..=7).contains(&args.len())=>{
            let root=path(1)?;let exe=path(2)?;
            let profile=smart_cache::load_local(path(3)?,root)?;
            if !smart_cache::matches_executable(&profile,root,exe)?{return Err(invalid("profile does not match the selected executable"));}
            let budget=if args.len()>=5{num(4)?}else{32};let deadline=if args.len()>=6{num(5)?}else{5};
            if !(1..=64).contains(&budget)||!(1..=5).contains(&deadline){return Err(invalid("budget/deadline outside accepted range"));}
            let strategy=match args.get(6) {
                None=>smart_cache::Strategy::Sequential,
                Some(v) if v=="sequential"=>smart_cache::Strategy::Sequential,
                Some(v) if v=="coverage"=>smart_cache::Strategy::Coverage,
                Some(v) if v=="image-sections"=>smart_cache::Strategy::ImageSections,
                _=>return Err(invalid("strategy must be sequential, coverage or image-sections")),
            };
            let report=smart_cache::prepare_with_strategy(&profile,root,budget*smart_cache::MIB,Duration::from_secs(deadline),strategy,||false)?;
            println!("{}",report.to_json());
            Ok(())
        }
        "warm" if (3..=5).contains(&args.len())=>{
            let root=path(1)?;
            let profile=smart_cache::load_local(path(2)?,root)?;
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
