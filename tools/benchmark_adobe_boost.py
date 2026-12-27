"""Balanced local Photoshop OFF / released / candidate launch comparison.

Windows, explicitly authorized local PC only; use a time with no open Adobe
work. Synthetic documents, ordinary process starts and graceful closes.
No cache flush, process killing, licensing/preferences changes or publication.
"""
import argparse
import ctypes as C
from ctypes import wintypes as W
from contextlib import contextmanager, nullcontext
import itertools
import json
import os
from pathlib import Path
import random
import subprocess
import sys
import time

from benchmark_adobe import Windows, png, running, sha256_file

MODES=("off","original","candidate")
NORMAL=0x20
ABOVE=0x8000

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
        self.u.GetDlgItem.argtypes=[W.HWND,C.c_int]
        self.u.GetDlgItem.restype=W.HWND
        self.u.ShowWindow.argtypes=[W.HWND,C.c_int]
        self.u.IsIconic.argtypes=[W.HWND]
        self.u.IsIconic.restype=W.BOOL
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

    def caption(self,button):
        buf=C.create_unicode_buffer(256)
        out=C.c_size_t()
        if not self.u.SendMessageTimeoutW(button,0x000D,len(buf),C.addressof(buf),2,250,C.byref(out)):
            raise RuntimeError("Owned dashboard label is not responsive")
        return buf.value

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
def pressure(count,root):
    if count==0:
        yield []
        return
    stop=root/"stop"; workers=[]
    code="""import pathlib,sys,time,zlib
stop=pathlib.Path(sys.argv[1]); deadline=time.monotonic()+180
data=bytes(1024*1024)
while time.monotonic()<deadline and not stop.exists(): zlib.compress(data,6)
"""
    try:
        for _ in range(count):
            workers.append(subprocess.Popen([sys.executable,"-c",code,str(stop)],creationflags=NORMAL))
        time.sleep(.8)
        yield workers
    finally:
        stop.touch()
        # Our workers cooperatively exit. Never kill a process.
        for p in workers:p.wait(timeout=15)

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--exe",required=True,type=Path)
    parser.add_argument("--original",required=True,type=Path)
    parser.add_argument("--candidate",required=True,type=Path)
    parser.add_argument("--output",required=True,type=Path)
    parser.add_argument("--blocks",type=int,choices=(1,2),default=1)
    parser.add_argument("--workers",type=int,default=0,help="bounded synthetic CPU workers, 0 for ordinary idle comparison")
    parser.add_argument("--pilot",action="store_true",help="one trial per arm; no balanced performance claim")
    args=parser.parse_args()
    if os.name!="nt":parser.error("run on Windows")
    exe=args.exe.resolve(strict=True)
    if exe.name.casefold()!="photoshop.exe" or not exe.is_file():parser.error("choose Photoshop.exe")
    paths={k:getattr(args,k).resolve(strict=True) for k in ("original","candidate")}
    if any(p.name.casefold()!="launchboost-gui.exe" or not p.is_file() for p in paths.values()):
        parser.error("use the exact verified original and candidate portable launchboost-gui.exe")
    hashes={k:sha256_file(p) for k,p in paths.items()}
    if hashes["original"]==hashes["candidate"]:parser.error("the two binaries are identical")
    max_workers=min(24,os.cpu_count() or 1)
    if not 0<=args.workers<=max_workers:parser.error(f"workers must be 0..{max_workers}")
    if running(exe) or any(running(p) for p in paths.values()):
        parser.error("Close Photoshop and LaunchBoost; existing processes are never touched")
    probe=Probe()
    probe.normalize_controller()
    args.output.mkdir(parents=True,exist_ok=False)
    report_file=args.output/"adobe-boost-report.json"
    orders=[MODES] if args.pilot else trial_order(args.blocks)
    report=dict(method="requested synthetic PNG, stable responsive Photoshop window, closed process before each trial, mixed OS cache; no cache flush",
                exe_sha256=sha256_file(exe),gui_sha256=hashes,workers=args.workers,pairs=len(orders),
                status="in_progress",pilot=args.pilot,rows=[])
    try:
        for pair,order in enumerate(orders):
            for mode in order:
                if running(exe) or any(running(p) for p in paths.values()):
                    raise RuntimeError("Unexpected existing application; stopping.")
                root=args.output/f"trial-{pair}-{mode}";root.mkdir()
                image=root/f"LB_Photoshop_{pair}_{mode}.png";png(image,(20,40,60))
                with pressure(args.workers,root) as workers, (nullcontext(None) if mode=="off" else dashboard(probe,paths[mode])) as gui:
                    if any(w.poll() is not None for w in workers):
                        raise RuntimeError("Pressure ended before launch.")
                    before_bg=sum(probe.counters(w)["cpu_ms"] for w in workers)
                    before_gui=probe.counters(gui)["cpu_ms"] if gui else None
                    system_before=probe.system()
                    start=time.perf_counter()
                    p=subprocess.Popen([str(exe),str(image.resolve())],cwd=exe.parent,creationflags=NORMAL)
                    priority=[]
                    probe.ready(p,image.stem,time.monotonic()+120,lambda target:priority.append(probe.priority(target)))
                    ready=(time.perf_counter()-start)*1000
                    system_after=probe.system()
                    if any(w.poll() is not None for w in workers):
                        raise RuntimeError("Pressure ended before readiness.")
                    after_bg=sum(probe.counters(w)["cpu_ms"] for w in workers)
                    after_gui=probe.counters(gui)["cpu_ms"] if gui else None
                    cpu=probe.counters(p)
                    private,working=probe.memory(p)
                    row=dict(pair=pair,mode=mode,workers=args.workers,ready_ms=ready,
                             process_counters=cpu,private_mib=private,working_set_mib=working,
                             system_cpu_pct=system_cpu_pct(system_before,system_after),
                             priority_samples=sum(v is not None for v in priority),
                             target_above_normal_samples=priority.count(ABOVE),
                             gui_cpu_ms=(after_gui-before_gui) if gui else None,
                             background_cpu_ms_per_wall_ms=(after_bg-before_bg)/ready if workers else None)
                    probe.close_owned(p,image.stem)
                report["rows"].append(row)
                report_file.write_text(json.dumps(report,indent=2),encoding="utf-8")
                print(json.dumps(row),flush=True)
                time.sleep(1)
        if any(sha256_file(paths[k])!=hashes[k] for k in paths):
            raise RuntimeError("Dashboard binary changed during measurement")
        report["status"]="pilot" if args.pilot else "complete"
    except BaseException as e:
        report["status"]="incomplete";report["error"]=str(e);raise
    finally:
        report_file.write_text(json.dumps(report,indent=2),encoding="utf-8")

if __name__=="__main__":
    main()
