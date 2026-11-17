"""Agg reference renderer for the marker spike.

Draws a marker scene with Matplotlib's Agg backend at an explicit pixel size and
writes the straight RGBA8 buffer. The spike compares this image against the GPU
candidate's straight export.

Usage:

    python agg_reference.py input.json output.rgba

`input.json` holds display-space offsets (bottom-left origin, y up, physical
pixels), the marker code, the per-point size in points squared, the face and
edge colours as straight sRGB8 plus alpha, the linewidth in points, the DPI and
the image size. The script converts to Agg's top-left origin itself so the
caller keeps one coordinate mapping.

The canvas is created with `matplotlib.figure.Figure` and `FigureCanvasAgg`
directly: no pyplot, no global state. The DPI is passed in so `set_sizes`
applies the same `sqrt(s) * dpi / 72` the candidate uses.
"""

import json
import sys

import matplotlib

matplotlib.use("Agg")

from matplotlib.backends.backend_agg import FigureCanvasAgg  # noqa: E402
from matplotlib.collections import PathCollection  # noqa: E402
from matplotlib.figure import Figure  # noqa: E402
from matplotlib.markers import MarkerStyle  # noqa: E402
from matplotlib.path import Path  # noqa: E402
from matplotlib.transforms import Affine2D  # noqa: E402


def marker_path(code: str) -> Path:
    """The marker path in units of the marker size, centred on the origin.

    `MarkerStyle.get_transform()` carries a translation as well as a scale: the
    square's path is `(0, 0)..(1, 1)` with a `-0.5` offset, so applying only the
    scale would leave it anchored at a corner.
    """
    style = MarkerStyle(code)
    matrix = style.get_transform().get_matrix()
    affine = Affine2D(matrix)
    return style.get_path().transformed(affine)


def colour(value):
    if value is None:
        return "none"
    return (value[0] / 255.0, value[1] / 255.0, value[2] / 255.0, value[3] / 255.0)


def main() -> int:
    if len(sys.argv) != 3:
        print("usage: agg_reference.py input.json output.rgba", file=sys.stderr)
        return 2
    with open(sys.argv[1], "r", encoding="utf-8") as handle:
        spec = json.load(handle)
    width = int(spec["width"])
    height = int(spec["height"])
    dpi = float(spec["dpi"])
    figure = Figure(figsize=(width / dpi, height / dpi), dpi=dpi, frameon=False)
    canvas = FigureCanvasAgg(figure)
    axes = figure.add_axes((0.0, 0.0, 1.0, 1.0))
    axes.set_xlim(0.0, float(width))
    axes.set_ylim(0.0, float(height))
    axes.set_axis_off()
    axes.patch.set_visible(False)
    figure.patch.set_facecolor((0.0, 0.0, 0.0, 0.0))
    figure.patch.set_alpha(0.0)

    # `layers` draws one PathCollection per entry, in order, so a scene with
    # per-artist colours gets the same painter order the candidate uses. A
    # single-layer spec keeps the flat form.
    layers = spec.get("layers")
    if layers is None:
        layers = [
            {
                "offsets": spec["offsets"],
                "sizes": spec["sizes"],
                "marker": spec["marker"],
                "face": spec.get("face"),
                "edge": spec.get("edge"),
                "linewidth": spec.get("linewidth", 0.0),
                "colors": spec.get("colors"),
            }
        ]
    for layer in layers:
        offsets = [(float(x), float(y)) for x, y in layer["offsets"]]
        sizes = [float(value) for value in layer["sizes"]]
        # A per-point colour array draws one Collection whose markers differ,
        # which is the shape the candidate's per-instance colour stream has.
        per_point = layer.get("colors")
        if per_point:
            facecolors = [colour(value) for value in per_point]
        else:
            facecolors = colour(layer.get("face"))
        collection = PathCollection(
            [marker_path(layer["marker"])],
            sizes=sizes,
            offsets=offsets,
            transOffset=axes.transData,
            facecolors=facecolors,
            edgecolors=colour(layer.get("edge")),
            linewidths=float(layer.get("linewidth", 0.0)),
            antialiaseds=True,
        )
        axes.add_collection(collection)

    canvas.draw()
    rgba = canvas.buffer_rgba()
    with open(sys.argv[2], "wb") as handle:
        handle.write(bytes(rgba))
    return 0


if __name__ == "__main__":
    sys.exit(main())
