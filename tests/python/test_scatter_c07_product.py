"""Explicit scatter-feature real-wheel product contracts; no Agg fallback."""
import unittest
import sys
import numpy as np
import matplotlib
matplotlib.use('module://matplotlib_gx.frontend.backend', force=True)
from matplotlib import pyplot as plt
from matplotlib.collections import PathCollection
from matplotlib.markers import MarkerStyle
from matplotlib_gx import _native
from matplotlib_gx.frontend.errors import UnsupportedProfileError


class ScatterContracts(unittest.TestCase):
    def tearDown(self):
        plt.close('all')

    def figure(self):
        fig, ax = plt.subplots(figsize=(4, 3), dpi=80)
        ax.set(xlim=(0, 1), ylim=(0, 1))
        return fig, ax

    def color(self, fig, ax, point, rgb):
        pixels = fig.canvas.buffer_rgba()
        x, y = np.rint(ax.transData.transform(point)).astype(int)
        np.testing.assert_allclose(pixels[-1-y, x, :3], rgb, atol=3)

    def test_official_scatter_draw_stable_and_updates(self):
        fig, ax = self.figure()
        artist = ax.scatter([.25, .75], [.5, .5], s=400, color='red', marker='o', edgecolors='none')
        self.assertIs(type(artist), PathCollection)
        fig.canvas.draw()
        self.color(fig, ax, (.25, .5), [255, 0, 0])
        session = fig.canvas._gx_collections
        before = session.stats()['accepted_data_bytes']
        fig.canvas.draw()
        self.assertEqual(fig.canvas._gx_receipt['marker_upload_bytes'], 0)
        artist.set_facecolor('blue')
        artist.set_sizes([576])
        fig.canvas.draw()
        self.assertEqual(session.stats()['accepted_data_bytes'], before)
        self.assertEqual(fig.canvas._gx_receipt['marker_point_bytes'], 0)
        self.color(fig, ax, (.25, .5), [0, 0, 255])
        artist.set_offsets([[.5, .75]])
        fig.canvas.draw()
        self.color(fig, ax, (.5, .75), [0, 0, 255])
        self.assertEqual(session.stats()['accepted_data_bytes'], before+16)
        self.assertEqual(fig.canvas._gx_receipt['submissions'], 1)
        self.assertEqual(fig.canvas._gx_receipt['command_buffers'], 1)
        self.assertEqual(fig.canvas._gx_renderer.stats()['sample_count'], 4)
        self.assertNotIn('matplotlib.backends.backend_agg', sys.modules)

    def test_mixed_order_square_clip_and_alpha(self):
        fig, ax = self.figure()
        ax.plot([0, 1], [.5, .5], color='red', linewidth=15, zorder=2)
        artist = ax.scatter([.5], [.5], marker='s', s=900, color='blue', zorder=3)
        fig.canvas.draw()
        self.color(fig, ax, (.5, .5), [0, 0, 255])
        artist.set_zorder(1)
        fig.canvas.draw()
        self.color(fig, ax, (.5, .5), [255, 0, 0])
        artist.set_offsets([[.5, .8]])
        artist.set_facecolor((.5, .5, .5, .5))
        fig.canvas.draw()
        pixels = fig.canvas.buffer_rgba()
        x, y = np.rint(ax.transData.transform((.5, .8))).astype(int)
        np.testing.assert_allclose(pixels[-1-y, x, :3], [205]*3, atol=3)

    def test_shared_reversed_multiaxes_and_resize(self):
        fig, axs = plt.subplots(1, 2, sharey=True, figsize=(6, 3), dpi=80)
        for ax, marker, color in zip(axs, ['o', 's'], ['red', 'blue']):
            ax.scatter([.25], [.75], s=400, marker=marker, color=color)
            ax.set(xlim=(0, 1), ylim=(0, 1))
        axs[1].invert_xaxis()
        fig.canvas.draw()
        self.color(fig, axs[0], (.25, .75), [255, 0, 0])
        self.color(fig, axs[1], (.25, .75), [0, 0, 255])
        before = fig.canvas._gx_collections.stats()['accepted_data_bytes']
        fig.set_dpi(120)
        fig.canvas.draw()
        self.color(fig, axs[1], (.25, .75), [0, 0, 255])
        self.assertEqual(fig.canvas._gx_collections.stats()['accepted_data_bytes'], before)

    def test_visibility_remove_empty_clear_and_close(self):
        fig, ax = self.figure()
        artist = ax.scatter([.5], [.5], color='red')
        fig.canvas.draw()
        session = fig.canvas._gx_collections
        artist.set_visible(False)
        fig.canvas.draw()
        self.assertEqual(session.stats()['live_collections'], 1)
        artist.set_visible(True)
        artist.set_offsets(np.empty((0, 2)))
        fig.canvas.draw()
        self.assertEqual(session.stats()['live_points'], 0)
        artist.remove()
        fig.canvas.draw()
        self.assertEqual(session.stats()['live_collections'], 0)
        ax.scatter([.4], [.4], marker='s')
        fig.canvas.draw()
        ax.clear()
        fig.canvas.draw()
        self.assertEqual(session.stats()['live_collections'], 0)
        plt.close(fig)
        self.assertTrue(session.stats()['closed'])

    def test_bad_profile_preserves_pixels_and_retry(self):
        fig, ax = self.figure()
        artist = ax.scatter([.25, .75], [.5, .5], color='red')
        fig.canvas.draw()
        old = fig.canvas.buffer_rgba()
        artist.set_sizes([20, 30, 40])
        with self.assertRaises(UnsupportedProfileError):
            fig.canvas.draw()
        np.testing.assert_array_equal(fig.canvas.buffer_rgba(), old)
        artist.set_sizes([36])
        artist.set_paths([MarkerStyle('^').get_path()])
        with self.assertRaises(UnsupportedProfileError):
            fig.canvas.draw()
        marker = MarkerStyle('o')
        artist.set_paths([marker.get_path().transformed(marker.get_transform())])
        artist.set_linewidths([np.nan])
        with self.assertRaises((ValueError, UnsupportedProfileError)):
            fig.canvas.draw()
        artist.set_linewidths([1.])
        artist.set_offsets([[.5, .5]])
        fig.canvas.draw()
        self.color(fig, ax, (.5, .5), [255, 0, 0])

    def test_native_authority_cannot_be_swapped_or_closed(self):
        fig, ax = self.figure()
        ax.scatter([.5], [.5])
        fig.canvas.draw()
        other = _native.CollectionSession()
        self.addCleanup(other.close)
        with self.assertRaises(RuntimeError):
            fig.canvas._gx_renderer.bind_collections(other)
        fig.canvas._gx_collections.close()
        with self.assertRaises(RuntimeError):
            fig.canvas.draw()
    def test_rectangular_clip_and_size_scales_once(self):
        fig, ax = self.figure()
        ax.set_axis_off()
        artist = ax.scatter([0.], [.5], s=1600, marker='s', color='red', edgecolors='none')
        fig.canvas.draw()
        pixels = fig.canvas.buffer_rgba()
        x, y = np.rint(ax.transData.transform((0., .5))).astype(int)
        np.testing.assert_allclose(pixels[-1-y, x-8, :3], [255]*3, atol=2)
        np.testing.assert_allclose(pixels[-1-y, x+8, :3], [255, 0, 0], atol=2)
        artist.set_clip_on(False)
        fig.canvas.draw()
        np.testing.assert_allclose(fig.canvas.buffer_rgba()[-1-y, x-8, :3], [255, 0, 0], atol=2)
        artist.set_offsets([[.5, .5]])
        artist.set_sizes([400])
        for dpi in (80, 160):
            fig.set_dpi(dpi)
            fig.canvas.draw()
            pixels = fig.canvas.buffer_rgba()
            x, y = np.rint(ax.transData.transform((.5, .5))).astype(int)
            row = pixels[-1-y, :, :3]
            width = np.count_nonzero((row[:, 0] > 240) & (row[:, 1] < 20) & (row[:, 2] < 20))
            self.assertLess(abs(width - 20*dpi/72), 2.5)
            self.assertEqual(fig.canvas._gx_receipt['marker_point_bytes'], 0 if dpi == 160 else 8)

    def test_unsupported_colors_masks_and_antialias_refuse(self):
        fig, ax = self.figure()
        artist = ax.scatter([.25, .75], [.5, .5], color='red')
        fig.canvas.draw()
        old = fig.canvas.buffer_rgba()
        mutations = [
            (lambda: artist.set_hatch('x'), lambda: artist.set_hatch(None)),
            (lambda: artist.set_sizes([np.inf]), lambda: artist.set_sizes([36])),
            (lambda: artist.set_antialiased(False), lambda: artist.set_antialiased(True)),
            (lambda: artist.set_rasterized(True), lambda: artist.set_rasterized(False)),
            (lambda: artist.set_agg_filter(lambda image, dpi: image), lambda: artist.set_agg_filter(None)),
        ]
        for bad, restore in mutations:
            bad()
            with self.assertRaises(UnsupportedProfileError):
                fig.canvas.draw()
            np.testing.assert_array_equal(fig.canvas.buffer_rgba(), old)
            restore()
        # Historical test identity retained; masks/colors are now supported.
        masked = ax.scatter(np.ma.array([.5, .6], mask=[True, False]), [.4, .6])
        fig.canvas.draw()
        self.assertEqual(fig.canvas._gx_collections.stats()['live_points'], 3)
        masked.remove()
        fig.canvas.draw()
        np.testing.assert_array_equal(fig.canvas.buffer_rgba(), old)
        fig.canvas.draw()

    def test_missing_foreign_duplicate_native_authority_preserves_frame(self):
        fig, ax = self.figure()
        artist = ax.scatter([.5], [.5], color='red')
        fig.canvas.draw()
        canvas = fig.canvas
        old = canvas.buffer_rgba()
        before = canvas._gx_renderer.stats()['frame_count']
        cid = canvas._gx_collection_adapters[artist]._collection_id
        marker = dict(kind='marker', id=cid, ranges=(0., 1., 0., 1.))
        other = _native.CollectionSession()
        self.addCleanup(other.close)
        cases = [dict(items=[marker]), dict(items=[marker], collections=other),
                 dict(items=[marker, marker], collections=canvas._gx_collections),
                 dict(items=[dict(marker, id=9999)], collections=canvas._gx_collections)]
        for description in cases:
            with self.assertRaises((ValueError, RuntimeError, KeyError)):
                canvas._gx_renderer.draw_frame(canvas._gx_session, description)
            np.testing.assert_array_equal(canvas.buffer_rgba(), old)
        self.assertEqual(canvas._gx_renderer.stats()['frame_count'], before)
        canvas.draw()
        self.color(fig, ax, (.5, .5), [255, 0, 0])


if __name__ == '__main__':
    unittest.main()
