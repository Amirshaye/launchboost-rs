import json, pathlib, subprocess, sys, tempfile, time
tool=pathlib.Path(sys.argv[1]).resolve()
exe=pathlib.Path(sys.executable).resolve()
def invoke(args):
    return subprocess.run([str(tool),*args],capture_output=True,text=True,timeout=15)
with tempfile.TemporaryDirectory() as tmp:
    file=pathlib.Path(tmp)/"asset.bin"
    file.write_bytes(b"x"*100000)
    r=invoke(["--prepare-only","--asset",str(file),"--budget-mib","1","--",str(exe)])
    assert r.returncode == 0, r.stderr
    data=json.loads(r.stdout)
    assert data["status"]=="prepared" and data["warm_bytes"]<=1048576
    assert data["warm_applied"] and data["warm_bytes"]>0
    assert invoke(["--version"]).returncode == 0
    assert invoke(["-h"]).returncode == 0
    work=pathlib.Path(tmp)/"working directory"
    work.mkdir()
    r=invoke(["--mode","exit","--cwd",str(work),"--",str(exe),"-c","import pathlib; assert pathlib.Path.cwd().samefile(pathlib.Path(__import__('sys').argv[1]))",str(work)])
    assert r.returncode==0 and json.loads(r.stdout)["status"]=="exited_ok",r.stderr
    assert invoke(["--cwd",str(work/'missing'),"--",str(exe)]).returncode==2
    assert invoke(["--cwd","relative-dir","--",str(exe)]).returncode==2
    # The read-only fingerprint query shares the engine's adaptive identity
    # without starting the target, warming files, or producing a policy.
    unlaunched=pathlib.Path(tmp)/"fingerprint-must-not-launch"
    query=["--fingerprint","--mode","exit","--asset",str(file),"--",str(exe),"-c",
           "import pathlib,sys; pathlib.Path(sys.argv[1]).touch()",str(unlaunched)]
    r=invoke(query);assert r.returncode==0,r.stderr
    identity=json.loads(r.stdout)["fingerprint"]
    assert len(identity)==16 and json.loads(invoke(query).stdout)["fingerprint"]==identity
    file.write_bytes(b"changed asset")
    changed=json.loads(invoke(query).stdout)["fingerprint"]
    assert changed!=identity and not unlaunched.exists()
    assert invoke(["--warm",*query]).returncode==2 and not unlaunched.exists()
    # An empty file is valid as an explicit prepare-only input but can't warm bytes.
    empty=pathlib.Path(tmp)/"empty.exe";empty.touch()
    r=invoke(["--prepare-only","--",str(empty)])
    assert r.returncode==1 and json.loads(r.stdout)["status"]=="no_files_prepared",r.stderr
    if sys.platform == "win32":
        script=pathlib.Path(tmp)/"test.cmd";script.write_text("@exit /b 0\n")
        assert invoke(["--mode","exit","--",str(script)]).returncode==2
        cal=subprocess.run([sys.executable,str(pathlib.Path(__file__).with_name("calibrate.py")),"--tool",str(tool),"--exe",str(script),"--mode","manual","--output",str(pathlib.Path(tmp)/"invalid-calibration")],input="",capture_output=True,text=True,timeout=15)
        assert cal.returncode==2 and "actual .exe" in cal.stderr and not (pathlib.Path(tmp)/"invalid-calibration").exists()
        fixture_source=pathlib.Path(__file__).parent/"tests"/"fixtures"/"windows_window.rs"
        fixture=pathlib.Path(tmp)/"native-window.exe"
        subprocess.run(["rustc","--edition=2021",str(fixture_source),"-o",str(fixture)],check=True,timeout=60)
        for mode,measure,timeout,expected,code in (
            ("visible","window","10000","first_visible_window",0),
            ("hidden","window","10000","exited_before_ready",1),
            ("delayed","window","100","timeout",1),
            ("responsive","responsive","10000","responsive_window",0),
            ("disabled","responsive","10000","exited_before_ready",1),
            ("tool","responsive","10000","exited_before_ready",1),
        ):
            marker=pathlib.Path(tmp)/f"{mode}-finished"
            r=invoke(["--mode",measure,"--timeout-ms",timeout,"--",str(fixture),mode,str(marker)])
            data=json.loads(r.stdout)
            assert r.returncode==code and data["status"]==expected,(mode,r.stdout,r.stderr)
            if code==0:
                assert 200<=data["launch_ms"]<10000,data
            else:
                assert data["launch_ms"] is None,data
            # Every fixture must complete on its own, even after a timeout.
            deadline=time.monotonic()+10
            while time.monotonic()<deadline:
                if marker.exists() and marker.read_text()=="done": break
                time.sleep(.025)
            assert marker.read_text()=="done",mode
        # Allow the final native process to exit before deleting its executable.
        deadline=time.monotonic()+5
        while True:
            try:
                fixture.unlink()
                break
            except PermissionError:
                if time.monotonic()>=deadline: raise
                time.sleep(.05)
    for warm in ([],["--warm"]):
        r=invoke([*warm,"--mode","exit","--",str(exe),"-c","pass"])
        assert r.returncode==0, r.stderr
        data=json.loads(r.stdout)
        assert data["status"]=="exited_ok" and data["launch_ms"]>=0
    evidence=pathlib.Path(tmp)/"pairs.csv"
    evidence.write_text("baseline_launch_ms,warm_launch_ms,baseline_total_ms,warm_total_ms\n"+"100,80,100,110\n"*8)
    policy=pathlib.Path(tmp)/"test.policy"
    target=["--mode","exit","--",str(exe),"-c","pass"]
    r=invoke(["--train",str(evidence),"--policy",str(policy),*target])
    assert r.returncode==0 and not json.loads(r.stdout)["enabled"],r.stderr
    r=invoke(["--auto",str(policy),*target])
    assert r.returncode==0 and not json.loads(r.stdout)["warm_enabled"],r.stderr
    r=invoke(["--auto",str(policy)+".missing",*target])
    assert r.returncode==0 and not json.loads(r.stdout)["warm_enabled"],r.stderr
    good=pathlib.Path(tmp)/"good.policy"
    evidence.write_text("baseline_launch_ms,warm_launch_ms,baseline_total_ms,warm_total_ms\n"+"500,400,500,410\n"*8)
    r=invoke(["--train",str(evidence),"--policy",str(good),*target])
    assert r.returncode==0 and json.loads(r.stdout)["enabled"]
    r=invoke(["--auto",str(good),*target])
    assert r.returncode==0 and json.loads(r.stdout)["warm_enabled"]
    r=invoke(["--auto",str(good),"--mode","exit","--",str(exe),"-c","print(1)"])
    assert r.returncode==0 and not json.loads(r.stdout)["warm_enabled"]
    r=invoke(["--auto",str(good),"--cwd",str(work),*target])
    assert r.returncode==0 and not json.loads(r.stdout)["warm_enabled"]
    r=invoke(["--auto",str(good),"--timeout-ms","5000",*target])
    assert r.returncode==0 and not json.loads(r.stdout)["warm_enabled"],r.stderr
    assert invoke(["--budget-mib","0","--",str(exe)]).returncode==2
    r=invoke(["--mode","exit","--",str(exe),"-c","raise SystemExit(3)"])
    assert r.returncode==1 and json.loads(r.stdout)["launch_ms"] is None
    # A timed-out child must continue running and complete on its own.
    marker=pathlib.Path(tmp)/"child-finished"
    r=invoke(["--mode","exit","--timeout-ms","20","--",str(exe),"-c","import time,pathlib,sys; time.sleep(.3); pathlib.Path(sys.argv[1]).write_text('done')",str(marker)])
    assert r.returncode==1 and json.loads(r.stdout)["status"]=="timeout"
    deadline=time.monotonic()+5
    while not marker.exists() and time.monotonic()<deadline: time.sleep(.025)
    assert marker.read_text()=="done"
    for _ in range(4):
        r=invoke(["--mode","exit","--timeout-ms","1","--",str(exe),"-c","pass"])
        result=json.loads(r.stdout)
        assert result["status"]=="timeout" or (result["status"]=="exited_ok" and result["launch_ms"]<=1.0)
print("CLI preparation, limits, exit status, and timeout checks passed.")
