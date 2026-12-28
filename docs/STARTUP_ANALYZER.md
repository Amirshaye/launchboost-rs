# Startup Analyzer

LaunchBoost's offline analyzer turns existing raw launch-benchmark JSON into
an evidence report without executing applications or modifying Windows. It
runs on any platform with Python 3.8+ and no third-party packages.

## Run

From the repository or a portable package that includes the analyzer:

```powershell
python tools/startup_analyzer.py adobe-standby-report.json --output startup-analysis.json
python tools/startup_analyzer.py docs/live-v028.json
```

Without `--output`, the result is printed to stdout. An output file must be
new; existing files are never overwritten. The CLI accepts at most 16 MiB,
10,000 rows and 256 measurement groups. Malformed JSON, duplicate object keys,
invalid file arguments or failed output writes return exit code 2.

This report deliberately does not copy filenames, private paths, application
arguments, executable hashes, or arbitrary workload labels from the raw
source. Workloads receive ordinal group numbers. Known pressure categories
or bounded explicit worker counts are retained when available. Timings and
aggregate process measurements are still derived from your experiment;
check whether you want to share them before sharing the result. Raw reports
and Windows performance traces should remain local.

## Supported inputs

- Adobe standby benchmark: `rows` with `pair`, `mode` (`normal` or
  `standby`), `ready_ms`, `prepare_ms`, cumulative `process_counters`,
  and `prepare_counters` for standby. Counter keys are `cpu_ms`,
  `read_mib` and `write_mib`.
- Adobe three-arm comparison: `rows` with modes `off`, `original`
  (released v0.2.9), or `candidate`, `ready_ms`, and `pair`. Optional
  measurements include `process_counters`, `system_cpu_pct`,
  `priority_samples`, and `target_above_normal_samples`.
- Previous live comparisons: a flat `rows`/`samples` array or
  `results`/`cases`/`conditions` blocks with a raw `rows`,
  `samples` or `trials` array; boolean `enabled` (or `on` or
  `live_boost`), paired `ready_ms`/`wall_ms`/`launch_ms`/
  `elapsed_ms`, and optional flat cumulative `cpu_ms`, `read_mib`,
  and `write_mib`.
- Cache preparation benchmark: `samples` with `variant` set to
  `baseline` or `warm`, `launch_ms`, `total_ms` and optional
  `warm_ms`.

The analyzer does not treat an input's precomputed summary as raw evidence.
New benchmark reports declare the expected comparison arms. The analyzer
checks the entire known roster and exact zero-based pair indices in each
group, so a report missing an entire arm cannot advertise the remaining
matched subset as complete. Older three-arm reports containing both GUI
identities are checked the same way; other legacy reports explicitly show
that a roster was not declared. No identities or arbitrary arm labels are
exported.
It separates different timing fields, explicit workload/pressure groups and
source blocks. Pressure can be declared on individual rows or at block/report
level through `pressure`, `pressure_level`, `load_level`, `condition`,
`load`, `workers` or `pressure_workers`. Arbitrary labels are used
only to separate groups, not copied into the exported report. A field that was
not recorded is unknown, not zero.

The generic Windows responsive-window proxy rejects disabled, dialog, owned,
tool, minimized, or untitled windows, requires the same owning thread after
a bounded WM_NULL using SMTO_ERRORONEXIT, and checks that the original child
still lives before recording readiness. A responsive window is still not
proof of editing-ready state. See the [Win32 timeout documentation](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-sendmessagetimeoutw).

For unattended **local** Adobe Boost, Standby and Smart Cache comparisons,
add `--require-idle 60`
(or 120/300). The tool requires the invoking Windows session to be
verifiably idle before launch and rechecks during readiness and before
ordinary editor close. Standby rechecks before its second invocation;
Smart Cache rechecks after bounded preparation/learning subprocesses
before proceeding (those already-running subprocesses are not interrupted
mid-call). Any observed new input, failed observation, or
implausible input timestamp stops the run; an already-started synthetic
editor is left open for inspection, not forcibly closed. Test-owned
pressure workers stop cooperatively and the temporary dashboard closes
normally. This is a conservative session-local safeguard, not a guarantee
that all users or other Windows sessions are inactive. No key content,
mouse coordinates, input timestamps or activity history are saved.
[Microsoft GetLastInputInfo](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getlastinputinfo).

