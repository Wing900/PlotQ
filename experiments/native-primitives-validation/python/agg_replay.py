#!/usr/bin/env python3
"""Agg arm that replays the frozen frame manifest.

Endpoint: update-to-completion. The clock starts before the setter calls and
stops when `canvas.draw()` returns, so setter work and array generation are
inside the measurement on both arms.

Rounding and rotation are deterministic: the chosen round and the frame index
come from the scheduler, never from an internal counter, so a replayed frame
reproduces exactly.

Usage:

    python agg_replay.py --manifest <dir>/frames.json --round 0 --order AB \
        --out <dir>/agg-round0.jsonl
"""

from __future__ import annotations

import argparse
import json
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

WIDTH = 800
HEIGHT = 600
DPI = 100.0

LUT_BINS = 8
LUT_ROWS = [
    [0, 0, 255, 255],
    [36, 0, 219, 255],
    [73, 0, 182, 255],
    [109, 0, 146, 255],
    [146, 0, 109, 255],
    [182, 0, 73, 255],
    [219, 0, 36, 255],
    [255, 0, 0, 255],
    [255, 0, 255, 255],
    [255, 255, 0, 255],
    [0, 0, 0, 0],
]


def scene_cmap(rotation: int = 0) -> ListedColormap:
    """Colormap from the shared straight rows, optionally rotated.

    The rows and their sentinels match `scenes::shared_lut_rows` in the driver,
    so both arms describe one colormap.
    """
    ramp = [[channel / 255.0 for channel in row] for row in LUT_ROWS[:LUT_BINS]]
    shift = rotation % LUT_BINS
    ramp = ramp[shift:] + ramp[:shift]
    under = [channel / 255.0 for channel in LUT_ROWS[LUT_BINS]]
    over = [channel / 255.0 for channel in LUT_ROWS[LUT_BINS + 1]]
    bad = [channel / 255.0 for channel in LUT_ROWS[LUT_BINS + 2]]
    cm = ListedColormap(ramp)
    cm.set_under(tuple(under))
    cm.set_over(tuple(over))
    cm.set_bad(tuple(bad))
    return cm


def new_canvas():
    figure = Figure(figsize=(WIDTH / DPI, HEIGHT / DPI), dpi=DPI)
    canvas = FigureCanvasAgg(figure)
    axes = figure.add_axes((0.0, 0.0, 1.0, 1.0))
    axes.set_xlim(0.0, WIDTH)
    axes.set_ylim(0.0, HEIGHT)
    axes.set_axis_off()
    figure.patch.set_facecolor((1.0, 1.0, 1.0, 1.0))
    return figure, canvas, axes


def marker_artist(spec: dict, offsets: list[list[float]]):
    figure, canvas, axes = new_canvas()
    path = MarkerStyle("o").get_path().transformed(
        MarkerStyle("o").get_transform()
    ).transformed(Affine2D().scale(spec["size"]))
    collection = PathCollection(
        [matplotlib.path.Path(path.vertices, path.codes)],
        offsets=np.array(offsets, dtype=float),
        transOffset=axes.transData,
        facecolors=[
            (
                spec["rgba"][0] / 255.0,
                spec["rgba"][1] / 255.0,
                spec["rgba"][2] / 255.0,
                spec["rgba"][3] / 255.0,
            )
        ],
        edgecolors="none",
    )
    axes.add_collection(collection)
    return figure, canvas, axes, collection


def image_artist(spec: dict, data: list[float]):
    figure, canvas, axes = new_canvas()
    side = int(spec["side"])
    values = np.array(data, dtype=float).reshape(side, side)
    image = axes.imshow(
        values,
        cmap=scene_cmap(0),
        norm=Normalize(0.0, 1.0, clip=False),
        interpolation="nearest",
        interpolation_stage="data",
        extent=(0.0, float(side), 0.0, float(side)),
        aspect="auto",
    )
    return figure, canvas, axes, image


def apply_marker(entry: dict, axes, collection, offsets: list[list[float]]) -> None:
    if "xlim" in entry:
        axes.set_xlim(*entry["xlim"])
        axes.set_ylim(*entry["ylim"])
    if "face" in entry:
        rgba = entry["face"]
        collection.set_facecolors(
            [(rgba[0] / 255.0, rgba[1] / 255.0, rgba[2] / 255.0, rgba[3] / 255.0)]
        )
    if "size" in entry:
        collection.set_sizes([entry["size"]])
    if "offset_delta" in entry:
        index, delta = entry["offset_delta"]
        offsets[int(index)][0] += float(delta)
        collection.set_offsets(np.array(offsets, dtype=float))


def apply_image(entry: dict, axes, image, side: int, base: np.ndarray) -> None:
    if "xlim" in entry:
        axes.set_xlim(*entry["xlim"])
        axes.set_ylim(*entry["ylim"])
    if "vmin" in entry:
        image.set_clim(entry["vmin"], entry["vmax"])
    if "lut_rotation" in entry:
        image.set_cmap(scene_cmap(int(entry["lut_rotation"])))
    if "region" in entry:
        row, column, height, width = (int(v) for v in entry["region"])
        block = image.get_array().copy()
        block[row : row + height, column : column + width] = np.array(
            entry["values"], dtype=float
        ).reshape(height, width)
        image.set_data(block)
    if "roll" in entry:
        shifted = np.roll(base, int(entry["roll"]), axis=None)
        image.set_data(shifted)


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--manifest", required=True)
    parser.add_argument("--round", type=int, required=True)
    parser.add_argument("--order", required=True)
    parser.add_argument("--out", required=True)
    args = parser.parse_args()

    manifest = json.loads(Path(args.manifest).read_text(encoding="utf-8"))
    out_path = Path(args.out)
    out_path.parent.mkdir(parents=True, exist_ok=True)

    measured = 0
    with out_path.open("w", encoding="utf-8") as handle:
        for scene in manifest["scenes"]:
            for block in scene["workloads"]:
                workload = block["workload"]
                if scene["kind"] == "marker":
                    # Every marker workload starts from the same base offsets;
                    # only the `positions` workload evolves them per frame.
                    offsets = [list(point) for point in scene["offsets"]]
                    figure, canvas, axes, collection = marker_artist(scene, offsets)
                else:
                    side = int(scene["side"])
                    base = np.array(scene["data"], dtype=float).reshape(side, side)
                    figure, canvas, axes, image = image_artist(scene, scene["data"])

                canvas.draw()

                for frame in block["frames"]:
                    update_start = time.perf_counter_ns()
                    if scene["kind"] == "marker":
                        apply_marker(frame, axes, collection, offsets)
                    else:
                        apply_image(frame, axes, image, int(scene["side"]), base)
                    canvas.draw()
                    update_ns = time.perf_counter_ns() - update_start
                    if not frame["measured"]:
                        continue
                    measured += 1
                    handle.write(
                        json.dumps(
                            {
                                "scene": scene["scene"],
                                "workload": workload,
                                "round": args.round,
                                "order": args.order,
                                "frame": frame["frame"],
                                "input_sha": frame["sha"],
                                "update_to_completion_ns": update_ns,
                            }
                        )
                        + "\n"
                    )
    print(f"agg round {args.round} ({args.order}): {measured} measured frames -> {out_path}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
