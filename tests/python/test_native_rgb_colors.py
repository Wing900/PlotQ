"""RGB data/mask/dtype and source effects against the independent Colorizer."""
import unittest
from unittest.mock import patch
import matplotlib
matplotlib.use('Agg')
from matplotlib import pyplot as plt
from matplotlib.colorizer import Colorizer
import numpy as np

from matplotlib_gx import _native
from matplotlib_gx.frontend.scalar_colors import update_scalarmappable, _OWNERS
from matplotlib_gx.frontend.artists.quadmesh import _GridAdapter


class NativeRgbColors(unittest.TestCase):
    def test_rgb_data_masks_dtypes_and_source_side_effects(self):
        for dtype in (np.float16, np.float32, np.float64, np.uint8):
            for channels in (3, 4):
                for masked in (False, True):
                    for alpha in (None, .3):
                        raw = np.array([[[.2, .4, .6, .8], [.1, .3, .5, .7]]])[:, :, :channels]
                        if dtype == np.uint8:
                            raw *= 255
                        raw = raw.astype(dtype)
                        data = np.ma.array(raw, mask=False) if masked else raw
                        if masked:
                            data.mask[0, 0, 0] = True
                        expected_source = data.copy()
                        expected = Colorizer().to_rgba(expected_source, alpha=alpha)
                        owner = _native.ScalarMapping.rgb(np.asarray(np.ma.getdata(data)),
                            np.ma.getmask(data), np.asarray([] if alpha is None else alpha, dtype=np.float64), masked)
                        with self.subTest(dtype=dtype, channels=channels, masked=masked, alpha=alpha):
                            actual = owner.query_rgba().reshape(expected.shape)
                            self.assertEqual(actual.dtype, expected.dtype)
                            np.testing.assert_array_equal(actual, np.ma.getdata(expected))
                            np.testing.assert_array_equal(owner.query_mask().reshape(expected.shape), np.ma.getmaskarray(expected))
                            self.assertIs(owner.query_rgba(), owner.query_rgba())
                            owner.apply_source_effects(np.asarray(np.ma.getdata(data)), np.ma.getmask(data))
                            np.testing.assert_array_equal(np.ma.getdata(data), np.ma.getdata(expected_source))
                            np.testing.assert_array_equal(np.ma.getmaskarray(data), np.ma.getmaskarray(expected_source))

    def test_mesh_rgb_skips_official_pass_through_and_retains_hot_owner(self):
        fig, axes = plt.subplots(1, 2)
        try:
            data = np.ma.array([[[.2, .4, .6, .8], [.1, .3, .5, .7]]], mask=False)
            data.mask[0, 0, 0] = True
            expected = axes[0].pcolormesh(data.copy(), shading='flat', snap=True)
            artist = axes[1].pcolormesh(data.copy(), shading='flat', snap=True)
            expected.update_scalarmappable()
            with patch.object(Colorizer, '_pass_image_data', side_effect=AssertionError('legacy RGB solver')):
                update_scalarmappable(artist)
                first = artist._mapped_colors
                owner = _OWNERS[artist]['owner']
                update_scalarmappable(artist)
                self.assertIs(artist._mapped_colors, first)
                self.assertIs(_OWNERS[artist]['owner'], owner)
            np.testing.assert_array_equal(artist.get_facecolors(), expected.get_facecolors())
            np.testing.assert_array_equal(np.ma.getmaskarray(artist.get_facecolors()), np.ma.getmaskarray(expected.get_facecolors()))
            np.testing.assert_array_equal(artist.get_array(), expected.get_array())
        finally:
            plt.close(fig)

    def test_hot_grid_does_not_reconvert_native_color_buffer(self):
        fig, ax = plt.subplots()
        fills = _native.FillSession()
        adapter = None
        try:
            artist = ax.pcolormesh(np.arange(6.).reshape(2, 3), shading='flat', snap=True)
            adapter = _GridAdapter(artist, fills)
            adapter.sync()
            original_asarray = np.asarray
            def guard(value, *args, **kwargs):
                if getattr(value, 'shape', None) == (6, 4):
                    raise AssertionError('hot native facecolor conversion')
                return original_asarray(value, *args, **kwargs)
            with patch('numpy.asarray', side_effect=guard):
                adapter.sync()
        finally:
            if adapter is not None:
                adapter.close()
            fills.close()
            plt.close(fig)


if __name__ == '__main__': unittest.main()
