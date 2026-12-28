"""Offline, privacy-preserving launch measurement analyzer (Python 3.8+).

Consumes local benchmark JSON; never opens an executable, changes settings,
uploads data, or infers causal bottlenecks from aggregate process counters.
"""
import argparse
import json
import math
import statistics
import sys
from pathlib import Path

MAX_BYTES = 16 * 1024 * 1024
MAX_ROWS = 10000
MAX_GROUPS = 256
MAX_TIMELINE_SAMPLES = 480
MAX_OBSERVED_GAP_MS = 750.0
MAX_PRELAUNCH_SPREAD_PP = 15.0
# Bounds keep derived ratios/sums finite, including for hostile JSON input.
MAX_MS = 3_600_000
MAX_COUNTER = 1_000_000_000_000
COUNTERS = ("cpu_ms", "read_mib", "write_mib")
ARMS = {
    "normal": "normal", "standby": "standby", "baseline": "baseline",
    "warm": "warm", "sequential":"sequential", "coverage":"coverage", "image-sections":"image-sections", "off": "off", "on": "on", "candidate": "candidate",
    "original": "original", "v029": "original", "v0.2.9": "original",
}
ROSTERS = (
    ("normal", "standby"), ("off", "on"), ("off", "original", "candidate"),
    ("baseline", "warm"), ("baseline", "sequential", "coverage"),
    ("baseline", "coverage", "image-sections"),
)
CONTEXT_KEYS = ("readiness_event", "case", "app", "workload", "workers", "condition", "load", "pressure", "pressure_level", "load_level", "pressure_workers")
CLOCK_KEYS = ("ready_ms", "wall_ms", "launch_ms", "elapsed_ms")
DISCLAIMER = [
    "This analysis describes observed timings and process activity; it does not identify a causal bottleneck.",
    "Process CPU time can exceed wall time when several threads run in parallel. It is not system-wide CPU utilization.",
    "Process I/O counts include cached and non-file transfers; they are not physical SSD activity or elapsed I/O wait.",
    "Counters cover the sampled original process, not all helpers, and may be sampled slightly after readiness.",
    "Priority sample ratios/counts describe the observed sampled class, not the percentage of launch time or CPU work boosted.",
    "Readiness, process exit and first-window timings are not interchangeable. Mixed/warm cache results are not cold-start measurements.",
    "Sparse intervals with no observed CPU counter increase are not measured wait times; omitted gaps, helpers and counter granularity limit interpretation.",
]
FOLLOW_UP = [
    "For CPU scheduling or wait attribution, record CPU Usage (Precise), thread scheduling and ready-duration evidence around the same readiness marker.",
    "For disk attribution, record Disk I/O and File I/O with Windows Performance Recorder; compare disk service time and cache behavior, keeping private trace paths local.",
    "For possible internal waits or helper processes, inspect the critical path and wait reasons in the trace rather than subtracting CPU time from elapsed time.",
]


def number(value, lower=0, upper=MAX_COUNTER):
    # JSON booleans are not measurements. Compare integer bounds before float
    # conversion: arbitrary-size JSON integers must never cause overflow.
    if type(value) not in (int, float) or not lower <= value <= upper:
        return None
    return float(value) if math.isfinite(value) else None


def pair_id(value):
    return value if type(value) is int and 0 <= value < MAX_ROWS else None


def metric(values, expected):
    clean = [v for v in values if v is not None]
    return {
        "samples": len(clean),
        "missing_or_invalid": expected - len(clean),
        "median": round(statistics.median(clean), 6) if clean else None,
        "min": round(min(clean), 6) if clean else None,
        "max": round(max(clean), 6) if clean else None,
    }


def counters(row, field):
    source = row.get(field)
    if not isinstance(source, dict):
        source = {}
    return {key: number(source.get(key)) for key in COUNTERS}


def delta_counters(final, initial):
    # A reset/missing counter is unknown rather than a negative I/O result.
    return {
        key: final[key] - initial[key]
        if final[key] is not None and initial[key] is not None and final[key] >= initial[key]
        else None
        for key in COUNTERS
    }


def row_arm(row):
    candidates = []
    for field in ("enabled", "on", "live_boost"):
        enabled = row.get(field)
        if type(enabled) is bool:
            candidates.append("on" if enabled else "off")
    for field in ("mode", "variant", "arm"):
        value = row.get(field)
        if isinstance(value, str) and value.casefold() in ARMS:
            candidates.append(ARMS[value.casefold()])
    # A contradictory arm is not valid measurement evidence.
    return candidates[0] if candidates and len(set(candidates)) == 1 else None


