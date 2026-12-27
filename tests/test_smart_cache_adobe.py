import sys
import tempfile
import unittest
from pathlib import Path
sys.path.insert(0,str(Path(__file__).resolve().parents[1]/"tools"))
from benchmark_smart_cache_adobe import preparation,bounded_profile_hash
class PreparationTest(unittest.TestCase):
    def test_explicit_success_and_sanitized_counters(self):
        row=dict(stop="Budget",files=3,bytes_read=512,effective_budget_bytes=1024,elapsed_ms=2,strategy="sequential",private_path="secret")
        self.assertNotIn("private_path",preparation(row))
    def test_invalid_or_unapplied_warming_cannot_be_a_trial(self):
        row=dict(stop="Complete",files=3,bytes_read=512,effective_budget_bytes=1024,elapsed_ms=2,strategy="sequential")
        for changed in (dict(stop="Busy"),dict(bytes_read=0),dict(files=True),dict(elapsed_ms=float("nan")),dict(bytes_read=2048)):
            with self.assertRaises(ValueError):preparation(dict(row,**changed))

    def test_strategy_must_match_requested_arm(self):
        row=dict(stop="Complete",files=3,bytes_read=512,effective_budget_bytes=1024,elapsed_ms=2,strategy="coverage")
        with self.assertRaises(ValueError):preparation(row)
        self.assertEqual(preparation(row,"coverage")["strategy"],"coverage")

    def test_profile_hash_does_not_read_unbounded_file(self):
        with tempfile.TemporaryDirectory() as d:
            p=Path(d)/"profile.lb-cache";p.write_bytes(b"small")
            self.assertEqual(len(bounded_profile_hash(p)),64)
            p.write_bytes(b"x"*65537)
            with self.assertRaises(ValueError):bounded_profile_hash(p)
