import contextlib
import io
import json
import pathlib
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

import calibrate


class CalibrationTests(unittest.TestCase):
    def test_rejects_empty_partial_and_mismatched_preparation(self):
        valid=dict(warm_enabled=True, warm_applied=True, adaptive=False, warm_bytes=12,
                   budget_bytes=16, warm_errors=0, warm_files=1)
        calibrate.validate_preparation(valid, True)
        for field,value in (("warm_bytes",0),("warm_bytes",17),("warm_errors",1),
                            ("warm_files",0),("warm_enabled",False),("warm_applied",False),
                            ("adaptive",True),("warm_resource_stop",True),("warm_bytes",True),("budget_bytes",None)):
            with self.subTest(field=field,value=value), self.assertRaises(calibrate.CalibrationFailed):
                calibrate.validate_preparation({**valid,field:value}, True)
        with self.assertRaises(calibrate.CalibrationFailed):
            calibrate.validate_preparation(valid, False)

    def test_existing_target_refusal_is_specific_without_echo(self):
        result=subprocess.CompletedProcess(["secret"],2,"","Launch measurement refused: target already running. private")
        with patch.object(calibrate.subprocess,"run",return_value=result):
            with self.assertRaisesRegex(calibrate.CalibrationFailed,"^Target already running. Close it normally and retry.$"):
                calibrate.run_tool(["secret"],1)

    def test_failure_does_not_echo_sensitive_arguments(self):
        result=subprocess.CompletedProcess(["secret"],1,'{"status":"timeout"}',"secret")
        with patch.object(calibrate.subprocess,"run",return_value=result):
            with self.assertRaisesRegex(calibrate.CalibrationFailed,"^Launcher trial failed: timeout$"):
                calibrate.run_tool(["secret"],1)

    def test_malformed_output_is_rejected(self):
        for stdout in ("not-json", "[]", "null"):
            with self.subTest(stdout=stdout), patch.object(calibrate.subprocess,"run",return_value=subprocess.CompletedProcess([],0,stdout,"")):
                with self.assertRaises(calibrate.CalibrationFailed):
                    calibrate.run_tool([],1)

    def test_cancelled_input(self):
        with patch("builtins.input",side_effect=EOFError):
            with self.assertRaises(calibrate.CalibrationStopped):
                calibrate.read_confirmation("prompt")

    def test_prelaunch_cpu_counter_math_and_delayed_samples(self):
        for before,after,expected in (
            ((10,20),(60,120),50.0),
            ((10,20),(110,120),0.0),
            ((10,20),(10,120),100.0),
            ((10,20),(9,120),None),
            ((10,20),(111,120),None),
            ((10,20),(10,20),None),
        ):
            self.assertEqual(calibrate.cpu_percentage(before,after),expected)
        for end,expected in ((.75,50.0),(1.6,None),(.2,None)):
            read=iter([(0,0),(50,100)])
            clock=iter([0,end])
            self.assertEqual(calibrate.observed_cpu(lambda:next(read),lambda _:None,lambda:next(clock)),expected)

    def test_unbalanced_windows_cli_pair_does_not_generate_policy(self):
        for loads,expected_pairs,expected_launches in (([None],0,0),([30.0,45.0,10.0,80.0],1,3)):
            with self.subTest(loads=loads),tempfile.TemporaryDirectory() as tmp:
                output=pathlib.Path(tmp)/"cal"
                argv=["calibrate.py","--tool",sys.executable,"--exe",sys.executable,"--output",str(output),"--mode","exit"]
                def launch(command,timeout):
                    self.assertNotIn("--train",command)
                    warm="--warm" in command
                    return dict(status="exited_ok",launch_ms=81 if warm else 100,total_ms=91 if warm else 100,
                        warm_enabled=warm,warm_applied=warm,adaptive=False,warm_bytes=12 if warm else 0,
                        budget_bytes=16 if warm else 0,warm_errors=0,warm_files=1 if warm else 0)
                with patch.object(sys,"argv",argv),patch("builtins.input",return_value="RUN"),patch.object(calibrate,"configuration_identity",return_value="0123456789abcdef"),patch.object(calibrate,"requires_prelaunch_gate",return_value=True),patch.object(calibrate,"windows_prelaunch_cpu",side_effect=loads),patch.object(calibrate,"run_tool",side_effect=launch) as run,contextlib.redirect_stdout(io.StringIO()),contextlib.redirect_stderr(io.StringIO()):
                    self.assertEqual(calibrate.main(),1)
                self.assertEqual(run.call_count,expected_launches)
                report=json.loads((output/"calibration.json").read_text())
                self.assertEqual(report["status"],"failed")
                self.assertEqual(report["pairs_completed"],expected_pairs)
                self.assertEqual(report["prelaunch_cpu_gate"],"observed_750ms")
                self.assertEqual(len(report["prelaunch_cpu_observations"]),len(loads))
                self.assertFalse(report["policy_generated"])
                self.assertFalse((output/"launch.policy").exists())

    def test_balanced_windows_cli_allows_only_complete_policy(self):
        with tempfile.TemporaryDirectory() as tmp:
            output=pathlib.Path(tmp)/"cal"
            argv=["calibrate.py","--tool",sys.executable,"--exe",sys.executable,"--output",str(output),"--mode","exit"]
            def launch(command,timeout):
                if "--train" in command:
                    path=pathlib.Path(command[command.index("--policy")+1])
                    path.write_text("launchboost-policy-v1\n0123456789abcdef\n1700000000\n0\n")
                    return dict(enabled=False)
                warm="--warm" in command
                return dict(status="exited_ok",launch_ms=81 if warm else 100,total_ms=91 if warm else 100,
                    warm_enabled=warm,warm_applied=warm,adaptive=False,warm_bytes=12 if warm else 0,
                    budget_bytes=16 if warm else 0,warm_errors=0,warm_files=1 if warm else 0)
            with patch.object(sys,"argv",argv),patch("builtins.input",return_value="RUN"),patch.object(calibrate,"configuration_identity",return_value="0123456789abcdef"),patch.object(calibrate,"requires_prelaunch_gate",return_value=True),patch.object(calibrate,"windows_prelaunch_cpu",side_effect=[25.0,40.0]*8),patch.object(calibrate,"run_tool",side_effect=launch) as run,contextlib.redirect_stdout(io.StringIO()),contextlib.redirect_stderr(io.StringIO()):
                self.assertEqual(calibrate.main(),0)
            self.assertEqual(run.call_count,17)
            report=json.loads((output/"calibration.json").read_text())
            self.assertEqual(report["status"],"complete")
            self.assertEqual(report["pairs_completed"],8)
            self.assertEqual(len(report["prelaunch_cpu_observations"]),16)
            self.assertTrue(report["policy_generated"])
            self.assertFalse(report["decision"]["enabled"])
            self.assertTrue((output/"launch.policy").exists())

    def test_configuration_identity_change_prevents_training_even_after_completed_pairs(self):
        same="0123456789abcdef";changed="1123456789abcdef"
        for break_at,expected_launches,expected_pairs in ((1,0,0),(2,1,0),(5,2,1),(33,16,8),(34,16,8)):
            with self.subTest(break_at=break_at),tempfile.TemporaryDirectory() as tmp:
                output=pathlib.Path(tmp)/"cal"; launches=[]
                argv=["calibrate.py","--tool",sys.executable,"--exe",sys.executable,"--output",str(output),"--mode","exit"]
                def run(command,timeout):
                    if "--train" in command:
                        path=pathlib.Path(command[command.index("--policy")+1])
                        path.write_text(f"launchboost-policy-v1\n{same}\n1700000000\n1\n")
                        return dict(enabled=True)
                    warm="--warm" in command;launches.append(warm)
                    return dict(status="exited_ok",launch_ms=81 if warm else 100,total_ms=91 if warm else 100,
                        warm_enabled=warm,warm_applied=warm,adaptive=False,warm_bytes=12 if warm else 0,
                        budget_bytes=16 if warm else 0,warm_errors=0,warm_files=1 if warm else 0)
                identities=[same]*break_at+[changed]
                with patch.object(sys,"argv",argv),patch("builtins.input",return_value="RUN"),patch.object(calibrate,"configuration_identity",side_effect=identities),patch.object(calibrate,"requires_prelaunch_gate",return_value=False),patch.object(calibrate,"run_tool",side_effect=run),contextlib.redirect_stdout(io.StringIO()),contextlib.redirect_stderr(io.StringIO()):
                    self.assertEqual(calibrate.main(),1)
                self.assertEqual(len(launches),expected_launches)
                report=json.loads((output/"calibration.json").read_text())
                self.assertEqual(report["pairs_completed"],expected_pairs)
                self.assertFalse(report["policy_generated"])
                self.assertFalse((output/"launch.policy").exists())

    def test_readonly_fingerprint_validation_and_exact_policy_publication(self):
        ident="0123456789abcdef"
        for invalid in (None,True,"abc","0123456789ABCDEF","0123456789abcdef0"):
            with patch.object(calibrate,"run_tool",return_value={"fingerprint":invalid}):
                with self.assertRaises(calibrate.CalibrationFailed):
                    calibrate.configuration_identity("tool",["--mode","exit"],[],["--","app"])
        with patch.object(calibrate,"run_tool",return_value={"fingerprint":ident}) as run:
            self.assertEqual(calibrate.configuration_identity("tool",["--mode","exit"],[],["--","app"]),ident)
            self.assertEqual(run.call_args.args[0],["tool","--fingerprint","--mode","exit","--","app"])
        with tempfile.TemporaryDirectory() as tmp:
            root=pathlib.Path(tmp);pending=root/"pending";final=root/"final"
            for body in ("launchboost-policy-v1\n1123456789abcdef\n1700000000\n1\n",
                         f"launchboost-policy-v1\n{ident}\n1700000000\n0\n"):
                pending.write_text(body)
                with self.assertRaises(calibrate.CalibrationFailed):
                    calibrate.publish_verified_policy(pending,final,ident,{"enabled":True})
                self.assertFalse(final.exists())
            pending.write_text(f"launchboost-policy-v1\n{ident}\n1700000000\n1\n")
            final.write_text("existing")
            with self.assertRaises(FileExistsError):
                calibrate.publish_verified_policy(pending,final,ident,{"enabled":True})
            self.assertEqual(final.read_text(),"existing")
            final.unlink()
            calibrate.publish_verified_policy(pending,final,ident,{"enabled":True})
            self.assertEqual(final.read_text().splitlines()[1],ident)
            self.assertFalse(pending.exists())

    def test_failed_and_cancelled_runs_have_no_policy(self):
        for stop,expected,code in ((False,"failed",1),(True,"cancelled",0)):
            with self.subTest(stop=stop), tempfile.TemporaryDirectory() as tmp:
                output=pathlib.Path(tmp)/"cal"
                argv=["calibrate.py","--tool",sys.executable,"--exe",sys.executable,
                      "--output",str(output),"--mode","manual" if stop else "exit"]
                with patch.object(sys,"argv",argv), patch("builtins.input",side_effect=["RUN","q"] if stop else ["RUN"]), patch.object(calibrate,"configuration_identity",return_value="0123456789abcdef"),patch.object(calibrate,"requires_prelaunch_gate",return_value=False), patch.object(calibrate,"run_tool",side_effect=calibrate.CalibrationFailed("trial failed")), contextlib.redirect_stdout(io.StringIO()),contextlib.redirect_stderr(io.StringIO()):
                    self.assertEqual(calibrate.main(),code)
                data=json.loads((output/"calibration.json").read_text())
                self.assertEqual(data["status"],expected)
                self.assertEqual(data["pairs_completed"],0)
                self.assertFalse(data["policy_generated"])
                self.assertFalse((output/"launch.policy").exists())

if __name__ == "__main__":
    unittest.main()
