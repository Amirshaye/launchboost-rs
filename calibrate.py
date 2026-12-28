"""Opt-in calibration on a real PC; no automatic game termination or cache flushing."""
import argparse, csv, json, pathlib, random, subprocess, time, os, math, sys

def validate_windows_target(exe, windows):
    if windows and exe.suffix.lower() not in {".exe", ".com"}:
        raise ValueError("select the actual .exe or .com application, not a shortcut or script")

class CalibrationStopped(Exception):
    pass

class CalibrationFailed(Exception):
    pass

def read_confirmation(prompt):
    try:
        return input(prompt).strip()
    except (EOFError, KeyboardInterrupt):
        raise CalibrationStopped from None

def run_tool(command, timeout):
    # Do not echo argv/target arguments on failure: they may contain private data.
    try:
        r=subprocess.run(command,capture_output=True,text=True,timeout=timeout)
    except subprocess.TimeoutExpired:
        raise CalibrationFailed("Launcher did not report a result before its deadline") from None
    except OSError:
        raise CalibrationFailed("Could not run launcher; check the executable and permissions") from None
    if r.returncode and (r.stderr or "").startswith("Launch measurement refused: target already running."):
        raise CalibrationFailed("Target already running. Close it normally and retry.")
    if r.returncode and (r.stderr or "").startswith("Launch measurement refused: could not verify the exact target is closed."):
        raise CalibrationFailed("Cannot verify target is closed; no launch attempted.")
    try:
        data=json.loads(r.stdout)
        if not isinstance(data,dict): raise ValueError()
    except ValueError:
        raise CalibrationFailed("Launcher returned no usable JSON result") from None
    if r.returncode:
        status=data.get("status")
        if status not in {"timeout","exited_before_ready","no_files_prepared"}:
            status="unknown failure"
        raise CalibrationFailed(f"Launcher trial failed: {status}")
    return data

def validate_preparation(data, warming):
    counts = [data.get(k) for k in ("warm_bytes", "budget_bytes", "warm_errors", "warm_files")]
    if any(type(v) is not int or v < 0 for v in counts):
        raise CalibrationFailed("Invalid preparation counters")
    size, budget, errors, files = counts
    if (data.get("warm_enabled") is not warming or data.get("warm_applied") is not warming
            or data.get("adaptive") is not False or data.get("warm_resource_stop",False) is not False or errors or size > budget
            or (size > 0) != warming or (files > 0) != warming):
        raise CalibrationFailed("Incomplete or unexpected preparation. Check files and repeat calibration.")

def configuration_identity(tool,base,settings,cmd):
    # Ask the very same engine which selects candidates and fingerprints the
    # adaptive policy. No target is started and no application data is read
    # beyond the normal configuration metadata checks.
    data=run_tool([str(tool),"--fingerprint",*base,*settings,*cmd],30)
    value=data.get("fingerprint")
    if not isinstance(value,str) or len(value)!=16 or any(c not in "0123456789abcdef" for c in value):
        raise CalibrationFailed("Launcher cannot verify the current configuration; use a matching portable package.")
    return value

def require_identity(expected,tool,base,settings,cmd):
    if configuration_identity(tool,base,settings,cmd)!=expected:
        raise CalibrationFailed("Application or launcher configuration changed; calibration stopped. No policy generated.")

def publish_verified_policy(pending,final,expected,decision):
    # A change in the interval between the last check and training must not
    # authorize the older data for a different configuration. Do not follow
    # or overwrite an unexpected output path.
    if pending.is_symlink() or not pending.is_file() or pending.stat().st_size>1024:
        raise CalibrationFailed("Launcher returned an invalid policy file")
    with pending.open("r",encoding="ascii") as f:
        lines=f.read(1025).splitlines()
    if (len(lines)!=4 or lines[0]!="launchboost-policy-v1" or lines[1]!=expected
        or not lines[2].isascii() or not lines[2].isdigit() or len(lines[2])>20
        or lines[3]!=str(int(decision["enabled"]))):
        raise CalibrationFailed("Policy identity or decision does not match the calibration; no policy generated.")
    # Hard link is an atomic, no-overwrite publication within this new
    # directory. Unsupported filesystems fail closed rather than replacing
    # an existing filename. The private pending file can be safely retained.
    os.link(pending,final)
    try:pending.unlink()
    except OSError:pass

MAX_PRELAUNCH_SPREAD_PP = 15.0

def cpu_percentage(before, after):
    if before is None or after is None:
        return None
    idle, total = after[0]-before[0], after[1]-before[1]
    if total <= 0 or idle < 0 or idle > total:
        return None
    return 100.0*(total-idle)/total

def observed_cpu(read, sleep=time.sleep, clock=time.monotonic):
    started=clock()
    before=read()
    if before is None:
        return None
    sleep(.75)
    after=read()
    elapsed=clock()-started
    if not .75 <= elapsed <= 1.5:
        return None
    return cpu_percentage(before,after)

