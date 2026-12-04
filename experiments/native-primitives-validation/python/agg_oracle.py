#!/usr/bin/env python3
"""Agg oracle for the native primitives validation.

Renders every scene the PlotQ driver wrote under `--scene-dir` with the LOCKED
Matplotlib 3.11.2 baseline and writes `agg.rgba` (straight RGBA8, row 0 = top)
next to the driver's `gx.rgba`.

The oracle consumes only `input.json`. It never derives geometry from the
product and the product never derives geometry from it: both arms read the same
frozen scene description, which is what makes the comparison independent.

Contract carried over from `experiments/primitive-spikes/*/agg_reference.py`:

  * `Figure` + `FigureCanvasAgg` directly, no pyplot, no global state;
  * `frameon=False`, `figure.patch.set_alpha(0.0)`, `axes.patch` hidden, so the
    canvas starts fully transparent and the alpha channel is comparable;
  * marker paths come from `MarkerStyle(code).get_path()` transformed by
    `MarkerStyle(code).get_transform()`, which carries the centring offset;
  * the image LUT is the same frozen 8-bin ramp with under/over/bad sentinels.

Usage:

    python agg_oracle.py --scene-dir <dir> [--only <name>] [--dpi 100]
"""

from __future__ import annotations

import argparse
import json
import platform
import sys
from pathlib import Path

import matplotlib

matplotlib.use("Agg")

import matplotlib.pyplot as plt  # noqa: E402
import numpy as np  # noqa: E402
from matplotlib.backends.backend_agg import FigureCanvasAgg  # noqa: E402
from matplotlib.collections import PathCollection  # noqa: E402
from matplotlib.colors import ListedColormap, Normalize  # noqa: E402
from matplotlib.figure import Figure  # noqa: E402
from matplotlib.markers import MarkerStyle  # noqa: E402
from matplotlib.path import Path as MplPath  # noqa: E402
from matplotlib.patches import PathPatch  # noqa: E402
from matplotlib.transforms import Affine2D  # noqa: E402

EXPECTED_VERSION = "3.11.2"
WIDTH = 800
HEIGHT = 600


def marker_path(code: str) -> MplPath:
    """The marker path in units of the marker size, centred on the origin."""
    style = MarkerStyle(code)
    matrix = style.get_transform().get_matrix()
    return style.get_path().transformed(Affine2D(matrix))


def colour(value):
    if value is None:
        return "none"
    return (
        value[0] / 255.0,
        value[1] / 255.0,
        value[2] / 255.0,
        value[3] / 255.0,
    )


def scene_cmap(image: dict) -> ListedColormap:
    """Build the colormap from the scene's own straight RGBA rows.

    The driver packs `lut.rows` for the device and writes the same rows here, so
    both arms describe one colormap. The last three rows are under/over/bad.
    """
    lut = image.get("lut")
    if lut is None:
        raise ValueError("scene carries no lut; the two arms cannot be compared")
    bins = int(lut["bins"])
    rows = [[channel / 255.0 for channel in row] for row in lut["rows"]]
    ramp = rows[:bins]
    under, over, bad = rows[bins : bins + 3]
    cm = ListedColormap(ramp)
    cm.set_under(tuple(under))
    cm.set_over(tuple(over))
    cm.set_bad(tuple(bad))
    return cm


def decode_values(image: dict) -> np.ndarray:
    raw = image["values"]
    values = np.array(
        [np.nan if item == "nan" else float(item) for item in raw],
        dtype=np.float64,
    )
    return values.reshape(int(image["rows"]), int(image["cols"]))


def build_figure(spec: dict, dpi: float) -> tuple[Figure, FigureCanvasAgg]:
    figure = Figure(
        figsize=(WIDTH / dpi, HEIGHT / dpi), dpi=dpi, frameon=False
    )
    canvas = FigureCanvasAgg(figure)
    axes = figure.add_axes((0.0, 0.0, 1.0, 1.0))
    xmin, xmax, ymin, ymax = spec["view"]
    axes.set_xlim(float(xmin), float(xmax))
    axes.set_ylim(float(ymin), float(ymax))
    axes.set_axis_off()
    axes.patch.set_visible(False)
    figure.patch.set_facecolor((0.0, 0.0, 0.0, 0.0))
    figure.patch.set_alpha(0.0)
    return figure, canvas


