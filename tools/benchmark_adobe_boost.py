"""Balanced local Adobe OFF / released / candidate launch comparison.

Windows, explicitly authorized local PC only; use a time with no open Adobe
work. Synthetic documents, ordinary process starts and graceful closes.
No cache flush, process killing, licensing/preferences changes or publication.
"""
import argparse
import ctypes as C
from ctypes import wintypes as W
from contextlib import contextmanager, ExitStack, nullcontext
import itertools
import math
import statistics
import json
import os
from pathlib import Path
import random
import re
import subprocess
import sys
import time

from benchmark_adobe import (Windows, png, running, sha256_file,
                             other_adobe_running, require_no_creative_apps,
                             SessionIdleGuard, InputInterrupted)

MODES=("off","original","candidate")
NORMAL=0x20
ABOVE=0x8000
ADOBE_APPLICATIONS={"photoshop.exe":"photoshop","afterfx.exe":"after effects",
                    "adobe premiere pro.exe":"premiere pro"}
# No user-supplied arbitrary window-title expressions. Each proxy is only a
# visible responsive application window, not a document/editing-ready claim.
def app_readiness(executable,mode):
    name=executable.name.casefold()
    if name not in ADOBE_APPLICATIONS:raise ValueError("Choose a supported Adobe executable.")
    if mode=="photoshop-document" and name!="photoshop.exe":
        raise ValueError("Document readiness is currently supported only for Photoshop.")
    if mode=="application-window" and name=="photoshop.exe":
        raise ValueError("Use the stronger Photoshop synthetic-document readiness test.")
    return ADOBE_APPLICATIONS[name]

def proxy_window_title(title, cls, expected):
    title=title.casefold();cls=cls.casefold()
    return expected in title and "splash" not in title and "splash" not in cls and cls!="#32770"

def trial_order(blocks=1):
    if not 1<=blocks<=2:
        raise ValueError("one or two balanced blocks")
    rng=random.Random(2749)
    result=[]
    for _ in range(blocks):
        block=list(itertools.permutations(MODES))
        rng.shuffle(block)
        result.extend(block)
    return result

def system_cpu_pct(start,end):
    idle,total=end[0]-start[0],end[1]-start[1]
    if total<=0 or idle<0 or idle>total: return None
    return 100*(1-idle/total)

def bounded_prelaunch_sample(read,group_count,sleep=time.sleep,clock=time.monotonic):
    """Observe all system processors over a bounded 750 ms interval.

    GetSystemTimes may be restricted to a processor group on large hosts;
    neither missing counters nor a delayed interval qualify as a sample.
    Return the end counters for the separately measured during-launch rate.
    """
    try:
        if group_count()!=1:return None,None
        started=clock()
        before=read()
        sleep(.75)
        after=read()
        if not .75<=clock()-started<=1.5:return None,None
        value=system_cpu_pct(before,after)
        return (value,after) if value is not None else (None,None)
    except (OSError,AttributeError,TypeError):
        return None,None

def valid_prelaunch_arm(prior,load):
    """Reject missing samples and spread across *all* arms seen so far."""
    values=[*prior,load]
    return (all(type(v) in (int,float) and math.isfinite(v) and 0<=v<=100 for v in values)
            and max(values)-min(values)<=MAX_PRELAUNCH_SPREAD_PP)

def settle_existing_pressure(started, clock=time.monotonic, sleep=time.sleep, delay=5.0):
    """Match the age of already-running pressure workers across all arms.

    The dashboard must be started AFTER these worker processes exist. Its
    monitor can otherwise treat fresh sibling workers as eligible launches.
    Refuse a late controller instead of giving one arm more settling time.
    """
    elapsed=clock()-started
    if not 0<=elapsed<=delay:
        raise RuntimeError("Dashboard did not settle within the matched pressure window")
    sleep(delay-elapsed)
    elapsed=clock()-started
    if not delay<=elapsed<=delay+.75:
        raise RuntimeError("Matched pressure-settling window was missed")
    return elapsed


def normal_workers(probe, workers):
    return all(w.poll() is None and probe.priority(w)==NORMAL for w in workers)


