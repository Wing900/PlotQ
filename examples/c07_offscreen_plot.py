"""First PlotQ offscreen plotting closure. No GUI, no Agg, no manual sync."""
import argparse
from pathlib import Path
import matplotlib
matplotlib.use("module://plotq.frontend.backend")
from matplotlib import pyplot as plt
import numpy as np


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=False)
    fig, ax = plt.subplots(figsize=(6, 4), dpi=100)
    line, = ax.plot([0, 1, 2, 3], [0, 1, 0.4, 1.4], color="red", linewidth=3)
    ax.set(title="PlotQ native closure", xlabel="time (s)", ylabel="value")
    try:
        fig.canvas.draw()
        np.save(args.output / "first.npy", fig.canvas.buffer_rgba())
        line.set_ydata([1, 0, 1.4, 0.4])
        fig.canvas.draw()
        np.save(args.output / "updated.npy", fig.canvas.buffer_rgba())
        print("PlotQ stats:", fig.canvas._gx_renderer.stats())
    finally:
        plt.close(fig)
    print("closed:", fig.canvas._gx_renderer.stats()["closed"])


if __name__ == "__main__":
    main()
