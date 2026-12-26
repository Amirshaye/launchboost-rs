import json, pathlib, subprocess, sys, tempfile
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
    for warm in ([],["--warm"]):
        r=invoke([*warm,"--mode","exit","--",str(exe),"-c","pass"])
        assert r.returncode==0, r.stderr
        data=json.loads(r.stdout)
        assert data["status"]=="exited_ok" and data["launch_ms"]>=0
    assert invoke(["--budget-mib","0","--",str(exe)]).returncode==2
    r=invoke(["--mode","exit","--",str(exe),"-c","raise SystemExit(3)"])
    assert r.returncode==1 and json.loads(r.stdout)["launch_ms"] is None
    # No timeout-triggered kill: a test child exits naturally after 0.3s.
    r=invoke(["--mode","exit","--timeout-ms","20","--",str(exe),"-c","import time; time.sleep(.3)"])
    assert r.returncode==1 and json.loads(r.stdout)["status"]=="timeout"
print("CLI preparation, limits, exit status, and timeout checks passed.")
