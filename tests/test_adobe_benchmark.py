import importlib.util
from pathlib import Path
import tempfile
import unittest

spec=importlib.util.spec_from_file_location("adobe",Path(__file__).resolve().parents[1]/"tools"/"benchmark_adobe.py")
adobe=importlib.util.module_from_spec(spec); spec.loader.exec_module(adobe)

class AdobeBenchmark(unittest.TestCase):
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
            def __init__(self):self.shape=dict(enabled=True,minimized=False,owned=False,tool=False,width=1000,height=800)
            def windows(self,_):return [(7,"Photoshop","LB_TEST.png")]
            def window_shape(self,_):return self.shape
            def responsive(self,_):return True
        class Target:pid=42
        probe=Probe()
        self.assertEqual(probe.document_ready_window(Target(),"lb_test"),7)
        for key,value in [("enabled",False),("minimized",True),("owned",True),("tool",True),("width",319),("height",None)]:
            old=probe.shape[key];probe.shape[key]=value
            self.assertIsNone(probe.document_ready_window(Target(),"lb_test"))
            probe.shape[key]=old
