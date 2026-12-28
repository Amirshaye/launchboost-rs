"""Measure Photoshop launch versus a deliberately resident standby instance.

Windows only. No plugin, preference, licensing, registry or cache changes.
Requires Photoshop fully closed, and uses synthetic PNGs, never user projects.
Standby is an experiment in shifting startup work earlier, not cold acceleration.
Raw measurements are local only; share aggregate results, not private paths.
"""
import argparse
import ctypes as C
from ctypes import wintypes as W
import hashlib
import json
import math
import os
from pathlib import Path
import random
import statistics
import struct
import subprocess
import time
import zlib

def png(path, rgb):
    def chunk(tag, data):
        return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", zlib.crc32(tag + data))
    pixels = (b"\x00" + bytes(rgb)*256)*256
    path.write_bytes(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", 256, 256, 8, 2, 0, 0, 0))
                     + chunk(b"IDAT", zlib.compress(pixels)) + chunk(b"IEND", b""))

def summary(rows, expected_pairs=None):
    if any(r.get("mode") not in ("normal","standby") or
           ("closed_normally" in r and r["closed_normally"] is not True) for r in rows):
        raise ValueError("Invalid trial mode")
    groups = {name:[r for r in rows if r["mode"]==name] for name in ("normal","standby")}
    normal, standby = groups["normal"], groups["standby"]
    a_ids=[r["pair"] for r in normal];b_ids=[r["pair"] for r in standby]
    if (not normal or not standby or a_ids!=b_ids or len(set(a_ids))!=len(a_ids)
        or any(type(i) is not int or i<0 for i in a_ids)
        or (expected_pairs is not None and set(a_ids)!=set(range(expected_pairs)))):
        raise ValueError("Incomplete, duplicate or unmatched measurement pairs")
    def valid(value,minimum):
        return type(value) in (int,float) and minimum<=value<=3_600_000 and math.isfinite(value)
    if any(not valid(r["ready_ms"],.001) for r in rows) or any(not valid(r["prepare_ms"],.001) for r in standby):
        raise ValueError("Invalid readiness or preparation time")
    a=[r["ready_ms"] for r in normal];b=[r["ready_ms"] for r in standby]
    prep=[r["prepare_ms"] for r in standby]
    deltas=[100*(1-y/x) for x,y in zip(a,b)]
    all_in=[x+y for x,y in zip(b,prep)]
    memory=lambda key:max((r[key] for r in standby if valid(r.get(key),0)),default=None)
    return dict(pairs=len(a),normal_median_ms=statistics.median(a),
                standby_click_median_ms=statistics.median(b),
                standby_prepare_median_ms=statistics.median(prep),
                standby_all_in_median_ms=statistics.median(all_in),
                paired_median_pct=statistics.median(deltas),
                worst_paired_saving_pct=min(deltas),wins=sum(d>0 for d in deltas),
                total_delta_pct=100*(1-sum(all_in)/sum(a)),
                net_all_in_saving_ms=sum(a)-sum(all_in),
                standby_max_observed_private_mib=memory("private_mib"),
                standby_max_observed_working_set_mib=memory("working_set_mib"))

def readiness_sample(previous, hwnd, now):
    """Repeated same responsive window samples, not merely two far-apart checks."""
    if not hwnd:return None,False
    if previous and previous[0]==hwnd and 0<=now-previous[2]<=.25:
        return (hwnd,previous[1],now),now-previous[1]>=.2
    return (hwnd,now,now),False

def unique_document_window(rows,marker):
    matches=[h for h,c,t in rows if c=="Photoshop" and marker.casefold() in t.casefold()]
    return matches[0] if len(matches)==1 else None

def eligible_window_shape(shape):
    return (shape["enabled"] and not any(shape[key] for key in ("minimized","owned","tool"))
            and shape["width"] is not None and shape["height"] is not None
            and shape["width"]>=320 and shape["height"]>=200)

class InputInterrupted(RuntimeError):
    """Stop the experiment without closing the editor after new user input."""


