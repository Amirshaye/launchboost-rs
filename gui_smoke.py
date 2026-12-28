"""Windows-only integration test of the three desktop actions and own-window preview."""
import ctypes as C
from ctypes import wintypes as W
import os, pathlib, shutil, struct, subprocess, sys, tempfile, time

gui=pathlib.Path(sys.argv[1]).resolve()
fixture_src=pathlib.Path(__file__).parent/"tests"/"fixtures"/"windows_window.rs"
# Capture only the test-owned GUI window with PrintWindow, never the desktop.
# This is a CI visual-review artifact, not an application feature.
user=C.WinDLL("user32",use_last_error=True)
gdi=C.WinDLL("gdi32",use_last_error=True)
def proto(lib,name,result,*args):
    fn=getattr(lib,name);fn.restype=result;fn.argtypes=args;return fn
H=W.HANDLE
cbtype=C.WINFUNCTYPE(W.BOOL,W.HWND,W.LPARAM)
enum=proto(user,"EnumWindows",W.BOOL,cbtype,W.LPARAM)
pid_of=proto(user,"GetWindowThreadProcessId",W.DWORD,W.HWND,C.POINTER(W.DWORD))
visible=proto(user,"IsWindowVisible",W.BOOL,W.HWND)
class_name=proto(user,"GetClassNameW",C.c_int,W.HWND,W.LPWSTR,C.c_int)
rect_of=proto(user,"GetWindowRect",W.BOOL,W.HWND,C.POINTER(W.RECT))
get_dc=proto(user,"GetDC",H,W.HWND)
release_dc=proto(user,"ReleaseDC",C.c_int,W.HWND,H)
print_window=proto(user,"PrintWindow",W.BOOL,W.HWND,H,W.UINT)
post=proto(user,"PostMessageW",W.BOOL,W.HWND,W.UINT,W.WPARAM,W.LPARAM)
show=proto(user,"ShowWindow",W.BOOL,W.HWND,C.c_int)
make_dc=proto(gdi,"CreateCompatibleDC",H,H)
make_bitmap=proto(gdi,"CreateCompatibleBitmap",H,H,C.c_int,C.c_int)
select=proto(gdi,"SelectObject",H,H,H)
delete_bitmap=proto(gdi,"DeleteObject",W.BOOL,H)
delete_dc=proto(gdi,"DeleteDC",W.BOOL,H)
class Header(C.Structure):
    _fields_=[("size",W.DWORD),("width",W.LONG),("height",W.LONG),("planes",W.WORD),("bits",W.WORD),
              ("compression",W.DWORD),("image_size",W.DWORD),("x",W.LONG),("y",W.LONG),("used",W.DWORD),("important",W.DWORD)]
dib=proto(gdi,"GetDIBits",C.c_int,H,H,W.UINT,W.UINT,C.c_void_p,C.POINTER(Header),W.UINT)

def own_window(pid):
    found=[]
    @cbtype
    def callback(hwnd,param):
        proc=W.DWORD()
        pid_of(hwnd,C.byref(proc))
        if proc.value==pid and visible(hwnd):
            name=C.create_unicode_buffer(80)
            class_name(hwnd,name,len(name))
            if name.value=="LaunchBoostNativeWindow":found.append(hwnd)
        return True
    enum(callback,0)
    return found[0] if found else None

