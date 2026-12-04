#!/usr/bin/env python3
"""Official Matplotlib 3.11.2 / Agg image reference for the C04 scene set.

This entry renders the *same* neutral scene file the PlotQ driver consumes, with a
real ``FigureCanvasAgg``. It writes pixels, not clip-formula records: every
scene point is already a display pixel, so each Artist is placed through
``IdentityTransform`` and nothing is rescaled.

The Figure owns the Artists directly in one container, added in ascending
``insertion_index``. ``FigureBase.draw`` paints ``figure.patch`` first and then
the Artists in a stable ``zorder`` sort over that container, which is exactly
the order the neutral file declares.

Negative controls are rendered here too, on the reference side, because they
prove a scene can *detect* an error. Each control is a documented mutation of
the same scene data: a wrong paint sequence, a leaked clip rectangle, an empty
rectangle drawn unclipped, a clip expanded by half a stroke width, or a frame
that kept the previous frame's pixels. The comparison entry only reads pixels.

This script never compares anything, never writes a threshold and never claims
a pass. Environment: CPython 3.12.1 with the locked Matplotlib wheel from
``environments/baseline/requirements.lock``.

Usage:
    .venv-baseline/Scripts/python.exe reference/agg_image_reference.py \
        scenes/image-scenes.json --run output/c04-order-clip-<stamp> \
        --source-commit d6632875f603fb08002d4449da7655cc1d91ed57
"""

from __future__ import annotations

import argparse
import hashlib
import json
import sys
from pathlib import Path

import matplotlib

matplotlib.use("Agg", force=True)

from matplotlib.backends.backend_agg import FigureCanvasAgg  # noqa: E402
from matplotlib.figure import Figure  # noqa: E402
from matplotlib.lines import Line2D  # noqa: E402
from matplotlib.patches import PathPatch  # noqa: E402
from matplotlib.path import Path as MplPath  # noqa: E402
from matplotlib.transforms import Bbox, IdentityTransform  # noqa: E402

SCHEMA = "gx.c04.order_clip.image_scenes/1"
COMPOSITE_SCHEMA = "gx.c04.composite_image_scenes/1"
SCHEMAS = (SCHEMA, COMPOSITE_SCHEMA)
RECORD_SCHEMA = "gx.c04.order_clip.reference/2"

# Every value that can move a pixel is pinned here and recorded in the identity
# file. `lines.scale_dashes` stays at the official default so the scene pattern
# is measured on the same footing as PlotQ: points, scaled by line width, then
# converted with dpi / 72.
RC_PARAMS = {
    "path.simplify": False,
    "path.snap": False,
    "agg.path.chunksize": 0,
    # Official default. A scene dash pattern and offset are in points, the
    # line width scales them, and the backend converts points to pixels with
    # dpi / 72. PlotQ's `LineDash::scale` applies the same two steps, so `False`
    # would compare two different dash periods.
    "lines.scale_dashes": True,
    "lines.antialiased": True,
    "patch.antialiased": True,
    "figure.autolayout": False,
    "figure.constrained_layout.use": False,
}

PATH_CODES = {
    "move": (MplPath.MOVETO, 1),
    "line": (MplPath.LINETO, 1),
    "quad": (MplPath.CURVE3, 2),
    "cubic": (MplPath.CURVE4, 3),
    "close": (MplPath.CLOSEPOLY, 0),
}


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def write_new(path: Path, data: bytes) -> None:
    """Create a file that must not exist yet."""
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("xb") as stream:
        stream.write(data)


def write_new_json(path: Path, value: object) -> None:
    write_new(path, (json.dumps(value, indent=2, ensure_ascii=False) + "\n").encode("utf-8"))


def cap_style(value: str) -> str:
    """PlotQ names Agg's square_cap rule `square`; Matplotlib calls it `projecting`."""
    if value == "square":
        return "projecting"
    if value in {"butt", "round", "projecting"}:
        return value
    raise ValueError(f"unsupported capstyle {value!r}")


