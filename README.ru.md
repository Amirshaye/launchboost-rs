# LaunchBoost RS — Русский

[![Build and benchmark](https://github.com/Amirshaye/launchboost-rs/actions/workflows/ci.yml/badge.svg)](https://github.com/Amirshaye/launchboost-rs/actions/workflows/ci.yml) ![Rust](https://img.shields.io/badge/Rust-1.70%2B-orange) ![License](https://img.shields.io/badge/license-MIT-blue) ![Status](https://img.shields.io/badge/status-experimental-yellow)

[English](README.md) | [فارسی](README.fa.md) | [Español](README.es.md) | [Français](README.fr.md) | [Deutsch](README.de.md) | [العربية](README.ar.md) | [Русский](README.ru.md) | [简体中文](README.zh.md) | [日本語](README.ja.md) | [Português](README.pt.md)

> Экспериментальный профилировщик запуска приложений и подготовка кэша Windows на Rust без внешних зависимостей. Цель — измерять и уменьшать реальную задержку запуска.

```mermaid
flowchart LR
  A[Selected application] --> B{Cache preparation?}
  B -->|Yes| C[Bounded read-only prefetch]
  B -->|No| D[Launch]
  C --> D
  D --> E[Measure window or exit]
  E --> F[JSON / CSV]
```

## Возможности

Предварительное чтение EXE, выбранных файлов и соседних DLL без выполнения; ограничения объёма, времени и количества файлов; бюджет с учётом свободной ОЗУ Windows; измерение первого видимого окна или успешного завершения процесса; JSON и CSV. Без драйверов, внедрения кода, изменений реестра или античита, очистки кэша и принудительного завершения.

## Быстрый старт

Замените путь примера на доверенный локальный исполняемый файл. Режим подготовки только прогревает кэш, не запускает программу.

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

## Тесты и результаты

Windows Server 2025 (8 пар на сценарий, неконтролируемый смешанный/тёплый кэш). Положительное значение — улучшение, отрицательное — замедление. Полное время включает подготовку.

| Case | Baseline (ms) | Warm (ms) | Launch Δ | Total Δ |
| --- | ---: | ---: | ---: | ---: |
| Python + 32 MiB | 58.33 | 59.45 | −1.92% | −14.56% |
| cmd.exe | 11.83 | 11.90 | −0.61% | −3.42% |
| powershell.exe | 153.67 | 154.67 | −0.65% | −0.88% |
| whoami.exe | 12.31 | 12.01 | +2.43% | −1.67% |

[Raw benchmark logs & artifacts](https://github.com/Amirshaye/launchboost-rs/actions/runs/51998473139) · [MIT](LICENSE) · [Contributing](CONTRIBUTING.md)

## Ограничения

Прототип не гарантирует ускорения всех приложений. Первое видимое окно не равно полной готовности; игры, коммерческие графические программы и холодный старт на реальном оборудовании ещё не проверены. ОС может вытеснить кэш, синхронная подготовка может замедлить запуск. Обучения привычкам и фоновой службы пока нет. Используйте доверенные локальные файлы; ограничение времени чтения кооперативное. Полностью закрывайте приложение между тестами.

## Вклад и лицензия

MIT. Указывайте версии, оборудование, состояние кэша и воспроизводимые результаты; универсальное ускорение не заявляется.
