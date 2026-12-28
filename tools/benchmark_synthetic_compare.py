"""Balanced released vs candidate vs off synthetic Windows comparison.

Same fixed CPU workload, same machine and predeclared pressure transition.
No claim of Adobe/window readiness. Original and candidate use exact
verified binaries, old and new dashboards are never open simultaneously.
"""
import argparse
from contextlib import nullcontext
import json
import math
import os
from pathlib import Path
import statistics
import subprocess
import sys
import time
from benchmark_adobe import running,sha256_file
from benchmark_adobe_boost import Probe,dashboard,pressure,trial_order,NORMAL
from benchmark_synthetic import trial,WORK,local_preflight

ARMS=("off","original","candidate")

def pressure_worker_lifetime(blocks):
    if type(blocks) is not int or blocks not in (1,2):
        raise ValueError("One or two matched blocks required")
    # Two matched blocks keep the same preconditioned pressure throughout
    # all 36 loaded launches plus the separate resident observations.
    return 360 if blocks==2 else 180


def summary(rows,pairs_expected):
    groups={}
    for row in rows:
        mode=row["mode"];wall=row["wall_ms"];pair_id=row["pair"]
        if mode not in ARMS or type(pair_id) is not int or type(wall) not in (int,float) or not math.isfinite(wall) or wall<=0:
            raise ValueError("Invalid trial")
        pair=groups.setdefault(row["workers"],{}).setdefault(pair_id,{})
        if mode in pair:raise ValueError("Duplicate arm")
        pair[mode]=wall
    out=[]
    for workers,pairs in sorted(groups.items()):
        if set(pairs)!=set(range(pairs_expected)) or any(set(p)!=set(ARMS) for p in pairs.values()):
            raise ValueError("Incomplete or unmatched triples")
        for a,b in (("off","original"),("off","candidate"),("original","candidate")):
            base=[p[a] for p in pairs.values()];target=[p[b] for p in pairs.values()]
            deltas=[100*(x-y)/x for x,y in zip(base,target)]
            out.append(dict(workers=workers,baseline=a,test=b,pairs=len(deltas),
                            wins=sum(v>0 for v in deltas),median_paired_saving_pct=statistics.median(deltas),
                            net_saving_ms=sum(base)-sum(target),worst_paired_saving_pct=min(deltas),
                            baseline_max_ms=max(base),test_max_ms=max(target)))
    return out

def resident_measure(probe,gui,workers,seconds):
    """No new app launch: measure exact resident dashboard resource usage."""
    if gui.poll() is not None or any(w.poll() is not None for w in workers):
        raise RuntimeError("Resident overhead fixture unavailable")
    local_preflight(gui)
    before=probe.counters(gui)
    system_before=probe.system()
    start=time.perf_counter()
    time.sleep(seconds)
    elapsed=(time.perf_counter()-start)*1000
    system_after=probe.system()
    after=probe.counters(gui)
    if gui.poll() is not None or any(w.poll() is not None for w in workers):
        raise RuntimeError("Resident overhead fixture ended early")
    delta=after["cpu_ms"]-before["cpu_ms"]
    if delta<0 or elapsed<=0:raise RuntimeError("Invalid resident counters")
    private,working=probe.memory(gui)
    idle=system_after[0]-system_before[0];total=system_after[1]-system_before[1]
    return dict(observed_ms=elapsed,dashboard_cpu_ms=delta,private_mib=private,
                working_set_mib=working,system_cpu_pct=100*(1-idle/total) if 0<=idle<=total and total>0 else None)

