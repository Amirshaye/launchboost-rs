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
from benchmark_synthetic import trial,WORK

ARMS=("off","original","candidate")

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

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--original",required=True,type=Path)
    parser.add_argument("--candidate",required=True,type=Path)
    parser.add_argument("--original-sha256",required=True)
    parser.add_argument("--output",required=True,type=Path)
    parser.add_argument("--blocks",type=int,choices=(1,2),default=1)
    parser.add_argument("--allow-cpu-load",action="store_true")
    args=parser.parse_args()
    if os.name!="nt" or (os.getenv("GITHUB_ACTIONS")!="true" and not args.allow_cpu_load):
        parser.error("Hosted Windows or explicitly authorized idle local machine only")
    paths={k:getattr(args,k).resolve(strict=True) for k in ("original","candidate")}
    if any(p.name.casefold()!="launchboost-gui.exe" or not p.is_file() for p in paths.values()) or running(paths["original"]):
        parser.error("Use exact verified GUI binaries and close any existing dashboard")
    hashes={k:sha256_file(p) for k,p in paths.items()}
    if hashes["original"]!=args.original_sha256.casefold() or hashes["original"]==hashes["candidate"]:
        parser.error("Original executable identity mismatch or identical binaries")
    args.output.mkdir(parents=True,exist_ok=False)
    report_file=args.output/"synthetic-three-arm.json";orders=trial_order(args.blocks)
    report=dict(method="fixed external zlib CPU workload to successful exit, not window or Adobe readiness",
                gui_sha256=hashes,logical_cpus=os.cpu_count(),pairs=len(orders),status="in_progress",
                pressure_state="preconditioned by separate first-loaded transition",transition_probes=[],rows=[])
    probe=Probe();probe.normalize_controller()
    try:
        start=time.perf_counter()
        p=subprocess.Popen([sys.executable,"-c",WORK,"60"],creationflags=NORMAL)
        if p.wait(timeout=20)!=0:raise RuntimeError("Calibration workload failed")
        loops=min(480,max(60,round(60*.65/max(.05,time.perf_counter()-start))))
        report["loops"]=loops
        for count in (0,min(os.cpu_count() or 1,4)):
            root=args.output/f"pressure-{count}";root.mkdir()
            with pressure(count,root) as workers:
                if count:
                    row=trial(probe,loops,None,workers)
                    row.update(workers=count,mode="off",kind="first-loaded-transition")
                    report["transition_probes"].append(row)
                    report_file.write_text(json.dumps(report,indent=2),encoding="utf-8")
                for pair,order in enumerate(orders):
                    for mode in order:
                        if running(paths["original"]):raise RuntimeError("Unexpected dashboard process")
                        with (nullcontext(None) if mode=="off" else dashboard(probe,paths[mode])) as gui:
                            row=trial(probe,loops,gui,workers)
                        row.update(pair=pair,mode=mode,workers=count)
                        report["rows"].append(row)
                        report_file.write_text(json.dumps(report,indent=2),encoding="utf-8")
                        print(json.dumps({k:v for k,v in row.items() if k!="priority_cpu_timeline"}),flush=True)
                        time.sleep(.15)
        if any(sha256_file(p)!=hashes[k] for k,p in paths.items()):raise RuntimeError("Binary changed during trial")
        report["summary"]=summary(report["rows"],len(orders));report["status"]="complete"
        print(json.dumps(report["summary"],indent=2))
    except BaseException:
        report["status"]="incomplete";raise
    finally:
        report_file.write_text(json.dumps(report,indent=2),encoding="utf-8")
if __name__=="__main__":main()
