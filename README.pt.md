# LaunchBoost RS — Português

[![Build and benchmark](https://github.com/Amirshaye/launchboost-rs/actions/workflows/ci.yml/badge.svg)](https://github.com/Amirshaye/launchboost-rs/actions/workflows/ci.yml) ![Rust](https://img.shields.io/badge/Rust-1.70%2B-orange) ![License](https://img.shields.io/badge/license-MIT-blue) ![Status](https://img.shields.io/badge/status-experimental-yellow)

[English](README.md) | [فارسی](README.fa.md) | [Español](README.es.md) | [Français](README.fr.md) | [Deutsch](README.de.md) | [العربية](README.ar.md) | [Русский](README.ru.md) | [简体中文](README.zh.md) | [日本語](README.ja.md) | [Português](README.pt.md)

> Analisador de inicialização e motor experimental de preparação de cache para Windows, escrito em Rust sem dependências externas. O objetivo é medir e reduzir a latência real.

```mermaid
flowchart LR
  A[Selected application] --> B{Cache preparation?}
  B -->|Yes| C[Bounded read-only prefetch]
  B -->|No| D[Launch]
  C --> D
  D --> E[Measure window or exit]
  E --> F[JSON / CSV]
```

## Recursos

Pré-leitura do executável, arquivos escolhidos e DLLs vizinhas sem executá-los; limites de volume, tempo e arquivos; orçamento conforme a RAM disponível no Windows; medição da primeira janela visível ou da conclusão bem-sucedida; relatórios JSON e CSV. Sem drivers, injeção, alterações no registro ou anticheat, limpeza de cache ou encerramento forçado.

## Início rápido

Substitua o caminho de exemplo por um executável local confiável. O modo de preparação apenas aquece o cache, sem iniciar o programa.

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

## Testes e resultados

Windows Server 2025 (8 pares por caso, cache não controlado, misto/quente). Valor positivo indica melhora; negativo indica aumento da latência. O tempo total inclui a preparação.

| Case | Baseline (ms) | Warm (ms) | Launch Δ | Total Δ |
| --- | ---: | ---: | ---: | ---: |
| Python + 32 MiB | 58.33 | 59.45 | −1.92% | −14.56% |
| cmd.exe | 11.83 | 11.90 | −0.61% | −3.42% |
| powershell.exe | 153.67 | 154.67 | −0.65% | −0.88% |
| whoami.exe | 12.31 | 12.01 | +2.43% | −1.67% |

[Raw benchmark logs & artifacts](https://github.com/Amirshaye/launchboost-rs/actions/runs/51998473139) · [MIT](LICENSE) · [Contributing](CONTRIBUTING.md)

## Limitações

Protótipo sem garantia de acelerar todos os programas. A primeira janela não significa prontidão total; jogos, aplicativos gráficos comerciais e inicialização a frio em hardware real ainda não foram testados. O sistema pode descartar o cache e a preparação síncrona pode aumentar a latência. Ainda não há aprendizado automático de uso nem serviço em segundo plano. Use arquivos locais confiáveis; o limite de leitura é cooperativo. Feche completamente o aplicativo entre testes.

## Contribuição e licença

MIT. Informe versões, hardware, estado do cache e resultados reproduzíveis; não afirmamos aceleração universal.