def clock_kind(row):
    # Keep the instrument's semantic timing field. A malformed readiness
    # value must not fall through to a lifetime or first-window value.
    return next((key for key in CLOCK_KEYS if key in row), "unknown")


def pressure_label(row, block, report):
    # Only output a small, fixed vocabulary or bounded worker count. Never
    # export arbitrary workload/pressure labels, filenames or user strings.
    labels = {
        "none": "none", "idle": "idle", "normal": "normal",
        "no added load": "no_added_load", "no_added_load": "no_added_load",
        "pressure": "pressure", "cpu_pressure": "cpu_pressure",
        "low": "low", "medium": "medium", "high": "high", "loaded": "loaded",
        "busy": "busy", "unloaded": "unloaded",
    }
    for source in (row, block, report):
        for key in ("pressure", "pressure_level", "load_level", "condition", "load"):
            value = source.get(key)
            if isinstance(value, str) and value.casefold() in labels:
                return labels[value.casefold()]
            if type(value) is bool:
                return "pressure" if value else "none"
        for key in ("workers", "pressure_workers"):
            count = source.get(key)
            if type(count) is int and 0 <= count <= 1024:
                return {"workers": count}
    return "not_declared"


def context(row):
    # These opaque tags only partition measurements. They are never emitted
    # in summary output, even when a user supplies personal paths as labels.
    return tuple(
        (key, type(row[key]).__name__, row[key])
        for key in CONTEXT_KEYS
        if key in row and type(row[key]) in (str, int, float, bool)
    )


def containers(report):
    """Recognize raw records only; a precomputed summary is never trusted."""
    if isinstance(report.get("results"), list):
        return "nested_results", report["results"]
    if isinstance(report.get("cases"), list):
        return "nested_cases", report["cases"]
    if isinstance(report.get("conditions"), list):
        return "nested_conditions", report["conditions"]
    return "flat", [report]


def declared_status(source):
    # Legacy reports may omit status. An explicit unrecognized value is
    # not equivalent to omission and must never authorize a comparison.
    if "status" not in source:
        return "not_declared"
    value = source["status"]
    return value if value in ("complete", "pilot", "in_progress", "incomplete", "failed", "cancelled") else "invalid"


def declared_roster(source):
    """Fixed known arm rosters only; never export untrusted names.

    None means an undisclosed legacy roster, () an invalid declaration.
    Older three-arm tools recorded both dashboard identities, and older
    two-arm Smart Cache reports explicitly recorded a null strategy roster.
    """
    identities = source.get("gui_sha256")
    inferred = ROSTERS[2] if isinstance(identities, dict) and {"original", "candidate"} <= identities.keys() else None
    if "comparison_arms" not in source:
        return inferred
    raw = source["comparison_arms"]
    if raw is None and source.get("strategy") in ("sequential", "coverage", "image-sections"):
        return ROSTERS[3] if inferred is None else ()
    if (not isinstance(raw, (list, tuple)) or not 2 <= len(raw) <= 3
            or any(type(value) is not str for value in raw)
            or len(set(raw)) != len(raw)):
        return ()
    matched = next((roster for roster in ROSTERS if set(roster) == set(raw)), ())
    return matched if inferred is None or matched == inferred else ()


def group_roster(block, report):
    parent, local = declared_roster(report), declared_roster(block)
    if parent is not None and local is not None and parent != local:
        return ()
    return local if local is not None else parent


def raw_groups(report):
    source_kind, blocks = containers(report)
    groups = []
    discarded = 0
    if source_kind != "flat" and "pairs" in report and not pair_id(report["pairs"]):
        discarded += 1
    count = 0
    if len(blocks) > MAX_GROUPS:
        raise ValueError("Too many result groups.")
    for block in blocks:
        if not isinstance(block, dict):
            discarded += 1
            continue
        rows = next((block[key] for key in ("rows", "samples", "trials")
                     if isinstance(block.get(key), list)), None)
        if not rows:
            # Empty nested cases used to disappear entirely and allow a
            # surviving fast case to look like the complete experiment.
            discarded += 1
            continue
        declared_pairs = pair_id(block.get("pairs"))
        if "pairs" in block and (declared_pairs is None or declared_pairs == 0):
            # A malformed explicit count is not a legacy missing count.
            # Keep raw phase timings as diagnostics, not paired savings.
            discarded += 1
        count += len(rows)
        if count > MAX_ROWS:
            raise ValueError("Too many raw measurements.")
        partitions = {}
        for row in rows:
            if not isinstance(row, dict):
                discarded += 1
                continue
            key = (clock_kind(row), context(row))
            # An unknown clock remains a group so the lack of evidence
            # is visible. Do not mix clocks or different workloads/loads.
            partitions.setdefault(key, []).append(row)
            if len(groups) + len(partitions) > MAX_GROUPS:
                raise ValueError("Too many measurement groups.")
        for (clock, _), partition in partitions.items():
            groups.append((clock, partition, declared_pairs, declared_status(block),
                           pressure_label(partition[0], block, report), group_roster(block, report),
                           block.get("requested_budget_mib",report.get("requested_budget_mib")),
                           block.get("strategy",report.get("strategy"))))
    return source_kind, groups, count, discarded


