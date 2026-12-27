"""Explicit local Photoshop Smart Cache OFF vs prewarm comparison.

Uses an existing private profile learned for the exact installed executable.
No cache flush, priority changes to existing apps, user documents or forced
termination. Not a cold-start benchmark: OS cache is mixed/warm.
"""
import argparse
import json
import math
import os
from pathlib import Path
import random
import subprocess
import time

from benchmark_adobe import Windows,png,sha256_file,running
from benchmark_adobe_boost import other_adobe_running,NORMAL

def preparation(data,expected_strategy="sequential"):
    """Validate successful observed reads, never treat a skipped gate as warm."""
    if not isinstance(data,dict):raise ValueError("Invalid preparation observation")
    fields=[data.get(k) for k in ("files","bytes_read","effective_budget_bytes")]
    if any(type(n) is not int for n in fields):raise ValueError("Invalid read counters")
    files,read,budget=fields
    elapsed=data.get("elapsed_ms")
    if (expected_strategy not in ("sequential","coverage") or data.get("strategy")!=expected_strategy
        or data.get("stop") not in ("Complete","Budget","Deadline")
        or not 1<=files<=64 or not 0<read<=budget<=64*1024*1024
        or type(elapsed) not in (int,float) or not math.isfinite(elapsed) or not 0<=elapsed<=60000):
        raise ValueError("No valid Smart Cache preparation; stop instead of reporting a false warm trial")
    return dict(stop=data["stop"],files=files,bytes_read=read,effective_budget_bytes=budget,elapsed_ms=elapsed,strategy=expected_strategy)

def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--exe",required=True,type=Path)
    p.add_argument("--cache",required=True,type=Path)
    p.add_argument("--install-root",required=True,type=Path)
    p.add_argument("--profile",required=True,type=Path)
    p.add_argument("--output",required=True,type=Path)
    p.add_argument("--pairs",type=int,choices=(2,4,8),default=8)
    p.add_argument("--pilot",action="store_true")
    p.add_argument("--strategy",choices=("sequential","coverage"),default="sequential")
    args=p.parse_args()
    if os.name!="nt" or os.getenv("GITHUB_ACTIONS")=="true":p.error("Explicit local Windows test only")
    exe=args.exe.absolute();cache=args.cache.resolve(strict=True)
    # Pass the original absolute paths to the Rust guard; resolving them here
    # would conceal a linked/junction ancestor from its fail-closed checks.
    root=args.install_root.absolute();profile=args.profile.absolute()
    if exe.name.casefold()!="photoshop.exe" or not exe.is_file() or cache.name.casefold()!="launchboost-smart-cache.exe" or not cache.is_file():
        p.error("Choose installed Photoshop.exe and exact verified Smart Cache CLI")
    if other_adobe_running() or running(Path("launchboost-gui.exe")):p.error("Close Adobe editors and dashboard first")
    args.output.mkdir(parents=True,exist_ok=False)
    file=args.output/"smart-cache-adobe-report.json"
    win=Windows();hashes=dict(executable_sha256=sha256_file(exe),cache_sha256=sha256_file(cache))
    count=1 if args.pilot else args.pairs
    order=["baseline"] if args.pilot else ["baseline","warm"]*(count//2)
    random.Random(39173).shuffle(order)
    report=dict(method="Photoshop synthetic document-ready, independent closed process, mixed OS cache; no cache flush",
                status="in_progress",strategy=args.strategy,pairs=count,rows=[],**hashes)
    try:
        for i,first in enumerate(order):
            for mode in (first,"warm" if first=="baseline" else "baseline"):
                if other_adobe_running() or running(Path("launchboost-gui.exe")):raise RuntimeError("Unexpected editor or dashboard; stopping")
                image=args.output/f"LB_cache_{i}_{mode}.png";png(image,(20,40,60))
                warm=None;prep_ms=0.
                if mode=="warm":
                    start=time.perf_counter()
                    output=subprocess.run([str(cache),"warm-for",str(root),str(exe),str(profile),"32","5",args.strategy],
                                          check=True,capture_output=True,text=True,timeout=40)
                    prep_ms=(time.perf_counter()-start)*1000
                    raw=json.loads(output.stdout)
                    report["last_preparation_stop"]=raw.get("stop") if isinstance(raw,dict) and raw.get("stop") in ("Complete","Budget","Deadline","Busy","Stale","ReadError","Cancelled","NoBudget","Unsupported") else "unknown"
                    warm=preparation(raw,args.strategy)
                    if other_adobe_running():raise RuntimeError("Unexpected Adobe process after preparation")
                start=time.perf_counter()
                child=subprocess.Popen([str(exe),str(image.resolve())],cwd=exe.parent,creationflags=NORMAL)
                win.ready(child,image.stem,time.monotonic()+120)
                ready=(time.perf_counter()-start)*1000
                row=dict(pair=i,variant=mode,ready_ms=ready,readiness_event="photoshop-document",
                         total_ms=ready+prep_ms,warm_ms=prep_ms,preparation=warm,
                         process_counters=win.counters(child))
                win.close_owned(child,image.stem)
                report["rows"].append(row)
                file.write_text(json.dumps(report,indent=2),encoding="utf-8")
                print(json.dumps(row),flush=True)
                time.sleep(1)
        if sha256_file(exe)!=hashes["executable_sha256"] or sha256_file(cache)!=hashes["cache_sha256"]:raise RuntimeError("Test binary changed")
        report["status"]="pilot" if args.pilot else "complete"
    except BaseException:
        report["status"]="incomplete";raise
    finally:
        file.write_text(json.dumps(report,indent=2),encoding="utf-8")

if __name__=="__main__":main()
