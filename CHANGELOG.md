# LaunchBoost RS changelog

## 0.3.1-rc.1 (development candidate)

See the [draft release notes](docs/release-notes/v0.3.1-draft.md).
No stable release is claimed.

- Local Adobe Boost: optional pre- and post-readiness, sanitized monitor-wide
  dashboard counters (leases, render guard, delays) to distinguish activity
  from sampled target priority. Use a synchronous bounded refresh; analyzer
  retains prelaunch lease counts and monotonic observation deltas separately
  (not exact launch-time events). Native GUI smoke verifies telemetry.
  Analyzer rejects
  explicitly invalid worker priority/settling evidence.
- Local Adobe Boost: create competing workers before opening the dashboard,
  then match their settling age across OFF/released/candidate arms. Workers
  must remain Normal-class at the pre-launch and readiness observations;
  existing synthetic pressure is not an intended fresh launch to boost.
  A late controller or changed worker class invalidates the run.
- Local Adobe ordinary close: bound the post-timing re-observation of
  the same responsive document/proxy to three seconds, including the
  session-input check immediately before a close request.
- Local Adobe Boost: finish timing and capture counters under pressure,
  release the test-owned workers and dashboard, then verify exact ordinary
  editor close. No successful row on a failed close.
- Standby benchmark: preserve observed document readiness and bounded
  second-invocation exit status separately when reuse is not successful;
  still reject nonzero or unverified invocation and suppress savings.
- Local Adobe comparisons: shared optional unattended session-input-idle
  gate on Boost, Standby and Smart Cache before launch, during readiness
  and before ordinary editor close. Recheck before a standby reuse
  invocation and after bounded cache preparation/learning calls.
  Stop on new input; never automatically close the test editor over
  potential user work. No input history retained.
- Startup Analyzer: preserve an empty case or malformed declared pair count
  as incomplete evidence; reject invalid transition wall timing and suppress
  surviving percentages without losing diagnostic phase timings.
- Adaptive policies: publish only after a fully synced staging write; refuse
  existing destinations and malformed decision flags.
- Portable validation: retain sanitized calibration failure reason and CPU
  observations in CI rather than hiding them behind subprocess failure.
- Benchmarks: bound whole-system pre-intervention CPU observations, and stop
  unequal-load Adobe Boost/Smart Cache comparisons before the next intervention.
- Smart Cache learning: retain and recheck the original tracking handle,
  preventing an exited standby process from authorizing a replacement PID.
  Refresh dashboard RAM/commit after tracked growth counters.
- Smart Standby: up to three explicitly approved apps, growth-reserved
  physical and commit admission, refresh all tracked growth and system memory
  after the final duplicate-start preflight, exact tracked selection, promotion after
  detach/exit, bounded responsive-window observation and explicit existing
  window switch. No automatic closure or restart.
- Smart Cache: exact private executable profile, early same-handle module
  series, equal-budget sequential/coverage variants, cancellation through
  metadata checks, joint standby memory headroom and preparation/measurement
  arbitration. Standalone warm-for reports sanitized counters and offers a
  CLI-only experimental bounded PE raw-section allocation; no speed claim.
  Verify the final read against the resource gate, cooperative deadline
  and opened module stamp, including partial-file budget exhaustion. Force fresh
  memory/commit on each post-read boundary even before the next CPU sample,
  and observe cancellation/deadline during initial idle admission. Idle Smart Cache and armed Standby
  also sample recognized render processes before optional work, even with
  Live Boost off, so low aggregate CPU load cannot conceal active workers.
  Recheck armed standby inactivity and expiry at pre-spawn cancellation points.
  GUI Smart Cache also rechecks joint tracked-app growth and memory after
  each module read boundary and before returning; a cached 250ms admission
  never authorizes completion after a late change.
- Inline adaptive/manual preparation: fail closed on missing RAM/commit
  counters, preserve reserve during bounded reads, and reject
  resource-stopped calibration evidence. Recheck memory after a fully consumed
  inline budget; do not apply learned warming under a reduced admission. Invalidate learned profiles when the
  source/build revision changes, even if the release-candidate version is unchanged.
