"""M5 real-wheel positive log geometry, ownership, layout and update gates."""
import sys
import unittest
from unittest.mock import patch
import numpy as np
import matplotlib
matplotlib.use('module://matplotlib_gx.frontend.backend', force=True)
from matplotlib import pyplot as plt
from matplotlib.lines import Line2D
from matplotlib.axis import Axis
from matplotlib.ticker import LogLocator, LogFormatterSciNotation
from matplotlib_gx.frontend.errors import UnsupportedProfileError


class LogContracts(unittest.TestCase):
    def draw_without_axis_overrides(self, figure):
        original = Axis._update_ticks
        visited = []
        def update(axis):
            self.assertNotIn('_update_ticks', vars(axis))
            visited.append(axis)
            return original(axis)
        with patch.object(Axis, '_update_ticks', update):
            figure.canvas.draw()
        self.assertTrue(visited)

    def tearDown(self):
        plt.close('all')
        self.assertFalse('matplotlib.backends.backend_agg' in sys.modules, 'product imported Agg')

    def test_three_entries_match_pretransformed_pixels(self):
        xy = np.array([[1., 1.], [2., 8.], [10., 3.], [50., 30.], [100., 100.]])
        for entry in ('semilogx', 'semilogy', 'loglog'):
            for style in ('default', 'steps-post'):
                with self.subTest(entry=entry, style=style):
                    fig, ax = plt.subplots(figsize=(4, 3), dpi=100)
                    line, = getattr(ax, entry)(*xy.T, marker='o', markevery=[0, 2, 4],
                                               drawstyle=style, color='blue')
                    self.assertIs(type(line), Line2D)
                    ax.set(xlim=(.5, 150), ylim=(.5, 150)); ax.set_axis_off()
                    fig.canvas.draw(); actual = fig.canvas.buffer_rgba().copy()
                    other, reference = plt.subplots(figsize=(4, 3), dpi=100)
                    transformed = ax.transScale.transform(xy)
                    reference.plot(*transformed.T, marker='o', markevery=[0, 2, 4],
                                   drawstyle=style, color='blue')
                    corners = ax.transScale.transform([[.5, .5], [150., 150.]])
                    reference.set(xlim=corners[:, 0], ylim=corners[:, 1]); reference.set_axis_off()
                    other.canvas.draw()
                    np.testing.assert_array_equal(actual, other.canvas.buffer_rgba())
                    plt.close(fig); plt.close(other)

    def test_stable_style_view_resize_retain_log_points(self):
        fig, ax = plt.subplots(figsize=(4, 3), dpi=100)
        x = np.geomspace(1, 100, 1024)
        line, = ax.loglog(x, x**.5, marker='o', markevery=100)
        ax.set_axis_off(); fig.canvas.draw(); fig.canvas.buffer_rgba()
        for update in (lambda: None, lambda: line.set_color('red'),
                       lambda: ax.set_xlim(2, 80), lambda: ax.invert_yaxis(),
                       lambda: fig.set_size_inches(5, 4), lambda: fig.set_dpi(150)):
            update(); fig.canvas.draw(); fig.canvas.buffer_rgba()
            for key in ('stroke_point_bytes', 'stroke_points_scanned', 'marker_point_bytes', 'marker_points_scanned'):
                self.assertEqual(fig.canvas._gx_receipt[key], 0, key)
        line.set_ydata(x**.7); fig.canvas.draw()
        self.assertGreater(fig.canvas._gx_receipt['stroke_point_bytes'], 0)

    def test_default_ticks_base_and_inverse_transform(self):
        for base in (2, 10, np.e):
            fig, ax = plt.subplots(figsize=(6, 4), dpi=100)
            ax.loglog([1, 2, 4, 16], [1, 4, 8, 32], base=base)
            fig.canvas.draw()
            self.assertIsInstance(ax.xaxis.get_major_locator(), LogLocator)
            self.assertIsInstance(ax.xaxis.get_major_formatter(), LogFormatterSciNotation)
            loc = ax.xaxis.get_major_locator()
            np.testing.assert_allclose(ax.get_xticks(), loc.tick_values(*ax.get_xlim()))
            self.assertTrue(any('^' in text.get_text() for text in ax.get_xticklabels()))
            points = np.array([[1.2, 1.4], [8., 9.], [14., 20.]])
            for _ in range(2):
                np.testing.assert_allclose(ax.transData.inverted().transform(ax.transData.transform(points)), points, rtol=1e-12)
                ax.invert_xaxis(); ax.invert_yaxis(); fig.canvas.draw()
            ax.set_xscale('log', base=base, subs=[1., 1.5])
            fig.canvas.draw()
            np.testing.assert_allclose(ax.xaxis.get_minor_locator().tick_values(*ax.get_xlim()),
                                       LogLocator(base=base, subs=[1., 1.5]).tick_values(*ax.get_xlim()))
            cached = fig.canvas.buffer_rgba().copy()
            self.draw_without_axis_overrides(fig)
            np.testing.assert_array_equal(cached, fig.canvas.buffer_rgba())
            plt.close(fig)

    def test_invalid_log_data_preserves_pixels_and_recovers(self):
        fig, ax = plt.subplots()
        line, = ax.semilogx([1., 10., 100.], [-1., 0., 1.])
        fig.canvas.draw(); original = fig.canvas.buffer_rgba().copy()
        for bad in (0., -1., np.nan, np.inf):
            line.set_xdata([1., bad, 100.])
            with self.assertRaisesRegex(UnsupportedProfileError, 'positive finite'):
                fig.canvas.draw()
            np.testing.assert_array_equal(original, fig.canvas.buffer_rgba())
        line.set_xdata([1., 10., 100.]); fig.canvas.draw()
        np.testing.assert_array_equal(original, fig.canvas.buffer_rgba())

    def test_scale_transition_and_custom_scale_refusal(self):
        fig, ax = plt.subplots()
        ax.plot([1., 10., 100.], [1., 4., 16.], marker='o')
        fig.canvas.draw(); linear = fig.canvas.buffer_rgba().copy()
        ax.set_xscale('log'); fig.canvas.draw()
        self.assertFalse(np.array_equal(linear, fig.canvas.buffer_rgba()))
        ax.set_xscale('linear'); fig.canvas.draw()
        # Explicit limits restore the same official affine after autoscale.
        ax.set_xscale('symlog')
        with self.assertRaisesRegex(UnsupportedProfileError, 'linear/log'):
            fig.canvas.draw()
        ax.set_xscale('log', base=2); fig.canvas.draw()
        ax.lines[0].remove(); fig.canvas.draw()

    def test_numeric_math_layout_and_unsupported_command_recovery(self):
        fig, ax = plt.subplots(); ax.semilogx([1, 100], [1, 2]); fig.canvas.draw()
        renderer = fig.canvas.get_renderer()
        label = next(t for t in ax.get_xticklabels() if '^' in t.get_text())
        parsed = renderer.numeric_math(label.get_text(), label.get_fontproperties())
        self.assertTrue(any(g[1] < label.get_fontsize() for g in parsed.glyphs))
        self.assertGreater(max(g[-1] for g in parsed.glyphs)-min(g[-1] for g in parsed.glyphs), 2)
        supported = ax.text(10, 1.5, '$x^2$')
        fig.canvas.draw()
        accepted = fig.canvas.buffer_rgba().copy()
        bad = ax.text(10, 1.5, r'$\gxunsupported{1}$')
        with self.assertRaisesRegex(UnsupportedProfileError, 'numeric scientific'):
            fig.canvas.draw()
        np.testing.assert_array_equal(fig.canvas.buffer_rgba(), accepted)
        bad.remove(); fig.canvas.draw()
        np.testing.assert_array_equal(fig.canvas.buffer_rgba(), accepted)
        supported.remove()

    def test_builtin_layout_updates_without_axis_overrides_and_recovers(self):
        fig, ax = plt.subplots()
        ax.loglog([1., 10., 100.], [1., 4., 16.])
        for left in (.5, 2., 4.):
            ax.set_xlim(left, 120.)
            fig.canvas.draw(); cached = fig.canvas.buffer_rgba().copy()
            self.draw_without_axis_overrides(fig)
            np.testing.assert_array_equal(cached, fig.canvas.buffer_rgba())
        ax.xaxis.get_major_ticks()[0].label1.set_fontweight('bold')
        # Make the modified first tick visible.
        ax.set_xlim(.1, 120.)
        for tick in ax.xaxis.get_major_ticks(): tick.label1.set_fontweight('bold')
        with self.assertRaises(UnsupportedProfileError): fig.canvas.draw()
        self.assertNotIn('_update_ticks', vars(ax.xaxis))
        self.assertNotIn('_update_ticks', vars(ax.yaxis))
        for tick in ax.xaxis.get_major_ticks(): tick.label1.set_fontweight('normal')
        fig.canvas.draw()

    def test_custom_locator_keeps_official_calls_and_float_marker_spacing(self):
        class CountingLocator(LogLocator):
            calls = 0
            def __call__(self):
                self.calls += 1
                return super().__call__()
        fig, ax = plt.subplots()
        line, = ax.semilogx(np.geomspace(1, 100, 30), np.arange(30), 'o-', markevery=.1)
        locator = CountingLocator()
        ax.xaxis.set_major_locator(locator)
        fig.canvas.draw(); fig.canvas.buffer_rgba()
        self.assertGreater(locator.calls, 1)
        before = locator.calls
        ax.set_xlim(2, 80); fig.canvas.draw()
        self.assertGreater(locator.calls-before, 1)
        expected = line.get_transform().transform(line.get_xydata())
        np.testing.assert_allclose(ax.transData.inverted().transform(expected), line.get_xydata(), atol=1e-12)
        self.assertNotIn('_update_ticks', vars(ax.xaxis))
