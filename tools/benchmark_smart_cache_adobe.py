"""Explicit local Photoshop Smart Cache OFF vs prewarm comparison.

Uses an existing private profile learned for the exact installed executable.
No cache flush, priority changes to existing apps, user documents or forced
termination. Not a cold-start benchmark: OS cache is mixed/warm.
"""
import argparse
import hashlib
import json
import math
import os
from pathlib import Path
import random
import itertools
import statistics
import subprocess
import time

from benchmark_adobe import png,sha256_file,running,require_no_creative_apps,SessionIdleGuard,InputInterrupted
from benchmark_adobe_boost import other_adobe_running,NORMAL,Probe,valid_prelaunch_arm

def preparation(data,expected_strategy="sequential",requested_mib=64,require_full_budget=False):
    """Validate successful observed reads, never treat a skipped gate as warm."""
    if not isinstance(data,dict):raise ValueError("Invalid preparation observation")
    fields=[data.get(k) for k in ("files","bytes_read","effective_budget_bytes")]
    if any(type(n) is not int for n in fields):raise ValueError("Invalid read counters")
    files,read,budget=fields
    elapsed=data.get("elapsed_ms")
    if (expected_strategy not in ("sequential","coverage","image-sections") or data.get("strategy")!=expected_strategy
        or data.get("stop") not in ("Complete","Budget","Deadline")
        or requested_mib not in (16,32,64) or not 1<=files<=64 or not 0<read<=budget<=requested_mib*1024*1024
        or type(elapsed) not in (int,float) or not math.isfinite(elapsed) or not 0<=elapsed<=60000):
        raise ValueError("No valid Smart Cache preparation; stop instead of reporting a false warm trial")
    if require_full_budget and budget!=requested_mib*1024*1024:
        raise ValueError("Resource admission reduced the requested budget; repeat the comparison with full headroom")
    if data["stop"]=="Budget" and read!=budget:
        raise ValueError("Inconsistent budget-stop observation")
    section_modules=data.get("section_modules",0);section_bytes=data.get("section_bytes",0)
    if type(section_modules) is not int or type(section_bytes) is not int or not 0<=section_modules<=files or not 0<=section_bytes<=read:
        raise ValueError("Invalid image-section read observations")
    if expected_strategy=="image-sections" and (section_modules==0 or section_bytes==0):
        raise ValueError("Image-section preparation fell back entirely; no valid strategy trial")
    if expected_strategy!="image-sections" and (section_modules or section_bytes):
        raise ValueError("Unexpected image-section observation for another strategy")
    return dict(stop=data["stop"],files=files,bytes_read=read,effective_budget_bytes=budget,elapsed_ms=elapsed,
                strategy=expected_strategy,section_modules=section_modules,section_bytes=section_bytes)

STRATEGY_ARMS=("baseline","sequential","coverage")
PE_STRATEGY_ARMS=("baseline","coverage","image-sections")
def strategy_orders(arms=STRATEGY_ARMS):
    """Each of three arms appears twice in each order position."""
    if arms not in (STRATEGY_ARMS,PE_STRATEGY_ARMS):raise ValueError("Invalid strategy comparison")
    rows=list(itertools.permutations(arms))
    random.Random(39173).shuffle(rows)
    return rows

def strategy_summary(rows,arms=STRATEGY_ARMS):
    if arms not in (STRATEGY_ARMS,PE_STRATEGY_ARMS):raise ValueError("Invalid strategy comparison")
    by_pair={}
    for row in rows:
        mode=row.get("variant");pair=row.get("pair")
        ready=row.get("ready_ms");total=row.get("total_ms")
        if (mode not in arms or type(pair) is not int or not 0<=pair<6
            or row.get("closed_normally") is not True
            or any(type(n) not in (int,float) or not math.isfinite(n) or n<=0 for n in (ready,total))
            or total<ready):
            raise ValueError("Invalid or unclosed Smart Cache strategy trial")
        arm=by_pair.setdefault(pair,{})
        if mode in arm:raise ValueError("Duplicate arm")
        arm[mode]=row
    if set(by_pair)!=set(range(6)) or any(set(p)!=set(arms) for p in by_pair.values()):
        raise ValueError("Incomplete Smart Cache strategy triples")
    if any(not valid_prelaunch_arm([],r.get("prelaunch_system_cpu_pct")) for r in rows) or any(
            not valid_prelaunch_arm([group[arm]["prelaunch_system_cpu_pct"] for arm in arms[:-1]],
                                    group[arms[-1]]["prelaunch_system_cpu_pct"]) for group in by_pair.values()):
        raise ValueError("Missing or unequal pre-preparation CPU observations")
    out=[]
    for base,test in itertools.combinations(arms,2):
        for clock in ("ready_ms","total_ms"):
            a=[by_pair[i][base][clock] for i in range(6)]
            b=[by_pair[i][test][clock] for i in range(6)]
            pct=[100*(x-y)/x for x,y in zip(a,b)]
            out.append(dict(baseline=base,test=test,clock=clock,pairs=6,
                            median_paired_saving_pct=statistics.median(pct),
                            wins=sum(v>0 for v in pct),net_saving_ms=sum(a)-sum(b),
                            worst_paired_saving_pct=min(pct),baseline_max_ms=max(a),test_max_ms=max(b)))
    return out

