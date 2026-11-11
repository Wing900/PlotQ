#!/usr/bin/env python3
"""Generate locked Matplotlib 3.11.2/Agg references for validation frames.

The GX validation runner writes each frame.json first. This script only reads
those frames and writes reference.png / baseline-identity.json with create-new
semantics. It does not compare images or set thresholds.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import sys
from pathlib import Path

import matplotlib

matplotlib.use("Agg")

from matplotlib.backends.backend_agg import FigureCanvasAgg
from matplotlib.figure import Figure
from matplotlib.lines import Line2D


def coord(value):
    if value is None:
        return float("nan")
    if isinstance(value, str):
        token = value.lower()
        if token in {"inf", "+inf", "infinity", "+infinity"}:
            return float("inf")
        if token in {"-inf", "-infinity"}:
            return float("-inf")
        if token == "nan":
            return float("nan")
        raise ValueError(f"unsupported coordinate token: {value}")
    return float(value)


def point(value):
    if value is None:
        return (float("nan"), float("nan"))
    return (coord(value[0]), coord(value[1]))


def write_new_json(path: Path, value: object) -> None:
    with path.open("x", encoding="utf-8") as stream:
        json.dump(value, stream, ensure_ascii=False, indent=2)


def render_frame(frame: dict, directory: Path) -> dict:
    width = int(frame["width"])
    height = int(frame["height"])
    dpi = float(frame["dpi"])
    background = tuple(int(channel) / 255.0 for channel in frame["background"])
    figure = Figure(
        figsize=(width / dpi, height / dpi),
        dpi=dpi,
        facecolor=background,
        layout="none",
    )
    canvas = FigureCanvasAgg(figure)
    axes = figure.add_axes([0.0, 0.0, 1.0, 1.0], facecolor=background)
    axes.set_axis_off()
    axes.set_xlim(frame["x_range"])
    axes.set_ylim(frame["y_range"])
    axes.set_autoscale_on(False)
    for spec in frame["lines"]:
        coordinates = [point(value) for value in spec["points"]]
        x = [value[0] for value in coordinates]
        y = [value[1] for value in coordinates]
        line = Line2D(
            x,
            y,
            color=tuple(float(channel) for channel in spec["color"]),
            linewidth=float(spec["width_points"]),
            linestyle="-",
            marker="None",
            antialiased=True,
            snap=False,
            solid_capstyle=spec["cap"],
            solid_joinstyle=spec["join"],
            clip_on=True,
        )
        line.set_visible(bool(spec["visible"]))
        axes.add_line(line)
    canvas.draw()
    reference = directory / "reference.png"
    with reference.open("xb") as stream:
        canvas.print_png(stream)
    identity = {
        "schema_version": 1,
        "python": sys.version,
        "executable": sys.executable,
        "matplotlib_version": matplotlib.__version__,
        "matplotlib_file": matplotlib.__file__,
        "backend": matplotlib.get_backend(),
        "input_sha256": hashlib.sha256((directory / "frame.json").read_bytes()).hexdigest(),
        "reference_sha256": hashlib.sha256(reference.read_bytes()).hexdigest(),
        "width": width,
        "height": height,
        "dpi": dpi,
        "rc_params": {
            "path.simplify": False,
            "path.snap": False,
            "agg.path.chunksize": 0,
            "figure.autolayout": False,
            "figure.constrained_layout.use": False,
        },
        "scope": "opaque solid-line reference; no text, axes, clip effects or transparency",
        "limitations": [
            "Matplotlib Line2D does not expose stroke miter-limit control",
            "Agg antialiasing differs from GX MSAA 4x",
            "No image threshold is declared by this script",
        ],
    }
    write_new_json(directory / "baseline-identity.json", identity)
    figure.clear()
    return {
        "case": directory.parent.parent.name,
        "frame": directory.name,
        "reference_sha256": identity["reference_sha256"],
        "width": width,
        "height": height,
        "dpi": dpi,
    }


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("run_directory", type=Path)
    args = parser.parse_args()
    if matplotlib.__version__ != "3.11.2":
        raise RuntimeError(
            f"expected official Matplotlib 3.11.2, got {matplotlib.__version__}"
        )
    run = args.run_directory.resolve(strict=True)
    cases_root = run / "cases"
    frames = []
    for frame_path in sorted(cases_root.glob("*/frame-*/frame.json")):
        directory = frame_path.parent
        if (directory / "reference.png").exists() or (
            directory / "baseline-identity.json"
        ).exists():
            raise FileExistsError(f"reference already exists: {directory}")
        frames.append((directory, json.loads(frame_path.read_text(encoding="utf-8"))))
    if not frames:
        raise RuntimeError("no frame.json files found")
    with matplotlib.rc_context(
        {
            "path.simplify": False,
            "path.snap": False,
            "agg.path.chunksize": 0,
            "figure.autolayout": False,
            "figure.constrained_layout.use": False,
            "lines.antialiased": True,
        }
    ):
        results = [render_frame(frame, directory) for directory, frame in frames]
    write_new_json(
        run / "baseline-identity.json",
        {
            "schema_version": 1,
            "matplotlib_version": matplotlib.__version__,
            "python": sys.version,
            "executable": sys.executable,
            "matplotlib_file": matplotlib.__file__,
            "backend": matplotlib.get_backend(),
            "frames": results,
            "scope": "locked official Agg references for GPU line validation",
        },
    )
    print(f"wrote {len(results)} official references")


if __name__ == "__main__":
    main()