class LastInputInfo(C.Structure):
    _fields_ = [("cbSize", W.DWORD), ("dwTime", W.DWORD)]


class SessionIdleGuard:
    """Optional session-local input gate for unattended local comparisons.

    Win32 input time is a wrapping DWORD and need not be monotonic. A new
    value (including a backwards jump) ends the run. Reject implausibly old
    samples as well as future/failed samples. No key, pointer position,
    timestamp, user activity history or window content is recorded.
    """
    def __init__(self, sample, minimum_seconds):
        self.sample=sample
        self.minimum_ms=minimum_seconds*1000
        self.initial=None

    def check(self):
        try:
            now, last = self.sample()
            if (type(now) is not int or type(last) is not int or
                    not 0<=now<=0xffffffff or not 0<=last<=0xffffffff):
                raise ValueError("invalid input counters")
            elapsed=(now-last)&0xffffffff
        except (ValueError,TypeError,OSError):
            raise InputInterrupted("Session input-idle observation unavailable; stopped")
        if not self.minimum_ms<=elapsed<=24*60*60*1000:
            raise InputInterrupted("Session not verifiably idle; stopped")
        if self.initial is not None and last!=self.initial:
            raise InputInterrupted("New session input observed; stopped")
        self.initial=last


class Windows:
    def __init__(self):
        if os.name!="nt":
            raise RuntimeError("Run on Windows.")
        self.u=C.WinDLL("user32", use_last_error=True)
        self.k=C.WinDLL("kernel32", use_last_error=True)
        self.p=C.WinDLL("psapi", use_last_error=True)
        self.proc_callback=C.WINFUNCTYPE(W.BOOL,W.HWND,W.LPARAM)
        self.u.EnumWindows.argtypes=[self.proc_callback,W.LPARAM]
        self.u.IsWindowVisible.argtypes=[W.HWND]
        self.u.IsWindowVisible.restype=W.BOOL
        self.u.IsIconic.argtypes=[W.HWND]
        self.u.IsIconic.restype=W.BOOL
        self.u.IsWindowEnabled.argtypes=[W.HWND]
        self.u.IsWindowEnabled.restype=W.BOOL
        self.u.GetWindow.argtypes=[W.HWND,W.UINT]
        self.u.GetWindow.restype=W.HWND
        self.u.GetWindowLongW.argtypes=[W.HWND,C.c_int]
        self.u.GetWindowLongW.restype=C.c_long
        self.u.GetWindowRect.argtypes=[W.HWND,C.POINTER(W.RECT)]
        self.u.GetWindowRect.restype=W.BOOL
        self.u.GetWindowThreadProcessId.argtypes=[W.HWND,C.POINTER(W.DWORD)]
        self.u.GetWindowThreadProcessId.restype=W.DWORD
        self.u.GetClassNameW.argtypes=[W.HWND,W.LPWSTR,C.c_int]
        self.u.GetWindowTextW.argtypes=[W.HWND,W.LPWSTR,C.c_int]
        self.u.SendMessageTimeoutW.argtypes=[W.HWND,W.UINT,W.WPARAM,W.LPARAM,W.UINT,W.UINT,C.POINTER(C.c_size_t)]
        self.u.SendMessageTimeoutW.restype=W.LPARAM
        self.u.PostMessageW.argtypes=[W.HWND,W.UINT,W.WPARAM,W.LPARAM]
        self.k.GetExitCodeProcess.argtypes=[W.HANDLE,C.POINTER(W.DWORD)]
        self.p.GetProcessMemoryInfo.argtypes=[W.HANDLE,C.c_void_p,W.DWORD]
        self.k.GetProcessTimes.argtypes=[W.HANDLE]+[C.POINTER(C.c_uint64)]*4
        self.k.GetProcessIoCounters.argtypes=[W.HANDLE,C.c_void_p]

        self.u.GetLastInputInfo.argtypes=[C.POINTER(LastInputInfo)]
        self.u.GetLastInputInfo.restype=W.BOOL
        self.k.GetTickCount.argtypes=[]
        self.k.GetTickCount.restype=W.DWORD
        self.k.ProcessIdToSessionId.argtypes=[W.DWORD,C.POINTER(W.DWORD)]
        self.k.ProcessIdToSessionId.restype=W.BOOL

    def input_sample(self):
        # GetLastInputInfo reports only the invoking session rather than
        # system-wide state. Refuse non-interactive service session zero.
        session=W.DWORD()
        if not self.k.ProcessIdToSessionId(os.getpid(),C.byref(session)) or session.value==0:
            raise OSError("Interactive session not verified")
        info=LastInputInfo(C.sizeof(LastInputInfo),0)
        if not self.u.GetLastInputInfo(C.byref(info)):
            raise OSError("Input idle observation failed")
        return int(self.k.GetTickCount()),int(info.dwTime)

    def counters(self,p):
        handle=W.HANDLE(int(p._handle))
        values=[C.c_uint64() for _ in range(4)]
        io=(C.c_uint64*6)()
        if not self.k.GetProcessTimes(handle,*(C.byref(x) for x in values)):
            raise OSError("Unable to read process CPU time")
        if not self.k.GetProcessIoCounters(handle,C.byref(io)):
            raise OSError("Unable to read process I/O counters")
        # Process I/O includes cached reads and non-file handles, so does not
        # report physical SSD traffic; CPU time can exceed wall time.
        return dict(cpu_ms=(values[2].value+values[3].value)/10000,
                    read_mib=io[3]/1048576,write_mib=io[4]/1048576)

    def windows(self,pid):
        rows=[]
        @self.proc_callback
        def cb(hwnd,_):
            owner=W.DWORD()
            self.u.GetWindowThreadProcessId(hwnd,C.byref(owner))
            if owner.value!=pid or not self.u.IsWindowVisible(hwnd):
                return True
            title=C.create_unicode_buffer(512); cls=C.create_unicode_buffer(256)
            self.u.GetWindowTextW(hwnd,title,len(title)); self.u.GetClassNameW(hwnd,cls,len(cls))
            rows.append((hwnd,cls.value,title.value))
            return True
        self.u.EnumWindows(cb,0)
        return rows

    def responsive(self, hwnd):
        out=C.c_size_t(0)
        # SMTO_ABORTIFHUNG | SMTO_ERRORONEXIT: a disappearing owner is
        # not a successful responsiveness sample.
        return bool(self.u.SendMessageTimeoutW(hwnd,0,0,0,0x22,100,C.byref(out)))

    def window_thread(self,hwnd,pid):
        owner=W.DWORD()
        thread=self.u.GetWindowThreadProcessId(hwnd,C.byref(owner))
        return thread if thread and owner.value==pid else None

    def eligible_responsive(self,hwnd,pid):
        thread=self.window_thread(hwnd,pid)
        if not thread or not self.u.IsWindowVisible(hwnd) or not eligible_window_shape(self.window_shape(hwnd)):
            return False
        return (self.responsive(hwnd) and self.window_thread(hwnd,pid)==thread
                and bool(self.u.IsWindowVisible(hwnd)) and eligible_window_shape(self.window_shape(hwnd)))

    def window_shape(self,hwnd):
        """Reject tool, disabled, minimized and owned windows, even if titled."""
        rect=W.RECT()
        valid=bool(self.u.GetWindowRect(hwnd,C.byref(rect)))
        return dict(enabled=bool(self.u.IsWindowEnabled(hwnd)),
                    minimized=bool(self.u.IsIconic(hwnd)),
                    owned=bool(self.u.GetWindow(hwnd,4)),
                    tool=bool(self.u.GetWindowLongW(hwnd,-20)&0x80),
                    width=rect.right-rect.left if valid else None,
                    height=rect.bottom-rect.top if valid else None)

    def document_ready_window(self,p,marker):
        hwnd=unique_document_window(self.windows(p.pid),marker)
        return hwnd if hwnd and self.eligible_responsive(hwnd,p.pid) else None

    def wait_stable_window(self,p,deadline,probe,observe=None):
        """Stable readiness must be observed before the deadline, on the live child."""
        stable=None
        while time.monotonic()<deadline:
            if p.poll() is not None:
                raise RuntimeError("Original application process exited before readiness.")
            if observe is not None: observe(p)
            found=probe()
            now=time.monotonic()
            if now>=deadline:
                break
            if p.poll() is not None:
                raise RuntimeError("Original application exited during the readiness probe.")
            stable,confirmed=readiness_sample(stable,found,now)
            if confirmed:return found
            time.sleep(min(.025,max(0,deadline-now)))
        raise TimeoutError("No stable responsive application window before deadline.")

    def ready(self,p,marker,deadline,observe=None):
        return self.wait_stable_window(p,deadline,lambda:self.document_ready_window(p,marker),observe)

    def memory(self,p):
        class Counters(C.Structure):
            _fields_=[("cb",W.DWORD),("faults",W.DWORD)]+[(s,C.c_size_t) for s in
                ["peak_working","working","quota_peak_paged","quota_paged","quota_peak_nonpaged",
                 "quota_nonpaged","pagefile","peak_pagefile","private"]]
        m=Counters(); m.cb=C.sizeof(m)
        if not self.p.GetProcessMemoryInfo(W.HANDLE(int(p._handle)),C.byref(m),m.cb):
            raise OSError("Unable to read memory counters")
        return m.private/1048576,m.working/1048576

    def close_owned(self,p,marker,observe=None):
        if p.poll() is not None:
            raise RuntimeError("Owned Photoshop exited before close; trial not complete.")
        # The timed launch already ended. A transient busy document after
        # pressure relief is not permission to force-close, but neither
        # should a single failed poll prevent a normal, verified cleanup.
        try:
            hwnd=self.ready(p,marker,time.monotonic()+3,observe)
        except TimeoutError as e:
            raise RuntimeError("No unique responsive synthetic test document; leaving Photoshop open for inspection.") from e
        owner=W.DWORD()
        if p.poll() is not None:raise RuntimeError("Owned Photoshop exited before close; trial not complete.")
        if not self.u.GetWindowThreadProcessId(hwnd,C.byref(owner)) or owner.value!=p.pid:
            raise RuntimeError("Synthetic window identity changed; no close was requested.")
        if observe is not None:observe(p)
        if not self.u.PostMessageW(hwnd,0x10,0,0):
            raise OSError("Unable to request ordinary window close")
        try:
            if p.wait(timeout=45)!=0:
                raise RuntimeError("Photoshop exited with a nonzero status; trial not complete.")
        except subprocess.TimeoutExpired as e:
            raise RuntimeError("Photoshop did not close normally; no forced terminate.") from e