def validated_total(row, clock):
    """Use one validator for phase statistics and paired all-in comparisons."""
    wall = number(row.get(clock), lower=0.001, upper=MAX_MS)
    total = number(row.get("total_ms"), lower=0.001, upper=MAX_MS)
    if wall is None or total is None or total < wall:
        return None
    if "warm_ms" in row:
        prep = number(row.get("warm_ms"), upper=MAX_MS)
        # Allow one microsecond for serialized floating-point rounding only.
        if prep is None or total + 0.001 < wall + prep:
            return None
    return total


def phase(row, arm, clock):
    wall = number(row.get(clock), lower=0.001, upper=MAX_MS)
    final = counters(row, "process_counters")
    # Earlier live benchmark scripts used flat (cumulative) process CPU
    # counters; never substitute GUI CPU overhead for target CPU activity.
    if not isinstance(row.get("process_counters"), dict):
        final = {key: number(row.get(key)) for key in COUNTERS}
    initial = counters(row, "prepare_counters")
    total = validated_total(row, clock)
    prep = number(row.get("prepare_ms"), upper=MAX_MS)
    if arm == "standby":
        # The earlier preparation is explicitly measured and is not cold
        # launch acceleration. Request delta is only from the two cumulative
        # samples (including any intervening gap), not a precise trace.
        all_in = wall + prep if wall is not None and prep is not None and prep > 0 else None
        return [
            ("standby_prepare", prep if prep is not None and prep > 0 else None, initial),
            ("standby_request_delta", wall, delta_counters(final, initial)),
            ("standby_all_in", all_in, final),
        ]
    result = [(arm, wall, final)]
    if arm in ("baseline", "warm", "sequential", "coverage", "image-sections"):
        if "total_ms" in row:
            result.append((arm + "_all_in", total, {key: None for key in COUNTERS}))
        if arm != "baseline" and "warm_ms" in row:
            result.append((arm + "_preparation", number(row.get("warm_ms"), upper=MAX_MS),
                           {key: None for key in COUNTERS}))
    return result


def summarize_phases(phases):
    result = {}
    for key, records in phases.items():
        total = len(records)
        elapsed = [wall for wall, _ in records]
        # Only calculate ratio when both counters and wall were collected for
        # the same row. This is observed CPU/wall, not a percent or wait time.
        ratio = [c["cpu_ms"] / wall if wall is not None and wall > 0 and c["cpu_ms"] is not None else None
                 for wall, c in records]
        result[key] = {
            "rows": total,
            "elapsed_ms": metric(elapsed, total),
            "observed_process_cpu_ms_per_wall_ms": metric(ratio, total),
            **{name: metric([c[name] for _, c in records], total) for name in COUNTERS},
        }
    return result


def compare(left, right, left_key, right_key, declared_pairs):
    """Compare only complete, unambiguous matched pairs; never a cherry-pick."""
    def indexed(rows, key):
        data = {}
        for row in rows:
            ident = pair_id(row.get("pair"))
            if ident is None or ident in data:
                return None
            if key == "standby_all_in":
                a = number(row.get("ready_ms"), 0.001, MAX_MS)
                b = number(row.get("prepare_ms"), 0.001, MAX_MS)
                value = a + b if a is not None and b is not None else None
            elif key == "total_ms":
                value = validated_total(row, clock_kind(row))
            else:
                value = number(row.get(key), 0.001, MAX_MS)
            if value is None:
                return None
            data[ident] = value
        return data

    a, b = indexed(left, left_key), indexed(right, right_key)
    if (not a or not b or a.keys() != b.keys() or
            (declared_pairs is not None and len(a) != declared_pairs)):
        return {"status": "unknown_incomplete_or_invalid_pairs"}
    differences = [a[k] - b[k] for k in a]
    percent = [100 * (a[k] - b[k]) / a[k] for k in a]
    return {
        "status": "descriptive_only",
        "pairs": len(a),
        "faster_pairs": sum(d > 0 for d in differences),
        "median_paired_saving_ms": round(statistics.median(differences), 3),
        "median_paired_saving_pct": round(statistics.median(percent), 3),
        "total_saving_pct": round(100 * math.fsum(differences) / math.fsum(a.values()), 3),
        "worst_paired_saving_pct": round(min(percent), 3),
        "best_paired_saving_pct": round(max(percent), 3),
    }



