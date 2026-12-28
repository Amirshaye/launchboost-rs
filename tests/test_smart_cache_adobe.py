from collections import Counter
import sys
import tempfile
import unittest
from pathlib import Path
sys.path.insert(0,str(Path(__file__).resolve().parents[1]/"tools"))
from benchmark_smart_cache_adobe import preparation,bounded_profile_hash,strategy_orders,strategy_summary,PE_STRATEGY_ARMS
class PreparationTest(unittest.TestCase):
    def test_cache_idle_guard_leaves_target_open_and_no_preparation_after_input(self):
        import json
        from types import SimpleNamespace
        from unittest.mock import patch,MagicMock
        import benchmark_smart_cache_adobe as bench
        for interrupted_at in (1,4,6):
            with self.subTest(interrupted_at=interrupted_at), tempfile.TemporaryDirectory() as tmp:
                root=Path(tmp);exe=root/"Photoshop.exe";exe.write_bytes(b"fixture")
                cache=root/"launchboost-smart-cache.exe";cache.write_bytes(b"fixture")
                profile=root/"profile.lb-cache";profile.write_bytes(b"profile")
                output=root/"result"
                win=MagicMock();reads=0
                def input_sample():
                    nonlocal reads
                    reads+=1
                    return (100000,99000) if reads>=interrupted_at else (100000,20000)
                win.input_sample.side_effect=input_sample
                win.prelaunch.return_value=(20,(100,200))
                def ready(p,marker,deadline,observe):
                    observe(p);return 1
                win.ready.side_effect=ready
                child=MagicMock();child.poll.return_value=None
                check=SimpleNamespace(stdout=json.dumps(dict(status="matching_profile",files=1)))
                args=["test","--exe",str(exe),"--cache",str(cache),"--install-root",str(root),
                      "--profile",str(profile),"--output",str(output),"--pilot","--require-idle","60"]
                with patch.object(bench,"os",SimpleNamespace(name="nt",getenv=lambda _:None)), \
                     patch.object(sys,"argv",args),patch.object(bench,"Probe",return_value=win), \
                     patch.object(bench,"other_adobe_running",return_value=False), \
                     patch.object(bench,"running",return_value=False), \
                     patch.object(bench,"require_no_creative_apps"), \
                     patch.object(bench.subprocess,"run",return_value=check) as cli, \
                     patch.object(bench.subprocess,"Popen",return_value=child) as spawn, patch("sys.stderr"):
                    with self.assertRaises(SystemExit if interrupted_at==1 else bench.InputInterrupted):
                        bench.main()
                self.assertEqual(spawn.call_count,int(interrupted_at>=6))
                self.assertEqual(cli.call_count,int(interrupted_at>1))
                win.close_owned.assert_not_called()
                if interrupted_at==1:self.assertFalse(output.exists())
                else:
                    report=json.loads((output/"smart-cache-adobe-report.json").read_text())
                    self.assertEqual(report["status"],"incomplete")
                    self.assertNotIn("strategy_summary",report)

    def test_explicit_success_and_sanitized_counters(self):
        row=dict(stop="Complete",files=3,bytes_read=512,effective_budget_bytes=1024,elapsed_ms=2,strategy="sequential",private_path="secret")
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

    def test_budget_and_matched_strategy_order(self):
        row=dict(stop="Complete",files=3,bytes_read=512,effective_budget_bytes=32*1024*1024,elapsed_ms=2,strategy="sequential")
        with self.assertRaises(ValueError):preparation(row,"sequential",16)
        self.assertEqual(preparation(row,"sequential",32)["bytes_read"],512)
        orders=strategy_orders()
        self.assertEqual(len(set(orders)),6)
        for pos in range(3):self.assertEqual(Counter(order[pos] for order in orders),{"baseline":2,"sequential":2,"coverage":2})

    def test_strategy_compares_click_and_all_in_and_refuses_incomplete(self):
        rows=[dict(pair=i,variant=k,ready_ms=r,total_ms=t,closed_normally=True,prelaunch_system_cpu_pct=10) for i in range(6)
              for k,r,t in (("baseline",1000,1000),("sequential",900,1100),("coverage",800,1200))]
        summary=strategy_summary(rows)
        self.assertAlmostEqual(summary[2]["median_paired_saving_pct"],20)
        self.assertAlmostEqual(summary[3]["median_paired_saving_pct"],-20)
        with self.assertRaises(ValueError):strategy_summary(rows[:-1])
        for bad in (None, float("nan"), True, -1, 26):
            with self.assertRaises(ValueError):
                strategy_summary([*rows[:-1],{**rows[-1],"prelaunch_system_cpu_pct":bad}])
        self.assertEqual(strategy_summary([*rows[:-1],{**rows[-1],"prelaunch_system_cpu_pct":25}])[0]["pairs"],6)
        with self.assertRaises(ValueError):strategy_summary([*rows[:-1],{**rows[-1],"closed_normally":False}])

    def test_image_sections_requires_actual_section_read_evidence(self):
        row=dict(stop="Complete",files=3,bytes_read=512,effective_budget_bytes=1024,elapsed_ms=2,strategy="image-sections",section_modules=1,section_bytes=128)
        self.assertEqual(preparation(row,"image-sections")["section_bytes"],128)
        for changed in (dict(section_bytes=0),dict(section_modules=0),dict(section_bytes=513),dict(section_modules=4)):
            with self.assertRaises(ValueError):preparation(dict(row,**changed),"image-sections")
        with self.assertRaises(ValueError):preparation(dict(row,strategy="coverage"),"coverage")

    def test_matched_pe_strategy_has_separate_all_in_comparison(self):
        orders=strategy_orders(PE_STRATEGY_ARMS)
        for pos in range(3):self.assertEqual(Counter(order[pos] for order in orders),{"baseline":2,"coverage":2,"image-sections":2})
        rows=[dict(pair=i,variant=k,ready_ms=r,total_ms=t,closed_normally=True,prelaunch_system_cpu_pct=10) for i in range(6)
              for k,r,t in (("baseline",1000,1000),("coverage",900,1100),("image-sections",800,1200))]
        summary=strategy_summary(rows,PE_STRATEGY_ARMS)
        self.assertAlmostEqual(summary[2]["median_paired_saving_pct"],20)
        self.assertAlmostEqual(summary[3]["median_paired_saving_pct"],-20)
        self.assertEqual(summary[4]["baseline"],"coverage")
        with self.assertRaises(ValueError):strategy_summary(rows)
        with self.assertRaises(ValueError):strategy_summary(rows[:-1],PE_STRATEGY_ARMS)

    def test_controlled_budget_refuses_reduced_admission_and_inconsistent_stop(self):
        full=32*1024*1024
        row=dict(stop="Deadline",files=3,bytes_read=512,effective_budget_bytes=full,elapsed_ms=2,strategy="sequential")
        self.assertEqual(preparation(row,"sequential",32,require_full_budget=True)["bytes_read"],512)
        reduced=dict(row,effective_budget_bytes=full//2)
        self.assertEqual(preparation(reduced,"sequential",32)["effective_budget_bytes"],full//2)
        with self.assertRaises(ValueError):preparation(reduced,"sequential",32,require_full_budget=True)
        with self.assertRaises(ValueError):preparation(dict(row,stop="Budget"),"sequential",32,require_full_budget=True)
        self.assertEqual(preparation(dict(row,stop="Budget",bytes_read=full),"sequential",32,require_full_budget=True)["bytes_read"],full)
