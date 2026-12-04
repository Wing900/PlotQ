"""Real backend/GPU closure; run only against the isolated render wheel."""
import sys
import unittest
import numpy as np
import matplotlib
matplotlib.use("module://plotq.frontend.backend", force=True)
from matplotlib import pyplot as plt


class DrawingClosure(unittest.TestCase):
    def tearDown(self):
        plt.close("all")

    def test_standard_plot_update_draw_readback_and_close(self):
        fig, ax = plt.subplots(figsize=(4, 3), dpi=100)
        line, = ax.plot([0, 1, 2], [0, 1, 0], color="red", linewidth=3)
        ax.set(title="PlotQ closure", xlabel="time", ylabel="value")
        # The product must never use the user's Artist.draw implementation.
        line.draw = lambda renderer: (_ for _ in ()).throw(AssertionError("Line2D.draw called"))
        fig.canvas.draw()
        first = np.array(fig.canvas.buffer_rgba())
        self.assertEqual(first.shape, (300, 400, 4))
        self.assertGreater(np.count_nonzero((first[:, :, 0] > 180) & (first[:, :, 1] < 100)), 100)
        self.assertGreater(np.count_nonzero(np.all(first[:, :, :3] < 100, axis=2)), 100)
        stats = fig.canvas._gx_renderer.stats()
        print("PlotQ native renderer:", stats)
        self.assertEqual(stats["backend"], "Dx12")
        self.assertEqual(stats.get("sample_count"), 4)
        self.assertEqual(stats.get("antialiasing"), "msaa4-gpu-resolve")
        self.assertEqual(stats["readback_count"], 1)
        line.set_ydata([1, 0, 1])
        fig.canvas.draw()
        self.assertEqual(fig.canvas._gx_renderer.stats()["readback_count"], 1)
        second = np.array(fig.canvas.buffer_rgba())
        self.assertFalse(np.array_equal(first, second))
        self.assertEqual(ax.get_title(), "PlotQ closure")
        self.assertGreater(len(ax.get_xticklabels()), 0)
        native = fig.canvas._gx_renderer
        plt.close(fig)
        self.assertTrue(native.stats()["closed"])
        self.assertNotIn("matplotlib.backends.backend_agg", sys.modules)

    def test_resize_dpi_and_independent_figures(self):
        fig, ax = plt.subplots(figsize=(2, 2), dpi=100)
        ax.plot([0, 1], [0, 1])
        fig.canvas.draw()
        fig.set_size_inches(3, 2)
        fig.set_dpi(120)
        fig.canvas.draw()
        self.assertEqual(np.array(fig.canvas.buffer_rgba()).shape, (240, 360, 4))
        other, axes = plt.subplots(figsize=(1, 1), dpi=80)
        axes.plot([0, 1], [1, 0])
        other.canvas.draw()
        self.assertEqual(np.array(other.canvas.buffer_rgba()).shape, (80, 80, 4))
        self.assertFalse(fig.canvas._gx_renderer.stats()["closed"])

    def test_unsupported_profile_refuses_and_preserves_previous_pixels(self):
        fig, ax = plt.subplots()
        line, = ax.plot([0, 1], [0, 1])
        fig.canvas.draw()
        old = np.array(fig.canvas.buffer_rgba())
        line.set_marker("+")
        with self.assertRaises(ValueError):
            fig.canvas.draw()
        self.assertTrue(np.array_equal(old, np.array(fig.canvas.buffer_rgba())))
        line.set_marker("None")
        fig.canvas.draw()


if __name__ == "__main__":
    unittest.main(verbosity=2)
