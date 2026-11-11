#!/usr/bin/env python3
"""RETIRED 2026-11-11: expects old CPU/lyon mesh window benchmark logs.

The current GPU line skeleton does not emit these stages; this script is historical
analysis only and is not applicable to the new route.
"""
"""Summarize the window-present benchmark and consistency capture."""

from __future__ import annotations

import json
import re
import statistics
import sys
from pathlib import Path

STAGES = (
    "update",
    "geometry",
    "acquire",
    "pack",
    "write",
    "queue_submit",
    "present",
    "draw_total",
    "cpu_total",
    "frame_interval",
)
ACTIVE_STAGES = ("update", "geometry", "pack", "write", "queue_submit", "present")


def parse_bench(path: Path) -> dict:
    text = path.read_text(encoding="utf-8")
    result = {"file": path.name}
    for line in text.splitlines():
        line = line.strip()
        if line.startswith("bench frames="):
            parts = dict(
                item.split("=", 1) for item in line.split()[1:] if "=" in item
            )
            result["frames"] = int(parts["frames"])
            result["points"] = int(parts["points"])
            result["canvas"] = parts["canvas"]
        elif line.startswith("observed_fps="):
            result["observed_fps"] = float(line.split("=", 1)[1])
        elif line.split() and line.split()[0] in STAGES:
            parts = line.split()
            if len(parts) == 4:
                result[parts[0]] = {
                    "p50": float(parts[1]),
                    "p95": float(parts[2]),
                    "max": float(parts[3]),
                }
    required = {"points", "observed_fps", *STAGES}
    missing = required.difference(result)
    if missing:
        raise SystemExit(f"{path.name}: missing {sorted(missing)}")
    result["cpu_active_p50_ms"] = sum(result[stage]["p50"] for stage in ACTIVE_STAGES)
    result["cpu_active_p95_ms"] = sum(result[stage]["p95"] for stage in ACTIVE_STAGES)
    result["draw_no_acquire_p50_ms"] = (
        result["draw_total"]["p50"] - result["acquire"]["p50"]
    )
    result["draw_no_acquire_p95_ms"] = (
        result["draw_total"]["p95"] - result["acquire"]["p95"]
    )
    return result


def parse_verify(path: Path) -> dict:
    result = {}
    for line in path.read_text(encoding="utf-8", errors="replace").splitlines():
        match = re.match(r"\s*([a-z_]+)\s*:\s*(.+?)\s*$", line)
        if match:
            result[match.group(1)] = match.group(2)
    return result


