"""Dedicated Windows CI comparison of external synthetic CPU work to exit.

This is not Adobe readiness, game readiness, or proof of a real-PC benefit.
Measures candidate Live Boost vs no launcher and records target priority,
system CPU, process CPU/I/O, and competing workers' CPU time. No cache flush,
app changes, user data or forced termination.
"""
import argparse
from contextlib import nullcontext
import json
import os
from pathlib import Path
import random
import subprocess
import sys
import time

from benchmark_adobe import running, sha256_file
from benchmark_adobe_boost import Probe, dashboard, pressure, system_cpu_pct, NORMAL, ABOVE

WORK="""import sys,zlib
data=bytes(1024*1024)
result=0
for _ in range(int(sys.argv[1])):result^=len(zlib.compress(data,6))
assert isinstance(result,int)
"""

def trial(probe,loops,gui,workers):
    if any(w.poll() is not None for w in workers):
        raise RuntimeError("CPU pressure ended early")
    before_bg=sum(probe.counters(w)["cpu_ms"] for w in workers)
    before_gui=probe.counters(gui)["cpu_ms"] if gui else None
    sys_before=probe.system()
    start=time.perf_counter()
    p=subprocess.Popen([sys.executable,"-c",WORK,str(loops)],creationflags=NORMAL)
    priorities=[]
    until=time.monotonic()+35
    while p.poll() is None and time.monotonic()<until:
        priorities.append(probe.priority(p))
        time.sleep(.015)
    if p.poll() is None:
        raise TimeoutError("Test-created workload not finished, no termination was requested")
    if p.returncode!=0: raise RuntimeError("Synthetic workload failed")
    wall=(time.perf_counter()-start)*1000
    sys_after=probe.system()
    if any(w.poll() is not None for w in workers):
        raise RuntimeError("CPU pressure ended before workload completion")
    after_bg=sum(probe.counters(w)["cpu_ms"] for w in workers)
    after_gui=probe.counters(gui)["cpu_ms"] if gui else None
    return dict(wall_ms=wall,process_counters=probe.counters(p),
                priority_samples=sum(v is not None for v in priorities),
                target_above_normal_samples=priorities.count(ABOVE),
                system_cpu_pct=system_cpu_pct(sys_before,sys_after),
                gui_cpu_ms=(after_gui-before_gui) if gui else None,
                background_cpu_ms_per_wall_ms=(after_bg-before_bg)/wall if workers else None)

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--gui",required=True,type=Path)
    parser.add_argument("--output",required=True,type=Path)
    parser.add_argument("--allow-cpu-load",action="store_true",help="explicit opt-in for a local idle machine")
    args=parser.parse_args()
    if os.name!="nt" or (os.getenv("GITHUB_ACTIONS")!="true" and not args.allow_cpu_load):
        parser.error("Windows CI or explicitly authorized idle local machine only")
    gui=args.gui.resolve(strict=True)
    if gui.name.casefold()!="launchboost-gui.exe" or running(gui):
        parser.error("use an exact verified binary; close any existing dashboard")
    args.output.mkdir(parents=True,exist_ok=False)
    report_file=args.output/"synthetic-live-report.json"
    hashes=sha256_file(gui)
    probe=Probe()
    probe.normalize_controller()
    report=dict(method="fixed zlib CPU work from external process start to successful exit, no app/window readiness",
                gui_sha256=hashes,logical_cpus=os.cpu_count(),pairs=4,status="in_progress",rows=[])
    try:
        # Calibrate once on this runner, then freeze the CPU workload for all
        # compared arms. The calibration is not part of the performance result.
        start=time.perf_counter()
        p=subprocess.Popen([sys.executable,"-c",WORK,"60"],creationflags=NORMAL)
        if p.wait(timeout=20)!=0:raise RuntimeError("Calibration workload failed")
        duration=max(.05,time.perf_counter()-start)
        loops=min(480,max(60,round(60*.65/duration)))
        report["loops"]=loops
        for count in (0,min(os.cpu_count() or 1,4)):
            order=[False,True]*2
            random.Random(4809).shuffle(order)
            root=args.output/f"pressure-{count}";root.mkdir()
            with pressure(count,root) as workers:
                for pair,first in enumerate(order):
                    for enabled in (first,not first):
                        with (dashboard(probe,gui) if enabled else nullcontext(None)) as active:
                            row=trial(probe,loops,active,workers)
                        row.update(pair=pair,enabled=enabled,workers=count)
                        report["rows"].append(row)
                        report_file.write_text(json.dumps(report,indent=2),encoding="utf-8")
                        print(json.dumps(row),flush=True)
                        time.sleep(.15)
        if sha256_file(gui)!=hashes:raise RuntimeError("Dashboard binary changed during measurement")
        report["status"]="complete"
    except BaseException as e:
        report["status"]="incomplete";report["error"]=str(e);raise
    finally:
        report_file.write_text(json.dumps(report,indent=2),encoding="utf-8")
    print("Synthetic CPU-exit comparison complete; real Adobe acceleration not established.",flush=True)

if __name__=="__main__":
    main()
