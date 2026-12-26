# LaunchBoost RS — 简体中文

[![Build and benchmark](https://github.com/Amirshaye/launchboost-rs/actions/workflows/ci.yml/badge.svg)](https://github.com/Amirshaye/launchboost-rs/actions/workflows/ci.yml) ![Rust](https://img.shields.io/badge/Rust-1.70%2B-orange) ![License](https://img.shields.io/badge/license-MIT-blue) ![Status](https://img.shields.io/badge/status-experimental-yellow)

[English](README.md) | [فارسی](README.fa.md) | [Español](README.es.md) | [Français](README.fr.md) | [Deutsch](README.de.md) | [العربية](README.ar.md) | [Русский](README.ru.md) | [简体中文](README.zh.md) | [日本語](README.ja.md) | [Português](README.pt.md)

> 使用 Rust 编写、无外部依赖的 Windows 应用启动分析器与实验性缓存预热引擎。目标是测量并减少真实启动延迟，而不是进行表面优化。

```mermaid
flowchart LR
  A[Selected application] --> B{Cache preparation?}
  B -->|Yes| C[Bounded read-only prefetch]
  B -->|No| D[Launch]
  C --> D
  D --> E[Measure window or exit]
  E --> F[JSON / CSV]
```

## 功能

预读可执行文件、选定资源及相邻 DLL，不执行文件；限制读取字节数、时间和文件数量；Windows 根据可用物理内存限制预算；测量首个可见窗口或进程正常退出；输出 JSON 与 CSV。无需内核驱动、代码注入、注册表或反作弊修改、清空缓存或强制终止应用。

## 快速开始

将示例路径替换为可信的本地可执行文件。仅准备模式只预热缓存，不启动应用。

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

## 测试结果

Windows Server 2025（每种场景 8 对试验，未控制的混合/热缓存）。正值表示改善，负值表示变慢。总时间包含准备时间。

| Case | Baseline (ms) | Warm (ms) | Launch Δ | Total Δ |
| --- | ---: | ---: | ---: | ---: |
| Python + 32 MiB | 58.33 | 59.45 | −1.92% | −14.56% |
| cmd.exe | 11.83 | 11.90 | −0.61% | −3.42% |
| powershell.exe | 153.67 | 154.67 | −0.65% | −0.88% |
| whoami.exe | 12.31 | 12.01 | +2.43% | −1.67% |

[Raw benchmark logs & artifacts](https://github.com/Amirshaye/launchboost-rs/actions/runs/51998473139) · [MIT](LICENSE) · [Contributing](CONTRIBUTING.md)

## 限制

实验性原型，并非所有应用都能加速。首个可见窗口不代表完全就绪；尚未在真实硬件上测试游戏、商业图形应用或冷启动。操作系统可能丢弃缓存，同步预热也可能增加延迟。尚未实现自动使用习惯学习或后台服务。请选择可信本地文件；读取超时为协作式。每次测试之间需彻底关闭应用。

## 贡献与许可证

MIT。提交改进时请提供版本、硬件、缓存状态和可复现结果；不承诺普遍加速。
