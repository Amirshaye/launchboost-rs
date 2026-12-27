"""Repeatable paired baseline vs opt-in cache preparation. No cache flush."""
import argparse, csv, datetime, hashlib, json, math, os, pathlib, platform, random, shutil, statistics, subprocess, sys, tempfile

from calibrate import validate_preparation

def file_sha256(path):
    digest=hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda:f.read(1024*1024),b""):
            digest.update(chunk)
    return digest.hexdigest()

def paired_order_summary(rows):
    """Paired end-to-end savings; preserve the observed first/second order."""
    by_pair={}
    for row in rows:
        by_pair.setdefault(row["pair"],[]).append(row)
    groups={"baseline_first":[],"warm_first":[]}
    for trials in by_pair.values():
        if len(trials)!=2 or {r["variant"] for r in trials}!={"baseline","warm"}:
            raise ValueError("incomplete or duplicate paired measurements")
        normal=next(r for r in trials if r["variant"]=="baseline")["total_ms"]
        warmed=next(r for r in trials if r["variant"]=="warm")["total_ms"]
        if not all(isinstance(v,(float,int)) and not isinstance(v,bool) and math.isfinite(v) and v>=0.001 for v in (normal,warmed)):
            raise ValueError("invalid paired total time")
        saving=normal-warmed
        groups[trials[0]["variant"]+"_first"].append((saving,100*saving/normal))
    def summarize(pairs):
        return {
            "pairs":len(pairs),"wins":sum(ms>0 for ms,_ in pairs),
            "net_saving_ms":round(math.fsum(ms for ms,_ in pairs),3) if pairs else None,
            "median_saving_ms":round(statistics.median(ms for ms,_ in pairs),3) if pairs else None,
            "median_saving_pct":round(statistics.median(pct for _,pct in pairs),3) if pairs else None,
        }
    return {"all_pairs":summarize(groups["baseline_first"]+groups["warm_first"]),
            "by_order":{name:summarize(pairs) for name,pairs in groups.items()}}

def run_case(tool, exe, args, assets, warm):
    flags = ["--mode", "exit", "--timeout-ms", "30000"]
    if warm:
        flags += ["--warm", "--budget-mib", "64", "--warm-ms", "1500"]
        for asset in assets:
            flags += ["--asset", str(asset)]
    result = subprocess.run([str(tool), *flags, "--", str(exe), *args],
                            capture_output=True, text=True, timeout=45, check=True)
    record = json.loads(result.stdout)
    launch, total = record.get("launch_ms"), record.get("total_ms")
    if (record.get("status") != "exited_ok" or
            not all(type(v) in (float,int) and math.isfinite(v) and 0.001 <= v <= 3600000 for v in (launch,total))
            or total < launch):
        raise ValueError("Invalid benchmark timing")
    validate_preparation(record, warm)
    return record

