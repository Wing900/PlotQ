"""Render the V6 figures from the run's own JSON evidence.

Every figure reads a file produced earlier in this run; nothing is retyped.
"""

import argparse
import json
from pathlib import Path

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt
import numpy as np

FIG_DPI = 130


def load(path):
    return json.loads(Path(path).read_text(encoding="utf-8"))


def fig_perf_ratios(perf, out):
    scenes = perf["scenes"]
    labels = [f"{item['scene']} / {item['workload']}" for item in scenes]
    medians = [item["agg_over_gx_completion_median"] for item in scenes]
    lows = [item["agg_over_gx_completion_min"] for item in scenes]
    highs = [item["agg_over_gx_completion_max"] for item in scenes]

    figure, axis = plt.subplots(figsize=(11, 6.5))
    positions = np.arange(len(labels))
    axis.bar(positions, medians, color="#3d6fb4", width=0.6)
    axis.errorbar(
        positions,
        medians,
        yerr=[np.array(medians) - np.array(lows), np.array(highs) - np.array(medians)],
        fmt="none",
        ecolor="#1b1b1b",
        capsize=3,
        linewidth=1,
    )
    axis.set_xticks(positions)
    axis.set_xticklabels(labels, fontsize=8, rotation=40, ha="right")
    axis.set_ylabel("Agg draw / PlotQ frame completion")
    axis.set_title("Per-round speed ratio, median of 5 rounds x 200 frames")
    axis.grid(axis="y", alpha=0.3)
    for position, value in zip(positions, medians):
        axis.text(position, value, f"{value:.1f}x", ha="center", va="bottom", fontsize=7)
    figure.tight_layout()
    figure.savefig(out, dpi=FIG_DPI)
    plt.close(figure)


def fig_abs_times(perf, out):
    scenes = perf["scenes"]
    labels = [f"{item['scene']} / {item['workload']}" for item in scenes]
    gx = [item["gx_completion_p50_ns"] / 1e6 for item in scenes]
    agg = [item["agg_draw_p50_ns"] / 1e6 for item in scenes]

    positions = np.arange(len(labels))
    width = 0.38
    figure, axis = plt.subplots(figsize=(11, 6.5))
    axis.bar(positions - width / 2, gx, width, label="PlotQ frame completion p50", color="#3d6fb4")
    axis.bar(positions + width / 2, agg, width, label="Agg draw() p50", color="#c1663a")
    axis.set_yscale("log")
    axis.set_xticks(positions)
    axis.set_xticklabels(labels, fontsize=8, rotation=40, ha="right")
    axis.set_ylabel("milliseconds (log scale)")
    axis.set_title("Absolute frame cost on the same scenes")
    axis.legend()
    axis.grid(axis="y", alpha=0.3, which="both")
    figure.tight_layout()
    figure.savefig(out, dpi=FIG_DPI)
    plt.close(figure)


def fig_correctness(compare, out):
    entries = {item["scene"]: item["metrics"] for item in compare["scenes"]}
    names = sorted(entries)
    interior = [entries[name]["interior_mismatch"] for name in names]
    area = [abs(entries[name]["area_ratio"] - 1.0) for name in names]

    order = np.argsort(interior)
    names = [names[i] for i in order]
    interior = [interior[i] for i in order]
    area = [area[i] for i in order]

    positions = np.arange(len(names))
    figure, axis = plt.subplots(figsize=(9, 8))
    axis.barh(positions - 0.2, interior, 0.4, label="interior mismatch", color="#3d6fb4")
    axis.barh(positions + 0.2, area, 0.4, label="|area ratio - 1|", color="#c1663a")
    axis.axvline(0.002, color="#1b1b1b", linestyle="--", linewidth=1, label="interior threshold")
    axis.axvline(0.02, color="#666666", linestyle=":", linewidth=1, label="area threshold")
    axis.set_yticks(positions)
    axis.set_yticklabels(names, fontsize=7)
    axis.set_xscale("symlog", linthresh=1e-4)
    axis.set_xlabel("mismatch (symlog)")
    axis.set_title("PlotQ vs Agg 3.11.2 per scene")
    axis.legend(fontsize=7, loc="lower right")
    axis.grid(axis="x", alpha=0.3)
    figure.tight_layout()
    figure.savefig(out, dpi=FIG_DPI)
    plt.close(figure)


def fig_resources(resources, out):
    records = resources["records"]
    families = ["marker", "fill", "image", "mixed"]
    stages = ["create", "stable-200", "grow", "delete-half", "cancel-frame", "recovery", "release"]

    figure, axes = plt.subplots(2, 2, figsize=(12, 7.5))
    series = {
        "marker": ("marker_point_bytes", "marker points uploaded (bytes)"),
        "fill": ("fill_geometry_bytes", "fill geometry uploaded (bytes)"),
        "image": ("image_matrix_bytes", "image matrix uploaded (bytes)"),
        "mixed": ("marker_point_bytes", "marker points uploaded (bytes)"),
    }
    for axis, family in zip(axes.flat, families):
        key, label = series[family]
        lookup = {r["stage"]: r for r in records if r["family"] == family}
        values = [lookup.get(stage, {}).get(key, 0) for stage in stages]
        axis.bar(range(len(stages)), values, color="#3d6fb4")
        axis.set_xticks(range(len(stages)))
        axis.set_xticklabels(stages, rotation=40, ha="right", fontsize=7)
        axis.set_ylabel(label, fontsize=8)
        axis.set_title(family, fontsize=10)
        axis.grid(axis="y", alpha=0.3)
    figure.suptitle("Upload bytes per lifecycle stage (stable-200 must be zero)")
    figure.tight_layout()
    figure.savefig(out, dpi=FIG_DPI)
    plt.close(figure)


