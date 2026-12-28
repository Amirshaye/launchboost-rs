import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
sys.path.insert(0,str(Path(__file__).resolve().parents[1]/"tools"))
from benchmark_adobe_wpr import Session,recording_state

def completed(text="",code=0):
    return subprocess.CompletedProcess([],code,text,"")

class WprTest(unittest.TestCase):
    def test_status_is_fail_closed(self):
        self.assertEqual(recording_state(completed("There are no trace profiles running.",1)),"idle")
        self.assertEqual(recording_state(completed("WPR recording is in progress...\nLogging mode : Memory")),"memory")
        self.assertEqual(recording_state(completed("WPR recording is in progress...\nLogging mode : File")),"active")
        for text in ("","Access denied","WPR recording is in progress...\nThere are no trace profiles running."):
            self.assertEqual(recording_state(completed(text)),"unknown")
    def run_mock(self,folder,active=False,stop_fail=False):
        calls=[]
        state={"owned":False}
        def runner(cmd,**kwargs):
            calls.append(cmd)
            mode=cmd[1];named="-instancename" in cmd
            if mode=="-profiles":return completed("GeneralProfile   First level triage")
            if mode=="-status":
                return completed("WPR recording is in progress...\nLogging mode : Memory") if ((active and not named) or (named and state["owned"])) else completed("There are no trace profiles running.",1)
            assert named and cmd[-2]=="-instancename"
            if mode=="-start":state["owned"]=True;return completed()
            if mode=="-marker":return completed()
            if mode=="-stop":
                if stop_fail:return completed("Unable to save",1)
                state["owned"]=False;Path(cmd[2]).write_bytes(b"synthetic fixture only");return completed()
            if mode=="-cancel":state["owned"]=False;return completed()
            raise AssertionError(mode)
        return Session("wpr.exe",folder,runner),calls
    def test_no_mutating_action_when_default_active(self):
        with tempfile.TemporaryDirectory() as d:
            session,calls=self.run_mock(Path(d),active=True)
            with self.assertRaises(RuntimeError):session.start()
            self.assertEqual([x[1] for x in calls],["-profiles","-status"])
            self.assertFalse(session.owned)
    def test_named_memory_trace_and_marker_stop_only(self):
        with tempfile.TemporaryDirectory() as d:
            session,calls=self.run_mock(Path(d))
            session.start();session.marker("LaunchBoost_Request");session.marker("LaunchBoost_Ready")
            self.assertTrue(session.finish());self.assertFalse(session.owned)
            for cmd in calls:
                if cmd[1] in ("-start","-marker","-stop","-cancel"):
                    self.assertEqual(cmd[-2:],["-instancename",session.name])
                    self.assertNotIn("-filemode",cmd)
                    self.assertNotIn("-flush",cmd)
    def test_failed_stop_cancels_only_confirmed_owned_trace(self):
        with tempfile.TemporaryDirectory() as d:
            session,calls=self.run_mock(Path(d),stop_fail=True)
            session.start()
            with self.assertRaises(RuntimeError):session.finish()
            self.assertFalse(session.owned)
            self.assertIn(["wpr.exe","-cancel","-instancename",session.name],calls)

    def test_existing_trace_file_preserved_and_named_session_cancelled(self):
        with tempfile.TemporaryDirectory() as d:
            session,calls=self.run_mock(Path(d))
            session.start();session.trace.write_bytes(b"existing")
            with self.assertRaises(RuntimeError):session.finish()
            self.assertEqual(session.trace.read_bytes(),b"existing")
            self.assertFalse(session.owned)
            self.assertIn(["wpr.exe","-cancel","-instancename",session.name],calls)

    def test_uncertain_start_never_cancels_unknown_recording(self):
        with tempfile.TemporaryDirectory() as d:
            calls=[]
            def runner(cmd,**kwargs):
                calls.append(cmd)
                if cmd[1]=="-profiles":return completed("GeneralProfile   First level triage")
                if cmd[1]=="-status":
                    if len(calls)>3:return completed("Access denied",1)
                    return completed("There are no trace profiles running.",1)
                if cmd[1]=="-start":raise subprocess.TimeoutExpired(cmd,30)
                raise AssertionError("Unexpected mutating action")
            session=Session("wpr.exe",Path(d),runner)
            with self.assertRaises(subprocess.TimeoutExpired):session.start()
            self.assertTrue(session.uncertain)
            self.assertFalse(session.owned)
            self.assertFalse(session.finish())
            self.assertNotIn("-cancel",[cmd[1] for cmd in calls])
