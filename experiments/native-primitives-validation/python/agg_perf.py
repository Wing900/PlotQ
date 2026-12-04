#!/usr/bin/env python3
"""Agg timing arm for the V4 performance comparison.

The PlotQ driver measures `frame_cpu_ns` (model update + prepare + encode +
submit, readback excluded) and `frame_completion_ns` (submit to
`wait_for_last_draw`). The Agg arm has one comparable endpoint: the wall time
of `FigureCanvasAgg.draw()` for the same scene and the same workload. That is
`frame_cpu_ns`'s counterpart, because Agg renders synchronously on the CPU and
has no submit/completion split.

Every scene and workload here mirrors `experiments/native-primitives-validation/
src/performance.rs`:

    marker-1k     1000 circles, s = 25 pt^2, view 0..800 x 0..600
    marker-100k   100000 circles, same style
    image-256     scalar 256x256, 8-bin ramp LUT, extent = the whole canvas
    image-1024    scalar 1024x1024

Workloads per scene are the ones the driver runs. Each workload mutates the
artists the same way the driver mutates its scenes, and the draw is timed
after warmup.

Usage:

    python agg_perf.py --out <dir> [--scale small|formal]
"""

from __future__ import annotations

import argparse
import json
import platform
import statistics
import sys
import time
from pathlib import Path

import matplotlib

matplotlib.use("Agg")

import numpy as np  # noqa: E402
from matplotlib.backends.backend_agg import FigureCanvasAgg  # noqa: E402
from matplotlib.collections import PathCollection  # noqa: E402
from matplotlib.colors import ListedColormap, Normalize  # noqa: E402
from matplotlib.figure import Figure  # noqa: E402
from matplotlib.markers import MarkerStyle  # noqa: E402
from matplotlib.transforms import Affine2D  # noqa: E402

EXPECTED_VERSION = "3.11.2"
WIDTH = 800
HEIGHT = 600
DPI = 100.0
MASK64 = (1 << 64) - 1
U32_HALF = 1 << 31


class Lcg:
    """Bit-faithful port of the driver's `Lcg`."""

    def __init__(self, seed: int) -> None:
        self.state = (seed | 1) & MASK64

    def next_unit(self) -> float:
        self.state = (
            self.state * 6364136223846793005 + 1442695040888963407
        ) & MASK64
        return (self.state >> 11) / float(1 << 53)

    def next_range(self, low: float, high: float) -> float:
        return low + self.next_unit() * (high - low)


def frozen_cmap(bins: int = 8) -> ListedColormap:
    ramp = [
        (
            round(i / (bins - 1) * 255) / 255,
            0.0,
            round((1 - i / (bins - 1)) * 255) / 255,
            1.0,
        )
        for i in range(bins)
    ]
    cm = ListedColormap(ramp)
    cm.set_under((1.0, 0.0, 1.0, 1.0))
    cm.set_over((1.0, 1.0, 0.0, 1.0))
    cm.set_bad((0.0, 0.0, 0.0, 0.0))
    return cm


def marker_path(code: str):
    style = MarkerStyle(code)
    return style.get_path().transformed(Affine2D(style.get_transform().get_matrix()))


def field(side: int, seed: int) -> np.ndarray:
    """The driver's scalar field: LCG plus two NaN plants."""
    rng = Lcg(seed)
    values = np.zeros((side, side))
    for row in range(side):
        for col in range(side):
            u = rng.next_unit()
            v = col / max(side - 1, 1) * 0.75 + row / max(side - 1, 1)
            values[row, col] = min(max(u * 0.25 + v * 0.75, 0.0), 1.2)
    if side > 4:
        cr, cc = side // 2, side // 2
        values[cr, cc] = np.nan
        if cc + 1 < side:
            values[cr, cc + 1] = np.nan
    return values


def new_canvas():
    figure = Figure(figsize=(WIDTH / DPI, HEIGHT / DPI), dpi=DPI, frameon=False)
    canvas = FigureCanvasAgg(figure)
    axes = figure.add_axes((0.0, 0.0, 1.0, 1.0))
    axes.set_xlim(0.0, float(WIDTH))
    axes.set_ylim(0.0, float(HEIGHT))
    axes.set_axis_off()
    axes.patch.set_visible(False)
    figure.patch.set_facecolor((0.0, 0.0, 0.0, 0.0))
    figure.patch.set_alpha(0.0)
    return figure, canvas, axes


def marker_scene(count: int, seed: int):
    rng = Lcg(seed)
    points = [(rng.next_range(0.0, 800.0), rng.next_range(0.0, 600.0)) for _ in range(count)]
    figure, canvas, axes = new_canvas()
    collection = PathCollection(
        [marker_path("o")],
        sizes=[25.0],
        offsets=points,
        transOffset=axes.transData,
        facecolors=[(0.12, 0.47, 0.78, 0.85)],
        edgecolors="none",
        linewidths=0.0,
        antialiaseds=True,
    )
    axes.add_collection(collection)
    return figure, canvas, collection, list(points)


