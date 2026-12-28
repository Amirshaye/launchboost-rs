from collections import Counter
import importlib.util
import os
import subprocess
import time
from pathlib import Path
import sys
import unittest
from unittest.mock import patch,MagicMock

tools=Path(__file__).resolve().parents[1]/"tools"
sys.path.insert(0,str(tools))
import benchmark_adobe_boost as bench

class ComparisonTest(unittest.TestCase):
    def test_balanced_orders(self):
        for blocks in (1,2):
            rows=bench.trial_order(blocks)
            self.assertEqual(len(rows),6*blocks)
            self.assertEqual(len(set(rows)),6)
            for i in range(3):
                self.assertEqual(Counter(row[i] for row in rows),{k:2*blocks for k in bench.MODES})
    def test_pressure_worker_lifetime_is_explicit_and_bounded(self):
        for invalid in (0,-1,361,True,180.0):
            with self.assertRaises(ValueError):
                with bench.pressure(0,Path("."),invalid):pass
        with bench.pressure(0,Path("."),360) as workers:
            self.assertEqual(workers,[])
        import tempfile
        with tempfile.TemporaryDirectory() as root:
            with patch.object(bench.subprocess,"Popen",return_value=MagicMock()) as spawn, patch.object(bench.time,"sleep"):
                with bench.pressure(1,Path(root),360) as workers:
                    self.assertEqual(len(workers),1)
                    self.assertEqual(spawn.call_args.args[0][-1],"360")
                self.assertTrue((Path(root)/"stop").is_file())
                workers[0].wait.assert_called_once_with(timeout=15)
    def test_system_counters_fail_closed(self):
        self.assertEqual(bench.system_cpu_pct((100,100),(125,200)),75)
        self.assertIsNone(bench.system_cpu_pct((100,100),(99,200)))
        self.assertIsNone(bench.system_cpu_pct((100,100),(100,99)))
        self.assertIsNone(bench.system_cpu_pct((100,100),(300,200)))

    def test_bounded_cpu_observation_requires_complete_group_and_timing(self):
        def sample(before,after,elapsed,groups=1):
            values=iter([before,after]);clock=iter([0,elapsed])
            return bench.bounded_prelaunch_sample(lambda:next(values),lambda:groups,lambda _:None,lambda:next(clock))
        self.assertEqual(sample((100,100),(125,200),.75),(75,(125,200)))
        for args in (((100,100),(125,200),1.51),((100,100),(125,200),.7),
                     ((100,100),(99,200),.75),((100,100),(125,200),.75,2)):
            self.assertEqual(sample(*args),(None,None))
        self.assertTrue(bench.valid_prelaunch_arm([5,20],10))
        self.assertFalse(bench.valid_prelaunch_arm([5,20],21))
        self.assertFalse(bench.valid_prelaunch_arm([],None))

    def test_session_idle_guard_checks_wrap_and_stops_on_any_changed_tick(self):
        for sample in ((1000,900),(10,20),(1<<32,0),(True,0),(100000,None),
                       (24*60*60*1000+1,0)):
            with self.assertRaises(bench.InputInterrupted):
                bench.SessionIdleGuard(lambda:sample,60).check()
        guard=bench.SessionIdleGuard(lambda:(100000,40000),60)
        guard.check() # exactly 60 seconds
        guard.sample=lambda:(101000,40000)
        guard.check()
        for changed in (39999,40001):
            guard.sample=lambda:(101000,changed)
            with self.assertRaises(bench.InputInterrupted):guard.check()
        wrap=bench.SessionIdleGuard(lambda:(60000,0xffffffff),60)
        wrap.check()
        with self.assertRaises(bench.InputInterrupted):
            bench.SessionIdleGuard(lambda:None,60).check()
        def missing():raise OSError("no input session")
        with self.assertRaises(bench.InputInterrupted):
            bench.SessionIdleGuard(missing,60).check()

    def test_unattended_launch_stops_before_spawn_or_preserves_editor_on_input(self):
        import json
        import tempfile
        from types import SimpleNamespace
        # The test runner only: no Win32 or real process launch.
        for interrupted_at in (1,3,4,6):
            with self.subTest(interrupted_at=interrupted_at), tempfile.TemporaryDirectory() as temp:
                root=Path(temp)
                exe=root/"Photoshop.exe";exe.write_bytes(b"fixture")
                paths={}
                for name in ("original","candidate"):
                    d=root/name;d.mkdir()
                    paths[name]=d/"launchboost-gui.exe"
                    paths[name].write_bytes(name.encode())
                output=root/"result"
                argv=["test","--exe",str(exe),"--original",str(paths["original"]),
                      "--candidate",str(paths["candidate"]),"--output",str(output),
                      "--pilot","--require-idle","60"]
                probe=MagicMock()
                reads=0
                def input_sample():
                    nonlocal reads
                    reads+=1
                    return (100000,99000) if reads>=interrupted_at else (100000,20000)
                probe.input_sample.side_effect=input_sample
                probe.prelaunch.return_value=(20,(100,200))
                probe.system.return_value=(120,300)
                probe.counters.return_value=dict(cpu_ms=1,read_mib=0,write_mib=0)
                probe.memory.return_value=(10,20)
                probe.priority.return_value=32
                def ready(p,stem,deadline,observe):
                    observe(p);return 42
                probe.ready.side_effect=ready
                child=MagicMock();child.poll.return_value=None
                with patch.object(bench,"os",SimpleNamespace(name="nt",cpu_count=lambda:8)), \
                     patch.object(bench.sys,"argv",argv),patch.object(bench,"Probe",return_value=probe), \
                     patch.object(bench,"other_adobe_running",return_value=False), \
                     patch.object(bench,"running",return_value=False), \
                     patch.object(bench,"require_no_creative_apps"), \
                     patch.object(bench.subprocess,"Popen",return_value=child) as spawn, \
                     patch("sys.stderr"):
                    with self.assertRaises(SystemExit if interrupted_at==1 else bench.InputInterrupted):
                        bench.main()
                self.assertEqual(spawn.call_count,int(interrupted_at>=4))
                probe.close_owned.assert_not_called()
                if interrupted_at==1:
                    self.assertFalse(output.exists())
                else:
                    report=json.loads((output/"adobe-boost-report.json").read_text())
                    self.assertEqual(report["status"],"incomplete")
                    self.assertNotIn("summary",report)
                    if interrupted_at>=4:
                        self.assertTrue(report["rows"][0]["session_input_interrupted"])
                        self.assertFalse(report["rows"][0]["closed_normally"])

    def test_timed_pressure_is_released_before_ordinary_close(self):
        import json
        import tempfile
        from types import SimpleNamespace
        from contextlib import contextmanager
        with tempfile.TemporaryDirectory() as temp:
            root=Path(temp);exe=root/"Photoshop.exe";exe.write_bytes(b"fixture")
            paths={}
            for name in ("original","candidate"):
                d=root/name;d.mkdir();paths[name]=d/"launchboost-gui.exe"
                paths[name].write_bytes(name.encode())
            output=root/"result"
            argv=["test","--exe",str(exe),"--original",str(paths["original"]),
                  "--candidate",str(paths["candidate"]),"--output",str(output),
                  "--pilot","--workers","2"]
            probe=MagicMock()
            probe.prelaunch.return_value=(80,(100,200))
            probe.system.return_value=(120,300)
            probe.counters.return_value=dict(cpu_ms=1,read_mib=0,write_mib=0)
            probe.memory.return_value=(10,20)
            probe.priority.return_value=32
            probe.dashboard_telemetry.return_value=None
            events=[]
            worker=MagicMock();worker.poll.return_value=None
            @contextmanager
            def controlled_pressure(count,folder):
                events.append("pressure_start")
                try:yield [worker,worker]
                finally:events.append("pressure_end")
            @contextmanager
            def dashboard(probe,path):
                events.append("dashboard_start")
                try:yield MagicMock()
                finally:events.append("dashboard_end")
            def ready(p,marker,deadline,observe):
                events.append("ready");observe(p);return 42
            probe.ready.side_effect=ready
            def close(p,marker,observe):
                observe(p)
                self.assertEqual(events.count("pressure_start"),events.count("pressure_end"))
                self.assertEqual(events.count("dashboard_start"),events.count("dashboard_end"))
                events.append("closed")
                p.poll.return_value=0
            probe.close_owned.side_effect=close
            def spawn(*args,**kwargs):
                p=MagicMock();p.poll.return_value=None;return p
            with patch.object(bench,"os",SimpleNamespace(name="nt",cpu_count=lambda:8)), \
                 patch.object(bench.sys,"argv",argv),patch.object(bench,"Probe",return_value=probe), \
                 patch.object(bench,"other_adobe_running",return_value=False), \
                 patch.object(bench,"running",return_value=False), \
                 patch.object(bench,"require_no_creative_apps"), \
                 patch.object(bench,"pressure",side_effect=controlled_pressure), \
                 patch.object(bench,"dashboard",side_effect=dashboard), \
                 patch.object(bench,"settle_existing_pressure",return_value=5.0), \
                 patch.object(bench.subprocess,"Popen",side_effect=spawn), \
                 patch.object(bench.time,"sleep"),patch("builtins.print"):
                bench.main()
            report=json.loads((output/"adobe-boost-report.json").read_text())
            self.assertEqual(report["status"],"pilot")
            self.assertEqual(events.count("closed"),3)
            self.assertTrue(all(r["closed_normally"] and r["pressure_released_before_close"] for r in report["rows"]))
            self.assertTrue(all(r["worker_priority_normal_before"] and r["worker_priority_normal_after"] for r in report["rows"]))
            self.assertLess(events.index("pressure_start",events.index("closed")+1),events.index("dashboard_start"))

    def test_pressure_settling_uses_same_bounded_window_and_normal_workers(self):
        for elapsed,after,ok in ((0,5,True),(4.5,5.25,True),(5.1,5.2,False),
                                 (2,5.76,False),(2,4.9,False)):
            clock=iter((elapsed,after))
            if ok:
                self.assertEqual(bench.settle_existing_pressure(0,lambda:next(clock),lambda _:None),after)
            else:
                with self.assertRaises(RuntimeError):
                    bench.settle_existing_pressure(0,lambda:next(clock),lambda _:None)
        w=MagicMock();w.poll.return_value=None
        probe=MagicMock();probe.priority.return_value=bench.NORMAL
        self.assertTrue(bench.normal_workers(probe,[w]))
        probe.priority.return_value=bench.ABOVE
        self.assertFalse(bench.normal_workers(probe,[w]))
        probe.priority.return_value=bench.NORMAL;w.poll.return_value=0
        self.assertFalse(bench.normal_workers(probe,[w]))

    def test_monitor_telemetry_is_bounded_and_does_not_export_text(self):
        raw=("Performance Dashboard · local session\r\n"
             "Live monitor: running | 10.1s observed | 2 active / 3 total leases (1 foreground) | 33 scans | 0 errors\r\n"
             "40 CPU samples, 33 busy, 10 render-guarded; 4 renderer checks; 1 late (>500 ms) samples\r\n"
             "Maximum sample gap 501 ms | Maximum scan time 22 ms — not a measured launch speedup.\r\n"
             "private path never export")
        parsed=bench.monitor_telemetry(raw)
        self.assertEqual(parsed["total_leases"],3)
        self.assertEqual(parsed["render_guarded_samples"],10)
        self.assertEqual(parsed["max_sample_gap_ms"],501)
        self.assertNotIn("private",str(parsed))
        for malformed in (raw.replace("2 active","7 active"),raw.replace("33 busy","99 busy"),
                          raw.replace("10 render-guarded","34 render-guarded"),
                          raw.replace("1 late","99999999999999999 late"),"Live Boost ON"):
            self.assertIsNone(bench.monitor_telemetry(malformed))

    def test_application_mode_is_explicit_and_limited(self):
        self.assertEqual(bench.app_readiness(Path("AfterFX.exe"),"application-window"),"after effects")
        self.assertEqual(bench.app_readiness(Path("Adobe Premiere Pro.exe"),"application-window"),"premiere pro")
        self.assertEqual(bench.app_readiness(Path("Photoshop.exe"),"photoshop-document"),"photoshop")
        for path,mode in [("AfterFX.exe","photoshop-document"),("Photoshop.exe","application-window"),("Other.exe","application-window")]:
            with self.assertRaises(ValueError):bench.app_readiness(Path(path),mode)
    def test_window_proxy_refuses_obvious_splash_and_dialog(self):
        self.assertTrue(bench.proxy_window_title("Adobe After Effects 2025","AE_CApplication","after effects"))
        self.assertFalse(bench.proxy_window_title("Adobe After Effects Splash","AE_CApplication","after effects"))
        self.assertFalse(bench.proxy_window_title("Adobe After Effects","SplashScreen","after effects"))
        self.assertFalse(bench.proxy_window_title("Adobe After Effects 2025","#32770","after effects"))

    def test_summary_requires_all_closed_exact_context_triples(self):
        rows=[dict(pair=i,mode=mode,workers=4,readiness_event="photoshop-document",
                   ready_ms=ms,closed_normally=True,prelaunch_system_cpu_pct=82)
              for i in range(2) for mode,ms in zip(bench.MODES,(1000,900,800))]
        report=bench.comparison_summary(rows,2)
        self.assertEqual(report[1]["median_paired_saving_pct"],20)
        self.assertEqual(report[1]["wins"],2)
        self.assertEqual(report[1]["net_saving_ms"],400)
        for replacement in [dict(closed_normally=False),dict(workers=0),
                            dict(ready_ms=float("nan")),dict(mode="off"),
                            dict(readiness_event="application-window"),
                            dict(worker_priority_normal_before=False),
                            dict(worker_priority_normal_after=None),
                            dict(pressure_settle_age_s=6)]:
            altered=[*rows[:-1],{**rows[-1],**replacement}]
            with self.assertRaises(ValueError):bench.comparison_summary(altered,2)
        with self.assertRaises(ValueError):bench.comparison_summary(rows[:-1],2)
        with self.assertRaises(ValueError):bench.comparison_summary(rows[:3],1)

    def test_summary_suppresses_unbalanced_or_missing_prelaunch_pressure(self):
        rows=[dict(pair=i,mode=mode,workers=4,readiness_event="photoshop-document",
                   ready_ms=ms,closed_normally=True,prelaunch_system_cpu_pct=load)
              for i in range(2) for mode,ms,load in zip(bench.MODES,(1000,900,800),(75,90,82))]
        self.assertTrue(bench.prelaunch_balance(rows)["comparable"])
        self.assertEqual(bench.prelaunch_balance(rows)["max_spread_pp"],15)
        self.assertEqual(bench.comparison_summary(rows,2)[1]["wins"],2)
        for invalid in [None,True,float("nan"),-1,101,59,91]:
            altered=[*rows[:-1],{**rows[-1],"prelaunch_system_cpu_pct":invalid}]
            self.assertFalse(bench.prelaunch_balance(altered)["comparable"])
            with self.assertRaises(ValueError):bench.comparison_summary(altered,2)
        self.assertFalse(bench.prelaunch_balance(rows[:-1])["comparable"])

    def test_proxy_close_rejects_already_exited_process(self):
        class Probe(bench.Probe):
            def __init__(self):pass
        class Target:
            def poll(self):return 0
        with self.assertRaises(RuntimeError):
            Probe().close_proxy(Target(),123,"after effects")

    def test_sparse_timeline_keeps_missing_and_bounded_samples(self):
        class Probe:
            def counters(self,_):return {"cpu_ms":10,"read_mib":2}
            def priority(self,_):return 32
            def memory(self,_):raise OSError("unavailable")
        timeline=bench.Timeline(10,interval=.25,limit=2)
        for stamp in (10,10.1,10.25,10.5,11):
            timeline.record(stamp,Probe(),None)
        self.assertEqual([r["ms"] for r in timeline.rows],[0,250])
        self.assertIsNone(timeline.rows[0]["private_mib"])
        self.assertEqual(timeline.rows[1]["priority"],32)

    @unittest.skipUnless(os.name=="nt","native Windows process observation")
    def test_native_timeline_exact_owned_process(self):
        target=subprocess.Popen([sys.executable,"-c","import time; time.sleep(2.0)"])
        time.sleep(.15)
        try:
            now=time.perf_counter()
            timeline=bench.Timeline(now)
            timeline.record(time.perf_counter(),bench.Probe(),target)
            row=timeline.rows[0]
            self.assertIsNotNone(row["process_counters"])
            self.assertGreaterEqual(row["process_counters"]["cpu_ms"],0)
            self.assertIsNotNone(row["priority"])
            self.assertGreater(row["working_set_mib"],0)
        finally:
            target.wait(timeout=10)
        self.assertEqual(target.returncode,0)

    def test_failed_readiness_diagnostic_has_no_private_titles(self):
        class Probe(bench.Probe):
            def __init__(self):pass
            def windows(self,pid):
                self.pid=pid
                return [(i,"Photoshop","LB_TEST.png - private path") for i in range(10)]
            def window_shape(self,hwnd):
                return dict(enabled=True,minimized=False,owned=False,tool=True,width=960,height=480)
            def responsive(self,hwnd):return False
        class Target:
            pid=42
            def poll(self):return None
        probe=Probe()
        result=probe.failure_snapshot(Target(),"lb_test",True)
        self.assertEqual(probe.pid,42)
        self.assertEqual(len(result["visible_windows"]),8)
        self.assertTrue(result["visible_windows"][0]["matches_expected"])
        self.assertTrue(result["visible_windows"][0]["tool"])
        self.assertNotIn("private",str(result))
        self.assertNotIn("Photoshop",str(result))
