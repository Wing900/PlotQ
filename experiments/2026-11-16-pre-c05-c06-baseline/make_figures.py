"""Generate the four required figures from the measured JSON.

Inputs (read-only):
    output/2026-11-16/pre-c05-c06/offscreen-run2/summary.json
    output/2026-11-16/pre-c05-c06/surface.json
    output/2026-11-16/pre-c05-c06/agg/agg_summary.json

Outputs:
    output/2026-11-16/pre-c05-c06/figures/cpu-split.png
    output/2026-11-16/pre-c05-c06/figures/gpu-split.png
    output/2026-11-16/pre-c05-c06/figures/scale-curve.png
    output/2026-11-16/pre-c05-c06/figures/upload-draws.png

Usage:
    python make_figures.py <run-root>
"""

from __future__ import annotations

import json
import sys
from pathlib import Path

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt  # noqa: E402
import numpy as np  # noqa: E402

US = 1e3  # ns -> us

COLOR_PREP = "#4c72b0"
COLOR_ENC = "#dd8452"
COLOR_GPU = "#55a868"
COLOR_WAIT = "#c44e52"
COLOR_UP = "#8172b3"
COLOR_DRAW = "#937860"


def load(root: Path):
    off = json.loads((root / "offscreen-run2" / "summary.json").read_text(encoding="utf-8"))
    surf = json.loads((root / "surface.json").read_text(encoding="utf-8"))
    agg = json.loads((root / "agg" / "agg_summary.json").read_text(encoding="utf-8"))
    return off, surf, agg


def cell_map(off):
    return {(c["scenario"], c["mode"]): c for c in off["cells"]}


def fig_cpu_split(off, out: Path):
    cells = cell_map(off)
    keys = [
        ("A1-stroke-1x16k", "static"),
        ("A2-stroke-100x1k", "static"),
        ("A3-stroke-5000x2", "static"),
        ("A3-stroke-5000x2", "update"),
        ("B1-text-15", "static"),
        ("B2-text-100", "static"),
        ("B3-text-500", "static"),
        ("C1-chart-like", "static"),
        ("C1-chart-like", "update"),
    ]
    labels = [f"{s.split('-')[0]} {m}" for s, m in keys]
    prep = [cells[k]["cpu_prepare"]["p50"] / US for k in keys]
    enc = [cells[k]["cpu_encode"]["p50"] / US for k in keys]
    wait = [cells[k]["completion_wait"]["p50"] / US for k in keys]

    fig, ax = plt.subplots(figsize=(11, 5.2))
    x = np.arange(len(keys))
    w = 0.26
    ax.bar(x - w, prep, w, label="CPU prepare", color=COLOR_PREP)
    ax.bar(x, enc, w, label="CPU encode+submit", color=COLOR_ENC)
    ax.bar(x + w, wait, w, label="completion wait", color=COLOR_WAIT)
    ax.set_yscale("log")
    ax.set_ylabel("p50 time (us, log scale)")
    ax.set_title("CPU decomposition per frame (offscreen, 800x600, MSAA4, Iris Xe)")
    ax.set_xticks(x)
    ax.set_xticklabels(labels, rotation=30, ha="right", fontsize=8)
    ax.legend(frameon=False, fontsize=8)
    ax.grid(axis="y", alpha=0.3)
    fig.tight_layout()
    fig.savefig(out, dpi=150)
    plt.close(fig)


def fig_gpu_split(off, out: Path):
    cells = cell_map(off)
    keys = [
        ("A1-stroke-1x16k", "static"),
        ("A1-stroke-1x16k", "update"),
        ("A2-stroke-100x1k", "static"),
        ("A2-stroke-100x1k", "update"),
        ("A3-stroke-5000x2", "static"),
        ("A3-stroke-5000x2", "update"),
    ]
    labels = [f"{s.split('-')[0]} {m}" for s, m in keys]
    gpu = [cells[k]["gpu_render"]["p50"] / US for k in keys]
    gpu95 = [cells[k]["gpu_render"]["p95"] / US for k in keys]
    cpu = [cells[k]["cpu_submit_total"]["p50"] / US for k in keys]

    fig, ax = plt.subplots(figsize=(9, 5))
    x = np.arange(len(keys))
    w = 0.27
    ax.bar(x - w, cpu, w, label="CPU submit total", color=COLOR_ENC)
    ax.bar(x, gpu, w, label="GPU render p50", color=COLOR_GPU)
    ax.bar(x + w, gpu95, w, label="GPU render p95", color="#2f6f4f")
    ax.set_yscale("log")
    ax.set_ylabel("time (us, log scale)")
    ax.set_title("GPU vs CPU per frame (timestamp query, repeat=16, divided)")
    ax.set_xticks(x)
    ax.set_xticklabels(labels, rotation=25, ha="right", fontsize=8)
    ax.legend(frameon=False, fontsize=8)
    ax.grid(axis="y", alpha=0.3)
    fig.tight_layout()
    fig.savefig(out, dpi=150)
    plt.close(fig)


