#!/usr/bin/env python3
"""Draw the three required charts from a paired summary.

1. Stacked stage time per arm for the decisive scene.
2. Copy count and uploaded bytes per arm for the decisive scene.
3. p50 and p95 of every arm across the line-count sweep.

Every chart is written as SVG so it renders without a plotting dependency and
stays diffable in review.

Usage:
    python scripts/plot.py --dir output/<run-id>-bulk-short-line-update
"""

import argparse
import json
import statistics
from pathlib import Path

ARMS = ("c0", "u1", "u2", "u3")
DECISIVE = "short-n5000-transparent-dense"
STAGES = (
    ("update_ns", "#4c78a8"),
    ("pack_ns", "#f58518"),
    ("encode_ns", "#54a24b"),
    ("submit_ns", "#b279a2"),
    ("wait_ns", "#9d755d"),
)
WIDTH = 760
HEIGHT = 420
MARGIN = 56


def load_runs(root: Path) -> dict:
    runs = {}
    for path in sorted((root / "runs").glob("*.json")):
        record = json.loads(path.read_text(encoding="utf-8"))
        runs[(record["scene"], record["arm"], record["round"])] = record
    return runs


def stage_totals(runs: dict, scene: str, arm: str) -> dict:
    """Median per-stage nanoseconds across rounds."""
    per_stage = {name: [] for name, _ in STAGES}
    for round_index in range(5):
        record = runs.get((scene, arm, round_index))
        if record is None:
            continue
        for timing in record["timings"]:
            for name, _ in STAGES:
                per_stage[name].append(timing[name])
    return {
        name: statistics.median(values) if values else 0
        for name, values in per_stage.items()
    }


def bar_chart(title: str, labels: list, values: list, unit: str) -> str:
    peak = max(values) if values else 1
    peak = peak or 1
    plot_height = HEIGHT - 2 * MARGIN
    slot = (WIDTH - 2 * MARGIN) / max(len(values), 1)
    parts = [
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{WIDTH}" height="{HEIGHT}">',
        f'<text x="{MARGIN}" y="28" font-family="sans-serif" font-size="15">{title}</text>',
    ]
    for index, (label, value) in enumerate(zip(labels, values)):
        height = plot_height * (value / peak)
        x = MARGIN + index * slot + slot * 0.2
        y = HEIGHT - MARGIN - height
        parts.append(
            f'<rect x="{x:.1f}" y="{y:.1f}" width="{slot * 0.6:.1f}" '
            f'height="{height:.1f}" fill="#4c78a8"/>'
        )
        parts.append(
            f'<text x="{x + slot * 0.3:.1f}" y="{y - 6:.1f}" text-anchor="middle" '
            f'font-family="sans-serif" font-size="11">{value:.0f}</text>'
        )
        parts.append(
            f'<text x="{x + slot * 0.3:.1f}" y="{HEIGHT - MARGIN + 18:.1f}" '
            f'text-anchor="middle" font-family="sans-serif" font-size="12">{label}</text>'
        )
    parts.append(
        f'<text x="{MARGIN}" y="{HEIGHT - 12}" font-family="sans-serif" '
        f'font-size="11">unit: {unit}</text>'
    )
    parts.append("</svg>")
    return "\n".join(parts)


def stacked_chart(runs: dict, scene: str) -> str:
    totals = {arm: stage_totals(runs, scene, arm) for arm in ARMS}
    peak = max(sum(stage[name] for name, _ in STAGES) for stage in totals.values())
    peak = peak or 1
    plot_height = HEIGHT - 2 * MARGIN
    slot = (WIDTH - 2 * MARGIN) / len(ARMS)
    parts = [
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{WIDTH}" height="{HEIGHT}">',
        f'<text x="{MARGIN}" y="28" font-family="sans-serif" font-size="15">'
        f"stage time per arm, {scene}</text>",
    ]
    for index, arm in enumerate(ARMS):
        x = MARGIN + index * slot + slot * 0.2
        cursor = HEIGHT - MARGIN
        for name, color in STAGES:
            value = totals[arm][name]
            height = plot_height * (value / peak)
            cursor -= height
            parts.append(
                f'<rect x="{x:.1f}" y="{cursor:.1f}" width="{slot * 0.6:.1f}" '
                f'height="{height:.1f}" fill="{color}"/>'
            )
        parts.append(
            f'<text x="{x + slot * 0.3:.1f}" y="{HEIGHT - MARGIN + 18:.1f}" '
            f'text-anchor="middle" font-family="sans-serif" font-size="12">{arm}</text>'
        )
    legend_x = MARGIN
    for name, color in STAGES:
        parts.append(
            f'<rect x="{legend_x}" y="{HEIGHT - 14}" width="10" height="10" fill="{color}"/>'
        )
        parts.append(
            f'<text x="{legend_x + 14}" y="{HEIGHT - 5}" font-family="sans-serif" '
            f'font-size="11">{name}</text>'
        )
        legend_x += 120
    parts.append("</svg>")
    return "\n".join(parts)