def count_value(value):
    return value if type(value) is int and 0 <= value <= 1_000_000 else None


MONITOR_COUNTS=("active_leases","total_leases","foreground_leases","scans","errors",
                "cpu_samples","busy_samples","render_guarded_samples","renderer_checks",
                "late_samples","max_sample_gap_ms","max_scan_ms")


def monitor_snapshot(row, field="monitor_telemetry"):
    source=row.get(field)
    if not isinstance(source,dict):return None
    data={key:count_value(source.get(key)) for key in MONITOR_COUNTS}
    if any(v is None for v in data.values()):return None
    if (type(source.get("running")) is not bool or
        data["active_leases"]>data["total_leases"] or
        data["foreground_leases"]>data["total_leases"] or
        data["busy_samples"]>data["cpu_samples"] or
        data["render_guarded_samples"]>data["busy_samples"] or
        data["late_samples"]>data["cpu_samples"]):return None
    return data


MONITOR_DELTA_KEYS=("total_leases","foreground_leases","scans","errors",
                    "cpu_samples","busy_samples","render_guarded_samples","renderer_checks","late_samples")


def monitor_delta(row):
    before=monitor_snapshot(row,"monitor_telemetry_before")
    after=monitor_snapshot(row)
    if before is None or after is None:return None
    a,b=row["monitor_telemetry_before"],row["monitor_telemetry"]
    if (a["running"] is not True or b["running"] is not True
        or number(a.get("uptime_s"),0,86400) is None or number(b.get("uptime_s"),0,86400) is None
        or not b["uptime_s"]>=a["uptime_s"]):return None
    if any(after[k]<before[k] for k in MONITOR_DELTA_KEYS):return None
    return {k:after[k]-before[k] for k in MONITOR_DELTA_KEYS}


def summarize_monitor(arms):
    out={}
    for arm,rows in arms.items():
        snapshots=[monitor_snapshot(row) for row in rows]
        out[arm]={"valid_snapshots":sum(x is not None for x in snapshots),
                  **{key:metric([x[key] if x is not None else None for x in snapshots],len(rows))
                     for key in MONITOR_COUNTS}}
        if any("monitor_telemetry_before" in row for row in rows):
            before=[monitor_snapshot(row,"monitor_telemetry_before") for row in rows]
            deltas=[monitor_delta(row) for row in rows]
            out[arm]["prelaunch_total_leases"]=metric(
                [x["total_leases"] if x is not None else None for x in before],len(rows))
            out[arm]["observed_monitor_delta"]={
                "valid_snapshots":sum(x is not None for x in deltas),
                **{k:metric([x[k] if x is not None else None for x in deltas],len(rows))
                   for k in MONITOR_DELTA_KEYS}}
    return out


def pressure_setup_status(rows):
    if not any("worker_priority_normal_before" in r or "worker_priority_normal_after" in r
               or "pressure_settle_age_s" in r for r in rows):
        return "not_declared"
    for r in rows:
        workers=r.get("workers")
        if type(workers) is not int or workers<0 or workers>24 or (
                r.get("worker_priority_normal_before") is not True or
                r.get("worker_priority_normal_after") is not True):
            return "invalid"
        if workers and number(r.get("pressure_settle_age_s"),5,5.75) is None:
            return "invalid"
    return "verified"


def summarize_observations(arms):
    observations = {}
    for arm, rows in arms.items():
        total = len(rows)
        counts, boosted, ratios = [], [], []
        for row in rows:
            samples = count_value(row.get("priority_samples"))
            above = count_value(row.get("target_above_normal_samples"))
            if samples is None or above is None or above > samples:
                counts.append(None)
                boosted.append(None)
                ratios.append(None)
            else:
                counts.append(samples)
                boosted.append(above)
                ratios.append(above / samples if samples else None)
        observations[arm] = {
            "prelaunch_system_cpu_pct": metric([number(row.get("prelaunch_system_cpu_pct"), 0, 100)
                                                for row in rows], total),
            "system_cpu_pct": metric([number(row.get("system_cpu_pct"), 0, 100)
                                      for row in rows], total),
            "priority_samples": metric(counts, total),
            "target_above_normal_samples": metric(boosted, total),
            "target_above_normal_sample_ratio": metric(ratios, total),
            "trials_with_valid_priority_samples": sum(value is not None for value in ratios),
            "trials_observed_above_normal": (sum(value is not None and value > 0 for value in ratios)
                                             if any(value is not None for value in ratios) else None),
        }
    return observations

