import unittest
from benchmark import paired_order_summary

class PairedReportTests(unittest.TestCase):
    def test_order_effect_is_not_pooled_away(self):
        rows=[
            {"pair":0,"variant":"baseline","total_ms":100},
            {"pair":0,"variant":"warm","total_ms":80},
            {"pair":1,"variant":"warm","total_ms":120},
            {"pair":1,"variant":"baseline","total_ms":100},
        ]
        r=paired_order_summary(rows)
        self.assertEqual(r["all_pairs"]["pairs"],2)
        self.assertEqual(r["all_pairs"]["wins"],1)
        self.assertEqual(r["all_pairs"]["net_saving_ms"],0)
        self.assertEqual(r["by_order"]["warm_first"]["net_saving_ms"],-20)
        self.assertEqual(r["all_pairs"]["median_saving_pct"],0)
        self.assertEqual(r["by_order"]["baseline_first"]["median_saving_pct"],20)
        self.assertEqual(r["by_order"]["warm_first"]["median_saving_pct"],-20)

    def test_incomplete_or_duplicate_pair_rejected(self):
        row={"pair":0,"variant":"baseline","total_ms":100}
        for rows in ([row],[row,row]):
            with self.assertRaises(ValueError):paired_order_summary(rows)

    def test_invalid_timing_rejected(self):
        for v in [0,float("nan"),float("inf"),True]:
            rows=[{"pair":0,"variant":"baseline","total_ms":v},{"pair":0,"variant":"warm","total_ms":10}]
            with self.assertRaises(ValueError):paired_order_summary(rows)

    def test_single_order_is_not_fake_zero(self):
        r=paired_order_summary([{"pair":0,"variant":"baseline","total_ms":100},{"pair":0,"variant":"warm","total_ms":80}])
        self.assertEqual(r["by_order"]["warm_first"]["pairs"],0)
        self.assertIsNone(r["by_order"]["warm_first"]["median_saving_pct"])

if __name__=="__main__":unittest.main()


def load_tests(loader, tests, pattern):
    from pathlib import Path
    tests.addTests(loader.discover(str(Path(__file__).resolve().parent / "tests"), pattern="test_*.py"))
    return tests
