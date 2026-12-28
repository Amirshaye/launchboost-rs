# Smart Cache (experimental, opt-in)

Smart Cache only reads executable/module files that were observed mapped in an explicitly selected application's process, and only from a separately authorized local installation directory. It does **not** scan every app, user documents, network shares, junctions, reparse points, or recursively walk folders. It does not execute modules, inject code, alter settings, or enable a background service.

This component provides a bounded read-only experiment. A module snapshot proves that the module was mapped at the observation time, **not** that it was loaded on the startup critical path, fetched from the disk, or that reading it later will accelerate startup. Capture early in a selected app's launch if startup rather than whole-session observations are desired. A legitimate startup trace is stronger evidence. There is no measured Adobe performance result yet; compare independently verified closed-to-ready launch times, and count preparation time and resource use separately.

## Windows entry point

The source is dependency-free, with Rust 1.70 compatibility. From the repository directory:

```powershell
cargo build --release --locked --bin launchboost-smart-cache
.\target\release\launchboost-smart-cache.exe --help
```

A user explicitly selects one installed executable and the matching PID that they own, and provides an installation root; replace the sample PID and paths with the actual values. The executable must be the same image as the observed process, in the same logon session and elevation. If snapshot access or verification fails, the tool stops; it does not request admin rights.

```powershell
$root = 'C:\Program Files\Adobe\Adobe Photoshop 2025'
.\target\release\launchboost-smart-cache.exe learn $root "$root\Photoshop.exe" 12345 "$env:TEMP\photoshop-local.lb-cache"
```

`learn` writes a new local profile, **never overwriting** an existing file. Installation paths are private and the profile is not intended for public upload. It records file sizes and last-write timestamps, not content hashes. A changed file or expired profile (14 days) requires a fresh observation. It is not a cryptographically authenticated trace; use only trusted locally generated profiles and supply the approved root independently.

A separate explicit warm request can be issued **only when the user has opted in and the app is not being actively used**. The Windows host must be idle for at least 60 seconds, have <=20% aggregate CPU activity over a 250 ms sample, <=75% memory load and >=2 GiB available memory. Typing the command while active normally makes it skip. A future idle scheduler may call it after the threshold; this standalone tool does not create that scheduler. CPU/memory/activity are rechecked cooperatively while warming. Multi-processor-group hosts are skipped because this CPU sample cannot reliably cover the whole machine. GPU/disk contention is not measured by this component; do not treat it as a render-protection feature.

```powershell
.\target\release\launchboost-smart-cache.exe warm $root "$env:TEMP\photoshop-local.lb-cache" 32 5
```

Limits: max 64 files (selected exe first), 64 MiB total, 4 MiB per file, ~16 MiB/s cooperative pacing, <=5 s including the initial gate sample, and effective budget <=1/32 available physical RAM. It reads no file contents when a production guard is unavailable. Existing OS cache may already contain the data or evict it at any time. Synchronous local filesystem calls can overrun cooperative limits, and this tool does not force a process shutdown or flush the cache. Unsupported platforms do not warm files.

## Integration API

`smart_cache.rs` exports:

- `observe_modules(root, exe, pid)` (Windows Toolhelp, matching live executable identity required)
- `learn(root, exe, observed_paths)` (trusted observations, selected exe first, strict relative-module validation)
- `Profile::encode()` and `Profile::decode(text, independently_approved_root)` (bounded, private, stale-profile checks)
- `prepare(profile, independently_approved_root, budget_bytes, deadline)` (explicit request, Windows idle/CPU/memory gate, read report)

The Windows dashboard offers explicit Save/Load private profiles, matched to the selected executable and installation root, and a one-shot five-minute idle arm with cancellation. The caller is responsible for explicit consent and scheduling. Do not invent observed paths or use arbitrary directory contents as a profile. No actual machine benchmark is claimed by this component. Unit tests cover bounds, invalid/expired/duplicate profiles, stale metadata, symlink rejection, exact byte limits, cancellation, and unsupported-platform denial. Windows native tests also check path-drive grammar and CPU guard boundaries.

### Resource and file-cache safeguards