def timeline_observation(row, clock, source="startup_timeline"):
    """Bounded same-original-process observations, never a causal trace."""
    if source not in ("startup_timeline", "priority_cpu_timeline"):
        raise ValueError("Unsupported timeline source")
    raw = row.get(source)
    end = number(row.get(clock), .001, MAX_MS)
    if not isinstance(raw, list) or not 1 <= len(raw) <= MAX_TIMELINE_SAMPLES or end is None:
        return None
    samples = []
    for item in raw:
        if not isinstance(item, dict):
            return None
        stamp = number(item.get("ms"), 0, end)
        # Keep acquisition order: never bridge missing/invalid timestamps
        # or reorder stale samples to make an invented interval.
        if stamp is None or (samples and stamp <= samples[-1][0]):
            return None
        # Synthetic process-exit observations contain only cumulative CPU
        # and priority. Do not invent I/O or memory values or combine the
        # sampling streams with Adobe's separate readiness timeline.
        if source == "priority_cpu_timeline":
            samples.append((stamp, {"cpu_ms": number(item.get("cpu_ms")),
                                   "read_mib": None, "write_mib": None}, None, None))
        else:
            samples.append((stamp, counters(item, "process_counters"),
                            number(item.get("private_mib")), number(item.get("working_set_mib"))))
    gaps = []
    cpu_intervals = []
    read_deltas, write_deltas = [], []
    zero_streak = longest = 0.0
    for previous, current in zip(samples, samples[1:]):
        gap = current[0] - previous[0]
        if gap > MAX_OBSERVED_GAP_MS:
            gaps.append(gap)
            zero_streak = 0.0
            continue
        delta = delta_counters(current[1], previous[1])
        if delta["cpu_ms"] is not None:
            cpu_intervals.append((gap, delta["cpu_ms"]))
            if delta["cpu_ms"] == 0:
                zero_streak += gap
                longest = max(longest, zero_streak)
            else:
                zero_streak = 0.0
        else:
            zero_streak = 0.0
        if delta["read_mib"] is not None:read_deltas.append(delta["read_mib"])
        if delta["write_mib"] is not None:write_deltas.append(delta["write_mib"])
    observed = math.fsum(gap for gap, _ in cpu_intervals)
    peak = lambda index: max((sample[index] for sample in samples if sample[index] is not None), default=None)
    return {
        "sample_count": len(samples),
        "first_sample_ms": samples[0][0],
        "last_sample_ms": samples[-1][0],
        "large_gap_count": len(gaps),
        "max_gap_ms": max((b[0]-a[0] for a,b in zip(samples,samples[1:])),default=None),
        "valid_cpu_intervals": len(cpu_intervals),
        "valid_read_intervals": len(read_deltas),
        "valid_write_intervals": len(write_deltas),
        "invalid_cpu_intervals": len(samples)-1-len(gaps)-len(cpu_intervals),
        "observed_cpu_interval_coverage_pct": 100 * observed / end if cpu_intervals else None,
        "observed_intervals_without_cpu_increment_ms": math.fsum(gap for gap,delta in cpu_intervals if delta==0) if cpu_intervals else None,
        "longest_observed_no_cpu_increment_ms": longest if cpu_intervals else None,
        "observed_cpu_increment_ms": math.fsum(delta for _,delta in cpu_intervals) if cpu_intervals else None,
        "observed_read_increment_mib": math.fsum(read_deltas) if read_deltas else None,
        "observed_write_increment_mib": math.fsum(write_deltas) if write_deltas else None,
        "peak_sampled_private_mib": peak(2),
        "peak_sampled_working_set_mib": peak(3),
    }


def summarize_timelines(arms, clock, source="startup_timeline"):
    # Older reports have no sparse timeline. Do not invent a zero result.
    result = {}
    for arm, rows in arms.items():
        if not any(source in row for row in rows):continue
        samples = [timeline_observation(row, clock, source) for row in rows]
        good = [sample for sample in samples if sample is not None]
        result[arm] = {
            "rows": len(rows),
            "valid_timelines": len(good),
            "missing_or_invalid_timelines": len(rows)-len(good),
            **({name: metric([sample[name] for sample in good],len(rows))
                for name in good[0]} if good else {}),
        }
    return result


