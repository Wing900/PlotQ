"""Official deferred axes semantics and automatic synchronization in GX."""
import sys
import unittest
import numpy as np
import matplotlib
matplotlib.use("module://matplotlib_gx.frontend.backend", force=True)
from matplotlib import pyplot as plt


class SemanticDrawingContracts(unittest.TestCase):
    def tearDown(self):
        plt.close("all")

    def test_stable_draw_style_update_removal_and_draw_event(self):
        fig, ax = plt.subplots(figsize=(3, 2), dpi=100)
        x = np.array([0., 1., 2.])
        line, = ax.plot(x, [0., 1., 0.], color="red", linewidth=3)
        orig = line.get_xdata(orig=True)
        events = []
        fig.canvas.mpl_connect("draw_event", lambda event: events.append(event))
        fig.canvas.draw()
        self.assertEqual(len(events), 1)
        self.assertIs(events[0].canvas, fig.canvas)
        accepted = fig.canvas._gx_session.stats()["accepted_data_bytes"]
        fig.canvas.draw()
        self.assertEqual(fig.canvas._gx_session.stats()["accepted_data_bytes"], accepted)
        self.assertIs(line.get_xdata(orig=True), orig)
        line.set_color("blue")
        line.set_linewidth(5)
        fig.canvas.draw()
        self.assertEqual(fig.canvas._gx_session.stats()["accepted_data_bytes"], accepted)
        pixels = fig.canvas.buffer_rgba()
        self.assertGreater(np.count_nonzero((pixels[:, :, 2] > 180) & (pixels[:, :, 0] < 100)), 100)
        line.remove()
        fig.canvas.draw()
        self.assertEqual(fig.canvas._gx_session.stats()["live_lines"], 0)
        self.assertEqual(fig.canvas._gx_renderer.stats()["readback_count"], 1)

    def test_two_axes_shared_linear_limits_reversed_axes_and_pixels(self):
        fig, axs = plt.subplots(2, 1, sharex=True, figsize=(4, 4), dpi=100)
        axs[0].plot([0, 1], [0, 1], color="red", linewidth=3)
        axs[1].plot([0, 1], [1, 0], color="blue", linewidth=3)
        axs[0].set_xlim(1.2, -0.2)
        axs[1].set_ylim(-0.2, 1.2)
        fig.canvas.draw()
        self.assertEqual(axs[0].get_xlim(), axs[1].get_xlim())
        self.assertTrue(axs[0].xaxis_inverted())
        pixels = fig.canvas.buffer_rgba()
        for ax, channel in [(axs[0], 0), (axs[1], 2)]:
            x, y = ax.transData.transform((0.5, 0.5)).astype(int)
            patch = pixels[400-y-4:400-y+5, x-4:x+5]
            self.assertTrue(np.any((patch[:, :, channel] > 180) & (patch[:, :, 1] < 100)))
        self.assertEqual(fig.canvas._gx_receipt["submissions"], 1)

    def test_deferred_ticks_title_labels_and_profile_refusals(self):
        fig, ax = plt.subplots()
        line, = ax.plot([0., 1.], [0., 1.])
        ax.set(title="title", xlabel="x", ylabel="y")
        fig.canvas.draw()
        self.assertEqual(list(ax.get_xlim()), [-0.05, 1.05])
        self.assertEqual(list(ax.get_ylim()), [-0.05, 1.05])
        self.assertTrue(all(t.get_text() for t in ax.get_xticklabels()))
        self.assertTrue(np.all(np.isfinite(ax.xaxis.label.get_position())))
        old = fig.canvas.buffer_rgba()
        ax.set_xscale("log")
        with self.assertRaises(ValueError):
            fig.canvas.draw()
        self.assertTrue(np.array_equal(old, fig.canvas.buffer_rgba()))
        ax.set_xscale("linear")
        ax.set_title(r"$x^2$")
        fig.canvas.draw()
        accepted = fig.canvas.buffer_rgba().copy()
        ax.set_title(r"$\gxunsupported{1}$")
        with self.assertRaises(ValueError):
            fig.canvas.draw()
        np.testing.assert_array_equal(accepted, fig.canvas.buffer_rgba())
        ax.set_title("title")
        ax.title.set_fontweight("bold")
        with self.assertRaises(ValueError):
            fig.canvas.draw()
        ax.title.set_fontweight("normal")
        fig.canvas.draw()
        self.assertNotIn("matplotlib.backends.backend_agg", sys.modules)

    def test_draw_event_mutation_remains_stale_without_recursive_submission(self):
        fig, ax = plt.subplots()
        line, = ax.plot([0, 1], [0, 1])
        calls = []
        def on_draw(event):
            calls.append(event)
            line.set_ydata([1, 0])
            fig.canvas.draw()
        token = fig.canvas.mpl_connect("draw_event", on_draw)
        fig.canvas.draw()
        self.assertEqual(len(calls), 1)
        self.assertEqual(fig.canvas._gx_renderer.stats()["frame_count"], 1)
        self.assertTrue(fig.stale)
        fig.canvas.mpl_disconnect(token)
        fig.canvas.draw()
        self.assertEqual(fig.canvas._gx_renderer.stats()["frame_count"], 2)
        self.assertFalse(fig.stale)


if __name__ == "__main__":
    unittest.main(verbosity=2)
