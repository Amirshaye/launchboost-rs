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

## Live Boost on Windows

The dashboard starts the monitor in the current session. The CLI and automated calibration use a separate path. No permanent service or auto-start registration is created.

- CPU utilization is estimated from deltas of Windows system times. At 65% or higher, the monitor checks for new processes, with a short hold to avoid oscillating at the threshold. The ordinary idle wait is 160 ms, the busy wait 50 ms. Missing, invalid or delayed measurements clear the contention gate; stale process scans cannot admit or renew leases.
- Candidates must be new and at most one second old. Launch tree candidates originate from the shell, the dashboard's parent, a recent foreground application or a recent eligible descendant. The experimental foreground fallback also checks a directly observed new foreground-window owner in a complete snapshot, with a matching creation timestamp and same logon; this covers brokered user-visible launches without relying on parent ancestry. It excludes direct dashboard children and may admit an exact process that was observed just before becoming foreground, only within the same one-second creation window. A bounded identity set disallows a second admission from either route. Established processes are never admitted by this fallback. Direct children of the dashboard are excluded. The process must match the dashboard’s Windows logon, session and elevation. Unknown or inaccessible processes are skipped.
- One to four normal-priority processes can receive Above Normal priority concurrently, capped at one per four available logical CPUs (minimum one). Root eligibility holds a live, same-user process handle and checks process creation order; exited or stale roots cannot authorize new launches. The monitor resolves eligible child chains in up to eight passes; the minimized dashboard polls UI five times less often (250 ms instead of 50 ms). Render Guard pauses new boosts and restores existing leases during CPU contention if established Adobe editing/encoding (including Photoshop, Audition, Illustrator and Lightroom), Blender, FFmpeg, Resolve or HandBrakeCLI process-name hints show at least 50% of one logical CPU in a recent sample (or initial measurement is pending). Dedicated exact-name aerender, aerendercore, FFmpeg and HandBrakeCLI workers receive the same sampled probation without waiting 20 seconds; ordinary editors retain the established-age rule. Names and CPU are only evidence of active processing, not a verified render. It never lowers their priority or changes their settings. Each change uses a live process handle. The monitor releases it on exit, requests restoration when contention subsides, or when the new process uses less than 10% of one CPU after a two-second probation (which never overrides missing/reset or over-delayed process CPU samples), with a 12-second hard cap on requested lease time or restores it on a normal shutdown. It respects a different current priority. Scheduling delays can extend the interval. A forced shutdown or crash can leave priority elevated until the application exits.
- This changes how CPU time is shared. It can temporarily delay background work and does not remove disk, network, GPU or server waits. Use Live Boost OFF to compare the same workload. The paired file-preparation chart does not measure Live Boost.

## What it does

* Reads explicitly authorized executable and optional asset files into the operating system's ordinary file cache, without executing them during preparation.
* Optionally discovers adjacent DLLs (no recursive scan).
* Bounded memory budget, per-file limit (16 MiB), file count (128), directory enumeration (2048), and cooperative time budget. On Windows the budget is also limited by available physical memory.
* Measures launch-to-first-visible-window or a sampled responsive titled window for the launched Windows PID, or successful exit time for command-line workloads. Measures preparation and whole-operation time separately.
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

If preparation happens synchronously at click time, it may **increase** total latency even if the later launch segment gets shorter. Prepare separately when appropriate. The adaptive mode learns whether inline cache preparation helped an explicitly calibrated application. It does not automatically monitor usage history, optimize every installed application, or change scheduling policies. The desktop Live Boost monitor is independent of this CLI path.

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
- Missing, invalid, expired (14 days), or configuration-mismatched profiles fall back to normal launch. A source/build-configuration revision also invalidates the profile, including different builds with the same release-candidate version; rerun calibration after an update. Profiles are local optimization hints, not cryptographic authentication.
- Windows exit timing now uses a native process-handle wait instead of 5 ms polling; small timings from v0.1 are not directly comparable.
- The calibration script allows manually measured game/menu readiness without automatically trusting human timings or closing games.

### Calibrate a trusted Windows application from the ZIP

Open PowerShell in the extracted folder; replace the example path with an installed application you trust. Choose a new output directory for each run.

```powershell
python .\calibrate.py --tool .\launchboost.exe --exe 'C:\Path\App.exe' --output benchmarks/app --mode window --pairs 8 --neighbors
.\launchboost.exe --auto benchmarks/app/launch.policy --mode window --neighbors -- 'C:\Path\App.exe'
```

On Windows, automatic calibration (window, responsive or exit) samples
750 ms of whole-system CPU activity independently before each timed arm.
An unavailable sample or more than 15 percentage points of pre-launch
spread aborts the run before the next start. Completed pairs and the
numeric load observations remain in the private output, but an incomplete
run creates no policy. This does not establish equal load throughout
startup. Manual timing and non-Windows calibration have no such gate.


Only run the second command if calibration created `launch.policy`. A disabled policy is a valid outcome. If working from a source checkout, replace `.\launchboost.exe` with `.\target\release\launchboost.exe`. When customizing `--timeout-ms`, use the same value in both commands.

For real games, use `--mode manual` and specify a consistent ready event. Human reaction and focus-switch delays are included; manual results never produce an automatic policy. For unattended calibration use `--mode exit` only with repeatable, side-effect-free commands. Close GUI applications between trials. Profiles bind executable and asset metadata, arguments, working directory, platform, timeout, resource settings and tool version; environment and hardware changes may still invalidate the result. Policies from earlier tool versions must be recalibrated. New adaptive policies are synced to a staging file before an atomic, no-overwrite hard link publishes the result. Output filesystems without hard-link support refuse policy creation; evidence remains available. A negative result is valid. No prediction or guaranteed improvement is claimed.

