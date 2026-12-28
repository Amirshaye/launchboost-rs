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
                            dict(readiness_event="application-window")]:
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
