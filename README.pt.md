# LaunchBoost RS — Otimizador de inicialização de aplicativos Windows

[![Download Windows x64](https://img.shields.io/badge/Download-Windows%20x64-0078D4?style=for-the-badge)](https://github.com/Amirshaye/launchboost-rs/releases/download/v0.2.9/LaunchBoost-Windows-x64.zip)

[![Build](https://github.com/Amirshaye/launchboost-rs/actions/workflows/ci.yml/badge.svg)](https://github.com/Amirshaye/launchboost-rs/actions/workflows/ci.yml) [![MIT](https://img.shields.io/badge/license-MIT-blue)](LICENSE) [![Stars](https://img.shields.io/github/stars/Amirshaye/launchboost-rs?style=social)](https://github.com/Amirshaye/launchboost-rs/stargazers)

[English](README.md) · [فارسی](README.fa.md) · [Español](README.es.md) · [Français](README.fr.md) · [Deutsch](README.de.md) · [العربية](README.ar.md) · [Русский](README.ru.md) · [简体中文](README.zh.md) · [日本語](README.ja.md) · [Português](README.pt.md)

## Menos espera. Mais produtividade.

**Abra o LaunchBoost e minimize a janela.** Inicie seus aplicativos e jogos como sempre. Quando a CPU está ocupada, o Live Boost aumenta temporariamente a prioridade de novos processos compatíveis. Não é preciso cadastrar cada aplicativo.

**[⬇ Baixar para Windows — v0.2.9 (x64)](https://github.com/Amirshaye/launchboost-rs/releases/download/v0.2.9/LaunchBoost-Windows-x64.zip)** · [Releases](https://github.com/Amirshaye/launchboost-rs/releases) · **[⭐ GitHub](https://github.com/Amirshaye/launchboost-rs)** · [Guia técnico e benchmarks reais](TECHNICAL.md)

**Inicie o aplicativo gráfico:** extraia o ZIP e clique duas vezes em `launchboost-gui.exe`. Não é necessário Python nem terminal. [Guia da interface](GUI.md). · [Ver a interface no Windows](GUI.md#actual-windows-interface)

![LaunchBoost RS v0.2.9 — Live Boost](docs/launchboost-v0.2.9-window.png)

## Por que experimentar?

- Meça o tempo de inicialização.
- Prepare os arquivos dos aplicativos escolhidos.
- Compare os resultados antes e depois.
- Gratuito, código aberto e escrito em Rust, sem alterações permanentes ou serviço em segundo plano.

## Como começar

Baixe o ZIP para Windows x64 acima e extraia. Abra o PowerShell na pasta, substitua o caminho e feche o aplicativo entre testes.

```powershell
.\launchboost.exe --mode window -- "C:\Path\App.exe"
.\launchboost.exe --warm --mode window -- "C:\Path\App.exe"
```

Meça primeiro, depois teste a preparação e compare. Consulte o guia técnico para jogos e calibração adaptativa.

## Apoie o projeto

Se achar útil, **dê uma estrela ⭐ no GitHub**. Experimente, compartilhe suas medições, sugira melhorias ou contribua com código.

**[⭐ Star on GitHub](https://github.com/Amirshaye/launchboost-rs)** · [Enviar feedback](https://github.com/Amirshaye/launchboost-rs/issues/new) · [Contribuir](CONTRIBUTING.md)

---

Projeto experimental de linha de comando; os resultados dependem do PC e aplicativo.

[Guia técnico e benchmarks reais](TECHNICAL.md) · [MIT](LICENSE)

[Code signing policy](CODE_SIGNING.md) · [Privacy policy](PRIVACY.md)