- Live monitor: direct verified fresh-foreground fallback, broader
  established-renderer hints and early probation for dedicated render/encode
  workers, reused scan buffers and 500 ms renderer
  classification without intervening repeated name checks. The exact PID-sequence
  shortcut experiment was reverted: its two 12-triple replications under synthetic
  CPU contention had inconsistent resident CPU costs (44.52 vs 37.47 and 33.56 vs
  39.04 ms/s), a severe paired tail regression, and near-zero median gain in the
  second replication. Keep the prior complete membership update and the
  50 ms contention scan cadence. Reject missing/reset or over-delayed
  individual process CPU samples even inside two-second probation. Stop lease
  retention when the current priority cannot be queried; preserve a newer
  user-selected priority when releasing the lease.
  75/100 ms experiments saved resident CPU
  but slowed paired launches by 1.57%/2.60% and were rejected.
- Auto Learn storage: reserve both files before reaching the bounded folder
  capacity; keep existing decisions readable instead of overflowing the limit.
- Glass dashboard: direct Standby/Smart Cache menus, local live session and
  paired-history telemetry, background state, conditional native result
  scrollbar, dark rendering fallback and calibration locking. Native
  caption controls reuse the owner-draw painter for explicit print requests;
  failed CI visual checks retain their original capture for inspection.
- Guided desktop calibration observes 750ms of pre-launch CPU activity outside
  timing; missing samples refuse the start and unmatched pair load (>15 percentage
  points) discards both unfinished arms, preserving prior complete pairs.
  Windows automatic CLI calibration also observes both arms independently,
  aborts before an unbalanced second arm, preserves completed diagnostic
  rows and creates no policy from that incomplete run. Automatic CLI
  calibration also rechecks the exact engine configuration fingerprint
  before/after each trial and training, and verifies the pending policy
  before atomic no-overwrite publication.
- Benchmark quality: exact-target closed preflight, symmetric Adobe
  pressure setup, exact-process sparse counters, closed matched triples,
  and an explicit observed pre-launch CPU comparability gate (15 percentage
  points maximum spread within a triple),
  all-in and worst-case evidence, pilot savings suppression, and independent
  resident monitor overhead. Photoshop document readiness and After
  Effects/Premiere responsive-window proxies remain distinct. Generic Rust
  readiness refuses disabled/dialog/tool windows, revalidates the owning thread
  after WM_NULL, and checks child liveness before recording readiness.
  The local Photoshop/After Effects/Premiere probes now apply equivalent
  before/after ownership, interaction shape, process liveness and deadline checks.
- Startup Analyzer: reject impossible all-in totals, including preparation,
  and suppress paired savings if a declared comparison arm is incomplete. All six benchmark
  producers declare fixed expected arm rosters; missing entire arms or invalid
  pair indices now suppress surviving comparisons as well. Malformed raw
  rows, discarded blocks, invalid transition probes or explicitly invalid
  run status cannot expose paired savings from a favorable surviving subset.
  Summarize bounded sparse original-process CPU/I/O/memory observations
  with coverage and missed intervals, without inferring the cause of waits.
  Independently report synthetic CPU-only timelines and first-loaded
  transition observations, preserving slow paired trials and keeping unknown
  I/O, memory and causal attribution separate.
- Local Adobe test safety: single-snapshot creative-app and render-worker checks immediately
  before a test launch, strict ordinary zero-status closure, standby
  exact-process and complete-pair validation. Also guard local synthetic CPU
  trials and resident-overhead measurements against existing creative work.
- Portable package: include the historical raw example and contribution guide,
  resolve local documentation links and pin online translated guides to the tested commit.
  Verify the bundled historical analyzer example from a clean extraction.
- Diagnostic tooling: private opt-in named memory-mode WPR helper with
  mocked lifecycle tests; same-budget Photoshop cache-strategy comparison;
  controlled Photoshop cache comparisons reject reduced effective budgets
  and inconsistent budget-stop observations; pilots remain diagnostic.
  Separate real open-source graphics editor hosted test. No traced timing or
  generic synthetic performance is substituted for actual Adobe readiness.