def overhead_summary(rows):
    groups={}
    for row in rows:
        mode=row.get("mode");repeat=row.get("repeat");cpu=row.get("dashboard_cpu_ms");wall=row.get("observed_ms")
        if (mode not in ("original","candidate") or type(repeat) is not int or repeat not in (0,1)
            or any(type(n) not in (int,float) or not math.isfinite(n) for n in (cpu,wall))
            or cpu<0 or wall<=0):
            raise ValueError("Invalid resident overhead record")
        group=groups.setdefault(row["workers"],{})
        key=(mode,repeat)
        if key in group:raise ValueError("Duplicate resident sample")
        group[key]=row
    out=[]
    for workers,rows_by_key in sorted(groups.items()):
        if set(rows_by_key)!={(m,r) for m in ("original","candidate") for r in (0,1)}:
            raise ValueError("Incomplete resident observations")
        for mode in ("original","candidate"):
            trials=[rows_by_key[mode,r] for r in (0,1)]
            cpu=sum(v["dashboard_cpu_ms"] for v in trials);wall=sum(v["observed_ms"] for v in trials)
            out.append(dict(workers=workers,mode=mode,observations=2,cpu_ms=cpu,observed_ms=wall,
                            cpu_ms_per_second=1000*cpu/wall,
                            median_private_mib=statistics.median(v["private_mib"] for v in trials),
                            median_working_set_mib=statistics.median(v["working_set_mib"] for v in trials)))
    return out

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--original",required=True,type=Path)
    parser.add_argument("--candidate",required=True,type=Path)
    parser.add_argument("--original-sha256",required=True)
    parser.add_argument("--output",required=True,type=Path)
    parser.add_argument("--blocks",type=int,choices=(1,2),default=1)
    parser.add_argument("--allow-cpu-load",action="store_true")
    parser.add_argument("--settle-before-trial-ms",type=int,choices=(0,1500),default=0,
                        help="additional equal observation delay before every trial, to exercise a settled monitor")
    parser.add_argument("--overhead-seconds",type=int,choices=(0,5,10),default=0,
                        help="separate counterbalanced resident observation without launches")
    args=parser.parse_args()
    if os.name!="nt" or (os.getenv("GITHUB_ACTIONS")!="true" and not args.allow_cpu_load):
        parser.error("Hosted Windows or explicitly authorized idle local machine only")
    paths={k:getattr(args,k).resolve(strict=True) for k in ("original","candidate")}
    if any(p.name.casefold()!="launchboost-gui.exe" or not p.is_file() for p in paths.values()) or running(paths["original"]):
        parser.error("Use exact verified GUI binaries and close any existing dashboard")
    hashes={k:sha256_file(p) for k,p in paths.items()}
    if hashes["original"]!=args.original_sha256.casefold() or hashes["original"]==hashes["candidate"]:
        parser.error("Original executable identity mismatch or identical binaries")
    local_preflight()
    args.output.mkdir(parents=True,exist_ok=False)
    report_file=args.output/"synthetic-three-arm.json";orders=trial_order(args.blocks)
    report=dict(method="fixed external zlib CPU workload to successful exit, not window or Adobe readiness",
                gui_sha256=hashes,logical_cpus=os.cpu_count(),pairs=len(orders),status="in_progress",comparison_arms=ARMS,
                pressure_state="preconditioned by separate first-loaded transition",transition_probes=[],rows=[],
                resident_overhead=[],extra_settle_before_trial_ms=args.settle_before_trial_ms,
                worker_lifetime_seconds=pressure_worker_lifetime(args.blocks))
    probe=Probe();probe.normalize_controller()
    try:
        start=time.perf_counter()
        p=subprocess.Popen([sys.executable,"-c",WORK,"60"],creationflags=NORMAL)
        if p.wait(timeout=20)!=0:raise RuntimeError("Calibration workload failed")
        loops=min(480,max(60,round(60*.65/max(.05,time.perf_counter()-start))))
        report["loops"]=loops
        for count in (0,min(os.cpu_count() or 1,4)):
            root=args.output/f"pressure-{count}";root.mkdir()
            local_preflight()
            with pressure(count,root,report["worker_lifetime_seconds"]) as workers:
                if count:
                    row=trial(probe,loops,None,workers)
                    row.update(workers=count,mode="off",kind="first-loaded-transition")
                    report["transition_probes"].append(row)
                    report_file.write_text(json.dumps(report,indent=2),encoding="utf-8")
                for pair,order in enumerate(orders):
                    for mode in order:
                        if running(paths["original"]):raise RuntimeError("Unexpected dashboard process")
                        with (nullcontext(None) if mode=="off" else dashboard(probe,paths[mode])) as gui:
                            if args.settle_before_trial_ms:time.sleep(args.settle_before_trial_ms/1000)
                            row=trial(probe,loops,gui,workers)
                        row.update(pair=pair,mode=mode,workers=count)
                        report["rows"].append(row)
                        report_file.write_text(json.dumps(report,indent=2),encoding="utf-8")
                        print(json.dumps({k:v for k,v in row.items() if k!="priority_cpu_timeline"}),flush=True)
                        time.sleep(.15)
                if args.overhead_seconds:
                    # Separate from launch trials; two equally timed,
                    # counterbalanced observations of each resident monitor.
                    for repeat,order in enumerate((("original","candidate"),("candidate","original"))):
                        for mode in order:
                            with dashboard(probe,paths[mode]) as gui:
                                row=resident_measure(probe,gui,workers,args.overhead_seconds)
                            row.update(mode=mode,workers=count,repeat=repeat)
                            report["resident_overhead"].append(row)
                            report_file.write_text(json.dumps(report,indent=2),encoding="utf-8")
        if any(sha256_file(p)!=hashes[k] for k,p in paths.items()):raise RuntimeError("Binary changed during trial")
        report["summary"]=summary(report["rows"],len(orders))
        if args.overhead_seconds:report["resident_overhead_summary"]=overhead_summary(report["resident_overhead"])
        report["status"]="complete"
        print(json.dumps(report["summary"],indent=2))
    except BaseException as exc:
        report["status"]="incomplete";report["failure_type"]=type(exc).__name__;raise
    finally:
        report_file.write_text(json.dumps(report,indent=2),encoding="utf-8")
if __name__=="__main__":main()