For automatic calibration, set `--timeout-ms` (1–600000 ms) to an appropriate readiness deadline. Each run preserves complete pairs in `paired.csv` and records its status, pair count, limits and decision in `calibration.json`; no usable `launch.policy` is published for cancelled or failed runs. If the summary is missing or not complete, do not train from that incomplete evidence. On failure the diagnostic omits the target command arguments. The script never closes a running application.

## Live Boost v0.2.8 measurements

Windows GitHub runner, 4 logical CPUs. A separate Python process launched the test programs with the dashboard minimized. Eight pairs per case, four in each order. The busy condition used four normal-priority compression workers. The other condition added no workers. The dashboard, targets and workers all start at Normal priority in both arms, matching typical desktop launches. The file cache was left alone.

The wall clock covers the external launch request through clean process exit. IDLE constructs, maps and updates an editor before exiting. PowerShell starts without a profile and exits. OpenTTD JGR 0.74.0 uses OpenGFX2, a fixed seed, new-game mode and two headless ticks. It does not measure first playable frame, menu or FPS. All totals include teardown. Positive paired change means faster with Live Boost.

| Added load | Workload | Median OFF | Median ON | Median paired change | Faster pairs | Trials with activity |
|---|---|---:|---:|---:|---:|---:|
| CPU | PowerShell | 560.49 ms | 202.92 ms | +63.25% | 8/8 | 8/8 |
| CPU | IDLE editor | 391.94 ms | 339.69 ms | +12.28% | 8/8 | 8/8 |
| CPU | OpenTTD JGR 0.74.0 | 943.57 ms | 772.11 ms | +17.54% | 8/8 | 8/8 |
| None | PowerShell | 129.42 ms | 129.76 ms | -0.10% | 4/8 | 0/8 |
| None | IDLE editor | 286.79 ms | 285.02 ms | +1.48% | 5/8 | 0/8 |
| None | OpenTTD JGR 0.74.0 | 556.44 ms | 564.77 ms | -1.40% | 2/8 | 0/8 |

[Raw samples including OS process lifetime](docs/live-v028.json) · [Windows run](https://github.com/Amirshaye/launchboost-rs/actions/runs/52119678577)

Run the **External Windows launches** workflow to repeat on a disposable runner. Activity counts are monitor-wide, not a guarantee of per-app speedup. The small samples describe this VM and workload only. CPU priority redistributes processor time and can delay competing work.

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

## Local automatic learning (opt-in)

The Windows dashboard's Auto Learn option stores paired calibration CSVs and
matching fingerprint decisions in a bounded local folder under LOCALAPPDATA.
Only complete matching measurement sets are learned. No app paths or launch
arguments appear in the evidence files, no telemetry leaves the machine, and
a latest invalid or disabled record never revives older evidence. The option
is off at each dashboard start. Opt in again to select saved local profiles;
the explicit profile picker still takes precedence.

## Observed process telemetry

Windows launch reports now include optional `process_counters` (CPU time,
I/O transfers and memory). Null denotes unavailable; these counters describe
only the exact process, not its children, GPU or physical disk. They are read
after the readiness timestamp. Telemetry UI shows up to ten matching local
calibration snapshots. The bundled offline Startup Analyzer sanitizes paths
and labels and separates all-in and launch-only evidence. Adobe comparison
tools use synthetic documents and do not claim a cold-start or standby benefit
until tested.

Live Boost also refuses to use a partial processor-group CPU sample on
multi-group Windows systems. Incomplete process snapshots and inaccessible
matching render hints fail conservatively rather than granting boosts.
Optional Auto Learn foreground suggestions remain memory-only and use
same-logon verified process handles. They never start an observed app.

The separate `benchmark_synthetic.py` tool uses a fixed synthetic CPU task
from ordinary process start to successful exit, with paired OFF versus live
boost, no added load and bounded competing workers. It records actual sampled
target priority and competing-process CPU time; it does not measure GUI or
Adobe readiness and must not be used to market real-PC acceleration. The
disposable Windows CI runs it; local CPU-load runs require explicit opt-in.


### Inline preparation resource guard (development)

The manual and evidence-enabled inline preparation path is distinct from
Smart Cache's idle arm. On Windows it now requires a valid physical-memory
and available-commit snapshot, preserves at least 1 GiB and 10% of physical
RAM, and refuses memory load of 90% or more. At most 1/16 of available RAM
is admitted. During bounded reads it rechecks the remaining budget at
100 ms intervals. If headroom disappears, the optional preparation stops
without closing any app; an ordinary requested launch still proceeds.
The JSON `warm_resource_stop` boolean and dashboard message distinguish
this from file-read errors; a resource-stopped trial cannot train an adaptive
policy. A reduced admitted budget is marked resource-stopped for manual
preparation and disables preparation entirely for a learned profile. A fresh
final reserve check is required even if every admitted byte was read. The
memory limits are conservative admission checks, not guarantees
about future application allocation. No memory cache is flushed.


On Windows, automatic window and responsive-window calibration uses
`--require-closed` (the guided dashboard always sets the same preflight).
It checks the exact local fixed-drive executable using read-only process
enumeration before preparation and immediately before spawning. A matching
existing process in any session or unverifiable matching name refuses the
trial; no process is closed. It does not guarantee cold OS cache or prevent
an external race after the final check. Exit-mode command workloads and
ordinary unrestricted launches preserve their existing behavior.