def observed_prelaunch_balance(rows):
    # Recompute from raw per-trial samples: never accept a prepared summary
    # or assume that equal intended worker counts mean equal CPU load.
    if not any("prelaunch_system_cpu_pct" in row for row in rows):
        return {"status": "not_observed"}
    grouped = {}
    for row in rows:
        ident = pair_id(row.get("pair"))
        observed = number(row.get("prelaunch_system_cpu_pct"), 0, 100)
        if ident is None or observed is None:
            return {"status": "missing_or_invalid", "limit_pp": MAX_PRELAUNCH_SPREAD_PP}
        grouped.setdefault(ident, []).append(observed)
    if not grouped or any(len(values) < 2 for values in grouped.values()):
        return {"status": "incomplete_pairs", "limit_pp": MAX_PRELAUNCH_SPREAD_PP}
    spread = max(max(values) - min(values) for values in grouped.values())
    return {"status": "within_limit" if spread <= MAX_PRELAUNCH_SPREAD_PP else "unbalanced",
            "max_spread_pp": round(spread, 6), "limit_pp": MAX_PRELAUNCH_SPREAD_PP}


def cache_budget_evidence(arms, budget, strategy, pilot):
    """Independently verify declared fixed-budget cache evidence, not stored summaries."""
    cache_arms={"baseline","warm","sequential","coverage","image-sections"}
    if not set(arms) <= cache_arms or not (set(arms)-{"baseline"}):
        return {"status":"not_applicable"}
    if budget is None:
        return {"status":"not_declared"}
    if type(budget) is not int or budget not in (16,32,64):
        return {"status":"invalid"}
    limit=budget*1024*1024
    invalid=0
    reduced=0
    for arm,rows in arms.items():
        for row in rows:
            prep=row.get("preparation")
            if arm=="baseline":
                if prep is not None or number(row.get("warm_ms"),0,MAX_MS)!=0:invalid+=1
                continue
            expected=strategy if arm=="warm" else arm
            if not isinstance(prep,dict) or expected not in ("sequential","coverage","image-sections"):
                invalid+=1;continue
            files,read,effective=(prep.get(k) for k in ("files","bytes_read","effective_budget_bytes"))
            sec_count,sec_bytes=prep.get("section_modules",0),prep.get("section_bytes",0)
            stop=prep.get("stop")
            if (any(type(x) is not int for x in (files,read,effective,sec_count,sec_bytes))
                    or not 1<=files<=64 or not 0<read<=effective<=limit
                    or prep.get("strategy")!=expected or stop not in ("Complete","Budget","Deadline")
                    or (stop=="Budget" and read!=effective)
                    or number(prep.get("elapsed_ms"),0,60000) is None
                    or number(row.get("warm_ms"),0,MAX_MS) is None
                    or not 0<=sec_count<=files or not 0<=sec_bytes<=read
                    or (expected=="image-sections" and not (sec_count and sec_bytes))
                    or (expected!="image-sections" and (sec_count or sec_bytes))):
                invalid+=1;continue
            if effective!=limit:reduced+=1
    return {"status":"invalid" if invalid else "reduced_diagnostic_only" if reduced and pilot
            else "reduced_budget" if reduced else "verified_full_budget",
            "requested_mib":budget,"invalid_rows":invalid,"reduced_rows":reduced}


