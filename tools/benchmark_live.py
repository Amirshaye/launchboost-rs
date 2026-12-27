"""External launch comparison on a dedicated Windows runner. Never run arbitrary inputs."""
from ctypes import WinDLL, byref, c_ulong, c_uint64, c_void_p, addressof, create_unicode_buffer
from pathlib import Path
from statistics import median
from contextlib import contextmanager
import json, os, random, shutil, subprocess, sys, time
from get_game import game_command

user = WinDLL('user32', use_last_error=True)
kernel = WinDLL('kernel32', use_last_error=True)
user.FindWindowW.restype = c_void_p
user.GetDlgItem.restype = c_void_p
user.SendMessageW.argtypes = [c_void_p, c_ulong, c_void_p, c_void_p]
kernel.GetPriorityClass.argtypes = [c_void_p]
ONE_SEC = 10_000_000
# The CI task runner may use Below Normal. Keep every benchmark participant
# at the same ordinary desktop starting priority in BOTH arms, including load.
NORMAL = subprocess.NORMAL_PRIORITY_CLASS
PAIRS = 8
SEED = 2846

def times(p):
    values = [c_uint64() for _ in range(4)]
    if not kernel.GetProcessTimes(c_void_p(int(p._handle)), *(byref(x) for x in values)):
        raise OSError("Unable to read process timing")
    birth, end, k, u = [x.value for x in values]
    return (end-birth)/10_000, (k+u)/10_000

def poll(fn, limit=10):
    deadline = time.monotonic()+limit
    while time.monotonic()<deadline:
        if result := fn():
            return result
        time.sleep(.025)
    raise TimeoutError(f"Condition not met: {fn}")

class Dashboard:
    def __init__(self, p):
        def own_window():
            hwnd = user.FindWindowW("LaunchBoostNativeWindow", None)
            pid = c_ulong()
            if hwnd and user.GetWindowThreadProcessId(c_void_p(hwnd),byref(pid)) and pid.value==p.pid:
                return c_void_p(hwnd)
        self.window = poll(own_window)
        self.button = c_void_p(poll(lambda: user.GetDlgItem(self.window,119)))
        poll(lambda: bool(user.IsWindowVisible(self.window)))
        if not self.caption().startswith("Live Boost ON"):
            raise RuntimeError(self.caption())
        user.ShowWindow(self.window, 6)  # SW_MINIMIZE
        if not user.IsIconic(self.window):
            raise RuntimeError("LaunchBoost was not minimized")

    def caption(self):
        buf = create_unicode_buffer(128)
        user.SendMessageW(self.button, 13, len(buf), addressof(buf))
        return buf.value

    def enable(self, on):
        expected = "Live Boost ON" if on else "Live Boost OFF"
        if not self.caption().startswith(expected):
            user.SendMessageW(self.window, 0x111,119,self.button)
        if not self.caption().startswith(expected) or "errors" in self.caption():
            raise RuntimeError(self.caption())

    def count(self):
        label = self.caption()
        if "errors" in label or "unavailable" in label:
            raise RuntimeError(label)
        return int(label.split()[-2]) if label.endswith("total") else 0

@contextmanager
def dashboard(path):
    p = subprocess.Popen([str(path)],creationflags=NORMAL)
    try:
        ui = Dashboard(p)
        try:
            yield ui,p
        finally:
            user.PostMessageW(ui.window,0x10,0,0)
            if p.wait(timeout=10)!=0:
                raise RuntimeError("GUI did not close normally")
    finally:
        if p.poll() is None:
            p.kill()  # test-created UI only, if unresponsive

@contextmanager
def pressure(count, root):
    # Bounded compression workers at normal priority, one per logical CPU.
    # Workers predate the monitor. No CPU affinity changes, no cache flushing.
    stop = root/f"end-load-{count}"
    code = """import pathlib,sys,time,zlib
data=bytes(1024*1024)
stop=pathlib.Path(sys.argv[1])
limit=time.monotonic()+240
while not stop.exists() and time.monotonic()<limit:
    zlib.compress(data,6)
"""
    children=[]
    try:
        for _ in range(count):
            children.append(subprocess.Popen([sys.executable,"-c",code,str(stop)],creationflags=NORMAL))
        time.sleep(.6)
        yield children
    finally:
        stop.touch()
        for p in children:
            p.wait(timeout=10)

