"""Independent official raster reference, never imported by product tests."""
import unittest
import numpy as np
import matplotlib
matplotlib.use('Agg', force=True)
from matplotlib.figure import Figure
from matplotlib.backends.backend_agg import FigureCanvasAgg
from matplotlib.patches import Rectangle
from matplotlib.transforms import IdentityTransform


class RectangleBorderReference(unittest.TestCase):
    def test_centered_miter_border_and_single_alpha_corner(self):
        fig = Figure(figsize=(1, 1), dpi=100)
        canvas = FigureCanvasAgg(fig)
        rect = Rectangle((30, 30), 40, 40, transform=IdentityTransform(),
                         facecolor='none', edgecolor=(0, 0, 0, .5), linewidth=7.2,
                         joinstyle='miter', snap=False)
        fig.add_artist(rect)
        canvas.draw()
        image = np.asarray(canvas.buffer_rgba())
        for x, y in [(27, 27), (32, 32), (27, 50), (32, 50)]:
            np.testing.assert_allclose(image[-1-y, x, :3], [127]*3, atol=2)
        for x, y in [(23, 50), (37, 50), (50, 50)]:
            np.testing.assert_array_equal(image[-1-y, x, :3], [255]*3)
        self.assertEqual(rect.get_joinstyle(), 'miter')


if __name__ == '__main__':
    unittest.main()