Adobe Boost starts synthetic pressure workers before opening the dashboard
so the monitor sees them as existing processes. All arms match a bounded
five-second settling window, with independently observed pre-launch CPU
load and Normal-class worker priority at launch and readiness. A late
controller or changed worker class invalidates the experiment. Readiness
is measured while workers and the dashboard remain active, then test-owned
workers and dashboard stop before ordinary close. A transient busy window
may be re-observed for up to three seconds, still requiring a responsive
unique identity and no observed session input before closing. A failed close still leaves an
incomplete comparison. Standby retains a separate diagnostic observation
when the second invocation is unsuccessful; a nonzero exit is not treated
as verified reuse or a comparative result.

## Read the result

- `phases` shows sample count, valid/missing-or-invalid count, median,
  minimum, and maximum of wall timing and observed process activity.
- `comparisons` contains descriptive paired timings only when both compared
  arms have complete, unique matching pair IDs and positive finite timing
  values. A declared pair count must match. Empty raw case blocks,
  malformed explicit pair counts and invalid transition wall timings
  suppress surviving comparative claims; raw phase diagnostics remain.
  Incomplete source runs and unclassified/conflicting arm records suppress comparisons. A comparison's
  reported percentage includes all valid matched pairs, not only winners.
- For standby, click-to-ready, prior preparation and their sum are shown
  separately. A short click-to-ready time from a resident process is not
  evidence of faster closed-to-ready launch. Counter differences use
  cumulative samples from the same process, omit missing/reset counters, and
  can include the small gap between the preparation sample and request plus
  the post-readiness counter sampling delay.
- `monitor_telemetry_by_arm` optionally shows sanitized local dashboard
  counters refreshed synchronously before the matched settling deadline and
  after the readiness clock and counter snapshot: total leases,
  render-guarded samples and delay/scan metrics. It also shows the prelaunch
  total leases and valid monotonic deltas between those observations; the
  interval includes settling/sampling overhead, not solely the launch. These are
  **monitor-wide**, not evidence that the measured target was boosted.
  Missing/unsupported dashboard snapshots remain unknown. No captions,
  filenames or private history are exported. Explicit invalid worker
  priority/settling evidence suppresses comparative claims.
- `observations_by_arm` reports available observed system CPU and sampled
  target-priority data. A ratio of sampled priority observations is not the
  percentage of elapsed launch time, and absent observations do not prove
  that boost was inactive.
- `sparse_timeline_by_arm` summarizes the optional Adobe startup samples
  from the exact original process: valid adjacent counter intervals, CPU
  coverage of measured readiness duration, intervals without a sampled CPU
  increment, observed I/O increments and peak sampled memory. It rejects
  timestamps outside readiness or not strictly increasing, skips gaps over
  750 ms and counter resets, and never spans those gaps when computing
  consecutive intervals. No CPU increment is not proof of waiting or its
  cause; helper-process activity and sampling granularity are not captured.
  Missing timelines or counters are unknown rather than zero.
- `synthetic_cpu_timeline_by_arm` separately analyzes the CPU-only sparse
  samples from the synthetic process-exit workload, including the longest
  observed contiguous interval without observed CPU increments. The first
  loaded transition is reported separately using the same validation.
  Long intervals remain in the matched timings and worst-case results;
  this field does not explain why a process had not accumulated CPU time.
  It never invents synthetic I/O or memory samples or mixes them with
  Adobe readiness samples.
- `causal_bottleneck` deliberately stays `unknown`: aggregate process
  counters alone cannot isolate a CPU, storage, network, GPU, licensing, or
  internal wait bottleneck. CPU time may exceed wall time when several
  threads run concurrently. I/O transfer counters include cached/non-file
  traffic and do not establish physical SSD activity. First visible window,
  responsive requested document and process exit are different readiness
  definitions. Mixed/warm-cache trials are not reboot-cold trials.

For causal diagnosis, collect a bounded trace around the same readiness
marker using the Windows Performance Recorder at an agreed time when the
system is suitable for testing. Use Windows Performance Analyzer's CPU
Usage (Precise), thread scheduling, Disk I/O and File I/O views to inspect
critical-path activity and wait reasons. Do not upload private ETL traces.
No automatic OS changes are performed by this feature.

## Test

```sh
python -m unittest discover -s tests -p test_startup_analyzer.py -v
python tools/startup_analyzer.py docs/live-v028.json
```

