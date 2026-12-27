from collections import Counter
import importlib.util
from pathlib import Path
import sys
import unittest

tools=Path(__file__).resolve().parents[1]/"tools"
sys.path.insert(0,str(tools))
import benchmark_adobe_boost as bench

class ComparisonTest(unittest.TestCase):
    def test_balanced_orders(self):
        for blocks in (1,2):
            rows=bench.trial_order(blocks)
            self.assertEqual(len(rows),6*blocks)
            self.assertEqual(len(set(rows)),6)
            for i in range(3):
                self.assertEqual(Counter(row[i] for row in rows),{k:2*blocks for k in bench.MODES})
    def test_system_counters_fail_closed(self):
        self.assertEqual(bench.system_cpu_pct((100,100),(125,200)),75)
        self.assertIsNone(bench.system_cpu_pct((100,100),(99,200)))
        self.assertIsNone(bench.system_cpu_pct((100,100),(100,99)))
        self.assertIsNone(bench.system_cpu_pct((100,100),(300,200)))

    def test_application_mode_is_explicit_and_limited(self):
        self.assertEqual(bench.app_readiness(Path("AfterFX.exe"),"application-window"),"after effects")
        self.assertEqual(bench.app_readiness(Path("Adobe Premiere Pro.exe"),"application-window"),"premiere pro")
        self.assertEqual(bench.app_readiness(Path("Photoshop.exe"),"photoshop-document"),"photoshop")
        for path,mode in [("AfterFX.exe","photoshop-document"),("Photoshop.exe","application-window"),("Other.exe","application-window")]:
            with self.assertRaises(ValueError):bench.app_readiness(Path(path),mode)
    def test_window_proxy_refuses_obvious_splash_and_dialog(self):
        self.assertTrue(bench.proxy_window_title("Adobe After Effects 2025","AE_CApplication","after effects"))
        self.assertFalse(bench.proxy_window_title("Adobe After Effects Splash","AE_CApplication","after effects"))
        self.assertFalse(bench.proxy_window_title("Adobe After Effects","SplashScreen","after effects"))
        self.assertFalse(bench.proxy_window_title("Adobe After Effects 2025","#32770","after effects"))
