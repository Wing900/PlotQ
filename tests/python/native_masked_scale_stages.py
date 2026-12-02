"""Masked transform dispatch preserves storage and explicit subclasses."""
from contextlib import ExitStack
import unittest
from unittest.mock import patch
import numpy as np
from matplotlib import scale
from matplotlib_gx.frontend.scale_transforms import apply
from matplotlib_gx import _native


class MaskedStages(unittest.TestCase):
    def test_selected_cast_values_and_status(self):
        for source_dtype in ['f2', 'f4', 'f8']:
            source = np.array([np.inf, np.nan, np.finfo(source_dtype).max,
                               np.finfo(source_dtype).smallest_subnormal], dtype=source_dtype)
            source.view('u'+str(source.dtype.itemsize))[1] = {
                'f2': 0x7c01, 'f4': 0x7f800001, 'f8': 0x7ff0000000000001}[source_dtype]
            for target_dtype in ['f2', 'f4', 'f8']:
                for selection in [[True]*4, [False]*4, [False, True, True, False]]:
                    target = np.ones(4, dtype=target_dtype)
                    expected = target.copy()
                    flags = []
                    previous = np.geterrcall()
                    try:
                        with np.errstate(all='call'):
                            np.seterrcall(lambda message, status: flags.append(status))
                            np.copyto(expected, source, where=selection, casting='unsafe')
                    finally:
                        np.seterrcall(previous)
                    actual, event = _native.numeric_copy(target, source, np.asarray(selection))
                    self.assertEqual(actual.tobytes(), expected.tobytes())
                    self.assertEqual(event, ('cast', flags[0] if flags else 0, 0))

    def test_shared_helper_uses_native_operations_and_keeps_subclass(self):
        class Tagged(np.ma.MaskedArray):
            pass
        values = np.ma.array([.25, 2., -3.], mask=[True, False, False],
                             fill_value=7, hard_mask=True).view(Tagged)
        for transform in [scale.AsinhTransform(2), scale.InvertedAsinhTransform(2)]:
            expected = transform.transform(values)
            with ExitStack() as guards:
                for name in ['arcsinh', 'sinh', 'copyto']:
                    guards.enter_context(patch.object(np, name, side_effect=AssertionError('old unary')))
                for name in ['true_divide', 'multiply']:
                    guards.enter_context(patch.object(np.ma.core, name, side_effect=AssertionError('old masked arithmetic')))
                actual = apply(transform, values)
            self.assertIs(type(actual), type(expected))
            self.assertEqual(actual.data.tobytes(), expected.data.tobytes())
            np.testing.assert_array_equal(actual.mask, expected.mask)
            self.assertEqual(actual.fill_value, expected.fill_value)
            self.assertEqual(actual.hardmask, expected.hardmask)


if __name__ == '__main__':
    unittest.main()
