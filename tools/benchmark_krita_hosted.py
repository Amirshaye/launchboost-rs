"""Hosted-only real graphics-application readiness comparison.

Krita is an independent open-source graphics editor, not Adobe. Only a
synthetic PNG is opened; no user documents, install, cache flush, forced
termination or settings changes to a real workstation. The disposable
Windows runner is the only supported execution environment.
"""
import argparse
from contextlib import nullcontext
import json
import os
from pathlib import Path
import ctypes as C
from ctypes import wintypes as W
import subprocess
import time

from benchmark_adobe import png,running,sha256_file
from benchmark_adobe_boost import (Probe,Timeline,comparison_summary,dashboard,pressure,
                                  trial_order,system_cpu_pct,NORMAL,ABOVE)

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--exe",required=True,type=Path)
    parser.add_argument("--original",required=True,type=Path)
    parser.add_argument("--candidate",required=True,type=Path)
    parser.add_argument("--original-sha256",required=True)
    parser.add_argument("--output",required=True,type=Path)
    parser.add_argument("--workers",type=int,choices=(0,4),default=4)
    parser.add_argument("--preflight-only",action="store_true",help="verify readiness and ordinary close without measuring comparative savings")
    args=parser.parse_args()
    if os.name!="nt" or os.getenv("GITHUB_ACTIONS")!="true":
        parser.error("Disposable hosted Windows runner only")
    if args.preflight_only and args.workers!=0:parser.error("Diagnostic preflight must be unloaded")
    if args.workers>(os.cpu_count() or 1):parser.error("Insufficient logical CPUs for fixed pressure condition")
    exe=args.exe.resolve(strict=True)
    paths={k:getattr(args,k).resolve(strict=True) for k in ("original","candidate")}
    if exe.name.casefold()!="krita.exe" or not exe.is_file() or any(p.name.casefold()!="launchboost-gui.exe" or not p.is_file() for p in paths.values()):
        parser.error("Use exact verified portable Krita and LaunchBoost binaries")
    hashes={k:sha256_file(p) for k,p in paths.items()}
    if hashes["original"]!=args.original_sha256.casefold() or hashes["candidate"]==hashes["original"]:
        parser.error("LaunchBoost binary identity mismatch")
    if running(exe) or running(paths["original"]):parser.error("Unexpected existing editor or dashboard")
    args.output.mkdir(parents=True,exist_ok=False)
    output=args.output.resolve(strict=True)
    probe=Probe();probe.normalize_controller()
    report=dict(method="real Krita synthetic PNG named-window responsive for >=200ms; not Adobe or cold cache",
                application="Krita",exe_sha256=sha256_file(exe),gui_sha256=hashes,
                workers=args.workers,status="in_progress",preflight=None,rows=[],comparison_arms=("off","original","candidate"),pairs=0 if args.preflight_only else 6)
    report_file=output/"krita-three-arm.json"
    # Separate private runner-only configuration directory. Keep it common
    # across trials, rather than compare unrelated first-run setup states.
    local=output/"isolated-local";roaming=output/"isolated-roaming"
    local.mkdir();roaming.mkdir()
    env={**os.environ,"LOCALAPPDATA":str(local),"APPDATA":str(roaming)}
    def save():report_file.write_text(json.dumps(report,indent=2),encoding="utf-8")
    def start_ready(image,observed=None):
        p=subprocess.Popen([str(exe),str(image)],cwd=exe.parent,env=env,creationflags=NORMAL)
        snapshots=[];last=None
        def snapshot(child):
            # Disposable CI fixture only. Inspect exactly this owned process's
            # windows. No desktop capture or private workstation access.
            rows=[]
            for h,cls,title in probe.windows(child.pid):
                rect=W.RECT()
                valid=bool(probe.u.GetWindowRect(h,C.byref(rect)))
                rows.append(dict(cls=cls[:96],title=title[:160],enabled=bool(probe.u.IsWindowEnabled(h)),
                                 minimized=bool(probe.u.IsIconic(h)),owned=bool(probe.u.GetWindow(h,4)),
                                 tool=bool(probe.u.GetWindowLongW(h,-20)&0x80),
                                 width=rect.right-rect.left if valid else None,height=rect.bottom-rect.top if valid else None,
                                 responsive=probe.responsive(h)))
                if len(rows)>=8:break
            snapshots.append(rows)
            if len(snapshots)>8:snapshots.pop(0)
        def inspect(child):
            nonlocal last
            if observed:
                observed(child)
                return
            now=time.perf_counter()
            if last is not None and now-last<1.0:return
            last=now;snapshot(child)
        try:
            hwnd=probe.ready_proxy(p,image.stem.casefold(),time.monotonic()+45,inspect)
        except (RuntimeError,TimeoutError):
            if p.poll() is None:snapshot(p)
            report["failed_window_observations"]=snapshots
            report["failed_process_exit_code"]=p.poll()
            save()
            raise
        return p,hwnd
    try:
        # Keep a first-run transition separate; it may initialize fonts and
        # plugins. Not silently mixed into one arm of the comparison.
        first=output/"LB_Krita_preflight.png";png(first,(20,40,60))
        started=time.perf_counter()
        first_process,first_window=start_ready(first)
        report["preflight"]=dict(ready_ms=(time.perf_counter()-started)*1000,closed_normally=False)
        save()
        probe.close_proxy(first_process,first_window,first.stem.casefold())
        if first_process.poll() is None:raise RuntimeError("Preflight app did not close normally")
        report["preflight"]["closed_normally"]=True;save()
        if args.preflight_only:
            report["status"]="diagnostic_preflight";return
        for pair,order in enumerate(trial_order()):
            for mode in order:
                if running(exe) or running(paths["original"]):
                    raise RuntimeError("Unexpected editor or dashboard; no duplicate launch")
                root=output/f"trial-{pair}-{mode}";root.mkdir()
                image=root/f"LB_Krita_{pair}_{mode}.png";png(image,(20,40,60))
                with (nullcontext(None) if mode=="off" else dashboard(probe,paths[mode])) as gui, pressure(args.workers,root) as workers:
                    before=probe.system();time.sleep(.25);system_before=probe.system()
                    if any(w.poll() is not None for w in workers):raise RuntimeError("Pressure ended before launch")
                    row=dict(pair=pair,mode=mode,workers=args.workers,readiness_event="krita-synthetic-document",
                             prelaunch_system_cpu_pct=system_cpu_pct(before,system_before),closed_normally=False)
                    report["rows"].append(row)
                    started=time.perf_counter();timeline=Timeline(started);priority=[]
                    row["startup_timeline"]=timeline.rows
                    def observe(child):
                        now=time.perf_counter()
                        priority.append(probe.priority(child));timeline.record(now,probe,child)
                    try:
                        child,window=start_ready(image,observe)
                        ready=(time.perf_counter()-started)*1000
                        row.update(ready_ms=ready,system_cpu_pct=system_cpu_pct(system_before,probe.system()),
                                   priority_samples=sum(v is not None for v in priority),
                                   target_above_normal_samples=priority.count(ABOVE))
                        if any(w.poll() is not None for w in workers):raise RuntimeError("Pressure ended before readiness")
                        try:row["process_counters"]=probe.counters(child)
                        except OSError:row["process_counters"]=None
                        save()
                        if child.poll() is not None:raise RuntimeError("Editor exited before ordinary close")
                        probe.close_proxy(child,window,image.stem.casefold())
                        if child.poll() is None:raise RuntimeError("Target remains open")
                        row["closed_normally"]=True
                    finally:save()
                print(json.dumps({k:v for k,v in row.items() if k!="startup_timeline"}),flush=True)
                time.sleep(.5)
        if sha256_file(exe)!=report["exe_sha256"] or any(sha256_file(p)!=hashes[k] for k,p in paths.items()):
            raise RuntimeError("An executable changed during the comparison")
        report["summary"]=comparison_summary(report["rows"],6);report["status"]="complete"
        print(json.dumps(report["summary"],indent=2))
    except BaseException:
        report["status"]="incomplete";raise
    finally:save()

if __name__=="__main__":main()
