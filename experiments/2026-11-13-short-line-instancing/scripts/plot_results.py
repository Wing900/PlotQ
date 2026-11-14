#!/usr/bin/env python3
"""Plot the short-line instancing results.

Reads every runs/*.json under the given directory and writes:

    p50_p95_by_scene.png      per-scene p50 and p95 per arm
    paired_ratio.png          E2/C0 p50 ratio per scene per round
    stage_breakdown.png       CPU stage split for the largest scene
    draw_counts.png           draws per frame per arm
    upload_bytes.png          descriptor and point upload bytes per frame

Usage:
    python scripts/plot_results.py --out ../../output/2026-11-13/<run>
"""

from __future__ import annotations

import argparse
import json
import statistics
from collections import defaultdict
from pathlib import Path

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt

ARMS = ["c0", "c0-opaque", "e1", "e2"]
COLORS = {"c0": "#1f77b4", "c0-opaque": "#9467bd", "e1": "#ff7f0e", "e2": "#2ca02c"}


def percentile(values: list[float], fraction: float) -> float:
    if not values:
        return float("nan")
    ordered = sorted(values)
    index = min(len(ordered) - 1, int(len(ordered) * fraction))
    return ordered[index]


def load_runs(directory: Path) -> dict[str, dict[str, list[dict]]]:
    grouped: dict[str, dict[str, list[dict]]] = defaultdict(lambda: defaultdict(list))
    for path in sorted((directory / "runs").glob("*.json")):
        row = json.loads(path.read_text())
        if row["status"] != "ok" or not row["samples_ns"]:
            continue
        grouped[row["scene"]][row["arm"]].append(row)
    return grouped


def plot_p50_p95(grouped, destination: Path) -> None:
    scenes = sorted(grouped)
    figure, axes = plt.subplots(1, 2, figsize=(16, 6))
    width = 0.2
    for axis, fraction, title in ((axes[0], 0.5, "p50"), (axes[1], 0.95, "p95")):
        for offset, arm in enumerate(ARMS):
            values = []
            for scene in scenes:
                rows = grouped[scene].get(arm, [])
                samples = [value / 1e6 for row in rows for value in row["samples_ns"]]
                values.append(percentile(samples, fraction))
            positions = [index + (offset - 1.5) * width for index in range(len(scenes))]
            axis.bar(positions, values, width, label=arm, color=COLORS[arm])
        axis.set_xticks(range(len(scenes)))
        axis.set_xticklabels(scenes, rotation=60, ha="right", fontsize=8)
        axis.set_ylabel("ms per frame")
        axis.set_title(f"{title} frame time")
        axis.grid(axis="y", alpha=0.3)
        axis.legend(fontsize=8)
    figure.tight_layout()
    figure.savefig(destination, dpi=140)
    plt.close(figure)


def plot_paired_ratio(grouped, destination: Path) -> None:
    scenes = sorted(scene for scene in grouped if "c0" in grouped[scene] and "e2" in grouped[scene])
    figure, axis = plt.subplots(figsize=(12, 5))
    for scene in scenes:
        by_round_c0 = {row["round"]: row for row in grouped[scene]["c0"]}
        by_round_e2 = {row["round"]: row for row in grouped[scene]["e2"]}
        ratios = []
        for round_index in sorted(set(by_round_c0) & set(by_round_e2)):
            c0_p50 = statistics.median(by_round_c0[round_index]["samples_ns"]) / 1e6
            e2_p50 = statistics.median(by_round_e2[round_index]["samples_ns"]) / 1e6
            if c0_p50 > 0:
                ratios.append(e2_p50 / c0_p50)
        if ratios:
            axis.plot([scene], [statistics.median(ratios)], "o", color="#2ca02c")
            axis.plot([scene, scene], [min(ratios), max(ratios)], "-", color="#2ca02c", alpha=0.4)
    axis.axhline(0.80, color="red", linestyle="--", linewidth=1, label="go/no-go 0.80")
    axis.axhline(1.00, color="grey", linestyle=":", linewidth=1)
    axis.set_xticks(range(len(scenes)))
    axis.set_xticklabels(scenes, rotation=60, ha="right", fontsize=8)
    axis.set_ylabel("E2 / C0 p50 ratio")
    axis.set_title("Paired E2/C0 ratio per scene (median and range over rounds)")
    axis.grid(axis="y", alpha=0.3)
    axis.legend(fontsize=8)
    figure.tight_layout()
    figure.savefig(destination, dpi=140)
    plt.close(figure)


