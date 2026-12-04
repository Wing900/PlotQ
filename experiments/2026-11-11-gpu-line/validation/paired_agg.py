"""Official Agg side of the frozen, shared-input paired benchmark.

The readback endpoint includes `buffer_rgba()` and a CPU bytes copy. The
render-target completion endpoint stops when `canvas.draw()` returns.
"""
import hashlib
import json
import sys
from pathlib import Path
from time import perf_counter_ns

import matplotlib
import numpy as np

matplotlib.use("Agg")
from matplotlib.backends import _backend_agg
from matplotlib.backends.backend_agg import FigureCanvasAgg
from matplotlib.figure import Figure
from matplotlib.patches import PathPatch
from matplotlib.path import Path as MplPath


READBACK_ENDPOINT = "update_and_draw_to_completion"
RENDER_COMPLETION_ENDPOINT = "update_and_draw_to_render_target_completion"

PATH_CODE = {"move": (MplPath.MOVETO, 1), "line": (MplPath.LINETO, 1),
             "quad": (MplPath.CURVE3, 2), "cubic": (MplPath.CURVE4, 3),
             "close": (MplPath.CLOSEPOLY, 0)}


def build_path(commands):
    vertices = []
    codes = []
    subpath_start = (float("nan"), float("nan"))
    for command in commands:
        code, count = PATH_CODE[command["code"]]
        if code == MplPath.CLOSEPOLY:
            # CLOSEPOLY carries one vertex that Agg never reads. The seam runs
            # back to the subpath start, so that is the recorded value when the
            # command omits it.
            if len(command["points"]) > 1:
                raise ValueError("path command close expects at most 1 point")
            if command["points"]:
                vertices.append(command["points"][0])
            else:
                vertices.append(subpath_start)
            codes.append(code)
            continue
        if len(command["points"]) != count:
            raise ValueError("path command point count mismatch")
        vertices.extend(command["points"])
        codes.extend([code] * count)
        if code == MplPath.MOVETO:
            subpath_start = tuple(command["points"][0])
    return MplPath(np.asarray(vertices, dtype=np.float64), codes)


def add_paths(axes, specs, cap, join):
    patches = []
    for spec in specs:
        if not np.isfinite(spec["width_points"]) or spec["width_points"] <= 0:
            raise ValueError("invalid path width")
        patch = PathPatch(build_path(spec["commands"]), fill=False,
                          edgecolor="black", linewidth=float(spec["width_points"]),
                          antialiased=True,
                          capstyle="projecting" if cap == "square" else cap,
                          joinstyle=join)
        axes.add_patch(patch)
        patches.append(patch)
    return patches


