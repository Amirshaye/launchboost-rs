"""Dedicated Windows CI comparison of external synthetic CPU work to exit.

This is not Adobe readiness, game readiness, or proof of a real-PC benefit.
Measures candidate Live Boost vs no launcher and records target priority,
system CPU, process CPU/I/O, and competing workers' CPU time. No cache flush,
app changes, user data or forced termination.
"""
import argparse
import ctypes as C
from ctypes import wintypes as W
from contextlib import nullcontext
import json
import math
import statistics
import os
from pathlib import Path
import random
import subprocess
import sys
import time

from benchmark_adobe import running, sha256_file, require_no_creative_apps
from benchmark_adobe_boost import Probe, dashboard, pressure, system_cpu_pct, NORMAL, ABOVE

WORK="""import sys,zlib
data=bytes(1024*1024)
result=0
for _ in range(int(sys.argv[1])):result^=len(zlib.compress(data,6))
assert isinstance(result,int)
"""

def balanced_order(pairs, seed, first):
    if pairs<2 or pairs%2:raise ValueError("An even number of pairs is required")
    order=[False,True]*(pairs//2)
    random.Random(seed).shuffle(order)
    if order[0]!=first:
        i=order.index(first)
        order[0],order[i]=order[i],order[0]
    return order

def paired_summary(rows):
    """Retain every completed pair, including severe tail regressions."""
    groups={}
    for row in rows:
        mode=row["enabled"]
        wall=row["wall_ms"]
        if type(mode) is not bool or not isinstance(wall,(int,float)) or isinstance(wall,bool) or not math.isfinite(wall) or wall<=0:
            raise ValueError("Invalid trial")
        pair=groups.setdefault(row["workers"],{}).setdefault(row["pair"],{})
        if mode in pair:raise ValueError("Duplicate arm")
        pair[mode]=wall
    output=[]
    for workers,pairs in sorted(groups.items()):
        if not pairs or any(set(p)!={False,True} for p in pairs.values()):raise ValueError("Incomplete pair")
        baseline=[p[False] for p in pairs.values()]
        live=[p[True] for p in pairs.values()]
        savings=[100*(a-b)/a for a,b in zip(baseline,live)]
        output.append(dict(workers=workers,pairs=len(savings),wins=sum(v>0 for v in savings),
          median_paired_saving_pct=statistics.median(savings),
          net_saving_ms=sum(baseline)-sum(live),worst_paired_saving_pct=min(savings),
          baseline_max_ms=max(baseline),live_max_ms=max(live),
          max_slowdown_ratio=max(b/a for a,b in zip(baseline,live))))
    return output

def process_times(probe,p):
    ticks=[C.c_uint64() for _ in range(4)]
    if not probe.k.GetProcessTimes(W.HANDLE(int(p._handle)),*(C.byref(t) for t in ticks)):
        return None
    return [t.value for t in ticks]

def process_lifetime_ms(probe,p):
    """Kernel timestamps distinguish target lifetime from polling delay."""
    ticks=process_times(probe,p)
    if not ticks or not ticks[0] or ticks[1]<ticks[0]:return None
    return (ticks[1]-ticks[0])/10000

def local_preflight(gui=None):
    # Hosted CI is isolated; an explicitly permitted local CPU load test
    # must not compete with an existing user render or editor.
    if os.getenv("GITHUB_ACTIONS")!="true":
        require_no_creative_apps(exclude_pid=gui.pid if gui is not None else None)

def trial(probe,loops,gui,workers):
    if any(w.poll() is not None for w in workers):
        raise RuntimeError("CPU pressure ended early")
    before_bg=sum(probe.counters(w)["cpu_ms"] for w in workers)
    before_gui=probe.counters(gui)["cpu_ms"] if gui else None
    sys_before=probe.system()
    local_preflight(gui)
    start=time.perf_counter()
    p=subprocess.Popen([sys.executable,"-c",WORK,str(loops)],creationflags=NORMAL)
    spawned=time.perf_counter()
    priorities=[]
    timeline=[]
    next_observation=spawned
    previous=spawned
    longest_gap=0.
    until=time.monotonic()+35
    while p.poll() is None and time.monotonic()<until:
        now=time.perf_counter()
        longest_gap=max(longest_gap,now-previous)
        previous=now
        cls=probe.priority(p)
        priorities.append(cls)
        if now>=next_observation and len(timeline)<400:
            ticks=process_times(probe,p)
            timeline.append(dict(ms=(now-start)*1000,priority=cls,
                                 cpu_ms=(ticks[2]+ticks[3])/10000 if ticks else None))
            next_observation=now+.1
        time.sleep(.015)
    if p.poll() is None:
        raise TimeoutError("Test-created workload not finished, no termination was requested")
    if p.returncode!=0: raise RuntimeError("Synthetic workload failed")
    observed=time.perf_counter()
    wall=(observed-start)*1000
    longest_gap=max(longest_gap,observed-previous)
    lifetime=process_lifetime_ms(probe,p)
    sys_after=probe.system()
    if any(w.poll() is not None for w in workers):
        raise RuntimeError("CPU pressure ended before workload completion")
    after_bg=sum(probe.counters(w)["cpu_ms"] for w in workers)
    after_gui=probe.counters(gui)["cpu_ms"] if gui else None
    return dict(wall_ms=wall,spawn_return_ms=(spawned-start)*1000,
                process_lifetime_ms=lifetime,poll_gap_max_ms=longest_gap*1000,
                priority_cpu_timeline=timeline,
                process_counters=probe.counters(p),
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
    parser.add_argument("--first-loaded-arm",choices=("off","on"),default="off",
                        help="vary which arm comes first to investigate a repeatable first-run tail")
    parser.add_argument("--seed",type=int,default=4809)
    parser.add_argument("--resident",action="store_true",
                        help="diagnostic: keep one dashboard and switch only the monitor on/off")
    parser.add_argument("--settled",action="store_true",
                        help="separate diagnostic: record the first loaded OFF probe before steady-state pairs")
    args=parser.parse_args()
    if os.name!="nt" or (os.getenv("GITHUB_ACTIONS")!="true" and not args.allow_cpu_load):
        parser.error("Windows CI or explicitly authorized idle local machine only")
    gui=args.gui.resolve(strict=True)
    if gui.name.casefold()!="launchboost-gui.exe" or running(gui):
        parser.error("use an exact verified binary; close any existing dashboard")
    local_preflight()
    args.output.mkdir(parents=True,exist_ok=False)
    report_file=args.output/"synthetic-live-report.json"
    hashes=sha256_file(gui)
    probe=Probe()
    probe.normalize_controller()
    report=dict(method="fixed zlib CPU work from external process start to successful exit, no app/window readiness",
                gui_sha256=hashes,logical_cpus=os.cpu_count(),pairs=8,seed=args.seed,first_loaded_arm=args.first_loaded_arm,
                comparison="resident dashboard (monitor on vs off)" if args.resident else "fresh dashboard vs no dashboard",
                pressure_state="preconditioned by separate first-loaded probe" if args.settled else "includes first loaded trial",
                status="in_progress",transition_probes=[],rows=[],comparison_arms=("off","on"))
    try:
        # Calibrate once on this runner, then freeze the CPU workload for all
        # compared arms. The calibration is not part of the performance result.
        start=time.perf_counter()
        p=subprocess.Popen([sys.executable,"-c",WORK,"60"],creationflags=NORMAL)
        if p.wait(timeout=20)!=0:raise RuntimeError("Calibration workload failed")
        duration=max(.05,time.perf_counter()-start)
        loops=min(480,max(60,round(60*.65/duration)))
        report["loops"]=loops
        with (dashboard(probe,gui) if args.resident else nullcontext(None)) as resident:
            for count in (0,min(os.cpu_count() or 1,4)):
                # For this separate comparison the dashboard exists before
                # contention. Start the pressure workers with monitor off.
                if resident:probe.set_dashboard_live(resident,False)
                order=balanced_order(8,args.seed+count, args.first_loaded_arm=="on" if count else True)
                root=args.output/f"pressure-{count}";root.mkdir()
                local_preflight(resident)
                with pressure(count,root) as workers:
                    if count and args.settled:
                        # Predeclared, separate transition measurement. Keep
                        # its full result; never silently drop a slow sample.
                        row=trial(probe,loops,resident,workers)
                        row.update(workers=count,enabled=False,kind="first-loaded-transition")
                        report["transition_probes"].append(row)
                        report_file.write_text(json.dumps(report,indent=2),encoding="utf-8")
                        print(json.dumps({k:v for k,v in row.items() if k!="priority_cpu_timeline"}),flush=True)
                        time.sleep(.15)
                    for pair,first in enumerate(order):
                        for enabled in (first,not first):
                            if resident:
                                probe.set_dashboard_live(resident,enabled)
                                row=trial(probe,loops,resident,workers)
                            else:
                                with (dashboard(probe,gui) if enabled else nullcontext(None)) as active:
                                    row=trial(probe,loops,active,workers)
                            row.update(pair=pair,enabled=enabled,workers=count)
                            report["rows"].append(row)
                            report_file.write_text(json.dumps(report,indent=2),encoding="utf-8")
                            print(json.dumps({k:v for k,v in row.items() if k!="priority_cpu_timeline"}),flush=True)
                            time.sleep(.15)
        if sha256_file(gui)!=hashes:raise RuntimeError("Dashboard binary changed during measurement")
        report["summary"]=paired_summary(report["rows"])
        print(json.dumps(report["summary"]),flush=True)
        report["status"]="complete"
    except BaseException as e:
        report["status"]="incomplete";report["error"]=str(e);raise
    finally:
        report_file.write_text(json.dumps(report,indent=2),encoding="utf-8")
    print("Synthetic CPU-exit comparison complete; real Adobe acceleration not established.",flush=True)

if __name__=="__main__":
    main()
