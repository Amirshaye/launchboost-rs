use launchboost::{candidates, has_visible_window, memory_budget, warm, MIB, WarmReport};
use std::path::PathBuf;
use std::ffi::OsString;
use std::process::{Command, ExitCode};
use std::time::{Duration, Instant};
use std::thread;

const HELP: &str = "LaunchBoost 0.1.0
Usage: launchboost [--warm] [--prepare-only] [--neighbors] [--asset PATH]...
  [--budget-mib 1..512] [--warm-ms 1..10000] [--timeout-ms 1..600000]
  [--mode window|exit] -- ABSOLUTE_EXE [ARGS...]
Windows window mode measures first visible top-level window of the launched PID.
Exit mode measures successful process completion (not GUI readiness).
--prepare-only warms the cache without starting the application.
Output: one JSON object. No cache clearing, no injection, no process killing.";

#[derive(Debug)]
struct Config { warming: bool, prepare: bool, neighbors: bool, assets: Vec<PathBuf>,
    budget: u64, warm_ms: u64, timeout_ms: u64, window: bool, exe: PathBuf, args: Vec<OsString> }
fn parse(args: Vec<OsString>) -> Result<Config,String> {
    let mut c = Config { warming:false, prepare:false, neighbors:false, assets:vec![],
        budget:64*MIB, warm_ms:1500, timeout_ms:60000, window:cfg!(windows), exe:PathBuf::new(), args:vec![] };
    let mut it = args.into_iter();
    while let Some(a) = it.next() {
        match a.to_str() {
            Some("--") => {
                c.exe = it.next().ok_or("missing executable")?.into();
                c.args = it.collect(); break;
            }
            Some("--warm") => c.warming = true,
            Some("--prepare-only") => { c.prepare = true; c.warming = true; }
            Some("--neighbors") => c.neighbors = true,
            Some("--asset") => {
                if c.assets.len() >= 127 { return Err("too many assets".into()); }
                c.assets.push(it.next().ok_or("missing asset")?.into());
            }
            Some("--budget-mib" | "--warm-ms" | "--timeout-ms") => {
                let v = it.next().ok_or("missing numeric value")?;
                let n: u64 = v.to_str().ok_or("invalid numeric value")?.parse().map_err(|_| "invalid numeric value")?;
                match a.to_str() {
                    Some("--budget-mib") if (1..=512).contains(&n) => c.budget = n * MIB,
                    Some("--warm-ms") if (1..=10000).contains(&n) => c.warm_ms = n,
                    Some("--timeout-ms") if (1..=600000).contains(&n) => c.timeout_ms = n,
                    _ => return Err("numeric value out of range".into()),
                }
            }
            Some("--mode") => match it.next().as_deref().and_then(|s| s.to_str()) {
                Some("window") => c.window = true,
                Some("exit") => c.window = false,
                _ => return Err("mode must be window or exit".into()),
            },
            _ => return Err(format!("unknown option: {:?}", a)),
        }
    }
    if !c.exe.is_absolute() || !c.exe.is_file() { return Err("provide an absolute path to an existing executable".into()); }
    if c.window && !cfg!(windows) && !c.prepare { return Err("window mode requires Windows".into()); }
    if !c.warming && (c.neighbors || !c.assets.is_empty()) { return Err("assets/neighbors require --warm or --prepare-only".into()); }
    if c.assets.iter().any(|p| !p.is_absolute() || !p.is_file()) { return Err("assets must be absolute existing file paths".into()); }
    Ok(c)
}
fn run(c: Config) -> Result<bool,String> {
    let all = Instant::now();
    let r = if c.warming {
        let p = candidates(&c.exe, &c.assets, c.neighbors);
        warm(&p, memory_budget(c.budget), Duration::from_millis(c.warm_ms))
    } else { WarmReport::default() };
    let ms = |d: Duration| d.as_secs_f64()*1000.0;
    let mut elapsed = None;
    let mut status = if c.prepare { "prepared" } else { "timeout" };
    if !c.prepare {
        let started = Instant::now();
        let mut child = Command::new(&c.exe).args(c.args)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn().map_err(|e| format!("launch failed: {e}"))?;
        let pid = child.id();
        loop {
            if let Some(exit) = child.try_wait().map_err(|e| e.to_string())? {
                if !c.window && exit.success() { status = "exited_ok"; elapsed = Some(started.elapsed()); }
                else { status = "exited_before_ready"; }
                break;
            }
            if c.window && has_visible_window(pid) { status = "first_visible_window"; elapsed = Some(started.elapsed()); break; }
            if started.elapsed() >= Duration::from_millis(c.timeout_ms) { break; }
            thread::sleep(Duration::from_millis(5));
        }
        // Never kill a user's application, even after a timeout.
    }
    let elapsed_json = elapsed.map(|d| format!("{:.3}",ms(d))).unwrap_or_else(|| "null".into());
    println!("{{\"schema_version\":1,\"warm_requested\":{},\"warm_files\":{},\"warm_bytes\":{},\"warm_errors\":{},\"budget_bytes\":{},\"warm_ms\":{:.3},\"launch_ms\":{},\"total_ms\":{:.3},\"status\":\"{}\"}}",
        c.warming,r.files,r.bytes,r.failed,r.budget,ms(r.elapsed),elapsed_json,ms(all.elapsed()),status);
    Ok(matches!(status, "prepared" | "exited_ok" | "first_visible_window"))
}
fn main() -> ExitCode {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.is_empty() || (args.len()==1 && args[0]=="--help") { println!("{HELP}"); return ExitCode::SUCCESS; }
    match parse(args).and_then(run) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(e) => { eprintln!("{e}\n{HELP}"); ExitCode::from(2) }
    }
}
