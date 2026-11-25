"""Timing peer for gpu_scatter3d_contract::dense_translucent_frame_latency."""
import argparse
from time import perf_counter_ns

import matplotlib as mpl

mpl.use("Agg")
from matplotlib.backends.backend_agg import FigureCanvasAgg
from matplotlib.figure import Figure
import numpy as np

SIDE, DPI, WARMUP, SAMPLES = 512, 100, 24, 120
MASK = (1 << 64) - 1


def cloud(n):
    state = 0x51a7_cafe_1357_2468

    def sample():
        nonlocal state
        state ^= (state << 13) & MASK
        state ^= state >> 7
        state ^= (state << 17) & MASK
        return (state >> 11) / (1 << 53)

    return np.array([(1.8 * ((i + sample()) / n - 0.5),
                      1.8 * (sample() - 0.5), 1.8 * (sample() - 0.5))
                     for i in range(n)], dtype="<f8")


def fnv(data):
    h = 0xcbf29ce484222325
    for byte in data:
        h = ((h ^ byte) * 0x100000001b3) & MASK
    return h


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--size", type=int, choices=(10_000, 100_000))
    parser.add_argument("--mode", choices=("static", "rotate"))
    args = parser.parse_args()
    if (mpl.__version__, np.__version__) != ("3.11.2", "2.5.4"):
        raise SystemExit("Use the pinned baseline environment")
    print(f"Matplotlib {mpl.__version__} + {mpl.get_backend()}, NumPy {np.__version__}", flush=True)
    with mpl.rc_context({"figure.autolayout": False, "figure.constrained_layout.use": False}):
        for n in ((args.size,) if args.size else (10_000, 100_000)):
            xyz = cloud(n)
            print(f"cloud {n}: {fnv(xyz.tobytes()):016x}", flush=True)
            rgba = np.zeros((n, 4))
            rgba[::2, 0] = rgba[1::2, 1] = 1.0
            rgba[:, 3] = float(np.float32(0.12))
            fig = Figure(figsize=(SIDE / DPI, SIDE / DPI), dpi=DPI, facecolor="black")
            canvas = FigureCanvasAgg(fig)
            ax = fig.add_axes([0, 0, 1, 1], projection="3d")
            ax.set_axis_off()
            ax.patch.set_visible(False)
            ax.set(xlim=(-1, 1), ylim=(-1, 1), zlim=(-1, 1))
            ax.set_box_aspect((4, 4, 3))
            ax.set_proj_type("ortho")
            ax.view_init(elev=30, azim=0, roll=0)
            points = ax.scatter(*xyz.T, s=(8 * 72 / DPI)**2, c=rgba, marker="o",
                                antialiased=False, linewidths=0, edgecolors="none",
                                depthshade=False)
            points.set_snap(False)
            bounds = np.array([[-0.125, -0.125], [0.125, 0.125]])
            ax.viewLim.set_points(bounds)
            canvas.draw()
            assert canvas.get_width_height() == (SIDE, SIDE) and ax._dist == 10
            np.testing.assert_allclose(ax.transData.transform(bounds), [[0, 0], [SIDE, SIDE]], rtol=0, atol=1e-9)
            for rotate in (False, True):
                if args.mode and (args.mode == "rotate") != rotate:
                    continue
                samples = []
                for i in range(WARMUP + SAMPLES):
                    start = perf_counter_ns()
                    ax.view_init(elev=30, azim=i * 2.5 if rotate else 0, roll=0)
                    canvas.draw()
                    elapsed = (perf_counter_ns() - start) / 1e6
                    if i >= WARMUP:
                        samples.append(elapsed)
                samples.sort()
                print(f"{n},{'rotate' if rotate else 'static'},{samples[59]:.3f},{samples[113]:.3f}", flush=True)


if __name__ == "__main__":
    main()