def verify_restore(ui):
    # A separate, ordinary sibling under CPU pressure. Test automatic expiry
    # and explicit OFF, including a process already open before the next ON.
    for early in (True,False):
        ui.enable(False)
        ui.enable(True)
        time.sleep(.4)
        p = subprocess.Popen([sys.executable,"-c","import sys;sys.stdin.readline()"],stdin=subprocess.PIPE,creationflags=NORMAL)
        priority=lambda:kernel.GetPriorityClass(c_void_p(int(p._handle)))
        try:
            print("priority at creation",priority(),"dashboard",ui.caption(),flush=True)
            try:
                poll(lambda:priority()==0x8000, 3)
            except TimeoutError:
                print("priority after wait",priority(),"dashboard",ui.caption(),flush=True)
                raise
            if early: ui.enable(False)
            poll(lambda:priority()==0x20, 2 if early else 7)
            if early:
                ui.enable(True)
                time.sleep(.4)
                if priority()!=0x20: raise RuntimeError("Existing process was boosted")
        finally:
            p.stdin.close()
            p.wait(10)
    print("PASS: external launch, manual OFF, automatic expiry, existing process unchanged",flush=True)

def run(cmd, cwd):
    start=time.perf_counter_ns()
    with subprocess.Popen(cmd,cwd=cwd,creationflags=NORMAL,stdin=subprocess.DEVNULL,stdout=subprocess.DEVNULL) as app:
        try:
            code=app.wait(30)
        except subprocess.TimeoutExpired:
            app.kill()
            raise
        elapsed=(time.perf_counter_ns()-start)/1e6
        lifetime,cpu=times(app)
        if code or lifetime<=0: raise RuntimeError(f"Workload failed: {code}")
        return {"wall_ms":elapsed,"lifetime_ms":lifetime,"cpu_ms":cpu}

def measure(app, cmd, cwd, ui, gui, workers, rng):
    ui.enable(False)
    run(cmd,cwd)
    order=[False,True]*(PAIRS//2)
    rng.shuffle(order)
    rows=[]
    for idx,first in enumerate(order):
        for on in (first,not first):
            if any(p.poll() is not None for p in workers):
                raise RuntimeError("Background load ended early")
            ui.enable(on)
            time.sleep(.35)
            before=ui.count()
            gui_cpu=times(gui)[1]
            row=run(cmd,cwd)
            row["gui_cpu_ms"]=times(gui)[1]-gui_cpu
            time.sleep(.18)
            row.update(pair=idx,enabled=on,boost_count=ui.count()-before,first=on==first)
            rows.append(row)
    off=[r for r in rows if not r['enabled']]
    on=[r for r in rows if r['enabled']]
    def summary(key):
        a=median(r[key] for r in off)
        b=median(r[key] for r in on)
        deltas=[100*(1-y[key]/x[key]) for x,y in zip(off,on)]
        return dict(off_ms=round(a,2),on_ms=round(b,2),median_paired_pct=round(median(deltas),2),
                    wins=sum(x>0 for x in deltas),net_ms=round(sum(x[key]-y[key] for x,y in zip(off,on)),2))
    result=dict(app=app,workers=len(workers),pairs=PAIRS,boosted_trials=sum(r['boost_count']>0 for r in on),
                wall=summary("wall_ms"),lifetime=summary("lifetime_ms"))
    print(json.dumps(result),flush=True)
    return dict(**result,samples=rows)

def main():
    if os.getenv("GITHUB_ACTIONS")!="true":
        raise RuntimeError("Run the External Windows launches workflow on a disposable runner")
    # Hosted Windows runners inherit Below Normal. The external clock must
    # be scheduled too, or it can miss the entire five-second test interval.
    this_process=c_void_p(-1)
    if not kernel.SetPriorityClass(this_process,NORMAL) or kernel.GetPriorityClass(this_process)!=NORMAL:
        raise RuntimeError("Benchmark controller was not scheduled at Normal")
    gui=Path(sys.argv[1]).resolve()
    root=Path(sys.argv[2]).resolve()
    game,=root.rglob('openttd.exe')
    # Construct an actual Python IDLE editor. Require an initial mapped
    # editor window and idle-event processing before a cooperative shutdown.
    editor="""import tkinter as tk
from idlelib.editor import EditorWindow
root=tk.Tk()
root.withdraw()
editor=EditorWindow(root=root)
root.update()
if not editor.top.winfo_ismapped(): raise RuntimeError("IDLE not mapped")
root.destroy()
"""
    cases=[("PowerShell",[shutil.which("powershell.exe"),"-NoProfile","-NonInteractive","-Command","exit 0"],root),
           ("IDLE editor",[sys.executable,"-c",editor],root),
           ("OpenTTD JGR 0.74.0",game_command(game),game.parent)]
    rng=random.Random(SEED)
    report=dict(cpus=os.cpu_count(),seed=SEED,initial_priority="NORMAL_PRIORITY_CLASS",results=[])
    for count in [min(os.cpu_count(),8),0]:
        with pressure(count,root) as workers, dashboard(gui) as (ui,process):
            if count:
                print("CPU workers",len(workers),[times(p)[1] for p in workers],flush=True)
                verify_restore(ui)
            for name,cmd,cwd in cases:
                report["results"].append(measure(name,cmd,cwd,ui,process,workers,rng))
                Path("live-report.json").write_text(json.dumps(report,indent=2))
if __name__=="__main__": main()
