# LaunchBoost RS — Optimizador de inicio de aplicaciones para Windows

[![Download Windows x64](https://img.shields.io/badge/Download-Windows%20x64-0078D4?style=for-the-badge)](https://github.com/Amirshaye/launchboost-rs/releases/download/v0.2.9/LaunchBoost-Windows-x64.zip)

[![Build](https://github.com/Amirshaye/launchboost-rs/actions/workflows/ci.yml/badge.svg)](https://github.com/Amirshaye/launchboost-rs/actions/workflows/ci.yml) [![MIT](https://img.shields.io/badge/license-MIT-blue)](LICENSE) [![Stars](https://img.shields.io/github/stars/Amirshaye/launchboost-rs?style=social)](https://github.com/Amirshaye/launchboost-rs/stargazers)

[English](README.md) · [فارسی](README.fa.md) · [Español](README.es.md) · [Français](README.fr.md) · [Deutsch](README.de.md) · [العربية](README.ar.md) · [Русский](README.ru.md) · [简体中文](README.zh.md) · [日本語](README.ja.md) · [Português](README.pt.md)

## Menos espera. Más tiempo para ti.

**Abre LaunchBoost y minimízalo.** Inicia tus aplicaciones y juegos como siempre. Cuando la CPU está ocupada, Live Boost da prioridad temporal a los nuevos procesos compatibles. No tienes que añadir cada programa.

**[⬇ Descargar para Windows — v0.2.9 (x64)](https://github.com/Amirshaye/launchboost-rs/releases/download/v0.2.9/LaunchBoost-Windows-x64.zip)** · [Releases](https://github.com/Amirshaye/launchboost-rs/releases) · **[⭐ GitHub](https://github.com/Amirshaye/launchboost-rs)** · [Guía técnica y pruebas reales](TECHNICAL.md)

**Inicia la aplicación gráfica:** extrae el ZIP y haz doble clic en `launchboost-gui.exe`. No necesitas Python ni la terminal. [Guía de escritorio](GUI.md). · [Ver la interfaz de Windows](GUI.md#actual-windows-interface)

![LaunchBoost RS v0.2.9 — Live Boost](docs/launchboost-v0.2.9-window.png)

## ¿Por qué probarlo?

- Mide el tiempo de inicio.
- Prepara archivos de aplicaciones seleccionadas.
- Compara antes y después en tu equipo.
- Gratis, código abierto y hecho en Rust, sin cambios permanentes ni servicios en segundo plano.

## Primeros pasos

Descarga el ZIP para Windows x64 de arriba y extráelo. Abre PowerShell en esa carpeta, cambia la ruta de ejemplo y cierra la aplicación entre pruebas.

```powershell
.\launchboost.exe --mode window -- "C:\Path\App.exe"
.\launchboost.exe --warm --mode window -- "C:\Path\App.exe"
```

Mide primero, prueba la preparación y compara. Para juegos y calibración adaptativa, consulta la guía técnica.

## Apoya el proyecto

Si te parece útil, **dale una estrella ⭐ en GitHub**. Pruébalo, comparte resultados medidos, propone mejoras o contribuye código.

**[⭐ Star on GitHub](https://github.com/Amirshaye/launchboost-rs)** · [Enviar comentarios](https://github.com/Amirshaye/launchboost-rs/issues/new) · [Contribuir](CONTRIBUTING.md)

---

Proyecto experimental de línea de comandos; los resultados dependen del equipo y la aplicación.

[Guía técnica y pruebas reales](TECHNICAL.md) · [MIT](LICENSE)

[Code signing policy](CODE_SIGNING.md) · [Privacy policy](PRIVACY.md)
