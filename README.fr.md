# LaunchBoost RS — Français

[![Build and benchmark](https://github.com/Amirshaye/launchboost-rs/actions/workflows/ci.yml/badge.svg)](https://github.com/Amirshaye/launchboost-rs/actions/workflows/ci.yml) ![Rust](https://img.shields.io/badge/Rust-1.70%2B-orange) ![License](https://img.shields.io/badge/license-MIT-blue) ![Status](https://img.shields.io/badge/status-experimental-yellow)

[English](README.md) | [فارسی](README.fa.md) | [Español](README.es.md) | [Français](README.fr.md) | [Deutsch](README.de.md) | [العربية](README.ar.md) | [Русский](README.ru.md) | [简体中文](README.zh.md) | [日本語](README.ja.md) | [Português](README.pt.md)

> Profileur de démarrage et moteur expérimental de préparation du cache pour Windows, écrit en Rust sans dépendances externes. Le but est de mesurer et réduire la latence réelle.

```mermaid
flowchart LR
  A[Selected application] --> B{Cache preparation?}
  B -->|Yes| C[Bounded read-only prefetch]
  B -->|No| D[Launch]
  C --> D
  D --> E[Measure window or exit]
  E --> F[JSON / CSV]
```

## Fonctionnalités

Prélecture de l’exécutable, des fichiers choisis et des DLL voisines sans les exécuter ; limites de volume, de durée et de fichiers ; budget adapté à la RAM disponible sous Windows ; mesure de la première fenêtre visible ou de la fin réussie ; rapports JSON et CSV. Aucun pilote, injection, changement de registre ou d’anti-triche, vidage du cache ni arrêt forcé.

## Démarrage rapide

Remplacez le chemin d’exemple par un exécutable local de confiance. Le mode préparation chauffe uniquement le cache sans lancer le programme.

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

## Tests et résultats

Windows Server 2025 (8 paires par cas, cache non contrôlé, mixte/chaud). Une valeur positive indique un gain ; une valeur négative un ralentissement. Le temps total inclut la préparation.

| Case | Baseline (ms) | Warm (ms) | Launch Δ | Total Δ |
| --- | ---: | ---: | ---: | ---: |
| Python + 32 MiB | 58.33 | 59.45 | −1.92% | −14.56% |
| cmd.exe | 11.83 | 11.90 | −0.61% | −3.42% |
| powershell.exe | 153.67 | 154.67 | −0.65% | −0.88% |
| whoami.exe | 12.31 | 12.01 | +2.43% | −1.67% |

[Raw benchmark logs & artifacts](https://github.com/Amirshaye/launchboost-rs/actions/runs/51998473139) · [MIT](LICENSE) · [Contributing](CONTRIBUTING.md)

## Limites

Prototype sans garantie d’accélérer toutes les applications. La première fenêtre ne signifie pas que le programme est prêt ; les jeux, les applications graphiques commerciales et les démarrages à froid sur matériel réel ne sont pas encore testés. Le système peut évincer le cache et la préparation synchrone peut ralentir le lancement. Pas encore d’apprentissage des usages ni de service de fond. Utilisez des fichiers locaux fiables ; le délai de lecture est coopératif. Fermez totalement l’application entre les essais.

## Contribution et licence

MIT. Documentez versions, matériel, état du cache et résultats reproductibles ; aucune accélération universelle n’est revendiquée.
