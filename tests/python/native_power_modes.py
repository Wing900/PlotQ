"""Scalar-exponent fast loops, with the old numpy.power numerical path poisoned."""
from pathlib import Path
import json
import unittest
from unittest.mock import patch
import numpy as np
import matplotlib
from matplotlib.colors import PowerNorm
from matplotlib_gx.facade_normalization import power, power_inverse


class PowerModes(unittest.TestCase):
    def test_independent_source_modes(self):
        cases = json.loads((Path(__file__).parents[1] / 'fixtures/color-power-modes.json').read_text(encoding='utf-8'))
        for case in cases:
            with self.subTest(dtype=case['dtype'], gamma=case['gamma'], array=case['array'], inverse=case['inverse']):
                data = np.array(case['values'], dtype=case['dtype'])
                gamma = np.array([case['gamma']], dtype=case['dtype']) if case['array'] else case['gamma']
                norm = PowerNorm(gamma, 0, 1)
                events = []
                previous = np.geterrcall()
                np.seterrcall(lambda message, flags: events.append([message, flags]))
                error = None
                try:
                    with np.errstate(all='call'), patch.object(np, 'power', side_effect=AssertionError('old power numerical path')):
                        try:
                            if '+gx.' in matplotlib.__version__:
                                output = norm.inverse(data) if case['inverse'] else norm(data)
                            else:
                                output = (power_inverse if case['inverse'] else power)(norm, data)
                        except Exception as exc:
                            error = [type(exc).__name__, str(exc)]
                finally:
                    np.seterrcall(previous)
                self.assertEqual(error, case.get('error'))
                self.assertEqual(events, case['events'])
                if 'output' in case:
                    self.assertEqual(str(output.dtype), case['output']['dtype'])
                    np.testing.assert_array_equal(output.data, case['output']['values'])
                    np.testing.assert_array_equal(output.mask, case['output']['mask'])


if __name__ == '__main__':
    unittest.main()
