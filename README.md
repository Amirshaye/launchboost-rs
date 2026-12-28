# LaunchBoost RS — Windows App Launch Optimizer & Startup Benchmark

[![Download Windows x64](https://img.shields.io/badge/Download-Windows%20x64-0078D4?style=for-the-badge)](https://github.com/Amirshaye/launchboost-rs/releases)

[![Build](https://github.com/Amirshaye/launchboost-rs/actions/workflows/ci.yml/badge.svg)](https://github.com/Amirshaye/launchboost-rs/actions/workflows/ci.yml) [![MIT](https://img.shields.io/badge/license-MIT-blue)](LICENSE) [![Rust](https://img.shields.io/badge/Built%20with-Rust-orange)](Cargo.toml) [![Stars](https://img.shields.io/github/stars/Amirshaye/launchboost-rs?style=social)](https://github.com/Amirshaye/launchboost-rs/stargazers)

[English](README.md) · [فارسی](README.fa.md) · [Español](README.es.md) · [Français](README.fr.md) · [Deutsch](README.de.md) · [العربية](README.ar.md) · [Русский](README.ru.md) · [简体中文](README.zh.md) · [日本語](README.ja.md) · [Português](README.pt.md)

## Less waiting. More doing.

**Live Boost works while LaunchBoost is minimized.** Open your apps and games as usual. When the CPU is busy, eligible new launches get a temporary priority boost. No app list or setup per game. You can also measure startup times and compare file caching manually.

**[⬇ Windows x64 releases — verified downloads](https://github.com/Amirshaye/launchboost-rs/releases)** · [Releases](https://github.com/Amirshaye/launchboost-rs/releases) · **[⭐ GitHub](https://github.com/Amirshaye/launchboost-rs)** · [Technical guide & real benchmark results](TECHNICAL.md)

**Start with the desktop app:** extract the ZIP and double-click `launchboost-gui.exe`. No Python or terminal is required. [Desktop guide](GUI.md). · [See the Windows interface](GUI.md#actual-windows-interface)

![Actual v0.3.1-rc.1 native Windows interface — telemetry dashboard, not a released build](docs/launchboost-v0.3.1-window.png)

Development screenshot from the [native verification run](https://github.com/Amirshaye/launchboost-rs/actions/runs/52227609906); not a speed claim.

## Why try LaunchBoost?

| Feature | What it does for you |
| :--- | :--- |
| Live Boost | Minimize the dashboard and start apps normally. Under CPU contention, eligible launches get temporary Above Normal priority, capped at 12 seconds and released when CPU demand subsides. |
| App startup profiler | Measure the first visible window, responsive-window proxy or process exit. |
| On-demand file prefetching | Prepare selected application files using the Windows file cache. |
| Before-and-after benchmarks | Compare launch-only and total time on your own hardware. |
| Adaptive launch mode | Use a locally calibrated profile to decide when preparation is worth trying. |
| Render Guard | Pause LaunchBoost-owned priority boosts during observed activity in established creative workloads. |
| Performance Dashboard | Inspect matching local calibration history and available process counters. |
| Smart Standby / Smart Cache | Experimental, explicitly armed, resource-gated preparation; never starts at login or kills apps. |
| Auto Learn | Opt in to matching local calibration and session-only foreground suggestions. |
| Lightweight native Rust tools | No permanent system tweaks, kernel driver or background service. |

## Get started

Choose a published Windows x64 release from Releases (development branches are not downloads), extract it, and double-click `launchboost-gui.exe` for the desktop interface. Follow `QUICKSTART.txt`; for CLI examples below, open PowerShell in the extracted folder. Close the target completely between measurements. No installer required.

```powershell
.\launchboost.exe --mode window -- "C:\Path\App.exe"
.\launchboost.exe --warm --mode window -- "C:\Path\App.exe"
```

Measure your launch first; then try preparation and compare repeated runs, including preparation time. For games and advanced adaptive calibration, see the [technical guide](TECHNICAL.md#v02-evidence-gated-adaptive-mode).

## Who is it for?

- **Windows users:** discover which applications benefit from cache preparation.
- **PC gamers:** investigate game startup times using a consistent, manually measured menu-ready event.
- **Developers and performance enthusiasts:** compare application launch timing and export reproducible benchmark results.

## Frequently asked questions

**Does it speed up Windows boot time?**  
LaunchBoost focuses on individual app launches, not Windows boot.

**Does it modify my apps or games?**  
No. Cache preparation reads selected files without modifying them or installing a kernel driver.

**How do I know whether it improves launch speed?**  
Repeat comparable baseline and prepared launches on your own PC. Results depend on the application and hardware. See the [measured benchmark results](TECHNICAL.md#first-measured-results-v01).

## Support the project

If LaunchBoost sounds useful, **give it a Star ⭐** on GitHub. Try it, share your measured results, suggest an improvement or contribute code. Every genuine test helps build a better tool for everyone.

**[⭐ Star on GitHub](https://github.com/Amirshaye/launchboost-rs)** · [Report feedback](https://github.com/Amirshaye/launchboost-rs/issues/new) · [Contribute](CONTRIBUTING.md)

**[Share an actual benchmark report](https://github.com/Amirshaye/launchboost-rs/issues/new?template=benchmark-report.md)** — faster, unchanged, and slower results are equally useful.

---

Experimental desktop and command-line project. Results depend on the application and computer.

[Technical guide & real benchmark results](TECHNICAL.md) · [MIT](LICENSE)

[Code signing policy](CODE_SIGNING.md) · [Privacy policy](PRIVACY.md)

## v0.3.0 feature preview

Seven implemented feature areas are described in [CHANGELOG.md](CHANGELOG.md)
and [GUI.md](GUI.md). This is a **pre-release**, not a claim of faster Adobe
launches. Native correctness is tested on hosted Windows; actual Adobe
document readiness, standby reuse and file-preparation effectiveness require
independent measurement on the target machine. Synthetic CPU-contention
tests are diagnostic only. The previous [v0.2.9 download](https://github.com/Amirshaye/launchboost-rs/releases/tag/v0.2.9)
remains available.
