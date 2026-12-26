# LaunchBoost RS — Deutsch

[![Build and benchmark](https://github.com/Amirshaye/launchboost-rs/actions/workflows/ci.yml/badge.svg)](https://github.com/Amirshaye/launchboost-rs/actions/workflows/ci.yml) ![Rust](https://img.shields.io/badge/Rust-1.70%2B-orange) ![License](https://img.shields.io/badge/license-MIT-blue) ![Status](https://img.shields.io/badge/status-experimental-yellow)

[English](README.md) | [فارسی](README.fa.md) | [Español](README.es.md) | [Français](README.fr.md) | [Deutsch](README.de.md) | [العربية](README.ar.md) | [Русский](README.ru.md) | [简体中文](README.zh.md) | [日本語](README.ja.md) | [Português](README.pt.md)

> Experimenteller Anwendungsstart-Profiler und Cache-Vorbereitung für Windows, in Rust ohne externe Abhängigkeiten. Ziel ist die messbare Verringerung realer Startlatenz.

```mermaid
flowchart LR
  A[Selected application] --> B{Cache preparation?}
  B -->|Yes| C[Bounded read-only prefetch]
  B -->|No| D[Launch]
  C --> D
  D --> E[Measure window or exit]
  E --> F[JSON / CSV]
```

## Funktionen

Vorauslesen der EXE, ausgewählter Dateien und benachbarter DLLs ohne deren Ausführung; Begrenzung von Datenmenge, Zeit und Dateizahl; Budget anhand freien RAMs unter Windows; Messung des ersten sichtbaren Fensters oder erfolgreichen Prozessendes; JSON- und CSV-Berichte. Keine Treiber, Code-Injektion, Registry- oder Anti-Cheat-Änderungen, Cache-Leerung oder erzwungene Prozessbeendigung.

## Schnellstart

Beispielpfad durch eine vertrauenswürdige lokale EXE ersetzen. Der Vorbereitungsmodus wärmt lediglich den Cache auf.

```powershell
cargo build --release --locked
.\target\release\launchboost.exe --mode window -- "C:\Path\App.exe"
.\target\release\launchboost.exe --warm --neighbors --mode window -- "C:\Path\App.exe"
.\target\release\launchboost.exe --prepare-only --neighbors -- "C:\Path\App.exe"
```
```powershell
cargo test --locked
cargo clippy --locked --all-targets
python smoke_test.py target/release/launchboost.exe
python benchmark.py --tool target/release/launchboost.exe --pairs 8
```

## Tests und Ergebnisse

Windows Server 2025 (8 Paare pro Fall, unkontrollierter gemischter/warmer Cache). Positive Werte bedeuten Verbesserung, negative eine Verlangsamung. Gesamtzeit enthält die Vorbereitung.

| Case | Baseline (ms) | Warm (ms) | Launch Δ | Total Δ |
| --- | ---: | ---: | ---: | ---: |
| Python + 32 MiB | 58.33 | 59.45 | −1.92% | −14.56% |
| cmd.exe | 11.83 | 11.90 | −0.61% | −3.42% |
| powershell.exe | 153.67 | 154.67 | −0.65% | −0.88% |
| whoami.exe | 12.31 | 12.01 | +2.43% | −1.67% |

[Raw benchmark logs & artifacts](https://github.com/Amirshaye/launchboost-rs/actions/runs/51998473139) · [MIT](LICENSE) · [Contributing](CONTRIBUTING.md)

## Einschränkungen

Experimenteller Prototyp ohne Garantie, alle Programme zu beschleunigen. Ein sichtbares Fenster bedeutet nicht vollständige Einsatzbereitschaft; Spiele, kommerzielle GUI-Programme und Kaltstarts auf realer Hardware wurden noch nicht getestet. Das Betriebssystem kann Cache-Daten verdrängen, synchrone Vorbereitung kann den Start verzögern. Noch kein Nutzungslernen oder Hintergrunddienst. Nur vertrauenswürdige lokale Dateien verwenden; Zeitlimit gilt kooperativ. Anwendung zwischen Versuchen vollständig schließen.

## Mitwirkung und Lizenz

MIT. Änderungen mit Softwareversionen, Hardware, Cachezustand und reproduzierbaren Ergebnissen belegen; keine universelle Beschleunigung versprochen.
