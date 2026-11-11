#!/usr/bin/env python3
"""RETIRED 2026-11-11: analyzes logs from the deleted gx-gpu-offscreen mesh target.

Historical analysis only; not applicable to the GPU line route.
"""
"""Paired A/A and A/B confirmation for the completion-wait probe.

A/A: split vs split, 5 alternating pairs, measures run-to-run noise.
A/B: split vs callback, 10 alternating pairs, tests whether the blocking
completion path owns the transient stall.

Reports paired p50/p95 differences, exact sign tests, bootstrap 95% CIs for the
median paired difference, and stage medians on each process's slowest 10%.
"""

from __future__ import annotations

import json
import math
import random
import statistics
import sys
from pathlib import Path

WORKLOADS = ("small", "dense")
AA_PAIRS = range(1, 6)
AB_PAIRS = range(1, 11)
THRESHOLDS = (2_000_000, 3_000_000)
BOOTSTRAP_ROUNDS = 10_000
BOOTSTRAP_SEED = 20261111
STAGES = (
    "update_ns",
    "geometry_ns",
    "draw_submit_ns",
    "pack_ns",
    "write_ns",
    "queue_submit_ns",
    "draw_wait_ns",
    "readback_prepare_ns",
    "readback_wait_ns",
    "readback_copy_ns",
    "total_ns",
)


def ms(value: float | None) -> str:
    return "n/a" if value is None else f"{value / 1_000_000:.3f}"


def median(values: list[float]) -> float:
    return statistics.median(values)


def p95(values: list[float]) -> float:
    ordered = sorted(values)
    return ordered[max(0, math.ceil(0.95 * len(ordered)) - 1)]


def sign_test(wins: int, losses: int) -> float:
    n = wins + losses
    if n == 0:
        return 1.0
    tail = sum(math.comb(n, i) for i in range(min(wins, losses) + 1)) / (2**n)
    return min(1.0, 2.0 * tail)


def bootstrap_median_ci(values: list[float]) -> tuple[float, float]:
    rng = random.Random(BOOTSTRAP_SEED)
    medians = []
    for _ in range(BOOTSTRAP_ROUNDS):
        sample = [values[rng.randrange(len(values))] for _ in range(len(values))]
        medians.append(median(sample))
    medians.sort()
    low = medians[int(0.025 * len(medians))]
    high = medians[min(len(medians) - 1, int(0.975 * len(medians)))]
    return low, high


def dominant_phase(sample: dict) -> str:
    candidates = (
        (sample.get("draw_wait_ns") or 0, "draw_wait"),
        (sample.get("readback_wait_ns") or 0, "readback_wait"),
        (sample.get("readback_copy_ns") or 0, "readback_copy"),
    )
    return max(candidates)[1]


def process_metrics(report: dict) -> dict:
    samples = report["samples_ns"]
    stages = report["stage_samples"]
    slow = sorted(stages, key=lambda sample: sample["total_ns"], reverse=True)[:4]
    stage_slow = {}
    for key in STAGES:
        values = [sample[key] for sample in slow if sample.get(key) is not None]
        stage_slow[key] = median(values) if values else None
    dominant = {"draw_wait": 0, "readback_wait": 0, "readback_copy": 0}
    for sample in slow:
        dominant[dominant_phase(sample)] += 1
    return {
        "p50_ns": median(samples),
        "p95_ns": p95(samples),
        "slow_counts": {
            str(threshold): sum(1 for value in samples if value > threshold)
            for threshold in THRESHOLDS
        },
        "stage_slow": stage_slow,
        "dominant_slow": dominant,
        "slow_frames": len(slow),
    }


def load(path: Path) -> dict:
    return json.loads(path.read_text(encoding="utf-8"))


def validate(reports: dict[str, list[dict]], workload: str) -> None:
    first = reports["all"][0]
    for report in reports["all"]:
        if report["input_sha256"] != first["input_sha256"]:
            raise SystemExit(f"input identity mismatch: {workload}")
        if report["frames_sha256"] != first["frames_sha256"]:
            raise SystemExit(f"frame identity mismatch: {workload}")
        if (
            report["verification_rgba_sha256"]
            != first["verification_rgba_sha256"]
        ):
            raise SystemExit(f"verification hash mismatch: {workload}")
        if len(report["samples_ns"]) != 40 or len(report["stage_samples"]) != 40:
            raise SystemExit(f"unexpected sample count: {workload}")


