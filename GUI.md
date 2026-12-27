# Native desktop interface (experimental)

The Windows desktop executable `launchboost-gui.exe` is a native front end
to the same launch-measurement engine used by the CLI. It does not require
Python, admin elevation, a browser, or additional runtime packages.

The v0.2.2 portable download is CLI-only. The v0.2.3 pre-release package includes both executables; the v0.2.4 pre-release additionally includes guided calibration and profile controls. Extract the ZIP and double-click `launchboost-gui.exe` to begin.

## Actual Windows interface

![LaunchBoost RS v0.2.4 on Windows before a run](docs/launchboost-v0.2.4-window.png)

Actual v0.2.4 Windows CI window at the tested DPI; no measured speed claim.

## Build from source

On Windows with Rust installed:

```powershell
cargo build --release --locked
.\target\release\launchboost-gui.exe
```

Select a trusted installed executable. The graphical interface defaults to
window-mode readiness, has a 60-second measurement deadline, and uses the
selected executable's parent as its working directory.

- **Measure normal launch** opens the app without warming.
- **Prepare and launch** opts in to cache preparation before measuring.
- **Prepare only** reads selected executable bytes without starting it.
- **Measure process exit** is for appropriate repeatable command-line tools.

The first visible window is not necessarily full application readiness. Close
the target yourself between independent trials; the tool never kills your app.
Compare total time, not only the launch segment. Cache preparation may be slower.
The guided benchmark performs eight alternating pairs only after each explicit Next click. Close the target fully before the next trial; the tool reports the median **total** improvement and recommends normal launch when benefit is not established. Cancel never creates a profile. On completion, **Save CSV + policy** writes fresh evidence and an app-bound policy to the chosen location. Choose that policy and click **Launch with profile** for the measured decision. Missing, disabled, expired or configuration-mismatched policies always fall back to normal launch. If the target or configuration changes during calibration, start over.

The CLI remains available for assets, arguments, calibrated policies and
advanced configuration; the desktop interface intentionally starts simple.

## Test

`cargo test --locked` verifies the shared engine and front-end request model.
On Windows, `launchboost-gui.exe --self-test` opens a temporary actual window,
exercises the prepare-only button with its own executable, validates reported
result and enabled controls, then exits. It does not start a target application.

The Windows CI additionally tests all three actions using an isolated native fixture, checks control bounds, and captures only its own app window for visual review.

The tests do not establish full accessibility, visual quality on every DPI,
or a speed improvement. Those require further testing on actual PCs.