def fig_scale_curve(off, agg, out: Path):
    cells = cell_map(off)
    agg_cells = {(c["scenario"], c["mode"]): c for c in agg["cells"]}

    series = [
        ("A1-stroke-1x16k", "1 curve x 16K pts"),
        ("A2-stroke-100x1k", "100 curves x 1K pts"),
        ("A3-stroke-5000x2", "5000 short lines"),
    ]
    fig, (ax1, ax2) = plt.subplots(1, 2, figsize=(12, 5))

    for scenario, label in series:
        points = [cells[(scenario, m)]["total_points"] for m in ("static", "pan", "update")]
        gx = [cells[(scenario, m)]["cpu_submit_total"]["p50"] / US for m in ("static", "pan", "update")]
        ag = [agg_cells[(scenario, m)]["draw_only"]["p50"] / US for m in ("static", "pan", "update")]
        modes = ["static", "pan", "update"]
        ax1.plot(modes, gx, marker="o", label=f"PlotQ {label}")
        ax2.plot(modes, ag, marker="o", label=f"Agg {label}")

    ax1.set_yscale("log")
    ax1.set_title("PlotQ CPU submit total by mode")
    ax1.set_ylabel("p50 us (log)")
    ax1.legend(frameon=False, fontsize=7)
    ax1.grid(alpha=0.3)

    ax2.set_yscale("log")
    ax2.set_title("Agg 3.11.2 draw only by mode (CPU rasterizer)")
    ax2.set_ylabel("p50 us (log)")
    ax2.legend(frameon=False, fontsize=7)
    ax2.grid(alpha=0.3)

    fig.suptitle("Scale curve: same input magnitudes, different endpoints", fontsize=11)
    fig.tight_layout()
    fig.savefig(out, dpi=150)
    plt.close(fig)


def fig_upload_draws(off, out: Path):
    cells = cell_map(off)
    keys = [
        ("A1-stroke-1x16k", "static"),
        ("A1-stroke-1x16k", "update"),
        ("A2-stroke-100x1k", "static"),
        ("A2-stroke-100x1k", "update"),
        ("A3-stroke-5000x2", "static"),
        ("A3-stroke-5000x2", "update"),
        ("C1-chart-like", "update"),
    ]
    labels = [f"{s.split('-')[0]} {m}" for s, m in keys]
    upload_kb = [cells[k]["upload_bytes"] / 1024.0 for k in keys]
    draws = [max(cells[k]["draws"], 1) for k in keys]
    copies = [cells[k]["copy_commands"] for k in keys]

    fig, ax = plt.subplots(figsize=(10, 5))
    x = np.arange(len(keys))
    ax.bar(x - 0.2, upload_kb, 0.4, label="upload bytes (KiB)", color=COLOR_UP)
    ax.set_ylabel("upload KiB per frame")
    ax.set_yscale("symlog")
    ax2 = ax.twinx()
    ax2.bar(x + 0.2, draws, 0.4, label="draw calls", color=COLOR_DRAW)
    ax2.set_ylabel("draw calls per frame")
    ax2.set_yscale("log")
    ax.set_xticks(x)
    ax.set_xticklabels(labels, rotation=25, ha="right", fontsize=8)
    ax.set_title("Upload bytes and draw calls per frame (copy commands annotated)")
    for i, c in enumerate(copies):
        ax2.annotate(f"copy={c}", (x[i] + 0.2, draws[i]), ha="center", va="bottom", fontsize=7)
    h1, l1 = ax.get_legend_handles_labels()
    h2, l2 = ax2.get_legend_handles_labels()
    ax.legend(h1 + h2, l1 + l2, frameon=False, fontsize=8, loc="upper left")
    ax.grid(axis="y", alpha=0.3)
    fig.tight_layout()
    fig.savefig(out, dpi=150)
    plt.close(fig)


def main():
    root = Path(sys.argv[1]) if len(sys.argv) > 1 else Path("output/2026-11-16/pre-c05-c06")
    out = root / "figures"
    out.mkdir(parents=True, exist_ok=True)
    off, surf, agg = load(root)
    fig_cpu_split(off, out / "cpu-split.png")
    fig_gpu_split(off, out / "gpu-split.png")
    fig_scale_curve(off, agg, out / "scale-curve.png")
    fig_upload_draws(off, out / "upload-draws.png")
    print(f"wrote 4 figures to {out}")


if __name__ == "__main__":
    main()
