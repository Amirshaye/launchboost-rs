# Native desktop interface (experimental)

The Windows desktop executable `launchboost-gui.exe` is a native front end
to the same launch-measurement engine used by the CLI. It does not require
Python, admin elevation, a browser, or additional runtime packages.

The v0.2.5 and later desktop interface provides a responsive glass-style dashboard, a progress ring and actual paired timing chart, optional launch arguments and working folder, configurable timeout, and Copy/Clear measurement log controls. v0.2.6 adds optional cache settings and an immutable benchmark context. Extract the ZIP and double-click `launchboost-gui.exe` to begin.

## Live Boost in v0.2.8

1. Extract the ZIP and open `launchboost-gui.exe`. Check for the green **Live Boost ON** button.
2. Minimize the dashboard. Open software as usual from the desktop, Start menu or an active launcher. There is no app list to set up.
3. **Active** counts current boosts. **Total** counts priority changes since you switched it on. Neither number measures time saved.
4. Click the button to pause and restore priorities. A normal close stops the monitor. It starts enabled the next time you open the GUI.

When the CPU is busy, Live Boost gives eligible new processes temporary Above Normal scheduling priority, capped at 12 seconds and released when CPU demand subsides. Other CPU-heavy work may slow down briefly. Windows can deny a change. Very short launches and launches through detached helpers can be missed. Use the manual panels below only when you want to measure an app or experiment with file preparation.

## Integrated window controls

The glass header in v0.2.9 replaces the standard Windows title bar. Drag the logo or a blank part of the header to move the window. Double-click there to maximize or restore. Use the three controls at the right to minimize, maximize or restore, and close. Drag a window edge or corner to resize. Minimize to leave Live Boost running, or close to stop it. Right-click the header for the system menu.

## Actual Windows interface

![LaunchBoost RS v0.3.1-rc.1 native Windows telemetry dashboard](docs/launchboost-v0.3.1-window.png)