The repository's historical runner sample has 96 rows in six groups. It
tests legacy compatibility, not real-PC Adobe acceleration. Synthetic tests
also exercise invalid/missing timing and counters, standby all-in costs,
paired comparison methods, pressure isolation, sampled priority observations,
and sanitized output. Run the Adobe benchmark on an equipped Windows machine
for actual Photoshop data.

### Synthetic scheduler diagnostics

`benchmark_synthetic.py` compares the fixed CPU workload with and without the
dashboard. It retains all trials, including slow outliers, and separately
reports paired median, wins, net wall-time and worst slowdown. The process
creation/exit timestamps, the process-create call return time and maximum
controller polling gap are diagnostics, not additive stages. In particular,
a longer observed wall time can reflect actual process scheduling, the
launcher call, controller scheduling or other system activity; timing
counters alone cannot prove which caused it. These are not real Adobe
document-readiness results. Do not ignore a tail regression because the
median is faster.

Repeat with `--first-loaded-arm off` and `--first-loaded-arm on` to investigate
a first-loaded-trial effect without excluding it. The seed and start arm are
recorded in each report, with equal order counts. Use a fresh output folder.

For a separate diagnostic, `--resident` creates one dashboard before the
load and switches its monitor on/off for each arm. The baseline then contains
a disabled dashboard rather than no dashboard; do not pool this measurement
with the ordinary comparison. It isolates the effect of repeatedly starting
the entire dashboard under load. It still cannot prove a causal bottleneck.

Use `--settled` for an explicitly preconditioned-pressure diagnostic. The
first loaded **OFF** workload is recorded in `transition_probes` before the
balanced comparison begins. It is not discarded or reported as a paired
result. This measurement is different from the normal comparison, which
includes the first loaded trial; retain both results and label them separately.

### Additional Adobe application-window pilots (development)

The existing Photoshop synthetic-document readiness test stays the default.
For After Effects or Premiere Pro, use the same three-arm runner with
`--readiness application-window` and an exact supported installed executable.
This recognizes a unique, enabled, non-minimized, ownerless titled window
that responds repeatedly; it refuses obvious splash/dialog classes and
aborts if the window or owned process identity changes. It is an **application
window proxy**, not editing-ready or document-ready evidence. The test
starts without a document and uses ordinary WM_CLOSE only for its verified
own window; if the app does not close normally, stop and inspect, never force
terminate. Close all Adobe editors and Media Encoder first. The pilot has no
paired savings claim; the analyzer treats pilot results as diagnostic only.
Separately recorded first-loaded transition probes are visible in sanitized
output without being included in matched pairs.

### Causal Adobe startup investigation on the actual PC (optional)

When comparable launch-to-ready timings are established but startup remains
slow, collect a separate short Windows Performance Recorder trace rather than
assuming CPU or disk is the bottleneck. Tracing itself adds overhead: never
pool traced measurements with untraced benchmark pairs.

1. Choose a time with no open Adobe work. Use an explicitly selected
   installed app, an isolated synthetic document where available, and a new
   private trace output directory. No real project is used.
2. Check local WPR availability and existing recordings with `wpr -profiles`
   and `wpr -status`. If a recording or another trace tool is active, do not
   stop it. If access is denied, stop rather than elevate automatically.
3. For an explicitly authorized separate diagnostic, start only a short
   memory-mode recording with a unique instance name, for example
   `wpr -start GeneralProfile -instancename LaunchBoostTestUnique`, after
   checking the profile is available. If Windows refuses, leave other
   sessions alone. Record neutral markers around the launch request and the
   verified readiness event; never use the obsolete marker-flush option.
4. Save only the recording you started, with the same unique instance
   identifier, for example
   `wpr -stop "C:\PrivateTrace\startup.etl" -instancename LaunchBoostTestUnique`.
   Confirm it stopped. Do not cancel another profile, flush caches, disable
   paging/security or edit boot/registry configuration.
5. In WPA, inspect CPU Usage (Precise), thread scheduling, Disk I/O and File
   I/O across the marker interval and relevant process tree. Distinguish
   CPU-ready scheduling delay from process waiting; distinguish physical
   disk service from cached read bytes. Track helper/IPC waits where possible,
   but do not infer an exact bottleneck from aggregate timings alone.