def bounded_profile_hash(path):
    if path.suffix.casefold()!=".lb-cache" or path.is_symlink() or not path.is_file():
        raise ValueError("A regular local Smart Cache profile is required")
    with path.open("rb") as stream:data=stream.read(65537)
    if not data or len(data)>65536:raise ValueError("Profile exceeds bounded size")
    return hashlib.sha256(data).hexdigest()

def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--exe",required=True,type=Path)
    p.add_argument("--cache",required=True,type=Path)
    p.add_argument("--install-root",required=True,type=Path)
    p.add_argument("--profile",required=True,type=Path)
    p.add_argument("--learn-profile",action="store_true",help="explicit new private profile from a separate synthetic Photoshop learning run")
    p.add_argument("--output",required=True,type=Path)
    p.add_argument("--pairs",type=int,choices=(2,4,8),default=8)
    p.add_argument("--pilot",action="store_true")
    p.add_argument("--require-idle",type=int,choices=(60,120,300),
                   help="unattended test: stop on new session input")
    p.add_argument("--strategy",choices=("sequential","coverage","image-sections"),default="sequential")
    p.add_argument("--budget-mib",type=int,choices=(16,32,64),default=32)
    comparison=p.add_mutually_exclusive_group()
    comparison.add_argument("--compare-strategies",action="store_true",help="six counterbalanced baseline / sequential / coverage triples, equal requested budget")
    comparison.add_argument("--compare-image-sections",action="store_true",help="six counterbalanced baseline / coverage / image-sections triples, equal requested budget")
    args=p.parse_args()
    if os.name!="nt" or os.getenv("GITHUB_ACTIONS")=="true":p.error("Explicit local Windows test only")
    compare_arms=PE_STRATEGY_ARMS if args.compare_image_sections else STRATEGY_ARMS if args.compare_strategies else None
    if compare_arms and args.pilot:p.error("The strategy comparison needs all six matched triples")
    exe=args.exe.absolute();cache=args.cache.resolve(strict=True)
    # Pass the original absolute paths to the Rust guard; resolving them here
    # would conceal a linked/junction ancestor from its fail-closed checks.
    root=args.install_root.absolute();profile=args.profile.absolute()
    if exe.name.casefold()!="photoshop.exe" or not exe.is_file() or cache.name.casefold()!="launchboost-smart-cache.exe" or not cache.is_file():
        p.error("Choose installed Photoshop.exe and exact verified Smart Cache CLI")
    if args.learn_profile and (profile.exists() or profile.is_symlink()):p.error("Learning requires a new private profile path")
    if not args.learn_profile and not profile.is_file():p.error("Supply an existing private profile or explicitly --learn-profile")
    if other_adobe_running() or running(Path("launchboost-gui.exe")):p.error("Close Adobe editors and dashboard first")
    win=Probe()
    guard=SessionIdleGuard(win.input_sample,args.require_idle) if args.require_idle else None
    def check_idle(_=None):
        if guard is not None:guard.check()
    try:check_idle()
    except InputInterrupted as exc:p.error(str(exc))
    args.output.mkdir(parents=True,exist_ok=False)
    file=args.output/"smart-cache-adobe-report.json"
    hashes=dict(executable_sha256=sha256_file(exe),cache_sha256=sha256_file(cache))
    count=1 if args.pilot else args.pairs
    order=["baseline"] if args.pilot else ["baseline","warm"]*(count//2)
    random.Random(39173).shuffle(order)
    orders=strategy_orders(compare_arms) if compare_arms else [(first,"warm" if first=="baseline" else "baseline") for first in order]
    report=dict(method="Photoshop synthetic document-ready, independent closed process, mixed OS cache; no cache flush",
                status="in_progress",strategy="matched strategies" if compare_arms else args.strategy,
                comparison_arms=compare_arms or ("baseline","warm"),
                requested_budget_mib=args.budget_mib,pairs=len(orders),rows=[],session_idle_guard_seconds=args.require_idle,
                pressure_protocol="750 ms observed CPU before optional preparation in every arm; within-pair spread <=15 percentage points",**hashes)
    try:
        if args.learn_profile:
            # Separate preparation/learning launch, explicitly excluded from
            # timing comparisons. Observe early startup only if possible.
            image=args.output/"LB_cache_learning.png";png(image,(20,40,60))
            require_no_creative_apps()
            check_idle()
            child=subprocess.Popen([str(exe),str(image.resolve())],cwd=exe.parent,creationflags=NORMAL)
            try:
                subprocess.run([str(cache),"learn-series",str(root),str(exe),str(child.pid),str(profile),"4"],
                               check=True,capture_output=True,text=True,timeout=20)
                check_idle()
                report["learning_run"]="early_module_series_completed"
            except (subprocess.CalledProcessError,subprocess.TimeoutExpired):
                # If loader startup did not permit a full early series,
                # wait for the same synthetic document and try once in the
                # settled process only if no partial profile exists.
                check_idle()
                if profile.exists() or profile.is_symlink():raise RuntimeError("Learning stopped with an existing profile; no overwrite")
                win.ready(child,image.stem,time.monotonic()+120,check_idle)
                check_idle()
                subprocess.run([str(cache),"learn-series",str(root),str(exe),str(child.pid),str(profile),"4"],
                               check=True,capture_output=True,text=True,timeout=20)
                check_idle()
                report["learning_run"]="settled_module_series_completed"
            win.ready(child,image.stem,time.monotonic()+120,check_idle)
            check_idle()
            win.close_owned(child,image.stem,check_idle)
            if not profile.is_file():raise RuntimeError("No learned profile file")
            file.write_text(json.dumps(report,indent=2),encoding="utf-8")
            time.sleep(1)
        # Rust preflight rechecks the approved root, exact executable,
        # bounded file and all module stamps without warming anything.
        check_idle()
        checked=subprocess.run([str(cache),"check-for",str(root),str(exe),str(profile)],
                               check=True,capture_output=True,text=True,timeout=20)
        check=json.loads(checked.stdout)
        if not isinstance(check,dict) or check.get("status")!="matching_profile" or type(check.get("files")) is not int or not 1<=check["files"]<=64:
            raise RuntimeError("Private profile was not verified")
        report["profile_files"]=check["files"]
        profile_hash=bounded_profile_hash(profile)
        report["profile_sha256"]=profile_hash
        for i,arms in enumerate(orders):
            loads=[]
            for mode in arms:
                check_idle()
                if bounded_profile_hash(profile)!=profile_hash:raise RuntimeError("Private profile changed during measurement")
                if other_adobe_running() or running(Path("launchboost-gui.exe")):raise RuntimeError("Unexpected editor or dashboard; stopping")
                image=args.output/f"LB_cache_{i}_{mode}.png";png(image,(20,40,60))
                # Same pre-intervention observation for every arm, outside
                # readiness and all-in clocks. Never warm or launch when
                # the next arm would make the experiment incomparable.
                prelaunch_cpu,_=win.prelaunch()
                if not valid_prelaunch_arm(loads,prelaunch_cpu):
                    report["prelaunch_rejection"]=dict(pair=i,variant=mode,cpu_pct=prelaunch_cpu)
                    raise RuntimeError("Missing or unequal pre-preparation CPU sample; no further trial started.")
                loads.append(prelaunch_cpu)
                require_no_creative_apps()
                check_idle()
                warm=None;prep_ms=0.
                strategy=mode if compare_arms else args.strategy
                if mode!="baseline":
                    start=time.perf_counter()
                    output=subprocess.run([str(cache),"warm-for",str(root),str(exe),str(profile),str(args.budget_mib),"5",strategy],
                                          check=True,capture_output=True,text=True,timeout=40)
                    prep_ms=(time.perf_counter()-start)*1000
                    raw=json.loads(output.stdout)
                    report["last_preparation_stop"]=raw.get("stop") if isinstance(raw,dict) and raw.get("stop") in ("Complete","Budget","Deadline","Busy","Stale","ReadError","Cancelled","NoBudget","Unsupported") else "unknown"
                    # A reduced resource admission can be a valid diagnostic
                    # pilot, but is not the fixed-budget comparison requested.
                    warm=preparation(raw,strategy,args.budget_mib,require_full_budget=not args.pilot)
                require_no_creative_apps()
                check_idle()
                start=time.perf_counter()
                child=subprocess.Popen([str(exe),str(image.resolve())],cwd=exe.parent,creationflags=NORMAL)
                win.ready(child,image.stem,time.monotonic()+120,check_idle)
                check_idle()
                ready=(time.perf_counter()-start)*1000
                row=dict(pair=i,variant=mode,ready_ms=ready,readiness_event="photoshop-document",
                         total_ms=ready+prep_ms,warm_ms=prep_ms,preparation=warm,
                         prelaunch_system_cpu_pct=prelaunch_cpu,
                         process_counters=win.counters(child),closed_normally=False)
                report["rows"].append(row)
                file.write_text(json.dumps(report,indent=2),encoding="utf-8")
                if child.poll() is not None:raise RuntimeError("Adobe exited before ordinary close.")
                check_idle()
                win.close_owned(child,image.stem,check_idle)
                if child.poll() is None:raise RuntimeError("Owned Adobe application remains open.")
                row["closed_normally"]=True
                file.write_text(json.dumps(report,indent=2),encoding="utf-8")
                print(json.dumps(row),flush=True)
                time.sleep(1)
        check_idle()
        if (sha256_file(exe)!=hashes["executable_sha256"] or sha256_file(cache)!=hashes["cache_sha256"]
            or bounded_profile_hash(profile)!=profile_hash):raise RuntimeError("Test binary or private profile changed")
        if compare_arms:report["strategy_summary"]=strategy_summary(report["rows"],compare_arms)
        report["status"]="pilot" if args.pilot else "complete"
    except BaseException:
        report["status"]="incomplete";raise
    finally:
        file.write_text(json.dumps(report,indent=2),encoding="utf-8")

if __name__=="__main__":main()