def main():
    if len(sys.argv) not in {3, 4}:
        raise ValueError("usage: paired_agg.py <input.json> <output.json> [endpoint]")
    input_path, output_path = map(Path, sys.argv[1:3])
    endpoint = sys.argv[3] if len(sys.argv) == 4 else READBACK_ENDPOINT
    if endpoint not in {READBACK_ENDPOINT, RENDER_COMPLETION_ENDPOINT}:
        raise ValueError("unsupported paired endpoint")
    raw = input_path.read_bytes()
    workload = json.loads(raw)
    if matplotlib.__version__ != "3.11.2" or workload["schema_version"] != 1:
        raise ValueError("expected locked official Matplotlib 3.11.2")
    if workload["mode"] not in {"static", "pan", "scale", "update"}:
        raise ValueError("unknown workload")
    warmup = workload["warmup_frames"]
    count = workload["measured_frames"]
    if warmup < 1 or count < 20 or len(workload["views"]) != warmup + count:
        raise ValueError("invalid frame inventory")
    data = [np.asarray(points, dtype=np.float64) for points in workload.get("data", [])]
    curves = bool(workload.get("paths"))
    if curves:
        if "dash" in workload and workload["dash"] is not None:
            raise ValueError("curve and dash cannot be combined")
        if workload["mode"] == "update" and len(workload.get("paths_alt", [])) != len(workload["paths"]):
            raise ValueError("curve update needs a parallel path set")
    elif len(data) != 2 or len(data[0]) < 2 or len(data[0]) != len(data[1]):
        raise ValueError("invalid paired data")
    cap = workload.get("cap", "butt")
    join = workload.get("join", "bevel")
    width_points = float(workload.get("width_points", 2.0))
    if cap not in {"butt", "square", "round"} or join not in {"miter", "bevel", "round"}:
        raise ValueError("unsupported cap/join")
    if not np.isfinite(width_points) or width_points <= 0:
        raise ValueError("invalid width_points")
    # PlotQ "square" is Matplotlib/Agg solid_capstyle="projecting".
    capstyle = "projecting" if cap == "square" else cap
    dash = workload.get("dash")
    if dash is not None:
        pattern = [float(value) for value in dash["pattern"]]
        offset = float(dash["offset"])
        dash_cap = dash["cap"]
        dash_join = dash["join"]
        if (not np.isfinite(offset) or not pattern
                or not all(np.isfinite(value) and value >= 0 for value in pattern)
                or sum(pattern) <= 0
                or dash_cap not in {"butt", "square", "round"}
                or dash_join not in {"miter", "bevel", "round"}):
            raise ValueError("invalid dash")
        dash_capstyle = "projecting" if dash_cap == "square" else dash_cap
        line_style = (offset, tuple(pattern))
    else:
        dash_capstyle = capstyle
        line_style = "solid"
    samples = []
    with matplotlib.rc_context({"path.simplify": False, "path.snap": False, "agg.path.chunksize": 0}):
        figure = Figure(figsize=(6.4, 4.8), dpi=100, facecolor="white", layout="none")
        canvas = FigureCanvasAgg(figure)
        axes = figure.add_axes([0, 0, 1, 1])
        axes.set_axis_off()
        axes.set(xlim=(0, 1), ylim=(0, 1), autoscale_on=False)
        line = None
        patches = []
        if curves:
            patches = add_paths(axes, workload["paths"], cap, join)
        else:
            line, = axes.plot(data[0][:, 0], data[0][:, 1], color="black", linewidth=width_points,
                              linestyle=line_style,
                              solid_capstyle=capstyle, solid_joinstyle=join,
                              dash_capstyle=dash_capstyle, dash_joinstyle=dash["join"] if dash else join,
                              antialiased=True, snap=False)
        for index, view in enumerate(workload["views"]):
            started = perf_counter_ns()
            if workload["mode"] == "update":
                if curves:
                    for patch, spec in zip(patches, workload["paths_alt"]):
                        patch.set_path(build_path(spec["commands"]))
                        patch.set_linewidth(float(spec["width_points"]))
                else:
                    points = data[index % 2]
                    line.set_data(points[:, 0], points[:, 1])
            if workload["mode"] in {"pan", "scale"}:
                axes.set_xlim(view[:2])
                axes.set_ylim(view[2:])
            canvas.draw()
            if endpoint == READBACK_ENDPOINT:
                rgba = bytes(canvas.buffer_rgba())
                if len(rgba) != 640 * 480 * 4:
                    raise ValueError("unexpected RGBA size")
                pixel_readback_bytes = len(rgba)
                readback_calls = 1
            else:
                pixel_readback_bytes = 0
                readback_calls = 0
            elapsed = perf_counter_ns() - started
            if index >= warmup:
                samples.append(elapsed)
    identity = {"matplotlib": matplotlib.__version__, "backend": matplotlib.get_backend(),
                "python": sys.version, "executable": sys.executable, "numpy": np.__version__,
                "agg_sha256": hashlib.sha256(Path(_backend_agg.__file__).read_bytes()).hexdigest()}
    with output_path.open("x", encoding="utf-8") as stream:
        json.dump({"schema_version": 1, "endpoint": endpoint,
                   "input_sha256": hashlib.sha256(raw).hexdigest(),
                   "samples_ns": samples,
                   "pixel_readback_bytes": pixel_readback_bytes,
                   "readback_calls": readback_calls,
                   "identity": identity}, stream, indent=2)


if __name__ == "__main__":
    main()