def build_path(commands: list[dict]) -> MplPath:
    vertices: list[tuple[float, float]] = []
    codes: list[int] = []
    for command in commands:
        code = command["code"]
        if code not in PATH_CODES:
            raise ValueError(f"unsupported path command {code!r}")
        mpl_code, count = PATH_CODES[code]
        points = command.get("points", [])
        if code == "close":
            if len(points) > 1:
                raise ValueError("close accepts at most one ignored vertex")
            vertices.append(tuple(points[0]) if points else (float("nan"), float("nan")))
            codes.append(mpl_code)
            continue
        if len(points) != count:
            raise ValueError(f"{code} expects {count} points, got {len(points)}")
        for point in points:
            vertices.append((float(point[0]), float(point[1])))
            codes.append(mpl_code)
    return MplPath(vertices, codes)


def clip_bbox(rect: dict | None) -> Bbox | None:
    """Display-pixel rectangle as the Bbox Matplotlib hands to set_clipbox.

    A reversed rectangle is passed through unchanged, exactly as
    `Artist.set_clip_box` would receive it; `agg::rect_base::normalize` and the
    all-zero sentinel are Agg's job, not this entry's.
    """
    if rect is None:
        return None
    return Bbox.from_extents(rect["x0"], rect["y0"], rect["x1"], rect["y1"])


def expand_rect(rect: dict, amount: float) -> dict:
    return {
        "x0": rect["x0"] - amount,
        "y0": rect["y0"] - amount,
        "x1": rect["x1"] + amount,
        "y1": rect["y1"] + amount,
    }


def paint_sequence(block: dict, control: dict | None) -> list[dict] | None:
    """Return the Artists in paint order for a control, or None for the baseline.

    A wrong implementation is emulated by assigning sequential zorder values in
    the wrong sequence, so Figure's own zorder sort reproduces that sequence.
    Geometry and clip requests stay untouched.
    """
    if control is None:
        return None
    artists = block["artists"]
    kind = control["kind"]
    if kind == "order_grouped_by_kind":
        return sorted(
            artists,
            key=lambda a: (0 if a["kind"] == "path" else 1, a["zorder"], a["insertion_index"]),
        )
    if kind == "order_reverse_ties":
        return sorted(artists, key=lambda a: (a["zorder"], -a["insertion_index"]))
    if kind == "order_insertion_only":
        return sorted(artists, key=lambda a: a["insertion_index"])
    if kind == "order_slot_only":
        return sorted(artists, key=lambda a: (a["zorder"], a["slot"]))
    if kind == "duplicate_blend":
        repeated = next(
            (artist for artist in artists if artist["slot"] == control["duplicate_slot"]),
            None,
        )
        if repeated is None:
            raise ValueError(f"duplicate_slot {control['duplicate_slot']} is not an artist")
        return [*artists, dict(repeated)]
    return None


def clip_mutation(block: dict, control: dict | None) -> tuple[dict, set, dict]:
    """Resolve the per-slot clip rectangle a control asks for."""
    overrides: dict[int, dict | None] = {}
    unclipped: set = set()
    expanded: dict[int, float] = {}
    if control is None:
        return overrides, unclipped, expanded
    by_slot = {artist["slot"]: artist for artist in block["artists"]}
    kind = control["kind"]
    if kind == "clip_override":
        for item in control.get("clip_override", []):
            overrides[item["slot"]] = by_slot[item["rect_from_slot"]]["clip"]
    elif kind == "unclip_slots":
        unclipped.update(control.get("unclip_slots", []))
    elif kind == "expand_clips":
        for item in control.get("expand_clips", []):
            expanded[item["slot"]] = float(item["expand_px"])
    elif kind == "zip_clip_table_unfiltered":
        sequence = sorted(block["artists"], key=lambda a: (a["zorder"], a["insertion_index"]))
        for position, artist in enumerate(sequence):
            overrides[artist["slot"]] = block["artists"][position]["clip"]
    return overrides, unclipped, expanded


