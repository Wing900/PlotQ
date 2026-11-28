"""Pixel-region contracts for the first solid-line profile, not Agg fidelity."""
import unittest
import numpy as np
import matplotlib
matplotlib.use('module://matplotlib_gx.frontend.backend', force=True)
from matplotlib import pyplot as plt


class LineImageBoundaries(unittest.TestCase):
    def tearDown(self):
        plt.close('all')

    def test_color_update_clipping_and_no_line(self):
        fig, ax = plt.subplots(figsize=(3, 2), dpi=100)
        ax.set(xlim=(0, 1), ylim=(0, 1))
        ax.set_axis_off()
        line, = ax.plot([-2, 3], [.5, .5], color='red', linewidth=4)
        fig.canvas.draw()
        red = fig.canvas.buffer_rgba()
        mask = (red[:, :, 0] > 180) & (red[:, :, 1] < 100)
        self.assertGreater(mask.sum(), 500)
        ys, xs = np.nonzero(mask)
        self.assertGreaterEqual(xs.min(), int(ax.bbox.x0))
        self.assertLess(xs.max(), int(np.ceil(ax.bbox.x1)))
        line.set_color('blue')
        fig.canvas.draw()
        blue = fig.canvas.buffer_rgba()
        self.assertGreater(np.count_nonzero((blue[:, :, 2] > 180) & (blue[:, :, 0] < 100)), 500)
        line.set_linestyle('None')
        fig.canvas.draw()
        self.assertTrue(np.all(fig.canvas.buffer_rgba() == 255))

    def test_empty_singleton_nonfinite_breaks_and_zero_width(self):
        fig, ax = plt.subplots(figsize=(3, 2), dpi=100)
        ax.set(xlim=(0, 1), ylim=(0, 1))
        ax.set_axis_off()
        line, = ax.plot([], [], color='red', linewidth=4)
        for x, y in [([], []), ([.5], [.5]), ([0, np.nan, 1], [.2, .5, .8])]:
            line.set_data(x, y)
            fig.canvas.draw()
            self.assertTrue(np.all(fig.canvas.buffer_rgba() == 255))
        line.set_data([0, 1], [.2, .8])
        line.set_linewidth(0)
        fig.canvas.draw()
        self.assertTrue(np.all(fig.canvas.buffer_rgba() == 255))

    def test_point_width_scales_once_with_dpi_and_geometry_obeys_reverse_limits(self):
        widths = []
        for dpi in (72, 144):
            fig, ax = plt.subplots(figsize=(3, 2), dpi=dpi)
            ax.set(xlim=(0, 1), ylim=(0, 1))
            ax.set_axis_off()
            ax.plot([0, 1], [.25, .25], color='red', linewidth=4)
            fig.canvas.draw()
            pixels = fig.canvas.buffer_rgba()
            self.assertEqual(pixels.shape, (2*dpi, 3*dpi, 4))
            column = pixels[:, int(ax.bbox.x0 + ax.bbox.width*.5)]
            ys = np.flatnonzero((column[:, 0] > 180) & (column[:, 1] < 100))
            widths.append(len(ys))
            expected = pixels.shape[0]-ax.transData.transform((.5, .25))[1]
            self.assertLess(abs(ys.mean()-expected), 2)
            ax.invert_yaxis()
            fig.canvas.draw()
            column = fig.canvas.buffer_rgba()[:, int(ax.bbox.x0 + ax.bbox.width*.5)]
            inverse_y = np.flatnonzero((column[:, 0] > 180) & (column[:, 1] < 100))
            self.assertGreater(abs(inverse_y.mean()-ys.mean()), dpi*.4)
        self.assertLessEqual(abs(widths[1]-2*widths[0]), 2)

    def test_quarter_turn_text_ink_occupies_official_layout_box(self):
        fig, ax = plt.subplots(figsize=(5, 4), dpi=100)
        ax.set_axis_off()
        texts = [ax.text(x, y, 'Value', transform=ax.transAxes, rotation=angle,
                         ha='center', va='center', fontsize=14)
                 for x, y, angle in ((.25,.75,0),(.75,.75,90),(.25,.25,180),(.75,.25,270))]
        fig.canvas.draw()
        pixels = fig.canvas.buffer_rgba()
        for text in texts:
            box = text.get_window_extent(fig.canvas._gx_metrics)
            x0=max(0,int(np.floor(box.x0))-2); x1=min(500,int(np.ceil(box.x1))+2)
            y0=max(0,400-int(np.ceil(box.y1))-2); y1=min(400,400-int(np.floor(box.y0))+2)
            patch = pixels[y0:y1,x0:x1,:3]
            self.assertGreater(np.count_nonzero(np.all(patch<150,axis=2)), 80, text.get_rotation())

    def test_default_title_and_axis_label_regions_have_ink(self):
        # A4x3-inch default subplot clips its xlabel on official Agg too.
        # Use a canvas with room for all furniture, without changing layout.
        fig, ax = plt.subplots(figsize=(6, 4), dpi=100)
        ax.plot([0, 1], [0, 1])
        ax.set(title='Title', xlabel='Time', ylabel='Value')
        fig.canvas.draw()
        pixels = fig.canvas.buffer_rgba()
        for text in (ax.title, ax.xaxis.label, ax.yaxis.label):
            box = text.get_window_extent(fig.canvas._gx_metrics)
            x0=max(0,int(np.floor(box.x0))-2); x1=min(600,int(np.ceil(box.x1))+2)
            y0=max(0,400-int(np.ceil(box.y1))-2); y1=min(400,400-int(np.floor(box.y0))+2)
            patch=pixels[y0:y1,x0:x1,:3]
            self.assertGreater(np.count_nonzero(np.all(patch<150,axis=2)), 10, text.get_text())


if __name__ == '__main__':
    unittest.main(verbosity=2)