def main(run: Path) -> None:
    protocol = load(run / "protocol.json")
    order = {
        (entry["block"], entry["workload"], entry["pair"]): entry["order"]
        for entry in protocol["pairs"]
    }
    analysis = {
        "schema_version": 1,
        "run": str(run),
        "scope": "paired confirmation of the completion-wait stall",
        "bootstrap_rounds": BOOTSTRAP_ROUNDS,
        "bootstrap_seed": BOOTSTRAP_SEED,
        "thresholds_ns": list(THRESHOLDS),
        "workloads": {},
    }
    lines = [
        "# Paired wait-strategy confirmation",
        "",
        "Five A/A pairs (split vs split) and ten A/B pairs (split vs callback) per",
        "workload. Each process warms up 10 frames and records 40. Values are",
        "CPU wall-clock milliseconds. Positive paired difference means the second",
        "listed mode is faster.",
        "",
    ]
    for workload in WORKLOADS:
        aa_reports = []
        ab_reports = []
        all_reports = []
        for pair in AA_PAIRS:
            aa_reports.append(
                (
                    load(run / "raw" / f"aa-{workload}-{pair}-a.json"),
                    load(run / "raw" / f"aa-{workload}-{pair}-b.json"),
                )
            )
        for pair in AB_PAIRS:
            ab_reports.append(
                (
                    load(run / "raw" / f"ab-{workload}-{pair}-split.json"),
                    load(run / "raw" / f"ab-{workload}-{pair}-callback.json"),
                )
            )
        for a, b in aa_reports:
            all_reports.extend([a, b])
        for split, callback in ab_reports:
            all_reports.extend([split, callback])
        validate({"all": all_reports}, workload)

        aa_rows = []
        aa_diffs_p50 = []
        aa_diffs_p95 = []
        for pair, (a, b) in enumerate(aa_reports, start=1):
            ma = process_metrics(a)
            mb = process_metrics(b)
            diff_p50 = ma["p50_ns"] - mb["p50_ns"]
            diff_p95 = ma["p95_ns"] - mb["p95_ns"]
            aa_diffs_p50.append(diff_p50)
            aa_diffs_p95.append(diff_p95)
            aa_rows.append(
                {
                    "pair": pair,
                    "order": order.get(("aa", workload, pair), "unknown"),
                    "a_p50_ns": ma["p50_ns"],
                    "a_p95_ns": ma["p95_ns"],
                    "b_p50_ns": mb["p50_ns"],
                    "b_p95_ns": mb["p95_ns"],
                    "diff_p50_ns": diff_p50,
                    "diff_p95_ns": diff_p95,
                    "abs_diff_p95_ns": abs(diff_p95),
                }
            )

        ab_rows = []
        ab_diffs_p50 = []
        ab_diffs_p95 = []
        ab_diffs_slow2 = []
        ab_diffs_slow3 = []
        split_slow_stage = []
        callback_slow_stage = []
        split_dominant = {"draw_wait": 0, "readback_wait": 0, "readback_copy": 0}
        callback_dominant = {"draw_wait": 0, "readback_wait": 0, "readback_copy": 0}
        for pair, (split, callback) in enumerate(ab_reports, start=1):
            msplit = process_metrics(split)
            mcallback = process_metrics(callback)
            diff_p50 = msplit["p50_ns"] - mcallback["p50_ns"]
            diff_p95 = msplit["p95_ns"] - mcallback["p95_ns"]
            diff_slow2 = (
                msplit["slow_counts"][str(THRESHOLDS[0])]
                - mcallback["slow_counts"][str(THRESHOLDS[0])]
            )
            diff_slow3 = (
                msplit["slow_counts"][str(THRESHOLDS[1])]
                - mcallback["slow_counts"][str(THRESHOLDS[1])]
            )
            ab_diffs_p50.append(diff_p50)
            ab_diffs_p95.append(diff_p95)
            ab_diffs_slow2.append(diff_slow2)
            ab_diffs_slow3.append(diff_slow3)
            split_slow_stage.append(msplit["stage_slow"])
            callback_slow_stage.append(mcallback["stage_slow"])
            for key in split_dominant:
                split_dominant[key] += msplit["dominant_slow"][key]
                callback_dominant[key] += mcallback["dominant_slow"][key]
            ab_rows.append(
                {
                    "pair": pair,
                    "order": order.get(("ab", workload, pair), "unknown"),
                    "split_p50_ns": msplit["p50_ns"],
                    "split_p95_ns": msplit["p95_ns"],
                    "callback_p50_ns": mcallback["p50_ns"],
                    "callback_p95_ns": mcallback["p95_ns"],
                    "diff_p50_ns": diff_p50,
                    "diff_p95_ns": diff_p95,
                    "ratio_p95": (
                        msplit["p95_ns"] / mcallback["p95_ns"]
                        if mcallback["p95_ns"]
                        else None
                    ),
                    "diff_slow_2ms": diff_slow2,
                    "diff_slow_3ms": diff_slow3,
                }
            )

        aa_p95_a = [row["a_p95_ns"] for row in aa_rows]
        aa_p95_b = [row["b_p95_ns"] for row in aa_rows]
        aa_abs = [row["abs_diff_p95_ns"] for row in aa_rows]
        aa_wins = sum(1 for diff in aa_diffs_p95 if diff > 0)
        aa_losses = sum(1 for diff in aa_diffs_p95 if diff < 0)
        aa_ci = bootstrap_median_ci(aa_diffs_p95)

        ab_split_p95 = [row["split_p95_ns"] for row in ab_rows]
        ab_callback_p95 = [row["callback_p95_ns"] for row in ab_rows]
        ab_wins = sum(1 for diff in ab_diffs_p95 if diff > 0)
        ab_losses = sum(1 for diff in ab_diffs_p95 if diff < 0)
        ab_ci = bootstrap_median_ci(ab_diffs_p95)
        ab_p50_wins = sum(1 for diff in ab_diffs_p50 if diff > 0)
        ab_p50_losses = sum(1 for diff in ab_diffs_p50 if diff < 0)

        def stage_median(rows: list[dict], key: str) -> float | None:
            values = [row[key] for row in rows if row.get(key) is not None]
            return median(values) if values else None

        stage_sections = {}
        for key in STAGES:
            stage_sections[key] = {
                "split": stage_median(split_slow_stage, key),
                "callback": stage_median(callback_slow_stage, key),
            }

        analysis["workloads"][workload] = {
            "aa": {
                "rows": aa_rows,
                "median_a_p95_ns": median(aa_p95_a),
                "median_b_p95_ns": median(aa_p95_b),
                "median_abs_diff_p95_ns": median(aa_abs),
                "median_diff_p95_ns": median(aa_diffs_p95),
                "bootstrap_ci_median_diff_p95_ns": list(aa_ci),
                "wins_a": aa_wins,
                "wins_b": aa_losses,
                "sign_test_p": sign_test(aa_wins, aa_losses),
            },
            "ab": {
                "rows": ab_rows,
                "median_split_p95_ns": median(ab_split_p95),
                "median_callback_p95_ns": median(ab_callback_p95),
                "median_diff_p95_ns": median(ab_diffs_p95),
                "median_ratio_p95": median(
                    [
                        row["ratio_p95"]
                        for row in ab_rows
                        if row["ratio_p95"] is not None
                    ]
                ),
                "bootstrap_ci_median_diff_p95_ns": list(ab_ci),
                "wins_callback": ab_wins,
                "wins_split": ab_losses,
                "sign_test_p": sign_test(ab_wins, ab_losses),
                "median_diff_p50_ns": median(ab_diffs_p50),
                "wins_callback_p50": ab_p50_wins,
                "wins_split_p50": ab_p50_losses,
                "median_diff_slow_2ms": median(ab_diffs_slow2),
                "median_diff_slow_3ms": median(ab_diffs_slow3),
                "stage_slow": stage_sections,
                "dominant_slow": {
                    "split": split_dominant,
                    "callback": callback_dominant,
                },
            },
        }

        lines.extend(
            [
                f"## {workload}",
                "",
                "Verification: all A/A and A/B processes matched byte-for-byte "
                "(two frames each).",
                "",
                "### A/A noise baseline (split vs split)",
                "",
                "| Pair | Order | A p50 | A p95 | B p50 | B p95 | p95 diff |",
                "|---|---:|---:|---:|---:|---:|---:|",
            ]
        )
        for row in aa_rows:
            lines.append(
                "| {pair} | {order} | {ap50} | {ap95} | {bp50} | {bp95} | {diff:+.3f} |".format(
                    pair=row["pair"],
                    order=row["order"],
                    ap50=ms(row["a_p50_ns"]),
                    ap95=ms(row["a_p95_ns"]),
                    bp50=ms(row["b_p50_ns"]),
                    bp95=ms(row["b_p95_ns"]),
                    diff=row["diff_p95_ns"] / 1_000_000,
                )
            )
        lines.extend(
            [
                "",
                "A/A median p95: {:.3f} vs {:.3f} ms; median absolute p95 "
                "difference: {:.3f} ms; A wins/B wins: {}/{}; sign-test p = "
                "{:.3f}; bootstrap 95% CI of median difference: [{:.3f}, {:.3f}] ms.".format(
                    median(aa_p95_a) / 1_000_000,
                    median(aa_p95_b) / 1_000_000,
                    median(aa_abs) / 1_000_000,
                    aa_wins,
                    aa_losses,
                    sign_test(aa_wins, aa_losses),
                    aa_ci[0] / 1_000_000,
                    aa_ci[1] / 1_000_000,
                ),
                "",
                "### A/B split vs callback",
                "",
                "| Pair | Order | Split p50 | Split p95 | Callback p50 | Callback p95 | p95 diff | Ratio |",
                "|---|---:|---:|---:|---:|---:|---:|---:|",
            ]
        )
        for row in ab_rows:
            ratio = row["ratio_p95"]
            lines.append(
                "| {pair} | {order} | {sp50} | {sp95} | {cp50} | {cp95} | {diff:+.3f} | {ratio} |".format(
                    pair=row["pair"],
                    order=row["order"],
                    sp50=ms(row["split_p50_ns"]),
                    sp95=ms(row["split_p95_ns"]),
                    cp50=ms(row["callback_p50_ns"]),
                    cp95=ms(row["callback_p95_ns"]),
                    diff=row["diff_p95_ns"] / 1_000_000,
                    ratio="n/a" if ratio is None else f"{ratio:.3f}",
                )
            )
        lines.extend(
            [
                "",
                "A/B median p95: split {:.3f} ms, callback {:.3f} ms; median "
                "paired difference {:.3f} ms; median ratio {:.3f}; callback "
                "wins/split wins: {}/{}; sign-test p = {:.4f}; bootstrap 95% "
                "CI of median difference: [{:.3f}, {:.3f}] ms.".format(
                    median(ab_split_p95) / 1_000_000,
                    median(ab_callback_p95) / 1_000_000,
                    median(ab_diffs_p95) / 1_000_000,
                    median(
                        [
                            row["ratio_p95"]
                            for row in ab_rows
                            if row["ratio_p95"] is not None
                        ]
                    ),
                    ab_wins,
                    ab_losses,
                    sign_test(ab_wins, ab_losses),
                    ab_ci[0] / 1_000_000,
                    ab_ci[1] / 1_000_000,
                ),
                "A/B p50: callback wins/split wins {}/{}; median paired "
                "difference {:.3f} ms.".format(
                    ab_p50_wins,
                    ab_p50_losses,
                    median(ab_diffs_p50) / 1_000_000,
                ),
                "A/B slow-frame counts: median difference at >2 ms {:.1f} "
                "frames, at >3 ms {:.1f} frames (positive means callback has "
                "fewer).".format(
                    median(ab_diffs_slow2),
                    median(ab_diffs_slow3),
                ),
                "",
                "### Slow-frame stage medians",
                "",
                "| Stage | Split | Callback |",
                "|---|---:|---:|",
            ]
        )
        for key in STAGES:
            lines.append(
                f"| {key} | {ms(stage_sections[key]['split'])} | "
                f"{ms(stage_sections[key]['callback'])} |"
            )
        lines.extend(
            [
                "",
                "Largest phase on slow frames: split draw/readback/copy "
                "{}/{}/{}; callback draw/readback/copy {}/{}/{}.".format(
                    split_dominant["draw_wait"],
                    split_dominant["readback_wait"],
                    split_dominant["readback_copy"],
                    callback_dominant["draw_wait"],
                    callback_dominant["readback_wait"],
                    callback_dominant["readback_copy"],
                ),
                "",
                "Interpretation limit: p95 is the 38th of 40 frames; ten pairs "
                "give a sign test with limited power. Compare A/B differences "
                "with the A/A noise floor before claiming an effect.",
                "",
            ]
        )
    analysis["summary_markdown"] = "\n".join(lines) + "\n"
    (run / "analysis.json").write_text(
        json.dumps(analysis, indent=2, ensure_ascii=False), encoding="utf-8"
    )
    (run / "summary.md").write_text(analysis["summary_markdown"], encoding="utf-8")
    print(analysis["summary_markdown"])


if __name__ == "__main__":
    if len(sys.argv) != 2:
        raise SystemExit("usage: analyze.py <run-dir>")
    main(Path(sys.argv[1]))