def plot_stage_breakdown(grouped, destination: Path) -> None:
    candidates = sorted(grouped, key=lambda scene: len(scene), reverse=True)
    scene = next((name for name in candidates if "n5000" in name and "transparent-static" in name), candidates[0])
    stages = ["update_ns", "prepare_ns", "pack_ns", "upload_ns", "encode_ns", "submit_ns", "wait_ns"]
    stage_colors = {
        "update_ns": "#1f77b4",
        "prepare_ns": "#ff7f0e",
        "pack_ns": "#2ca02c",
        "upload_ns": "#d62728",
        "encode_ns": "#9467bd",
        "submit_ns": "#8c564b",
        "wait_ns": "#e377c2",
    }
    figure, axis = plt.subplots(figsize=(10, 5))
    width = 0.2
    for offset, arm in enumerate(ARMS):
        rows = grouped[scene].get(arm, [])
        if not rows:
            continue
        totals = []
        for stage in stages:
            values = [row["timings"][0][stage] / 1e6 for row in rows if row["timings"]]
            totals.append(statistics.median(values) if values else 0.0)
        bottom = 0.0
        for stage, value in zip(stages, totals):
            axis.bar(
                offset,
                value,
                width,
                bottom=bottom,
                color=stage_colors[stage],
                label=stage if offset == 0 else None,
            )
            bottom += value
    axis.set_xticks(range(len(ARMS)))
    axis.set_xticklabels(ARMS)
    axis.set_ylabel("ms per frame")
    axis.set_title(f"CPU stage breakdown, {scene}")
    axis.legend(fontsize=7, ncol=2)
    axis.grid(axis="y", alpha=0.3)
    figure.tight_layout()
    figure.savefig(destination, dpi=140)
    plt.close(figure)


def plot_draw_counts(grouped, destination: Path) -> None:
    scenes = sorted(grouped)
    figure, axis = plt.subplots(figsize=(14, 5))
    width = 0.2
    for offset, arm in enumerate(ARMS):
        values = []
        for scene in scenes:
            rows = grouped[scene].get(arm, [])
            values.append(rows[0]["counters"]["draws"] if rows else 0)
        positions = [index + (offset - 1.5) * width for index in range(len(scenes))]
        axis.bar(positions, values, width, label=arm, color=COLORS[arm])
    axis.set_yscale("log")
    axis.set_xticks(range(len(scenes)))
    axis.set_xticklabels(scenes, rotation=60, ha="right", fontsize=8)
    axis.set_ylabel("draws per frame (log)")
    axis.set_title("Draw calls per frame")
    axis.grid(axis="y", alpha=0.3)
    axis.legend(fontsize=8)
    figure.tight_layout()
    figure.savefig(destination, dpi=140)
    plt.close(figure)


def plot_upload_bytes(grouped, destination: Path) -> None:
    scenes = sorted(grouped)
    figure, axes = plt.subplots(1, 2, figsize=(16, 5))
    for axis, field, title in (
        (axes[0], "descriptor_upload_bytes", "descriptor upload"),
        (axes[1], "point_upload_bytes", "point upload"),
    ):
        width = 0.2
        for offset, arm in enumerate(ARMS):
            values = []
            for scene in scenes:
                rows = grouped[scene].get(arm, [])
                values.append(rows[0]["counters"][field] if rows else 0)
            positions = [index + (offset - 1.5) * width for index in range(len(scenes))]
            axis.bar(positions, values, width, label=arm, color=COLORS[arm])
        axis.set_xticks(range(len(scenes)))
        axis.set_xticklabels(scenes, rotation=60, ha="right", fontsize=8)
        axis.set_ylabel("bytes per frame")
        axis.set_title(title)
        axis.grid(axis="y", alpha=0.3)
        axis.legend(fontsize=8)
    figure.tight_layout()
    figure.savefig(destination, dpi=140)
    plt.close(figure)


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--out", required=True)
    args = parser.parse_args()

    directory = Path(args.out).resolve()
    plots = directory / "plots"
    plots.mkdir(parents=True, exist_ok=True)

    grouped = load_runs(directory)
    if not grouped:
        raise SystemExit(f"no ok runs under {directory / 'runs'}")

    plot_p50_p95(grouped, plots / "p50_p95_by_scene.png")
    plot_paired_ratio(grouped, plots / "paired_ratio.png")
    plot_stage_breakdown(grouped, plots / "stage_breakdown.png")
    plot_draw_counts(grouped, plots / "draw_counts.png")
    plot_upload_bytes(grouped, plots / "upload_bytes.png")

    summary = {}
    for scene, arms in sorted(grouped.items()):
        entry = {}
        for arm, rows in sorted(arms.items()):
            samples = [value / 1e6 for row in rows for value in row["samples_ns"]]
            entry[arm] = {
                "rounds": len(rows),
                "p50_ms": round(percentile(samples, 0.5), 3),
                "p95_ms": round(percentile(samples, 0.95), 3),
                "draws_per_frame": rows[0]["counters"]["draws"],
                "descriptor_upload_bytes": rows[0]["counters"]["descriptor_upload_bytes"],
                "point_upload_bytes": rows[0]["counters"]["point_upload_bytes"],
            }
        summary[scene] = entry
    (directory / "summary.json").write_text(json.dumps(summary, indent=2))
    print(json.dumps(summary, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
