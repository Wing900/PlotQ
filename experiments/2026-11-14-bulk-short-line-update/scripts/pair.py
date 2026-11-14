#!/usr/bin/env python3
"""Pair the five rounds of every arm and report the U3/C0 ratio.

The rounds alternate arm order, so a slow drift in machine state lands on both
arms instead of on whichever arm ran first. For every scene the script takes
each arm's median `total_ns` per round, computes `u3 / c0` per round, and
reports the median of those five ratios. The gate reads the median of the
five per-round ratios, never a ratio of two pooled medians.

Usage:
    python scripts/pair.py --dir output/<run-id>-bulk-short-line-update
"""

import argparse
import json
import statistics
import sys
from pathlib import Path

ARMS = ("c0", "u1", "u2", "u3")
ROUNDS = 5


def load_runs(root: Path) -> dict:
    """Return {(scene, arm, round): result} for every run record."""
    runs = {}
    for path in sorted((root / "runs").glob("*.json")):
        with path.open(encoding="utf-8") as handle:
            record = json.load(handle)
        key = (record["scene"], record["arm"], record["round"])
        runs[key] = record
    return runs


def scene_ids(runs: dict) -> list:
    return sorted({key[0] for key in runs})


def round_medians(runs: dict, scene: str, arm: str) -> list:
    """Median `total_ns` per round, in round order."""
    medians = []
    for round_index in range(ROUNDS):
        record = runs.get((scene, arm, round_index))
        if record is None:
            continue
        medians.append(statistics.median(record["samples_ns"]))
    return medians


def paired_ratios(runs: dict, scene: str, numerator: str, denominator: str) -> list:
    ratios = []
    for round_index in range(ROUNDS):
        num = runs.get((scene, numerator, round_index))
        den = runs.get((scene, denominator, round_index))
        if num is None or den is None:
            continue
        num_median = statistics.median(num["samples_ns"])
        den_median = statistics.median(den["samples_ns"])
        if den_median == 0:
            continue
        ratios.append(num_median / den_median)
    return ratios


def p95_ratios(runs: dict, scene: str, numerator: str, denominator: str) -> list:
    ratios = []
    for round_index in range(ROUNDS):
        num = runs.get((scene, numerator, round_index))
        den = runs.get((scene, denominator, round_index))
        if num is None or den is None:
            continue
        num_p95 = num["percentiles"]["p95"]
        den_p95 = den["percentiles"]["p95"]
        if den_p95 == 0:
            continue
        ratios.append(num_p95 / den_p95)
    return ratios


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--dir", required=True, help="experiment output directory")
    parser.add_argument("--out", help="write the summary JSON here")
    args = parser.parse_args()

    root = Path(args.dir)
    runs = load_runs(root)
    if not runs:
        print(f"no run records under {root / 'runs'}", file=sys.stderr)
        return 1

    rows = []
    for scene in scene_ids(runs):
        row = {"scene": scene}
        for arm in ARMS:
            medians = round_medians(runs, scene, arm)
            if medians:
                row[f"{arm}_p50_median_ns"] = statistics.median(medians)
        for arm in ("u1", "u2", "u3"):
            p50 = paired_ratios(runs, scene, arm, "c0")
            p95 = p95_ratios(runs, scene, arm, "c0")
            if p50:
                row[f"{arm}_p50_ratio_median"] = statistics.median(p50)
                row[f"{arm}_p50_ratio_rounds"] = [round(value, 4) for value in p50]
            if p95:
                row[f"{arm}_p95_ratio_median"] = statistics.median(p95)
                row[f"{arm}_p95_ratio_rounds"] = [round(value, 4) for value in p95]
        rows.append(row)

    for row in rows:
        ratio = row.get("u3_p50_ratio_median")
        verdict = "n/a"
        if ratio is not None:
            verdict = "GO" if ratio <= 0.50 else "NO_GO"
        print(f"{row['scene']:<44} u3/c0 p50={ratio!s:<8} {verdict}")

    summary = {"schema": "gx.bulk-short-line-update.summary/1", "rows": rows}
    if args.out:
        Path(args.out).write_text(json.dumps(summary, indent=2), encoding="utf-8")
    else:
        print(json.dumps(summary, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
