"""Run the actual packaged Windows launcher and utilities from a clean extraction."""
import hashlib
import json
import pathlib
import re
import stat
import subprocess
import sys
import tempfile
import zipfile

REQUIRED = {"BUILD.json","launchboost.exe","launchboost-gui.exe","QUICKSTART.txt",
            "LICENSE","CONTRIBUTING.md","live-v028.json","TECHNICAL.md","CODE_SIGNING.md","PRIVACY.md","GUI.md",
            "calibrate.py","benchmark.py","launchboost-smart-cache.exe","benchmark_adobe.py","benchmark_adobe_boost.py","benchmark_synthetic.py","benchmark_synthetic_compare.py","benchmark_smart_cache_adobe.py","benchmark_adobe_wpr.py","startup_analyzer.py","SMART_STANDBY.md","smart-cache.md","STARTUP_ANALYZER.md"}

def validate_archive(z):
    """Check the deliberate portable layout before extracting anything."""
    names=z.namelist()
    assert len({n.casefold() for n in names})==len(names), "duplicate archive member"
    for item in z.infolist():
        n=item.filename
        assert pathlib.PurePosixPath(n).name==n and "\\" not in n and ":" not in n and n not in {"",".",".."}, "unsafe archive path"
        assert not item.is_dir() and not stat.S_ISLNK(item.external_attr>>16), "non-file archive member"
    assert REQUIRED.issubset(names), "missing required portable file"
    guide=z.read("GUI.md").decode("utf-8")
    screenshots=set(re.findall(r'!\[[^\]]*\]\((launchboost-v[0-9]+\.[0-9]+\.[0-9]+-window\.png)\)',guide))
    assert set(names)==REQUIRED|screenshots, "unexpected or missing archive file"
    # Every bundled relative Markdown link must resolve. The archive is
    # flat; external HTTPS and in-document anchors are left alone.
    for name in names:
        if not name.endswith(".md"):continue
        for link in re.findall(r'\]\(([^)]+)\)',z.read(name).decode("utf-8")):
            if link.startswith(("https://","http://","#")):continue
            local=link.split("#",1)[0]
            assert local in names, f"unresolved portable documentation link: {name}"
    assert z.testzip() is None, "corrupt archive member"

# Only the fixed synthetic calibration's bounded diagnostic counters
# are disclosed in CI. Do not dump arbitrary subprocess output, arguments,
# paths or exception messages from a portable package.
CALIBRATION_REASONS={
    "Pre-launch CPU sample unavailable; no further trial started.":"cpu_sample_unavailable",
    "Pre-launch CPU spread exceeded 15 percentage points; incomplete pair discarded before starting its second arm.":"cpu_spread_exceeded",
    "Application or launcher configuration changed; calibration stopped. No policy generated.":"configuration_changed",
    "Launcher cannot verify the current configuration; use a matching portable package.":"fingerprint_unavailable",
    "Launcher returned an invalid policy decision":"invalid_policy_decision",
    "Launcher returned an invalid policy file":"invalid_policy_file",
    "Policy identity or decision does not match the calibration; no policy generated.":"policy_mismatch",
    "Could not verify or write calibration data; check the package, available space and permissions.":"write_or_verification_failed",
    "Invalid preparation counters":"invalid_preparation_counters",
    "Incomplete or unexpected preparation. Check files and repeat calibration.":"invalid_preparation",
    "Launcher returned invalid readiness measurements":"invalid_measurement",
    "Launcher did not report a result before its deadline":"launcher_timeout",
    "Launcher returned no usable JSON result":"launcher_json_invalid",
}
def calibration_failure(root):
    folder=root/"calibration smoke"
    result={"reason":"missing_or_invalid_report","policy_present":(folder/"launch.policy").exists(),
            "pending_present":(folder/"launch.policy.pending").exists()}
    try:
        with (folder/"calibration.json").open("rb") as f:raw=f.read(16385)
        if len(raw)>16384:return result
        data=json.loads(raw)
        if not isinstance(data,dict):return result
        from math import isfinite
        reason=data.get("reason")
        result["reason"]=CALIBRATION_REASONS.get(reason,"unclassified") if isinstance(reason,str) else "unclassified"
        count=data.get("pairs_completed")
        if type(count) is int and 0<=count<=8:result["pairs_completed"]=count
        status=data.get("status")
        if status in ("complete","failed","cancelled"):result["status"]=status
        rows=data.get("prelaunch_cpu_observations")
        if isinstance(rows,list) and len(rows)<=16:
            result["prelaunch_cpu_observations"]=[]
            for row in rows:
                if not isinstance(row,dict):continue
                pair,arm,value=row.get("pair"),row.get("arm"),row.get("cpu_pct")
                if type(pair) is int and 0<=pair<8 and arm in ("baseline","warm"):
                    result["prelaunch_cpu_observations"].append(dict(pair=pair,arm=arm,
                        cpu_pct=round(value,3) if type(value) in (int,float) and isfinite(value) and 0<=value<=100 else None))
    except (OSError,ValueError,TypeError):
        pass
    return result

