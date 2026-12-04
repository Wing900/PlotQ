#!/usr/bin/env python3
"""RETIRED 2026-11-11: analyzes logs from the deleted gx-gpu-offscreen mesh target.

Historical analysis only; not applicable to the GPU line route.
"""
"""Separate draw-completion wait from readback wait for PlotQ stroke frames.

Input: a run directory containing raw/*.json produced by
`gx-gpu-offscreen diagnose` and `gx-gpu-offscreen diagnose-split`.

The two paths share the same executable, ordered input frames and verification
frames. The split path polls the draw submission before submitting the texture
copy, so `draw_wait_ns` no longer hides inside `readback_wait_ns`.

Attribution uses the split path's own slowest frames: only that path exposes
draw and readback as separate waits on a frame that is actually slow. A second
table samples the existing path's slow frame indices in the split path to test
whether those stalls reproduce for the same input frame.

All values are CPU wall-clock durations. `draw_wait_ns` includes queue
scheduling and any earlier outstanding GPU work; it is not a GPU timestamp.
"""

from __future__ import annotations

import json
import math
import statistics
import sys
from pathlib import Path

WORKLOADS = ("small", "dense")
PAIRS = range(1, 6)
MODES = {"existing": "diagnose", "split": "diagnose-split"}
STAGES = (
    "update_ns",
    "geometry_ns",
    "draw_submit_ns",
    "draw_wait_ns",
    "readback_prepare_ns",
    "readback_wait_ns",
    "readback_copy_ns",
)
MEASURED = STAGES + ("total_ns",)
SLOW_FRACTION = 0.10


def ms(ns: float | None) -> str:
    return "n/a" if ns is None else f"{ns / 1_000_000:.3f}"


def median(values: list[float]) -> float:
    return statistics.median(values)


def p95(values: list[float]) -> float:
    ordered = sorted(values)
    return ordered[max(0, math.ceil(0.95 * len(ordered)) - 1)]


def pearson(xs: list[float], ys: list[float]) -> float:
    mean_x = statistics.mean(xs)
    mean_y = statistics.mean(ys)
    covariance = sum(
        (x - mean_x) * (y - mean_y) for x, y in zip(xs, ys)
    ) / len(xs)
    return covariance / (statistics.pstdev(xs) * statistics.pstdev(ys))


def slow_indices(samples: list[dict]) -> list[int]:
    count = max(1, math.ceil(len(samples) * SLOW_FRACTION))
    return sorted(
        range(len(samples)),
        key=lambda index: samples[index]["total_ns"],
        reverse=True,
    )[:count]


def stage_median(samples: list[dict], indices: list[int], key: str) -> float | None:
    values = [
        samples[index][key]
        for index in indices
        if samples[index].get(key) is not None
    ]
    return median(values) if values else None


def stages_at(samples: list[dict], indices: list[int]) -> dict:
    return {key: stage_median(samples, indices, key) for key in MEASURED}


def wait_total(sample: dict) -> int:
    return sample["readback_wait_ns"] + (sample.get("draw_wait_ns") or 0)


def accounted(sample: dict) -> int:
    return sum(sample.get(key) or 0 for key in STAGES)


def dominant_phase(sample: dict) -> str:
    candidates = (
        (sample.get("draw_wait_ns") or 0, "draw_wait"),
        (sample["readback_wait_ns"], "readback_wait"),
        (sample["readback_copy_ns"], "readback_copy"),
    )
    return max(candidates)[1]


def pair_metrics(existing_report: dict, split_report: dict) -> dict:
    existing = existing_report["stage_samples"]
    split = split_report["stage_samples"]
    if len(existing) != len(split):
        raise SystemExit("existing and split sample counts differ")
    existing_slow = slow_indices(existing)
    split_slow = slow_indices(split)
    all_indices = list(range(len(existing)))
    dominant = {name: 0 for name in ("draw_wait", "readback_wait", "readback_copy")}
    for index in split_slow:
        dominant[dominant_phase(split[index])] += 1
    return {
        "existing_total_p50_ns": median([sample["total_ns"] for sample in existing]),
        "existing_total_p95_ns": p95([sample["total_ns"] for sample in existing]),
        "split_total_p50_ns": median([sample["total_ns"] for sample in split]),
        "split_total_p95_ns": p95([sample["total_ns"] for sample in split]),
        "existing_all": stages_at(existing, all_indices),
        "split_all": stages_at(split, all_indices),
        "existing_slow": stages_at(existing, existing_slow),
        "split_at_existing_slow": stages_at(split, existing_slow),
        "split_own_slow": stages_at(split, split_slow),
        "wait_total_existing_slow_ns": median(
            [wait_total(existing[index]) for index in existing_slow]
        ),
        "wait_total_split_at_existing_slow_ns": median(
            [wait_total(split[index]) for index in existing_slow]
        ),
        "wait_total_split_own_slow_ns": median(
            [wait_total(split[index]) for index in split_slow]
        ),
        "unaccounted_existing_slow_ns": median(
            [
                existing[index]["total_ns"] - accounted(existing[index])
                for index in existing_slow
            ]
        ),
        "unaccounted_split_at_existing_slow_ns": median(
            [
                split[index]["total_ns"] - accounted(split[index])
                for index in existing_slow
            ]
        ),
        "dominant_slow": dominant,
        "existing_slow_indices": existing_slow,
        "split_slow_indices": split_slow,
        "slow_overlap": len(set(existing_slow) & set(split_slow)),
        "slow_count": len(existing_slow),
    }


