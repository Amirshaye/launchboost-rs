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

    def test_failed_and_cancelled_runs_have_no_policy(self):
        for stop,expected,code in ((False,"failed",1),(True,"cancelled",0)):
            with self.subTest(stop=stop), tempfile.TemporaryDirectory() as tmp:
                output=pathlib.Path(tmp)/"cal"
                argv=["calibrate.py","--tool",sys.executable,"--exe",sys.executable,
                      "--output",str(output),"--mode","manual" if stop else "exit"]
                with patch.object(sys,"argv",argv), patch("builtins.input",side_effect=["RUN","q"] if stop else ["RUN"]), patch.object(calibrate,"run_tool",side_effect=calibrate.CalibrationFailed("trial failed")), contextlib.redirect_stdout(io.StringIO()),contextlib.redirect_stderr(io.StringIO()):
                    self.assertEqual(calibrate.main(),code)
                data=json.loads((output/"calibration.json").read_text())
                self.assertEqual(data["status"],expected)
                self.assertEqual(data["pairs_completed"],0)
                self.assertFalse(data["policy_generated"])
                self.assertFalse((output/"launch.policy").exists())

if __name__ == "__main__":
    unittest.main()
