# LaunchBoost RS — 日本語

[![Build and benchmark](https://github.com/Amirshaye/launchboost-rs/actions/workflows/ci.yml/badge.svg)](https://github.com/Amirshaye/launchboost-rs/actions/workflows/ci.yml) ![Rust](https://img.shields.io/badge/Rust-1.70%2B-orange) ![License](https://img.shields.io/badge/license-MIT-blue) ![Status](https://img.shields.io/badge/status-experimental-yellow)

[English](README.md) | [فارسی](README.fa.md) | [Español](README.es.md) | [Français](README.fr.md) | [Deutsch](README.de.md) | [العربية](README.ar.md) | [Русский](README.ru.md) | [简体中文](README.zh.md) | [日本語](README.ja.md) | [Português](README.pt.md)

> Rust で実装した外部依存のない Windows アプリ起動プロファイラと実験的キャッシュ準備エンジンです。実際の起動遅延を測定し、削減することが目的です。

```mermaid
flowchart LR
  A[Selected application] --> B{Cache preparation?}
  B -->|Yes| C[Bounded read-only prefetch]
  B -->|No| D[Launch]
  C --> D
  D --> E[Measure window or exit]
  E --> F[JSON / CSV]
```

## 機能

実行ファイル、指定した資産、隣接 DLL を実行せずに先読み。読み込み量・時間・ファイル数を制限し、Windows の空き物理メモリに応じて予算を調整。最初の可視ウィンドウまたは正常終了までを測定し、JSON と CSV を出力。ドライバー、コード注入、レジストリやアンチチートの改変、キャッシュ消去、強制終了は行いません。

## クイックスタート

例のパスを信頼できるローカル実行ファイルに置き換えてください。準備専用モードはキャッシュの先読みのみ行い、アプリを起動しません。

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

## テスト結果

Windows Server 2025（各ケース8組、キャッシュ状態は未制御・混合/ウォーム）。正の値は改善、負の値は悪化です。総時間には準備時間を含みます。

| Case | Baseline (ms) | Warm (ms) | Launch Δ | Total Δ |
| --- | ---: | ---: | ---: | ---: |
| Python + 32 MiB | 58.33 | 59.45 | −1.92% | −14.56% |
| cmd.exe | 11.83 | 11.90 | −0.61% | −3.42% |
| powershell.exe | 153.67 | 154.67 | −0.65% | −0.88% |
| whoami.exe | 12.31 | 12.01 | +2.43% | −1.67% |

[Raw benchmark logs & artifacts](https://github.com/Amirshaye/launchboost-rs/actions/runs/51998473139) · [MIT](LICENSE) · [Contributing](CONTRIBUTING.md)

## 制限事項

実験的プロトタイプであり、すべてのアプリの高速化を保証しません。最初のウィンドウ表示は完全な起動完了ではありません。実機でのゲーム、商用 GUI アプリ、コールドスタートは未検証です。OS がキャッシュを破棄することがあり、同期的な準備は遅延を増やす場合があります。利用パターンの自動学習や常駐サービスは未実装です。信頼できるローカルファイルを使用し、読み込み期限は協調的です。試行間はアプリを完全に終了してください。

## 貢献とライセンス

MIT。バージョン、ハードウェア、キャッシュ状態、再現可能な結果を明記してください。普遍的な高速化は主張しません。
