# LaunchBoost RS — Windows App Launch Optimizer

[![Build](https://github.com/Amirshaye/launchboost-rs/actions/workflows/ci.yml/badge.svg)](https://github.com/Amirshaye/launchboost-rs/actions/workflows/ci.yml) [![MIT](https://img.shields.io/badge/license-MIT-blue)](LICENSE) [![Stars](https://img.shields.io/github/stars/Amirshaye/launchboost-rs?style=social)](https://github.com/Amirshaye/launchboost-rs/stargazers)

[English](README.md) · [فارسی](README.fa.md) · [Español](README.es.md) · [Français](README.fr.md) · [Deutsch](README.de.md) · [العربية](README.ar.md) · [Русский](README.ru.md) · [简体中文](README.zh.md) · [日本語](README.ja.md) · [Português](README.pt.md)

## Less waiting. More doing.

Want to open your favorite Windows apps faster? LaunchBoost RS measures startup time and helps you discover whether preparing application files in advance can speed up your own PC.

**[⬇ Download for Windows](https://github.com/Amirshaye/launchboost-rs/actions/workflows/ci.yml)** · **[⭐ GitHub](https://github.com/Amirshaye/launchboost-rs)** · [Technical guide & real benchmark results](TECHNICAL.md)

## Why try LaunchBoost?

- Measure how long your apps take to open.
- Prepare selected application files in advance.
- Compare before and after on your own hardware.
- Free, open source, built in Rust — no permanent system tweaks or background service.

## Get started

Open the latest [successful build](https://github.com/Amirshaye/launchboost-rs/actions/workflows/ci.yml), download the Windows artifact (GitHub sign-in may be required), and extract it. Open PowerShell in the extracted folder. Replace the example path with your app's executable; close the app between measurements.

```powershell
.\launchboost.exe --mode window -- "C:\Path\App.exe"
.\launchboost.exe --warm --mode window -- "C:\Path\App.exe"
```

Measure your launch first; then try preparation and compare. For games and advanced adaptive calibration, see the technical guide.

## Support the project

If LaunchBoost sounds useful, **give it a Star ⭐** on GitHub. Try it, share your measured results, suggest an improvement or contribute code. Every genuine test helps build a better tool for everyone.

**[⭐ Star on GitHub](https://github.com/Amirshaye/launchboost-rs)** · [Report feedback](https://github.com/Amirshaye/launchboost-rs/issues/new) · [Contribute](CONTRIBUTING.md)

---

Experimental command-line project. Results depend on the application and computer.

[Technical guide & real benchmark results](TECHNICAL.md) · [MIT](LICENSE)
