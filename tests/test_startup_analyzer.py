import importlib.util
import json
import pathlib
import subprocess
import sys
import tempfile
import unittest

ROOT = pathlib.Path(__file__).resolve().parents[1]
SCRIPT = ROOT / "tools" / "startup_analyzer.py"
SPEC = importlib.util.spec_from_file_location("startup_analyzer", SCRIPT)
analyzer = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(analyzer)


def sample(pair, mode, ready=1000, prep=0, final=None, initial=None, **extra):
    return dict(pair=pair, mode=mode, ready_ms=ready, prepare_ms=prep,
                process_counters=final, prepare_counters=initial, **extra)


def counters(cpu, read, write):
    return dict(cpu_ms=cpu, read_mib=read, write_mib=write)


class StartupAnalyzer(unittest.TestCase):
    def test_standby_never_claims_cold_saving(self):
        normal = sample(0, "normal", 10000, final=counters(12000, 80, 5))
        standby = sample(0, "standby", 1000, 10000, final=counters(12200, 100, 8),
                         initial=counters(11000, 90, 6))
        report = analyzer.analyze(dict(status="complete", pairs=1, rows=[normal, standby]))
        group = report["groups"][0]
        self.assertEqual(group["comparisons"]["normal_vs_standby"]["median_paired_saving_pct"], 90)
        self.assertEqual(group["comparisons"]["normal_vs_standby_all_in"]["median_paired_saving_pct"], -10)
        self.assertEqual(group["phases"]["standby_request_delta"]["cpu_ms"]["median"], 1200)
        self.assertEqual(group["phases"]["standby_request_delta"]["read_mib"]["median"], 10)
        self.assertEqual(group["phases"]["normal"]["observed_process_cpu_ms_per_wall_ms"]["median"], 1.2)
        self.assertEqual(report["causal_bottleneck"], "unknown")

    def test_negative_or_missing_delta_is_unknown(self):
        row = sample(0, "standby", 800, 900, final=counters(8, 2, None),
                     initial=counters(9, 3, 5))
        data = analyzer.analyze(dict(rows=[row]))["groups"][0]["phases"]["standby_request_delta"]
        for key in ("cpu_ms", "read_mib", "write_mib"):
            self.assertIsNone(data[key]["median"])
            self.assertEqual(data[key]["missing_or_invalid"], 1)

    def test_duplicate_and_mismatched_pairs_are_not_savings(self):
        for rows in ([sample(0, "off"), sample(0, "on"), sample(0, "on")],
                     [sample(0, "off"), sample(1, "on")]):
            report = analyzer.analyze(dict(rows=rows))
            comparison = report["groups"][0]["comparisons"]["off_vs_on"]
            self.assertEqual(comparison["status"], "unknown_incomplete_or_invalid_pairs")
            self.assertNotIn("median_paired_saving_pct", comparison)

    def test_missing_third_arm_invalidates_all_paired_claims(self):
        rows = [sample(pair, arm, ready)
                for pair in range(2)
                for arm, ready in (("off", 100), ("original", 90), ("candidate", 50))
                if not (pair == 1 and arm == "original")]
        result = analyzer.analyze(dict(status="complete", pairs=2, rows=rows))
        self.assertEqual(result["evidence_status"], "partial_or_invalid_measurements")
        comparisons = result["groups"][0]["comparisons"]
        self.assertEqual(set(comparisons), {"off_vs_original", "off_vs_candidate", "original_vs_candidate"})
        self.assertTrue(all(v == {"status": "unknown_incomplete_or_invalid_pairs"}
                            for v in comparisons.values()))

    def test_entire_required_arm_omitted_or_mislabeled(self):
        rows = [sample(pair, arm, ready)
                for pair in range(2)
                for arm, ready in (("off", 100), ("candidate", 50))]
        for declaration in (
            dict(comparison_arms=["off", "original", "candidate"]),
            dict(gui_sha256={"original": "private-original", "candidate": "private-candidate"}),
            dict(comparison_arms=["off", "candidate", "client-secret"]),
            dict(comparison_arms=["off", "on"], gui_sha256={"original":"old","candidate":"new"}),
        ):
            result = analyzer.analyze(dict(status="complete",pairs=2,rows=rows,**declaration))
            self.assertEqual(result["evidence_status"], "partial_or_invalid_measurements")
            group = result["groups"][0]
            self.assertEqual(group["arm_roster_status"],"missing_or_invalid")
            self.assertEqual(group["comparisons"]["off_vs_candidate"],
                             {"status":"unknown_incomplete_or_invalid_pairs"})
            self.assertNotIn("client-secret",json.dumps(result))
            self.assertNotIn("private-original",json.dumps(result))
        complete = rows + [sample(pair,"original",80) for pair in range(2)]
        result=analyzer.analyze(dict(status="complete",pairs=2,rows=complete,
            comparison_arms=["off","original","candidate"]))
        self.assertEqual(result["groups"][0]["arm_roster_status"],"complete")
        self.assertEqual(result["groups"][0]["comparisons"]["off_vs_candidate"]["median_paired_saving_pct"],50)
        # Exact declared index range, not just the same number of records.
        shifted = [{**r,"pair":r["pair"]+1} for r in complete]
        result=analyzer.analyze(dict(status="complete",pairs=2,rows=shifted,
            comparison_arms=["off","original","candidate"]))
        self.assertEqual(result["groups"][0]["arm_roster_status"],"missing_or_invalid")

    def test_cache_required_roster_and_nested_conflict(self):
        rows=[dict(pair=0,variant=k,ready_ms=r,total_ms=t,warm_ms=t-r)
              for k,r,t in (("baseline",100,100),("coverage",80,120))]
        result=analyzer.analyze(dict(status="complete",pairs=1,rows=rows,
            comparison_arms=["baseline","coverage","image-sections"]))
        self.assertEqual(result["groups"][0]["arm_roster_status"],"missing_or_invalid")
        self.assertNotIn("median_paired_saving_pct",result["groups"][0]["comparisons"]["baseline_vs_coverage"])
        rows=[sample(0,"off"),sample(0,"on")]
        result=analyzer.analyze(dict(status="complete",comparison_arms=["off","original","candidate"],
            results=[dict(pairs=1,comparison_arms=["off","on"],rows=rows)]))
        self.assertEqual(result["groups"][0]["arm_roster_status"],"missing_or_invalid")
        legacy=analyzer.analyze(dict(status="complete",pairs=1,comparison_arms=None,strategy="coverage",
            rows=[dict(pair=0,variant="baseline",ready_ms=100,total_ms=100),
                  dict(pair=0,variant="warm",ready_ms=90,total_ms=110,warm_ms=20)]))
        self.assertEqual(legacy["groups"][0]["arm_roster_status"],"complete")

    def test_partial_run_never_claims_performance_from_valid_subset(self):
        rows = [sample(0, "off"), sample(0, "on", 100)]
        for report in (dict(status="incomplete", rows=rows),
                       dict(status="complete", pairs=2, rows=rows),
                       dict(results=[dict(status="failed", rows=rows)])):
            result = analyzer.analyze(report)
            self.assertEqual(result["evidence_status"], "partial_or_invalid_measurements")
            comparison = result["groups"][0]["comparisons"]["off_vs_on"]
            self.assertNotIn("median_paired_saving_pct", comparison)

    def test_malformed_records_never_leave_successful_subset_savings(self):
        rows = [sample(0, "off", 100), sample(0, "on", 50)]
        for report in (
            dict(status="complete", pairs=1, rows=rows+[None]),
            dict(status="complete", results=[dict(pairs=1, rows=rows), "broken"]),
            dict(status="complete", pairs=1, rows=rows, transition_probes=[{"kind":"bad"}]),
            dict(status="private-invalid", pairs=1, rows=rows),
            dict(status="complete", results=[dict(status=None,pairs=1,rows=rows)]),
        ):
            result = analyzer.analyze(report)
            self.assertEqual(result["evidence_status"], "partial_or_invalid_measurements")
            comparison = result["groups"][0]["comparisons"]["off_vs_on"]
            self.assertEqual(comparison, {"status":"unknown_incomplete_or_unclassified_source"})
            self.assertNotIn("private-invalid", json.dumps(result))
            self.assertEqual(result["groups"][0]["phases"]["off"]["elapsed_ms"]["samples"],1)
        legacy = analyzer.analyze(dict(pairs=1, rows=rows))
        self.assertEqual(legacy["groups"][0]["comparisons"]["off_vs_on"]["median_paired_saving_pct"], 50)
        pilot = analyzer.analyze(dict(status="pilot",rows=rows+[None]))
        self.assertEqual(pilot["groups"][0]["comparisons"]["off_vs_on"],{"status":"diagnostic_pilot_only"})

    def test_empty_cases_and_invalid_declared_counts_are_not_full_evidence(self):
        rows = [sample(0, "off", 100), sample(0, "on", 50)]
        valid = dict(status="complete",pairs=1,rows=rows)
        for report in (
            dict(status="complete",results=[valid,dict(status="complete",pairs=1,rows=[])]),
            dict(status="complete",cases=[valid,dict(status="incomplete",samples=[])]),
            dict(status="complete",conditions=[valid,dict(trials=[])]),
            dict(status="complete",pairs="1",results=[valid]),
            *[dict(status="complete",pairs=n,rows=rows) for n in (0,-1,None,"1",True,10000)],
            dict(status="complete",pairs=1,rows=rows,transition_probes=[
                dict(kind="first-loaded-transition",enabled=False,wall_ms=-5)]),
        ):
            result=analyzer.analyze(report)
            self.assertEqual(result["evidence_status"],"partial_or_invalid_measurements")
            group=result["groups"][0]
            self.assertEqual(group["comparisons"]["off_vs_on"],
                             {"status":"unknown_incomplete_or_unclassified_source"})
            self.assertEqual(group["phases"]["off"]["elapsed_ms"]["samples"],1)
        empty=analyzer.analyze(dict(status="complete",pairs=1,rows=[]))
        self.assertEqual(empty["evidence_status"],"unknown_no_raw_measurements")
        self.assertEqual(empty["discarded_records_or_blocks"],1)
        two=analyzer.analyze(dict(status="complete",results=[valid,valid]))
        self.assertEqual(two["discarded_records_or_blocks"],0)
        self.assertEqual(len(two["groups"]),2)
        self.assertTrue(all(g["comparisons"]["off_vs_on"]["median_paired_saving_pct"]==50 for g in two["groups"]))

    def test_monitor_telemetry_is_separate_and_invalid_pressure_suppresses_savings(self):
        monitor=dict.fromkeys(analyzer.MONITOR_COUNTS,0)
        monitor.update(running=True,total_leases=2,foreground_leases=1,cpu_samples=20,
                       busy_samples=18,render_guarded_samples=3,private_path="do not export")
        setup=dict(workers=18,pressure_settle_age_s=5.1,
                   worker_priority_normal_before=True,worker_priority_normal_after=True)
        a=sample(0,"off",100,**setup)
        b=sample(0,"on",50,monitor_telemetry=monitor,**setup)
        result=analyzer.analyze(dict(status="complete",pairs=1,rows=[a,b]))
        group=result["groups"][0]
        self.assertEqual(group["pressure_setup_status"],"verified")
        self.assertEqual(group["monitor_telemetry_by_arm"]["on"]["total_leases"]["median"],2)
        self.assertEqual(group["monitor_telemetry_by_arm"]["off"]["valid_snapshots"],0)
        self.assertNotIn("do not export",json.dumps(result))
        self.assertEqual(group["comparisons"]["off_vs_on"]["median_paired_saving_pct"],50)
        for change in (dict(worker_priority_normal_after=False),dict(worker_priority_normal_before=None),
                       dict(pressure_settle_age_s=5.8),dict(pressure_settle_age_s=None)):
            result=analyzer.analyze(dict(status="complete",pairs=1,rows=[a,{**b,**change}]))
            group=result["groups"][0]
            self.assertEqual(group["pressure_setup_status"],"invalid")
            self.assertEqual(group["comparisons"]["off_vs_on"],{"status":"unknown_invalid_pressure_setup"})

    def test_monitor_deltas_refuse_missing_reset_or_stopped_snapshots(self):
        before=dict.fromkeys(analyzer.MONITOR_COUNTS,0)
        before.update(running=True,uptime_s=5,total_leases=2,foreground_leases=1,cpu_samples=20,busy_samples=18)
        after=dict(before,uptime_s=9,total_leases=4,cpu_samples=35,busy_samples=29)
        row=sample(0,"on",100,monitor_telemetry_before=before,monitor_telemetry=after)
        out=analyzer.analyze(dict(rows=[row]))["groups"][0]["monitor_telemetry_by_arm"]["on"]
        self.assertEqual(out["prelaunch_total_leases"]["median"],2)
        self.assertEqual(out["observed_monitor_delta"]["total_leases"]["median"],2)
        self.assertEqual(out["observed_monitor_delta"]["cpu_samples"]["median"],15)
        for malformed in (dict(after,total_leases=1),dict(after,uptime_s=4),
                          dict(after,running=False),dict(after,cpu_samples=1)):
            changed=dict(row,monitor_telemetry=malformed)
            out=analyzer.analyze(dict(rows=[changed]))["groups"][0]["monitor_telemetry_by_arm"]["on"]
            self.assertEqual(out["observed_monitor_delta"]["valid_snapshots"],0)
            self.assertIsNone(out["observed_monitor_delta"]["total_leases"]["median"])

    def test_pilot_never_claims_paired_savings(self):
        r=analyzer.analyze(dict(status="pilot",rows=[sample(0,"off"),sample(0,"candidate",50)]))
        self.assertEqual(r["evidence_status"],"diagnostic_pilot_only")
        self.assertEqual(r["groups"][0]["comparisons"]["off_vs_candidate"],{"status":"diagnostic_pilot_only"})
    def test_readiness_scope_and_transition_kept_separate(self):
        rows=[sample(0,"off",100,readiness_event="application-window"),
              sample(0,"candidate",90,readiness_event="application-window"),
              sample(0,"off",100,readiness_event="photoshop-document"),
              sample(0,"candidate",50,readiness_event="photoshop-document")]
        transition=dict(kind="first-loaded-transition",enabled=False,wall_ms=6000,process_lifetime_ms=5900,
                        priority_samples=1,target_above_normal_samples=0,private_path="secret")
        result=analyzer.analyze(dict(status="complete",pairs=1,rows=rows,transition_probes=[transition]))
        self.assertEqual(len(result["groups"]),2)
        self.assertEqual(result["groups"][0]["readiness_event"],"application-window")
        self.assertEqual(result["groups"][0]["comparisons"]["off_vs_candidate"]["median_paired_saving_pct"],10)
        self.assertEqual(result["unpaired_transition_probes"]["wall_ms"]["median"],6000)
        self.assertEqual(result["raw_rows"],4)
        self.assertNotIn("secret",json.dumps(result))
    def test_sparse_timeline_excludes_gaps_resets_and_private_labels(self):
        def at(ms,cpu,read,private):
            return dict(ms=ms,process_counters=counters(cpu,read,0),
                        private_mib=private,working_set_mib=private/2,
                        path="C:/Users/client-secret/Photoshop.exe")
        row=sample(0,"off",ready=3000,startup_timeline=[
            at(0,0,0,100),at(250,0,1,120),at(500,0,3,200),
            at(1500,0,10,250),at(1750,0,11,220),at(2000,30,12,240),
            at(2250,10,2,260),at(2500,10,3,240)])
        report=analyzer.analyze(dict(rows=[row]))
        t=report["groups"][0]["sparse_timeline_by_arm"]["off"]
        self.assertEqual(t["valid_timelines"],1)
        self.assertEqual(t["large_gap_count"]["median"],1)
        self.assertEqual(t["invalid_cpu_intervals"]["median"],1)
        self.assertEqual(t["valid_cpu_intervals"]["median"],5)
        self.assertAlmostEqual(t["observed_cpu_interval_coverage_pct"]["median"],1250/3000*100,places=5)
        self.assertEqual(t["observed_intervals_without_cpu_increment_ms"]["median"],1000)
        self.assertEqual(t["longest_observed_no_cpu_increment_ms"]["median"],500)
        self.assertEqual(t["observed_cpu_increment_ms"]["median"],30)
        self.assertEqual(t["observed_read_increment_mib"]["median"],6)
        self.assertEqual(t["peak_sampled_private_mib"]["median"],260)
        self.assertNotIn("client-secret",json.dumps(report))
        self.assertEqual(report["causal_bottleneck"],"unknown")

    def test_sparse_timeline_invalid_order_bounds_and_missing_counters(self):
        def row(raw):
            return sample(0,"off",ready=1000,startup_timeline=raw)
        for raw in ([{"ms":250},{"ms":250}],[{"ms":250},{"ms":10}],
                    [{"ms":0},{"ms":1001}],[{"ms":True}],[None],
                    [{"ms":i} for i in range(481)]):
            t=analyzer.analyze(dict(rows=[row(raw)]))["groups"][0]["sparse_timeline_by_arm"]["off"]
            self.assertEqual(t["missing_or_invalid_timelines"],1)
            self.assertNotIn("observed_cpu_increment_ms",t)
        points=[dict(ms=0),dict(ms=250),dict(ms=500)]
        t=analyzer.analyze(dict(rows=[row(points)]))["groups"][0]["sparse_timeline_by_arm"]["off"]
        self.assertEqual(t["valid_timelines"],1)
        self.assertEqual(t["invalid_cpu_intervals"]["median"],2)
        self.assertIsNone(t["observed_cpu_increment_ms"]["median"])
        self.assertIsNone(t["observed_intervals_without_cpu_increment_ms"]["median"])
        self.assertEqual(analyzer.analyze(dict(rows=[sample(0,"off")]))["groups"][0]["sparse_timeline_by_arm"],{})

    def test_synthetic_cpu_timeline_remains_distinct_and_retains_stall(self):
        def at(ms,cpu):
            return dict(ms=ms,cpu_ms=cpu,priority=32768,private_mib=999,
                        path="C:/Users/client-secret/fixture.exe")
        raw=[at(10,0),at(510,0),at(1010,0),at(2010,0),
             at(2510,0),at(3010,20),at(3510,10),at(4010,10)]
        slow=dict(pair=0,mode="candidate",workers=4,wall_ms=5000,priority_cpu_timeline=raw)
        off=dict(pair=0,mode="off",workers=4,wall_ms=1000)
        orig=dict(pair=0,mode="original",workers=4,wall_ms=800)
        transition=dict(kind="first-loaded-transition",mode="off",workers=4,
                        wall_ms=5000,priority_cpu_timeline=raw)
        result=analyzer.analyze(dict(status="complete",pairs=1,comparison_arms=["off","original","candidate"],
                                     rows=[off,orig,slow],transition_probes=[transition]))
        group=result["groups"][0]
        self.assertEqual(group["sparse_timeline_by_arm"],{})
        t=group["synthetic_cpu_timeline_by_arm"]["candidate"]
        self.assertEqual(t["longest_observed_no_cpu_increment_ms"]["max"],1000)
        self.assertEqual(t["observed_intervals_without_cpu_increment_ms"]["median"],2000)
        self.assertEqual(t["large_gap_count"]["median"],1)
        self.assertEqual(t["invalid_cpu_intervals"]["median"],1)
        self.assertEqual(t["observed_cpu_increment_ms"]["median"],20)
        self.assertIsNone(t["peak_sampled_private_mib"]["median"])
        self.assertIsNone(t["observed_read_increment_mib"]["median"])
        self.assertNotIn("client-secret",json.dumps(result))
        self.assertEqual(group["comparisons"]["off_vs_candidate"]["median_paired_saving_pct"],-400)
        self.assertEqual(result["causal_bottleneck"],"unknown")
        trans=analyzer.transition_summary(dict(transition_probes=[transition]))
        self.assertEqual(trans["synthetic_cpu_timeline_by_arm"]["off"]["longest_observed_no_cpu_increment_ms"]["max"],1000)

    def test_invalid_synthetic_timeline_does_not_invent_zero_cpu(self):
        for raw in ([dict(ms=10,cpu_ms=0),dict(ms=10,cpu_ms=0)],
                    [dict(ms=10,cpu_ms=0),dict(ms=1001,cpu_ms=1)], None):
            row=dict(pair=0,mode="off",wall_ms=1000,priority_cpu_timeline=raw)
            t=analyzer.analyze(dict(rows=[row]))["groups"][0]["synthetic_cpu_timeline_by_arm"]["off"]
            self.assertEqual(t["missing_or_invalid_timelines"],1)
            self.assertNotIn("observed_cpu_increment_ms",t)
        row=dict(pair=0,mode="off",wall_ms=1000,
                 priority_cpu_timeline=[dict(ms=0,cpu_ms=False),dict(ms=100,cpu_ms=0)])
        t=analyzer.analyze(dict(rows=[row]))["groups"][0]["synthetic_cpu_timeline_by_arm"]["off"]
        self.assertEqual(t["invalid_cpu_intervals"]["median"],1)
        self.assertIsNone(t["observed_intervals_without_cpu_increment_ms"]["median"])

    def test_unknown_arm_no_data_is_not_success(self):
        report = analyzer.analyze(dict(rows=[dict(pair=0, mode="unknown", ready_ms=100)]))
        self.assertEqual(report["evidence_status"], "unknown_no_valid_timings")
        self.assertEqual(report["groups"][0]["unknown_or_conflicting_arm_rows"], 1)

    def test_invalid_times_no_clock_fallback_and_no_boolean_counter(self):
        row = sample(0, "normal", ready=True, final=counters(True, float("inf"), -3),
                     wall_ms=100)
        result = analyzer.analyze(dict(rows=[row]))
        group = result["groups"][0]
        self.assertEqual(group["clock_field"], "ready_ms")
        self.assertIsNone(group["phases"]["normal"]["elapsed_ms"]["median"])
        self.assertEqual(result["evidence_status"], "unknown_no_valid_timings")
        self.assertEqual(group["phases"]["normal"]["cpu_ms"]["samples"], 0)

    def test_workload_and_pressure_groups_not_mixed(self):
        rows = [sample(0, "off", 100, workers=0, app="A"),
                sample(0, "on", 99, workers=0, app="A"),
                sample(0, "off", 100, workers=16, app="A"),
                sample(0, "on", 200, workers=16, app="A")]
        groups = analyzer.analyze(dict(samples=rows))["groups"]
        self.assertEqual(len(groups), 2)
        self.assertEqual(groups[0]["comparisons"]["off_vs_on"]["median_paired_saving_pct"], 1)
        self.assertEqual(groups[1]["comparisons"]["off_vs_on"]["median_paired_saving_pct"], -100)

    def test_old_legacy_records_and_three_arm(self):
        fixture = json.loads((ROOT / "docs" / "live-v028.json").read_text())
        data = analyzer.analyze(fixture)
        self.assertEqual(data["raw_rows"], 96)
        self.assertEqual(len(data["groups"]), 6)
        self.assertTrue(all(g["comparisons"]["off_vs_on"]["pairs"] == 8 for g in data["groups"]))
        self.assertEqual(data["groups"][0]["phases"]["off"]["cpu_ms"]["median"], 250)
        self.assertIsNone(data["groups"][0]["phases"]["off"]["read_mib"]["median"])
        report = analyzer.analyze(dict(rows=[sample(0, "off"), sample(0, "original", 900),
                                             sample(0, "candidate", 800)]))
        comparisons = report["groups"][0]["comparisons"]
        self.assertEqual(comparisons["off_vs_candidate"]["median_paired_saving_pct"], 20)
        self.assertAlmostEqual(comparisons["original_vs_candidate"]["median_paired_saving_pct"], 11.111, places=3)

    def test_three_arm_priority_and_pressure_observations(self):
        rows = [sample(0, "off", pressure_level="high", system_cpu_pct=85,
                       priority_samples=12, target_above_normal_samples=0),
                sample(0, "original", ready=950, pressure_level="high", system_cpu_pct=83,
                       priority_samples=10, target_above_normal_samples=3),
                sample(0, "candidate", ready=800, pressure_level="high", system_cpu_pct=84,
                       priority_samples=20, target_above_normal_samples=5)]
        group = analyzer.analyze(dict(rows=rows, pressure="none"))["groups"][0]
        self.assertEqual(group["pressure_level"], "high")
        self.assertEqual(group["comparisons"]["off_vs_original"]["pairs"], 1)
        candidate = group["observations_by_arm"]["candidate"]
        self.assertEqual(candidate["system_cpu_pct"]["median"], 84)
        self.assertEqual(candidate["target_above_normal_sample_ratio"]["median"], .25)
        self.assertEqual(candidate["trials_observed_above_normal"], 1)
        self.assertEqual(group["observations_by_arm"]["off"]["trials_observed_above_normal"], 0)
        rows[0]["target_above_normal_samples"] = 20  # invalid > sample count
        group = analyzer.analyze(dict(rows=rows))["groups"][0]
        off = group["observations_by_arm"]["off"]
        self.assertIsNone(off["trials_observed_above_normal"])
        self.assertEqual(off["target_above_normal_sample_ratio"]["samples"], 0)

    def test_prelaunch_load_gate_recomputed_from_raw_rows(self):
        rows=[sample(0,"off",100,prelaunch_system_cpu_pct=75),
              sample(0,"original",90,prelaunch_system_cpu_pct=90),
              sample(0,"candidate",50,prelaunch_system_cpu_pct=82)]
        def analyze(raw):
            return analyzer.analyze(dict(status="complete",pairs=1,rows=raw,
                prelaunch_load_balance={"status":"within_limit","max_spread_pp":0}))
        group=analyze(rows)["groups"][0]
        self.assertEqual(group["prelaunch_load_balance"]["max_spread_pp"],15)
        self.assertEqual(group["comparisons"]["off_vs_candidate"]["median_paired_saving_pct"],50)
        self.assertEqual(group["observations_by_arm"]["original"]["prelaunch_system_cpu_pct"]["median"],90)
        for val in (59,91,None,True,float("nan"),101):
            changed=[*rows[:-1],{**rows[-1],"prelaunch_system_cpu_pct":val}]
            result=analyze(changed);group=result["groups"][0]
            self.assertEqual(result["evidence_status"],"partial_or_invalid_measurements")
            self.assertTrue(all(v=={"status":"unknown_unbalanced_or_missing_prelaunch_cpu"} for v in group["comparisons"].values()))
        old=[{k:v for k,v in row.items() if k!="prelaunch_system_cpu_pct"} for row in rows]
        self.assertEqual(analyze(old)["groups"][0]["prelaunch_load_balance"],{"status":"not_observed"})

    def test_top_level_pressure_preserved_and_invalid_cpu_omitted(self):
        report = analyzer.analyze(dict(pressure="low", rows=[
            sample(0, "off", system_cpu_pct=-1), sample(0, "candidate", system_cpu_pct=True)
        ]))
        group = report["groups"][0]
        self.assertEqual(group["pressure_level"], "low")
        self.assertIsNone(group["observations_by_arm"]["off"]["system_cpu_pct"]["median"])
        self.assertIsNone(group["observations_by_arm"]["candidate"]["system_cpu_pct"]["median"])

    def test_cache_preparation_is_separate_from_launch(self):
        rows = [dict(pair=0, variant="baseline", launch_ms=100, total_ms=100),
                dict(pair=0, variant="warm", launch_ms=90, total_ms=110, warm_ms=20)]
        data = analyzer.analyze(dict(samples=rows))
        comparisons = data["groups"][0]["comparisons"]
        self.assertEqual(comparisons["baseline_vs_warm"]["median_paired_saving_pct"], 10)
        self.assertEqual(comparisons["baseline_vs_warm_all_in"]["median_paired_saving_pct"], -10)

    def test_impossible_cache_total_is_not_reported_as_saving(self):
        for invalid in (
            dict(ready_ms=90, total_ms=1, warm_ms=20),
            dict(ready_ms=90, total_ms=95, warm_ms=20),
            dict(ready_ms=90, total_ms=110, warm_ms=True),
            dict(ready_ms=None, total_ms=110, warm_ms=20),
        ):
            rows = [
                dict(pair=0, variant="baseline", ready_ms=100, total_ms=100),
                dict(pair=0, variant="warm", **invalid),
            ]
            report = analyzer.analyze(dict(status="complete", pairs=1, rows=rows))
            g = report["groups"][0]
            self.assertEqual(report["evidence_status"], "partial_or_invalid_measurements")
            self.assertIsNone(g["phases"]["warm_all_in"]["elapsed_ms"]["median"])
            self.assertEqual(g["comparisons"]["baseline_vs_warm_all_in"],
                             {"status": "unknown_incomplete_or_invalid_pairs"})

    def test_cache_strategy_arms_and_unclosed_rows(self):
        rows=[dict(pair=0,variant=k,ready_ms=r,total_ms=t,warm_ms=t-r,closed_normally=True)
              for k,r,t in (("baseline",100,100),("sequential",90,110),("coverage",80,120))]
        result=analyzer.analyze(dict(status="complete",rows=rows))["groups"][0]["comparisons"]
        self.assertEqual(result["baseline_vs_coverage"]["median_paired_saving_pct"],20)
        self.assertEqual(result["baseline_vs_coverage_all_in"]["median_paired_saving_pct"],-20)
        rows[-1]["closed_normally"]=False
        result=analyzer.analyze(dict(status="complete",rows=rows))["groups"][0]["comparisons"]
        self.assertTrue(all(v["status"]=="unknown_incomplete_or_unclassified_source" for v in result.values()))

    def test_image_sections_profiles_are_not_merged_with_coverage(self):
        rows=[dict(pair=0,variant=k,ready_ms=r,total_ms=t,warm_ms=t-r,closed_normally=True)
              for k,r,t in (("baseline",100,100),("coverage",90,110),("image-sections",80,120))]
        comparisons=analyzer.analyze(dict(status="complete",rows=rows))["groups"][0]["comparisons"]
        self.assertEqual(comparisons["baseline_vs_image-sections"]["median_paired_saving_pct"],20)
        self.assertEqual(comparisons["baseline_vs_image-sections_all_in"]["median_paired_saving_pct"],-20)
        self.assertGreater(comparisons["coverage_vs_image-sections"]["median_paired_saving_pct"],0)
        rows[-1]["closed_normally"]=False
        comparisons=analyzer.analyze(dict(status="complete",rows=rows))["groups"][0]["comparisons"]
        self.assertTrue(all(v["status"]=="unknown_incomplete_or_unclassified_source" for v in comparisons.values()))

    def test_declared_cache_budget_independently_revalidated(self):
        full=32*1024*1024
        prep=dict(stop="Deadline",files=3,bytes_read=512,effective_budget_bytes=full,
                  elapsed_ms=2,strategy="coverage")
        rows=[dict(pair=0,variant="baseline",ready_ms=100,total_ms=100,warm_ms=0,preparation=None,closed_normally=True),
              dict(pair=0,variant="warm",ready_ms=80,total_ms=110,warm_ms=30,preparation=prep,closed_normally=True)]
        def summarize(rows,status="complete"):
            return analyzer.analyze(dict(status=status,pairs=1,rows=rows,comparison_arms=["baseline","warm"],
                strategy="coverage",requested_budget_mib=32))
        group=summarize(rows)["groups"][0]
        self.assertEqual(group["cache_budget_evidence"]["status"],"verified_full_budget")
        self.assertEqual(group["comparisons"]["baseline_vs_warm"]["median_paired_saving_pct"],20)
        for changes in (dict(effective_budget_bytes=full//2),dict(stop="Budget"),dict(strategy="sequential"),
                        dict(bytes_read=0),dict(files=True),dict(section_bytes=15)):
            invalid=[rows[0],dict(rows[1],preparation=dict(prep,**changes))]
            result=summarize(invalid)
            group=result["groups"][0]
            self.assertEqual(result["evidence_status"],"partial_or_invalid_measurements")
            self.assertEqual(group["comparisons"]["baseline_vs_warm"],{"status":"unknown_invalid_or_reduced_cache_budget"})
        reduced=[rows[0],dict(rows[1],preparation=dict(prep,effective_budget_bytes=full//2))]
        self.assertEqual(summarize(reduced,"pilot")["groups"][0]["cache_budget_evidence"]["status"],"reduced_diagnostic_only")
        self.assertEqual(summarize(reduced,"pilot")["groups"][0]["comparisons"]["baseline_vs_warm"],{"status":"diagnostic_pilot_only"})

    def test_invalid_private_labels_never_exported_and_existing_output_untouched(self):
        private = "C:/Users/private-person/client-secret/Photoshop.exe"
        with tempfile.TemporaryDirectory() as temp:
            path = pathlib.Path(temp) / "raw.json"
            out = pathlib.Path(temp) / "sanitized.json"
            path.write_text(json.dumps(dict(path=private, status=private, rows=[
                sample(0, "off", app=private, arguments=[private], error=private),
                sample(0, "on", app=private, arguments=[private])
            ])), encoding="utf-8")
            cmd = [sys.executable, str(SCRIPT), str(path), "--output", str(out)]
            first = subprocess.run(cmd, capture_output=True, text=True)
            self.assertEqual(first.returncode, 0)
            encoded = out.read_text()
            self.assertNotIn(private, encoded)
            self.assertNotIn("private-person", encoded)
            overwrite = subprocess.run(cmd, capture_output=True, text=True)
            self.assertEqual(overwrite.returncode, 2)
            self.assertEqual(out.read_text(), encoded)

    def test_malformed_and_nonfinite_json_never_exported(self):
        with tempfile.TemporaryDirectory() as temp:
            path = pathlib.Path(temp) / "raw.json"
            for bad in ('{"rows":[],"rows":[]}', '{"rows":[NaN]}', '{"rows":'):
                path.write_text(bad)
                result = subprocess.run([sys.executable, str(SCRIPT), str(path)],
                                        capture_output=True, text=True)
                self.assertEqual(result.returncode, 2)
                self.assertEqual(result.stdout, "")

    def test_summary_only_no_raw_data_and_huge_integers(self):
        r = analyzer.analyze(dict(summary=[dict(saving=99)]))
        self.assertEqual(r["evidence_status"], "unknown_no_raw_measurements")
        self.assertIsNone(analyzer.number(10 ** 400))
        self.assertIsNone(analyzer.number(float("nan")))
        self.assertIsNone(analyzer.number(True))


if __name__ == "__main__":
    unittest.main()
