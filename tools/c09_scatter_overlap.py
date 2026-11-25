"""Freeze two translucent Agg overlap pixels and their official permutations."""
from pathlib import Path

import matplotlib
matplotlib.use('Agg')
from matplotlib.backends.backend_agg import FigureCanvasAgg
from matplotlib.figure import Figure
import numpy as np


def main():
    if (matplotlib.__version__, np.__version__) != ('3.11.2', '2.5.4'):
        raise SystemExit('Use the pinned baseline environment')
    dpi = 100
    fig = Figure(figsize=(512 / dpi, 512 / dpi), dpi=dpi, facecolor='black')
    canvas = FigureCanvasAgg(fig)
    ax = fig.add_axes([0, 0, 1, 1], projection='3d')
    ax.set_axis_off()
    ax.patch.set_visible(False)
    ax.set(xlim=(-1, 1), ylim=(-1, 1), zlim=(-1, 1))
    ax.set_box_aspect((4, 4, 3))
    ax.set_proj_type('ortho')
    ax.viewLim.set_points(np.array([[-.125, -.125], [.125, .125]]))
    points = ax.scatter([-.5, .5], [0, 0], [0, 0], s=(4 * 72 / dpi)**2,
                        c=[(1, 0, 0, .5), (0, 1, 0, .5)], depthshade=False,
                        linewidths=0, antialiased=False)
    rows = []
    for angle in (0, 180):
        ax.view_init(elev=0, azim=angle, roll=0)
        canvas.draw()
        order = points._z_markers_idx.tolist()
        rgba = np.asarray(canvas.buffer_rgba())[256, 256].tolist()
        assert sorted(order) == [0, 1] and all(60 <= c <= 130 for c in rgba[:2])
        rows.append(','.join(map(str, [angle, *order, *rgba])))
    path = Path(__file__).resolve().parents[1] / 'tests/fixtures/c09-sort3d/overlap.csv'
    path.write_text('\n'.join(rows) + '\n', encoding='ascii', newline='\n')


if __name__ == '__main__':
    main()