def aggregate(pairs: list[dict]) -> dict:
    result = {}
    scalar_keys = (
        "existing_total_p50_ns",
        "existing_total_p95_ns",
        "split_total_p50_ns",
        "split_total_p95_ns",
        "wait_total_existing_slow_ns",
        "wait_total_split_at_existing_slow_ns",
        "wait_total_split_own_slow_ns",
        "unaccounted_existing_slow_ns",
        "unaccounted_split_at_existing_slow_ns",
    )
    for key in scalar_keys:
        result[key] = median([pair[key] for pair in pairs])
    for section in (
        "existing_all",
        "split_all",
        "existing_slow",
        "split_at_existing_slow",
        "split_own_slow",
    ):
        result[section] = {}
        for stage in MEASURED:
            values = [
                pair[section][stage]
                for pair in pairs
                if pair[section][stage] is not None
            ]
            result[section][stage] = median(values) if values else None
    result["dominant_slow"] = {
        name: sum(pair["dominant_slow"][name] for pair in pairs)
        for name in ("draw_wait", "readback_wait", "readback_copy")
    }
    result["slow_frames"] = sum(pair["slow_count"] for pair in pairs)
    result["slow_overlap_frames"] = sum(pair["slow_overlap"] for pair in pairs)
    return result


def load(path: Path) -> dict:
    return json.loads(path.read_text(encoding="utf-8"))