def main():
    p = argparse.ArgumentParser()
    p.add_argument("--tool", required=True, type=pathlib.Path)
    p.add_argument("--output", type=pathlib.Path, help="New directory for this run (default: unique subdirectory of benchmarks)")
    p.add_argument("--pairs", type=int, default=8)
    a = p.parse_args()
    if not 2 <= a.pairs <= 50:
        p.error("pairs must be 2..50")
    tool = a.tool.resolve()
    if not tool.is_file():
        p.error("tool must be an existing executable")
    started_utc=datetime.datetime.now(datetime.timezone.utc).isoformat()
    tool_digest=file_sha256(tool)
    tool_version=subprocess.run([str(tool),"--version"],capture_output=True,text=True,check=True,timeout=10).stdout.strip()
    if not tool_version.startswith("LaunchBoost "): p.error("unexpected launcher version output")
    if a.output is None:
        root = pathlib.Path("benchmarks")
        root.mkdir(parents=True, exist_ok=True)
        a.output = pathlib.Path(tempfile.mkdtemp(prefix="run-", dir=root))
    else:
        try:
            a.output.mkdir(parents=True, exist_ok=False)
        except FileExistsError:
            p.error("output already exists; choose a new directory to preserve prior measurements")
    rng = random.Random(26411)
    rows = []
    adaptive_results = []
    with tempfile.TemporaryDirectory() as tmp:
        tmp = pathlib.Path(tmp)
        # Created once; filesystem cache is deliberately not flushed. This is an
        # already-used, mixed/warm-cache workload, not a cold-start benchmark.
        files = [tmp / f"asset-{i}.bin" for i in range(4)]
        for f in files:
            f.write_bytes(os.urandom(8 * 1024 * 1024))
        py = pathlib.Path(sys.executable).resolve()
        code = "import sys,pathlib; print(sum(len(pathlib.Path(p).read_bytes()) for p in sys.argv[1:]))"
        cases = [("python_startup_and_32MiB_read", py, ["-c", code, *map(str,files)], files)]
        if os.name == "nt":
            for name, args in [
                ("cmd.exe", ["/d", "/c", "exit", "0"]),
                ("powershell.exe", ["-NoProfile", "-NonInteractive", "-Command", "exit 0"]),
                ("whoami.exe", []),
            ]:
                exe = shutil.which(name)
                if exe:
                    cases.append((name, pathlib.Path(exe).resolve(), args, []))
        else:
            for name, args in [("true", []), ("uname", ["-s"])]:
                exe = shutil.which(name)
                if exe:
                    cases.append((name, pathlib.Path(exe).resolve(), args, []))
        for name, exe, args, assets in cases:
            # Same number of pairs, randomized within each pair; carryover is possible.
            orders = [False, True] * (a.pairs // 2)
            if a.pairs % 2:
                orders.append(bool(rng.randrange(2)))
            rng.shuffle(orders)
            for pair, first_warm in enumerate(orders):
                for warm in (first_warm, not first_warm):
                    r = run_case(tool, exe, args, assets, warm)
                    rows.append({"case": name, "pair": pair, "variant": "warm" if warm else "baseline", **r})
            # Train only from the real paired measurements above; fail closed if no benefit.
            evidence = a.output / (name + ".pairs.csv")
            policy = a.output / (name + ".policy")
            with evidence.open("x",newline="",encoding="utf-8") as f:
                writer=csv.writer(f)
                writer.writerow(["baseline_launch_ms","warm_launch_ms","baseline_total_ms","warm_total_ms"])
                for pair in range(a.pairs):
                    br=next(r for r in rows if r["case"]==name and r["pair"]==pair and r["variant"]=="baseline")
                    wr=next(r for r in rows if r["case"]==name and r["pair"]==pair and r["variant"]=="warm")
                    writer.writerow([br["launch_ms"],wr["launch_ms"],br["total_ms"],wr["total_ms"]])
            settings=["--mode","exit","--budget-mib","64","--warm-ms","1500","--timeout-ms","30000"]
            for asset in assets:
                settings.extend(["--asset",str(asset)])
            command=["--",str(exe),*args]
            # Use a new profile in each fresh run; never overwrite arbitrary files.
            t=subprocess.run([str(tool),"--train",str(evidence),"--policy",str(policy),*settings,*command],capture_output=True,text=True,check=True,timeout=10)
            decision=json.loads(t.stdout)
            t=subprocess.run([str(tool),"--auto",str(policy),*settings,*command],capture_output=True,text=True,check=True,timeout=45)
            check=json.loads(t.stdout)
            if check.get("warm_enabled") is not decision["enabled"] or check.get("adaptive") is not True:
                raise ValueError("Adaptive launch did not match its policy")
            adaptive_results.append({"case":name,**decision,"auto_verified":True})
    summary=[]
    for name in dict.fromkeys(r["case"] for r in rows):
        b = [r for r in rows if r["case"]==name and r["variant"]=="baseline"]
        w = [r for r in rows if r["case"]==name and r["variant"]=="warm"]
        median = lambda x,k: statistics.median(r[k] for r in x)
        bl, wl = median(b,"launch_ms"), median(w,"launch_ms")
        bt, wt = median(b,"total_ms"), median(w,"total_ms")
        summary.append({"case":name,"pairs":a.pairs,"baseline_launch_ms":bl,"warm_launch_ms":wl,
                        "launch_improvement_pct":round(100*(bl-wl)/bl,2) if bl else None,
                        "baseline_total_ms":bt,"warm_total_ms":wt,
                        "total_improvement_pct":round(100*(bt-wt)/bt,2) if bt else None,
                        "median_preparation_ms":median(w,"warm_ms"),
                        "paired_total":paired_order_summary([r for r in rows if r["case"]==name])})
    if file_sha256(tool)!=tool_digest: raise RuntimeError("Launcher changed during measurement; report not published.")
    report={"report_schema_version":2,"tool_version":tool_version,"tool_sha256":tool_digest,"started_utc":started_utc,"os":platform.platform(),"python":platform.python_version(),"logical_cpus":os.cpu_count(),
            "cache_state":"uncontrolled; mixed/warm cache, no flushing", "seed":26411,
            "summary":summary,"samples":rows,"adaptive":adaptive_results}
    with (a.output/"report.json").open("x",encoding="utf-8") as f:
        f.write(json.dumps(report,indent=2)+"\n")
    with (a.output/"samples.csv").open("x",newline="",encoding="utf-8") as f:
        writer=csv.DictWriter(f,fieldnames=list(rows[0]));writer.writeheader();writer.writerows(rows)
    print(json.dumps({"output":str(a.output.resolve()),"tool_version":tool_version,"tool_sha256":tool_digest,"os":report["os"],"cache_state":report["cache_state"],"summary":summary,"adaptive":adaptive_results},indent=2))
if __name__=="__main__":
    main()