def analyze_group(clock, rows, declared_pairs, ordinal, group_status, parent_status, pressure, roster,
                  cache_budget=None, cache_strategy=None):
    arms = {}
    phases = {}
    unknown = 0
    unclosed=any("closed_normally" in row and row["closed_normally"] is not True for row in rows)
    for row in rows:
        arm = row_arm(row)
        if arm is None:
            unknown += 1
            continue
        arms.setdefault(arm, []).append(row)
        for label, wall, values in phase(row, arm, clock):
            phases.setdefault(label, []).append((wall, values))
    comparisons = {}
    for left, right in (("normal", "standby"), ("off", "on"), ("off", "original"), ("off", "candidate"),
                        ("original", "candidate"), ("baseline", "warm"), ("baseline", "sequential"),
                        ("baseline", "coverage"), ("sequential", "coverage"),
                        ("baseline", "image-sections"), ("coverage", "image-sections")):
        if left in arms and right in arms:
            comparisons[left + "_vs_" + right] = compare(
                arms[left], arms[right], clock, clock, declared_pairs)
    if "normal" in arms and "standby" in arms and clock == "ready_ms":
        comparisons["normal_vs_standby_all_in"] = compare(
            arms["normal"], arms["standby"], "ready_ms", "standby_all_in", declared_pairs)
    for left,right in (("baseline","warm"),("baseline","sequential"),("baseline","coverage"),("sequential","coverage"),
                       ("baseline","image-sections"),("coverage","image-sections")):
        if left in arms and right in arms:
            comparisons[left+"_vs_"+right+"_all_in"]=compare(arms[left],arms[right],"total_ms","total_ms",declared_pairs)
    # A missing arm in a declared three-arm run must not leave the faster
    # surviving subset looking like the full experiment.
    arm_pairs = [[pair_id(row.get("pair")) for row in arm_rows]
                 for arm_rows in arms.values()]
    complete_arms = not comparisons or (
        len(arm_pairs) >= 2 and all(
            None not in ids and len(ids) == len(set(ids)) and
            set(ids) == set(arm_pairs[0]) and
            (declared_pairs is None or len(ids) == declared_pairs)
            for ids in arm_pairs
        )
    )
    # Observed rows alone cannot reveal an omitted entire arm. New reports
    # declare their fixed roster; a missing/extra arm or invalid declaration
    # invalidates all surviving comparisons, even if those pairs match.
    roster_status = "not_declared" if roster is None else (
        "complete" if roster and set(arms) == set(roster) and declared_pairs is not None
        and all(set(ids) == set(range(declared_pairs)) for ids in arm_pairs)
        else "missing_or_invalid")
    if roster_status == "missing_or_invalid":
        complete_arms = False
    if comparisons and not complete_arms:
        comparisons = {key: {"status": "unknown_incomplete_or_invalid_pairs"}
                       for key in comparisons}
    load_balance = observed_prelaunch_balance(rows)
    if comparisons and complete_arms and load_balance["status"] not in ("not_observed", "within_limit"):
        comparisons = {key: {"status": "unknown_unbalanced_or_missing_prelaunch_cpu"}
                       for key in comparisons}
    pressure_setup=pressure_setup_status(rows)
    if comparisons and pressure_setup=="invalid":
        comparisons={key:{"status":"unknown_invalid_pressure_setup"} for key in comparisons}
    cache_gate=cache_budget_evidence(arms,cache_budget,cache_strategy,parent_status=="pilot" or group_status=="pilot")
    if comparisons and cache_gate["status"] in ("invalid","reduced_budget"):
        comparisons={key:{"status":"unknown_invalid_or_reduced_cache_budget"} for key in comparisons}
    if unknown or unclosed or parent_status in ("in_progress", "incomplete", "failed", "cancelled", "invalid") or group_status in ("in_progress", "incomplete", "failed", "cancelled", "invalid"):
        # Full-run provenance matters: a fully matched subset of an
        # interrupted run is still not a complete comparative experiment.
        comparisons = {key: {"status": "unknown_incomplete_or_unclassified_source"}
                       for key in comparisons}
    if parent_status=="pilot" or group_status=="pilot":
        comparisons={key:{"status":"diagnostic_pilot_only"} for key in comparisons}
    stats = summarize_phases(phases)
    event=rows[0].get("readiness_event")
    return {
        "group": ordinal,
        "clock_field": clock,
        "readiness_event": event if event in ("application-window","photoshop-document") else "not_declared",
        "source_status": group_status,
        "pressure_level": pressure,
        "prelaunch_load_balance": load_balance,
        "cache_budget_evidence": cache_gate,
        "rows": len(rows),
        "unknown_or_conflicting_arm_rows": unknown,
        "declared_pairs": declared_pairs,
        "arm_roster_status": roster_status,
        "expected_arms": list(roster) if roster else None,
        "phases": stats,
        "observations_by_arm": summarize_observations(arms),
        "sparse_timeline_by_arm": summarize_timelines(arms, clock),
        "synthetic_cpu_timeline_by_arm": summarize_timelines(arms, clock, "priority_cpu_timeline"),
        "comparisons": comparisons,
        **({"monitor_telemetry_by_arm":summarize_monitor(arms)}
           if any("monitor_telemetry" in row for row in rows) else {}),
        **({"pressure_setup_status":pressure_setup} if pressure_setup!="not_declared" else {}),
        "causal_bottleneck": "unknown",
    }


