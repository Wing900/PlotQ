"""LUT initialization and image decoding share the native color declaration."""
import unittest
from unittest.mock import patch

import matplotlib
matplotlib.use('Agg')
from matplotlib import colors, pyplot as plt
import numpy as np

from matplotlib_gx import _native
from matplotlib_gx.frontend.color_tables import colormap_lut
from matplotlib_gx.frontend.artists.axesimage import _ImageAdapter
from matplotlib_gx.frontend.errors import UnsupportedProfileError


class NativeColorTables(unittest.TestCase):
    def test_builtin_initialization_avoids_official_numeric_builders(self):
        declarations = [colors.ListedColormap(['red', '#12345680', 'none']),
                        colors.LinearSegmentedColormap.from_list('segments', ['red', 'blue', 'green'], N=17)]
        for dtype in (np.float16, np.float32):
            points = {name: np.array([[0, 0, 0], [.2, .4, .1], [.5, .7, .9], [1, 1, 1]], dtype=dtype)
                      for name in ('red', 'green', 'blue')}
            declarations.append(colors.LinearSegmentedColormap('typed', points, N=17))
        for cmap in declarations:
            expected = cmap.copy()
            expected._ensure_inited()
            with patch.object(type(cmap), '_init', side_effect=AssertionError('legacy LUT init')):
                actual = colormap_lut(cmap)
            np.testing.assert_allclose(actual, expected._lut, rtol=0, atol=2e-14)
            np.testing.assert_array_equal((actual*255).astype(np.uint8), (expected._lut*255).astype(np.uint8))
            self.assertIs(actual, colormap_lut(cmap))
            cmap.set_bad('yellow')
            self.assertIs(actual, colormap_lut(cmap))
            np.testing.assert_array_equal(actual[-1], colors.to_rgba('yellow'))

    def test_callable_channel_is_an_explicit_boundary(self):
        received = []
        def red(values):
            received.append(values.copy())
            return np.sqrt(values)
        cmap = colors.LinearSegmentedColormap('callback', dict(
            red=red, green=((0, 0, 0), (1, 1, 1)), blue=((0, 1, 1), (1, 0, 0))), N=17, gamma=.7)
        expected = cmap.copy()
        expected._ensure_inited()
        received.clear()
        with patch.object(colors.LinearSegmentedColormap, '_init', side_effect=AssertionError('legacy LUT init')):
            actual = colormap_lut(cmap)
        self.assertEqual(len(received), 1)
        np.testing.assert_allclose(received[0], np.linspace(0, 1, 17)**.7, rtol=0, atol=2e-15)
        np.testing.assert_allclose(actual, expected._lut, rtol=0, atol=2e-14)

    def test_scalar_image_owns_raw_mask_and_reuses_data_for_style(self):
        fig, ax = plt.subplots()
        session = _native.ImageSession()
        adapter = None
        try:
            data = np.ma.array([[0., 1.], [2., 3.]], mask=[[False, True], [False, False]], dtype=np.float16)
            artist = ax.imshow(data, interpolation='nearest', norm=colors.Normalize(0, 3),
                               cmap=colors.ListedColormap(['red', 'blue']))
            adapter = _ImageAdapter(artist, session)
            with patch.object(colors.ListedColormap, '_init', side_effect=AssertionError('legacy LUT init')), \
                 patch.object(colors.Colormap, '__call__', side_effect=AssertionError('legacy LUT mapping')), \
                 patch('numpy.ma.filled', side_effect=AssertionError('Python image mask fill')), \
                 patch('numpy.isinf', side_effect=AssertionError('Python image finite scan')):
                image_id, _, _ = adapter.sync()
                accepted = session.stats()['accepted_data_bytes']
                artist.norm.vmax = 4
                adapter.sync()
                self.assertEqual(session.stats()['accepted_data_bytes'], accepted)
            np.testing.assert_array_equal(session.snapshot(image_id), [[0., np.nan], [2., 3.]])
            artist.set_data(np.array([[1e100, 0.], [0., 0.]]))
            with self.assertRaises(UnsupportedProfileError):
                adapter.sync()
            np.testing.assert_array_equal(session.snapshot(image_id), [[0., np.nan], [2., 3.]])
        finally:
            if adapter is not None:
                adapter.close()
            session.close()
            plt.close(fig)


if __name__ == '__main__': unittest.main()