def main():
    archive = pathlib.Path(sys.argv[1]).resolve()
    expected = (archive.parent / "SHA256SUMS.txt").read_text(encoding="ascii").split()[0]
    assert hashlib.sha256(archive.read_bytes()).hexdigest() == expected

    with tempfile.TemporaryDirectory(prefix="LaunchBoost portable ") as tmp:
        root = pathlib.Path(tmp)
        with zipfile.ZipFile(archive) as z:
            validate_archive(z)
            z.extractall(root)
        meta = json.loads((root / "BUILD.json").read_text(encoding="utf-8"))
        assert hashlib.sha256((root / "launchboost.exe").read_bytes()).hexdigest() == meta["executable_sha256"]

        assert hashlib.sha256((root / "launchboost-gui.exe").read_bytes()).hexdigest() == meta["gui_executable_sha256"]
        assert hashlib.sha256((root / "launchboost-smart-cache.exe").read_bytes()).hexdigest() == meta["smart_cache_executable_sha256"]

        def run(args, timeout=90, input_text=None):
            return subprocess.run(args, cwd=root, check=True, capture_output=True, text=True,
                                  timeout=timeout, input=input_text).stdout

        assert run([str(root / "launchboost.exe"), "--version"]).strip() == "LaunchBoost " + meta["version"]
        run([str(root / "launchboost-gui.exe"), "--self-test"],timeout=30)
        assert run([str(root/"launchboost-smart-cache.exe"),"--version"]).strip()=="LaunchBoost Smart Cache "+meta["version"]
        assert subprocess.run([str(root/"launchboost-smart-cache.exe"),"--help"],cwd=root,check=True,capture_output=True,text=True,timeout=10).stderr.startswith("LaunchBoost Smart Cache")
        for script in ("benchmark.py", "calibrate.py"):
            assert "--tool" in run([sys.executable, script, "--help"])
        for script in ("benchmark_adobe.py","benchmark_adobe_boost.py","benchmark_smart_cache_adobe.py","benchmark_adobe_wpr.py"):
            assert "--exe" in run([sys.executable,script,"--help"])
        assert "--output" in run([sys.executable,"startup_analyzer.py","--help"])
        assert "--gui" in run([sys.executable,"benchmark_synthetic.py","--help"])
        assert "--original-sha256" in run([sys.executable,"benchmark_synthetic_compare.py","--help"])
        # Same relative paths as the portable documentation. No source checkout.
        run([sys.executable, "benchmark.py", "--tool", "launchboost.exe", "--pairs", "8"], timeout=240)
        reports = list((root / "benchmarks").glob("run-*/report.json"))
        assert len(reports) == 1
        report = json.loads(reports[0].read_text(encoding="utf-8"))
        assert report["tool_sha256"]==meta["executable_sha256"]
        assert report["tool_version"]=="LaunchBoost "+meta["version"]
        assert report["summary"] and all(row["pairs"] == 8 for row in report["summary"])
        for row in report["summary"]:
            paired=row["paired_total"]
            assert paired["all_pairs"]["pairs"]==8
            assert sum(group["pairs"] for group in paired["by_order"].values())==8
        analysis=json.loads(run([sys.executable,"startup_analyzer.py",str(reports[0])]))
        assert analysis["raw_rows"]==len(report["samples"])
        assert len(analysis["groups"])==len(report["summary"])
        # The documented historical example is bundled and runnable,
        # without the source tree or internet. Its synthetic data is not
        # a real Adobe measurement.
        historical=json.loads(run([sys.executable,"startup_analyzer.py","live-v028.json"]))
        assert historical["raw_rows"]==96 and len(historical["groups"])==6
        # Exercise the actual calibration utility with a safe, repeatable process.
        try:
            run([sys.executable, "calibrate.py", "--tool", "launchboost.exe", "--exe", sys.executable,
                 "--output", "calibration smoke", "--mode", "exit", "--pairs", "8", "--", "-c", "pass"],
                timeout=180, input_text="RUN\n")
        except (subprocess.CalledProcessError,subprocess.TimeoutExpired):
            print("Portable calibration failure: "+json.dumps(calibration_failure(root),allow_nan=False),flush=True)
            raise AssertionError("Fresh portable calibration did not complete") from None
        result = json.loads((root / "calibration smoke" / "calibration.json").read_text(encoding="utf-8"))
        assert result["status"] == "complete" and result["pairs_completed"] == 8
        assert result["configuration_gate"]=="verified_before_after" and result["policy_generated"]
        assert (root / "calibration smoke" / "launch.policy").is_file()
        print("Portable CLI, native desktop, benchmark and calibration passed from fresh extraction.")

if __name__=="__main__":main()
