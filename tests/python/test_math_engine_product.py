"""M2–M4 official API, update and GPU pixel contracts on the built wheel."""
import sys
import unittest
import numpy as np
import matplotlib
matplotlib.use('module://matplotlib_gx.frontend.backend', force=True)
from matplotlib import pyplot as plt
from matplotlib.lines import AxLine
from matplotlib.text import Annotation
from matplotlib.container import BarContainer
from matplotlib.quiver import Quiver


class MathEngineContracts(unittest.TestCase):
    def tearDown(self):
        plt.close('all')
        self.assertNotIn('matplotlib.backends.backend_agg', sys.modules)

    def scene(self):
        fig, ax = plt.subplots(figsize=(4, 3), dpi=100)
        ax.set(xlim=(-2, 2), ylim=(-1.5, 1.5))
        ax.set_axis_off()
        return fig, ax

    def colored(self, fig, color):
        pixels = fig.canvas.buffer_rgba()[..., :3]
        other = [i for i in range(3) if i != color]
        return (pixels[..., color] > 160) & (pixels[..., other].max(axis=-1) < 100)

    def test_fixed_axis_decorations_retain_geometry_and_update_style(self):
        fig, ax = plt.subplots(figsize=(4, 3), dpi=100)
        ax.set(xlim=(0, 1), ylim=(0, 1))
        ax.grid(True)
        ax.plot([.1, .9], [.2, .8])
        fig.canvas.draw()
        original = fig.canvas.buffer_rgba().copy()
        fig.canvas.draw()
        self.assertEqual(fig.canvas._gx_receipt['stroke_points_scanned'], 0)
        self.assertEqual(fig.canvas._gx_receipt['stroke_point_bytes'], 0)

        ax.grid(color='red', linewidth=2)
        fig.canvas.draw()
        self.assertEqual(fig.canvas._gx_receipt['stroke_points_scanned'], 0)
        self.assertEqual(fig.canvas._gx_receipt['stroke_point_bytes'], 0)
        self.assertFalse(np.array_equal(original, fig.canvas.buffer_rgba()))
        ax.set_xlim(1, 0)
        fig.canvas.draw()
        self.assertGreater(fig.canvas._gx_receipt['stroke_point_bytes'], 0)
        ax.set_xticks([.25, .75])
        fig.canvas.draw()
        ax.set_xticks([0, .2, .4, .6, .8, 1.])
        fig.canvas.draw()
        fig.canvas.draw()
        self.assertEqual(fig.canvas._gx_receipt['stroke_point_bytes'], 0)

    def test_changing_numeric_text_matches_cold_after_long_reuse(self):
        fig, ax = self.scene()
        label = ax.text(0, 0, 'value=000.000', color='blue', fontsize=12)
        fig.canvas.draw()
        fig.canvas.buffer_rgba()
        initial_capacity = fig.canvas._gx_renderer.stats()['resident_instance_capacity']
        for index in range(200):
            label.set_text(f'value={index:03d}.{(index*7)%1000:03d}')
            label.set_position(((index%20)*.013, .2))
            try:
                fig.canvas.draw()
            except Exception as error:
                raise RuntimeError(f'numeric label frame {index}: {error}') from error
            # This is a correctness/residency oracle, not a throughput test:
            # explicitly complete each submitted image before its next mutation.
            fig.canvas.buffer_rgba()
        self.assertEqual(fig.canvas._gx_renderer.stats()['resident_instance_capacity'], initial_capacity)
        for size, angle in ((12, 0), (18, 90), (10, 0)):
            label.set_fontsize(size)
            label.set_rotation(angle)
            fig.canvas.draw()
            warm = fig.canvas.buffer_rgba().copy()
            other, other_ax = self.scene()
            other_ax.text(*label.get_position(), label.get_text(), color='blue',
                          fontsize=size, rotation=angle)
            other.canvas.draw()
            np.testing.assert_array_equal(warm, other.canvas.buffer_rgba(), err_msg=f'size={size}, angle={angle}')
            plt.close(other)

    def test_axline_horizontal_vertical_setter_and_reverse(self):
        fig, ax = self.scene()
        line = ax.axline((0, .25), slope=0, color='red', linewidth=3)
        self.assertIs(type(line), AxLine)
        fig.canvas.draw()
        ys, xs = np.nonzero(self.colored(fig, 0))
        self.assertGreater(xs.ptp() if hasattr(xs, 'ptp') else np.ptp(xs), 250)
        self.assertLess(np.ptp(ys), 8)
        line.set_slope(float('inf'))
        line.set_xy1((.5, 0))
        ax.invert_xaxis()
        fig.set_size_inches(5, 4)
        fig.canvas.draw()
        ys, xs = np.nonzero(self.colored(fig, 0))
        self.assertGreater(np.ptp(ys), 250)
        self.assertLess(np.ptp(xs), 8)
        expected = ax.transData.transform((.5, 0))[0]
        self.assertLess(abs(xs.mean() - expected), 2)

    def test_annotation_offset_dpi_clip_and_update(self):
        fig, ax = self.scene()
        label = ax.annotate('OFFSET', (0, 0), xytext=(12, 8),
                            textcoords='offset points', color='blue')
        self.assertIs(type(label), Annotation)
        fig.canvas.draw()
        ys, xs = np.nonzero(self.colored(fig, 2))
        anchor = ax.transData.transform((0, 0))
        self.assertGreater(xs.min(), anchor[0] + 12)
        label.xy = (10, 10)
        fig.canvas.draw()
        self.assertEqual(np.count_nonzero(self.colored(fig, 2)), 0)
        label.xy = (-1, -.5)
        label.set_text('UPDATED')
        fig.set_dpi(150)
        fig.canvas.draw()
        self.assertGreater(np.count_nonzero(self.colored(fig, 2)), 100)

    def test_hist_weights_density_ecdf_and_returns(self):
        fig, ax = self.scene()
        data = np.array([-1., -1., 0., .5, 1.])
        weights = np.array([1., 2., 3., 2., 2.])
        bins = np.array([-2., -.5, .25, 2.])
        heights, edges, bars = ax.hist(data, bins=bins, weights=weights, density=True)
        self.assertIsInstance(bars, BarContainer)
        expected, _ = np.histogram(data, bins=bins, weights=weights, density=True)
        np.testing.assert_allclose(heights, expected)
        np.testing.assert_array_equal(edges, bins)
        ecdf = ax.ecdf(data, weights=weights, compress=False)
        np.testing.assert_allclose(ecdf.get_ydata(), [0, .1, .3, .6, .8, 1.])
        # Pinned Matplotlib 3.11.2 compress=True retains the first cumulative
        # weight at a repeated x. Preserve its result; use uncompressed ECDF
        # when teaching weighted duplicate samples until upstream corrects it.
        compressed = ax.ecdf(data, weights=weights, compress=True)
        np.testing.assert_allclose(compressed.get_ydata(), [0, .1, .6, .8, 1.])
        fig.canvas.draw()
        before = ecdf.get_data()
        ax.set_xlim(-1, 1)
        fig.canvas.draw()
        np.testing.assert_array_equal(before[0], ecdf.get_xdata())
        np.testing.assert_array_equal(before[1], ecdf.get_ydata())

    def test_ecdf_complementary_horizontal_and_hist_right_edge(self):
        fig, ax = self.scene()
        samples = np.array([-3., -1., 0., 1., 2., 3.])
        heights, edges, _ = ax.hist(samples, bins=[-1., 0., 1., 2.])
        np.testing.assert_array_equal(heights, [1, 1, 2])
        ecdf = ax.ecdf([0., 1., 2.], complementary=True, orientation='horizontal')
        np.testing.assert_allclose(ecdf.get_xdata(), [1, 2/3, 1/3, 0])
        np.testing.assert_allclose(ecdf.get_ydata(), [0, 1, 2, 2])
        fig.canvas.draw()

    def test_quiver_direction_mask_offsets_and_set_uvc(self):
        fig, ax = self.scene()
        vectors = ax.quiver([-.8, .8], [0., 0.],
            np.ma.array([1., 1.], mask=[False, True]), [0., 0.],
            angles='xy', scale_units='xy', scale=1, width=.04, color='red')
        self.assertIs(type(vectors), Quiver)
        fig.canvas.draw()
        mask = self.colored(fig, 0)
        ys, xs = np.nonzero(mask)
        start, end = ax.transData.transform([[-.8, 0], [.2, 0]])
        self.assertGreater(np.ptp(xs), 65)
        self.assertLess(xs.max(), end[0] + 3)
        vectors.set_offsets([[.5, -.5], [1.5, 0.]])
        vectors.set_UVC(np.ma.array([0., 1.], mask=[False, True]), [1., 0.])
        fig.canvas.draw()
        ys, xs = np.nonzero(self.colored(fig, 0))
        self.assertGreater(np.ptp(ys), 65)
        self.assertLess(np.ptp(xs), 45)
        anchor = ax.transData.transform((.5, -.5))
        self.assertLess(abs(xs.mean()-anchor[0]), 3)
        fig.canvas.draw()
        receipt = fig.canvas._gx_receipt
        self.assertEqual(receipt['quiver_solve_ns'], 0)
        self.assertEqual(receipt['fill_geometry_bytes'], 0)

    def test_quiver_tiny_vector_dot_and_color_update(self):
        fig, ax = self.scene()
        vectors = ax.quiver([0.], [0.], [0.], [0.], angles='uv', scale=1,
                            width=.06, color='red', edgecolor='black', linewidth=1)
        fig.canvas.draw()
        red = self.colored(fig, 0)
        self.assertGreater(red.sum(), 80)
        ys, xs = np.nonzero(red)
        self.assertLess(abs(np.ptp(xs)-np.ptp(ys)), 7)
        vectors.set_facecolor('blue')
        fig.canvas.draw()
        self.assertEqual(self.colored(fig, 0).sum(), 0)
        self.assertGreater(self.colored(fig, 2).sum(), 80)
        self.assertEqual(fig.canvas._gx_receipt['fill_geometry_bytes'], 0)

    def test_streamplot_mask_and_arrow_updates(self):
        fig, ax = self.scene()
        x = np.linspace(-2, 2, 12)
        y = np.linspace(-1.5, 1.5, 9)
        u = np.ones((9, 12))
        v = np.zeros_like(u)
        flow = ax.streamplot(x, y, u, v, density=.4, color='blue')
        fig.canvas.draw()
        self.assertGreater(self.colored(fig, 2).sum(), 300)
        arrows = tuple(ax.patches)
        self.assertGreater(len(arrows), 0)
        for arrow in arrows:
            arrow.set_mutation_scale(18)
            arrow.set_color('red')
        fig.canvas.draw()
        self.assertGreater(self.colored(fig, 0).sum(), 100)
        flow.lines.remove()
        for arrow in arrows:
            arrow.remove()
        fig.canvas.draw()
        self.assertTrue(np.all(fig.canvas.buffer_rgba() == 255))

    def test_quiver_angle_array_reverse_and_dpi(self):
        fig, ax = self.scene()
        vectors = ax.quiver([0.], [0.], [1.], [0.], angles=np.array([90.]),
                            scale=3, width=.035, pivot='middle', color='red')
        for dpi in (100, 150):
            fig.set_dpi(dpi)
            ax.invert_xaxis()
            fig.canvas.draw()
            ys, xs = np.nonzero(self.colored(fig, 0))
            self.assertGreater(np.ptp(ys), np.ptp(xs)*2)
        vectors.angles = np.array([0.])
        fig.canvas.draw()
        ys, xs = np.nonzero(self.colored(fig, 0))
        self.assertGreater(np.ptp(xs), np.ptp(ys)*2)

    def test_dynamic_scalar_contour_mask_and_colorbar(self):
        fig, ax = self.scene()
        matrix = np.ma.array([[0., 1.], [1., 0.]], mask=[[False, True], [False, False]])
        cmap = plt.get_cmap('viridis').with_extremes(bad=(1, 0, 0, 1))
        image = ax.imshow(matrix, extent=(-2, 2, -1.5, 1.5), origin='lower',
                          interpolation='nearest', vmin=0, vmax=1, cmap=cmap)
        bar = fig.colorbar(image, ax=ax)
        fig.canvas.draw()
        self.assertGreater(self.colored(fig, 0).sum(), 1000)
        image.set_clim(0, 2)
        fig.canvas.draw()
        self.assertEqual(fig.canvas._gx_receipt['image_matrix_bytes'], 0)
        self.assertEqual(bar.norm.vmax, 2)
        image.set_data(np.zeros((2, 2)))
        fig.canvas.draw()
        self.assertEqual(self.colored(fig, 0).sum(), 0)
        self.assertGreater(fig.canvas._gx_receipt['image_matrix_bytes'], 0)
        bar.remove()
        image.remove()
        x = np.linspace(-2, 2, 9)
        y = np.linspace(-1.5, 1.5, 7)
        xx, yy = np.meshgrid(x, y)
        masked = np.ma.array(xx+yy, mask=(abs(xx)<.6) & (abs(yy)<.6))
        contour = ax.contourf(x, y, masked, levels=[-4, 0, 4], colors=['red', 'blue'])
        fig.canvas.draw()
        px, py = np.rint(ax.transData.transform((0, 0))).astype(int)
        np.testing.assert_array_equal(fig.canvas.buffer_rgba()[-1-py, px], [255]*4)
        contour.remove()
        ax.contourf(x, y, -xx-yy, levels=[-4, 0, 4], colors=['red', 'blue'])
        fig.canvas.draw()
        self.assertGreater(self.colored(fig, 0).sum(), 1000)
        self.assertGreater(self.colored(fig, 2).sum(), 1000)
