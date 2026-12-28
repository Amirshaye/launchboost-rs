"""Private, separately authorized Adobe startup trace (Windows only).

Captures a short WPR memory-mode trace around a synthetic launch. Never
opens real documents, forces application termination, changes global
settings, flushes caches, or uploads files. ETL can contain system-wide
private process/file paths: keep locally. Not a performance benchmark.
"""
import argparse
import json
import os
from pathlib import Path
import re
import secrets
import subprocess
import time

from benchmark_adobe import png, running, sha256_file
from benchmark_adobe_boost import Probe, app_readiness, other_adobe_running, NORMAL
from benchmark_adobe import require_no_creative_apps

# Fixed documented WPR profile. No arbitrary profile / provider input.
PROFILE="GeneralProfile"

def recording_state(result):
    """Only recognize documented English status; unknown is not no trace."""
    text=((result.stdout or "")+"\n"+(result.stderr or "")).casefold()
    active="wpr recording is in progress" in text
    inactive=("there are no trace profiles running" in text or "wpr is not recording" in text)
    if active and not inactive and result.returncode==0:
        return "memory" if re.search(r"logging mode\s*:\s*memory",text) else "active"
    if inactive and not active:return "idle"
    return "unknown"

class Session:
    def __init__(self,wpr,folder,runner=subprocess.run):
        self.wpr=str(wpr);self.folder=folder;self.runner=runner
        self.name="LaunchBoost_"+secrets.token_hex(8)
        self.trace=folder/"startup.etl";self.owned=False;self.uncertain=False
    def call(self,args,*,named=False,timeout=20):
        cmd=[self.wpr,*args]
        if named:cmd+=["-instancename",self.name]
        result=self.runner(cmd,capture_output=True,text=True,errors="replace",timeout=timeout)
        # Full tool output is private/local for troubleshooting only.
        with (self.folder/"wpr-private.log").open("a",encoding="utf-8") as log:
            log.write(f"\n{args[0]} rc={result.returncode}\n{result.stdout or ''}\n{result.stderr or ''}\n")
        return result
    def state(self,named=False):
        return recording_state(self.call(["-status"],named=named))
    def start(self):
        profiles=self.call(["-profiles"])
        if profiles.returncode or not re.search(r"(?im)^\s*GeneralProfile\b",profiles.stdout or ""):
            raise RuntimeError("Required built-in WPR profile unavailable")
        if self.state()!="idle" or self.state(named=True)!="idle":
            raise RuntimeError("WPR recording state is not verified idle; no trace was started")
        try:
            result=self.call(["-start",PROFILE],named=True,timeout=30)
        except (OSError,subprocess.TimeoutExpired):
            self.check_possible_start()
            raise
        if result.returncode:
            self.check_possible_start()
            raise RuntimeError("Named WPR start refused; no elevation attempted")
        self.owned=True
        if self.state(named=True)!="memory":
            raise RuntimeError("Named memory-mode recording not verified")
    def check_possible_start(self):
        # A timed-out start may have registered our unique name. Never act
        # on a different session; report uncertainty when status is unclear.
        try:state=self.state(named=True)
        except (OSError,subprocess.TimeoutExpired):
            self.uncertain=True;return
        self.owned=state in ("memory","active")
        self.uncertain=state=="unknown"
    def marker(self,label):
        if label not in ("LaunchBoost_Request","LaunchBoost_Ready") or not self.owned:
            raise ValueError("Invalid owned trace marker")
        if self.call(["-marker",label],named=True).returncode:
            raise RuntimeError("WPR marker not recorded")
    def finish(self):
        if not self.owned:return False
        # The unique trace output did not exist before starting. Never use
        # -force, and never issue a stop/cancel against the default instance.
        if self.trace.exists():
            self.cancel_if_active()
            raise RuntimeError("Trace output already exists; no overwrite")
        try:
            result=self.call(["-stop",str(self.trace)],named=True,timeout=120)
            state=self.state(named=True)
        except (OSError,subprocess.TimeoutExpired):
            # A stop may still be merging after a timeout; do not cancel
            # blindly. Report the exact named session for local inspection.
            self.uncertain=True
            raise RuntimeError("Named trace stop did not complete; inspect WPR status") from None
        if state=="idle":
            self.owned=False
            if result.returncode==0 and self.trace.is_file() and self.trace.stat().st_size>0:return True
            raise RuntimeError("Named trace ended but no complete ETL was verified")
        if state in ("memory","active"):self.cancel_if_active()
        else:self.uncertain=True
        raise RuntimeError("Named recording could not be saved; inspect its status")
    def cancel_if_active(self):
        # Only cancel our previously verified, uniquely named recording,
        # when confirmed still active; must not target the default session.
        if not self.owned:return
        state=self.state(named=True)
        if state=="idle":self.owned=False;return
        if state not in ("memory","active"):
            self.uncertain=True;return
        self.call(["-cancel"],named=True)
        if self.state(named=True)=="idle":self.owned=False
        else:self.uncertain=True

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--exe",required=True,type=Path)
    parser.add_argument("--output",required=True,type=Path,help="new private local directory")
    parser.add_argument("--readiness",choices=("photoshop-document","application-window"),default="photoshop-document")
    parser.add_argument("--timeout-s",type=int,choices=(15,30,60),default=30)
    parser.add_argument("--allow-system-trace",action="store_true",help="explicit permission for system-wide private WPR trace")
    args=parser.parse_args()
    if os.name!="nt" or os.getenv("GITHUB_ACTIONS")=="true" or not args.allow_system_trace:
        parser.error("Explicit local Windows diagnostic permission required")
    exe=args.exe.resolve(strict=True)
    if not exe.is_file():parser.error("Choose an installed Adobe executable")
    try:expected=app_readiness(exe,args.readiness)
    except ValueError as exc:parser.error(str(exc))
    if other_adobe_running() or running(Path("launchboost-gui.exe")):
        parser.error("Close Adobe editors and LaunchBoost; existing processes are never touched")
    wpr=Path(os.environ["SystemRoot"])/"System32"/"wpr.exe"
    if not wpr.is_file():parser.error("Windows WPR is not available; no installation attempted")
    args.output.mkdir(parents=True,exist_ok=False)
    folder=args.output.resolve(strict=True)
    session=Session(wpr,folder)
    report=dict(method="private memory-mode WPR diagnostic; not comparable with untraced launches",
                readiness=args.readiness,application=expected,exe_sha256=sha256_file(exe),
                status="in_progress",instance=session.name,trace_saved=False)
    report_file=folder/"private-trace-report.json"
    document=args.readiness=="photoshop-document"
    image=folder/"LB_WPR_synthetic.png"
    if document:png(image,(20,40,60))
    probe=Probe();child=None;ready=False
    try:
        try:
            session.start()
            if other_adobe_running() or running(Path("launchboost-gui.exe")):
                raise RuntimeError("Unexpected editor or dashboard; no target launched")
            session.marker("LaunchBoost_Request")
            require_no_creative_apps()
            start=time.perf_counter()
            child=subprocess.Popen([str(exe),str(image)] if document else [str(exe)],
                                   cwd=exe.parent,creationflags=NORMAL)
            if document:probe.ready(child,image.stem,time.monotonic()+args.timeout_s)
            else:hwnd=probe.ready_proxy(child,expected,time.monotonic()+args.timeout_s)
            report["observed_ready_ms"]=(time.perf_counter()-start)*1000
            ready=True
            session.marker("LaunchBoost_Ready")
        finally:
            # Stop tracing BEFORE ordinary application close so close work
            # doesn't pollute the startup interval. No forced process close.
            if session.owned:report["trace_saved"]=session.finish()
        if ready and child is not None:
            if document:probe.close_owned(child,image.stem)
            else:probe.close_proxy(child,hwnd,expected)
        report["status"]="diagnostic_complete"
        report["trace_bytes"]=session.trace.stat().st_size
    except BaseException:
        report["status"]="incomplete"
        raise
    finally:
        report["named_recording_may_remain"]=session.owned or session.uncertain
        report_file.write_text(json.dumps(report,indent=2),encoding="utf-8")

if __name__=="__main__":main()
