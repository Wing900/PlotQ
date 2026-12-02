"""Fixed normalization operation-policy evidence, expanded with each native stage."""
import json
from pathlib import Path
import unittest
import warnings
import numpy as np
import matplotlib
from matplotlib.colors import Normalize, PowerNorm
from matplotlib_gx.facade_normalization import linear, power, power_inverse
from matplotlib_gx.facade_normalization_inverse import linear as linear_inverse


class NormDiagnostics(unittest.TestCase):
    def test_raw_python_scalar_gammas(self):
        cases = json.loads((Path(__file__).parents[1] / 'fixtures/color-power-scalar-diagnostics.json').read_text(encoding='utf-8'))
        for case in cases:
            with self.subTest(dtype=case['dtype'], gamma=str(case['gamma'])[:32], inverse=case['inverse'], policy=case['policy']):
                data = np.array([-.25, .25, .5, 1, 2], dtype=case['dtype'])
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
                            norm = PowerNorm(case['gamma'], 0, 1)
                            if '+gx.' in matplotlib.__version__:
                                output = norm.inverse(data) if case['inverse'] else norm(data)
                            else:
                                output = (power_inverse if case['inverse'] else power)(norm, data)
                        except Exception as exc:
                            error = [type(exc).__name__, str(exc)]
                        observed = [[type(w.message).__name__, str(w.message)] for w in records]
                finally:
                    np.seterrcall(previous)
                self.assertEqual(error, case.get('error'))
                self.assertEqual(observed, case['warnings'])
                self.assertEqual(events, case['events'])
                if 'output' in case:
                    self.assertEqual(str(output.dtype), case['output']['dtype'])
                    np.testing.assert_array_equal(output.data, case['output']['values'])
                    np.testing.assert_array_equal(output.mask, case['output']['mask'])

    def test_power_selection_and_cast_callbacks(self):
        cases = json.loads((Path(__file__).parents[1] / 'fixtures/color-norm-diagnostics.json').read_text(encoding='utf-8'))
        def encoded(value):
            data = np.asarray(np.ma.getdata(value))
            return dict(dtype=str(data.dtype), shape=list(data.shape), values=data.tolist(), mask=np.ma.getmaskarray(value).tolist())
        for case in cases:
            if case['scenario'] != 'power_callback':
                continue
            with self.subTest(mutation=case['mutation']):
                class Captured(PowerNorm):
                    def process_value(self, value):
                        result, scalar = super().process_value(value)
                        if result.shape == (2,):
                            self.prepared = result
                        return result, scalar
                mutation = case['mutation']
                gamma = 10 if mutation == 'selection' else 10**20 if mutation == 'weak_cast' else np.float64(0) if mutation == 'reciprocal' else np.float64(10)
                norm = Captured(gamma, 0, 1)
                events = []
                def callback(message, flags):
                    events.append([message, flags, encoded(norm.prepared)])
                    norm.prepared.data[:] = [-1, .1]
                previous = np.geterrcall()
                np.seterrcall(callback)
                error = None
                try:
                    with np.errstate(all='call'):
                        try:
                            data = np.array([1000, 2], dtype=np.float16)
                            if mutation == 'reciprocal':
                                output = norm.inverse(data) if '+gx.' in matplotlib.__version__ else power_inverse(norm, data)
                            else:
                                output = norm(data) if '+gx.' in matplotlib.__version__ else power(norm, data)
                        except Exception as exc:
                            error = [type(exc).__name__, str(exc)]
                finally:
                    np.seterrcall(previous)
                self.assertEqual(error, case.get('error'))
                self.assertEqual(events, case['events'])
                self.assertEqual(encoded(norm.prepared), case['prepared'])
                if 'output' in case:
                    self.assertEqual(encoded(output), case['output'])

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
            if case['scenario'] not in ('linear_span', 'linear_invalid', 'linear_clip', 'linear_inverse', 'power_span', 'power_underflow', 'power_inverse', 'power_zero', 'power_clip'):
                continue
            with self.subTest(dtype=case['dtype'], scenario=case['scenario'], policy=case['policy']):
                source = case['input']
                data = np.ma.array(source['values'], dtype=source['dtype'], mask=source['mask'])
                maximum = float(np.finfo(case['dtype']).max)
                norm = Normalize(-maximum, maximum) if case['scenario'] == 'linear_span' else Normalize(-np.inf, np.inf)
                if case['scenario'] == 'linear_clip':
                    norm = Normalize(.1, .7, clip=case['clip'])
                if case['scenario'] == 'linear_inverse':
                    norm = Normalize(0, 2)
                if case['scenario'] == 'power_span':
                    norm = PowerNorm(.5, -maximum, maximum)
                if case['scenario'] == 'power_underflow':
                    norm = PowerNorm(100, 0, 1)
                if case['scenario'] == 'power_inverse':
                    norm = PowerNorm(.1, 0, 2)
                if case['scenario'] == 'power_clip':
                    norm = PowerNorm(.5, .1, .7, clip=case['clip'])
                if case['scenario'] == 'power_zero':
                    kind = case['gamma_kind']
                    gamma = 0 if kind == 'python_int' else 0. if kind == 'python_float' else np.float16(0) if kind == 'numpy16' else np.float64(0) if kind == 'numpy64' else np.array(0.)
                    norm = PowerNorm(gamma, 0, 1)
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
                            if case['scenario'] == 'linear_inverse':
                                output = norm.inverse(data) if '+gx.' in matplotlib.__version__ else linear_inverse(norm, data)
                            elif case['scenario'] in ('power_inverse', 'power_zero'):
                                output = norm.inverse(data) if '+gx.' in matplotlib.__version__ else power_inverse(norm, data)
                            else:
                                output = norm(data) if '+gx.' in matplotlib.__version__ else (power if isinstance(norm, PowerNorm) else linear)(norm, data)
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
