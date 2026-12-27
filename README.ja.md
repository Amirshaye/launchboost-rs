# LaunchBoost RS — Windows アプリ起動最適化ツール

[![Download Windows x64](https://img.shields.io/badge/Download-Windows%20x64-0078D4?style=for-the-badge)](https://github.com/Amirshaye/launchboost-rs/releases/download/v0.2.9/LaunchBoost-Windows-x64.zip)

[![Build](https://github.com/Amirshaye/launchboost-rs/actions/workflows/ci.yml/badge.svg)](https://github.com/Amirshaye/launchboost-rs/actions/workflows/ci.yml) [![MIT](https://img.shields.io/badge/license-MIT-blue)](LICENSE) [![Stars](https://img.shields.io/github/stars/Amirshaye/launchboost-rs?style=social)](https://github.com/Amirshaye/launchboost-rs/stargazers)

[English](README.md) · [فارسی](README.fa.md) · [Español](README.es.md) · [Français](README.fr.md) · [Deutsch](README.de.md) · [العربية](README.ar.md) · [Русский](README.ru.md) · [简体中文](README.zh.md) · [日本語](README.ja.md) · [Português](README.pt.md)

## 待ち時間を減らして、やりたいことに集中。

**LaunchBoost を開いて最小化します。** アプリやゲームはいつもどおりに起動してください。CPU の負荷が高いとき、Live Boost が対象となる新しいプロセスの優先度を一時的に引き上げます。個別の登録は不要です。

**[⬇ Windows 版をダウンロード — v0.2.9 (x64)](https://github.com/Amirshaye/launchboost-rs/releases/download/v0.2.9/LaunchBoost-Windows-x64.zip)** · [Releases](https://github.com/Amirshaye/launchboost-rs/releases) · **[⭐ GitHub](https://github.com/Amirshaye/launchboost-rs)** · [技術ガイドと実測ベンチマーク](TECHNICAL.md)

**デスクトップアプリを起動:** ZIP を展開し、`launchboost-gui.exe` をダブルクリックしてください。Python やターミナルは不要です。[デスクトップガイド](GUI.md)。 · [Windows の画面を見る](GUI.md#actual-windows-interface)

![LaunchBoost RS v0.2.9 — Live Boost](docs/launchboost-v0.2.9-window.png)

## 試すメリット

- アプリの起動時間を計測。
- 選択したアプリのファイルを事前に準備。
- 自分の PC で前後の結果を比較。
- 無料・オープンソース・Rust 製。恒久的なシステム変更や常駐サービスなし。

## はじめ方

上のリンクから Windows x64 ZIP をダウンロードして展開します。フォルダで PowerShell を開き、パスを変更し、試行の間にアプリを終了してください。

```powershell
.\launchboost.exe --mode window -- "C:\Path\App.exe"
.\launchboost.exe --warm --mode window -- "C:\Path\App.exe"
```

通常起動を測定し、次に事前準備を試して比較します。ゲームや適応型の調整は技術ガイドをご覧ください。

## プロジェクトを応援

便利だと思ったら、**GitHub で Star ⭐ をお願いします**。実測結果の共有、提案、コードへの貢献も歓迎します。

**[⭐ Star on GitHub](https://github.com/Amirshaye/launchboost-rs)** · [フィードバック](https://github.com/Amirshaye/launchboost-rs/issues/new) · [貢献する](CONTRIBUTING.md)

---

実験的なコマンドラインプロジェクトです。結果は PC とアプリによって異なります。

[技術ガイドと実測ベンチマーク](TECHNICAL.md) · [MIT](LICENSE)

[Code signing policy](CODE_SIGNING.md) · [Privacy policy](PRIVACY.md)
