"""Official-only Marker facts, independent of GX renderer and support claims."""
import unittest

import numpy as np
from matplotlib.figure import Figure
from matplotlib.backends.backend_agg import FigureCanvasAgg
from matplotlib.markers import MarkerStyle


class OfficialMarkerFacts(unittest.TestCase):
    def test_official_square_face_edge_overlap_follows_point_order(self):
        for points, expected in (([48, 64], [0, 0, 255, 255]),
                                 ([64, 48], [255, 0, 0, 255])):
            with self.subTest(points=points):
                fig = Figure(figsize=(128/72, 128/72), dpi=72)
                canvas = FigureCanvasAgg(fig)
                ax = fig.add_axes([0, 0, 1, 1], xlim=(0, 128), ylim=(0, 128))
                ax.set_axis_off()
                ax.scatter(points, [64, 64], s=1024, marker="s",
                           facecolors="red", edgecolors="blue", linewidths=6)
                canvas.draw()
                np.testing.assert_array_equal(np.asarray(canvas.buffer_rgba())[127-64, 50], expected)

    def test_official_marker_normalized_extents(self):
        for code in ("o", "s", "^"):
            with self.subTest(marker=code):
                marker = MarkerStyle(code)
                box = marker.get_path().transformed(marker.get_transform()).get_extents()
                np.testing.assert_allclose(box.bounds, (-0.5, -0.5, 1, 1), atol=1e-12)


if __name__ == "__main__":
    unittest.main(verbosity=2)