def capture(hwnd,path):
    # Flush pending paints for this owned window only before PrintWindow.
    # This avoids racing a child caption's invalidated background.
    redraw=proto(user,"RedrawWindow",W.BOOL,H,C.c_void_p,H,W.UINT)
    assert redraw(hwnd,None,None,0x0001|0x0080|0x0100),"owned redraw failed"
    rc=W.RECT();assert rect_of(hwnd,C.byref(rc))
    w,h=rc.right-rc.left,rc.bottom-rc.top
    assert 200<=w<=5000 and 150<=h<=4000,(w,h)
    dc=get_dc(hwnd);assert dc
    mem=bitmap=old=None
    try:
        mem=make_dc(dc);assert mem
        bitmap=make_bitmap(dc,w,h);assert bitmap
        old=select(mem,bitmap);assert old
        assert print_window(hwnd,mem,0),"PrintWindow failed"
        select(mem,old);old=None
        hdr=Header(C.sizeof(Header),w,h,1,32,0,w*h*4,0,0,0,0)
        buf=C.create_string_buffer(w*h*4)
        assert dib(mem,bitmap,0,h,buf,C.byref(hdr),0)==h
        raw=buf.raw
        assert len(set(raw[::4]))>1,"blank capture"
        get_child=proto(user,"GetDlgItem",H,H,C.c_int)
        def rgb_at(x,y):
            i=(h-1-y)*w*4+x*4
            return raw[i:i+3]
        with path.open("xb") as f:
            f.write(struct.pack("<2sIHHI",b"BM",14+C.sizeof(Header)+len(raw),0,0,14+C.sizeof(Header)))
            f.write(bytes(hdr));f.write(raw)
        # The branded header is dark; a mostly white caption rectangle
        # indicates a missed owner draw rather than a hovered close button.
        # High-contrast/system-light rendering is intentionally exempt.
        if max(rgb_at(min(8,w-1),min(8,h-1)))<100:
            for ident in (120,121,122):
                cr=W.RECT();child=get_child(hwnd,ident)
                if child and rect_of(child,C.byref(cr)):
                    pixels=[rgb_at(x,y)
                            for y in range(max(0,cr.top-rc.top+2),min(h,cr.bottom-rc.top-2),2)
                            for x in range(max(0,cr.left-rc.left+2),min(w,cr.right-rc.left-2),2)]
                    if pixels:
                        assert sum(min(px)>230 for px in pixels)<len(pixels)*.8, f"unpainted caption control {ident} in {path.name}"
    finally:
        if old:select(mem,old)
        if bitmap:delete_bitmap(bitmap)
        if mem:delete_dc(mem)
        release_dc(hwnd,dc)

