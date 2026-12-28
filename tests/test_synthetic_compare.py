import sys
import unittest
from pathlib import Path
sys.path.insert(0,str(Path(__file__).resolve().parents[1]/"tools"))
from benchmark_synthetic_compare import summary,overhead_summary,pressure_worker_lifetime
class ThreeArmTest(unittest.TestCase):
    def test_pressure_lifetime_for_long_comparison(self):
        self.assertEqual(pressure_worker_lifetime(1),180)
        self.assertEqual(pressure_worker_lifetime(2),360)
        for invalid in (0,3,True,2.0):
            with self.assertRaises(ValueError):pressure_worker_lifetime(invalid)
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

    def test_resident_overhead_separate_observations(self):
        rows=[dict(workers=4,mode=mode,repeat=i,observed_ms=5000,dashboard_cpu_ms=cpu,
                   private_mib=16,working_set_mib=20)
              for i in range(2) for mode,cpu in (("original",100),("candidate",60))]
        result=overhead_summary(rows)
        self.assertEqual(result[0]["cpu_ms_per_second"],20)
        self.assertEqual(result[1]["cpu_ms_per_second"],12)
        with self.assertRaises(ValueError):overhead_summary(rows[:-1])
        with self.assertRaises(ValueError):overhead_summary(rows+[rows[0]])