def monitor_telemetry(text):
    """Parse only the fixed local-session numeric dashboard summary.

    No raw captions, process IDs, filenames, arbitrary strings or private
    history are stored. Counters are global monitor observations, not proof
    that the measured target received any particular priority lease.
    """
    header=re.search(r"(?m)^Live monitor: (running|stopped) \| ([0-9]+\.[0-9])s observed \| ([0-9]+) active / ([0-9]+) total leases \(([0-9]+) foreground\) \| ([0-9]+) scans \| ([0-9]+) errors",text)
    samples=re.search(r"(?m)^([0-9]+) CPU samples, ([0-9]+) busy, ([0-9]+) render-guarded; ([0-9]+) renderer checks; ([0-9]+) late \(>500 ms\) samples",text)
    gaps=re.search(r"(?m)^Maximum sample gap ([0-9]+) ms \| Maximum scan time ([0-9]+) ms",text)
    if not (header and samples and gaps):return None
    values=(*header.groups()[2:],*samples.groups(),*gaps.groups())
    if any(len(v)>12 for v in values) or len(header[2])>12:return None
    keys=("active_leases","total_leases","foreground_leases","scans","errors",
          "cpu_samples","busy_samples","render_guarded_samples","renderer_checks",
          "late_samples","max_sample_gap_ms","max_scan_ms")
    out=dict(running=header[1]=="running",uptime_s=float(header[2]),**dict(zip(keys,map(int,values))))
    if (out["active_leases"]>out["total_leases"] or out["foreground_leases"]>out["total_leases"] or
        out["busy_samples"]>out["cpu_samples"] or out["render_guarded_samples"]>out["busy_samples"] or
        out["late_samples"]>out["cpu_samples"]):return None
    return out


class Timeline:
    """Sparse observational samples; no paths or document titles."""
    def __init__(self,started,interval=.25,limit=480):
        self.started=started;self.interval=interval;self.limit=limit
        self.last=None;self.rows=[]
    def record(self,now,probe,target):
        if len(self.rows)>=self.limit or (self.last is not None and now-self.last<self.interval):return
        self.last=now
        row=dict(ms=round((now-self.started)*1000,3))
        # Unavailable metrics must not turn into zero or abort readiness.
        for key,source in (("process_counters",lambda:probe.counters(target)),
                           ("priority",lambda:probe.priority(target)),
                           ("memory",lambda:probe.memory(target))):
            try:
                value=source()
            except OSError:
                value=None
            if key=="memory":
                row["private_mib"],row["working_set_mib"]=value if value is not None else (None,None)
            else:row[key]=value
        self.rows.append(row)

# Same worker count and randomized order do not guarantee comparable
# contention. Use the actual observed BEFORE-launch CPU load, not load while
# the application is running (which is itself affected by the intervention).
MAX_PRELAUNCH_SPREAD_PP=15.0

def prelaunch_balance(rows):
    by_pair={}
    for row in rows:
        ident=row.get("pair")
        val=row.get("prelaunch_system_cpu_pct")
        if type(ident) is not int or ident<0 or type(val) not in (int,float) or not 0<=val<=100 or not math.isfinite(val):
            return dict(comparable=False,reason="missing_or_invalid_prelaunch_cpu",max_spread_pp=None,limit_pp=MAX_PRELAUNCH_SPREAD_PP)
        by_pair.setdefault(ident,[]).append(val)
    if not by_pair or any(len(values)!=len(MODES) for values in by_pair.values()):
        return dict(comparable=False,reason="incomplete_prelaunch_cpu_triples",max_spread_pp=None,limit_pp=MAX_PRELAUNCH_SPREAD_PP)
    spreads=[max(values)-min(values) for values in by_pair.values()]
    spread=max(spreads)
    return dict(comparable=spread<=MAX_PRELAUNCH_SPREAD_PP,
                reason="within_limit" if spread<=MAX_PRELAUNCH_SPREAD_PP else "unbalanced_prelaunch_cpu",
                max_spread_pp=round(spread,3),limit_pp=MAX_PRELAUNCH_SPREAD_PP)

