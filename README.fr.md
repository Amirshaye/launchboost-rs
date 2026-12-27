# LaunchBoost RS — Optimiseur de lancement d’applications Windows

[![Download Windows x64](https://img.shields.io/badge/Download-Windows%20x64-0078D4?style=for-the-badge)](https://github.com/Amirshaye/launchboost-rs/releases/download/v0.2.9/LaunchBoost-Windows-x64.zip)

[![Build](https://github.com/Amirshaye/launchboost-rs/actions/workflows/ci.yml/badge.svg)](https://github.com/Amirshaye/launchboost-rs/actions/workflows/ci.yml) [![MIT](https://img.shields.io/badge/license-MIT-blue)](LICENSE) [![Stars](https://img.shields.io/github/stars/Amirshaye/launchboost-rs?style=social)](https://github.com/Amirshaye/launchboost-rs/stargazers)

[English](README.md) · [فارسی](README.fa.md) · [Español](README.es.md) · [Français](README.fr.md) · [Deutsch](README.de.md) · [العربية](README.ar.md) · [Русский](README.ru.md) · [简体中文](README.zh.md) · [日本語](README.ja.md) · [Português](README.pt.md)

## Moins d’attente. Plus de temps pour vous.

**Ouvrez LaunchBoost et réduisez la fenêtre.** Lancez vos applications et jeux comme d’habitude. Quand le processeur est très sollicité, Live Boost augmente brièvement la priorité des nouveaux processus compatibles. Aucune liste à configurer.

**[⬇ Télécharger pour Windows — v0.2.9 (x64)](https://github.com/Amirshaye/launchboost-rs/releases/download/v0.2.9/LaunchBoost-Windows-x64.zip)** · [Releases](https://github.com/Amirshaye/launchboost-rs/releases) · **[⭐ GitHub](https://github.com/Amirshaye/launchboost-rs)** · [Guide technique et benchmarks réels](TECHNICAL.md)

**Démarrez l’application graphique :** extrayez le ZIP et double-cliquez sur `launchboost-gui.exe`. Aucun terminal ni Python n’est requis. [Guide de l’interface](GUI.md). · [Voir l’interface Windows](GUI.md#actual-windows-interface)

![LaunchBoost RS v0.2.9 — Live Boost](docs/launchboost-v0.2.9-window.png)

## Pourquoi l’essayer ?

- Mesurez le temps de lancement.
- Préparez les fichiers des applications choisies.
- Comparez les résultats avant et après.
- Gratuit, open source, écrit en Rust, sans modification permanente ni service en arrière-plan.

## Démarrage rapide

Téléchargez le ZIP Windows x64 ci-dessus et extrayez-le. Ouvrez PowerShell dans le dossier, remplacez le chemin et fermez l’application entre les essais.

```powershell
.\launchboost.exe --mode window -- "C:\Path\App.exe"
.\launchboost.exe --warm --mode window -- "C:\Path\App.exe"
```

Mesurez, essayez la préparation puis comparez. Consultez le guide technique pour les jeux et le mode adaptatif.

## Soutenez le projet

Si le projet vous plaît, **ajoutez une étoile ⭐ sur GitHub** ! Testez-le, partagez vos mesures, proposez des idées ou contribuez au code.

**[⭐ Star on GitHub](https://github.com/Amirshaye/launchboost-rs)** · [Donner un avis](https://github.com/Amirshaye/launchboost-rs/issues/new) · [Contribuer](CONTRIBUTING.md)

---

Projet expérimental en ligne de commande ; les résultats varient selon le PC et l’application.

[Guide technique et benchmarks réels](TECHNICAL.md) · [MIT](LICENSE)

[Code signing policy](CODE_SIGNING.md) · [Privacy policy](PRIVACY.md)
