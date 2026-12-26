# LaunchBoost RS — Windows 应用启动优化工具

[![Build](https://github.com/Amirshaye/launchboost-rs/actions/workflows/ci.yml/badge.svg)](https://github.com/Amirshaye/launchboost-rs/actions/workflows/ci.yml) [![MIT](https://img.shields.io/badge/license-MIT-blue)](LICENSE) [![Stars](https://img.shields.io/github/stars/Amirshaye/launchboost-rs?style=social)](https://github.com/Amirshaye/launchboost-rs/stargazers)

[English](README.md) · [فارسی](README.fa.md) · [Español](README.es.md) · [Français](README.fr.md) · [Deutsch](README.de.md) · [العربية](README.ar.md) · [Русский](README.ru.md) · [简体中文](README.zh.md) · [日本語](README.ja.md) · [Português](README.pt.md)

## 少一点等待，多一点效率。

想让 Windows 应用打开得更快？测量启动时间，看看提前准备应用文件能否帮助你的电脑。

**[⬇ 下载 Windows 版](https://github.com/Amirshaye/launchboost-rs/actions/workflows/ci.yml)** · **[⭐ GitHub](https://github.com/Amirshaye/launchboost-rs)** · [技术指南与真实测试结果](TECHNICAL.md)

## 为什么值得尝试？

- 测量应用启动时间。
- 提前准备选定应用的文件。
- 在自己的电脑上对比前后结果。
- 免费、开源、Rust 编写；无永久系统修改或后台服务。

## 快速开始

打开最近的[成功构建](https://github.com/Amirshaye/launchboost-rs/actions/workflows/ci.yml)，下载 Windows 构建产物（可能需要登录）并解压。在该目录打开 PowerShell，替换示例路径，每轮测试之间关闭应用。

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
