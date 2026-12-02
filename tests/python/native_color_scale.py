"""Generated ScaleNorm provider comparison against unmodified upstream."""
import functools
import unittest
import numpy as np
from matplotlib import colors, scale
from matplotlib_gx import facade_color_scale as native


def factories():
    yield lambda: colors.LogNorm(.1, 10)
    yield lambda: colors.SymLogNorm(1, vmin=-10, vmax=10)
    yield lambda: colors.AsinhNorm(1, vmin=-10, vmax=10)
    for base in [.5, 2, 3, np.e, 10]:
        for nonpositive in ['mask', 'clip']:
            cls = colors.make_norm_from_scale(functools.partial(scale.LogScale, base=base, nonpositive=nonpositive))(colors.Normalize)
            yield lambda cls=cls: cls(.1, 10)
    for nonpositive in ['mask', 'clip']:
        cls = colors.make_norm_from_scale(functools.partial(scale.LogitScale, nonpositive=nonpositive))(colors.Normalize)
        yield lambda cls=cls: cls(.1, .9)
    cls = colors.make_norm_from_scale(scale.LinearScale)(colors.Normalize)
    yield lambda: cls(-10, 10)
    yield lambda: colors.FuncNorm((lambda x: x * 2 + 1, lambda x: (x - 1) / 2), -10, 10)
    yield lambda: colors.FuncNorm((lambda x: -x, lambda x: -x), -10, 10)
    cls = colors.make_norm_from_scale(functools.partial(scale.FuncScaleLog, functions=(lambda x: x * 2, lambda x: x / 2), base=2))(colors.Normalize)
    yield lambda: cls(.1, 10)


class ScaleColor(unittest.TestCase):
    def equal(self, a, b):
        self.assertEqual(np.shape(a), np.shape(b))
        self.assertEqual(np.asarray(a).dtype, np.asarray(b).dtype)
        np.testing.assert_array_equal(np.ma.getmaskarray(a), np.ma.getmaskarray(b))
        valid = ~np.ma.getmaskarray(b)
        np.testing.assert_allclose(np.asarray(a)[valid], np.asarray(b)[valid], rtol=2e-3 if np.asarray(b).dtype == np.float16 else 2e-6, atol=1e-12)

    def test_forward_inverse(self):
        for factory in factories():
            for dtype in [np.float16, np.float32, np.float64]:
                for inverse in [False, True]:
                    for clip in [False, True]:
                        x = np.ma.array([-2, 0, .2, .5, 1, 2, np.nan, np.inf], dtype=dtype, mask=[0,0,1,0,0,0,0,0])
                        a, b = factory(), factory()
                        with self.subTest(norm=str(a._trf), dtype=dtype, inverse=inverse, clip=clip):
                            actual = native.inverse(a, x) if inverse else native.call(a, x, clip)
                            expected = b.inverse(x) if inverse else b(x, clip)
                            self.equal(actual, expected)

    def test_empty_and_scalar(self):
        for factory in factories():
            for dtype in [np.float16, np.float32, np.float64]:
                for x in [np.array([], dtype=dtype), dtype(.5)]:
                    for inverse in [False, True]:
                        a, b = factory(), factory()
                        with self.subTest(norm=str(a._trf), dtype=dtype, shape=np.shape(x), inverse=inverse):
                            actual = native.inverse(a, x) if inverse else native.call(a, x)
                            expected = b.inverse(x) if inverse else b(x)
                            self.equal(actual, expected)

    def test_callback_order(self):
        for operation in ['call', 'inverse', 'autoscale']:
            traces = []
            results = []
            for use_native in [False, True]:
                trace = []
                def forward(x):
                    trace.append(('forward', x.shape, str(x.dtype)))
                    return x * 2 + 1
                def backward(x):
                    trace.append(('inverse', x.shape, str(x.dtype)))
                    return (x - 1) / 2
                norm = colors.FuncNorm((forward, backward), -2, 4)
                value = np.ma.array([-.5, .2, 2.], dtype=np.float32, mask=[0,1,0])
                if operation == 'call':
                    result = native.call(norm, value, True) if use_native else norm(value, True)
                elif operation == 'inverse':
                    result = native.inverse(norm, value) if use_native else norm.inverse(value)
                else:
                    norm.vmin = norm.vmax = None
                    if use_native: native.autoscale_none(norm, value)
                    else: norm.autoscale_None(value)
                    result = np.asarray([norm.vmin, norm.vmax])
                traces.append(trace)
                results.append(result)
            self.assertEqual(traces[0], traces[1])
            self.equal(results[0], results[1])

    def test_automatic_bounds(self):
        for factory in factories():
            for masked in [False, True]:
                x = np.array([-2., 0., .2, .5, 1., 2., np.inf, np.nan])
                if masked: x = np.ma.array(x, mask=[0,0,1,0,0,0,0,0])
                a, b = factory(), factory()
                a.vmin = a.vmax = b.vmin = b.vmax = None
                with self.subTest(norm=str(a._trf), masked=masked):
                    native.autoscale_none(a,x)
                    b.autoscale_None(x)
                    self.assertEqual((a.vmin,a.vmax), (b.vmin,b.vmax))


if __name__ == '__main__': unittest.main()
