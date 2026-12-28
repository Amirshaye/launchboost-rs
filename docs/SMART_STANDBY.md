# Smart Standby (experimental component)

Smart Standby can shift an ordinary start earlier, on explicit user request.
It does **not** make a closed-to-ready launch faster by itself. It is not a
service: opening LaunchBoost, reading the status, minimizing the dashboard,
restoring a preference, and closing LaunchBoost must never start an
application. Do not configure this component as an automatic startup task.

## Interface and status

Wire `pub mod standby;` in the crate root and retain one
`standby::Standby` controller per dashboard. Call `start` only from a new
explicit action for a user-selected trusted local executable. Confirm the
user understands the application will be launched normally now and consume
memory; the app can be minimized by the user afterward.

```rust,ignore
use launchboost::standby::{MemoryPolicy, Standby, StandbyStatus};
let mut standby = Standby::default();
// In a separate, explicit UI "Start standby now" action only:
// selected_executable: &std::path::Path is the user's selection.
let status = standby.start(selected_executable, MemoryPolicy::default())?;
// UI polling calls standby.observe() only, never start().
```

- `AlreadyRunning { pid }`: an exact matching live process was observed
  in this Windows session. Readiness and file-open behavior remain unknown.
- `ExistingOtherSession { pid }`: matching process elsewhere; don't claim
  it's available in the current desktop. Do not start another instance.
- `Started { pid }`: a new ordinary process was created and is still alive
  at the observation. This is not a claim that the program is ready.
- `Exited { pid, code }`: the observed process exited; don't silently retry.
  It may have delegated to another process. Reuse is not inferred.
- `Idle`: controller is not tracking a process.
- An error means a new process was not intentionally started, except an
  observation failure after successful creation (in which case the controller
  retains its handle). Display the error; don't auto-retry.

The selector is limited to absolute paths resolving to regular `.exe` files
on local fixed drives. The executable starts with its normal working
directory, privileges and Windows UI behavior; no arguments, shell,
interception, hidden windows, launch shortcuts, registry changes, or app
modifications. No data leaves the machine.

Existing-instance detection enumerates a process snapshot, matches executable
basename then exact canonical image path, verifies liveness through a
query/synchronization handle, and distinguishes Windows sessions. Inaccessible
matching processes cause a conservative refusal unless an exact live match
already blocks a start. There is no global single-instance guarantee: launch
races, aliases/hardlinks, app-specific helpers or broker processes can bypass
a snapshot match. A detected process may belong to another user in the current
session and is never controlled or terminated by this component.

Detach only releases monitoring handles. The user must close an application
through its ordinary UI. Do not implement standby eviction by killing apps,
closing windows, trimming somebody else's working set, or cancelling their
work. Ordinary Start refuses a different app while a live active standby is
tracked; the explicit Additional actions can track up to three apps total.
Detaching doesn't stop or free the application's memory.

## Admission

Set the estimated peak from the specific application's measured standby memory;
the 4 GiB default is deliberately an estimate, not a measured Adobe result.
Valid estimates: 256 MiB–16 GiB. Unknown estimates or counters should not be
presented as measured evidence. The policy requires available physical memory
and available commit to each meet:

```
max(2 GiB, ceil(physical RAM / 5)) + estimated application peak
```

For a 64 GiB system using the 4 GiB estimate, the threshold is approximately
16.8 GiB. This admission check doesn't enforce a RAM limit. Once open, the
application may allocate more memory. The explicit check status action reads available system RAM/commit and optional exact owned process counters and provides a low-reserve advisory. It never automatically closes or evicts the app.

## Test before claiming performance

Adobe second-invocation reuse on Amir's PC is unverified. Run the synthetic
Photoshop benchmark in `tools/benchmark_adobe.py` when Windows and the user are
available, with no existing open user project. Verify the actual requested
document is responsive in the original instance and that any second invocation
exits naturally. Report request-to-ready time, preparation time, all-in time,
and resident memory separately. Report separate closed-to-ready comparisons
for cold/warm starts where applicable. Do not describe resident-process reuse
as a cold-launch acceleration or promise a numerical benefit without evidence.

The component uses documented Win32 process image, drive and memory APIs:
[QueryFullProcessImageNameW](https://learn.microsoft.com/windows/win32/api/winbase/nf-winbase-queryfullprocessimagenamew),
[ProcessIdToSessionId](https://learn.microsoft.com/windows/win32/api/processthreadsapi/nf-processthreadsapi-processidtosessionid),
[GetDriveTypeW](https://learn.microsoft.com/windows/win32/api/fileapi/nf-fileapi-getdrivetypew), and
[GlobalMemoryStatusEx](https://learn.microsoft.com/windows/win32/api/sysinfoapi/nf-sysinfoapi-globalmemorystatusex).

An opt-in **Start once at next safe idle window** action arms a single normal
start for up to five minutes. It waits for the same fail-closed idle, CPU and
memory gate used by Smart Cache, then repeats the RAM admission check. Explicit
cancellation, closing the dashboard, or changing the selected target stops the
pending request cooperatively. A concurrent cancellation inside the ordinary
OS spawn call cannot undo an application already created. There is no
persistent autostart, automatic relaunch, or automatic eviction.

For independent Photoshop standby measurements, 2/4-pair runs are diagnostic
pilots: raw request/preparation timings are retained without a comparative
savings percentage. Repeated >=8-pair runs include the worst click-time pair,
net **all-in** change, and maximum observed preparation memory (not a true
process peak). Separate request-ready memory values are recorded for both
arms. Reuse requires the exact original process to respond to the synthetic
request and the ordinary second invocation to exit successfully.

### Check the owned standby window (development)

The optional short window probe inspects only the exact child process that
this standby controller started. It never observes an existing/other-session
application, activates a window, sends input, restarts or closes anything.
A check lasts up to two seconds and reports a stable responsive titled
window, no observed proxy, exit or cancellation. The elapsed time is the
duration of this check, **not application launch time**; even a responsive
window is not necessarily ready to edit, load a document or render.

### Explicit additional standby applications (development)

The ordinary start action still refuses a different app while a live active
standby is tracked. Use the separate **Start additional selected standby**
or **Arm additional selected standby** action and confirm the selected
executable to track up to three apps. No app is added automatically when
a picker changes selection. At each new owned start, the admission check
reserves the ordinary minimum RAM/commit headroom, the new app's explicit
estimated peak, and potential remaining growth for the other tracked owned
apps. Remaining growth uses the smaller of observed working set and private
commit; missing counters conservatively reserve the entire estimate. This
is a conservative estimate, not guaranteed maximum demand.

Selecting a tracked executable and checking status switches active tracking
without starting it, and shows all tracked names and remaining estimates.
Smart Cache learning and window checks use the exact selected tracked app.
Duplicate selection does not start another process. Detaching a selected
app or all tracking, closing the dashboard, or naturally exiting any app
never closes another app or creates a persistent scheduler. A new start
prunes only handles of confirmed exited apps. Native synthetic fixture
tests verify additional admission, distinct PIDs, duplicate refusal,
switching and natural exits; memory admission may safely decline on small
test hosts. Adobe use and resource cost still require real-PC measurement.

### Final admission recheck

Before a new standby process is spawned, LaunchBoost now re-evaluates the
remaining growth in all tracked standby apps and available physical RAM and
commit, after the second exact-process duplicate check. If the refreshed
resources no longer satisfy admission or cannot be queried, no process is
started. The check is not an atomic reservation: Windows and other processes
can still allocate memory immediately afterwards. Existing tracked instances
remain untouched.
