import sys
import unittest
from pathlib import Path
sys.path.insert(0,str(Path(__file__).resolve().parents[1]/"tools"))
from benchmark_smart_cache_adobe import preparation
class PreparationTest(unittest.TestCase):
    def test_explicit_success_and_sanitized_counters(self):
        row=dict(stop="Budget",files=3,bytes_read=512,effective_budget_bytes=1024,elapsed_ms=2,private_path="secret")
        self.assertNotIn("private_path",preparation(row))
    def test_invalid_or_unapplied_warming_cannot_be_a_trial(self):
        row=dict(stop="Complete",files=3,bytes_read=512,effective_budget_bytes=1024,elapsed_ms=2)
        for changed in (dict(stop="Busy"),dict(bytes_read=0),dict(files=True),dict(elapsed_ms=float("nan")),dict(bytes_read=2048)):
            with self.assertRaises(ValueError):preparation(dict(row,**changed))
