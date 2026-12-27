"""Opt-in calibration on a real PC; no automatic game termination or cache flushing."""
import argparse, csv, json, pathlib, random, subprocess, time, os

def validate_windows_target(exe, windows):
    if windows and exe.suffix.lower() not in {".exe", ".com"}:
        raise ValueError("select the actual .exe or .com application, not a shortcut or script")

def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--tool",required=True,type=pathlib.Path)
    p.add_argument("--exe",required=True,type=pathlib.Path)
    p.add_argument("--output",required=True,type=pathlib.Path,help="New directory for evidence and policy")
    p.add_argument("--pairs",type=int,default=8)
    p.add_argument("--mode",choices=["exit","window","manual"],default="manual")
    p.add_argument("--neighbors",action="store_true")
    p.add_argument("--asset",action="append",type=pathlib.Path,default=[])
    p.add_argument("--cwd",type=pathlib.Path,help="Working directory for the target application (default: inherited)")
    p.add_argument("--budget-mib",type=int,default=64)
    p.add_argument("--warm-ms",type=int,default=1500)
    p.add_argument("app_args",nargs=argparse.REMAINDER)
    a=p.parse_args()
    if not 8<=a.pairs<=40: p.error("8..40 pairs required")
    if not 1<=a.budget_mib<=512 or not 1<=a.warm_ms<=10000: p.error("budget-mib must be 1..512 and warm-ms 1..10000")
    if len(a.asset)>127 or any(not asset.is_file() for asset in a.asset): p.error("provide at most 127 existing asset files")
    if a.cwd is not None and not a.cwd.is_dir(): p.error("working directory does not exist")
    if a.mode=="window" and os.name!="nt": p.error("window mode requires Windows; use exit or manual")
    if a.output.exists(): p.error("output already exists; choose a new directory")
    tool=a.tool.resolve(); exe=a.exe.resolve()
    if not tool.is_file() or not exe.is_file(): p.error("tool and exe must exist")
    try: validate_windows_target(exe, os.name=="nt")
    except ValueError as e: p.error(str(e))
    args=a.app_args
    if args and args[0]=="--":args=args[1:]
    print("Only launch trusted programs you authorize. Exit mode repeats execution; use side-effect-free workloads only.")
    print("Close the target fully before each trial. Leave system state comparable; do not clear global caches.")
    if input("Type RUN to begin: ").strip()!="RUN":return
    a.output.mkdir(parents=True,exist_ok=False)
    base=["--mode","window" if a.mode=="window" or (a.mode=="manual" and os.name=="nt") else "exit","--budget-mib",str(a.budget_mib),"--warm-ms",str(a.warm_ms)]
    if a.cwd is not None: base += ["--cwd",str(a.cwd.resolve())]
    settings=(["--neighbors"] if a.neighbors else [])+[v for asset in a.asset for v in ("--asset",str(asset.resolve()))]
    cmd=["--",str(exe),*args]
    rng=random.Random(26411)
    orders=[False,True]*(a.pairs//2)+([False] if a.pairs%2 else [])
    rng.shuffle(orders)
    pairs=[]
    with (a.output/"paired.csv").open("x",newline="",encoding="utf-8") as f:
        writer=csv.writer(f);writer.writerow(["baseline_launch_ms","warm_launch_ms","baseline_total_ms","warm_total_ms"])
        for idx,order in enumerate(orders):
            results={}
            for warming in (order,not order):
                print(f"Pair {idx+1}/{a.pairs}, {'warm' if warming else 'baseline'}")
                if a.mode!="exit":
                    if input("Confirm target is fully closed (Enter, or q to stop): ").lower()=="q":return
                if a.mode=="manual":
                    prep=0
                    if warming:
                        started=time.perf_counter()
                        subprocess.run([str(tool),"--prepare-only",*base,*settings,*cmd],check=True,capture_output=True,text=True,timeout=60)
                        prep=(time.perf_counter()-started)*1000
                    started=time.perf_counter()
                    subprocess.Popen([str(exe),*args],cwd=a.cwd.resolve() if a.cwd else None)
                    if input("When the agreed menu/working screen is ready, switch here and press Enter (or q to stop): ").strip().lower()=="q": return
                    launch=(time.perf_counter()-started)*1000
                    results[warming]=(launch,launch+prep)
                else:
                    flags=["--warm",*settings] if warming else []
                    r=subprocess.run([str(tool),*base,*flags,*cmd],check=True,capture_output=True,text=True,timeout=90)
                    d=json.loads(r.stdout)
                    results[warming]=(d["launch_ms"],d["total_ms"])
            pair=[results[False][0],results[True][0],results[False][1],results[True][1]]
            writer.writerow(pair);f.flush();pairs.append(pair)
    # Manual readiness has human reaction/focus bias; do not automatically enable based on it.
    if a.mode=="manual":
        print("Manual game/GUI timing evidence recorded. No automatic policy generated from human timing.")
        return
    r=subprocess.run([str(tool),"--train",str(a.output/"paired.csv"),"--policy",str(a.output/"launch.policy"),*base,*settings,*cmd],capture_output=True,text=True,check=True)
    print(r.stdout.strip())
    print("Use --auto with the identical options (including --cwd), executable, arguments and working directory.")
if __name__=="__main__":main()