def build_artist(entry: dict) -> object:
    style = entry["style"]
    linewidth = float(style["linewidth_pt"])
    transform = IdentityTransform()
    if entry["kind"] == "line":
        points = entry["points"]
        artist = Line2D(
            [float(point[0]) for point in points],
            [float(point[1]) for point in points],
            marker=None,
            transform=transform,
            color=style["color"],
            linewidth=linewidth,
            solid_capstyle=cap_style(style["solid_capstyle"]),
            solid_joinstyle=style["solid_joinstyle"],
        )
        dash = style.get("dash")
        if dash is not None:
            artist.set_linestyle(
                (float(dash["offset_points"]), [float(value) for value in dash["pattern"]])
            )
            artist.set_dash_capstyle(cap_style(dash["cap"]))
            artist.set_dash_joinstyle(dash["join"])
    elif entry["kind"] == "path":
        if style.get("dash") is not None:
            raise ValueError("a curve path cannot carry a dash request")
        artist = PathPatch(
            build_path(entry["commands"]),
            fill=False,
            facecolor="none",
            edgecolor=style["color"],
            linewidth=linewidth,
            capstyle=cap_style(style["solid_capstyle"]),
            joinstyle=style["solid_joinstyle"],
        )
        artist.set_transform(transform)
    else:
        raise ValueError(f"unsupported kind {entry['kind']!r}")
    artist.set_antialiased(True)
    artist.set_snap(False)
    artist.set_clip_on(True)
    artist.set_zorder(float(entry["zorder"]))
    artist.set_visible(bool(entry.get("visible", True)))
    alpha = entry.get("alpha")
    if alpha is not None:
        artist.set_alpha(float(alpha))
    return artist


