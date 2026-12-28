import importlib.util
from pathlib import Path
import tempfile
import os
import sys
import unittest
from unittest.mock import patch

spec=importlib.util.spec_from_file_location("adobe",Path(__file__).resolve().parents[1]/"tools"/"benchmark_adobe.py")
adobe=importlib.util.module_from_spec(spec); spec.loader.exec_module(adobe)

class AdobeBenchmark(unittest.TestCase):
    def test_standby_idle_guard_refuses_request_after_input(self):
        import json
        from types import SimpleNamespace
        from unittest.mock import MagicMock
        for interrupted_at in (1,3,4,6):
            with self.subTest(interrupted_at=interrupted_at), tempfile.TemporaryDirectory() as tmp:
                root=Path(tmp);exe=root/"Photoshop.exe";exe.write_bytes(b"fixture")
                output=root/"result"
                win=MagicMock()
                reads=0
                def input_sample():
                    nonlocal reads
                    reads+=1
                    return (100000,99000) if reads>=interrupted_at else (100000,20000)
                win.input_sample.side_effect=input_sample
                win.counters.return_value=dict(cpu_ms=1,read_mib=0)
                win.memory.return_value=(10,20)
                child=MagicMock();child.pid=42;child.poll.return_value=None
                def ready(p,marker,deadline,observe):
                    observe(p);return 1
                win.ready.side_effect=ready
                # Force standby first only so the sixth guard is directly
                # before its second invocation. No actual process is started.
                with patch.object(adobe,"os",SimpleNamespace(name="nt")), \
                     patch.object(sys,"argv",["test","--exe",str(exe),"--output",str(output),
                                     "--pairs","2","--require-idle","60"]), \
                     patch.object(adobe,"Windows",return_value=win), \
                     patch.object(adobe,"other_adobe_running",return_value=False), \
                     patch.object(adobe,"running",return_value=False), \
                     patch.object(adobe,"require_no_creative_apps"), \
                     patch.object(adobe.random.Random,"shuffle"), \
                     patch.object(adobe.subprocess,"NORMAL_PRIORITY_CLASS",32,create=True), \
                     patch.object(adobe.subprocess,"Popen",return_value=child) as spawn, patch("sys.stderr"):
                    with self.assertRaises(SystemExit if interrupted_at==1 else adobe.InputInterrupted):
                        adobe.main()
                self.assertEqual(spawn.call_count,int(interrupted_at>=4))
                win.close_owned.assert_not_called()
                if interrupted_at==1:self.assertFalse(output.exists())
                else:
                    report=json.loads((output/"adobe-standby-report.json").read_text())
                    self.assertEqual(report["status"],"incomplete")
                    self.assertNotIn("summary",report)

    def test_failed_second_invocation_preserves_only_diagnostic(self):
        import json
        from types import SimpleNamespace
        from unittest.mock import MagicMock
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp);exe=root/"Photoshop.exe";exe.write_bytes(b"fixture")
            output=root/"result"
            win=MagicMock()
            win.counters.return_value=dict(cpu_ms=1,read_mib=0)
            win.memory.return_value=(10,20)
            child=MagicMock();child.pid=42;child.poll.return_value=None
            request=MagicMock();request.pid=43;request.poll.return_value=1
            with patch.object(adobe,"os",SimpleNamespace(name="nt")), \
                 patch.object(sys,"argv",["test","--exe",str(exe),"--output",str(output),"--pairs","2"]), \
                 patch.object(adobe,"Windows",return_value=win), \
                 patch.object(adobe,"other_adobe_running",return_value=False), \
                 patch.object(adobe,"running",return_value=False), \
                 patch.object(adobe,"require_no_creative_apps"), \
                 patch.object(adobe.random.Random,"shuffle"), \
                 patch.object(adobe.subprocess,"NORMAL_PRIORITY_CLASS",32,create=True), \
                 patch.object(adobe.subprocess,"Popen",side_effect=[child,request]):
                with self.assertRaisesRegex(RuntimeError,"did not exit successfully"):
                    adobe.main()
            report=json.loads((output/"adobe-standby-report.json").read_text())
            self.assertEqual(report["status"],"incomplete")
            self.assertEqual(report["rows"],[])
            self.assertNotIn("summary",report)
            d=report["standby_reuse_diagnostics"][0]
            self.assertEqual(d["request_exit_code"],1)
            self.assertTrue(d["original_document_observed"])
            self.assertEqual(d["status"],"ordinary_invocation_not_successful")
            win.close_owned.assert_not_called()

    def test_prepared_click_is_not_all_in(self):
        rows=[dict(pair=0,mode="normal",ready_ms=10000,prepare_ms=0,private_mib=0,working_set_mib=0),
              dict(pair=0,mode="standby",ready_ms=1000,prepare_ms=10000,private_mib=2000,working_set_mib=1000)]
        result=adobe.summary(rows)
        self.assertEqual(result["paired_median_pct"],90)
        self.assertAlmostEqual(result["total_delta_pct"],-10)
    def test_standby_summary_rejects_duplicate_and_invalid_rows(self):
        normal=dict(pair=0,mode="normal",ready_ms=1000,prepare_ms=0)
        standby=dict(pair=0,mode="standby",ready_ms=100,prepare_ms=1000,private_mib=1024,working_set_mib=512)
        r=adobe.summary([normal,standby])
        self.assertEqual(r["net_all_in_saving_ms"],-100)
        self.assertEqual(r["standby_max_observed_private_mib"],1024)
        for rows in ([normal,standby,normal,standby],[normal,dict(standby,prepare_ms=0)],[dict(normal,ready_ms=float("nan")),standby]):
            with self.assertRaises(ValueError):adobe.summary(rows)
    def test_close_rejects_already_exited_process(self):
        class Probe(adobe.Windows):
            def __init__(self):pass
        class Target:
            def poll(self):return 0
        with self.assertRaises(RuntimeError):Probe().close_owned(Target(),"synthetic")

    def test_close_waits_for_stable_exact_window_and_rechecks_input(self):
        from unittest.mock import MagicMock
        class Target:
            pid=42
            def poll(self):return None
            def wait(self,timeout):return 0
        class Probe(adobe.Windows):
            def __init__(self):
                self.u=MagicMock()
                def owner(hwnd,pid):pid._obj.value=42;return 1
                self.u.GetWindowThreadProcessId.side_effect=owner
                self.u.PostMessageW.return_value=1
                self.calls=0
            def document_ready_window(self,*args):
                self.calls+=1
                return None if self.calls<4 else 7
        probe=Probe()
        probe.close_owned(Target(),"synthetic",lambda _:None)
        self.assertGreaterEqual(probe.calls,4)
        probe.u.PostMessageW.assert_called_once_with(7,0x10,0,0)
        interrupted=Probe()
        def stop_after_confirmation(_):
            if interrupted.u.GetWindowThreadProcessId.called:
                raise adobe.InputInterrupted("active")
        with self.assertRaises(adobe.InputInterrupted):
            interrupted.close_owned(Target(),"synthetic",stop_after_confirmation)
        interrupted.u.PostMessageW.assert_not_called()

    def test_close_rejects_nonzero_exit_status(self):
        class User32:
            def GetWindowThreadProcessId(self,hwnd,owner):
                owner._obj.value=42
                return 1
            def PostMessageW(self,*args):return 1
        class Probe(adobe.Windows):
            def __init__(self):self.u=User32()
            def document_ready_window(self,*args):return 7
        class Target:
            pid=42
            def poll(self):return None
            def wait(self,timeout):return 5
        with self.assertRaises(RuntimeError):Probe().close_owned(Target(),"synthetic")

    @unittest.skipUnless(os.name=="nt","native multi-name process snapshot")
    def test_native_snapshot_matches_expected_image_names(self):
        self.assertTrue(adobe.running_any((Path(sys.executable), "lb_nonexistent_684f.exe")))
        self.assertFalse(adobe.running_any(("lb_nonexistent_684f.exe","lb_nonexistent_eacb.exe")))

    def test_launch_preflight_requires_all_creative_apps_closed(self):
        with patch.object(adobe,"running_any",return_value=False) as scan:
            adobe.require_no_creative_apps()
            self.assertIn("launchboost-gui.exe",scan.call_args.args[0])
            for name in ("adobe media encoder.exe","aerender.exe","aerendercore.exe","ffmpeg.exe","handbrakecli.exe","lightroom.exe","blender.exe","resolve.exe"):
                self.assertIn(name,scan.call_args.args[0])
            adobe.require_no_creative_apps(exclude_pid=42)
            self.assertEqual(scan.call_args.kwargs["exclude_pid"],42)
            self.assertIn("launchboost-gui.exe",scan.call_args.args[0])
        with patch.object(adobe,"running_any",return_value=True):
            with self.assertRaises(RuntimeError):adobe.require_no_creative_apps()

    def test_standby_complete_count_and_explicit_close(self):
        rows=[dict(pair=0,mode="normal",ready_ms=1000,prepare_ms=0,closed_normally=True),
              dict(pair=0,mode="standby",ready_ms=100,prepare_ms=1000,closed_normally=True)]
        self.assertEqual(adobe.summary(rows,1)["pairs"],1)
        with self.assertRaises(ValueError):adobe.summary(rows,2)
        rows[1]["closed_normally"]=False
        with self.assertRaises(ValueError):adobe.summary(rows,1)

    def test_incomplete_pairs_refused(self):
        with self.assertRaises(ValueError):
            adobe.summary([dict(pair=0,mode="normal",ready_ms=100)])
    def test_sparse_readiness_sample_resets(self):
        state,ready=adobe.readiness_sample(None,23,0)
        self.assertFalse(ready)
        state,ready=adobe.readiness_sample(state,23,1)
        self.assertFalse(ready)
        state,ready=adobe.readiness_sample(state,23,1.1)
        self.assertFalse(ready)
        state,ready=adobe.readiness_sample(state,23,1.21)
        self.assertTrue(ready)
        state,ready=adobe.readiness_sample(state,None,1.22)
        self.assertEqual((state,ready),(None,False))
    def test_document_window_must_be_unique(self):
        rows=[(11,"Photoshop","LB_TEST.png"),(12,"Different","LB_TEST.png")]
        self.assertEqual(adobe.unique_document_window(rows,"lb_test"),11)
        self.assertIsNone(adobe.unique_document_window(rows+[(13,"Photoshop","LB_TEST copy")],"lb_test"))
        self.assertIsNone(adobe.unique_document_window(rows,"unrelated"))
    def test_synthetic_png(self):
        with tempfile.TemporaryDirectory() as d:
            p=Path(d)/"test.png"
            adobe.png(p,(1,2,3))
            self.assertTrue(p.read_bytes().startswith(b"\x89PNG\r\n\x1a\n"))

    def test_document_gate_refuses_noninteractive_match(self):
        class Probe(adobe.Windows):
            def __init__(self):
                self.shape=dict(enabled=True,minimized=False,owned=False,tool=False,width=1000,height=800)
                self.u=type("User32",(),{"IsWindowVisible":lambda self,hwnd:True})()
                self.thread=9
            def windows(self,_):return [(7,"Photoshop","LB_TEST.png")]
            def window_shape(self,_):return self.shape
            def window_thread(self,hwnd,pid):return self.thread
            def responsive(self,_):return True
        class Target:pid=42
        probe=Probe()
        self.assertEqual(probe.document_ready_window(Target(),"lb_test"),7)
        for key,value in [("enabled",False),("minimized",True),("owned",True),("tool",True),("width",319),("height",None)]:
            old=probe.shape[key];probe.shape[key]=value
            self.assertIsNone(probe.document_ready_window(Target(),"lb_test"))
            probe.shape[key]=old


    def test_owner_change_during_message_is_not_ready(self):
        class Probe(adobe.Windows):
            def __init__(self):
                self.thread=9
                self.u=type("User32",(),{"IsWindowVisible":lambda self,hwnd:True})()
            def window_thread(self,hwnd,pid):return self.thread
            def window_shape(self,_):return dict(enabled=True,minimized=False,owned=False,tool=False,width=1000,height=800)
            def responsive(self,_):
                self.thread=10
                return True
        self.assertFalse(Probe().eligible_responsive(7,42))

    def test_deadline_and_child_liveness_checked_after_probe(self):
        class Probe(adobe.Windows):
            def __init__(self):pass
        class Target:
            returncode=None
            def poll(self):return self.returncode
        for outcome in ("valid","deadline","exit"):
            clock=[0.0]
            target=Target()
            def sample():
                clock[0]+=.09
                if outcome=="exit" and clock[0]>.2:target.returncode=0
                return 7
            def sleep(seconds):clock[0]+=seconds
            with patch.object(adobe.time,"monotonic",side_effect=lambda:clock[0]),patch.object(adobe.time,"sleep",side_effect=sleep):
                if outcome=="deadline":
                    with self.assertRaises(TimeoutError):Probe().wait_stable_window(target,.30,sample)
                elif outcome=="exit":
                    with self.assertRaises(RuntimeError):Probe().wait_stable_window(target,1,sample)
                else:self.assertEqual(Probe().wait_stable_window(target,1,sample),7)
