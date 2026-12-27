# LaunchBoost RS — Оптимизатор запуска приложений Windows

[![Download Windows x64](https://img.shields.io/badge/Download-Windows%20x64-0078D4?style=for-the-badge)](https://github.com/Amirshaye/launchboost-rs/releases/download/v0.2.9/LaunchBoost-Windows-x64.zip)

[![Build](https://github.com/Amirshaye/launchboost-rs/actions/workflows/ci.yml/badge.svg)](https://github.com/Amirshaye/launchboost-rs/actions/workflows/ci.yml) [![MIT](https://img.shields.io/badge/license-MIT-blue)](LICENSE) [![Stars](https://img.shields.io/github/stars/Amirshaye/launchboost-rs?style=social)](https://github.com/Amirshaye/launchboost-rs/stargazers)

[English](README.md) · [فارسی](README.fa.md) · [Español](README.es.md) · [Français](README.fr.md) · [Deutsch](README.de.md) · [العربية](README.ar.md) · [Русский](README.ru.md) · [简体中文](README.zh.md) · [日本語](README.ja.md) · [Português](README.pt.md)

## Меньше ожидания. Больше дела.

**Откройте LaunchBoost и сверните окно.** Запускайте приложения и игры как обычно. При высокой нагрузке на процессор Live Boost ненадолго повышает приоритет подходящих новых процессов. Добавлять программы по одной не нужно.

**[⬇ Скачать для Windows — v0.2.9 (x64)](https://github.com/Amirshaye/launchboost-rs/releases/download/v0.2.9/LaunchBoost-Windows-x64.zip)** · [Releases](https://github.com/Amirshaye/launchboost-rs/releases) · **[⭐ GitHub](https://github.com/Amirshaye/launchboost-rs)** · [Техническое руководство и реальные тесты](TECHNICAL.md)

**Запуск графического приложения:** распакуйте ZIP и дважды щёлкните `launchboost-gui.exe`. Python и терминал не нужны. [Руководство по интерфейсу](GUI.md). · [Посмотреть интерфейс Windows](GUI.md#actual-windows-interface)

![LaunchBoost RS v0.2.9 — Live Boost](docs/launchboost-v0.2.9-window.png)

## Зачем попробовать?

- Измеряйте время запуска.
- Подготавливайте файлы выбранных приложений.
- Сравнивайте результаты до и после.
- Бесплатно, с открытым кодом на Rust, без постоянных изменений системы и фоновой службы.

## Быстрый старт

Скачайте ZIP для Windows x64 по ссылке выше и распакуйте. Откройте PowerShell в папке, замените путь и закрывайте приложение между измерениями.

```powershell
.\launchboost.exe --mode window -- "C:\Path\App.exe"
.\launchboost.exe --warm --mode window -- "C:\Path\App.exe"
```

Сначала измерьте запуск, затем попробуйте подготовку и сравните. Для игр и адаптивной калибровки смотрите техническое руководство.

## Поддержите проект

Если проект полезен, **поставьте звезду ⭐ на GitHub**. Попробуйте его, поделитесь замерами, предложите улучшения или помогите с кодом.

**[⭐ Star on GitHub](https://github.com/Amirshaye/launchboost-rs)** · [Обратная связь](https://github.com/Amirshaye/launchboost-rs/issues/new) · [Участие](CONTRIBUTING.md)

---

Экспериментальный проект командной строки; результаты зависят от ПК и приложения.

[Техническое руководство и реальные тесты](TECHNICAL.md) · [MIT](LICENSE)

[Code signing policy](CODE_SIGNING.md) · [Privacy policy](PRIVACY.md)
