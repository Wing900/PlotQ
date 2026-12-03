"""Storage, diagnostics and ownership boundaries for the native scalar leaf."""
import unittest
from unittest.mock import patch
import numpy as np
from matplotlib_gx import _native
from matplotlib_gx.frontend.numeric_diagnostics import publish


class ScalarBinaryContract(unittest.TestCase):
    def test_readonly_unaligned_and_endian_inputs(self):
        for code in ['i2', 'u8', 'f2', 'f4', 'f8', 'c8', 'c16']:
            for endian in ['<', '>']:
                dtype = np.dtype(endian + code)
                a = np.ndarray((), dtype=dtype, buffer=bytearray(dtype.itemsize + 1), offset=1)
                b = np.ndarray((), dtype=dtype, buffer=bytearray(dtype.itemsize + 1), offset=1)
                a[()] = 2
                b[()] = 3
                a.flags.writeable = b.flags.writeable = False
                before = (a.tobytes(), b.tobytes())
                with self.subTest(dtype=dtype):
                    result, event = _native.numeric_scalar_binary(a, b, 'multiply')
                    self.assertEqual(result.tobytes(), (a[()] * b[()]).tobytes())
                    self.assertEqual(event, ('scalar multiply', 0, 0))
                    self.assertEqual((a.tobytes(), b.tobytes()), before)

    def test_diagnostic_publication_is_a_separate_source_boundary(self):
        left, right = np.asarray(np.finfo('f8').max), np.asarray(2.)
        with np.errstate(all='raise'):
            result, event = _native.numeric_scalar_binary(left, right, 'multiply')
            self.assertEqual(result, np.inf)
            self.assertEqual(event, ('scalar multiply', 2, 0))
            with self.assertRaisesRegex(FloatingPointError, 'overflow encountered in scalar multiply'):
                publish([event])

    def test_no_numpy_arithmetic_callback(self):
        operands = [(np.asarray(2.), np.asarray(3.)),
                    (np.asarray(2 + 4j), np.asarray(3 - 5j))]
        with patch.object(np, 'add', side_effect=AssertionError('host add')), \
             patch.object(np, 'subtract', side_effect=AssertionError('host subtract')), \
             patch.object(np, 'multiply', side_effect=AssertionError('host multiply')):
            for a, b in operands:
                for operation in ['add', 'subtract', 'multiply']:
                    result, event = _native.numeric_scalar_binary(a, b, operation)
                    self.assertIsInstance(result, np.generic)
                    self.assertEqual(event[1:], (0, 0))

    def test_invalid_declarations_do_not_modify_inputs(self):
        scalar, vector = np.asarray(1.), np.array([1., 2.])
        before = vector.tobytes()
        for left, right, operation, options in [
            (vector, vector, 'add', {}),
            (scalar, np.asarray(1, dtype='i4'), 'add', {}),
            (scalar, scalar, 'power', {}),
            (scalar, scalar, 'add', {'integer_mode': 'unknown'}),
        ]:
            with self.subTest(operation=operation, options=options), self.assertRaises(ValueError):
                _native.numeric_scalar_binary(left, right, operation, **options)
        self.assertEqual(vector.tobytes(), before)


if __name__ == '__main__':
    unittest.main()