def comparison_summary(rows,expected_pairs):
    """Only complete, gracefully closed, matched triples are comparable."""
    if type(expected_pairs) is not int or expected_pairs<2:
        raise ValueError("A balanced comparison requires at least two triples")
    grouped={}
    context=None
    for row in rows:
        mode=row.get("mode");pair=row.get("pair");ms=row.get("ready_ms")
        key=(row.get("workers"),row.get("readiness_event"))
        if context is None:context=key
        if key!=context or type(pair) is not int or not 0<=pair<expected_pairs or mode not in MODES             or type(ms) not in (int,float) or not math.isfinite(ms) or ms<=0 or row.get("closed_normally") is not True:
            raise ValueError("Invalid or unclosed trial")
        if any(field in row and row[field] is not True for field in
               ("worker_priority_normal_before","worker_priority_normal_after")):
            raise ValueError("Invalid competing worker priority evidence")
        if "pressure_settle_age_s" in row and row.get("workers",0)>0:
            settling=row["pressure_settle_age_s"]
            if type(settling) not in (int,float) or not 5<=settling<=5.75:
                raise ValueError("Missing or unequal pressure settling")
        trial=grouped.setdefault(pair,{})
        if mode in trial:raise ValueError("Duplicate arm")
        trial[mode]=ms
    if set(grouped)!=set(range(expected_pairs)) or any(set(trial)!=set(MODES) for trial in grouped.values()):
        raise ValueError("Incomplete matched triples")
    if not prelaunch_balance(rows)["comparable"]:
        raise ValueError("Inconclusive comparison: pre-launch CPU observations missing or differ by more than 15 percentage points within a triple.")
    out=[]
    for base,test in (("off","original"),("off","candidate"),("original","candidate")):
        a=[grouped[i][base] for i in range(expected_pairs)]
        b=[grouped[i][test] for i in range(expected_pairs)]
        pct=[(x-y)/x*100 for x,y in zip(a,b)]
        out.append(dict(baseline=base,test=test,pairs=expected_pairs,
                        baseline_median_ms=statistics.median(a),test_median_ms=statistics.median(b),
                        median_paired_saving_pct=statistics.median(pct),wins=sum(x>0 for x in pct),
                        net_saving_ms=sum(a)-sum(b),worst_paired_saving_pct=min(pct),
                        baseline_max_ms=max(a),test_max_ms=max(b)))
    return out

def wait_for(predicate, seconds=10):
    until=time.monotonic()+seconds
    while time.monotonic()<until:
        value=predicate()
        if value:return value
        time.sleep(.025)
    raise TimeoutError("Expected owned dashboard window was not observed.")