Actual Windows capture from the [0.3.1-rc.1 verification run](https://github.com/Amirshaye/launchboost-rs/actions/runs/52227609906), before any measurement pairs. No simulated speedup.

The empty chart is intentional until measurements are available.

The [v0.2.9 Windows capture](https://github.com/Amirshaye/launchboost-rs/blob/c8b0378a32e3c6b4881b12270d1a89cd1cec01b3/docs/launchboost-v0.2.9-window.png) and [v0.2.4 capture](https://github.com/Amirshaye/launchboost-rs/blob/371f12a7dd5a48d87f95ae8530b75126af1bc18e/docs/launchboost-v0.2.4-window.png) are historical. The new dashboard retains the same functional controls and adds live measurements. Once no pairs have been measured, the chart is empty, not simulated.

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
- **Prepare only** reads selected executable/application files without starting the app.
- **Mode: process exit** is for appropriate repeatable command-line tools. **Mode: responsive window** requires repeated observations of the same visible titled window responding to a no-op message over at least 200 ms. It is still a proxy, not document readiness; missing or delayed samples reset the observation.

**Cache options** is optional: after selecting an app, choose individual application files (up to 127), optionally include adjacent DLLs, and choose a bounded budget (16–512 MiB) and preparation time (500–5000 ms). Defaults are executable only, 64 MiB and 1500 ms. No recursive folder scan or system-cache clearing. Clearing the selection never deletes files. Normal launch never prepares files. Options lock during calibration; changing them requires recalibration.

The first visible window is not necessarily full application readiness. Close
the target yourself between independent trials; the tool never kills your app.
Compare total time, not only the launch segment. Cache preparation may be slower.
**Start 8 pairs** starts a guided benchmark, which performs eight alternating pairs only after each explicit Next click. Close the target fully before the next trial. Window-mode guided trials now
verify that the exact executable is closed before preparation and again
before starting; an existing or unverifiable target refuses the trial
without closing any process. Each production guided trial observes 750 ms of
whole-system CPU activity before timing. If the sample is unavailable no app
starts; if paired pre-launch activity differs by more than 15 percentage
points, both unfinished arms are discarded and must be repeated. Previously
completed pairs are retained. The observation is outside measured time and
does not establish equal activity during startup. The CSV retains the
accepted timings, not raw CPU samples. The tool reports the median **total** improvement and recommends normal launch when benefit is not established. Cancel never creates a profile. On completion, **Save CSV + policy** writes fresh evidence and an app-bound policy to the chosen location. Policy publication requires a filesystem supporting same-directory hard links (for example, NTFS); if saving fails, the CSV may still be available. Choose that policy and click **Launch profile** for the measured decision. Missing, disabled, expired or configuration-mismatched policies always fall back to normal launch. If the target or configuration changes during calibration, start over.

The chart keeps its original readiness event and marks settings changed when the current request differs. The dashed/open prepared trace and solid/filled normal trace distinguish overlapping values without relying only on color. Copy and Clear affect only the visible measurement log. The CLI remains available for advanced configuration. The glass-like surface is drawn locally without taking desktop screenshots or changing system settings.

## Test

`cargo test --locked` verifies the shared engine and front-end request model.
On Windows, `launchboost-gui.exe --self-test` opens a temporary actual window,
exercises the prepare-only button with its own executable, validates reported
result and enabled controls, then exits. It does not start a target application.

The Windows CI tests all three actions using an isolated native fixture, checks control and label bounds at normal/maximized/restored sizes, confirms the quoted argument and working folder reach the target, verifies selected application file preparation without starting the target, switches/restores readiness mode after a real completed benchmark, and captures only its own empty and measured app windows for visual review.

The tests do not establish full accessibility, visual quality on every DPI,
or a speed improvement. Those require further testing on actual PCs.

### Auto Learn (experimental)

In Cache options, enable **Auto Learn** for this session. Complete all eight
paired calibration rounds. The dashboard automatically saves a local evidence
pair and policy snapshot keyed to this exact app configuration. **Launch
profile** selects the latest complete, recent matching evidence if no explicit
policy was chosen. A missing, damaged, expired, disabled or changed profile
falls back to normal launch; a newer disabled result never resurrects an older
enabled result. Learning uses only explicit measured trials, not browsing
history or guessed performance. No applications start automatically.

### Smart Standby (experimental)

Select a trusted installed executable, open the top **Standby** menu and
choose **Start selected app now**. The same actions are also available under
Cache options. Confirm the ordinary start. Select a peak
RAM estimate (2–16 GiB); admission checks both available physical memory and
commit, preserving at least 2 GiB and 20% physical RAM. It does not enforce a
working-set limit. Standby starts without launch arguments, never starts at
dashboard startup, and never terminates an app. Check or detach its tracked
process from the same menu. Up to three individually approved apps may be
tracked; use the explicit additional option and reserve remaining estimated
growth for the other tracked apps. Detaching the active app promotes another
tracked app without closing or starting anything. Status includes observed
available RAM/commit and owned process memory where supplied by Windows; a
low reserve including outstanding growth is advisory, never an automatic eviction. A running process is not proof of readiness: keep
click-to-ready, prior preparation, memory and all-in times separate.
For an already-open app started by Smart Standby, select its executable
and choose **Switch to selected owned standby**. It requests a foreground
switch to one unique responsive titled window, restoring a minimized window
if necessary. It never starts another process, fabricates a readiness time,
forces foreground access, or sends keyboard/mouse input. Windows may deny
the request; use the taskbar in that case.

### Performance Dashboard

The **Telemetry** navigation button displays up to ten local Auto Learn
calibration snapshots for the current exact application and settings. It
shows normal and prepared **total** times, preparation cost, signed paired
savings, wins and the recommendation; unavailable/expired snapshots are
explicit. The current measurement log additionally shows observed process CPU
time, I/O read transfers and memory when Windows supplies them. These are
counters for the exact launched process, not its children, physical disk
traffic, or proof of a causal bottleneck. Use Copy for the shown summary.

### Smart Cache (experimental)

Start the selected trusted app with Smart Standby, wait for the app to become
usable, then open the top **Smart Cache** menu and explicitly select
**Learn mapped modules from standby** and confirm its installation folder. This captures currently mapped
module files in that folder, not startup critical-path evidence. Choose **warm
once when idle** to arm a single opt-in read, for at most five minutes waiting
and 5 seconds / 32 MiB reading. It requires a 60-second idle input gap, low CPU
and available memory. New input, a new launch/calibration, changing the selected
app, cancellation or closing the dashboard stops it cooperatively. A manual
measurement/calibration waits for acknowledgement of cancellation before it
can start; clearing a cache is not implied. The GUI also reserves memory
for the estimated remaining growth of all tracked standby apps before and
during this optional preparation. If the joint reserve is no longer safe,
the bounded read stops without closing any application. It neither
starts the application nor guarantees a cached page or an improvement. The loaded GUI profile is in memory; use Save/Load private profile to explicitly reuse a matching, bounded local file across sessions. A mismatched or stale profile is rejected.

Auto Learn also offers **Observed foreground launches (session only)** in
Cache options. It samples new foreground processes from the same verified
interactive logon after opt-in. The bounded in-memory list ranks recent
observations; selecting a suggestion fills in the executable without starting
it. This is not exhaustive usage history and never records arguments or
documents, writes usage history to disk, or sends telemetry. Disable Auto Learn
to clear the session suggestions. Cache options are grouped into separate
submenus to keep the dashboard usable on smaller screens.

The Mode control cycles through first visible window, responsive top-level
window, and process exit. Responsive mode waits for a titled, enabled, unowned
visible non-tool/non-dialog window to respond consistently for at least 200 ms. It is an improved generic
proxy, not proof of document readiness. Use the same mode for every paired
trial; changing it invalidates reused evidence. Adobe-specific tests retain
their stronger requested-document marker.

### Live session telemetry (development)

Click Telemetry without selecting an application to inspect the active
monitor's local-only session counters: total/active leases, actual process
snapshot count, errors, busy and Render Guard ticks, actual renderer-classification checks, late sample count, and
maximum sample gap and scan duration in milliseconds. These are counts and
wall-clock intervals, not startup savings. Selecting an application also
shows matching local paired calibration history. Closing/restarting the
monitor resets session counters.
