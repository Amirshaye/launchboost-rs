import sys
import unittest
from pathlib import Path
sys.path.insert(0,str(Path(__file__).resolve().parents[1]/"tools"))
from benchmark_synthetic import paired_summary

class SyntheticSummary(unittest.TestCase):
    def test_tail_is_visible_even_with_positive_median(self):
        rows=[dict(workers=4,pair=i,enabled=mode,wall_ms=wall)
              for i,live in enumerate((80,80,80,500))
              for mode,wall in ((False,100),(True,live))]
        r=paired_summary(rows)[0]
        self.assertEqual(r["wins"],3)
        self.assertEqual(r["median_paired_saving_pct"],20)
        self.assertEqual(r["worst_paired_saving_pct"],-400)
        self.assertEqual(r["net_saving_ms"],-340)
        self.assertEqual(r["max_slowdown_ratio"],5)
    def test_incomplete_duplicate_and_invalid_rejected(self):
        row=dict(workers=0,pair=0,enabled=False,wall_ms=100)
        for rows in ([row],[row,row],[dict(row,wall_ms=float("nan"))],[dict(row,enabled=1)]):
            with self.assertRaises(ValueError):paired_summary(rows)
