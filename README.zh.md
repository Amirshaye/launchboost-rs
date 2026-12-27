# LaunchBoost RS — Windows 应用启动优化工具

[![Download Windows x64](https://img.shields.io/badge/Download-Windows%20x64-0078D4?style=for-the-badge)](https://github.com/Amirshaye/launchboost-rs/releases/download/v0.2.9/LaunchBoost-Windows-x64.zip)

[![Build](https://github.com/Amirshaye/launchboost-rs/actions/workflows/ci.yml/badge.svg)](https://github.com/Amirshaye/launchboost-rs/actions/workflows/ci.yml) [![MIT](https://img.shields.io/badge/license-MIT-blue)](LICENSE) [![Stars](https://img.shields.io/github/stars/Amirshaye/launchboost-rs?style=social)](https://github.com/Amirshaye/launchboost-rs/stargazers)

[English](README.md) · [فارسی](README.fa.md) · [Español](README.es.md) · [Français](README.fr.md) · [Deutsch](README.de.md) · [العربية](README.ar.md) · [Русский](README.ru.md) · [简体中文](README.zh.md) · [日本語](README.ja.md) · [Português](README.pt.md)

## 少一点等待，多一点效率。

**打开 LaunchBoost 并最小化窗口。** 像平常一样启动应用和游戏。CPU 繁忙时，Live Boost 会短暂提高符合条件的新进程的优先级，无需逐个添加应用。

**[⬇ 下载 Windows 版 — v0.2.9 (x64)](https://github.com/Amirshaye/launchboost-rs/releases/download/v0.2.9/LaunchBoost-Windows-x64.zip)** · [Releases](https://github.com/Amirshaye/launchboost-rs/releases) · **[⭐ GitHub](https://github.com/Amirshaye/launchboost-rs)** · [技术指南与真实测试结果](TECHNICAL.md)

**启动桌面应用：** 解压 ZIP 后双击 `launchboost-gui.exe` 即可，无需 Python 或终端。[桌面使用指南](GUI.md)。 · [查看 Windows 界面](GUI.md#actual-windows-interface)

![LaunchBoost RS v0.2.9 — Live Boost](docs/launchboost-v0.2.9-window.png)

## 为什么值得尝试？

- 测量应用启动时间。
- 提前准备选定应用的文件。
- 在自己的电脑上对比前后结果。
- 免费、开源、Rust 编写；无永久系统修改或后台服务。

## 快速开始

从上方链接下载 Windows x64 ZIP 并解压。在该目录打开 PowerShell，替换示例路径，每轮测试之间关闭应用。

```powershell
.\launchboost.exe --mode window -- "C:\Path\App.exe"
.\launchboost.exe --warm --mode window -- "C:\Path\App.exe"
```

先测量普通启动，再尝试预加载并比较。游戏和自适应校准请参考技术指南。

## 支持项目

如果觉得有用，**请在 GitHub 点一颗 Star ⭐**。试用、分享实测结果、提出建议或贡献代码，都能帮助项目进步。

**[⭐ Star on GitHub](https://github.com/Amirshaye/launchboost-rs)** · [反馈](https://github.com/Amirshaye/launchboost-rs/issues/new) · [参与贡献](CONTRIBUTING.md)

---

实验性命令行项目；结果因电脑及应用而异。

[技术指南与真实测试结果](TECHNICAL.md) · [MIT](LICENSE)

[Code signing policy](CODE_SIGNING.md) · [Privacy policy](PRIVACY.md)
