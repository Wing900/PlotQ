"""Measure the official Agg update and in-memory RGBA output path."""

import hashlib
import json
from pathlib import Path
import sys
from time import perf_counter_ns

import matplotlib
import numpy as np

matplotlib.use("Agg")
from matplotlib.backends import _backend_agg
from matplotlib.backends.backend_agg import FigureCanvasAgg
from matplotlib.figure import Figure


def frame(points, phase):
    span = points - 1
    i = np.arange(points, dtype=np.int64)
    t = (8 * i + phase) % (2 * span)
    x = 0.125 + 0.75 * (i / span)
    y = 0.25 + 0.5 * (np.minimum(t, 2 * span - t) / span)
    return x, y


def main():
    input_path, output_path = map(Path, sys.argv[1:])
    if matplotlib.__version__ != "3.11.2":
        raise RuntimeError(f"Expected Matplotlib 3.11.2, found {matplotlib.__version__}")
    raw = input_path.read_bytes()
    workload = json.loads(raw)
    points = workload["points"]
    warmup = workload["warmup_frames"]
    count = workload["measured_frames"]
    if (workload["schema_version"] != 1 or not 2 <= points <= 100_000
            or not 1 <= warmup <= 1000 or not 20 <= count <= 1000):
        raise ValueError("unsupported stroke timing workload")
    frames = [frame(points, 0), frame(points, points // 3)]
    digest = hashlib.sha256()
    for x, y in frames:
        digest.update(np.column_stack((x, y)).astype("<f8", copy=False).tobytes())
    samples = []
    with matplotlib.rc_context({"path.simplify": False, "path.snap": False, "agg.path.chunksize": 0}):
        figure = Figure(figsize=(6.4, 4.8), dpi=100, facecolor="white", layout="none")
        canvas = FigureCanvasAgg(figure)
        axes = figure.add_axes([0, 0, 1, 1])
        axes.set_axis_off()
        axes.set(xlim=(0, 1), ylim=(0, 1), autoscale_on=False)
        (line,) = axes.plot([], [], color="black", linewidth=1, solid_capstyle="butt",
                           solid_joinstyle="miter", antialiased=True, snap=False)
        for i in range(warmup + count):
            x, y = frames[i % 2]
            started = perf_counter_ns()
            line.set_data(x, y)
            canvas.draw()
            rgba = bytes(canvas.buffer_rgba())
            elapsed = perf_counter_ns() - started
            if len(rgba) != 640 * 480 * 4:
                raise RuntimeError("unexpected RGBA output size")
            if i >= warmup:
                samples.append(elapsed)
    with output_path.open("x", encoding="utf-8") as stream:
        json.dump({
            "input_sha256": hashlib.sha256(raw).hexdigest(),
            "frames_sha256": digest.hexdigest(),
            "samples_ns": samples,
            "identity": {"matplotlib": matplotlib.__version__, "backend": matplotlib.get_backend(),
                         "python": sys.version, "executable": sys.executable, "numpy": np.__version__,
                         "agg_sha256": hashlib.sha256(Path(_backend_agg.__file__).read_bytes()).hexdigest()},
        }, stream)


if __name__ == "__main__":
    main()
