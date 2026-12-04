"""New official-only multiAxes facts; run separately from PlotQ product catalog."""
import unittest

import numpy as np
from matplotlib.figure import Figure
from matplotlib.backends.backend_agg import FigureCanvasAgg
from matplotlib.transforms import Bbox


class OfficialMultiAxesFacts(unittest.TestCase):
    def test_official_locator_equal_aspect_active_box(self):
        fig = Figure(figsize=(6, 4), dpi=80)
        canvas = FigureCanvasAgg(fig)
        ax = fig.add_axes([0.1, 0.1, 0.8, 0.8])
        box = Bbox.from_bounds(0.55, 0.2, 0.3, 0.6)
        ax.set_axes_locator(lambda axes, renderer: box)
        ax.set(xlim=(0, 1), ylim=(0, 1), aspect="equal", adjustable="box")
        ax.plot([0, 1], [0, 1])
        canvas.draw()
        np.testing.assert_allclose(ax.bbox.bounds, (264, 88, 144, 144), atol=1e-6)

    def test_official_unshared_identity_is_not_joined(self):
        fig = Figure()
        axes = fig.subplots(2, 2, sharex=False, sharey=False)
        for ax in axes.flat:
            self.assertFalse(ax.get_shared_x_axes().joined(ax, ax))
            self.assertFalse(ax.get_shared_y_axes().joined(ax, ax))
            self.assertEqual(ax.get_shared_x_axes().get_siblings(ax), [ax])

    def test_official_initial_autoscale_unions_row_column_groups(self):
        fig = Figure(figsize=(6, 5), dpi=80)
        canvas = FigureCanvasAgg(fig)
        axes = fig.subplots(2, 2, sharex="col", sharey="row")
        for ax, x, y in zip(axes.flat, (0, 10, 2, 12), (0, 2, 10, 12)):
            ax.plot([x, x+1], [y, y+1])
        canvas.draw()
        for r in range(2):
            for c in range(2):
                np.testing.assert_allclose(axes[r, c].get_xlim(), np.array([-0.15, 3.15])+10*c)
                np.testing.assert_allclose(axes[r, c].get_ylim(), np.array([-0.15, 3.15])+10*r)


if __name__ == "__main__":
    unittest.main(verbosity=2)