subprocess.run([str(gui),"--self-test"],check=True,timeout=30)
subprocess.run([str(gui),"--self-test-layout"],check=True,timeout=30)
subprocess.run([str(gui),"--self-test-guided-controls"],check=True,timeout=30)
with tempfile.TemporaryDirectory(prefix="LaunchBoost GUI test ") as temp:
    fixture=pathlib.Path(temp)/"test-window.exe"
    subprocess.run(["rustc","--edition=2021",str(fixture_src),"-o",str(fixture)],check=True,timeout=60)
    marker=fixture.with_suffix(".done")
    for mode in ("--self-test-measure","--self-test-warm","--self-test-responsive"):
        subprocess.run([str(gui),mode,str(fixture)],check=True,timeout=30)
        deadline=time.monotonic()+10
        while time.monotonic()<deadline:
            if marker.exists() and marker.read_text().strip()=="done": break
            time.sleep(.025)
        assert marker.read_text().strip()=="done","target did not exit normally"
        marker.unlink()
    # Generic Adobe readiness/close proxy smoke on an owned synthetic native
    # fixture only. It never starts Adobe or reads user documents in CI.
    sys.path.insert(0,str(pathlib.Path(__file__).parent/"tools"))
    from benchmark_adobe_boost import Probe
    proxy=Probe()
    p=subprocess.Popen([str(fixture),"adobe-proxy",str(marker)])
    hwnd=proxy.ready_proxy(p,"after effects",time.monotonic()+10)
    # Only the test target is open. The guarded launcher must refuse it
    # rather than spawn another instance or close the first one.
    duplicate_marker=pathlib.Path(temp)/"duplicate.done"
    tool=gui.with_name("launchboost.exe")
    blocked=subprocess.run([str(tool),"--require-closed","--mode","responsive","--",str(fixture),"adobe-proxy",str(duplicate_marker)],capture_output=True,text=True,timeout=10)
    assert blocked.returncode==2 and blocked.stderr.startswith("Launch measurement refused: target already running."),blocked.stderr
    assert p.poll() is None and not duplicate_marker.exists(),"guard altered or duplicated the existing target"
    close_start=time.monotonic()
    proxy.close_proxy(p,hwnd,"after effects")
    assert time.monotonic()-close_start<5,"proxy fixture should close through ordinary WM_CLOSE"
    assert p.returncode==0 and marker.read_text()=="done" and not duplicate_marker.exists()
    marker.unlink()
    print("Native application-window proxy fixture completed.",flush=True)
    asset=pathlib.Path(temp)/"selected cache file.bin"
    asset.write_bytes(b"X"*(1024*1024))
    subprocess.run([str(gui),"--self-test-assets",str(fixture),str(asset)],check=True,timeout=30)
    assert not marker.exists(),"prepare-only unexpectedly launched target"
    asset.unlink()
    settings_dir=pathlib.Path(temp)/"working folder"
    settings_dir.mkdir()
    settings_marker=settings_dir/"marker file.done"
    subprocess.run([str(gui),"--self-test-settings",str(fixture),str(settings_dir)],check=True,timeout=30)
    deadline=time.monotonic()+10
    while time.monotonic()<deadline:
        if settings_marker.is_file() and settings_marker.read_text()=="done":break
        time.sleep(.025)
    assert settings_marker.read_text()=="done","quoted argument or working directory was not passed to target"
    settings_marker.unlink()
    standby_fixture=fixture.with_name("standby-window.exe")
    standby_marker=standby_fixture.with_suffix(".done")
    shutil.copyfile(fixture,standby_fixture)
    secondary_fixture=fixture.with_name("standby-secondary.exe")
    secondary_marker=secondary_fixture.with_suffix(".done")
    shutil.copyfile(fixture,secondary_fixture)
    race_fixture=fixture.with_name("standby-race.exe")
    race_marker=race_fixture.with_suffix(".done")
    shutil.copyfile(fixture,race_fixture)
    subprocess.run([str(gui),"--self-test-standby-cache",str(standby_fixture)],check=True,timeout=50)
    assert standby_marker.read_text().strip() in {"done","admission_skip"}
    print("Native standby/cache probe:",standby_marker.read_text().strip(),flush=True)
    if standby_marker.read_text().strip()=="done":
        activation_marker=standby_fixture.with_suffix(".activation")
        state=activation_marker.read_text().strip()
        assert state in {"Confirmed","RequestedNotConfirmed","NotForeground"}
        print("Native standby window activation:",state,flush=True)
        activation_marker.unlink()
        assert secondary_marker.read_text().strip() in {"done","admission_skip"}
        print("Native additional standby probe:",secondary_marker.read_text().strip(),flush=True)
        assert race_marker.read_text().strip() in {"done","admission_skip"}
        print("Native duplicate-start race:",race_marker.read_text().strip(),flush=True)
        race_marker.unlink()
        secondary_marker.unlink()
    else:
        assert not secondary_marker.exists() and not race_marker.exists(),"additional fixture launched despite initial admission skip"
    standby_marker.unlink()
    standby_fixture.unlink()
    secondary_fixture.unlink()
    race_fixture.unlink()
    isolated_local=pathlib.Path(temp)/"isolated local appdata"
    isolated_local.mkdir()
    learning_env=os.environ.copy()
    learning_env["LOCALAPPDATA"]=str(isolated_local)
    learning_env["LB_GUI_SMOKE_LEARNING"]="isolated"
    guided=subprocess.Popen([str(gui),"--self-test-guided-learn-preview",str(fixture)],env=learning_env)
    guided_hwnd=None
    try:
        deadline=time.monotonic()+100
        while time.monotonic()<deadline:
            if guided.poll() is not None:raise RuntimeError("guided GUI exited before preview")
            guided_hwnd=own_window(guided.pid)
            if guided_hwnd and fixture.with_suffix(".policy").is_file():break
            time.sleep(.05)
        assert guided_hwnd and fixture.with_suffix(".policy").is_file(),"guided chart did not complete"
        time.sleep(.15)
        capture(guided_hwnd,pathlib.Path("gui-measured-preview.bmp"))
    finally:
        if guided_hwnd:post(guided_hwnd,0x10,0,0)
        guided.wait(timeout=15)
    assert guided.returncode==0
    assert marker.read_text().splitlines()==["done"]*16,"guided trials did not naturally finish"
    bank=isolated_local/"LaunchBoostRS"/"learning"
    learned=list(bank.glob("*.policy"))
    assert len(learned)==1 and len(learned[0].with_suffix(".csv").read_text().splitlines())==9,"Auto Learn snapshot missing"
    print("Native Auto Learn and Performance Dashboard passed.",flush=True)
    evidence=fixture.with_suffix(".csv")
    policy=fixture.with_suffix(".policy")
    assert len(evidence.read_text().splitlines())==9 and policy.read_text().startswith("launchboost-policy-v1")
    marker.unlink()
    subprocess.run([str(gui),"--self-test-profile",str(fixture),str(policy)],check=True,timeout=30)
    deadline=time.monotonic()+10
    while time.monotonic()<deadline:
        if marker.exists() and marker.read_text().strip()=="done":break
        time.sleep(.025)
    assert marker.read_text().strip()=="done","profile target did not exit normally"
    evidence.unlink();policy.unlink();marker.unlink()
    # The marker is written immediately before natural process exit.
    deadline=time.monotonic()+5
    while True:
        try:
            fixture.unlink()
            break
        except PermissionError:
            if time.monotonic()>=deadline: raise
            time.sleep(.05)