def main(run: Path) -> None:
    protocol_path = run / "protocol.json"
    protocol = load(protocol_path) if protocol_path.is_file() else {}
    order = {
        (entry["workload"], entry["pair"]): entry["order"]
        for entry in protocol.get("pairs", [])
    }
    analysis = {
        "schema_version": 1,
        "run": str(run),
        "scope": "draw completion versus readback wait; CPU wall-clock only",
        "slow_fraction": SLOW_FRACTION,
        "attribution": "split-path slow frames separate draw from readback",
        "control": "existing-path slow frame indices sampled in the split path",
        "verification": {},
        "workloads": {},
    }
    lines = [
        "# Draw completion versus readback wait",
        "",
        "Five alternating Release process pairs per workload. Each process warms up",
        "10 frames and records 40. Values are CPU wall-clock milliseconds.",
        "The existing path waits once for draw plus readback; the split path polls",
        "the draw submission first, then polls the texture copy and map.",
        "",
    ]
    for workload in WORKLOADS:
        pair_rows = []
        pair_metrics_list = []
        existing_totals = []
        split_totals = []
        verification_ok = True
        for pair in PAIRS:
            reports = {
                label: load(run / "raw" / f"{workload}-{pair}-{mode}.json")
                for label, mode in MODES.items()
            }
            existing = reports["existing"]
            split = reports["split"]
            same_input = existing["input_sha256"] == split["input_sha256"]
            same_frames = existing["frames_sha256"] == split["frames_sha256"]
            same_hashes = (
                existing["verification_rgba_sha256"]
                == split["verification_rgba_sha256"]
            )
            verification_ok &= same_input and same_frames and same_hashes
            if not (same_input and same_frames and same_hashes):
                raise SystemExit(f"verification mismatch: {workload} pair {pair}")
            for report in (existing, split):
                if len(report["samples_ns"]) != 40 or len(report["stage_samples"]) != 40:
                    raise SystemExit(f"unexpected sample count: {workload} pair {pair}")
            metrics = pair_metrics(existing, split)
            pair_metrics_list.append(metrics)
            existing_totals.extend(
                sample["total_ns"] for sample in existing["stage_samples"]
            )
            split_totals.extend(
                sample["total_ns"] for sample in split["stage_samples"]
            )
            pair_rows.append(
                {
                    "pair": pair,
                    "order": order.get((workload, pair), "unknown"),
                    "existing_total_p50_ns": metrics["existing_total_p50_ns"],
                    "existing_total_p95_ns": metrics["existing_total_p95_ns"],
                    "split_total_p50_ns": metrics["split_total_p50_ns"],
                    "split_total_p95_ns": metrics["split_total_p95_ns"],
                    "existing_slow_indices": metrics["existing_slow_indices"],
                    "split_slow_indices": metrics["split_slow_indices"],
                    "slow_overlap": metrics["slow_overlap"],
                    "verification_rgba_sha256": existing["verification_rgba_sha256"],
                }
            )
        metrics = aggregate(pair_metrics_list)
        metrics["total_correlation"] = pearson(existing_totals, split_totals)
        analysis["verification"][workload] = {"pairs_matched": verification_ok}
        first = load(run / "raw" / f"{workload}-1-diagnose.json")
        analysis["workloads"][workload] = {
            "pairs": pair_rows,
            "aggregate": metrics,
            "input_sha256": first["input_sha256"],
            "frames_sha256": first["frames_sha256"],
            "identity": first["identity"],
        }
        lines.extend(
            [
                f"## {workload}",
                "",
                f"Verification: {len(pair_rows)}/{len(pair_rows)} pairs matched "
                "byte-for-byte (two frames per pair).",
                "",
                "| Pair | Order | Existing p50 | Existing p95 | Split p50 | Split p95 | Split p95 - existing p95 |",
                "|---|---:|---:|---:|---:|---:|---:|",
            ]
        )
        for row in pair_rows:
            lines.append(
                "| {pair} | {order} | {ep50} | {ep95} | {sp50} | {sp95} | {delta:+.3f} |".format(
                    pair=row["pair"],
                    order=row["order"],
                    ep50=ms(row["existing_total_p50_ns"]),
                    ep95=ms(row["existing_total_p95_ns"]),
                    sp50=ms(row["split_total_p50_ns"]),
                    sp95=ms(row["split_total_p95_ns"]),
                    delta=(
                        row["split_total_p95_ns"] - row["existing_total_p95_ns"]
                    )
                    / 1_000_000,
                )
            )
        lines.extend(
            [
                "",
                "Median of per-process p50: {:.3f} -> {:.3f} ms.".format(
                    metrics["existing_total_p50_ns"] / 1_000_000,
                    metrics["split_total_p50_ns"] / 1_000_000,
                ),
                "Median of per-process p95: {:.3f} -> {:.3f} ms.".format(
                    metrics["existing_total_p95_ns"] / 1_000_000,
                    metrics["split_total_p95_ns"] / 1_000_000,
                ),
                "",
                "### Split path's slowest 10% frames",
                "",
                "| Stage | Split |",
                "|---|---:|",
            ]
        )
        for stage in MEASURED:
            lines.append(f"| {stage} | {ms(metrics['split_own_slow'][stage])} |")
        lines.append(
            f"| wait_total | {ms(metrics['wait_total_split_own_slow_ns'])} |"
        )
        draw_wait = metrics["split_own_slow"]["draw_wait_ns"]
        readback_wait = metrics["split_own_slow"]["readback_wait_ns"]
        readback_copy = metrics["split_own_slow"]["readback_copy_ns"]
        combined = (draw_wait or 0) + (readback_wait or 0)
        draw_share = 100.0 * (draw_wait or 0) / combined if combined else 0.0
        dominant = metrics["dominant_slow"]
        lines.extend(
            [
                "",
                "On these frames, split median wait: draw {:.3f} ms, readback/map "
                "{:.3f} ms, pixel copy {:.3f} ms.".format(
                    (draw_wait or 0) / 1_000_000,
                    (readback_wait or 0) / 1_000_000,
                    (readback_copy or 0) / 1_000_000,
                ),
                "Draw wait accounts for {:.1f}% of draw + readback/map wait.".format(
                    draw_share
                ),
                "Largest phase per slow frame ({} frames): draw {}, "
                "readback/map {}, pixel copy {}.".format(
                    metrics["slow_frames"],
                    dominant["draw_wait"],
                    dominant["readback_wait"],
                    dominant["readback_copy"],
                ),
                "",
                "### Control: existing-path slow frames sampled in the split path",
                "",
                "| Stage | Existing | Split at same indices |",
                "|---|---:|---:|",
            ]
        )
        for stage in MEASURED + ("wait_total",):
            if stage == "wait_total":
                existing_value = metrics["wait_total_existing_slow_ns"]
                split_value = metrics["wait_total_split_at_existing_slow_ns"]
            else:
                existing_value = metrics["existing_slow"][stage]
                split_value = metrics["split_at_existing_slow"][stage]
            lines.append(f"| {stage} | {ms(existing_value)} | {ms(split_value)} |")
        lines.extend(
            [
                "",
                "Slow-frame indices overlap in {}/{} cases; per-frame total "
                "correlation is r = {:.2f}. The same input frame can be fast in "
                "the split process, so these slow frames are transient stalls "
                "rather than deterministic frame cost.".format(
                    metrics["slow_overlap_frames"],
                    metrics["slow_frames"],
                    metrics["total_correlation"],
                ),
                "Median unaccounted time on existing slow frames: existing "
                "{:.3f} ms, split {:.3f} ms.".format(
                    metrics["unaccounted_existing_slow_ns"] / 1_000_000,
                    metrics["unaccounted_split_at_existing_slow_ns"] / 1_000_000,
                ),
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
