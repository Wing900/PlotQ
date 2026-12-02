"""Independent affine inverse policy and public result-type comparisons."""
import json
from pathlib import Path
import unittest
import warnings
import numpy as np
import matplotlib
from matplotlib.colors import Normalize
from matplotlib_gx.facade_normalization_inverse import linear


class InverseDiagnostics(unittest.TestCase):
    def test_live_inputs_and_captured_bounds(self):
        cases = json.loads((Path(__file__).parents[1] / 'fixtures/color-inverse-diagnostics.json').read_text(encoding='utf-8'))
        def encoded(value):
            data = np.asarray(np.ma.getdata(value))
            return dict(type=type(value).__name__, dtype=str(data.dtype), shape=list(data.shape), values=data.tolist(), mask=np.ma.getmaskarray(value).tolist())
        for case in cases:
            if case['kind'] != 'mutation':
                continue
            mutation = case['mutation']
            with self.subTest(mutation=mutation):
                low, high = (-1e308, 1e308) if mutation == 'span' else (0, 2) if mutation == 'multiply' else (-1e308, 0)
                value = np.ma.array([.5, 1] if mutation == 'span' else [np.finfo(float).max, .5] if mutation == 'multiply' else [-1., 0.], mask=[False, True])
                norm = Normalize(low, high)
                events = []
                def callback(message, flags):
                    events.append([message, flags, np.geterr(), encoded(value)])
                    value.data[:] = [.25, .75]
                    value.mask[:] = [True, False]
                    norm.vmin, norm.vmax = 0, 1
                previous = np.geterrcall()
                np.seterrcall(callback)
                error = None
                try:
                    with np.errstate(all='call'):
                        try:
                            result = norm.inverse(value) if '+gx.' in matplotlib.__version__ else linear(norm, value)
                        except Exception as exc:
                            error = [type(exc).__name__, str(exc)]
                finally:
                    np.seterrcall(previous)
                self.assertEqual(error, case.get('error'))
                self.assertEqual(events, case['events'])
                self.assertEqual(encoded(value), case['after'])
                if 'output' in case:
                    self.assertEqual(encoded(result), case['output'])

    def test_independent_inverse_modes(self):
        cases = json.loads((Path(__file__).parents[1] / 'fixtures/color-inverse-diagnostics.json').read_text(encoding='utf-8'))
        for case in cases:
            if case['kind'] == 'mutation':
                continue
            with self.subTest(dtype=case['dtype'], kind=case['kind'], bounds=case['bounds'], policy=case['policy']):
                dtype, kind, bounds = case['dtype'], case['kind'], case['bounds']
                raw = np.finfo(dtype).max if bounds == 'ordinary' else 1 if bounds == 'add_invalid' else 0
                value = np.dtype(dtype).type(raw) if kind == 'scalar' else np.array(raw, dtype=dtype) if kind == 'zero_dimensional' else np.array([raw, 1], dtype=dtype)
                if kind == 'masked':
                    value = np.ma.array(value, mask=[False, True])
                if kind == 'masked_scalar':
                    value = np.ma.array(raw, dtype=dtype, mask=True)
                low, high = (0, 2) if bounds == 'ordinary' else (-1e308, 1e308) if bounds == 'span_overflow' else (np.inf, 0) if bounds == 'add_invalid' else (np.inf, np.inf)
                norm = Normalize(low, high)
                events = []
                def callback(message, flags):
                    events.append(['call', message, flags, np.geterr()])
                class Log:
                    def write(self, message):
                        events.append(['log', message])
                previous = np.geterrcall()
                np.seterrcall(Log() if case['policy'] == 'log' else callback)
                error = None
                try:
                    with warnings.catch_warnings(record=True) as records, np.errstate(all=case['policy']):
                        warnings.simplefilter('always')
                        try:
                            result = norm.inverse(value) if '+gx.' in matplotlib.__version__ else linear(norm, value)
                        except Exception as exc:
                            error = [type(exc).__name__, str(exc)]
                        observed = [[type(w.message).__name__, str(w.message)] for w in records]
                finally:
                    np.seterrcall(previous)
                self.assertEqual(error, case.get('error'))
                self.assertEqual(events, case['events'])
                self.assertEqual(observed, case['warnings'])
                if 'output' in case:
                    expected = case['output']
                    self.assertEqual(type(result).__name__, expected['type'])
                    self.assertEqual(str(result.dtype), expected['dtype'])
                    self.assertEqual(list(result.shape), expected['shape'])
                    np.testing.assert_array_equal(np.ma.getdata(result), expected['values'])
                    np.testing.assert_array_equal(np.ma.getmaskarray(result), expected['mask'])


if __name__ == '__main__':
    unittest.main()