CREATIVE_IMAGES = ("photoshop.exe", "afterfx.exe", "adobe premiere pro.exe",
                   "adobe media encoder.exe", "adobe audition.exe", "illustrator.exe",
                   "aerender.exe", "aerendercore.exe", "ffmpeg.exe", "handbrakecli.exe",
                   "lightroom.exe", "blender.exe", "resolve.exe")

def running_any(exes, exclude_pid=None):
    """Fail closed on a process enumeration error, without tasklist/WMI.

    A snapshot avoids launching another utility during CPU-saturated trials.
    Only exact image basenames are compared; no command lines are inspected.
    """
    if os.name!="nt":
        raise RuntimeError("Run on Windows.")
    names = {Path(exe).name.casefold() for exe in exes}
    if not names:raise ValueError("Supply at least one exact process name")
    class Entry(C.Structure):
        _fields_=[("size",W.DWORD),("usage",W.DWORD),("pid",W.DWORD),("heap",C.c_size_t),
                  ("module",W.DWORD),("threads",W.DWORD),("parent",W.DWORD),("priority",W.LONG),
                  ("flags",W.DWORD),("name",W.WCHAR*260)]
    k=C.WinDLL("kernel32",use_last_error=True)
    k.CreateToolhelp32Snapshot.argtypes=[W.DWORD,W.DWORD];k.CreateToolhelp32Snapshot.restype=W.HANDLE
    k.Process32FirstW.argtypes=[W.HANDLE,C.POINTER(Entry)];k.Process32FirstW.restype=W.BOOL
    k.Process32NextW.argtypes=[W.HANDLE,C.POINTER(Entry)];k.Process32NextW.restype=W.BOOL
    k.CloseHandle.argtypes=[W.HANDLE];k.CloseHandle.restype=W.BOOL
    h=k.CreateToolhelp32Snapshot(2,0)
    if not h or h==C.c_void_p(-1).value:raise OSError("Unable to create process snapshot")
    try:
        e=Entry();e.size=C.sizeof(e)
        if not k.Process32FirstW(h,C.byref(e)):raise OSError("Process snapshot unavailable")
        while True:
            if e.pid!=exclude_pid and e.name.casefold() in names:return True
            if not k.Process32NextW(h,C.byref(e)):
                if C.get_last_error()!=18:raise OSError("Incomplete process snapshot")
                return False
    finally:
        k.CloseHandle(h)