class Probe(Windows):
    def __init__(self):
        super().__init__()
        self.k.GetPriorityClass.argtypes=[W.HANDLE]
        self.k.GetPriorityClass.restype=W.DWORD
        self.k.SetPriorityClass.argtypes=[W.HANDLE,W.DWORD]
        self.k.SetPriorityClass.restype=W.BOOL
        self.k.GetSystemTimes.argtypes=[C.POINTER(C.c_uint64)]*3
        self.k.GetSystemTimes.restype=W.BOOL
        self.k.GetActiveProcessorGroupCount.argtypes=[]
        self.k.GetActiveProcessorGroupCount.restype=W.WORD
        self.u.GetDlgItem.argtypes=[W.HWND,C.c_int]
        self.u.GetDlgItem.restype=W.HWND
        self.u.ShowWindow.argtypes=[W.HWND,C.c_int]
        self.u.IsWindow.argtypes=[W.HWND]
        self.u.IsWindow.restype=W.BOOL
    def normalize_controller(self):
        # CI may start Below Normal. Normalize this dedicated benchmark
        # controller ONLY, before both arms; never alter pre-existing apps.
        own=W.HANDLE(-1)
        if self.k.GetPriorityClass(own)!=NORMAL:
            if not self.k.SetPriorityClass(own,NORMAL) or self.k.GetPriorityClass(own)!=NORMAL:
                raise RuntimeError("Benchmark controller could not use Normal priority")

    def priority(self,p):
        c=self.k.GetPriorityClass(W.HANDLE(int(p._handle)))
        return c or None

    def system(self):
        idle,kernel,user=[C.c_uint64() for _ in range(3)]
        if not self.k.GetSystemTimes(C.byref(idle),C.byref(kernel),C.byref(user)):
            raise OSError("Unable to read system CPU counters")
        return idle.value,kernel.value+user.value

    def prelaunch(self):
        return bounded_prelaunch_sample(self.system,self.k.GetActiveProcessorGroupCount)

    def caption(self,button,limit=256):
        buf=C.create_unicode_buffer(limit)
        out=C.c_size_t()
        if not self.u.SendMessageTimeoutW(button,0x000D,len(buf),C.addressof(buf),2,250,C.byref(out)):
            raise RuntimeError("Owned dashboard label is not responsive")
        return buf.value

    def dashboard_telemetry(self,p):
        """Best-effort fixed-format snapshot after readiness, never timed."""
        if p.poll() is not None:return None
        windows=[h for h,c,_ in self.windows(p.pid) if c=="LaunchBoostNativeWindow"]
        if len(windows)!=1:return None
        hwnd=windows[0]
        if not self.window_thread(hwnd,p.pid):return None
        button=self.u.GetDlgItem(hwnd,118);result=self.u.GetDlgItem(hwnd,124)
        if not button or not result:return None
        try:
            if self.caption(button)!="Telemetry":return None
            # A synchronous bounded WM_COMMAND completes the actual refresh
            # before reading the result; PostMessage followed by WM_GETTEXT
            # could otherwise return the previous dashboard snapshot.
            completed=C.c_size_t()
            if not self.u.SendMessageTimeoutW(hwnd,0x111,118,button,2|32,500,C.byref(completed)):
                return None
            if p.poll() is not None or not self.window_thread(hwnd,p.pid):return None
            return monitor_telemetry(self.caption(result,2048))
        except (OSError,RuntimeError):pass
        return None

    def proxy_windows(self,p,expected):
        result=[]
        for hwnd,cls,title in self.windows(p.pid):
            if not proxy_window_title(title,cls,expected):continue
            if self.eligible_responsive(hwnd,p.pid):result.append(hwnd)
        return result

    def failure_snapshot(self,p,expected,document):
        # Capture only after a failed readiness measurement, not in successful
        # timing samples. Never retain captions, classes, filenames or handles.
        result=dict(exit_code=p.poll(),visible_windows=[])
        if result["exit_code"] is not None:return result
        for hwnd,cls,title in self.windows(p.pid)[:8]:
            shape=self.window_shape(hwnd)
            shape.update(matches_expected=(cls=="Photoshop" and expected.casefold() in title.casefold()
                                          if document else proxy_window_title(title,cls,expected)),
                         responsive=self.responsive(hwnd))
            result["visible_windows"].append(shape)
        return result

    def ready_proxy(self,p,expected,deadline,observe=None):
        def unique_proxy():
            windows=self.proxy_windows(p,expected)
            return windows[0] if len(windows)==1 else None
        return self.wait_stable_window(p,deadline,unique_proxy,observe)

    def close_proxy(self,p,hwnd,expected,observe=None):
        if p.poll() is not None:raise RuntimeError("Adobe exited before ordinary close; trial not complete.")
        # Do not send close to an ambiguous, modal, changed, or old window.
        try:confirmed=self.ready_proxy(p,expected,time.monotonic()+3,observe)
        except TimeoutError as e:raise RuntimeError("Owned proxy window changed; leaving app open for inspection.") from e
        if confirmed!=hwnd:raise RuntimeError("Owned proxy window changed; leaving app open for inspection.")
        owner=W.DWORD()
        if p.poll() is not None or not self.u.GetWindowThreadProcessId(hwnd,C.byref(owner)) or owner.value!=p.pid:
            raise RuntimeError("Unable to request ordinary Adobe window close.")
        if observe is not None:observe(p)
        if not self.u.PostMessageW(hwnd,0x10,0,0):raise RuntimeError("Unable to request ordinary Adobe window close.")
        try:
            if p.wait(timeout=45)!=0:
                raise RuntimeError("Adobe exited with a nonzero status; trial not complete.")
        except subprocess.TimeoutExpired as e:
            raise RuntimeError("Adobe app did not close normally; no process was terminated.") from e

    def set_dashboard_live(self,p,enabled):
        """Toggle only the test-owned dashboard; verify the displayed state."""
        hwnd=wait_for(lambda:next((h for h,c,_ in self.windows(p.pid) if c=="LaunchBoostNativeWindow"),None))
        owner=W.DWORD()
        self.u.GetWindowThreadProcessId(hwnd,C.byref(owner))
        if owner.value!=p.pid:raise RuntimeError("Owned dashboard identity changed")
        button=self.u.GetDlgItem(hwnd,119)
        if not button:raise RuntimeError("Live Boost control unavailable")
        target="Live Boost ON" if enabled else "Live Boost OFF"
        def valid():
            label=self.caption(button)
            if "error" in label.casefold():raise RuntimeError("Live Boost reports a Windows error")
            if not (label.startswith("Live Boost ON") or label.startswith("Live Boost OFF")):
                raise RuntimeError("Unexpected Live Boost state")
            return label.startswith(target)
        if valid():return
        if not self.u.PostMessageW(hwnd,0x111,119,button):raise RuntimeError("Could not toggle owned dashboard")
        wait_for(valid,seconds=15)
        time.sleep(.7)