Smart Cache stops on stale CPU samples and refuses to warm unless both
physical memory and available commit have reserve. It uses a bounded explicit
read pattern with the Windows random-access caching hint instead of encouraging
sequential read-ahead/evict-behind. This is a conservative I/O choice, not a
guarantee that data will remain cached or that executable memory mappings
benefit. The actual Windows cache-manager heuristics vary by release.
Background preparation remains bounded, cancellable, and opt-in. The idle
and deadline conditions are checked between metadata validations, before
any file-content read. Memory checks maintain the full admitted operation
budget instead of stopping just because a larger unused capacity decreased.

Microsoft's [file caching hint explanation](https://devblogs.microsoft.com/oldnewthing/20120120-00/?p=8493%2F)
describes the Windows 7 heuristics explicitly as non-contractual; it is the
motivation for testing this change, not evidence of a current Adobe speedup.

For automated local experiments, the new explicit `warm-for` subcommand
requires the intended executable in addition to the approved installation and
private profile. It refuses a mismatch and prints a JSON observation with
stop reason, files, read bytes, effective budget, and preparation milliseconds.
A Busy/zero-byte result is not successful warming. The output contains no
private paths, no claim of cached pages, and no inferred launch improvement.

### Experimental broader module coverage

The standard sequential allocation remains the default. Choose the separate
Coverage warm-once menu item or pass `coverage` after the budget/deadline
on `warm-for` to distribute the same bounded budget across observed modules,
redistributing smaller module capacity. A 32 MiB budget for 64 sufficiently
large modules plans 512 KiB per module instead of filling the first eight
4 MiB caps. The same read-rate, idle/CPU/memory, stale metadata and deadlines
apply. Actual reads may stop early. Wider file coverage is not evidence that
more critical pages were loaded. The local Photoshop harness supports separate strategy comparisons and
`--compare-strategies`, which uses all six counterbalanced orders of baseline,
sequential and coverage with the same requested `--budget-mib 16|32|64`.
It reports click-to-ready and all-in preparation plus ready separately, keeping
worst as well as median, net and wins. A skipped warm or failed ordinary close
leaves the comparison incomplete; no inferred speedup is presented. Avoid
treating mixed OS cache as cold.

For applications that load modules gradually, the new explicit
`learn-series` command (or Learn a short module series from standby) captures
2–8 bounded snapshots 250 ms apart from one verified, same-logon live process
handle. Modules are deduplicated and ordered by first observation, with the
same approved local installation and count limits. The sample series expires
after four seconds (cooperative OS calls), fails on process exit or incomplete
enumeration, and does not launch/close an app. This is observation of mapped
modules during the sampled interval, not proof of startup-critical I/O.
The dashboard also retains the original Standby tracking handle before and after the observation; a reused PID cannot qualify if that original process exited. Profile remains private and existing profile files are never overwritten.

Use `check-for <installation> <executable> <private-profile>` to verify exact
match, approved root, bounded input and module metadata without warming or
starting the application. This is profile validation, not a read-access
guarantee; the actual guarded warm operation rechecks each opened file.
The independent Photoshop comparison validates the profile explicitly and
checks its bounded content hash remains unchanged throughout the run. Each comparison arm samples whole-system CPU before preparation for 750 ms; missing or delayed samples or a within-pair spread above 15 percentage points stop the comparison before the next warm or launch.


### Experimental image-section allocation (CLI only)

`warm-for ... 32 5 image-sections` is a separate opt-in alternative.
It retains the same cross-module coverage budget and reads at most the
same per-file cap. After a counted initial prefix read of an exact
verified regular module, it parses only the bounded PE header/section
table as data. Valid, non-overlapping read-only initialized/code raw
file ranges beyond the prefix get equal shares; eligible gaps fill the
remaining budget. Invalid or truncated tables fall back to ordinary
prefix coverage. No image mapping, executable permission, loading code,
injection or arbitrary paths are involved. All offsets are bounded by
the actual verified file length, with existing cancellation, idle,
CPU/commit, pace and deadline controls. JSON records actual
`section_modules` and `section_bytes`; fallback-only runs do not qualify
as a strategy measurement. Compare separately with
`benchmark_smart_cache_adobe.py --strategy image-sections`.
This heuristic is not a startup trace and no speedup is established.
Sequential and coverage remain the established choices; the GUI default
is unchanged.

The initial CPU/render observation checks explicit cancellation and the
cooperative deadline while waiting, before any file preparation. After each
file's final read, including a partial-budget read, a new memory/commit
query checks the budget independent of the normal CPU sample cadence.
A missing or insufficient observation ends preparation instead of reporting
a successful cache operation. A synchronous OS call remains non-interruptible.
