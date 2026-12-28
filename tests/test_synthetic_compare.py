import sys
import unittest
from pathlib import Path
sys.path.insert(0,str(Path(__file__).resolve().parents[1]/"tools"))
from benchmark_synthetic_compare import summary
class ThreeArmTest(unittest.TestCase):
    def test_comparison_preserves_candidate_regression(self):
        rows=[dict(workers=4,pair=i,mode=mode,wall_ms=wall)
              for i,values in enumerate(((100,80,60),(100,80,160)))
              for mode,wall in zip(("off","original","candidate"),values)]
        result=summary(rows,2)[2]
        self.assertEqual(result["baseline"],"original")
        self.assertEqual(result["test"],"candidate")
        self.assertEqual(result["wins"],1)
        self.assertEqual(result["worst_paired_saving_pct"],-100)
    def test_incomplete_or_duplicate_triple_refused(self):
        rows=[dict(workers=0,pair=0,mode=m,wall_ms=100) for m in ("off","original","candidate")]
        for invalid in (rows[:-1],rows+[rows[0]],rows+[dict(rows[0],pair=1)]):
            with self.assertRaises(ValueError):summary(invalid,1)
