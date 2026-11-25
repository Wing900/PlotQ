"""Freeze Agg painter permutations for visible equal-depth overlap witnesses."""
from pathlib import Path

import matplotlib as mpl
mpl.use("Agg")
from matplotlib.backends.backend_agg import FigureCanvasAgg
from matplotlib.figure import Figure
import numpy as np


def main():
    if (mpl.__version__, np.__version__) != ("3.11.2", "2.5.4"):
        raise SystemExit("Use the pinned baseline environment")
    rows = []
    for n, red, green in [(2, 0, 1), (32, 5, 7)]:
        fig = Figure(figsize=(1.28, 1.28), dpi=100, facecolor="black")
        canvas = FigureCanvasAgg(fig)
        ax = fig.add_axes([0, 0, 1, 1], projection="3d")
        ax.set_axis_off()
        ax.patch.set_visible(False)
        ax.set(xlim=(-1, 1), ylim=(-1, 1), zlim=(-1, 1))
        ax.set_box_aspect((4, 4, 3))
        ax.set_proj_type("ortho")
        ax.view_init(elev=0, azim=0, roll=0)
        x = np.zeros(n) if n == 2 else (np.arange(n) % 2) * 0.5
        yz = np.zeros(n)
        colors = np.zeros((n, 4))
        colors[red], colors[green] = (1, 0, 0, .5), (0, 1, 0, .5)
        markers = ax.scatter(x, yz, yz, s=(8 * 72 / 100)**2, c=colors,
                             depthshade=False, linewidths=0, antialiased=False)
        ax.viewLim.set_points(np.array([[-.125, -.125], [.125, .125]]))
        canvas.draw()
        order = markers._z_markers_idx.tolist()
        assert sorted(order) == list(range(n)) and markers._vzs[red] == markers._vzs[green]
        rgba = np.asarray(canvas.buffer_rgba())[64, 64].tolist()
        assert rgba == ([127, 63, 0, 255] if n == 2 else [63, 127, 0, 255]), rgba
        rows.append(",".join(map(str, [n, red, green, *rgba, *order])))
    dst = Path(__file__).resolve().parents[1] / "tests/fixtures/c09-sort3d/tie-overlap.csv"
    dst.write_text("\n".join(rows) + "\n", encoding="ascii", newline="\n")


if __name__ == "__main__":
    main()