def draw_scene(spec: dict, dpi: float) -> np.ndarray:
    """Render one scene and return straight RGBA8, row 0 = top."""
    figure, canvas = build_figure(spec, dpi)
    axes = figure.axes[0]

    image = spec.get("image")
    if image is not None:
        values = decode_values(image)
        axes.imshow(
            values,
            cmap=scene_cmap(image),
            norm=Normalize(
                float(image["vmin"]), float(image["vmax"]), clip=bool(image["clip"])
            ),
            interpolation="nearest",
            interpolation_stage="data",
            origin=str(image["origin"]),
            extent=tuple(float(v) for v in image["extent"]),
            aspect="auto",
            alpha=float(image["alpha"]),
        )

    for entry in spec.get("patches", []):
        ring = [(float(x), float(y)) for x, y in entry["points"]]
        if len(ring) < 3:
            continue
        if ring[0] != ring[-1]:
            ring.append(ring[0])
        codes = [MplPath.MOVETO]
        codes.extend([MplPath.LINETO] * (len(ring) - 2))
        codes.append(MplPath.CLOSEPOLY)
        axes.add_patch(
            PathPatch(
                MplPath(ring, codes),
                facecolor=colour(entry["colour"]),
                edgecolor="none",
                linewidth=0.0,
                antialiased=True,
            )
        )

    for layer in spec.get("layers", []):
        offsets = [(float(x), float(y)) for x, y in layer["offsets"]]
        if not offsets:
            continue
        collection = PathCollection(
            [marker_path(layer["marker"])],
            sizes=[float(layer["size"])],
            offsets=offsets,
            transOffset=axes.transData,
            facecolors=colour(layer["face"]),
            edgecolors=colour(layer["edge"]),
            linewidths=float(layer["linewidth"]),
            antialiaseds=True,
        )
        axes.add_collection(collection)

    canvas.draw()
    rgba = np.asarray(canvas.buffer_rgba(), dtype=np.uint8)
    plt.close(figure)
    return rgba


def write_png(path: Path, rgba: np.ndarray) -> None:
    """Write RGBA8 through matplotlib's own writer, no extra dependency."""
    height, width = rgba.shape[:2]
    fig = plt.figure(figsize=(width / 100.0, height / 100.0), dpi=100)
    ax = fig.add_axes([0.0, 0.0, 1.0, 1.0])
    ax.set_axis_off()
    ax.imshow(rgba)
    fig.savefig(path, dpi=100)
    plt.close(fig)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--scene-dir", type=Path, required=True)
    parser.add_argument("--only", type=str, default=None)
    parser.add_argument("--dpi", type=float, default=100.0)
    args = parser.parse_args()

    if matplotlib.__version__ != EXPECTED_VERSION:
        print(
            f"agg oracle: expected matplotlib {EXPECTED_VERSION}, "
            f"got {matplotlib.__version__}",
            file=sys.stderr,
        )
        return 3

    scene_dir = args.scene_dir
    if not scene_dir.is_dir():
        print(f"agg oracle: no such directory {scene_dir}", file=sys.stderr)
        return 2

    scenes = sorted(
        path.parent
        for path in scene_dir.glob("*/input.json")
        if args.only is None or path.parent.name == args.only
    )
    if not scenes:
        print(f"agg oracle: no input.json under {scene_dir}", file=sys.stderr)
        return 2

    rendered = []
    for scene in scenes:
        spec = json.loads((scene / "input.json").read_text(encoding="utf-8"))
        rgba = draw_scene(spec, args.dpi)
        if rgba.shape[0] != HEIGHT or rgba.shape[1] != WIDTH:
            print(
                f"agg oracle: {scene.name} rendered "
                f"{rgba.shape[1]}x{rgba.shape[0]}, expected {WIDTH}x{HEIGHT}",
                file=sys.stderr,
            )
            return 4
        (scene / "agg.rgba").write_bytes(rgba.tobytes())
        write_png(scene / "agg.png", rgba)
        rendered.append(scene.name)
        print(f"agg rendered {scene.name}")

    meta = {
        "backend": "Agg",
        "matplotlib": matplotlib.__version__,
        "python": platform.python_version(),
        "numpy": np.__version__,
        "dpi": args.dpi,
        "size": [WIDTH, HEIGHT],
        "scenes": rendered,
        "interpreter": sys.executable,
    }
    (scene_dir / "agg-meta.json").write_text(
        json.dumps(meta, indent=2) + "\n", encoding="utf-8"
    )
    print(f"agg oracle: {len(rendered)} scenes in {scene_dir}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
