# LaunchBoost RS — Windows-Startoptimierer für Anwendungen

[![Download Windows x64](https://img.shields.io/badge/Download-Windows%20x64-0078D4?style=for-the-badge)](https://github.com/Amirshaye/launchboost-rs/releases/download/v0.2.9/LaunchBoost-Windows-x64.zip)

[![Build](https://github.com/Amirshaye/launchboost-rs/actions/workflows/ci.yml/badge.svg)](https://github.com/Amirshaye/launchboost-rs/actions/workflows/ci.yml) [![MIT](https://img.shields.io/badge/license-MIT-blue)](LICENSE) [![Stars](https://img.shields.io/github/stars/Amirshaye/launchboost-rs?style=social)](https://github.com/Amirshaye/launchboost-rs/stargazers)

[English](README.md) · [فارسی](README.fa.md) · [Español](README.es.md) · [Français](README.fr.md) · [Deutsch](README.de.md) · [العربية](README.ar.md) · [Русский](README.ru.md) · [简体中文](README.zh.md) · [日本語](README.ja.md) · [Português](README.pt.md)

## Weniger warten. Mehr erledigen.

**LaunchBoost öffnen und minimieren.** Starten Sie Programme und Spiele wie gewohnt. Bei hoher CPU-Auslastung gibt Live Boost geeigneten neuen Prozessen kurzzeitig mehr Priorität. Eine Liste der Anwendungen ist nicht nötig.

**[⬇ Für Windows herunterladen — v0.2.9 (x64)](https://github.com/Amirshaye/launchboost-rs/releases/download/v0.2.9/LaunchBoost-Windows-x64.zip)** · [Releases](https://github.com/Amirshaye/launchboost-rs/releases) · **[⭐ GitHub](https://github.com/Amirshaye/launchboost-rs)** · [Technischer Leitfaden und echte Benchmarks](TECHNICAL.md)

**Desktop-App starten:** ZIP-Datei entpacken und `launchboost-gui.exe` doppelklicken. Python oder ein Terminal sind nicht erforderlich. [Desktop-Anleitung](GUI.md). · [Windows-Oberfläche ansehen](GUI.md#actual-windows-interface)

![LaunchBoost RS v0.2.9 — Live Boost](docs/launchboost-v0.2.9-window.png)

## Warum ausprobieren?

- Startzeit messen.
- Dateien ausgewählter Programme vorbereiten.
- Vorher und nachher vergleichen.
- Kostenlos, quelloffen, in Rust; keine dauerhaften Systemänderungen oder Hintergrunddienste.

## Schnellstart

Laden Sie die Windows-x64-ZIP-Datei oben herunter und entpacken Sie sie. Öffnen Sie PowerShell im Ordner, ersetzen Sie den Beispielpfad und schließen Sie das Programm zwischen Tests.

```powershell
.\launchboost.exe --mode window -- "C:\Path\App.exe"
.\launchboost.exe --warm --mode window -- "C:\Path\App.exe"
```

Zuerst messen, dann Vorbereitung testen und vergleichen. Informationen zu Spielen und adaptiver Kalibrierung stehen im technischen Leitfaden.

## Projekt unterstützen

Wenn Sie das Projekt nützlich finden, **geben Sie ihm einen Stern ⭐ auf GitHub**. Teilen Sie Messungen, schlagen Sie Verbesserungen vor oder helfen Sie beim Code.

**[⭐ Star on GitHub](https://github.com/Amirshaye/launchboost-rs)** · [Feedback senden](https://github.com/Amirshaye/launchboost-rs/issues/new) · [Mitwirken](CONTRIBUTING.md)

---

Experimentelles Kommandozeilenprojekt; Ergebnisse hängen vom PC und Programm ab.

[Technischer Leitfaden und echte Benchmarks](TECHNICAL.md) · [MIT](LICENSE)

[Code signing policy](CODE_SIGNING.md) · [Privacy policy](PRIVACY.md)
