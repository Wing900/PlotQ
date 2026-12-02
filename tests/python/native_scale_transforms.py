"""Shared transform provider preserves explicit callback boundaries."""
import unittest
import numpy as np
from matplotlib import scale
from matplotlib_gx.frontend.scale_transforms import apply


class SharedScale(unittest.TestCase):
    def test_invalid_transform_declaration(self):
        from matplotlib_gx import _native
        source = _native.ScalarMapping.prepare(np.array([.5]), False)
        with self.assertRaises(ValueError):
            source.transform(dict(kind='power', gamma=2., vmin=None, vmax=None, clip=False), inverse=True)

    def test_empty_and_linear_region(self):
        transform = scale.SymmetricalLogTransform(10, 1, 1)
        for dtype in [np.float16, np.float32, np.float64]:
            for values in [[], [.2, .5, .8]]:
                for inverse in [False, True]:
                    x = np.array(values, dtype=dtype)
                    a = apply(transform,x,inverse=inverse)
                    b = (transform.inverted() if inverse else transform).transform(x)
                    self.assertEqual(a.dtype,b.dtype)
                    np.testing.assert_allclose(a,b,rtol=2e-3 if dtype == np.float16 else 2e-6)

    def test_builtin_and_composite(self):
        transforms = [scale.LogTransform(2, 'mask'), scale.LogTransform(3, 'clip'),
                      scale.LogitTransform(), scale.SymmetricalLogTransform(10, 1, 1),
                      scale.AsinhTransform(1),
                      scale.FuncTransform(lambda x: x * 2, lambda x: x / 2) + scale.LogTransform(2)]
        for transform in transforms:
            for dtype in [np.float16, np.float32, np.float64]:
                for masked in [False, True]:
                    for inverse in [False, True]:
                        value = np.array([.2, .5, .8, 2.], dtype=dtype)
                        if masked: value = np.ma.array(value, mask=[0, 1, 0, 0])
                        with self.subTest(transform=str(transform), dtype=dtype, masked=masked, inverse=inverse):
                            a = apply(transform, value, inverse=inverse)
                            b = (transform.inverted() if inverse else transform).transform(value)
                            self.assertEqual(np.asarray(a).dtype, np.asarray(b).dtype)
                            np.testing.assert_array_equal(np.ma.getmaskarray(a), np.ma.getmaskarray(b))
                            valid = ~np.ma.getmaskarray(b)
                            np.testing.assert_allclose(np.asarray(a)[valid], np.asarray(b)[valid], rtol=2e-3 if dtype == np.float16 else 2e-6, atol=1e-12)


if __name__ == '__main__': unittest.main()
