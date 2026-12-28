# LaunchBoost RS changelog

## 0.3.1-rc.1 (development candidate)

- Add separate opt-in local WPR diagnostic helper with bounded memory mode, named session guards, neutral markers, private output, and mock lifecycle tests. Never mix traced timing with untraced benchmark pairs; no live trace executed in hosted CI.

- Require exact-target closed preflight for automatic window calibration, before preparation and again before spawn. Refuse existing/unverifiable processes without closing them; expose opt-in CLI guard. Native fixture confirms refusal does not duplicate/close the owned target.

- Experimental adaptive scan cadence: after one second of busy-system launch inactivity and no active lease, lengthen scan interval 50→75 ms; immediately return to 50 ms on a new observed process/lease. Preserve stale-sample checks and hard lease bounds. Compare against exact predecessor before adopting. The initial 100 ms experiment reduced resident monitor CPU under load but regressed paired synthetic launch latency by 2.60% median; do not adopt that setting.

- Replace duplicate header focus shortcuts with direct Standby and Smart Cache menus. Disable them during active calibration/measurement; preserve the existing advanced Cache options menu.

- Avoid renderer-name classification on the intervening 50 ms launch scans; keep classification only on the existing 500 ms guard cadence and expose the count. Skip new candidate collection when admissions are disallowed, while preserving the launch scan frequency and fail-closed behavior.

- Add user-click-only switching to an already-open, exact owned standby window, including ordinary minimized-window restoration, unique window and foreground checks. No process start or speed claim; Windows can deny the request.

- Inline user-requested preparation now requires available physical RAM and commit, refuses unavailable counters, and rechecks headroom during reads. Resource-stopped preparation is surfaced and cannot train a policy.

- Check activity and deadlines while validating Smart Cache metadata, before any file-content read. Compare available resource reserve against the actual admitted budget instead of a larger unrelated initial capacity.

- Add equal-budget counterbalanced Smart Cache strategy comparison (16/32/64 MiB opt-in requests); keep separately measured click-to-ready and all-in results, refuse skipped or unclosed arms.

- Equalize pressure setup in the Adobe comparator; sample exact process CPU, I/O and memory during launch. Preserve failed-close readiness records, require closed matched triples for summary and fingerprint all binaries after the comparison. No pilot savings claim.

- Prevent manual measurements or calibration from racing a cancelled background cache read; require acknowledgement. Promote remaining standby tracking when the active app exits or detaches. Check joint standby growth and cache headroom before and during preparation; no automatic app closure.

- Add explicit After Effects/Premiere responsive application-window pilots; retain Photoshop synthetic-document readiness. Native fixture verifies ordinary owned close, not Adobe readiness.
- Preserve unpaired transition observations separately in sanitized reports and prevent single pilot comparisons from being presented as measured savings.
- Display current monitor scan, timing, contention, guard and lease counts in Telemetry even without a selected application. No speed percentage inferred. Compact summary and scrollable result area keep session data and longer calibration histories accessible. Hide the native scrollbar when content fits, redraw capture synchronously, use dark fallback for owner-drawn controls, and avoid cloning chart evidence on every control paint.
- Conservative direct-foreground fallback covers newly visible brokered launches without relying on shell ancestry. Same verified process birth/logon, age, pressure, guard and lease bounds remain; telemetry counts foreground admissions separately. Render Guard adds exact image-name hints for active Photoshop, Audition, Illustrator, Lightroom and HandBrakeCLI workloads; still requires established process CPU evidence. Standby pilot reports withhold paired savings, preserve all-in tails and separate observed preparation/request memory. Add an explicit short responsive-window check on the exact owned standby child, never a document-ready claim. Explicitly track up to three individually approved standby apps with growth-reserved admission, exact selection, duplicate refusal and no forced close; normal single-start behavior remains conservative. Add a same-run three-arm synthetic comparator against the exact released v0.2.9 binary, retaining raw order and transition observations.
- Reuse the process-snapshot vector and alternating PID tables instead of reallocating them on each contention scan; partial snapshots still fail closed. Native buffer-reuse regression test. Add isolated WPR diagnostic protocol for real-PC bottleneck investigation.
- Smart Cache warm-for CLI binds the exact intended executable and emits sanitized, machine-readable preparation counters for independent paired measurements. Add local Photoshop Smart Cache comparison with explicit profile, separate preparation/ready/total, and skipped-warm refusal.
- Optional broader module coverage policy redistributes the same capped read budget; native/portable tests compare actual read coverage, not launch speed. Existing sequential strategy remains default. Bounded same-handle module series supports first-observed ordering, cancellation and native fixture verification. Separate opt-in synthetic profile-learning run precedes the measured pairs; document-window identity is checked again before close.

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
