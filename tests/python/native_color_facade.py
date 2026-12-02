"""Direct CPU facade boundary checks against the pinned upstream implementation."""
import unittest
import numpy as np
from matplotlib import colors
from matplotlib_gx import facade_color as native


class ColorFacade(unittest.TestCase):
    def assert_values(self, actual, expected):
        self.assertEqual(np.shape(actual), np.shape(expected))
        self.assertEqual(np.asarray(actual).dtype, np.asarray(expected).dtype)
        np.testing.assert_array_equal(np.ma.getmaskarray(actual), np.ma.getmaskarray(expected))
        mask = ~np.ma.getmaskarray(expected)
        np.testing.assert_allclose(np.asarray(actual)[mask], np.asarray(expected)[mask], rtol=2e-3 if np.asarray(expected).dtype == np.float16 else 2e-6, atol=1e-12)

    def test_normalized_queries(self):
        factories = [(lambda: colors.Normalize(-2, 4), 'linear'),
                     (lambda: colors.PowerNorm(.7, -2, 4), 'power'),
                     (lambda: colors.TwoSlopeNorm(0, -2, 4), 'two_slope'),
                     (lambda: colors.BoundaryNorm([-2, 0, 1, 4], 5), 'boundary')]
        for factory, kind in factories:
            for dtype in (np.float16, np.float32, np.float64, np.int16):
                for masked in (False, True):
                    value = np.array([-3, -2, 0, 1, 4, 8], dtype=dtype)
                    if masked:
                        value = np.ma.array(value, mask=[0, 1, 0, 0, 0, 0])
                    for clip in (False, True):
                        with self.subTest(kind=kind, dtype=dtype, masked=masked, clip=clip):
                            if kind == 'two_slope': clip = False
                            self.assert_values(native.norm_call(factory(), value, clip, kind), factory()(value, clip))

    def test_inverse_queries(self):
        factories = [(lambda: colors.Normalize(-2, 4), 'linear'),
                     (lambda: colors.PowerNorm(.7, -2, 4), 'power'),
                     (lambda: colors.TwoSlopeNorm(0, -2, 4), 'two_slope')]
        for factory, kind in factories:
            for dtype in (np.float16, np.float32, np.float64):
                for scalar in (False, True):
                    value = dtype(.3) if scalar else np.ma.array([-.2, 0, .3, 1, 1.2], dtype=dtype, mask=[0, 0, 1, 0, 0])
                    with self.subTest(kind=kind, dtype=dtype, scalar=scalar):
                        self.assert_values(native.norm_inverse(factory(), value, kind), factory().inverse(value))

    def test_lut_queries(self):
        for bad in [(0, 0, 0, 0), (.001, .002, .003, .001), (.8, 0, 0, 1)]:
            cmap = colors.ListedColormap(['red', 'green', 'blue']).with_extremes(bad=bad)
            for dtype in (np.float16, np.float32, np.float64, np.int64):
                for masked in (False, True):
                    value = np.array([-1, 0, 1, 2], dtype=dtype)
                    if masked: value = np.ma.array(value, mask=[0, 1, 0, 0])
                    for byte in (False, True):
                        for alpha in (None, .7, np.array([0., .3, .8, 1.])):
                            with self.subTest(bad=bad, dtype=dtype, masked=masked, byte=byte):
                                actual, mask = native.lookup(cmap, value, alpha, byte)
                                expected, expected_mask = cmap._get_rgba_and_mask(value, alpha, byte)
                                np.testing.assert_array_equal(actual, expected)
                                np.testing.assert_array_equal(mask, expected_mask)

    def test_initialization_and_gamma(self):
        for factory, family in [(lambda: colors.ListedColormap(['red', '#abcdef', (0., .2, .4, .6)]), 'listed'),
                                (lambda: colors.LinearSegmentedColormap.from_list('x', ['red', 'blue'], N=17), 'segmented')]:
            a, b = factory(), factory()
            native.initialize(a, family)
            b._init()
            np.testing.assert_allclose(a._lut, b._lut, rtol=1e-14, atol=1e-14)
            before = a._lut
            a._rgba_bad = (.1, .2, .3, .4)
            native.update_extremes(a)
            self.assertIs(a._lut, before)
            np.testing.assert_array_equal(a._lut[-1], a._rgba_bad)

    def test_rgb_modes(self):
        from matplotlib.colorizer import Colorizer
        for dtype in (np.float16, np.float32, np.float64, np.uint8):
            for channels in (3, 4):
                for masked in (False, True):
                    for byte in (False, True):
                        for norm in (False, True):
                            value = np.array([[[.1, .3, .7, .8], [.2, .5, .9, .4]]], dtype=float)[..., :channels]
                            if dtype == np.uint8: value = value * 255
                            value = value.astype(dtype)
                            if masked:
                                mask = np.zeros(value.shape, dtype=bool)
                                mask[0, 0, 1] = True
                                value = np.ma.array(value, mask=mask)
                            actual_input, expected_input = value.copy(), value.copy()
                            with self.subTest(dtype=dtype, channels=channels, masked=masked, byte=byte, norm=norm):
                                actual = native.image_rgba(actual_input, .7, byte, norm)
                                expected = Colorizer._pass_image_data(expected_input, .7, byte, norm)
                                self.assert_values(actual, expected)
                                self.assertEqual(actual is actual_input, expected is expected_input)
                                self.assert_values(actual_input, expected_input)

    def test_autoscale_callback_order(self):
        for factory, operation in [(lambda: colors.Normalize(), native.autoscale_none),
                                   (lambda: colors.TwoSlopeNorm(3), native.two_slope_autoscale),
                                   (lambda: colors.CenteredNorm(3), native.centered_autoscale_none)]:
            for value in (np.array([-1., 2., 4.]), np.array([]), np.ma.array([1., 2.], mask=True)):
                a, b = factory(), factory()
                actual, expected = [], []
                a.callbacks.connect('changed', lambda: actual.append((a.vmin, a.vmax)))
                b.callbacks.connect('changed', lambda: expected.append((b.vmin, b.vmax)))
                errors = []
                for call in (lambda: operation(a, value), lambda: b.autoscale_None(value)):
                    try: call(); errors.append(None)
                    except Exception as error: errors.append(type(error))
                with self.subTest(norm=type(a).__name__, value=value):
                    self.assertEqual(errors[0], errors[1])
                    self.assertEqual(actual, expected)
                    self.assertEqual((a.vmin, a.vmax), (b.vmin, b.vmax))


if __name__ == '__main__':
    unittest.main()