def fig_stage_times(resources, out):
    records = resources["records"]
    families = ["marker", "fill", "image", "mixed"]
    stages = ["create", "stable-200", "grow", "delete-half", "cancel-frame", "recovery", "release"]

    figure, axis = plt.subplots(figsize=(11, 5.5))
    width = 0.2
    positions = np.arange(len(stages))
    for index, family in enumerate(families):
        lookup = {r["stage"]: r for r in records if r["family"] == family}
        values = [
            (lookup.get(stage, {}).get("prepare_ns", 0) + lookup.get(stage, {}).get("submit_ns", 0))
            / 1e6
            for stage in stages
        ]
        axis.bar(positions + (index - 1.5) * width, values, width, label=family)
    axis.set_xticks(positions)
    axis.set_xticklabels(stages, rotation=30, ha="right", fontsize=8)
    axis.set_ylabel("prepare + submit (ms)")
    axis.set_title("Per-stage CPU and submit cost by family")
    axis.legend()
    axis.grid(axis="y", alpha=0.3)
    figure.tight_layout()
    figure.savefig(out, dpi=FIG_DPI)
    plt.close(figure)


def fig_mosaic(run_dir, out):
    names = [
        "marker-shape-square",
        "marker-shape-circle",
        "marker-shape-triangle",
        "marker-edged",
        "fill-convex",
        "fill-concave",
        "image-nearest-3to5",
        "image-scalar-upper",
        "image-sentinels",
        "mixed-all",
        "marker-grid-1000",
        "fill-grid-100",
    ]
    available = [n for n in names if (run_dir / "correctness" / n / "gx.png").exists()]
    if not available:
        return False

    columns = 3
    rows = (len(available) + columns - 1) // columns
    figure, axes = plt.subplots(rows, columns, figsize=(3.6 * columns, 2.7 * rows))
    for axis in axes.flat:
        axis.axis("off")
    for axis, name in zip(axes.flat, available):
        image = plt.imread(run_dir / "correctness" / name / "gx.png")
        axis.imshow(image)
        axis.set_title(name, fontsize=9)
    figure.suptitle("PlotQ device output per scene")
    figure.tight_layout()
    figure.savefig(out, dpi=100)
    plt.close(figure)
    return True


def fig_controls(compare, out):
    controls = compare["negative_controls"]
    names = sorted({item["control"] for item in controls})
    detected = []
    total = []
    for name in names:
        subset = [item for item in controls if item["control"] == name]
        total.append(len(subset))
        detected.append(sum(1 for item in subset if item["detected"]))

    positions = np.arange(len(names))
    figure, axis = plt.subplots(figsize=(8, 4.5))
    axis.bar(positions, total, color="#d7d7d7", label="controls applied")
    axis.bar(positions, detected, color="#3d6fb4", label="controls detected")
    axis.set_xticks(positions)
    axis.set_xticklabels(names, fontsize=8)
    axis.set_ylabel("scenes")
    axis.set_title("Negative controls detected by the comparator")
    axis.legend()
    axis.grid(axis="y", alpha=0.3)
    for position, (hit, count) in enumerate(zip(detected, total)):
        axis.text(position, count, f"{hit}/{count}", ha="center", va="bottom", fontsize=8)
    figure.tight_layout()
    figure.savefig(out, dpi=FIG_DPI)
    plt.close(figure)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--run-dir", required=True)
    parser.add_argument("--out", required=True)
    args = parser.parse_args()

    run_dir = Path(args.run_dir)
    out_dir = Path(args.out)
    out_dir.mkdir(parents=True, exist_ok=True)

    perf = load(run_dir / "performance" / "summary.json")
    compare = load(run_dir / "negative-controls" / "results.json")
    resources = load(run_dir / "resources" / "summary.json")

    fig_perf_ratios(perf, out_dir / "performance-ratios.png")
    fig_abs_times(perf, out_dir / "performance-absolute.png")
    fig_correctness(compare, out_dir / "correctness-mismatch.png")
    fig_resources(resources, out_dir / "resource-uploads.png")
    fig_stage_times(resources, out_dir / "resource-stage-times.png")
    fig_controls(compare, out_dir / "negative-controls.png")
    made_mosaic = fig_mosaic(run_dir, out_dir / "correctness-mosaic.png")

    written = sorted(path.name for path in out_dir.glob("*.png"))
    print(f"figures: {len(written)} {written}")
    print(f"mosaic: {'written' if made_mosaic else 'skipped'}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