WPR recordings can contain sensitive system-wide process and file paths.
Keep the ETL and associated symbols local. Share only explicitly reviewed
aggregate results. Use the measured critical path to choose the next
optimization, rather than applying generic system tweaks.

The opt-in local helper `benchmark_adobe_wpr.py --help` automates the
single diagnostic using the documented built-in GeneralProfile in memory
mode and a unique instance. It requires `--allow-system-trace`, checks for
a known idle WPR status without elevating, uses neutral start/ready markers,
and stops only the uniquely named recording before ordinary app close.
A failed or ambiguous stop is reported; no default session is cancelled.
The raw trace and WPR log remain in the explicitly chosen private directory.
The helper has mock state-transition tests, not a live WPR result yet;
never use it while other traces or private work are active.

Official reference: [WPR command-line options](https://learn.microsoft.com/en-us/windows-hardware/test/wpt/wpr-command-line-options).

### Smart Cache independent Photoshop comparison (development)

Use `benchmark_smart_cache_adobe.py --help` for the separate local-only
experiment. Learn a private profile from the exact selected installed
Photoshop process first; then close Adobe editors and the dashboard. The test
requires the exact Smart Cache CLI, approved installation root and private
profile. The explicit warming gate requires idle time and sufficient memory.
It aborts honestly on Busy, zero bytes, stale profile or read failure, rather
than calling such a trial warmed. It uses synthetic PNGs, normal application
start/close, balanced pairs and records preparation including CLI time,
document-ready click time and total. No OS cache flush; mixed/warm cache
results are not reboot-cold launch timings. Use a single pilot before
repeated tests; no pilot savings claim.

For a new profile, explicitly pass `--learn-profile` with a new private
profile path. The runner starts a separate synthetic Photoshop learning
instance and attempts four early module observations; if the loader refuses
the series, it may retry once after the exact synthetic document becomes
responsive, only if no file was created. It labels the settled vs early
learning result and excludes that entire run from paired measurement.
No partial/existing profile is overwritten. A failed or ambiguous close
leaves the application open for inspection rather than terminating it.

### Same-run released vs candidate synthetic comparison

`benchmark_synthetic_compare.py --help` compares OFF, an exact previously
released GUI and a candidate GUI using six counterbalanced orders on the same
Windows host (two blocks optionally). Prior release executable SHA-256 must
match explicitly. The first loaded transition is retained separately before
the paired trials; both GUI variants receive the same ordinary startup,
worker pressure and workload. These are synthetic CPU-exit measurements
only, not Adobe readiness or a cold-start claim. A dedicated read-only CI
workflow pins the maintainer's own v0.2.9 published ZIP and executable hashes;
it builds the candidate from its tested branch, never publishes or changes
a release, and uploads raw comparison results, including incomplete runs.


### Symmetric Adobe launch comparison (development)

The three-arm local comparison starts the dashboard before starting the bounded
synthetic CPU workers, then samples a common 750 ms pre-launch load window in
every arm. This avoids giving the dashboard arms extra worker settling time.
Fresh workers are used per trial, and actual pre-launch and during-launch CPU
observations are retained. The test records bounded sparse 250 ms samples of
the exact process's CPU, I/O transfer counters, priority, private memory and
working set. No paths or titles appear in the sample timeline. This is
observational, not a physical disk or process-tree critical-path trace.
Every observed readiness time survives an ordinary-close failure in the raw
report; an incomplete or unclosed trial cannot produce a complete paired
comparison. Pilots never produce a savings summary. Full comparisons retain
all matched triples, worst paired savings, maximum times and signed net
savings, as well as median and wins. The target and both dashboard binaries
are fingerprinted again at the end.


The same released-versus-candidate synthetic comparison can optionally include
`--overhead-seconds 5` (or 10). These are separate counterbalanced intervals
with each dashboard minimized, no new target launches, and the same
competing CPU load per condition. Report the exact dashboard CPU milliseconds
per wall-second and observed memory, not application speedup. They are useful
for detecting unnecessary monitoring work while retaining the same launch
discovery policy.


The experimental adaptive-cadence comparison builds the exact previous
candidate and the changed candidate on one runner, with an additional
1.5-second settling interval before all launch trials so the quiet cadence
can actually be exercised. It retains a separate 10-second resident
observation for each mode and order. The predecessor is pinned to source
commit 67f1cdce386a6fcf48d2e470701f9b3a346b081f. Consider this an experiment;
a scan interval increase trades detection latency for reduced monitoring
cost. Reject it if paired launch latency regresses meaningfully.


The first 100 ms quiet-cadence experiment, exact commit
b6ee6694d462839a90391c609b9137cd88c87854, reduced the loaded resident
dashboard CPU reading from 28.10 to 21.85 ms per wall-second on the same
host, but regressed paired synthetic launch median by 2.60% (2/6 wins,
60.01 ms net loss; worst 3.77% slower). It is not acceptable as the
speed-first default. A 75 ms intermediate cadence is a separate candidate.
Adoption requires no meaningful paired slowdown (no more than 1% median or aggregate net loss and
no paired tail worse than 5%) and at least 10% lower loaded resident CPU
per wall-second; repeat a passing observation before adoption;
otherwise retain 50 ms. None of these trials measured Adobe readiness.


The 75 ms candidate (859120585b476ce1648f3e57184ccf01033ab856) also
failed the predeclared speed-first threshold: same-host loaded median
paired slowdown 1.57%, 2/6 wins, net loss 63.53 ms; resident CPU decreased
from 32.79 to 27.32 ms/wall-second (16.7%). Both slower cadences were
rejected and the original 50 ms contention interval was restored. The
500 ms renderer classification cadence and other independent reductions
remain. This is measured rejection, not an Adobe benchmark.

### Real open-source graphics editor comparison (hosted experiment)

The separate read-only `compare-krita.yml` workflow uses the official portable
64-bit Krita 5.3.4.1 ZIP, verifies the publisher's SHA-256
`eda810059a120171d30d4661c7684c73a8feb72b01ad5709531cbebe6b84d032`,
and extracts it only into the disposable Windows runner. This is a real
graphics-editor startup, with a unique synthetic PNG title and a responsive
window confirmed for 200 ms. It is not Photoshop, Premiere, After Effects,
or a claim about their readiness. First-run initialization is separately
recorded before balanced OFF / released / candidate comparisons; actual CPU
pressure, exact binary identity, readiness, ordinary close, and incomplete
trials are retained. The idle and bounded synthetic-CPU-load conditions are
separate. No user system install or app settings are touched, and no
third-party binaries or traces are uploaded as artifacts. The workflow
uploads only its own raw JSON timing report. The first two hosted attempts stopped before extraction or execution
because the expected checksum in the workflow was mistyped. The second
attempt's logged digest and length matched the publisher. The expected
64-character digest was corrected by directly comparing the official
checksum file and an independently downloaded archive; the exact size
and publisher digest remain mandatory. Only listed HTTPS mirrors are used.

Official [Krita download](https://krita.org/en/download/) and
[publisher checksum](https://download.kde.org/stable/krita/5.3.4.1/krita-x64-5.3.4.1.zip.sha256).


The publisher-identical Krita archive was subsequently verified and
extracted on both hosted runners. However, the initial exact synthetic
document-window readiness test timed out before any measured triple.
The next run is unloaded preflight-only, not a full comparison; a bounded
diagnostic of the owned fixture's own window class, title, dimensions,
and status is retained on a failed readiness observation.
Never substitute an arbitrary visible/splash window for document readiness.

### Pre-launch pressure comparability

For reports with per-trial `prelaunch_system_cpu_pct`, the analyzer recomputes
within-pair CPU-load spread from the raw rows. Missing/invalid samples or more
than 15 percentage points between arms invalidate savings, even if a stored
summary says the comparison succeeded. The current Adobe Boost and Smart Cache comparison scripts observe the whole-system CPU before each intervention, for 750 ms, and stop before the next launch/preparation if the sample is unavailable, delayed or outside the spread limit. Multi-processor-group hosts are rejected by this sampling method. Older reports without these samples
are marked `not_observed`, not presumed load-balanced. This is a conservative
comparison-quality gate, not evidence that all system conditions were equal.

### Calibration configuration identity (development)

Automatic CLI calibration uses the matching launcher's read-only
`--fingerprint` command before and after each trial and around training.
The query uses the same candidate metadata and build identity as the adaptive
policy, without starting the target. A changed identity keeps completed
diagnostic pairs but refuses policy publication; the pending policy must
match the original identity and decision before atomic no-overwrite
publication. This is a local metadata comparison, not a cryptographic file
identity or an atomic filesystem reservation. Manual human timing remains
diagnostic only.