def image_scene(side: int):
    figure, canvas, axes = new_canvas()
    data = field(side, 7)
    image = axes.imshow(
        data,
        cmap=frozen_cmap(8),
        norm=Normalize(0.0, 1.0, clip=False),
        interpolation="nearest",
        interpolation_stage="data",
        origin="upper",
        extent=(0.0, float(WIDTH), 0.0, float(HEIGHT)),
        aspect="auto",
    )
    return figure, canvas, image, data


def marker_name(count: int) -> str:
    """The driver's scene label: `marker-1k`, `marker-100k`."""
    if count >= 1000 and count % 1000 == 0:
        return f"marker-{count // 1000}k"
    return f"marker-{count}"


MARKER_WORKLOADS = ["static", "view", "color", "size", "positions"]
IMAGE_WORKLOADS = [
    "static",
    "view",
    "norm_only",
    "lut_only",
    "data_region",
    "data_full",
    "dimension_change",
]


def time_draw(canvas, warmup: int, frames: int) -> list[int]:
    for _ in range(warmup):
        canvas.draw()
    samples = []
    for _ in range(frames):
        start = time.perf_counter_ns()
        canvas.draw()
        samples.append(time.perf_counter_ns() - start)
    return samples


def run_marker(count: int, seed: int, workloads, sampling) -> list[dict]:
    warmup, frames = sampling
    rows = []
    for workload in workloads:
        figure, canvas, collection, points = marker_scene(count, seed)
        if workload == "view":
            axes = figure.axes[0]
            for frame in range(warmup + frames):
                shift = (frame % 20) * 0.5
                axes.set_xlim(shift, WIDTH + shift)
                start = time.perf_counter_ns()
                canvas.draw()
                if frame >= warmup:
                    rows.append(
                        {
                            "scene": marker_name(count),
                            "workload": workload,
                            "frame_index": frame - warmup,
                            "frame_cpu_ns": time.perf_counter_ns() - start,
                        }
                    )
            continue
        if workload == "color":
            for frame in range(warmup + frames):
                value = 0.1 + (frame % 10) * 0.05
                collection.set_facecolors([(value, 0.47, 0.78, 0.85)])
                start = time.perf_counter_ns()
                canvas.draw()
                if frame >= warmup:
                    rows.append(
                        {
                            "scene": marker_name(count),
                            "workload": workload,
                            "frame_index": frame - warmup,
                            "frame_cpu_ns": time.perf_counter_ns() - start,
                        }
                    )
            continue
        if workload == "size":
            for frame in range(warmup + frames):
                size = 16.0 + (frame % 10) * 2.0
                collection.set_sizes([size])
                start = time.perf_counter_ns()
                canvas.draw()
                if frame >= warmup:
                    rows.append(
                        {
                            "scene": marker_name(count),
                            "workload": workload,
                            "frame_index": frame - warmup,
                            "frame_cpu_ns": time.perf_counter_ns() - start,
                        }
                    )
            continue
        if workload == "positions":
            moved = list(points)
            for frame in range(warmup + frames):
                index = frame % len(moved)
                x, y = moved[index]
                moved[index] = (x + 0.5, y)
                collection.set_offsets(moved)
                start = time.perf_counter_ns()
                canvas.draw()
                if frame >= warmup:
                    rows.append(
                        {
                            "scene": marker_name(count),
                            "workload": workload,
                            "frame_index": frame - warmup,
                            "frame_cpu_ns": time.perf_counter_ns() - start,
                        }
                    )
            continue
        for frame, sample in enumerate(time_draw(canvas, warmup, frames)):
            rows.append(
                {
                    "scene": marker_name(count),
                    "workload": workload,
                    "frame_index": frame,
                    "frame_cpu_ns": sample,
                }
            )
    return rows


