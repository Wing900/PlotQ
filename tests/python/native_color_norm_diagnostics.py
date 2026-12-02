"""Fixed normalization operation-policy evidence, expanded with each native stage."""
import json
from pathlib import Path
import unittest
import warnings
import numpy as np
import matplotlib
from matplotlib.colors import Normalize
from matplotlib_gx.facade_normalization import linear


class NormDiagnostics(unittest.TestCase):
    def test_callback_and_raise_writeback(self):
        cases = json.loads((Path(__file__).parents[1] / 'fixtures/color-norm-diagnostics.json').read_text(encoding='utf-8'))
        def encoded(value):
            data = np.asarray(np.ma.getdata(value))
            return dict(dtype=str(data.dtype), shape=list(data.shape), values=data.tolist(), mask=np.ma.getmaskarray(value).tolist())
        for case in cases:
            if case['scenario'] not in ('linear_callback', 'linear_clip_callback'):
                continue
            with self.subTest(policy=case['policy']):
                class Captured(Normalize):
                    def process_value(self, value):
                        result, scalar = super().process_value(value)
                        if result.shape == (2,):
                            self.prepared = result
                        return result, scalar
                clipped = case['scenario'] == 'linear_clip_callback'
                norm = Captured(0, 1e10, clip=True) if clipped else Captured(-1e308, 1e308)
                data = np.ma.array([2, 3], dtype=np.float16, mask=[True, False]) if clipped else [1e308, .5]
                events = []
                def callback(message, flags):
                    events.append([message, flags, encoded(norm.prepared)])
                    if clipped:
                        norm.prepared.data[:] = [.25, .5]
                        norm.prepared.mask[:] = [False, True]
                    else:
                        norm.prepared.data[:] = [.5, .25]
                        norm.vmin, norm.vmax = 0, 1
                previous = np.geterrcall()
                np.seterrcall(callback)
                error = None
                try:
                    with np.errstate(all=case['policy']):
                        try:
                            output = norm(data) if '+gx.' in matplotlib.__version__ else linear(norm, data)
                        except Exception as exc:
                            error = [type(exc).__name__, str(exc)]
                finally:
                    np.seterrcall(previous)
                self.assertEqual(error, case.get('error'))
                self.assertEqual(events, case['events'])
                self.assertEqual(encoded(norm.prepared), case['prepared'])
                if 'output' in case:
                    self.assertEqual(encoded(output), case['output'])

    def test_linear_forward_policy(self):
        cases = json.loads((Path(__file__).parents[1] / 'fixtures/color-norm-diagnostics.json').read_text(encoding='utf-8'))
        for case in cases:
            if case['scenario'] not in ('linear_span', 'linear_invalid', 'linear_clip'):
                continue
            with self.subTest(dtype=case['dtype'], scenario=case['scenario'], policy=case['policy']):
                source = case['input']
                data = np.ma.array(source['values'], dtype=source['dtype'], mask=source['mask'])
                maximum = float(np.finfo(case['dtype']).max)
                norm = Normalize(-maximum, maximum) if case['scenario'] == 'linear_span' else Normalize(-np.inf, np.inf)
                if case['scenario'] == 'linear_clip':
                    norm = Normalize(.1, .7, clip=case['clip'])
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
                            output = norm(data) if '+gx.' in matplotlib.__version__ else linear(norm, data)
                        except Exception as exc:
                            error = [type(exc).__name__, str(exc)]
                        observed = [[type(w.message).__name__, str(w.message)] for w in records]
                finally:
                    np.seterrcall(previous)
                self.assertEqual(error, case.get('error'))
                self.assertEqual(observed, case['warnings'])
                self.assertEqual(events, case['events'])
                if 'output' in case:
                    expected = case['output']
                    self.assertEqual(str(output.dtype), expected['dtype'])
                    np.testing.assert_array_equal(output.data, expected['values'])
                    np.testing.assert_array_equal(output.mask, expected['mask'])


if __name__ == '__main__':
    unittest.main()