## 0.3.0 — feature preview

The first numbered preview after v0.2.9 includes the feature foundation and
all of the candidate improvements below. See
[release notes](docs/release-notes/v0.3.0.md). Actual Adobe speedups remain
unverified; synthetic CPU-exit experiments must not be interpreted as
document readiness.

## 0.3.0-rc.4 (candidate)

- Fail closed on missing, reset, invalid or delayed contention counters; do
  not admit or renew a priority lease on a stale process scan.
- Keep all synthetic benchmark pairs, including tail regressions; report
  paired median, wins, net wall-time and worst slowdown with eight pairs per
  load condition. No performance guarantee is inferred from this smoke test.
- Record independent kernel process lifetime, create-call duration and polling
  gaps to distinguish a slow process from a late observation. No slow sample
  is discarded.
- Reset generic and Photoshop readiness confirmation after a sampling gap;
  refuse linked/junction ancestors before creating or reading the local
  evidence bank. Document private files, retention and removal.
- Smart Cache preserves available commit as well as RAM, refuses implausible
  idle timestamps or delayed CPU samples, and avoids the sequential-read
  caching hint. Actual caching effectiveness still requires measurement.
- Diagnostic-only resident-monitor comparison isolates dashboard creation
  cost; raw timing and bounded target priority/CPU timelines are retained.

## 0.3.0-rc.3 (candidate)

- Responsive-window readiness mode with 200 ms same-window confirmation, exact evidence identity, and real native fixture message loop. It remains a generic proxy.
- Replaced process checks in benchmark harness with direct read-only Toolhelp snapshots and normalized only the dedicated controller in both arms, correcting a saturated CI tasklist timeout.

- Explicit one-shot Smart Standby arm: starts an approved selected app only in a low-load idle window within five minutes, with cancellation and no persistent autostart.
- Dedicated hosted Windows synthetic external CPU comparison records actual target priority, background CPU share and wall-to-exit time; real Adobe launch tests remain separate.

## 0.3.0-rc.2 (candidate)

- Auto Learn now offers opt-in, memory-only observed foreground launch suggestions, deduplicated and bounded; no automatic start or collection of command lines and documents.
- Grouped settings submenus and selection from suggestions; clarified measured-chart idle text. Native query test covers one owned process and opt-out clearing.

## 0.3.0-rc.1 (candidate)

- Standby status can report actual available RAM/commit and counters from the process it started, with explicit low-reserve advisory and no automated eviction.
- Smart Cache private profile files can be saved and loaded explicitly from the GUI and CLI with common bounded validation and exact selected-executable matching; no overwrite or stale profile use.
- Retain all seven candidate features and regression/portable tests. Real Adobe gains remain unverified.

### Candidate feature foundation (not a verified Adobe speed release)

This is the next minor-version candidate after 0.2.9, not a jump to 0.9.0. Seven feature areas have an initial implementation:

- Adaptive Boost: identity-checked launch tree, capped CPU-scaled leases,
  demand-sensitive duration and restoration, lower minimized UI polling.
- Render Guard: give established creative workloads priority protection by
  pausing only LaunchBoost's own boost under observed contention.
- Auto Learn: session opt-in, complete local paired calibration records,
  configuration matching, no automatic application start.
- Startup Analyzer: offline sanitized reports of independent timing, process
  counters and paired comparisons; no causal claim from aggregate counters.
- Smart Standby: explicit ordinary start, estimated RAM admission and
  process-status tracking, no automatic close/kill or cold-speed claim.
- Smart Cache: observed installation modules only, opt-in one-shot idle warm,
  bounded reads, cancellation and separate Windows CLI.
- Performance Dashboard: current launch/preparation/total and available
  exact-process metrics, local matching calibration history.

Portable package adds Smart Cache CLI, startup analyzer, Photoshop benchmark
tools and documentation. Native and portable regression tests are required
before any release. Real Adobe launch-to-ready gains, hardware-specific cache
benefits and resident-process reuse must be established on actual Windows
installations. This is not a claim of 50–80% faster launch.