def windows_prelaunch_cpu():
    # Windows GetSystemTimes contains kernel idle time. Refuse a partial
    # processor-group view rather than compare unrelated load estimates.
    import ctypes as C
    from ctypes import wintypes as W
    try:
        kernel=C.WinDLL("kernel32",use_last_error=True)
        groups=kernel.GetActiveProcessorGroupCount
        groups.argtypes=[]; groups.restype=W.WORD
        if groups()!=1:
            return None
        times=kernel.GetSystemTimes
        times.argtypes=[C.POINTER(W.FILETIME)]*3
        times.restype=W.BOOL
        def read():
            idle,kernel_time,user=W.FILETIME(),W.FILETIME(),W.FILETIME()
            if not times(C.byref(idle),C.byref(kernel_time),C.byref(user)):
                return None
            value=lambda t:(t.dwHighDateTime<<32)|t.dwLowDateTime
            return value(idle),value(kernel_time)+value(user)
        return observed_cpu(read)
    except (AttributeError,OSError):
        return None

def requires_prelaunch_gate(mode):
    return os.name=="nt" and mode!="manual"

def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--tool",required=True,type=pathlib.Path)
    p.add_argument("--exe",required=True,type=pathlib.Path)
    p.add_argument("--output",required=True,type=pathlib.Path,help="New directory for evidence and policy")
    p.add_argument("--pairs",type=int,default=8)
    p.add_argument("--mode",choices=["exit","window","responsive","manual"],default="manual")
    p.add_argument("--neighbors",action="store_true")
    p.add_argument("--asset",action="append",type=pathlib.Path,default=[])
    p.add_argument("--cwd",type=pathlib.Path,help="Working directory for the target application (default: inherited)")
    p.add_argument("--budget-mib",type=int,default=64)
    p.add_argument("--warm-ms",type=int,default=1500)
    p.add_argument("--timeout-ms",type=int,default=60000,help="Automatic readiness timeout (1..600000 ms)")
    p.add_argument("app_args",nargs=argparse.REMAINDER)
    a=p.parse_args()
    if not 8<=a.pairs<=40: p.error("8..40 pairs required")
    if not 1<=a.budget_mib<=512 or not 1<=a.warm_ms<=10000: p.error("budget-mib must be 1..512 and warm-ms 1..10000")
    if not 1<=a.timeout_ms<=600000: p.error("timeout-ms must be 1..600000")
    if len(a.asset)>127 or any(not asset.is_file() for asset in a.asset): p.error("provide at most 127 existing asset files")
    if a.cwd is not None and not a.cwd.is_dir(): p.error("working directory does not exist")
    if a.mode in ("window","responsive") and os.name!="nt": p.error("window mode requires Windows; use exit or manual")
    if a.output.exists(): p.error("output already exists; choose a new directory")
    tool=a.tool.resolve(); exe=a.exe.resolve()
    if not tool.is_file() or not exe.is_file(): p.error("tool and exe must exist")
    try: validate_windows_target(exe, os.name=="nt")
    except ValueError as e: p.error(str(e))
    args=a.app_args
    if args and args[0]=="--":args=args[1:]
    print("Only launch trusted programs you authorize. Exit mode repeats execution; use side-effect-free workloads only.")
    print("Close the target fully before each trial. Leave system state comparable; do not clear global caches.")
    try:
        if read_confirmation("Type RUN to begin: ")!="RUN": return 0
    except CalibrationStopped:
        print("Calibration cancelled before starting.")
        return 0
    a.output.mkdir(parents=True,exist_ok=False)
    base=["--mode",a.mode if a.mode in ("window","responsive") else "window" if a.mode=="manual" and os.name=="nt" else "exit","--budget-mib",str(a.budget_mib),"--warm-ms",str(a.warm_ms),"--timeout-ms",str(a.timeout_ms)]
    if a.cwd is not None: base += ["--cwd",str(a.cwd.resolve())]
    settings=(["--neighbors"] if a.neighbors else [])+[v for asset in a.asset for v in ("--asset",str(asset.resolve()))]
    cmd=["--",str(exe),*args]
    rng=random.Random(26411)
    orders=[False,True]*(a.pairs//2)+([False] if a.pairs%2 else [])
    rng.shuffle(orders)
    pairs=[]
    load_gate=requires_prelaunch_gate(a.mode)
    loads=[]
    state="failed"
    reason=None
    decision=None
    identity=None
    try:
        identity=configuration_identity(tool,base,settings,cmd) if a.mode!="manual" else None
        with (a.output/"paired.csv").open("x",newline="",encoding="utf-8") as f:
            writer=csv.writer(f);writer.writerow(["baseline_launch_ms","warm_launch_ms","baseline_total_ms","warm_total_ms"])
            for idx,order in enumerate(orders):
                results={}
                for warming in (order,not order):
                    print(f"Pair {idx+1}/{a.pairs}, {'warm' if warming else 'baseline'}")
                    if a.mode!="exit":
                        if read_confirmation("Confirm target is fully closed (Enter, or q to stop): ").lower()=="q":
                            raise CalibrationStopped()
                    if identity is not None:require_identity(identity,tool,base,settings,cmd)
                    if load_gate:
                        load=windows_prelaunch_cpu()
                        prior=loads[-1]["cpu_pct"] if warming!=order else None
                        loads.append(dict(pair=idx,arm="warm" if warming else "baseline",cpu_pct=load))
                        if type(load) not in (int,float) or not math.isfinite(load) or not 0<=load<=100:
                            raise CalibrationFailed("Pre-launch CPU sample unavailable; no further trial started.")
                        if prior is not None and abs(prior-load)>MAX_PRELAUNCH_SPREAD_PP:
                            raise CalibrationFailed("Pre-launch CPU spread exceeded 15 percentage points; incomplete pair discarded before starting its second arm.")
                    if a.mode=="manual":
                        prep=0
                        if warming:
                            started=time.perf_counter()
                            data=run_tool([str(tool),"--prepare-only",*base,*settings,*cmd],a.warm_ms/1000+60)
                            if data.get("status")!="prepared": raise CalibrationFailed("Cache preparation did not complete")
                            validate_preparation(data, True)
                            prep=(time.perf_counter()-started)*1000
                        started=time.perf_counter()
                        try:
                            subprocess.Popen([str(exe),*args],cwd=a.cwd.resolve() if a.cwd else None)
                        except OSError:
                            raise CalibrationFailed("Could not launch target application") from None
                        if read_confirmation("When the agreed menu/working screen is ready, switch here and press Enter (or q to stop): ").lower()=="q":
                            raise CalibrationStopped()
                        launch=(time.perf_counter()-started)*1000
                        results[warming]=(launch,launch+prep)
                    else:
                        flags=["--warm",*settings] if warming else []
                        if os.name=="nt" and a.mode in ("window","responsive"):flags.append("--require-closed")
                        d=run_tool([str(tool),*base,*flags,*cmd],(a.timeout_ms+a.warm_ms)/1000+30)
                        expected="responsive_window" if a.mode=="responsive" else "first_visible_window" if a.mode=="window" else "exited_ok"
                        launch,total=d.get("launch_ms"),d.get("total_ms")
                        if d.get("status")!=expected or not all(isinstance(v,(int,float)) and not isinstance(v,bool) and math.isfinite(v) and 0.001<=v<=3600000 for v in (launch,total)) or total<launch:
                            raise CalibrationFailed("Launcher returned invalid readiness measurements")
                        validate_preparation(d, warming)
                        results[warming]=(launch,total)
                    if identity is not None:require_identity(identity,tool,base,settings,cmd)
                pair=[results[False][0],results[True][0],results[False][1],results[True][1]]
                writer.writerow(pair);f.flush();pairs.append(pair)
        if a.mode=="manual":
            print("Manual game/GUI timing evidence recorded. No automatic policy generated from human timing.")
        else:
            require_identity(identity,tool,base,settings,cmd)
            pending=a.output/"launch.policy.pending"
            decision=run_tool([str(tool),"--train",str(a.output/"paired.csv"),"--policy",str(pending),*base,*settings,*cmd],30)
            if not isinstance(decision.get("enabled"),bool) or not pending.is_file():
                raise CalibrationFailed("Launcher returned an invalid policy decision")
            require_identity(identity,tool,base,settings,cmd)
            publish_verified_policy(pending,a.output/"launch.policy",identity,decision)
            print(json.dumps(decision,ensure_ascii=False))
            print("Use --auto with the identical options (including --cwd and --timeout-ms), executable, arguments and working directory.")
        state="complete"
    except (CalibrationStopped,KeyboardInterrupt):
        state="cancelled"
        reason="Stopped by user; any running application was left alone."
    except CalibrationFailed as e:
        reason=str(e)
    except (OSError,UnicodeError):
        reason="Could not verify or write calibration data; check the package, available space and permissions."
    # Missing report or incomplete status means the CSV is not a complete run.
    summary={"status":state,"mode":a.mode,"pairs_requested":a.pairs,"pairs_completed":len(pairs),
             "timeout_ms":a.timeout_ms,"budget_mib":a.budget_mib,"warm_ms":a.warm_ms,
             "prelaunch_cpu_gate":"observed_750ms" if load_gate else "not_observed",
             "prelaunch_cpu_limit_pp":MAX_PRELAUNCH_SPREAD_PP if load_gate else None,
             "prelaunch_cpu_observations":loads,
             "configuration_gate":"verified_before_after" if identity is not None else "not_verified",
             "seed":26411,"policy_generated":state=="complete" and a.mode!="manual",
             "decision":decision if state=="complete" else None,"reason":reason}
    with (a.output/"calibration.json").open("x",encoding="utf-8") as f:
        json.dump(summary,f,indent=2);f.write("\n")
    if reason:
        print(reason,file=sys.stderr)
        print(f"Preserved {len(pairs)}/{a.pairs} complete pairs. Do not use an incomplete run as policy evidence.",file=sys.stderr)
    return 1 if state=="failed" else 0
if __name__=="__main__":sys.exit(main())
