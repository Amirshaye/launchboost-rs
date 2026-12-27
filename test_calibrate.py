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
