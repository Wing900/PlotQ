"""Native domain reduction and real Line2D invalidation/old-scan guards."""
import unittest
from unittest.mock import patch
import warnings
import numpy as np
from matplotlib.figure import Figure
from matplotlib_gx import _native
from matplotlib_gx.frontend import scales
from matplotlib_gx.frontend.errors import UnsupportedProfileError


class LogDomain(unittest.TestCase):
    def test_reference_storage_matrix(self):
        count = 0
        bits = np.array([0, 1, 0x0010000000000000, 0x3ff0000000000000,
                         0x7fefffffffffffff, 0x7ff0000000000000,
                         0x7ff0000000000001, 0x7ff8000000000001,
                         0x8000000000000000, 0x8000000000000001,
                         0xfff0000000000001], dtype=np.uint64)
        rng = np.random.default_rng(410)
        bits = np.concatenate([bits, rng.integers(0, 2**64, size=1000, dtype=np.uint64)])
        arrays = [bits.view(np.float64), bits.view(np.float64)[::-2]]
        arrays.extend(bits[i:i+1].view(np.float64) for i in range(len(bits)))
        for dtype in ['float16', 'float32', 'float64', '>f8', 'int8', 'int64', 'uint64', 'bool']:
            arrays.extend(np.asarray(values, dtype=dtype) for values in [[], [1], [0], [1, 2, 0]])
        unaligned = np.ndarray((3,), dtype=np.float64, buffer=bytearray(25), offset=1)
        unaligned[:] = [1., 2., 3.]
        arrays.append(unaligned)
        for array in arrays:
            with warnings.catch_warnings(record=True) as caught, np.errstate(all='raise'):
                warnings.simplefilter('always')
                expected = bool(np.all(np.isfinite(array) & (array > 0)))
                self.assertEqual(_native.numeric_all_positive_finite(array), expected)
                self.assertEqual(len(caught), 0)
            count += 1
        print(dict(storage_cases=count))

    def test_line_cache_and_no_python_reduction(self):
        figure = Figure(); ax = figure.add_subplot()
        line, = ax.loglog([1., 2., 4.], [1., 4., 8.])
        line.get_path()  # Input preparation precedes the guarded validator.
        with patch.object(np, 'isfinite', side_effect=AssertionError('old domain scan')):
            scales.validate_line(line)
            first = scales._validated[line]
            scales.validate_line(line)
            self.assertIs(scales._validated[line], first)
        line.set_ydata([1., -1., 8.]); line.get_path()
        with patch.object(np, 'isfinite', side_effect=AssertionError('old domain scan')):
            with self.assertRaisesRegex(UnsupportedProfileError, 'positive finite'):
                scales.validate_line(line)
            self.assertIs(scales._validated[line], first)
        line.set_ydata([1., 2., 8.]); line.get_path()
        scales.validate_line(line)
        self.assertIsNot(scales._validated[line], first)


if __name__ == '__main__': unittest.main()
