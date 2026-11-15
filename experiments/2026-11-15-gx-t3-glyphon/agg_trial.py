"""Agg counterpart for the T3 text baseline scene.

Draws the same 800x600 / 100 DPI chart as the gx-t3-glyphon experiment:
one curve, 6 x ticks, 6 y ticks, two axis names and a 14 pt title, all on
DejaVu Sans with SimHei fallback for CJK. Reports the same three endpoints
the Rust experiment reports, so the two sets of numbers are comparable.

This is a trial comparison, not the R1.3 gate. It pins the local
Matplotlib version instead of requiring 3.11.2.
"""

import hashlib
import json
import sys
from pathlib import Path
from time import perf_counter_ns

import matplotlib

matplotlib.use("Agg")

import numpy as np
from matplotlib.backends.backend_agg import FigureCanvasAgg
from matplotlib.figure import Figure
from matplotlib import font_manager

WIDTH = 800
HEIGHT = 600
DPI = 100
LABEL_PT = 10
TITLE_PT = 14
WARMUP = 16
MEASURED = 128
BATCH_FRAMES = 16
BATCH_ROUNDS = 8
PLOT_RECT = (90.0, 96.38889016045465, 640.0, 413.61110983954535)


def curve():
    steps = 64
    x = np.array([step * 10.0 / steps for step in range(1, steps + 1)])
    y = 5.0 + 4.0 * np.sin(x * 0.6)
    return np.concatenate(([0.0], x)), np.concatenate(([1.0], y))


def build_figure():
    matplotlib.rcParams["font.family"] = ["DejaVu Sans", "SimHei"]
    matplotlib.rcParams["axes.unicode_minus"] = True
    figure = Figure(
        figsize=(WIDTH / DPI, HEIGHT / DPI),
        dpi=DPI,
        facecolor="white",
        layout="none",
    )
    canvas = FigureCanvasAgg(figure)
    left, bottom, width, height = PLOT_RECT
    axes = figure.add_axes(
        [left / WIDTH, bottom / HEIGHT, width / WIDTH, height / HEIGHT]
    )
    axes.set_xlim(0.0, 10.0)
    axes.set_ylim(0.0, 10.0)
    axes.set_xticks(np.linspace(0.0, 10.0, 6))
    axes.set_yticks(np.linspace(0.0, 10.0, 6))
    axes.tick_params(
        axis="both",
        which="major",
        labelsize=LABEL_PT,
        length=3.5,
        width=0.8,
        pad=3.5,
        direction="out",
    )
    axes.set_xlabel("时间 (s)", fontsize=LABEL_PT)
    axes.set_ylabel("温度 (°C)", fontsize=LABEL_PT)
    axes.set_title("GX-T3 文字基线", fontsize=TITLE_PT)
    x, y = curve()
    (line,) = axes.plot(
        x,
        y,
        color="#1a4ccc",
        linewidth=1.5,
        solid_capstyle="butt",
        solid_joinstyle="miter",
        antialiased=True,
    )
    return figure, canvas, line, x, y


def percentiles(values):
    ordered = sorted(values)
    if not ordered:
        return {"p50_ns": 0.0, "p95_ns": 0.0, "p99_ns": 0.0}

    def pick(percentile):
        rank = int(np.ceil(percentile / 100.0 * len(ordered)))
        return float(ordered[max(0, min(rank - 1, len(ordered) - 1))])

    return {"p50_ns": pick(50.0), "p95_ns": pick(95.0), "p99_ns": pick(99.0)}


def main():
    out_dir = Path(sys.argv[1])
    out_dir.mkdir(parents=True, exist_ok=True)

    figure, canvas, line, x, y = build_figure()
    canvas.draw()
    png_path = out_dir / "chart.png"
    figure.savefig(png_path, dpi=DPI, facecolor="white")

    samples = []
    with matplotlib.rc_context(
        {"path.simplify": False, "path.snap": False, "agg.path.chunksize": 0}
    ):
        for _ in range(WARMUP):
            canvas.draw()

        for iteration in range(MEASURED):
            total_start = perf_counter_ns()
            line.set_data(x, y)
            canvas.draw()
            rgba = canvas.buffer_rgba()
            cpu_submit_ns = perf_counter_ns() - total_start
            if rgba.nbytes != WIDTH * HEIGHT * 4:
                raise RuntimeError("unexpected RGBA output size")
            samples.append(
                {
                    "mode": "hot",
                    "iteration": iteration,
                    "cpu_submit_ns": cpu_submit_ns,
                    "gpu_tail_wait_ns": 0,
                    "frame_completion_ns": cpu_submit_ns,
                }
            )

        batches = []
        for _ in range(BATCH_ROUNDS):
            batch_start = perf_counter_ns()
            enqueue_total = 0
            for _ in range(BATCH_FRAMES):
                frame_start = perf_counter_ns()
                line.set_data(x, y)
                canvas.draw()
                canvas.buffer_rgba()
                enqueue_total += perf_counter_ns() - frame_start
            batch_completion_ns = perf_counter_ns() - batch_start
            batches.append(
                {
                    "mode": "batch",
                    "frames": BATCH_FRAMES,
                    "enqueue_cadence_ns": enqueue_total // BATCH_FRAMES,
                    "batch_completion_ns": batch_completion_ns,
                    "per_frame_completion_ns": batch_completion_ns // BATCH_FRAMES,
                }
            )

    cpu = [s["cpu_submit_ns"] for s in samples]
    summary = {
        "schema": "gx-t3-glyphon-agg-trial-v1",
        "generated_by": "experiments/2026-11-15-gx-t3-glyphon/agg_trial.py",
        "width": WIDTH,
        "height": HEIGHT,
        "dpi": DPI,
        "backend": matplotlib.get_backend(),
        "matplotlib": matplotlib.__version__,
        "numpy": np.__version__,
        "python": sys.version,
        "png_sha256": hashlib.sha256(png_path.read_bytes()).hexdigest(),
        "font": font_manager.findfont("DejaVu Sans"),
        "labels": 15,
        "warmup": WARMUP,
        "measured": MEASURED,
        "hot_cpu_submit": percentiles(cpu),
        "hot_gpu_tail_wait": percentiles([0] * len(cpu)),
        "hot_frame_completion": percentiles(cpu),
        "throughput": batches,
        "notes": [
            "Agg is synchronous: canvas.draw returns after every pixel is written",
            "gpu_tail_wait_ns is always zero for Agg, so frame_completion equals cpu_submit",
            "buffer_rgba is inside the endpoint because Agg has no separate submit step",
            "this is a trial comparison, not the R1.3 gate",
        ],
    }
    (out_dir / "summary.json").write_text(
        json.dumps(summary, indent=2, ensure_ascii=False), encoding="utf-8"
    )
    print(
        f"agg {matplotlib.__version__} hot cpu_submit p50 "
        f"{summary['hot_cpu_submit']['p50_ns'] / 1000:.1f} us, "
        f"batch per-frame {batches[0]['per_frame_completion_ns'] / 1000:.1f} us"
    )


if __name__ == "__main__":
    main()