def transition_summary(report):
    """Retain separately labelled, unpaired transition observations."""
    rows=report.get("transition_probes",[])
    if not isinstance(rows,list):return {"rows":0,"invalid":1,"wall_ms":metric([],0)}
    if len(rows)>MAX_ROWS:raise ValueError("Too many transition probes.")
    valid=[r for r in rows if isinstance(r,dict) and r.get("kind")=="first-loaded-transition"
           and row_arm(r)=="off" and number(r.get("wall_ms"),.001,MAX_MS) is not None]
    return {
        "rows":len(rows),"invalid":len(rows)-len(valid),
        "wall_ms":metric([number(r.get("wall_ms"),.001,MAX_MS) for r in valid],len(rows)),
        "process_lifetime_ms":metric([number(r.get("process_lifetime_ms"),.001,MAX_MS) for r in valid],len(rows)),
        "observations_by_arm":summarize_observations({"off":valid}) if valid else {},
        "synthetic_cpu_timeline_by_arm":summarize_timelines({"off":valid},"wall_ms","priority_cpu_timeline") if valid else {},
    }


def analyze(report):
    if not isinstance(report, dict):
        raise ValueError("Expected a JSON report object.")
    source_kind, groups, count, discarded = raw_groups(report)
    source_status = declared_status(report)
    transitions=transition_summary(report)
    if count+transitions["rows"]>MAX_ROWS:raise ValueError("Too many raw measurements.")
    evidence = [analyze_group(clock, rows, pairs, i, status, source_status, pressure, roster, budget, strategy)
                for i, (clock, rows, pairs, status, pressure, roster,budget,strategy) in enumerate(groups, 1)]
    # A discarded raw row or block may be a failed or omitted trial.
    # Do not advertise favorable paired percentages from the surviving
    # subset even when its declared pair counts happen to match.
    if discarded or transitions["invalid"]:
        for group in evidence:
            group["comparisons"] = {
                key: value if value["status"] == "diagnostic_pilot_only"
                else {"status": "unknown_incomplete_or_unclassified_source"}
                for key, value in group["comparisons"].items()
            }
    valid_timing = any(phase["elapsed_ms"]["samples"] for group in evidence
                       for phase in group["phases"].values())
    if not evidence:
        evidence_status = "unknown_no_raw_measurements"
    elif not valid_timing:
        evidence_status = "unknown_no_valid_timings"
    elif source_status=="pilot":
        evidence_status="diagnostic_pilot_only"
    elif source_status in ("in_progress", "incomplete", "failed", "cancelled", "invalid") or discarded or transitions["invalid"] or any(
            group["unknown_or_conflicting_arm_rows"] or group["arm_roster_status"] == "missing_or_invalid" or group["source_status"] in
            ("in_progress", "incomplete", "failed", "cancelled", "invalid") or
            any(phase["elapsed_ms"]["missing_or_invalid"] for phase in group["phases"].values()) or
            any(value["status"] != "descriptive_only" for value in group["comparisons"].values())
            for group in evidence):
        evidence_status = "partial_or_invalid_measurements"
    else:
        evidence_status = "raw_measurements_available"
    return {
        "analyzer_schema_version": 1,
        "source_shape": source_kind,
        "source_status": source_status,
        "raw_rows": count,
        "unpaired_transition_probes": transitions,
        "discarded_records_or_blocks": discarded,
        "evidence_status": evidence_status,
        "groups": evidence,
        "causal_bottleneck": "unknown",
        "interpretation_limits": DISCLAIMER,
        "recommended_next_evidence": FOLLOW_UP,
    }


def unique_keys(items):
    result = {}
    for key, value in items:
        if key in result:
            raise ValueError("Duplicate JSON object key.")
        result[key] = value
    return result


def bad_constant(_):
    raise ValueError("Non-finite JSON constant.")


def read_report(path):
    if not path.is_file():
        raise ValueError("Report must be a regular file.")
    with path.open("rb") as stream:
        data = stream.read(MAX_BYTES + 1)
    if len(data) > MAX_BYTES:
        raise ValueError("Report exceeds the 16 MiB analyzer limit.")
    return json.loads(data, object_pairs_hook=unique_keys, parse_constant=bad_constant)


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("report", type=Path, help="Local raw benchmark JSON")
    parser.add_argument("--output", type=Path, help="Create a new sanitized summary JSON file")
    args = parser.parse_args(argv)
    try:
        # Never copy untrusted labels, arbitrary metadata, exception detail,
        # file paths, executable hashes or raw sample values into exported JSON.
        result = analyze(read_report(args.report))
        encoded = json.dumps(result, indent=2, allow_nan=False) + "\n"
        if args.output:
            with args.output.open("x", encoding="utf-8") as stream:
                stream.write(encoded)
        else:
            sys.stdout.write(encoded)
    except (OSError, UnicodeError, ValueError, RecursionError, OverflowError):
        print("Startup Analyzer could not read or write a valid bounded report. "
              "Use an existing input and a new output file.", file=sys.stderr)
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main())
