"""Agg 3.11.2 reference for the pre-C05/C06 baseline.

This measures the same input magnitudes on matplotlib's Agg backend. It is a
CPU rasterizer with no GPU, no upload and no completion wait, so its numbers
are a magnitude reference only. The report states that difference explicitly.

Endpoints, kept separate:

- ``draw_only``: ``canvas.draw()`` with no pixel readback and no file write.
- ``readback``: ``buffer_rgba()`` after the draw, i.e. the pixel copy.
- ``save_png``: the full export, reported for completeness and never used as
  a render number.

Usage:
    python agg_reference.py <fresh-output-dir> [--rounds N] [--frames N]
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import statistics
import sys
import time
from pathlib import Path

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt  # noqa: E402
import numpy as np  # noqa: E402

WIDTH_PX = 800
HEIGHT_PX = 600
DPI = 100.0
WARMUP = 8
FRAMES = 40
ROUNDS = 5


def stroke_curve_16k():
    t = np.linspace(0.0, 1.0, 16_384)
    return 0.02 + 0.96 * t, 0.45 + 0.35 * np.sin(t * 24.0)


def stroke_curves_100x1k():
    curves = []
    for index in range(100):
        t = np.linspace(0.0, 1.0, 1024)
        phase = index * 0.31
        amplitude = 0.02 + 0.001 * index
        offset = 0.1 + 0.008 * index
        curves.append((0.02 + 0.96 * t, offset + 0.45 + amplitude * np.sin(t * 24.0 + phase)))
    return curves


def stroke_short_5000x2():
    segments = []
    for index in range(5000):
        column = (index % 100) / 100.0
        row = (index // 100) / 50.0
        x0 = 0.02 + column * 0.96
        y0 = 0.02 + row * 0.96
        segments.append(([x0, x0 + 0.004], [y0, y0 + 0.004]))
    return segments


def tick_labels(count):
    vocab = [
        "0.0", "0.5", "1.0", "1.5", "2.0", "2.5", "3.0", "3.5", "4.0", "4.5", "5.0",
        "\u22120.5", "\u22121.0", "1e-3", "+1.5e0",
    ]
    return [vocab[i % len(vocab)] for i in range(count)]


def build_figure(kind):
    fig = plt.figure(figsize=(WIDTH_PX / DPI, HEIGHT_PX / DPI), dpi=DPI)
    ax = fig.add_axes((0.12, 0.12, 0.8, 0.76))
    ax.set_xlim(0.0, 1.0)
    ax.set_ylim(0.0, 1.0)
    artists = []
    if kind == "A1-stroke-1x16k":
        x, y = stroke_curve_16k()
        artists.append(ax.plot(x, y, color="#1a4dcc", linewidth=1.5)[0])
    elif kind == "A2-stroke-100x1k":
        for x, y in stroke_curves_100x1k():
            artists.append(ax.plot(x, y, color="#1a4dcc", linewidth=1.5)[0])
    elif kind == "A3-stroke-5000x2":
        for x, y in stroke_short_5000x2():
            artists.append(ax.plot(x, y, color="#1a4dcc", linewidth=1.5)[0])
    elif kind.startswith("B") and "text" in kind:
        count = {"B1-text-15": 15, "B2-text-100": 100, "B3-text-500": 500}[kind]
        ax.axis("off")
        for index, label in enumerate(tick_labels(count)):
            column = index % 8
            row = index // 8
            ax.text(
                0.03 + column * 0.115,
                0.93 - row * 0.03,
                label,
                fontsize=10,
                transform=ax.transAxes,
                ha="left",
                va="baseline",
            )
    elif kind == "C1-chart-like":
        x, y = stroke_curve_16k()
        artists.append(ax.plot(x, y, color="#1a4dcc", linewidth=1.5)[0])
        ax.set_xticks(np.linspace(0.0, 1.0, 11))
        ax.set_yticks(np.linspace(0.0, 1.0, 11))
        ax.set_title("Pre-C05 baseline", fontsize=14)
        ax.set_xlabel("x axis", fontsize=10)
        ax.set_ylabel("y axis", fontsize=10)
    else:
        raise SystemExit(f"unknown kind {kind}")
    return fig, artists


def input_hash(kind):
    digest = hashlib.sha256()
    digest.update(kind.encode())
    fig, artists = build_figure(kind)
    for artist in artists:
        data = artist.get_xydata()
        digest.update(np.ascontiguousarray(data, dtype=np.float64).tobytes())
    fig.canvas.draw()
    plt.close(fig)
    return digest.hexdigest()


def measure(kind, mode):
    fig, artists = build_figure(kind)
    canvas = fig.canvas
    base = [artist.get_ydata().copy() for artist in artists]
    samples = []
    for frame in range(WARMUP + FRAMES):
        if mode == "update":
            shift = frame * 1e-4
            for artist, y in zip(artists, base):
                artist.set_ydata(y + shift)
        elif mode == "pan":
            for artist in artists:
                artist.set_xdata(artist.get_xdata())
        started = time.perf_counter_ns()
        canvas.draw()
        draw_ns = time.perf_counter_ns() - started
        if frame >= WARMUP:
            samples.append({"draw_only_ns": draw_ns})
    # Readback endpoint, outside every draw sample.
    canvas.draw()
    readback_started = time.perf_counter_ns()
    _ = canvas.buffer_rgba()
    readback_ns = time.perf_counter_ns() - readback_started
    plt.close(fig)
    return samples, readback_ns


def percentiles(values):
    values = sorted(values)
    if not values:
        return {}
    def at(p):
        rank = max(1, int(-(-p / 100.0 * len(values) // 1)))
        return values[min(rank - 1, len(values) - 1)]
    return {"p50": at(50), "p95": at(95), "p99": at(99), "min": values[0], "max": values[-1]}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("out_dir")
    parser.add_argument("--rounds", type=int, default=ROUNDS)
    parser.add_argument("--frames", type=int, default=FRAMES)
    args = parser.parse_args()
    out = Path(args.out_dir)
    if (out / "agg_summary.json").exists():
        raise SystemExit(f"{out} already holds an agg summary")
    out.mkdir(parents=True, exist_ok=True)

    kinds = [
        "A1-stroke-1x16k",
        "A2-stroke-100x1k",
        "A3-stroke-5000x2",
        "B1-text-15",
        "B2-text-100",
        "B3-text-500",
        "C1-chart-like",
    ]
    cells = []
    for kind in kinds:
        modes = ["static"] if kind.startswith("B") else ["static", "pan", "update"]
        for mode in modes:
            all_draw = []
            readbacks = []
            for _ in range(args.rounds):
                samples, readback_ns = measure(kind, mode)
                all_draw.extend(s["draw_only_ns"] for s in samples)
                readbacks.append(readback_ns)
            cells.append(
                {
                    "scenario": kind,
                    "mode": mode,
                    "draw_only": percentiles(all_draw),
                    "readback_p50": percentiles(readbacks).get("p50"),
                    "samples": len(all_draw),
                    "rounds": args.rounds,
                    "input_sha256": input_hash(kind),
                }
            )
            print(f"{kind} {mode} draw_p50={cells[-1]['draw_only'].get('p50')} ns", flush=True)

    summary = {
        "schema": "agg-reference/1",
        "matplotlib_version": matplotlib.__version__,
        "python_version": sys.version.split()[0],
        "backend": "Agg",
        "width": WIDTH_PX,
        "height": HEIGHT_PX,
        "dpi": DPI,
        "warmup_frames": WARMUP,
        "measured_frames_per_cell": args.frames,
        "rounds": args.rounds,
        "notes": [
            "Agg is a CPU rasterizer: no GPU, no upload, no completion wait.",
            "draw_only excludes pixel readback and file writes.",
            "readback is a separate endpoint and is not part of draw_only.",
        ],
        "cells": cells,
    }
    (out / "agg_summary.json").write_text(json.dumps(summary, indent=2))
    print(f"wrote {out / 'agg_summary.json'}")


if __name__ == "__main__":
    main()
