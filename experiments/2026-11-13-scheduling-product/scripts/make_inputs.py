"""Generate the frozen scheduling-experiment workloads.

Deterministic: no random number generator, only fixed integer formulas. The same
files are read by the old PlotQ driver, the A/B adapters and the Agg reference, so
no side re-derives the scene.

Usage:
    python make_inputs.py <out-dir>
"""

from __future__ import annotations

import json
import math
import sys
from pathlib import Path

WIDTH = 640
HEIGHT = 480
DPI = 100.0
WARMUP = 3
MEASURED = 20
PALETTE = [
    (214, 39, 40),
    (31, 119, 180),
    (44, 160, 44),
    (255, 127, 14),
    (148, 103, 189),
    (140, 86, 75),
    (23, 190, 207),
    (188, 189, 34),
]
SCHEMA = "gx.scheduling.workload/1"


def color(index: int) -> list[float]:
    red, green, blue = PALETTE[index % len(PALETTE)]
    return [red / 255.0, green / 255.0, blue / 255.0, 1.0]


def short_points(index: int) -> list[list[float]]:
    x0 = float((index * 53) % 600)
    y0 = 20.0 + float((index * 29) % 440)
    dy = float(index % 3) - 1.0
    return [[x0, y0], [min(x0 + 24.0, 636.0), y0 + dy * 3.0]]


def long_sin_points(index: int) -> list[list[float]]:
    y0 = 20.0 + float((index * 29) % 440)
    phase = float(index) * 0.37
    return [
        [
            10.0 + 620.0 * k / 127.0,
            y0 + 30.0 * math.sin(k * 0.11 + phase),
        ]
        for k in range(128)
    ]


def cross_points(index: int) -> list[list[float]]:
    offset = 0.25 * float(index % 4)
    if index % 2 == 0:
        y = 40.0 + 20.0 * float(index) + offset
        return [[40.0, y], [600.0, y]]
    x = 40.0 + 20.0 * float(index) + offset
    return [[x, 40.0], [x + 200.0, 240.0]]


def self_points() -> list[list[float]]:
    points: list[list[float]] = []
    for k in range(128):
        x = 120.0 + (k % 16) * 24.0
        y = 120.0 + ((k // 16) % 2) * 80.0
        points.append([x, y])
        points.append([x + 12.0, y + 40.0])
    return points


def dense_points(index: int, count: int) -> list[list[float]]:
    angle = 2.0 * math.pi * float(index) / float(max(count, 1))
    cx = 320.0 + 20.0 * math.cos(angle)
    cy = 240.0 + 20.0 * math.sin(angle)
    dx = 40.0 * math.cos(angle * 3.0)
    dy = 40.0 * math.sin(angle * 3.0)
    return [[cx - dx, cy - dy], [cx + dx, cy + dy]]


def alt_points(points: list[list[float]], index: int) -> list[list[float]]:
    shift = 4.0 + float(index % 5)
    return [[x + shift, y + 2.0] for x, y in points]


def artist(
    index: int,
    points: list[list[float]],
    alpha: float,
    cap: str = "butt",
    join: str = "bevel",
) -> dict:
    return {
        "id": f"a{index}",
        "rank": index,
        "zorder": float(index),
        "insertion_index": index,
        "color": color(index),
        "width_points": 2.0,
        "cap": cap,
        "join": join,
        "miter_limit": 4.0,
        "dash": None,
        "clip": None,
        "points": points,
        "alt_points": alt_points(points, index),
    }


def workload(
    scenario: str,
    n: int,
    semantic: str,
    mode: str,
    builder,
    cap: str = "butt",
    join: str = "bevel",
) -> dict:
    alpha = 0.5 if semantic == "transparent" else 1.0
    artists = []
    for index in range(n):
        points = builder(index)
        entry = artist(index, points, alpha, cap, join)
        if mode == "static":
            entry["alt_points"] = [list(point) for point in points]
        artists.append(entry)
    return {
        "schema": SCHEMA,
        "id": f"{scenario.lower()}-n{n}-{semantic}-{mode}",
        "scenario": scenario,
        "semantic": semantic,
        "mode": mode,
        "alpha": alpha,
        "frame": {
            "width": WIDTH,
            "height": HEIGHT,
            "dpi": DPI,
            "sample_count": 4,
            "background": [255, 255, 255, 255],
        },
        "warmup_frames": WARMUP,
        "measured_frames": MEASURED,
        "artists": artists,
    }


def jobs() -> list[dict]:
    out: list[dict] = []
    for n in (500, 2000, 5000):
        for semantic in ("opaque", "transparent"):
            for mode in ("static", "update"):
                out.append(workload("Short", n, semantic, mode, short_points))
                out.append(workload("LongSin", n, semantic, mode, long_sin_points))
    out.append(workload("Cross", 16, "transparent", "static", cross_points))
    self_scene = workload("Self", 1, "transparent", "static", lambda _: self_points())
    out.append(self_scene)
    out.append(workload("DenseOverlap", 32, "transparent", "static", lambda i: dense_points(i, 32)))
    return out


def main() -> int:
    out = Path(sys.argv[1] if len(sys.argv) > 1 else "tmp/render-scheduling-experiments/validation-c/inputs")
    out.mkdir(parents=True, exist_ok=True)
    for data in jobs():
        path = out / f"{data['id']}.json"
        with path.open("w", encoding="utf-8", newline="\n") as handle:
            json.dump(data, handle, separators=(",", ":"))
            handle.write("\n")
        print(path)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
