"""Agg reference renderer for the fill spike.

Draws one polygon scene with Matplotlib's Agg backend at an explicit pixel size
and writes the straight RGBA8 buffer. The spike compares this image against the
GPU candidate's straight export.

Usage:

    python agg_reference.py input.json output.rgba
    python agg_reference.py input.json --timing

`input.json` holds display-space points (bottom-left origin, y up, physical
pixels), the straight sRGB8 colour, and the image size. The script converts to
Agg's top-left origin itself so the caller keeps one coordinate mapping.

The canvas is created with `matplotlib.figure.Figure` and `FigureCanvasAgg`
directly: no pyplot, no global state, no DPI scaling.

`--timing` draws `spec["frames"]` times on one canvas and prints a JSON line
with the per-frame `draw()` durations in nanoseconds. Figure and canvas
construction, path building and import cost stay outside the measurement, so
the number is comparable to the GPU candidate's steady-state frame.
"""

import json
import sys
import time

import matplotlib

matplotlib.use("Agg")

from matplotlib.backends.backend_agg import FigureCanvasAgg  # noqa: E402
from matplotlib.figure import Figure  # noqa: E402
from matplotlib.path import Path  # noqa: E402
from matplotlib.patches import PathPatch  # noqa: E402


def build_patch(spec):
    """Build one PathPatch from the spec's rings."""
    colour = spec["colour"]
    face = (
        colour[0] / 255.0,
        colour[1] / 255.0,
        colour[2] / 255.0,
        colour[3] / 255.0,
    )
    rings = spec.get("rings")
    if rings is None:
        rings = [spec["points"]]
    vertices = []
    codes = []
    for ring in rings:
        if len(ring) < 3:
            continue
        closed = [(float(x), float(y)) for x, y in ring]
        if closed[0] != closed[-1]:
            closed.append(closed[0])
        vertices.extend(closed)
        codes.append(Path.MOVETO)
        codes.extend([Path.LINETO] * (len(closed) - 2))
        codes.append(Path.CLOSEPOLY)
    if not vertices:
        return None
    return PathPatch(
        Path(vertices, codes),
        facecolor=face,
        edgecolor="none",
        linewidth=0.0,
        antialiased=True,
    )


def build_patches(spec):
    """Build one PathPatch per entry of `spec["patches"]`, in painter order."""
    patches = []
    for entry in spec["patches"]:
        patch = build_patch(entry)
        if patch is not None:
            patches.append(patch)
    return patches


def main() -> int:
    if len(sys.argv) < 3:
        print("usage: agg_reference.py input.json [output.rgba | --timing]", file=sys.stderr)
        return 2
    timing_mode = sys.argv[2] == "--timing"
    with open(sys.argv[1], "r", encoding="utf-8") as handle:
        spec = json.load(handle)
    width = int(spec["width"])
    height = int(spec["height"])
    dpi = 100.0
    figure = Figure(figsize=(width / dpi, height / dpi), dpi=dpi, frameon=False)
    canvas = FigureCanvasAgg(figure)
    axes = figure.add_axes((0.0, 0.0, 1.0, 1.0))
    axes.set_xlim(0.0, float(width))
    axes.set_ylim(0.0, float(height))
    axes.set_axis_off()
    axes.patch.set_visible(False)
    figure.patch.set_facecolor((0.0, 0.0, 0.0, 0.0))
    figure.patch.set_alpha(0.0)

    if "patches" in spec:
        for patch in build_patches(spec):
            axes.add_patch(patch)
    else:
        patch = build_patch(spec)
        if patch is not None:
            axes.add_patch(patch)

    if timing_mode:
        frames = int(spec.get("frames", 30))
        warmup = int(spec.get("warmup", 5))
        for _ in range(warmup):
            canvas.draw()
        samples = []
        for _ in range(frames):
            start = time.perf_counter_ns()
            canvas.draw()
            samples.append(time.perf_counter_ns() - start)
        print(json.dumps({"draw_ns": samples}))
        return 0

    canvas.draw()
    rgba = canvas.buffer_rgba()
    with open(sys.argv[2], "wb") as handle:
        handle.write(bytes(rgba))
    return 0


if __name__ == "__main__":
    sys.exit(main())
