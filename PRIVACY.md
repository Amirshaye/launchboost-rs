# Privacy policy — LaunchBoost RS

LaunchBoost RS is an open-source, local Windows desktop and command-line utility. The distributed executable does not collect telemetry, require an account, or transmit information to other networked systems. It reads explicitly selected executable/asset files locally, optionally discovers adjacent DLL files, starts the selected application only when requested, and reports measured timings.

Calibration may create local CSV and policy files in the directory chosen by the user. These files can contain timing measurements and configuration fingerprints. The benchmark scripts may report local system information in generated reports; review reports before voluntarily sharing them. The application launched by the user runs independently and may have its own network behavior and privacy policy.

If you choose to share logs, benchmark data, or feedback on GitHub, that information is governed by GitHub's privacy policy. Do not share sensitive paths or personal information.

The portable package can be removed by closing the application and deleting its extracted files and any calibration reports you created. No permanent service or installation is required.

## Live Boost

While the Windows dashboard is open, Live Boost samples total CPU activity and the owner of the foreground window. Under load it enumerates local process IDs and parent IDs, checks the age, logon, session, elevation and priority of eligible launches, and temporarily raises CPU priority for qualifying processes. The dashboard shows counts. The monitor keeps no launch history on disk, reads no window titles or command lines and sends no data to a server. Turn it off with the Live Boost button or close the dashboard. No startup task or service is installed.

## Optional local features

Auto Learn is session opt-in. Completed matching calibration snapshots may be
saved automatically to `%LOCALAPPDATA%\LaunchBoostRS\learning` (fingerprints,
timestamps, paired timings and decisions); no raw application path, arguments
or document contents are stored in that bank. A separate opt-in foreground
suggestion list holds recent executable paths in memory only, and is cleared
when disabled or when the dashboard closes. It is not a complete usage log.

Smart Standby starts only the selected app after an explicit request or
one-shot idle arm, does not kill it, and retains no schedule across sessions.
Smart Cache may capture a selected app's mapped module paths under the
approved installation folder and save explicitly chosen local profile files.
These profiles include private local paths; do not share them. Neither the
profile nor preparation is uploaded. Responsive-window readiness inspects
window properties and sends a no-op responsiveness probe; it does not read
the document content or send input.

After closing LaunchBoost, you may delete its optional private learning
folder and any profiles or benchmark outputs you explicitly saved. Closing
the dashboard does not close an app previously started by Smart Standby.