def running(exe):
    return running_any((exe,))

def other_adobe_running(exclude_pid=None):
    """Check known creative editors and render workers using one fail-closed snapshot."""
    return running_any(CREATIVE_IMAGES, exclude_pid=exclude_pid)

def require_no_creative_apps(exclude_pid=None):
    # This narrows the check-to-spawn race. It is not an OS-atomic reservation;
    # all readiness and close actions still verify the exact owned PID.
    names = (*CREATIVE_IMAGES, "launchboost-gui.exe")
    if running_any(names, exclude_pid=exclude_pid):
        raise RuntimeError("Unexpected editor, render worker or dashboard; no test launch requested.")

def sha256_file(path):
    h=hashlib.sha256()
    with path.open("rb") as f:
        for block in iter(lambda: f.read(1024*1024),b""):
            h.update(block)
    return h.hexdigest()

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--exe",required=True,type=Path)
    parser.add_argument("--output",required=True,type=Path)
    parser.add_argument("--pairs",type=int,default=8,choices=(2,4,8,12))
    parser.add_argument("--require-idle",type=int,choices=(60,120,300),
                        help="unattended test: stop on new session input")
    args=parser.parse_args()
    exe=args.exe.resolve(strict=True)
    if os.name!="nt" or exe.name.casefold()!="photoshop.exe" or not exe.is_file():
        raise SystemExit("Supply an installed Photoshop.exe on Windows.")
    if other_adobe_running() or running(Path("launchboost-gui.exe")):
        raise SystemExit("Close Photoshop and LaunchBoost first; pre-existing processes are never touched.")
    win=Windows()
    guard=SessionIdleGuard(win.input_sample,args.require_idle) if args.require_idle else None
    def check_idle(_=None):
        if guard is not None:guard.check()
    try:check_idle()
    except InputInterrupted as exc:parser.error(str(exc))
    args.output.mkdir(parents=True,exist_ok=False)
    order=["standby","normal"]*(args.pairs//2); random.Random(9246).shuffle(order)
    report=dict(method="stable responsive main document window; mixed OS cache; no added load",
                exe_sha256=sha256_file(exe),pairs=args.pairs,comparison_arms=("normal","standby"),
                rows=[],status="in_progress",session_idle_guard_seconds=args.require_idle)
    report_file=args.output/"adobe-standby-report.json"
    try:
        # Cleanup only on success; failed experiment retains synthetic files
        # while an app may still be open. No user documents are touched.
        root=args.output/"synthetic"; root.mkdir()
        for pair,first in enumerate(order):
            for mode in (first,"normal" if first=="standby" else "standby"):
                check_idle()
                if other_adobe_running() or running(Path("launchboost-gui.exe")):
                    raise RuntimeError("Photoshop or dashboard is already running before trial.")
                files=[root/f"LB_probe_{pair}_{mode}_{kind}.png" for kind in ("prepare","request")]
                png(files[0],(10,30,80)); png(files[1],(80,30,10))
                def launch(file):
                    return subprocess.Popen([str(exe),str(file.resolve())],cwd=exe.parent,
                                            creationflags=subprocess.NORMAL_PRIORITY_CLASS)
                require_no_creative_apps()
                check_idle()
                start=time.perf_counter()
                p=launch(files[0] if mode=="standby" else files[1])
                prep=0; private=working=None; pre_counters=None
                marker=files[0].stem if mode=="standby" else files[1].stem
                win.ready(p,marker,time.monotonic()+120,check_idle)
                check_idle()
                ready=(time.perf_counter()-start)*1000
                if mode=="standby":
                    prep=ready
                    pre_counters=win.counters(p)
                    private,working=win.memory(p)
                    if p.poll() is not None:
                        raise RuntimeError("Prepared Photoshop exited; no reuse request was sent.")
                    require_no_creative_apps(exclude_pid=p.pid)
                    if p.poll() is not None:
                        raise RuntimeError("Prepared Photoshop exited; no reuse request was sent.")
                    check_idle()
                    start=time.perf_counter()
                    # Ordinary second invocation: no injection, remote threads,
                    # hiding, shortcut interception or undocumented Adobe flags.
                    request=launch(files[1])
                    marker=files[1].stem
                    win.ready(p,marker,time.monotonic()+120,check_idle)
                    check_idle()
                    ready=(time.perf_counter()-start)*1000
                    # Preserve the successful document observation as
                    # diagnostic evidence even when the ordinary invocation
                    # exits nonzero. It cannot authorize comparative savings.
                    diagnostic=dict(pair=pair,prepare_ms=prep,observed_request_ready_ms=ready,
                                    original_document_observed=True,
                                    distinct_request_pid=request.pid!=p.pid)
                    report.setdefault("standby_reuse_diagnostics",[]).append(diagnostic)
                    if request.pid!=p.pid and request.poll() is None:
                        try: request.wait(timeout=5)
                        except subprocess.TimeoutExpired:
                            diagnostic["status"]="second_invocation_still_running"
                            raise RuntimeError("Second invocation has not exited; standby reuse unverified.")
                    code=request.poll()
                    diagnostic["request_exit_code"]=code if type(code) is int and -(1<<31)<=code<1<<32 else None
                    if request.pid==p.pid or code!=0:
                        diagnostic["status"]="ordinary_invocation_not_successful"
                        raise RuntimeError("Ordinary second invocation did not exit successfully.")
                    diagnostic["status"]="ordinary_invocation_exited_successfully"
                ready_private,ready_working=win.memory(p)
                counters=win.counters(p)
                check_idle()
                win.close_owned(p,marker,check_idle)
                row=dict(pair=pair,mode=mode,ready_ms=ready,prepare_ms=prep,
                         private_mib=private,working_set_mib=working,request_private_mib=ready_private,
                         request_working_set_mib=ready_working,first=mode==first,
                         readiness_event="photoshop-document",process_counters=counters,prepare_counters=pre_counters,
                         closed_normally=True)
                report["rows"].append(row)
                report_file.write_text(json.dumps(report,indent=2),encoding="utf-8")
                print(json.dumps(row),flush=True)
                time.sleep(1)
        check_idle()
        if sha256_file(exe)!=report["exe_sha256"]:
            raise RuntimeError("Photoshop executable changed during measurement.")
        # Small diagnostic runs retain raw measurements, without publishing
        # a paired performance percentage. Eight or more pairs are still
        # descriptive, not a guarantee of cold-start improvement.
        if args.pairs<8:
            report["status"]="pilot"
            print("Standby pilot complete; no comparative savings claim.")
        else:
            report["summary"]=summary(report["rows"],args.pairs)
            report["status"]="complete"
            print(json.dumps(report["summary"],indent=2))
    except BaseException as e:
        report["status"]="incomplete"; report["error"]=str(e)
        raise
    finally:
        report_file.write_text(json.dumps(report,indent=2),encoding="utf-8")

if __name__=="__main__":
    main()
