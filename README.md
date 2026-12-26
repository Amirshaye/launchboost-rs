# LaunchBoost RS

An experimental, dependency-free Rust **application launch profiler and opt-in cache preparation engine** for Windows. The portable exit-mode benchmark also runs on Linux/macOS.

## What it does

* Reads explicitly authorized executable and optional asset files into the operating system's ordinary file cache, without executing them during preparation.
* Optionally discovers adjacent DLLs (no recursive scan).
* Bounded memory budget, per-file limit (16 MiB), file count (128), directory enumeration (2048), and cooperative time budget. On Windows the budget is also limited by available physical memory.
* Measures launch-to-first-visible-window for the launched Windows PID, or successful exit time for command-line workloads. Measures preparation and whole-operation time separately.
* Machine-readable JSON and reproducible paired baseline/boost benchmarks with raw CSV samples.
* No kernel driver, process injection, anti-cheat modification, cache flushing, registry changes, forced process termination, or always-on background service.

## Build

Rust 1.70 or later.

```sh
cargo build --release --locked
cargo test --locked
cargo clippy --locked --all-targets
```

## Windows examples (PowerShell)

Replace the executable path with your own trusted locally installed program. The program is launched with its normal privileges and inherited environment.

```powershell
.\target\release\launchboost.exe --mode window -- "C:\Path\App.exe"
.\target\release\launchboost.exe --warm --neighbors --mode window -- "C:\Path\App.exe"
.\target\release\launchboost.exe --prepare-only --neighbors -- "C:\Path\App.exe"
```

Repeat with the application fully closed between trials. First visible window is only a proxy for readiness; splash windows, app launchers, single-instance apps, and child processes can invalidate the measurement. For a game, measure the actual independently verifiable menu-ready event manually and do not use this window proxy as gameplay readiness. The tool never modifies an app or game. Don't try warming protected files or circumventing anti-cheat.

Optional `--asset ABSOLUTE_FILE` flags explicitly add known startup assets. Use `--budget-mib`, `--warm-ms`, and `--timeout-ms` to bound work. Use local trusted files and avoid network shares; synchronous reads may overrun the cooperative time deadline. The budget counts requested successful read bytes, not guaranteed cached bytes. Windows may evict them immediately. The launcher does not forcibly close apps on timeouts.

If preparation happens synchronously at click time, it may **increase** total latency even if the later launch segment gets shorter. Prepare separately when appropriate. This prototype does not yet learn usage history, automatically optimize every installed application, or change scheduling policies.

## Verify and benchmark

```powershell
python smoke_test.py target/release/launchboost.exe
python benchmark.py --tool target/release/launchboost.exe --pairs 8
```

On Linux/macOS omit the .exe suffix. Output includes raw paired observations, medians, launch-only and end-to-end changes; positive improvement means lower latency. Mixed/warm cache trials do not simulate a reboot-cleared cache. The Windows benchmark uses real installed command-line programs when available and a Python workload reading 32 MiB; none is a game or GUI app. GitHub-hosted VM results are **not** representative of a gaming PC. No universal speedup is claimed. Test games and commercial GUI apps on a real machine with repeated comparable runs, independent readiness criteria, and separately measured prewarming costs.

The project is an AI-assisted prototype, MIT licensed. See CONTRIBUTING.md.
