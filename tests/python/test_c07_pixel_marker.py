"""Standard Line2D comma marker on an extracted wheel; display coordinates in px."""
import unittest

import numpy as np
from matplotlib.figure import Figure
from matplotlib_gx.frontend.backend import FigureCanvasGX


class PixelMarker(unittest.TestCase):
    def test_fractional_offsets_dpi_size_edge_and_visibility(self):
        for dpi in (64, 128):
            with self.subTest(dpi=dpi):
                fig = Figure(figsize=(1, 1), dpi=dpi)
                canvas = FigureCanvasGX(fig)
                ax = fig.add_axes([0, 0, 1, 1], xlim=(0, dpi), ylim=(0, dpi))
                ax.set_axis_off()
                line, = ax.plot([10, 20.2, 30.8, 40.5], [10, 20.2, 30.8, 40.5],
                                marker=',', linestyle='none', markerfacecolor='red',
                                markeredgecolor='blue', markeredgewidth=12)
                expected = np.full((dpi, dpi, 4), 255, dtype=np.uint8)
                cols = [10, 20, 31, 41]
                rows = dpi - 1 - np.array([10, 20, 31, 40])
                try:
                    for size, color, rgb in [(2, 'red', [255, 0, 0]),
                                             (80, 'lime', [0, 255, 0]),
                                             (0, 'lime', [255, 255, 255])]:
                        line.set_markersize(size)
                        line.set_markerfacecolor(color)
                        expected[rows, cols, :3] = rgb
                        canvas.draw()
                        np.testing.assert_array_equal(canvas.buffer_rgba(), expected)
                finally:
                    canvas.close()
