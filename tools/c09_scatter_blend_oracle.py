"""Freeze Agg center pixels for two coincident circles with known order."""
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
    for background in [(0, 0, 0), (32, 80, 144), (255, 255, 255)]:
        fig = Figure(figsize=(1.28, 1.28), dpi=100,
                     facecolor=tuple(c / 255 for c in background))
        canvas = FigureCanvasAgg(fig)
        ax = fig.add_axes([0, 0, 1, 1], projection="3d")
        ax.set_axis_off()
        ax.patch.set_visible(False)
        ax.set(xlim=(-1, 1), ylim=(-1, 1), zlim=(-1, 1))
        ax.set_box_aspect((4, 4, 3))
        ax.set_proj_type("ortho")
        ax.view_init(elev=0, azim=0, roll=0)
        dots = ax.scatter([0, 0], [0, 0], [0, 0], s=(8 * 72 / 100)**2,
                          depthshade=False, linewidths=0, antialiased=False)
        ax.viewLim.set_points(np.array([[-.125, -.125], [.125, .125]]))
        for alpha in (0, 0.12, 0.5, 0.85, 1):
            dots.set_facecolor([(1, 0, 0, alpha), (0, 1, 0, alpha)])
            canvas.draw()
            order = dots._z_markers_idx.tolist()
            assert order == [1, 0]
            image = np.asarray(canvas.buffer_rgba())
            assert tuple(image[0, 0]) == (*background, 255)
            rows.append(",".join(map(str, [*background, alpha, *order, *image[64, 64]])))
    path = Path(__file__).resolve().parents[1] / "tests/fixtures/c09-sort3d/blend-overlap.csv"
    path.write_text("\n".join(rows) + "\n", encoding="ascii", newline="\n")


if __name__ == "__main__":
    main()