def run_image(side: int, workloads, sampling) -> list[dict]:
    warmup, frames = sampling
    rows = []
    for workload in workloads:
        figure, canvas, image, data = image_scene(side)
        axes = figure.axes[0]
        if workload == "view":
            for frame in range(warmup + frames):
                shift = (frame % 20) * 0.5
                axes.set_xlim(shift, WIDTH + shift)
                start = time.perf_counter_ns()
                canvas.draw()
                if frame >= warmup:
                    rows.append(
                        {
                            "scene": f"image-{side}",
                            "workload": workload,
                            "frame_index": frame - warmup,
                            "frame_cpu_ns": time.perf_counter_ns() - start,
                        }
                    )
            continue
        if workload == "norm_only":
            for frame in range(warmup + frames):
                image.set_clim(0.0, 1.0 + (frame % 5) * 0.01)
                start = time.perf_counter_ns()
                canvas.draw()
                if frame >= warmup:
                    rows.append(
                        {
                            "scene": f"image-{side}",
                            "workload": workload,
                            "frame_index": frame - warmup,
                            "frame_cpu_ns": time.perf_counter_ns() - start,
                        }
                    )
            continue
        if workload == "lut_only":
            for frame in range(warmup + frames):
                image.set_cmap(frozen_cmap(8 + (frame % 2)))
                start = time.perf_counter_ns()
                canvas.draw()
                if frame >= warmup:
                    rows.append(
                        {
                            "scene": f"image-{side}",
                            "workload": workload,
                            "frame_index": frame - warmup,
                            "frame_cpu_ns": time.perf_counter_ns() - start,
                        }
                    )
            continue
        if workload == "data_region":
            for frame in range(warmup + frames):
                patched = data.copy()
                patched[0, 0] = (frame % 10) / 10.0
                image.set_data(patched)
                start = time.perf_counter_ns()
                canvas.draw()
                if frame >= warmup:
                    rows.append(
                        {
                            "scene": f"image-{side}",
                            "workload": workload,
                            "frame_index": frame - warmup,
                            "frame_cpu_ns": time.perf_counter_ns() - start,
                        }
                    )
            continue
        if workload == "data_full":
            for frame in range(warmup + frames):
                patched = np.roll(data, frame % 7, axis=1)
                image.set_data(patched)
                start = time.perf_counter_ns()
                canvas.draw()
                if frame >= warmup:
                    rows.append(
                        {
                            "scene": f"image-{side}",
                            "workload": workload,
                            "frame_index": frame - warmup,
                            "frame_cpu_ns": time.perf_counter_ns() - start,
                        }
                    )
            continue
        if workload == "dimension_change":
            for frame in range(warmup + frames):
                alt = max(side // 2, 2) if frame % 2 else side
                image.set_data(field(alt, 7))
                start = time.perf_counter_ns()
                canvas.draw()
                if frame >= warmup:
                    rows.append(
                        {
                            "scene": f"image-{side}",
                            "workload": workload,
                            "frame_index": frame - warmup,
                            "frame_cpu_ns": time.perf_counter_ns() - start,
                        }
                    )
            continue
        for frame, sample in enumerate(time_draw(canvas, warmup, frames)):
            rows.append(
                {
                    "scene": f"image-{side}",
                    "workload": workload,
                    "frame_index": frame,
                    "frame_cpu_ns": sample,
                }
            )
    return rows


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--scale", choices=("small", "formal"), default="formal")
    args = parser.parse_args()

    if matplotlib.__version__ != EXPECTED_VERSION:
        print(
            f"agg_perf: expected matplotlib {EXPECTED_VERSION}, "
            f"got {matplotlib.__version__}",
            file=sys.stderr,
        )
        return 3

    sampling = (60, 200) if args.scale == "formal" else (20, 50)
    scenes = (
        [("marker", 1000, 3), ("marker", 100_000, 5), ("image", 256), ("image", 1024)]
        if args.scale == "formal"
        else [("marker", 1000, 3), ("image", 256)]
    )

    args.out.mkdir(parents=True, exist_ok=True)
    raw_path = args.out / "agg-raw.jsonl"
    rows = []
    with raw_path.open("w", encoding="utf-8") as handle:
        for scene in scenes:
            if scene[0] == "marker":
                produced = run_marker(scene[1], scene[2], MARKER_WORKLOADS, sampling)
            else:
                produced = run_image(scene[1], IMAGE_WORKLOADS, sampling)
            for row in produced:
                handle.write(json.dumps(row, sort_keys=True) + "\n")
            rows.extend(produced)
            print(f"agg timed {scene[0]}-{scene[1]}: {len(produced)} frames")

    grouped: dict[tuple[str, str], list[int]] = {}
    for row in rows:
        grouped.setdefault((row["scene"], row["workload"]), []).append(row["frame_cpu_ns"])
    summary = {
        "backend": "Agg",
        "matplotlib": matplotlib.__version__,
        "python": platform.python_version(),
        "numpy": np.__version__,
        "scale": args.scale,
        "warmup": sampling[0],
        "frames": sampling[1],
        "endpoint": "frame_cpu_ns = wall time of FigureCanvasAgg.draw()",
        "scenes": [
            {
                "scene": scene,
                "workload": workload,
                "frames": len(samples),
                "p50_ns": int(statistics.median(samples)),
                "min_ns": min(samples),
                "max_ns": max(samples),
            }
            for (scene, workload), samples in sorted(grouped.items())
        ],
    }
    (args.out / "agg-summary.json").write_text(
        json.dumps(summary, indent=2) + "\n", encoding="utf-8"
    )
    print(f"agg_perf: {len(rows)} frames in {args.out}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