def sweep_chart(runs: dict) -> str:
    scenes = sorted(
        {key[0] for key in runs if key[0].startswith("short-n") and "dense" in key[0]}
    )
    parts = [
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{WIDTH}" height="{HEIGHT}">',
        f'<text x="{MARGIN}" y="28" font-family="sans-serif" font-size="15">'
        "p50 / p95 per arm across the dense line-count sweep</text>",
    ]
    peaks = []
    for scene in scenes:
        for arm in ARMS:
            record = runs.get((scene, arm, 0))
            if record:
                peaks.append(record["percentiles"]["p95"])
    peak = max(peaks) if peaks else 1
    peak = peak or 1
    colors = {"c0": "#4c78a8", "u1": "#f58518", "u2": "#54a24b", "u3": "#e45756"}
    for arm in ARMS:
        points = []
        for index, scene in enumerate(scenes):
            record = runs.get((scene, arm, 0))
            if record is None:
                continue
            x = MARGIN + (WIDTH - 2 * MARGIN) * (index / max(len(scenes) - 1, 1))
            y = HEIGHT - MARGIN - (HEIGHT - 2 * MARGIN) * (
                record["percentiles"]["p50"] / peak
            )
            points.append(f"{x:.1f},{y:.1f}")
        if points:
            parts.append(
                f'<polyline points="{" ".join(points)}" fill="none" '
                f'stroke="{colors[arm]}" stroke-width="2"/>'
            )
            parts.append(
                f'<text x="{WIDTH - MARGIN + 4}" y="{MARGIN + 14 * ARMS.index(arm)}" '
                f'font-family="sans-serif" font-size="11" fill="{colors[arm]}">{arm}</text>'
            )
    for index, scene in enumerate(scenes):
        x = MARGIN + (WIDTH - 2 * MARGIN) * (index / max(len(scenes) - 1, 1))
        parts.append(
            f'<text x="{x:.1f}" y="{HEIGHT - MARGIN + 18:.1f}" text-anchor="middle" '
            f'font-family="sans-serif" font-size="10">{scene.split("-")[1]}</text>'
        )
    parts.append("</svg>")
    return "\n".join(parts)


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--dir", required=True)
    parser.add_argument("--out", default=None)
    args = parser.parse_args()

    root = Path(args.dir)
    out = Path(args.out) if args.out else root / "charts"
    out.mkdir(parents=True, exist_ok=True)
    runs = load_runs(root)

    (out / "stage-time.svg").write_text(stacked_chart(runs, DECISIVE), encoding="utf-8")

    copies = [runs.get((DECISIVE, arm, 0), {}).get("counters", {}).get("copies", 0) for arm in ARMS]
    (out / "copies.svg").write_text(
        bar_chart("copy commands per frame", list(ARMS), copies, "copy_buffer_to_buffer"),
        encoding="utf-8",
    )
    bytes_uploaded = [
        runs.get((DECISIVE, arm, 0), {}).get("counters", {}).get("copied_bytes", 0)
        for arm in ARMS
    ]
    (out / "upload-bytes.svg").write_text(
        bar_chart("uploaded bytes per frame", list(ARMS), bytes_uploaded, "bytes"),
        encoding="utf-8",
    )
    (out / "sweep.svg").write_text(sweep_chart(runs), encoding="utf-8")
    print(f"wrote charts to {out}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
