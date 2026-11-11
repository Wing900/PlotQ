#!/usr/bin/env python3
"""Aggregate independent axis-tick benchmark processes.

This script only summarizes existing JSON. It applies no performance threshold.
"""

from __future__ import annotations

import argparse
import json
import statistics
from pathlib import Path


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bench-dir", required=True)
    parser.add_argument("--output-dir", required=True)
    return parser.parse_args()


def load_round(path: Path) -> dict:
    return json.loads(path.read_text(encoding="utf-8"))


def summarize_workload(name: str, paths: list[Path]) -> dict:
    rounds = [load_round(path) for path in paths]
    if not rounds:
        raise SystemExit(f"no benchmark JSON for workload {name}")
    ranges = {int(item["input"]["ranges"]) for item in rounds}
    repetitions = {int(item["input"]["repetitions"]) for item in rounds}
    warmup = {int(item["input"]["warmup"]) for item in rounds}
    bins = {int(item["input"]["bins"]) for item in rounds}
    modes = {str(item["build_mode"]) for item in rounds}
    if len(ranges) != 1 or len(repetitions) != 1 or len(warmup) != 1 or len(bins) != 1:
        raise SystemExit(f"inconsistent inputs in workload {name}")
    range_count = ranges.pop()
    medians = [float(item["median_ns"]) for item in rounds]
    aggregate_median = statistics.median(medians)
    return {
        "workload": name,
        "build_modes": sorted(modes),
        "input": {
            "ranges": range_count,
            "repetitions": repetitions.pop(),
            "warmup": warmup.pop(),
            "bins": bins.pop(),
            "rounds": len(rounds),
        },
        "aggregate": {
            "median_of_round_medians_ns": aggregate_median,
            "median_of_round_p95_ns": statistics.median(
                float(item["p95_ns"]) for item in rounds
            ),
            "median_of_round_p99_ns": statistics.median(
                float(item["p99_ns"]) for item in rounds
            ),
            "min_round_median_ns": min(medians),
            "max_round_median_ns": max(medians),
            "ns_per_range_median": aggregate_median / range_count,
            "throughput_ranges_per_second": range_count * 1e9 / aggregate_median,
        },
        "rounds": [
            {
                "file": path.name,
                "build_mode": item["build_mode"],
                "median_ns": item["median_ns"],
                "p95_ns": item["p95_ns"],
                "p99_ns": item["p99_ns"],
                "min_ns": item["min_ns"],
                "max_ns": item["max_ns"],
                "ns_per_range_median": item["ns_per_range_median"],
                "checksum": item["checksum"],
            }
            for path, item in zip(paths, rounds)
        ],
    }


def main() -> int:
    args = parse_args()
    bench_dir = Path(args.bench_dir)
    output_dir = Path(args.output_dir)
    output_dir.mkdir(parents=True, exist_ok=True)

    workloads = []
    for directory in sorted(path for path in bench_dir.iterdir() if path.is_dir()):
        paths = sorted(directory.glob("*.json"))
        if paths:
            workloads.append(summarize_workload(directory.name, paths))
    if not workloads:
        raise SystemExit(f"no workload directories under {bench_dir}")

    report = {
        "schema_version": 1,
        "status": "MEASURED_NOT_EVALUATED",
        "threshold": None,
        "timed_operations": ["AutoLocator::tick_values", "ScalarFormatter::format"],
        "excluded": [
            "process startup",
            "range construction",
            "locator/formatter construction",
            "JSON output",
            "file I/O",
        ],
        "workloads": workloads,
        "note": "No performance PASS/FAIL; thresholds are not frozen.",
    }
    json_path = output_dir / "benchmark-summary.json"
    json_path.write_text(
        json.dumps(report, indent=2, ensure_ascii=False) + "\n",
        encoding="utf-8",
    )

    lines = [
        "# Axis tick microbenchmark",
        "",
        "- Status: `MEASURED_NOT_EVALUATED`",
        "- Threshold: none",
        "- Timed: `AutoLocator::tick_values` + `ScalarFormatter::format`",
        "- Excluded: startup, input construction, object construction, JSON/file I/O",
        "",
        "| workload | ranges | rounds | build | median of round p50 | p95 | p99 | ns/range | ranges/s |",
        "|---|---:|---:|---|---:|---:|---:|---:|---:|",
    ]
    for workload in workloads:
        aggregate = workload["aggregate"]
        lines.append(
            "| {name} | {ranges} | {rounds} | {build} | {p50:.3f} ms | {p95:.3f} ms | {p99:.3f} ms | {per:.3f} µs | {throughput:.0f} |".format(
                name=workload["workload"],
                ranges=workload["input"]["ranges"],
                rounds=workload["input"]["rounds"],
                build=",".join(workload["build_modes"]),
                p50=aggregate["median_of_round_medians_ns"] / 1e6,
                p95=aggregate["median_of_round_p95_ns"] / 1e6,
                p99=aggregate["median_of_round_p99_ns"] / 1e6,
                per=aggregate["ns_per_range_median"] / 1e3,
                throughput=aggregate["throughput_ranges_per_second"],
            )
        )
    lines.extend(
        [
            "",
            "No performance PASS/FAIL is assigned. This is a CPU locator+formatter microbenchmark, not a complete frame, text layout, or GPU measurement.",
            "",
        ]
    )
    (output_dir / "benchmark-summary.md").write_text("\n".join(lines), encoding="utf-8")
    print(f"wrote {json_path} and {output_dir / 'benchmark-summary.md'}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
