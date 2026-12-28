use launchboost::engine::{self, HELP};
use std::process::ExitCode;

fn run(c: engine::Config) -> Result<bool,String> {
    if c.is_fingerprint_query() {
        println!("{{\"fingerprint\":\"{:016x}\"}}",engine::profile_fingerprint(&c)?);
        Ok(true)
    } else if c.is_training() {
        println!("{}",engine::train(c)?);
        Ok(true)
    } else {
        let report=engine::execute(c)?;
        println!("{}",report.to_json());
        Ok(report.status.success())
    }
}
fn main() -> ExitCode {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.is_empty() || (args.len()==1 && (args[0]=="--help" || args[0]=="-h")) { println!("{HELP}"); return ExitCode::SUCCESS; }
    if args.len()==1 && (args[0]=="--version" || args[0]=="-V") { println!("LaunchBoost {}",env!("CARGO_PKG_VERSION"));return ExitCode::SUCCESS; }
    match engine::parse(args).and_then(run) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(e) => { eprintln!("{e}\n{HELP}"); ExitCode::from(2) }
    }
}