@contextmanager
def dashboard(probe,path):
    if running(path):
        raise RuntimeError("LaunchBoost dashboard already running; close it first.")
    p=subprocess.Popen([str(path)],cwd=path.parent,creationflags=NORMAL)
    hwnd=None
    try:
        hwnd=wait_for(lambda:next((h for h,c,_ in probe.windows(p.pid) if c=="LaunchBoostNativeWindow"),None))
        button=probe.u.GetDlgItem(hwnd,119)
        if not button or not probe.caption(button).startswith("Live Boost ON"):
            raise RuntimeError("Owned dashboard Live Boost ON not verified")
        probe.u.ShowWindow(hwnd,6)
        if not probe.u.IsIconic(hwnd):raise RuntimeError("Owned dashboard did not minimize")
        time.sleep(.7)
        yield p
    finally:
        if p.poll() is None:
            # Close only the actual owned dashboard. No fallback terminate.
            if not hwnd or not probe.u.IsWindow(hwnd):
                raise RuntimeError("Dashboard window not found; left process for inspection.")
            pid=W.DWORD();probe.u.GetWindowThreadProcessId(hwnd,C.byref(pid))
            if pid.value!=p.pid or not probe.u.PostMessageW(hwnd,0x10,0,0):
                raise RuntimeError("Unable to request ordinary dashboard close")
            p.wait(timeout=15)

