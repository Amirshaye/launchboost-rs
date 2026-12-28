import sys
from unittest.mock import patch
import unittest
from pathlib import Path
sys.path.insert(0,str(Path(__file__).resolve().parents[1]/"tools"))
from benchmark_synthetic import paired_summary, balanced_order, local_preflight

class SyntheticSummary(unittest.TestCase):
    def test_local_preflight_excludes_only_own_dashboard(self):
        class Gui:pid=42
        with patch.dict("os.environ",{"GITHUB_ACTIONS":"false"}), patch("benchmark_synthetic.require_no_creative_apps") as preflight:
            local_preflight();preflight.assert_called_with(exclude_pid=None)
            local_preflight(Gui());preflight.assert_called_with(exclude_pid=42)
        with patch.dict("os.environ",{"GITHUB_ACTIONS":"true"}),patch("benchmark_synthetic.require_no_creative_apps") as preflight:
            local_preflight();preflight.assert_not_called()
    def test_counterbalanced_first_arm_preserves_all_pairs(self):
        for first in (False,True):
            order=balanced_order(8,4809,first)
            self.assertEqual(order[0],first)
            self.assertEqual(order.count(False),4)
            self.assertEqual(order.count(True),4)
        with self.assertRaises(ValueError):balanced_order(3,4809,False)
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
