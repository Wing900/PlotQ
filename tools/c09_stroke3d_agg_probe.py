"""Line-only Agg latency peer for the PlotQ stroke3d_probe example."""
from math import cos, sin, tau
from time import perf_counter_ns

import argparse

import matplotlib as mpl

mpl.use("Agg")
from matplotlib.backends.backend_agg import FigureCanvasAgg
from matplotlib.figure import Figure
import numpy as np

SIDE, DPI, WARMUP, FRAMES = 512, 100, 48, 240


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--edges", nargs="+", type=int, default=[100, 1000, 4000])
    args = parser.parse_args()
    if any(n <= 0 for n in args.edges):
        parser.error("--edges needs positive values")
    if mpl.__version__ != "3.11.2":
        raise SystemExit(f"Expected Matplotlib 3.11.2, got {mpl.__version__}")
    print(f"Matplotlib {mpl.__version__} + {mpl.get_backend()}, NumPy {np.__version__}")
    print(f"target={SIDE}x{SIDE} warmup={WARMUP} samples={FRAMES} AA=off width_px=2")
    print("edges,p50_ms,p95_ms")
    with mpl.rc_context({"path.simplify": False, "agg.path.chunksize": 0, "figure.autolayout": False, "figure.constrained_layout.use": False, "figure.dpi": DPI}):
        for n in args.edges:
            t = [i / n for i in range(n + 1)]
            xyz = ([0.8 * cos(tau * 4 * u) for u in t],
                   [0.8 * sin(tau * 4 * u) for u in t],
                   [1.6 * u - 0.8 for u in t])
            fig = Figure(figsize=(SIDE / DPI, SIDE / DPI), dpi=DPI, facecolor="black")
            canvas = FigureCanvasAgg(fig)
            ax = fig.add_axes([0, 0, 1, 1], projection="3d", facecolor="black")
            ax.set_axis_off()
            ax.patch.set_visible(False)
            line, = ax.plot(*xyz, color="white", linewidth=2 * 72 / DPI,
                            antialiased=False, solid_capstyle="butt", solid_joinstyle="miter")
            line.set_snap(False)
            ax.set(xlim=(-1, 1), ylim=(-1, 1), zlim=(-1, 1))
            ax.set_box_aspect((4, 4, 3))
            ax.set_proj_type("persp", focal_length=1)
            # Separate the projected 2D viewport from the 3D world limits.
            ax.viewLim.set_points(np.array([[-0.125, -0.125], [0.125, 0.125]]))
            canvas.draw()
            np.testing.assert_allclose(ax.transData.transform([[-0.125, -0.125], [0.125, 0.125]]), [[0, 0], [SIDE, SIDE]], atol=1e-9, rtol=0)
            assert canvas.get_width_height() == (SIDE, SIDE)
            assert ax._dist == 10
            samples = []
            for i in range(WARMUP + FRAMES):
                start = perf_counter_ns()
                ax.view_init(elev=30, azim=1.5 * (i - WARMUP), roll=0)
                canvas.draw()
                end = perf_counter_ns()
                if i >= WARMUP:
                    samples.append((end - start) / 1e6)
            samples.sort()
            print(f"{n},{samples[119]:.3f},{samples[227]:.3f}", flush=True)


if __name__ == "__main__":
    main()
