"""Mandatory real GPU rectangular bar contracts, separate optional catalog."""
import unittest
import numpy as np
import matplotlib
matplotlib.use('module://matplotlib_gx.frontend.backend', force=True)
from matplotlib import pyplot as plt
from matplotlib.container import BarContainer
from matplotlib_gx.frontend.errors import UnsupportedProfileError


class BarContracts(unittest.TestCase):
    def tearDown(self):
        plt.close('all')

    def setup(self):
        fig, ax = plt.subplots(figsize=(4, 3), dpi=80)
        ax.set(xlim=(-2, 3), ylim=(-2, 3))
        return fig, ax

    def color(self, fig, ax, point, rgb):
        pixels = fig.canvas.buffer_rgba()
        x, y = np.rint(ax.transData.transform(point)).astype(int)
        np.testing.assert_allclose(pixels[-1-y, x, :3], rgb, atol=3)

    def test_official_bar_container_pixels_and_setters(self):
        fig, ax = self.setup()
        bars = ax.bar([0, 1], [1, 2], color='red', edgecolor='none')
        self.assertIs(type(bars), BarContainer)
        fig.canvas.draw()
        self.color(fig, ax, (0, .5), [255, 0, 0])
        bars[0].set_height(2)
        bars[0].set_facecolor('blue')
        fig.canvas.draw()
        self.color(fig, ax, (0, 1.5), [0, 0, 255])
        self.assertEqual(fig.canvas._gx_receipt['submissions'], 1)

    def test_barh_negative_dimensions_and_stacking(self):
        fig, ax = self.setup()
        ax.barh([0], [-1], left=0, color='blue', edgecolor='none')
        ax.bar([1], [-1], bottom=0, color='red', edgecolor='none')
        ax.bar([1], [1], bottom=1, width=-.8, align='edge', color='lime', edgecolor='none')
        fig.canvas.draw()
        self.color(fig, ax, (-.5, 0), [0, 0, 255])
        self.color(fig, ax, (1, -.5), [255, 0, 0])
        self.color(fig, ax, (.6, 1.5), [0, 255, 0])

    def test_order_clipping_and_uniform_alpha(self):
        fig, ax = self.setup()
        bars = ax.bar([0], [2], width=1, color='blue', edgecolor='none', zorder=3)
        ax.plot([-2, 3], [1, 1], color='red', linewidth=12, zorder=2)
        fig.canvas.draw()
        self.color(fig, ax, (0, 1), [0, 0, 255])
        bars[0].set_zorder(1)
        fig.canvas.draw()
        self.color(fig, ax, (0, 1), [255, 0, 0])
        bars[0].set_facecolor((.5, .5, .5, .5))
        fig.canvas.draw()
        self.color(fig, ax, (0, .5), [205]*3)
        bars[0].set_x(-3)
        bars[0].set_width(2)
        bars[0].set_facecolor('blue')
        fig.canvas.draw()
        pixels = fig.canvas.buffer_rgba()
        x, y = np.rint(ax.transData.transform((-2, .5))).astype(int)
        np.testing.assert_allclose(pixels[-1-y, x-8, :3], [255]*3, atol=2)

    def test_hidden_remove_clear_reversed_shared_and_resize(self):
        fig, axes = plt.subplots(1, 2, sharey=True, figsize=(6, 3), dpi=80)
        bars = [ax.bar([0], [1], color=color, edgecolor='none')
                for ax, color in zip(axes, ['red', 'blue'])]
        for ax in axes:
            ax.set(xlim=(-1, 1), ylim=(0, 2))
        axes[1].invert_xaxis()
        fig.canvas.draw()
        self.color(fig, axes[1], (0, .5), [0, 0, 255])
        bars[0][0].set_visible(False)
        fig.set_dpi(120)
        fig.canvas.draw()
        self.color(fig, axes[0], (0, .5), [255]*3)
        bars[1].remove()
        axes[0].clear()
        fig.canvas.draw()
        plt.close(fig)
        self.assertTrue(fig.canvas._gx_renderer.stats()['closed'])

    def test_refusal_preserves_pixels_and_recovers(self):
        fig, ax = self.setup()
        bar = ax.bar([0], [1], color='red', edgecolor='none')[0]
        fig.canvas.draw()
        old = fig.canvas.buffer_rgba()
        for bad, restore in [
            (lambda: bar.set_angle(20), lambda: bar.set_angle(0)),
            (lambda: bar.set_hatch('/'), lambda: bar.set_hatch(None)),
            (lambda: bar.set_edgecolor('black'), lambda: bar.set_edgecolor('none')),
            (lambda: bar.set_width(np.nan), lambda: bar.set_width(.8)),
        ]:
            bad()
            with self.assertRaises(UnsupportedProfileError):
                fig.canvas.draw()
            np.testing.assert_array_equal(fig.canvas.buffer_rgba(), old)
            restore()
        fig.canvas.draw()
        self.color(fig, ax, (0, .5), [255, 0, 0])
    def test_official_autoscale_zero_dimensions_and_hidden_invalid_patch(self):
        fig, ax = plt.subplots(figsize=(4, 3), dpi=80)
        bars = ax.bar([0, 2], [1, 3], width=.8, color='red', edgecolor='none')
        fig.canvas.draw()
        self.assertLess(ax.get_xlim()[0], -.4)
        self.assertGreater(ax.get_xlim()[1], 2.4)
        self.assertEqual(ax.get_ylim()[0], 0.)
        self.assertGreater(ax.get_ylim()[1], 3.)
        bars[0].set_height(0)
        bars[1].set_width(0)
        fig.canvas.draw()
        bars[0].set_hatch('/')
        bars[0].set_visible(False)
        fig.canvas.draw()
        bars[0].set_visible(True)
        with self.assertRaises(UnsupportedProfileError):
            fig.canvas.draw()
        bars[0].set_hatch(None)
        bars[0].set_height(5)
        ax.relim()
        ax.autoscale_view()
        fig.canvas.draw()
        self.assertGreater(ax.get_ylim()[1], 5.)
        self.color(fig, ax, (0, 4), [255, 0, 0])


if __name__ == '__main__':
    unittest.main()
