#!/usr/bin/env python3
"""Pair the PlotQ and Agg performance arms and write `performance/summary.json`.

The two arms do not share an endpoint:
  * PlotQ reports `frame_cpu_ns` (model update + prepare + encode + submit, with
    readback excluded) and `frame_completion_ns` (submit to
    `wait_for_last_draw`, which is the GPU finishing);
  * Agg reports one number, the wall time of `FigureCanvasAgg.draw()`.

Agg has no submit/completion split, so the only honest pairing is
`Agg draw()` against PlotQ `frame_completion_ns`: both answer "how long until the
frame's pixels exist". `frame_cpu_ns` is reported alongside, never divided
against Agg.

PlotQ rounds are paired AB/BA, so each workload has 5 rounds of 200 frames.
The ratio is computed per round as `agg_p50 / gx_p50` and then reported as the
median of the per-round ratios, with the per-round numbers kept.

Usage:

    python pair_perf.py --gx <performance dir> --agg <same dir> --out <summary.json>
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


def load_gx(path: Path) -> dict[tuple[str, str, int], list[int]]:
    """Group PlotQ samples by (scene, workload, round) -> frame_completion_ns."""
    grouped: dict[tuple[str, str, int], list[int]] = {}
    cpu: dict[tuple[str, str, int], list[int]] = {}
    for line in path.read_text(encoding="utf-8").splitlines():
        if not line.strip():
            continue
        row = json.loads(line)
        key = (row["scene"], row["workload"], int(row["round"]))
        grouped.setdefault(key, []).append(int(row["frame_completion_ns"]))
        cpu.setdefault(key, []).append(int(row["frame_cpu_ns"]))
    return grouped, cpu


def load_agg(path: Path) -> dict[tuple[str, str], list[int]]:
    grouped: dict[tuple[str, str], list[int]] = {}
    for line in path.read_text(encoding="utf-8").splitlines():
        if not line.strip():
            continue
        row = json.loads(line)
        grouped.setdefault((row["scene"], row["workload"]), []).append(
            int(row["frame_cpu_ns"])
        )
    return grouped


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--gx", type=Path, required=True)
    parser.add_argument("--agg", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()

    gx_completion, gx_cpu = load_gx(args.gx / "raw.jsonl")
    agg_draw = load_agg(args.agg / "agg-raw.jsonl")

    scenes: dict[tuple[str, str], dict] = {}
    for (scene, workload, round_index), samples in sorted(gx_completion.items()):
        key = (scene, workload)
        entry = scenes.setdefault(
            key, {"scene": scene, "workload": workload, "rounds": []}
        )
        agg_samples = agg_draw.get(key, [])
        gx_p50 = percentile(samples, 0.5)
        gx_cpu_p50 = percentile(gx_cpu[(scene, workload, round_index)], 0.5)
        agg_p50 = percentile(agg_samples, 0.5)
        entry["rounds"].append(
            {
                "round": round_index,
                "frames": len(samples),
                "gx_completion_p50_ns": gx_p50,
                "gx_completion_p95_ns": percentile(samples, 0.95),
                "gx_cpu_p50_ns": gx_cpu_p50,
                "agg_draw_p50_ns": agg_p50,
                "agg_over_gx_completion": (
                    agg_p50 / gx_p50 if gx_p50 else None
                ),
            }
        )

    summary = []
    for (scene, workload), entry in sorted(scenes.items()):
        ratios = [
            item["agg_over_gx_completion"]
            for item in entry["rounds"]
            if item["agg_over_gx_completion"] is not None
        ]
        summary.append(
            {
                "scene": scene,
                "workload": workload,
                "rounds": len(entry["rounds"]),
                "frames_per_round": entry["rounds"][0]["frames"],
                "gx_completion_p50_ns": int(
                    statistics.median(
                        item["gx_completion_p50_ns"] for item in entry["rounds"]
                    )
                ),
                "gx_cpu_p50_ns": int(
                    statistics.median(
                        item["gx_cpu_p50_ns"] for item in entry["rounds"]
                    )
                ),
                "agg_draw_p50_ns": int(
                    statistics.median(
                        item["agg_draw_p50_ns"] for item in entry["rounds"]
                    )
                ),
                "agg_over_gx_completion_median": (
                    statistics.median(ratios) if ratios else None
                ),
                "agg_over_gx_completion_min": min(ratios) if ratios else None,
                "agg_over_gx_completion_max": max(ratios) if ratios else None,
                "per_round": entry["rounds"],
            }
        )

    document = {
        "endpoint_note": (
            "agg_over_gx_completion pairs Agg draw() wall time with PlotQ "
            "frame_completion_ns. gx_cpu_p50_ns is reported separately and is "
            "never divided against Agg because Agg has no submit/completion "
            "split."
        ),
        "gpu_ns_note": "gpu_ns is null in every PlotQ sample: the product exposes no timestamp query.",
        "throughput_note": (
            "Throughput is NOT_AVAILABLE: the product has no bounded in-flight "
            "queue with a public completion receipt, so frames/second cannot be "
            "attributed to one endpoint."
        ),
        "scenes": summary,
    }
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(document, indent=2) + "\n", encoding="utf-8")
    print(f"pair_perf: {len(summary)} scene/workload pairs -> {args.out}")
    for item in summary:
        ratio = item["agg_over_gx_completion_median"]
        label = f"{ratio:.2f}x" if ratio else "n/a"
        print(
            f"  {item['scene']:14s} {item['workload']:16s} "
            f"gx={item['gx_completion_p50_ns'] / 1e6:8.2f}ms "
            f"agg={item['agg_draw_p50_ns'] / 1e6:8.2f}ms  agg/gx={label}"
        )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
