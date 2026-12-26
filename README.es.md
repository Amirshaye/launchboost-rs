# LaunchBoost RS — Español

[![Build and benchmark](https://github.com/Amirshaye/launchboost-rs/actions/workflows/ci.yml/badge.svg)](https://github.com/Amirshaye/launchboost-rs/actions/workflows/ci.yml) ![Rust](https://img.shields.io/badge/Rust-1.70%2B-orange) ![License](https://img.shields.io/badge/license-MIT-blue) ![Status](https://img.shields.io/badge/status-experimental-yellow)

[English](README.md) | [فارسی](README.fa.md) | [Español](README.es.md) | [Français](README.fr.md) | [Deutsch](README.de.md) | [العربية](README.ar.md) | [Русский](README.ru.md) | [简体中文](README.zh.md) | [日本語](README.ja.md) | [Português](README.pt.md)

> Perfilador de inicio de aplicaciones y motor experimental de preparación de caché para Windows, escrito en Rust sin dependencias externas. El objetivo es medir y reducir la latencia real, no aplicar ajustes cosméticos.

```mermaid
flowchart LR
  A[Selected application] --> B{Cache preparation?}
  B -->|Yes| C[Bounded read-only prefetch]
  B -->|No| D[Launch]
  C --> D
  D --> E[Measure window or exit]
  E --> F[JSON / CSV]
```

## Características

Lectura anticipada del ejecutable, archivos elegidos y DLL vecinas sin ejecutarlos; límites de bytes, tiempo y archivos; presupuesto adaptado a la RAM libre en Windows; medición de la primera ventana visible o de la finalización correcta; informes JSON y CSV. Sin controladores, inyección, cambios de registro o antitrampas, vaciado de caché ni cierre forzado.

## Inicio rápido

Sustituye la ruta de ejemplo por un ejecutable local de confianza. El modo de preparación solo calienta la caché y no inicia el programa.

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

## Pruebas y resultados

Windows Server 2025 (8 pares por caso, caché no controlada, mixta/caliente). Un valor positivo indica mejora; uno negativo, más demora. El tiempo total incluye la preparación.

| Case | Baseline (ms) | Warm (ms) | Launch Δ | Total Δ |
| --- | ---: | ---: | ---: | ---: |
| Python + 32 MiB | 58.33 | 59.45 | −1.92% | −14.56% |
| cmd.exe | 11.83 | 11.90 | −0.61% | −3.42% |
| powershell.exe | 153.67 | 154.67 | −0.65% | −0.88% |
| whoami.exe | 12.31 | 12.01 | +2.43% | −1.67% |

[Raw benchmark logs & artifacts](https://github.com/Amirshaye/launchboost-rs/actions/runs/51998473139) · [MIT](LICENSE) · [Contributing](CONTRIBUTING.md)

## Limitaciones

Prototipo sin garantía de acelerar todas las aplicaciones. La primera ventana no equivale a estar totalmente listo; aún no se han probado juegos, aplicaciones gráficas comerciales ni arranques en frío en hardware real. El sistema puede expulsar la caché y la preparación síncrona puede ralentizar el inicio. Aún no hay aprendizaje automático de uso ni servicio de fondo. Usa archivos locales de confianza; el límite de lectura es cooperativo. Cierra completamente la aplicación entre pruebas.

## Contribución y licencia

MIT. Los cambios deben incluir versiones, hardware, estado de caché y resultados reproducibles; no afirmamos una aceleración universal.
