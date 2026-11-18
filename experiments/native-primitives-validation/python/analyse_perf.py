#!/usr/bin/env python3
"""Turn the scheduler's per-round samples into the reportable speed table.

Only frames whose `input_sha` matched across arms are used, so every ratio
compares the same input rendered by both arms. The ratio is computed per round
from that round's medians, then reported as the median of the per-round ratios
with the min and max kept.

Usage:

    python analyse_perf.py --scheduled <dir>/scheduled --out <summary.json>
"""

from __future__ import annotations

import argparse
import json
import statistics
from pathlib import Path


def percentile(values: list[int], fraction: float) -> int:
    if not values:
        return 0
    ordered = sorted(values)
    index = min(int(round(fraction * (len(ordered) - 1))), len(ordered) - 1)
    return ordered[index]


def load(path: Path) -> dict[tuple[str, str, int], dict]:
    rows = {}
    for line in path.read_text(encoding="utf-8").splitlines():
        if not line.strip():
            continue
        row = json.loads(line)
        rows[(row["scene"], row["workload"], int(row["frame"]))] = row
    return rows


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--scheduled", required=True)
    parser.add_argument("--out", required=True)
    parser.add_argument("--rounds", type=int, default=5)
    args = parser.parse_args()

    scheduled = Path(args.scheduled)
    by_pair: dict[tuple[str, str], dict[int, dict]] = {}
    mismatches = 0

    for round_index in range(args.rounds):
        gx = load(scheduled / f"round{round_index}-gx" / "gx.jsonl")
        agg = load(scheduled / f"round{round_index}-agg" / "agg.jsonl")
        for key in sorted(set(gx) & set(agg)):
            if gx[key]["input_sha"] != agg[key]["input_sha"]:
                mismatches += 1
                continue
            scene, workload, _frame = key
            by_pair.setdefault((scene, workload), {}).setdefault(round_index, {})[
                "gx"
            ] = int(gx[key]["update_to_completion_ns"])
            by_pair[(scene, workload)][round_index]["agg"] = int(
                agg[key]["update_to_completion_ns"]
            )

    table = []
    for (scene, workload), rounds in sorted(by_pair.items()):
        per_round = []
        for round_index in sorted(rounds):
            samples = rounds[round_index]
            gx_ns = samples["gx"]
            agg_ns = samples["agg"]
            per_round.append(
                {
                    "round": round_index,
                    "gx_ns": gx_ns,
                    "agg_ns": agg_ns,
                    "ratio": agg_ns / gx_ns if gx_ns else None,
                }
            )
        ratios = [item["ratio"] for item in per_round if item["ratio"]]
        table.append(
            {
                "scene": scene,
                "workload": workload,
                "rounds": len(per_round),
                "ratio_median": statistics.median(ratios) if ratios else None,
                "ratio_min": min(ratios) if ratios else None,
                "ratio_max": max(ratios) if ratios else None,
                "per_round": per_round,
            }
        )

    summary = {
        "endpoint": "update_to_completion_ns",
        "pairing": "same input_sha, alternating arm order per round",
        "rounds": args.rounds,
        "digest_mismatches": mismatches,
        "scenes": table,
        "verdict": "PASS" if mismatches == 0 else "INPUT_MISMATCH",
    }
    out_path = Path(args.out)
    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_text(json.dumps(summary, indent=2), encoding="utf-8")

    print(f"analysis: {len(table)} scene/workload pairs, {mismatches} digest mismatches")
    for row in table:
        if row["ratio_median"] is None:
            continue
        print(
            f"{row['scene']:<14} {row['workload']:<12} "
            f"{row['ratio_median']:.2f}x "
            f"({row['ratio_min']:.2f}-{row['ratio_max']:.2f})"
        )
    return 0 if mismatches == 0 else 1


if __name__ == "__main__":
    raise SystemExit(main())