def render_block(
    scene: dict,
    block: dict,
    target: Path,
    control: dict | None,
    source_frame: Path | None,
    carry: list[dict] | None = None,
) -> dict:
    frame = scene["frame"]
    width = int(frame["width"])
    height = int(frame["height"])
    dpi = float(frame["dpi"])
    background = frame["background"]

    if control is not None and control["kind"] == "frame_replacement":
        if source_frame is None or not source_frame.exists():
            raise FileNotFoundError(f"frame_replacement needs {source_frame}")
        data = source_frame.read_bytes()
        write_new(target, data)
        return {
            "sha256": sha256_bytes(data),
            "width": width,
            "height": height,
            "add_order": None,
            "paint_order": None,
            "artists": None,
            "source_frame": str(source_frame),
            "carried_slots": [],
        }

    overrides, unclipped, expanded = clip_mutation(block, control)
    sequence = paint_sequence(block, control)
    forced = sequence is not None
    if sequence is None:
        sequence = sorted(block["artists"], key=lambda a: a["insertion_index"])
    if carry:
        # A target that was never cleared still holds the previous frame's
        # artists, so they paint before this frame's own content.
        sequence = [*carry, *sequence]

    with matplotlib.rc_context(RC_PARAMS):
        figure = Figure(
            figsize=(width / dpi, height / dpi),
            dpi=dpi,
            facecolor=background,
            layout="none",
        )
        figure.patch.set_facecolor(background)
        figure.patch.set_edgecolor(background)
        figure.patch.set_linewidth(0.0)
        canvas = FigureCanvasAgg(figure)

        add_order: list[int] = []
        zorders: list[float] = []
        recorded = []
        forced_zorder = 0.0
        for entry in sequence:
            slot = entry["slot"]
            rect = entry["clip"]
            if slot in overrides:
                rect = overrides[slot]
            if slot in unclipped:
                rect = None
            if slot in expanded and rect is not None:
                rect = expand_rect(rect, expanded[slot])
            artist = build_artist(entry)
            if forced:
                artist.set_zorder(forced_zorder)
                forced_zorder += 1.0
            artist.set_clip_box(clip_bbox(rect))
            figure.add_artist(artist)
            add_order.append(slot)
            zorders.append(float(artist.get_zorder()))
            clip_box = artist.get_clip_box()
            recorded.append(
                {
                    "slot": slot,
                    "kind": entry["kind"],
                    "zorder": float(artist.get_zorder()),
                    "visible": bool(artist.get_visible()),
                    "clip_box": None
                    if clip_box is None
                    else [
                        float(clip_box.x0),
                        float(clip_box.y0),
                        float(clip_box.x1),
                        float(clip_box.y1),
                    ],
                }
            )
        # FigureBase.draw keeps the child list and applies a stable zorder sort.
        paint_order = [slot for slot, _ in sorted(zip(add_order, zorders), key=lambda p: p[1])]
        canvas.draw()
        drawn_width, drawn_height = canvas.get_width_height()
        if (drawn_width, drawn_height) != (width, height):
            raise RuntimeError(
                f"canvas is {drawn_width}x{drawn_height}, scene declares {width}x{height}"
            )
        target.parent.mkdir(parents=True, exist_ok=True)
        with target.open("xb") as stream:
            canvas.print_png(stream)

    data = target.read_bytes()
    if not data:
        raise RuntimeError(f"{target} is empty")
    return {
        "sha256": sha256_bytes(data),
        "width": width,
        "height": height,
        "add_order": add_order,
        "paint_order": paint_order,
        "artists": recorded,
        "source_frame": None,
        "carried_slots": [] if not carry else [entry["slot"] for entry in carry],
    }


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("scenes", type=Path)
    parser.add_argument("--run", type=Path, required=True)
    parser.add_argument("--source-commit", required=True)
    arguments = parser.parse_args(argv)

    commit = arguments.source_commit.lower()
    if len(commit) != 40 or any(c not in "0123456789abcdef" for c in commit):
        raise SystemExit("--source-commit must be a 40-character hex commit")

    scenes_bytes = arguments.scenes.read_bytes()
    scenes_sha256 = sha256_bytes(scenes_bytes)
    document = json.loads(scenes_bytes.decode("utf-8"))
    if document.get("schema") not in SCHEMAS:
        raise SystemExit(f"unsupported scene schema {document.get('schema')!r}")
    if not matplotlib.get_backend().lower().endswith("agg"):
        raise SystemExit(f"backend is {matplotlib.get_backend()!r}, not Agg")

    reference_root = arguments.run / "reference"
    if (reference_root / "run.json").exists():
        raise SystemExit(f"{reference_root} already holds a reference run")
    reference_root.mkdir(parents=True, exist_ok=True)

    identity = {
        "python": sys.version,
        "executable": sys.executable,
        "matplotlib_version": matplotlib.__version__,
        "matplotlib_file": str(Path(matplotlib.__file__).resolve()),
        "backend": matplotlib.get_backend(),
        "rc_params": RC_PARAMS,
        "artist_transform": "IdentityTransform; scene coordinates are display pixels",
        "figure_patch_edge_linewidth": 0.0,
        "container": "figure.artists via Figure.add_artist, added in insertion_index order",
        "clip_input": "Artist.set_clip_box(Bbox.from_extents(x0, y0, x1, y1)) in display pixels",
        "dash_units": "scene pattern and offset are points; Line2D._scale_dashes multiplies by the line width (lines.scale_dashes=True, the official default) and RendererAgg converts points to pixels with dpi / 72",
        "source_commit": commit,
        "scenes_path": str(arguments.scenes),
        "scenes_sha256": scenes_sha256,
    }

    scene_records = []
    images = 0
    negatives = 0
    for scene in document["scenes"]:
        if not scene.get("image", True):
            scene_records.append(
                {
                    "scene": scene["name"],
                    "image": False,
                    "status": "NOT_APPLICABLE",
                    "reason": "logical-only scene: Agg has no equivalent input for a rejected "
                    "frame, a stale plan or a typed error",
                }
            )
            continue
        scene_dir = reference_root / scene["name"]
        frame_records = []
        for block in scene["frames"]:
            directory = scene_dir / f"frame-{block['index']}"
            reference_path = directory / "reference.png"
            rendered = render_block(scene, block, reference_path, None, None)
            record = {
                "schema": RECORD_SCHEMA,
                "status": "REVIEW_REQUIRED",
                "scene": scene["name"],
                "requirement": scene["requirement"],
                "frame": block["index"],
                "label": block["label"],
                "identity": identity,
                "reference": f"reference/{scene['name']}/frame-{block['index']}/reference.png",
                "reference_sha256": rendered["sha256"],
                "width": rendered["width"],
                "height": rendered["height"],
                "dpi": scene["frame"]["dpi"],
                "add_order": rendered["add_order"],
                "paint_order": rendered["paint_order"],
                "artists": rendered["artists"],
                "rois": [
                    {"name": roi["name"], "bounds": roi["bounds"], "expect": roi["expect"]}
                    for roi in block.get("rois", [])
                ],
                "negative_controls": [],
            }
            images += 1
            control_records = []
            for control in block.get("negative_controls", []):
                control_path = directory / "negative" / f"{control['name']}.png"
                source_frame = None
                if control["kind"] == "frame_replacement":
                    source_frame = (
                        scene_dir / f"frame-{control['use_frame_reference']}" / "reference.png"
                    )
                carry = None
                if control["kind"] == "missing_clear":
                    carried = next(
                        item for item in scene["frames"] if item["index"] == control["carry_from"]
                    )
                    carry = list(carried["artists"])
                mutated = render_block(scene, block, control_path, control, source_frame, carry)
                control_record = {
                    "name": control["name"],
                    "kind": control["kind"],
                    "frame": control["frame"],
                    "must_differ_in": control["must_differ_in"],
                    "min_changed_pixels": control["min_changed_pixels"],
                    "why": control.get("why", ""),
                    "image": (
                        f"reference/{scene['name']}/frame-{block['index']}"
                        f"/negative/{control['name']}.png"
                    ),
                    "sha256": mutated["sha256"],
                    "paint_order": mutated["paint_order"],
                    "source_frame": mutated["source_frame"],
                    "carry_from": control.get("carry_from"),
                    "carried_slots": mutated["carried_slots"],
                    "status": "NOT_RUN",
                    "note": "Deliberately wrong variant. Never a reference, never a candidate; "
                    "the comparison entry uses it only to prove the scene can detect the error.",
                }
                write_new_json(directory / "negative" / f"{control['name']}.json", control_record)
                control_records.append(control_record)
                negatives += 1
            record["negative_controls"] = control_records
            write_new_json(directory / "baseline-identity.json", record)
            frame_records.append(
                {
                    "frame": block["index"],
                    "reference": f"reference/{scene['name']}/frame-{block['index']}/reference.png",
                    "reference_sha256": rendered["sha256"],
                    "negative_controls": [item["name"] for item in control_records],
                }
            )
        scene_records.append(
            {
                "scene": scene["name"],
                "requirement": scene["requirement"],
                "image": True,
                "frames": frame_records,
            }
        )

    scenes_after_sha256 = sha256_bytes(arguments.scenes.read_bytes())
    identity["input_sha256_before"] = scenes_sha256
    identity["input_sha256_after"] = scenes_after_sha256
    identity["input_verified"] = (
        "unchanged" if scenes_after_sha256 == scenes_sha256 else "changed"
    )
    run_record = {
        "schema": RECORD_SCHEMA,
        "status": "REVIEW_REQUIRED",
        "scope": "official Matplotlib/Agg reference images for C04 order and clip scenes; "
        "no comparison, no threshold, no pass claim",
        "identity": identity,
        "image_count": images,
        "negative_control_count": negatives,
        "scenes": scene_records,
    }
    write_new_json(reference_root / "run.json", run_record)
    print(f"wrote {images} reference image(s) and {negatives} negative control(s)")
    print(f"scenes sha256 {scenes_sha256}")
    print(f"matplotlib {matplotlib.__version__} at {identity['matplotlib_file']}")
    if identity["input_verified"] != "unchanged":
        print("error: scene input changed during the run", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