@contextmanager
def pressure(count,root,worker_lifetime_seconds=180):
    # Every test-owned worker has a bounded independent lifetime, even if
    # the controller crashes. Longer synthetic matched runs need a longer
    # but still explicit cap; ordinary Adobe per-trial pressure remains 180s.
    if type(worker_lifetime_seconds) is not int or not 1<=worker_lifetime_seconds<=360:
        raise ValueError("Pressure worker lifetime must be 1..360 seconds")
    if count==0:
        yield []
        return
    stop=root/"stop"; workers=[]
    code="""import pathlib,sys,time,zlib
stop=pathlib.Path(sys.argv[1]); deadline=time.monotonic()+int(sys.argv[2])
data=bytes(1024*1024)
while time.monotonic()<deadline and not stop.exists(): zlib.compress(data,6)
"""
    try:
        for _ in range(count):
            workers.append(subprocess.Popen([sys.executable,"-c",code,str(stop),str(worker_lifetime_seconds)],creationflags=NORMAL))
        time.sleep(.8)
        yield workers
    finally:
        stop.touch()
        # Our workers cooperatively exit. Never kill a process.
        for p in workers:p.wait(timeout=15)

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--exe",required=True,type=Path)
    parser.add_argument("--readiness",choices=("photoshop-document","application-window"),default="photoshop-document",
                        help="application-window is an experimental proxy for After Effects/Premiere, not editing readiness")
    parser.add_argument("--original",required=True,type=Path)
    parser.add_argument("--candidate",required=True,type=Path)
    parser.add_argument("--output",required=True,type=Path)
    parser.add_argument("--blocks",type=int,choices=(1,2),default=1)
    parser.add_argument("--workers",type=int,default=0,help="bounded synthetic CPU workers, 0 for ordinary idle comparison")
    parser.add_argument("--pilot",action="store_true",help="one trial per arm; no balanced performance claim")
    parser.add_argument("--require-idle",type=int,choices=(60,120,300),
                        help="unattended test: require this many seconds of session input idle and stop on new input")
    args=parser.parse_args()
    if os.name!="nt":parser.error("run on Windows")
    exe=args.exe.resolve(strict=True)
    if not exe.is_file():parser.error("choose an installed Adobe executable")
    try:expected=app_readiness(exe,args.readiness)
    except ValueError as exc:parser.error(str(exc))
    document=args.readiness=="photoshop-document"
    paths={k:getattr(args,k).resolve(strict=True) for k in ("original","candidate")}
    if any(p.name.casefold()!="launchboost-gui.exe" or not p.is_file() for p in paths.values()):
        parser.error("use the exact verified original and candidate portable launchboost-gui.exe")
    hashes={k:sha256_file(p) for k,p in paths.items()}
    if hashes["original"]==hashes["candidate"]:parser.error("the two binaries are identical")
    max_workers=min(24,os.cpu_count() or 1)
    if not 0<=args.workers<=max_workers:parser.error(f"workers must be 0..{max_workers}")
    if other_adobe_running() or any(running(p) for p in paths.values()):
        parser.error("Close creative editors, media encoder and LaunchBoost; existing processes are never touched")
    probe=Probe()
    guard=SessionIdleGuard(probe.input_sample,args.require_idle) if args.require_idle else None
    def check_idle():
        if guard is not None:guard.check()
    try:check_idle()
    except InputInterrupted as exc:parser.error(str(exc))
    probe.normalize_controller()
    args.output.mkdir(parents=True,exist_ok=False)
    report_file=args.output/"adobe-boost-report.json"
    orders=[MODES] if args.pilot else trial_order(args.blocks)
    report=dict(method=("requested synthetic PNG, stable responsive Photoshop window" if document else
                        "generic unique titled responsive Adobe application-window proxy, not editing or document readiness")+
                        ", closed process before each trial, mixed OS cache; no cache flush",
                readiness=args.readiness,application=expected,
                exe_sha256=sha256_file(exe),gui_sha256=hashes,workers=args.workers,pairs=len(orders),
                status="in_progress",pilot=args.pilot,rows=[],comparison_arms=MODES,
                session_idle_guard_seconds=args.require_idle,
                pressure_protocol="existing pressure workers before dashboard; matched five-second settling window; normal worker priority before/after launch; 750 ms observed pre-launch load",
                timeline_scope="sparse counters on exact original process; not whole-app CPU or physical SSD traffic")
    try:
        for pair,order in enumerate(orders):
            loads=[]
            for mode in order:
                check_idle()
                if other_adobe_running() or any(running(p) for p in paths.values()):
                    raise RuntimeError("Unexpected existing application; stopping.")
                root=args.output/f"trial-{pair}-{mode}";root.mkdir()
                image=root/f"LB_Photoshop_{pair}_{mode}.png"
                if document:png(image,(20,40,60))
                # Start the competing workers before the controller so
                # they are pre-existing, not fresh siblings eligible for
                # the monitor's launch boost. Match pressure age on OFF/on
                # before the independent pre-launch CPU observation.
                with ExitStack() as stack:
                    workers=stack.enter_context(pressure(args.workers,root))
                    settled_from=time.monotonic()
                    gui=stack.enter_context(nullcontext(None) if mode=="off" else dashboard(probe,paths[mode]))
                    # Monitor counters observed BEFORE the matched settling
                    # deadline can distinguish pre-existing leases from new
                    # activity around the launch. Unsupported dashboards
                    # stay unknown; none of this is inside the launch clock.
                    check_idle()
                    monitor_before=probe.dashboard_telemetry(gui) if gui is not None else None
                    pressure_age=settle_existing_pressure(settled_from) if workers else None
                    if not normal_workers(probe,workers):
                        raise RuntimeError("Pressure workers exited or were not Normal priority before launch")
                    prelaunch_cpu,system_before=probe.prelaunch()
                    if not valid_prelaunch_arm(loads,prelaunch_cpu):
                        report["prelaunch_rejection"]=dict(pair=pair,mode=mode,cpu_pct=prelaunch_cpu)
                        raise RuntimeError("Missing or unequal pre-launch CPU sample; no further trial started.")
                    loads.append(prelaunch_cpu)
                    if not normal_workers(probe,workers):
                        raise RuntimeError("Pressure worker state changed before launch.")
                    before_bg=sum(probe.counters(w)["cpu_ms"] for w in workers)
                    before_gui=probe.counters(gui)["cpu_ms"] if gui else None
                    # Recheck after slow dashboard/worker setup, immediately
                    # before the timed region. The test-owned dashboard is expected.
                    require_no_creative_apps(exclude_pid=gui.pid if gui is not None else None)
                    check_idle()
                    row=dict(pair=pair,mode=mode,workers=args.workers,readiness_event=args.readiness,
                             prelaunch_system_cpu_pct=prelaunch_cpu,closed_normally=False,
                             worker_priority_normal_before=True,pressure_settle_age_s=pressure_age)
                    if gui is not None:row["monitor_telemetry_before"]=monitor_before
                    report["rows"].append(row)
                    start=time.perf_counter()
                    timeline=Timeline(start);priority=[]
                    row["startup_timeline"]=timeline.rows
                    def observe(target):
                        check_idle()
                        now=time.perf_counter()
                        priority.append(probe.priority(target))
                        timeline.record(now,probe,target)
                    try:
                        p=subprocess.Popen([str(exe),str(image.resolve())] if document else [str(exe)],
                                           cwd=exe.parent,creationflags=NORMAL)
                        row["spawn_return_ms"]=(time.perf_counter()-start)*1000
                        try:
                            if document:hwnd=probe.ready(p,image.stem,time.monotonic()+120,observe)
                            else:hwnd=probe.ready_proxy(p,expected,time.monotonic()+120,observe)
                        except InputInterrupted:
                            raise
                        except (TimeoutError,RuntimeError):
                            try:row["readiness_failure"]=probe.failure_snapshot(p,image.stem if document else expected,document)
                            except (OSError,RuntimeError):row["readiness_failure"]=None
                            raise
                        ready=(time.perf_counter()-start)*1000
                        check_idle()
                        row["ready_ms"]=ready
                        system_after=probe.system()
                        row["worker_priority_normal_after"]=normal_workers(probe,workers)
                        if not row["worker_priority_normal_after"]:
                            raise RuntimeError("Pressure worker state changed before readiness.")
                        after_bg=sum(probe.counters(w)["cpu_ms"] for w in workers)
                        after_gui=probe.counters(gui)["cpu_ms"] if gui else None
                        try:cpu=probe.counters(p)
                        except OSError:cpu=None
                        try:private,working=probe.memory(p)
                        except OSError:private,working=None,None
                        row.update(process_counters=cpu,private_mib=private,working_set_mib=working,
                                   system_cpu_pct=system_cpu_pct(system_before,system_after),
                                   priority_samples=sum(v is not None for v in priority),
                                   target_above_normal_samples=priority.count(ABOVE),
                                   gui_cpu_ms=(after_gui-before_gui) if gui else None,
                                   background_cpu_ms_per_wall_ms=(after_bg-before_bg)/ready if workers else None)
                        # Optional monitor-wide diagnostic is collected only
                        # after all measured timing/counters, not in the timed
                        # region. Unsupported older dashboards remain unknown.
                        if gui is not None:
                            check_idle()
                            row["monitor_telemetry"]=probe.dashboard_telemetry(gui)
                        # Capture the observed result before requesting a close.
                        # If close fails, preserve this row without promoting a
                        # failed trial to a complete comparison.
                        report_file.write_text(json.dumps(report,indent=2),encoding="utf-8")
                    except InputInterrupted:
                        row["session_input_interrupted"]=True
                        raise
                    finally:
                        report_file.write_text(json.dumps(report,indent=2),encoding="utf-8")
                # The timing and counters were captured under the declared
                # pressure. Stop and join only our synthetic CPU workers,
                # and close the owned dashboard, BEFORE the ordinary editor
                # close. A transient saturated WM_NULL failure is not a
                # reason to terminate or skip exact document verification.
                row["pressure_released_before_close"]=True
                try:
                    if p.poll() is not None:raise RuntimeError("Adobe exited before ordinary close; trial not complete.")
                    check_idle()
                    if document:probe.close_owned(p,image.stem,lambda _:check_idle())
                    else:probe.close_proxy(p,hwnd,expected,lambda _:check_idle())
                    if p.poll() is None:raise RuntimeError("Owned Adobe application remains open.")
                    row["closed_normally"]=True
                except InputInterrupted:
                    row["session_input_interrupted"]=True
                    raise
                finally:
                    report_file.write_text(json.dumps(report,indent=2),encoding="utf-8")
                print(json.dumps({k:v for k,v in row.items() if k!="startup_timeline"}),flush=True)
                time.sleep(1)
        if any(sha256_file(paths[k])!=hashes[k] for k in paths) or sha256_file(exe)!=report["exe_sha256"]:
            raise RuntimeError("An executable changed during measurement")
        check_idle()
        report["prelaunch_load_balance"]=prelaunch_balance(report["rows"])
        if not args.pilot:
            report["summary"]=comparison_summary(report["rows"],len(orders))
        report["status"]="pilot" if args.pilot else "complete"
    except BaseException as e:
        report["status"]="incomplete";report["error"]=str(e);raise
    finally:
        report_file.write_text(json.dumps(report,indent=2),encoding="utf-8")

if __name__=="__main__":
    main()
