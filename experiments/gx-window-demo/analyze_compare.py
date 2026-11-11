#!/usr/bin/env python3
"""RETIRED 2026-11-11: expects old CPU/lyon mesh window benchmark logs.

The current GPU line skeleton does not emit these stages; this script is historical
analysis only and is not applicable to the new route.
"""
"""Summarize the same-mesh old-readback versus new-present comparison."""

from __future__ import annotations

import json
import statistics
import sys
from pathlib import Path

STAGES = (
    "compare_update",
    "compare_geometry",
    "old_total",
    "old_draw",
    "old_readback_prepare",
    "old_readback_wait",
    "old_readback_copy",
    "old_cpu_no_wait",
    "new_active",
    "new_acquire",
    "new_present",
    "new_total_including_acquire",
    "old_total_minus_new_active",
    "old_cpu_no_wait_minus_new_active",
)


def parse(path: Path) -> dict:
    lines = path.read_text(encoding="utf-8").splitlines()
    started = False
    values = {}
    for line in lines:
        stripped = line.strip()
        if stripped.startswith("compare frames="):
            started = True
            continue
        if not started:
            continue
        parts = stripped.split()
        if len(parts) == 4 and parts[0] in STAGES:
            values[parts[0]] = {
                "p50": float(parts[1]),
                "p95": float(parts[2]),
                "max": float(parts[3]),
            }
    missing = set(STAGES).difference(values)
    if missing:
        raise SystemExit(f"{path.name}: missing {sorted(missing)}")
    return values


def main(run: Path) -> None:
    groups = {}
    for path in sorted((run / "raw").glob("compare-*.log")):
        points = int(path.name.split("-")[1])
        groups.setdefault(points, []).append(parse(path))
    if not groups:
        raise SystemExit("no compare logs")

    analysis = {
        "schema_version": 1,
        "run": str(run),
        "scope": "same-mesh old offscreen readback versus new window present",
        "note": "The readback path is test-only; the product present path performs no CPU readback.",
        "groups": {},
    }
    lines = [
        "# Same-mesh comparison: old readback versus new present",
        "",
        "Both paths use the same 1000x700 canvas, the same generated mesh, 4x MSAA",
        "and 300 measured frames. The old path is an offscreen test baseline that",
        "draws and reads back pixels; the product present path never reads back.",
        "`new_active` excludes `acquire`, which waits for Fifo/vsync.",
        "",
        "| Points | Old total p50/p95 | Old readback wait p50/p95 | New active p50/p95 | Old total - new active p50/p95 |",
        "|---:|---:|---:|---:|---:|",
    ]
    for points, runs in sorted(groups.items()):
        def median(key: str, percentile_key: str) -> float:
            return statistics.median(
                item[key][percentile_key] for item in runs
            )

        summary = {
            "runs": len(runs),
            "old_total_p50_ms": median("old_total", "p50"),
            "old_total_p95_ms": median("old_total", "p95"),
            "old_readback_wait_p50_ms": median("old_readback_wait", "p50"),
            "old_readback_wait_p95_ms": median("old_readback_wait", "p95"),
            "old_cpu_no_wait_p50_ms": median("old_cpu_no_wait", "p50"),
            "old_cpu_no_wait_p95_ms": median("old_cpu_no_wait", "p95"),
            "new_active_p50_ms": median("new_active", "p50"),
            "new_active_p95_ms": median("new_active", "p95"),
            "new_present_p50_ms": median("new_present", "p50"),
            "new_acquire_p50_ms": median("new_acquire", "p50"),
            "old_total_minus_new_active_p50_ms": median(
                "old_total_minus_new_active", "p50"
            ),
            "old_total_minus_new_active_p95_ms": median(
                "old_total_minus_new_active", "p95"
            ),
            "old_cpu_no_wait_minus_new_active_p50_ms": median(
                "old_cpu_no_wait_minus_new_active", "p50"
            ),
            "old_cpu_no_wait_minus_new_active_p95_ms": median(
                "old_cpu_no_wait_minus_new_active", "p95"
            ),
        }
        analysis["groups"][str(points)] = summary
        lines.append(
            "| {points} | {ot50:.3f}/{ot95:.3f} | {rw50:.3f}/{rw95:.3f} | "
            "{na50:.3f}/{na95:.3f} | {d50:.3f}/{d95:.3f} |".format(
                points=points,
                ot50=summary["old_total_p50_ms"],
                ot95=summary["old_total_p95_ms"],
                rw50=summary["old_readback_wait_p50_ms"],
                rw95=summary["old_readback_wait_p95_ms"],
                na50=summary["new_active_p50_ms"],
                na95=summary["new_active_p95_ms"],
                d50=summary["old_total_minus_new_active_p50_ms"],
                d95=summary["old_total_minus_new_active_p95_ms"],
            )
        )
    lines.extend(
        [
            "",
            "## Per-stage medians (ms)",
            "",
            "| Points | Old draw | Readback prepare | Readback wait | Readback copy | New pack+write+submit+present | New present |",
            "|---:|---:|---:|---:|---:|---:|---:|",
        ]
    )
    for points, runs in sorted(groups.items()):
        def med(stage: str) -> float:
            return statistics.median(item[stage]["p50"] for item in runs)

        lines.append(
            "| {points} | {draw:.3f} | {prep:.3f} | {wait:.3f} | {copy:.3f} | "
            "{active:.3f} | {present:.3f} |".format(
                points=points,
                draw=med("old_draw"),
                prep=med("old_readback_prepare"),
                wait=med("old_readback_wait"),
                copy=med("old_readback_copy"),
                active=med("new_active"),
                present=med("new_present"),
            )
        )
    lines.extend(
        [
            "",
            "## Reading",
            "",
            "- `old_total` is draw + readback prepare + readback wait + CPU copy.",
            "- `new_active` is pack + write + submit + present; it excludes the",
            "  Fifo/vsync `acquire` wait.",
            "- The old total minus new active is the CPU-relevant improvement.",
            "  Positive values mean the present path is faster for the same mesh.",
            "- `old_cpu_no_wait - new_active` removes the readback wait from the old",
            "  side; values near zero mean the remaining work is comparable and the",
            "  gain comes from removing the readback wait.",
            "- Both paths use the same mesh and canvas. The old path is a test-only",
            "  baseline; the product window path does not read back pixels.",
            "- Fifo still caps observed FPS at the display refresh; this table",
            "  measures CPU-relevant work, not FPS above 60.",
            "",
            "Formal tests: NOT_RUN. Diagnostic comparison only.",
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
        raise SystemExit("usage: analyze_compare.py <run-dir>")
    main(Path(sys.argv[1]))
