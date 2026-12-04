"""Official Agg reference entry for the C04 order/clip scenes.

This script answers one question: for the exact display-space inputs in
``scenes/order-clip-scenes.json``, what does Matplotlib's own Agg backend hand to
``RendererAgg::set_clipbox`` and which integer box does that function produce?

It never writes an image. It draws each Artist into a recording renderer derived
from ``RendererBase`` so the real ``Artist.draw`` path runs, including
``Artist._set_gc_clip``, and records the ``Bbox`` that Matplotlib puts on the
graphics context. That ``Bbox`` is ``gc.cliprect``, the exact input of
``set_clipbox``.

The integer box is derived here from the published C++ body because the binding
exposes no setter or getter for it:

    src/_backend_agg.h:1205-1217
        if (x1 != 0 || y1 != 0 || x2 != 0 || y2 != 0)
            clip_box(max(floor(x1 + 0.5), 0),
                     max(floor(height - y1 + 0.5), 0),
                     min(floor(x2 + 0.5), width),
                     min(floor(height - y2 + 0.5), height));
        else
            clip_box(0, 0, width, height);

Note the naming trap: ``agg::rect_d`` calls the lower-left corner ``(x1, y1)``
and the upper-right corner ``(x2, y2)``; ``Bbox`` calls them ``(x0, y0)`` and
``(x1, y1)``. The mapping below keeps the C++ meaning.

Environment: CPython 3.12.1, Matplotlib 3.11.2 wheel from
``environments/baseline/requirements.lock``, Agg backend, ``MPLCONFIGDIR`` set to
a scratch directory. This entry is UNRUN in the current round; only
``python -m py_compile`` was applied.

Usage:
    .venv-baseline/Scripts/python.exe reference/agg_clip_reference.py \
        scenes/order-clip-scenes.json --out output/c04-order-clip/reference.json
"""

from __future__ import annotations

import argparse
import json
import math
import sys
from operator import attrgetter
from pathlib import Path

import matplotlib

matplotlib.use("Agg", force=True)

from matplotlib.backend_bases import GraphicsContextBase, RendererBase  # noqa: E402
from matplotlib.figure import Figure  # noqa: E402
from matplotlib.lines import Line2D  # noqa: E402
from matplotlib.patches import PathPatch  # noqa: E402
from matplotlib.path import Path  # noqa: E402
from matplotlib.transforms import Bbox  # noqa: E402

SOURCE_COMMIT = "d3ca9172e392048ec242b90e8423e88d1a3000b2"


class RecordingGC(GraphicsContextBase):
    """Graphics context that keeps Matplotlib's clip rectangle observable."""


class RecordingRenderer(RendererBase):
    """Renderer that records the clip box of every draw call, writing no pixels."""

    def __init__(self, width: int, height: int, dpi: float) -> None:
        super().__init__()
        self.width = width
        self.height = height
        self.dpi = dpi
        self.events: list[dict[str, object]] = []

    def new_gc(self) -> RecordingGC:
        gc = RecordingGC()
        gc.set_foreground((0.0, 0.0, 0.0, 1.0))
        return gc

    def _record(self, kind: str, gc: GraphicsContextBase) -> None:
        rect = gc.get_clip_rectangle()
        self.events.append(
            {
                "kind": kind,
                "clip_rectangle": None
                if rect is None
                else [float(rect.x0), float(rect.y0), float(rect.x1), float(rect.y1)],
            }
        )

    def draw_path(self, gc, path, transform, rgbFace=None):
        self._record("path", gc)

    def draw_markers(self, gc, marker_path, marker_trans, path, trans, rgbFace=None):
        self._record("markers", gc)

    def draw_text(self, gc, x, y, s, prop, angle, ismath=False, mtext=None):
        self._record("text", gc)

    def draw_image(self, gc, x, y, im, transform=None):
        self._record("image", gc)

    def draw_text_image(self, gc, x, y, image, angle, image_size, prop, antialiased):
        self._record("text_image", gc)

    def get_text_width_height_descent(self, s, prop, ismath):
        return 1.0, 1.0, 1.0

    def points_to_pixels(self, points):
        return points * self.dpi / 72.0

    def flipy(self) -> bool:
        return False


def agg_clipbox(rect: list[float] | None, width: int, height: int) -> dict[str, object]:
    """Reproduce ``RendererAgg::set_clipbox`` for one display-space rectangle."""
    if rect is None:
        return {
            "status": "no-clip-rectangle",
            "raw": [0, 0, width, height],
            "note": "GraphicsContext has no clip rectangle; the renderer keeps the full target.",
        }
    x1, y1, x2, y2 = rect
    if x1 == 0.0 and y1 == 0.0 and x2 == 0.0 and y2 == 0.0:
        return {
            "status": "all-zero-sentinel",
            "raw": [0, 0, width, height],
            "normalized": [0, 0, width, height],
            "note": "Agg treats an all-zero rect as no clip. PlotQ resolves it to Empty and documents the divergence.",
        }
    raw = [
        max(math.floor(x1 + 0.5), 0),
        max(math.floor(height - y1 + 0.5), 0),
        min(math.floor(x2 + 0.5), width),
        min(math.floor(height - y2 + 0.5), height),
    ]
    normalized = [
        min(raw[0], raw[2]),
        min(raw[1], raw[3]),
        max(raw[0], raw[2]),
        max(raw[1], raw[3]),
    ]
    return {
        "status": "derived",
        "raw": raw,
        "normalized": normalized,
        "note": "raw comes from set_clipbox; normalized applies agg::rect_base::normalize inside clip_box.",
    }