p=subprocess.Popen([str(gui)])
hwnd=None
try:
    deadline=time.monotonic()+10
    while time.monotonic()<deadline:
        hwnd=own_window(p.pid)
        if hwnd:break
        time.sleep(.05)
    assert hwnd,"desktop window did not appear"
    button=proto(user,"GetDlgItem",H,H,C.c_int)(hwnd,119)
    send=proto(user,"SendMessageW",W.LPARAM,H,W.UINT,W.WPARAM,W.LPARAM)
    def live_caption():
        value=C.create_unicode_buffer(128)
        send(button,13,len(value),C.addressof(value))
        return value.value
    assert button and live_caption().startswith("Live Boost ON"),live_caption()
    send(hwnd,0x111,119,button)
    assert live_caption().startswith("Live Boost OFF"),live_caption()
    send(hwnd,0x111,119,button)
    assert live_caption().startswith("Live Boost ON"),live_caption()
    get_child=proto(user,"GetDlgItem",H,H,C.c_int)
    zoomed=proto(user,"IsZoomed",W.BOOL,H)
    iconic=proto(user,"IsIconic",W.BOOL,H)
    client=proto(user,"GetClientRect",W.BOOL,H,C.POINTER(W.RECT))
    move=proto(user,"MoveWindow",W.BOOL,H,C.c_int,C.c_int,C.c_int,C.c_int,W.BOOL)
    def wait_for(condition):
        until=time.monotonic()+4
        while time.monotonic()<until:
            if condition():return
            time.sleep(.03)
        raise AssertionError("window state did not change")
    def frame():
        outer=W.RECT()
        inside=W.RECT()
        assert rect_of(hwnd,C.byref(outer)) and client(hwnd,C.byref(inside))
        assert (outer.right-outer.left,outer.bottom-outer.top)==(inside.right,inside.bottom), "default frame is still present"
        return outer.left,outer.top,inside.right,inside.bottom
    def point(x,y):
        return (x&65535)|((y&65535)<<16)
    def click(identifier):
        ctrl=get_child(hwnd,identifier)
        assert ctrl
        send(ctrl,0x00f5,0,0)
    x,y,w,h=frame()
    for u,v,expected in [(0,0,13),(w-1,0,14),(0,h-1,16),(w-1,h-1,17),
                         (w//2,0,12),(0,h//2,10),(w-1,h//2,11),(w//2,h-1,15),
                         (w//20,h//20,2),(w//2,h//2,1)]:
        assert send(hwnd,0x0084,0,point(x+u,y+v))==expected,(u,v,expected)
    capture(hwnd,pathlib.Path("gui-preview.bmp"))
    # Telemetry is useful even without a selected target; inspect only this
    # owned dashboard's child controls, and keep the normal preview unchanged.
    time.sleep(.25)
    click(118)
    enum_child=proto(user,"EnumChildWindows",W.BOOL,H,cbtype,W.LPARAM)
    result=[]
    @cbtype
    def read_result(child,param):
        cls=C.create_unicode_buffer(40);class_name(child,cls,len(cls))
        if cls.value=="Edit" or cls.value=="EDIT":
            value=C.create_unicode_buffer(8192)
            send(child,13,len(value),C.addressof(value))
            if "Performance Dashboard" in value.value:
                result.append(value.value)
        return True
    enum_child(hwnd,read_result,0)
    assert len(result)==1 and "Live monitor: running" in result[0] and "Maximum sample gap" in result[0]
    assert "Choose an application" in result[0]
    capture(hwnd,pathlib.Path("gui-telemetry-preview.bmp"))
    telemetry_probe=Probe()
    first=telemetry_probe.dashboard_telemetry(p)
    assert first and first["running"],"native bounded telemetry refresh failed"
    time.sleep(.25)
    second=telemetry_probe.dashboard_telemetry(p)
    assert second and second["running"] and second["uptime_s"]>=first["uptime_s"]
    assert second["cpu_samples"]>=first["cpu_samples"],"native monitor counters regressed"
    print("Native bounded monitor telemetry snapshots passed.",flush=True)

    assert move(hwnd,x+5,y+5,w-10,h-10,True)
    assert frame()==(x+5,y+5,w-10,h-10)
    assert move(hwnd,x,y,w,h,True)
    click(121)
    wait_for(lambda:zoomed(hwnd))
    time.sleep(.2)
    frame()
    capture(hwnd,pathlib.Path("gui-maximized-preview.bmp"))
    click(121)
    wait_for(lambda:not zoomed(hwnd))
    send(hwnd,0xa3,2,point(x+w//20,y+h//20))
    wait_for(lambda:zoomed(hwnd))
    click(121)
    wait_for(lambda:not zoomed(hwnd))
    click(120)
    wait_for(lambda:iconic(hwnd))
    show(hwnd,9)
    wait_for(lambda:not iconic(hwnd))
    assert live_caption().startswith("Live Boost ON")
    click(122)
    p.wait(timeout=10)
    hwnd=None
    print("Glass frame passed edge, corner, caption, move, resize, maximize, restore, minimize and close tests")
finally:
    if hwnd:post(hwnd,0x10,0,0) # WM_CLOSE; close only this test-owned GUI.
    p.wait(timeout=15)
assert p.returncode==0
print("All three GUI actions, natural completion, and own-window preview passed.")

# Compare observed live-boost behavior under ordinary and contended synthetic
# CPU workloads on the disposable hosted Windows machine only.
if os.getenv("GITHUB_ACTIONS")=="true":
    runner=pathlib.Path(__file__).parent/"tools"/"benchmark_synthetic.py"
    bench_root=pathlib.Path("benchmarks")/"synthetic-live"
    bench_root.parent.mkdir(exist_ok=True)
    subprocess.run([sys.executable,str(runner),"--gui",str(gui),"--output",str(bench_root)],check=True,timeout=140)
    # Separate diagnostic: no repeated dashboard creation under CPU pressure.
    # Preserve both reports without treating either timing as proof of speedup.
    subprocess.run([sys.executable,str(runner),"--gui",str(gui),"--output",
                    str(bench_root.with_name("synthetic-resident")),
                    "--resident","--first-loaded-arm","on"],check=True,timeout=140)
    subprocess.run([sys.executable,str(runner),"--gui",str(gui),"--output",
                    str(bench_root.with_name("synthetic-settled")),
                    "--settled","--first-loaded-arm","on"],check=True,timeout=140)
