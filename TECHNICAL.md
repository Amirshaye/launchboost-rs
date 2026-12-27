# LaunchBoost RS

[![Build and benchmark](https://github.com/Amirshaye/launchboost-rs/actions/workflows/ci.yml/badge.svg)](https://github.com/Amirshaye/launchboost-rs/actions/workflows/ci.yml) ![Rust](https://img.shields.io/badge/Rust-1.70%2B-orange) ![License](https://img.shields.io/badge/license-MIT-blue) ![Status](https://img.shields.io/badge/status-experimental-yellow)

[English](README.md) | [فارسی](README.fa.md) | [Español](README.es.md) | [Français](README.fr.md) | [Deutsch](README.de.md) | [العربية](README.ar.md) | [Русский](README.ru.md) | [简体中文](README.zh.md) | [日本語](README.ja.md) | [Português](README.pt.md)

An experimental, dependency-free Rust **application launch profiler and opt-in cache preparation engine** for Windows. The portable exit-mode benchmark also runs on Linux/macOS.

```mermaid
flowchart LR
  A[Selected application] --> B{Cache preparation?}
  B -->|Yes| C[Bounded read-only prefetch]
  B -->|No| D[Launch]
  C --> D
  D --> E[Measure window or exit]
  E --> F[JSON / CSV]
```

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

Replace the executable path with your own trusted locally installed program. The program is launched with its normal privileges and inherited environment. For applications that expect files relative to their own directory, pass `--cwd "C:\Path\AppFolder"` (an existing absolute directory). Windows requires a real `.exe` or `.com`, not a shortcut or script.

```powershell
.\target\release\launchboost.exe --mode window -- "C:\Path\App.exe"
.\target\release\launchboost.exe --warm --neighbors --mode window -- "C:\Path\App.exe"
.\target\release\launchboost.exe --prepare-only --neighbors -- "C:\Path\App.exe"
```

A prepare-only operation reports `no_files_prepared` (exit code 1) if it read zero bytes; `warm_applied` distinguishes actual reads from a warm request or policy decision. The operating system may still evict cached pages. Repeat with the application fully closed between trials. First visible window is only a proxy for readiness; splash windows, app launchers, single-instance apps, and child processes can invalidate the measurement. For a game, measure the actual independently verifiable menu-ready event manually and do not use this window proxy as gameplay readiness. The tool never modifies an app or game. Don't try warming protected files or circumventing anti-cheat.

Optional `--asset ABSOLUTE_FILE` flags explicitly add known startup assets. Use `--budget-mib`, `--warm-ms`, and `--timeout-ms` to bound work. Use local trusted files and avoid network shares; synchronous reads may overrun the cooperative time deadline. The budget counts requested successful read bytes, not guaranteed cached bytes. Windows may evict them immediately. The launcher does not forcibly close apps on timeouts.

If preparation happens synchronously at click time, it may **increase** total latency even if the later launch segment gets shorter. Prepare separately when appropriate. The adaptive mode learns whether inline cache preparation helped an explicitly calibrated application. It does not automatically monitor usage history, optimize every installed application, or change scheduling policies.

## Verify and benchmark

### From the downloaded Windows ZIP

Extract the entire archive and open PowerShell in the extracted folder.
Python 3 is optional: it is only needed for the bundled benchmark and calibration scripts.

```powershell
.\launchboost.exe --version
python .\benchmark.py --tool .\launchboost.exe --pairs 8
```

### From a source checkout (developers)

The smoke test is included in the repository, not the portable ZIP.
Build with `cargo build --release --locked` before running:

```powershell
python smoke_test.py target/release/launchboost.exe
python benchmark.py --tool target/release/launchboost.exe --pairs 8
```

On Linux/macOS omit the .exe suffix. Each default benchmark run writes its own new subdirectory under `benchmarks/`; use `--output` with a new directory to name a run. Previous results are preserved. Output includes the executable SHA-256, tool version, start time, raw paired observations, medians, launch-only and end-to-end changes. The paired summary separates baseline-first from warm-first trials to reveal order effects; each subgroup includes median paired savings and wins. Positive savings do not, by themselves, prove a repeatable speedup; positive improvement means lower latency. Mixed/warm cache trials do not simulate a reboot-cleared cache. The Windows benchmark uses real installed command-line programs when available and a Python workload reading 32 MiB; none is a game or GUI app. GitHub-hosted VM results are **not** representative of a gaming PC. No universal speedup is claimed. Test games and commercial GUI apps on a real machine with repeated comparable runs, independent readiness criteria, and separately measured prewarming costs.

The project is an AI-assisted prototype, MIT licensed. See CONTRIBUTING.md.

## v0.2: evidence-gated adaptive mode

- Train on at least eight real paired baseline/boost runs.
- Enable inline preparation only when at least 75% of pairs improve, median savings are at least 10 ms and 5%, total savings across all pairs are positive, and no severe regression occurs. The net saving is the sum of baseline minus prepared end-to-end times, including preparation. Guided calibration rejects prepared trials with zero bytes or read errors.
- Missing, invalid, expired (14 days), or configuration-mismatched profiles fall back to normal launch. Profiles are local optimization hints, not cryptographic authentication.
- Windows exit timing now uses a native process-handle wait instead of 5 ms polling; small timings from v0.1 are not directly comparable.
- The calibration script allows manually measured game/menu readiness without automatically trusting human timings or closing games.

### Calibrate a trusted Windows application from the ZIP

Open PowerShell in the extracted folder; replace the example path with an installed application you trust. Choose a new output directory for each run.

```powershell
python .\calibrate.py --tool .\launchboost.exe --exe 'C:\Path\App.exe' --output benchmarks/app --mode window --pairs 8 --neighbors
.\launchboost.exe --auto benchmarks/app/launch.policy --mode window --neighbors -- 'C:\Path\App.exe'
```

Only run the second command if calibration created `launch.policy`. A disabled policy is a valid outcome. If working from a source checkout, replace `.\launchboost.exe` with `.\target\release\launchboost.exe`. When customizing `--timeout-ms`, use the same value in both commands.

For real games, use `--mode manual` and specify a consistent ready event. Human reaction and focus-switch delays are included; manual results never produce an automatic policy. For unattended calibration use `--mode exit` only with repeatable, side-effect-free commands. Close GUI applications between trials. Profiles bind executable and asset metadata, arguments, working directory, platform, timeout, resource settings and tool version; environment and hardware changes may still invalidate the result. Policies from earlier tool versions must be recalibrated. A negative result is valid. No prediction or guaranteed improvement is claimed.

For automatic calibration, set `--timeout-ms` (1–600000 ms) to an appropriate readiness deadline. Each run preserves complete pairs in `paired.csv` and records its status, pair count, limits and decision in `calibration.json`; no usable `launch.policy` is published for cancelled or failed runs. If the summary is missing or not complete, do not train from that incomplete evidence. On failure the diagnostic omits the target command arguments. The script never closes a running application.

## First measured results (v0.1)

Windows Server 2025, eight paired trials per workload; uncontrolled mixed/warm cache. Positive means shorter latency, negative means slower. Total includes cache preparation. No reproducible end-to-end acceleration was observed in these four scenarios.

| Case | Baseline (ms) | Warm (ms) | Launch Δ | Total Δ |
| --- | ---: | ---: | ---: | ---: |
| Python + 32 MiB | 58.33 | 59.45 | −1.92% | −14.56% |
| cmd.exe | 11.83 | 11.90 | −0.61% | −3.42% |
| powershell.exe | 153.67 | 154.67 | −0.65% | −0.88% |
| whoami.exe | 12.31 | 12.01 | +2.43% | −1.67% |

[Raw benchmark logs & artifacts](https://github.com/Amirshaye/launchboost-rs/actions/runs/51998473139) · [MIT](LICENSE) · [Contributing](CONTRIBUTING.md)

Exit and window-mode deadlines include process creation time. Readiness must be observed before the deadline; OS scheduling and process creation can delay return, so this is a cooperative timeout rather than an interruption guarantee. Timed-out applications continue to run.