def display_bbox(rect: dict[str, float]) -> Bbox:
    return Bbox.from_extents(rect["x0"], rect["y0"], rect["x1"], rect["y1"])


def build_artist(scene: dict, entry: dict, figure: Figure):
    width = scene["frame"]["width"]
    height = scene["frame"]["height"]
    style = entry.get("style", {})
    if entry["kind"] == "line":
        points = entry["points"]
        artist = Line2D(
            [x / width for x, _ in points],
            [y / height for _, y in points],
            transform=figure.transFigure,
        )
        artist.set_solid_capstyle(style.get("solid_capstyle", "butt"))
        artist.set_solid_joinstyle(style.get("solid_joinstyle", "miter"))
        artist.set_marker(None)
    elif entry["kind"] == "path":
        points = entry["points"]
        vertices = [(x / width, y / height) for x, y in points]
        codes = [Path.MOVETO] + [Path.LINETO] * (len(vertices) - 1)
        artist = PathPatch(
            Path(vertices, codes),
            transform=figure.transFigure,
            facecolor="none",
        )
        artist.set_capstyle(style.get("solid_capstyle", "butt"))
        artist.set_joinstyle(style.get("solid_joinstyle", "miter"))
    else:
        raise ValueError(f"unsupported kind {entry['kind']!r}")
    artist.set_linewidth(float(style.get("linewidth", 1.0)))
    artist.set_color(style.get("color", "#000000"))
    clip = entry.get("clip")
    artist.set_clip_box(None if clip is None else display_bbox(clip))
    return artist


def run_scene(scene: dict) -> dict[str, object]:
    frame = scene["frame"]
    width = int(frame["width"])
    height = int(frame["height"])
    dpi = float(frame["dpi"])
    figure = Figure(figsize=(width / dpi, height / dpi), dpi=dpi)
    figure.patch.set_visible(False)
    renderer = RecordingRenderer(width, height, dpi)

    artists = [build_artist(scene, entry, figure) for entry in scene["artists"]]
    for artist in artists:
        artist.set_figure(figure)

    # Matplotlib: child-list order, then a stable sort by zorder
    # (axes/_base.py:3325-3346). insertion_index is the child-list position, so
    # the explicit key is the same total order even when indices repeat.
    ordered = sorted(
        zip(scene["artists"], artists),
        key=lambda pair: (pair[0]["zorder"], pair[0]["insertion_index"]),
    )

    draws = []
    for entry, artist in ordered:
        renderer.events.clear()
        artist.draw(renderer)
        draws.append(
            {
                "slot": entry["slot"],
                "kind": entry["kind"],
                "zorder": entry["zorder"],
                "insertion_index": entry["insertion_index"],
                "events": list(renderer.events),
                "clipbox": agg_clipbox(
                    renderer.events[0]["clip_rectangle"] if renderer.events else None,
                    width,
                    height,
                ),
            }
        )

    return {
        "scene": scene["name"],
        "purpose": scene.get("purpose"),
        "matplotlib": matplotlib.__version__,
        "backend": matplotlib.get_backend(),
        "source_commit": SOURCE_COMMIT,
        "frame": frame,
        "order": [entry["slot"] for entry, _ in ordered],
        "draws": draws,
        "image_written": False,
    }


def run_resize(scene: dict, resize: dict) -> dict[str, object]:
    """Same display rect on the resized target: proves the clip layer never rescales."""
    frame = resize["frame"]
    width = int(frame["width"])
    height = int(frame["height"])
    dpi = float(frame["dpi"])
    figure = Figure(figsize=(width / dpi, height / dpi), dpi=dpi)
    renderer = RecordingRenderer(width, height, dpi)
    rect = resize["rect"]
    points = [(rect["x0"], rect["y0"]), (rect["x1"], rect["y1"])]
    line = Line2D(
        [x / width for x, _ in points],
        [y / height for _, y in points],
        transform=figure.transFigure,
    )
    line.set_figure(figure)
    line.set_marker(None)
    line.set_clip_box(display_bbox(rect))
    line.draw(renderer)
    return {
        "scene": f"{scene['name']}:resize",
        "frame": frame,
        "rect": rect,
        "events": list(renderer.events),
        "clipbox": agg_clipbox(
            renderer.events[0]["clip_rectangle"] if renderer.events else None,
            width,
            height,
        ),
        "image_written": False,
    }


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("scenes", type=Path)
    parser.add_argument("--out", type=Path)
    args = parser.parse_args(argv)

    document = json.loads(args.scenes.read_text(encoding="utf-8"))
    results = []
    for scene in document["scenes"]:
        if "artists" in scene:
            results.append(run_scene(scene))
            if "resize" in scene and "rect" in scene["resize"]:
                results.append(run_resize(scene, scene["resize"]))
        else:
            results.append(
                {
                    "scene": scene["name"],
                    "status": "NOT_COVERED",
                    "reason": "No artists array: this scene exercises typed errors, filtering or plan reuse. "
                    "The official entry reports only gc.cliprect inputs and set_clipbox outputs.",
                }
            )
    payload = json.dumps(
        {
            "schema": "gx.c04.order_clip.reference/1",
            "matplotlib": matplotlib.__version__,
            "matplotlib_path": str(Path(matplotlib.__file__).resolve()),
            "backend": matplotlib.get_backend(),
            "source_commit": SOURCE_COMMIT,
            "status": "UNRUN",
            "scenes": results,
        },
        indent=2,
        sort_keys=False,
    )
    if args.out is None:
        print(payload)
    else:
        args.out.parent.mkdir(parents=True, exist_ok=True)
        args.out.write_text(payload + "\n", encoding="utf-8")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
