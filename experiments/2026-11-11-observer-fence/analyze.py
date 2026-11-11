#!/usr/bin/env python3
"""RETIRED 2026-11-11: analyzes logs from the deleted gx-gpu-offscreen mesh target.

Historical analysis only; not applicable to the GPU line route.
"""
"""Confirm whether the completion stall is fence-signal or CPU-wake-up."""

from __future__ import annotations

import json
import math
import statistics
import sys
from pathlib import Path

WORKLOADS = ("small", "dense")
PROCESSES = range(1, 6)
SLOW_FRACTION = 0.10
WAKE_GAP_LIMIT_NS = 500_000
MIN_POLLS = 10


def ms(value: float | None) -> str:
    return "n/a" if value is None else f"{value / 1_000_000:.3f}"


def median(values: list[float]) -> float:
    return statistics.median(values)


def p95(values: list[float]) -> float:
    ordered = sorted(values)
    return ordered[max(0, math.ceil(0.95 * len(ordered)) - 1)]


def load(path: Path) -> dict:
    return json.loads(path.read_text(encoding="utf-8"))


def process_metrics(report: dict) -> dict:
    samples = report["stage_samples"]
    slow = sorted(samples, key=lambda sample: sample["total_ns"], reverse=True)[:4]
    waits = [sample["draw_wait_ns"] for sample in slow]
    fires = [
        sample["observer_fire_ns"]
        for sample in slow
        if sample.get("observer_fire_ns") is not None
    ]
    gaps = [
        sample["wake_gap_ns"]
        for sample in slow
        if sample.get("wake_gap_ns") is not None
    ]
    polls = [
        sample["observer_polls"]
        for sample in slow
        if sample.get("observer_polls") is not None
    ]
    max_gaps = [
        sample["observer_max_gap_ns"]
        for sample in slow
        if sample.get("observer_max_gap_ns") is not None
    ]
    return {
        "wait_median_ns": median(waits),
        "wait_p95_ns": p95(waits),
        "wait_max_ns": max(waits),
        "fire_median_ns": median(fires),
        "fire_p95_ns": p95(fires),
        "fire_max_ns": max(fires),
        "gap_median_ns": median(gaps),
        "gap_max_ns": max(gaps),
        "polls_min": min(polls),
        "polls_median": median(polls),
        "max_poll_gap_ns": max(max_gaps),
        "slow_frames": len(slow),
        "large_gap_frames": sum(1 for gap in gaps if gap > WAKE_GAP_LIMIT_NS),
        "low_poll_frames": sum(1 for value in polls if value < MIN_POLLS),
    }


def main(run: Path) -> None:
    analysis = {
        "schema_version": 1,
        "run": str(run),
        "scope": "fence-callback versus main-thread wake-up",
        "wake_gap_limit_ns": WAKE_GAP_LIMIT_NS,
        "minimum_observer_polls": MIN_POLLS,
        "workloads": {},
    }
    lines = [
        "# Observer fence confirmation",
        "",
        "Five Release processes per workload. Each process warms up 10 frames and",
        "records 40. Slow frames are each process's slowest 10% by total time.",
        "The observer thread polls the same device and records when the completion",
        "callback fires. A large wake gap would mean CPU wake-up delay; a small gap",
        "with many polls means the fence signal itself is late.",
        "",
    ]
    for workload in WORKLOADS:
        reports = [
            load(run / "raw" / f"{workload}-{process}.json")
            for process in PROCESSES
        ]
        first = reports[0]
        for report in reports:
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
        metrics = [process_metrics(report) for report in reports]
        total_slow = sum(item["slow_frames"] for item in metrics)
        large_gap = sum(item["large_gap_frames"] for item in metrics)
        low_poll = sum(item["low_poll_frames"] for item in metrics)
        aggregate = {
            "wait_median_ns": median([item["wait_median_ns"] for item in metrics]),
            "wait_p95_ns": median([item["wait_p95_ns"] for item in metrics]),
            "wait_max_ns": max(item["wait_max_ns"] for item in metrics),
            "fire_median_ns": median([item["fire_median_ns"] for item in metrics]),
            "fire_p95_ns": median([item["fire_p95_ns"] for item in metrics]),
            "fire_max_ns": max(item["fire_max_ns"] for item in metrics),
            "gap_median_ns": median([item["gap_median_ns"] for item in metrics]),
            "gap_max_ns": max(item["gap_max_ns"] for item in metrics),
            "polls_min": min(item["polls_min"] for item in metrics),
            "polls_median": median([item["polls_median"] for item in metrics]),
            "max_poll_gap_ns": max(item["max_poll_gap_ns"] for item in metrics),
            "slow_frames": total_slow,
            "large_gap_frames": large_gap,
            "low_poll_frames": low_poll,
        }
        analysis["workloads"][workload] = {
            "aggregate": aggregate,
            "processes": [
                {"process": index, **item}
                for index, item in enumerate(metrics, start=1)
            ],
            "input_sha256": first["input_sha256"],
            "frames_sha256": first["frames_sha256"],
        }
        lines.extend(
            [
                f"## {workload}",
                "",
                "Verification: all processes matched byte-for-byte (two frames each).",
                "",
                "| Process | Wait med | Wait p95 | Wait max | Fire med | Fire p95 | Gap med | Gap max | Polls min | Max poll gap |",
                "|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|",
            ]
        )
        for index, item in enumerate(metrics, start=1):
            lines.append(
                "| {index} | {wmed} | {wp95} | {wmax} | {fmed} | {fp95} | "
                "{gmed} | {gmax} | {pmin} | {pgap} |".format(
                    index=index,
                    wmed=ms(item["wait_median_ns"]),
                    wp95=ms(item["wait_p95_ns"]),
                    wmax=ms(item["wait_max_ns"]),
                    fmed=ms(item["fire_median_ns"]),
                    fp95=ms(item["fire_p95_ns"]),
                    gmed=ms(item["gap_median_ns"]),
                    gmax=ms(item["gap_max_ns"]),
                    pmin=item["polls_min"],
                    pgap=ms(item["max_poll_gap_ns"]),
                )
            )
        lines.extend(
            [
                "",
                "Slow frames: {} total; wake gap > {:.3f} ms: {}; observer polls "
                "< {}: {}.".format(
                    total_slow,
                    WAKE_GAP_LIMIT_NS / 1_000_000,
                    large_gap,
                    MIN_POLLS,
                    low_poll,
                ),
                "Aggregate slow-frame medians: wait {:.3f} ms, fence fire {:.3f} "
                "ms, wake gap {:.3f} ms, polls min {:.0f}, max poll gap {:.3f} "
                "ms.".format(
                    aggregate["wait_median_ns"] / 1_000_000,
                    aggregate["fire_median_ns"] / 1_000_000,
                    aggregate["gap_median_ns"] / 1_000_000,
                    aggregate["polls_min"],
                    aggregate["max_poll_gap_ns"] / 1_000_000,
                ),
                "",
            ]
        )
    lines.extend(
        [
            "## Decision rule",
            "",
            "- Wake gap stays below the limit while observer polls remain high: "
            "CPU wake-up is not the cause; the fence completion signal is late.",
            "- Wake gap grows with wait while polls remain high: main-thread "
            "wake-up is late.",
            "- Polls collapse during the wait: the observer was blocked; the test "
            "is inconclusive.",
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
