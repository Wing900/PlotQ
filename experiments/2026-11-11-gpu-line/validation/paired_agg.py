"""Official Agg side of the frozen, shared-input CPU-readable-output benchmark."""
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


def main():
    input_path, output_path = map(Path, sys.argv[1:])
    raw = input_path.read_bytes()
    workload = json.loads(raw)
    if matplotlib.__version__ != "3.11.2" or workload["schema_version"] != 1:
        raise ValueError("expected locked official Matplotlib 3.11.2")
    if workload["mode"] not in {"static", "pan", "update"}:
        raise ValueError("unknown workload")
    warmup = workload["warmup_frames"]
    count = workload["measured_frames"]
    if warmup < 1 or count < 20 or len(workload["views"]) != warmup + count:
        raise ValueError("invalid frame inventory")
    data = [np.asarray(points, dtype=np.float64) for points in workload["data"]]
    cap = workload.get("cap", "butt")
    join = workload.get("join", "bevel")
    width_points = float(workload.get("width_points", 2.0))
    if cap not in {"butt", "round"} or join not in {"miter", "bevel", "round"}:
        raise ValueError("unsupported cap/join")
    if not np.isfinite(width_points) or width_points <= 0:
        raise ValueError("invalid width_points")
    samples = []
    with matplotlib.rc_context({"path.simplify": False, "path.snap": False, "agg.path.chunksize": 0}):
        figure = Figure(figsize=(6.4, 4.8), dpi=100, facecolor="white", layout="none")
        canvas = FigureCanvasAgg(figure)
        axes = figure.add_axes([0, 0, 1, 1])
        axes.set_axis_off()
        axes.set(xlim=(0, 1), ylim=(0, 1), autoscale_on=False)
        line, = axes.plot(data[0][:, 0], data[0][:, 1], color="black", linewidth=width_points,
                          solid_capstyle=cap, solid_joinstyle=join,
                          antialiased=True, snap=False)
        for index, view in enumerate(workload["views"]):
            started = perf_counter_ns()
            if workload["mode"] == "update":
                points = data[index % 2]
                line.set_data(points[:, 0], points[:, 1])
            if workload["mode"] == "pan":
                axes.set_xlim(view[:2])
                axes.set_ylim(view[2:])
            canvas.draw()
            rgba = bytes(canvas.buffer_rgba())
            elapsed = perf_counter_ns() - started
            if len(rgba) != 640 * 480 * 4:
                raise ValueError("unexpected RGBA size")
            if index >= warmup:
                samples.append(elapsed)
    identity = {"matplotlib": matplotlib.__version__, "backend": matplotlib.get_backend(),
                "python": sys.version, "executable": sys.executable, "numpy": np.__version__,
                "agg_sha256": hashlib.sha256(Path(_backend_agg.__file__).read_bytes()).hexdigest()}
    with output_path.open("x", encoding="utf-8") as stream:
        json.dump({"schema_version": 1, "endpoint": "update_and_draw_to_completion",
                   "input_sha256": hashlib.sha256(raw).hexdigest(),
                   "samples_ns": samples, "identity": identity}, stream, indent=2)


if __name__ == "__main__":
    main()