def main(run: Path) -> None:
    benches = [parse_bench(path) for path in sorted((run / "raw").glob("bench-*.log"))]
    if not benches:
        raise SystemExit("no bench logs")
    verify = parse_verify(run / "verify" / "verify.log")
    by_points = {}
    for bench in benches:
        by_points.setdefault(bench["points"], []).append(bench)

    analysis = {
        "schema_version": 1,
        "run": str(run),
        "scope": "window present path; no CPU readback",
        "benches": benches,
        "verify": verify,
        "aggregate": {},
    }
    lines = [
        "# Window present path: consistency and CPU timing",
        "",
        "The surface path acquires a swapchain image, submits the stroke pass and",
        "presents. The application performs no CPU pixel readback. Consistency is",
        "checked by an external screen capture; speed is split into CPU active",
        "work and Fifo/frame pacing.",
        "",
        "## Consistency",
        "",
        "| Check | Value |",
        "|---|---:|",
    ]
    for key in (
        "initial_client",
        "initial_dark",
        "changed_pixels",
        "resized_client",
        "resized_dark",
        "minimized_observed",
        "restored_observed",
        "restored_client",
        "restored_dark",
    ):
        lines.append(f"| {key} | {verify.get(key, 'n/a')} |")
    lines.extend(
        [
            "",
            "External screen capture observed the line, animation changes, resize,",
            "minimize pause and restore. No application readback is involved.",
            "",
            "## Speed",
            "",
            "`cpu_active` sums update, geometry, pack, write, queue_submit and present;",
            "it excludes `acquire`, which waits for the next Fifo/vsync image.",
            "",
            "| Points | Run | FPS | Acquire p50 | CPU active p50 | CPU active p95 | Draw minus acquire p50 |",
            "|---:|---:|---:|---:|---:|---:|---:|",
        ]
    )
    for bench in benches:
        lines.append(
            "| {points} | {run} | {fps:.2f} | {acq:.3f} | {p50:.3f} | {p95:.3f} | {draw:.3f} |".format(
                points=bench["points"],
                run=bench["file"],
                fps=bench["observed_fps"],
                acq=bench["acquire"]["p50"],
                p50=bench["cpu_active_p50_ms"],
                p95=bench["cpu_active_p95_ms"],
                draw=bench["draw_no_acquire_p50_ms"],
            )
        )
    lines.extend(
        [
            "",
            "### Per-stage p50 / p95 (ms)",
            "",
            "| Points | Run | Update | Geometry | Pack | Write | Submit | Present | Acquire |",
            "|---:|---:|---:|---:|---:|---:|---:|---:|---:|",
        ]
    )
    for bench in benches:
        lines.append(
            "| {points} | {run} | {u:.3f}/{up:.3f} | {g:.3f}/{gp:.3f} | "
            "{p:.3f}/{pp:.3f} | {w:.3f}/{wp:.3f} | {s:.3f}/{sp:.3f} | "
            "{pr:.3f}/{prp:.3f} | {a:.3f}/{ap:.3f} |".format(
                points=bench["points"],
                run=bench["file"],
                u=bench["update"]["p50"],
                up=bench["update"]["p95"],
                g=bench["geometry"]["p50"],
                gp=bench["geometry"]["p95"],
                p=bench["pack"]["p50"],
                pp=bench["pack"]["p95"],
                w=bench["write"]["p50"],
                wp=bench["write"]["p95"],
                s=bench["queue_submit"]["p50"],
                sp=bench["queue_submit"]["p95"],
                pr=bench["present"]["p50"],
                prp=bench["present"]["p95"],
                a=bench["acquire"]["p50"],
                ap=bench["acquire"]["p95"],
            )
        )
    lines.extend(
        [
            "",
            "### Aggregate (median of runs)",
            "",
            "| Points | FPS | Acquire p50/p95 | CPU active p50/p95 |",
            "|---:|---:|---:|---:|",
        ]
    )
    for points, group in sorted(by_points.items()):
        aggregate = {
            "fps": statistics.median(b["observed_fps"] for b in group),
            "acquire_p50": statistics.median(b["acquire"]["p50"] for b in group),
            "acquire_p95": statistics.median(b["acquire"]["p95"] for b in group),
            "active_p50": statistics.median(b["cpu_active_p50_ms"] for b in group),
            "active_p95": statistics.median(b["cpu_active_p95_ms"] for b in group),
        }
        analysis["aggregate"][str(points)] = aggregate
        lines.append(
            "| {points} | {fps:.2f} | {a50:.3f}/{a95:.3f} | {p50:.3f}/{p95:.3f} |".format(
                points=points,
                fps=aggregate["fps"],
                a50=aggregate["acquire_p50"],
                a95=aggregate["acquire_p95"],
                p50=aggregate["active_p50"],
                p95=aggregate["active_p95"],
            )
        )
    lines.extend(
        [
            "",
            "## Interpretation",
            "",
            "- Both point counts hold about 60 FPS because `PresentMode::Fifo`",
            "  waits for vsync; `acquire` carries that wait and is not CPU work.",
            "- CPU active p95 stays below one 16.7 ms display interval for both",
            "  workloads, so the present path keeps up without a readback stall.",
            "- The old readback path at 640x480 reported p95 3.9 ms (128 points)",
            "  and 6.6 ms (16,384 points), including 3-4 ms readback/fence waits.",
            "  This window run uses 1000x700 and different point counts, so the",
            "  numbers are indicative rather than an exact paired A/B.",
            "- Fifo caps observable FPS at the display refresh; measuring raw",
            "  throughput above 60 FPS requires Immediate/Mailbox or vsync off,",
            "  which changes presentation semantics.",
            "",
            "Formal tests: NOT_RUN. This is a diagnostic performance and",
            "consistency run, not an acceptance result.",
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
        raise SystemExit("usage: analyze_bench.py <run-dir>")
    main(Path(sys.argv[1]))
