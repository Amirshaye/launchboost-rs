# Native desktop interface (experimental)

The Windows desktop executable `launchboost-gui.exe` is a native front end
to the same launch-measurement engine used by the CLI. It does not require
Python, admin elevation, a browser, or additional runtime packages.

The v0.2.5 desktop interface adds a responsive glass-style dashboard, a progress ring and actual paired timing chart, optional launch arguments and working folder, configurable timeout, and Copy/Clear measurement log controls. Extract the ZIP and double-click `launchboost-gui.exe` to begin.

## Actual Windows interface

![LaunchBoost RS v0.2.5 on Windows before a run](docs/launchboost-v0.2.5-window.png)

Actual v0.2.5 native Windows CI capture at tested DPI. The empty chart is intentional until measurements are available.

The [v0.2.4 Windows capture](https://github.com/Amirshaye/launchboost-rs/blob/371f12a7dd5a48d87f95ae8530b75126af1bc18e/docs/launchboost-v0.2.4-window.png) is historical. The new dashboard retains the same functional controls and adds live measurements. Once no pairs have been measured, the chart is empty, not simulated.

## Build from source

On Windows with Rust installed:

```powershell
cargo build --release --locked
.\target\release\launchboost-gui.exe
```

Select a trusted installed executable. The graphical interface defaults to
window-mode readiness, a 60-second measurement deadline, and the selected executable's parent folder. Enter an optional **Working folder** (absolute existing path) and **Arguments** (normal Windows quoting, no command shell), or change **Timeout (s)** to 1–600 seconds. These settings are locked during calibration and included in the profile identity. Resize or maximize using the normal Windows controls.

- **Measure normal launch** opens the app without warming.
- **Prepare and launch** opts in to cache preparation before measuring.
- **Prepare only** reads selected executable bytes without starting it.
- **Mode: process exit** is for appropriate repeatable command-line tools.

The first visible window is not necessarily full application readiness. Close
the target yourself between independent trials; the tool never kills your app.
Compare total time, not only the launch segment. Cache preparation may be slower.
**Start 8 pairs** starts a guided benchmark, which performs eight alternating pairs only after each explicit Next click. Close the target fully before the next trial; the tool reports the median **total** improvement and recommends normal launch when benefit is not established. Cancel never creates a profile. On completion, **Save CSV + policy** writes fresh evidence and an app-bound policy to the chosen location. Choose that policy and click **Launch profile** for the measured decision. Missing, disabled, expired or configuration-mismatched policies always fall back to normal launch. If the target or configuration changes during calibration, start over.

Copy and Clear affect only the visible measurement log. The CLI remains available for custom asset lists and advanced cache budgets. The glass-like surface is drawn locally without taking desktop screenshots or changing system settings.

## Test

`cargo test --locked` verifies the shared engine and front-end request model.
On Windows, `launchboost-gui.exe --self-test` opens a temporary actual window,
exercises the prepare-only button with its own executable, validates reported
result and enabled controls, then exits. It does not start a target application.

The Windows CI tests all three actions using an isolated native fixture, checks control and label bounds at normal/maximized/restored sizes, confirms the quoted argument and working folder reach the target, and captures only its own empty and measured app windows for visual review.

The tests do not establish full accessibility, visual quality on every DPI,
or a speed improvement. Those require further testing on actual PCs.
