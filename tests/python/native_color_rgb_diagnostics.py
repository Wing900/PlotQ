"""Independent image-color dtype, error-policy and callback-stage checks."""
import json
from pathlib import Path
import unittest
import warnings
import numpy as np
import matplotlib
from matplotlib.colorizer import Colorizer
from matplotlib_gx.facade_rgb import image_rgba


def call(*args, **kwargs):
    return (Colorizer._pass_image_data if '+gx.' in matplotlib.__version__ else image_rgba)(*args, **kwargs)


class RgbDiagnostics(unittest.TestCase):
    def assert_encoded(self, actual, expected):
        data = np.asarray(np.ma.getdata(actual))
        self.assertEqual(str(data.dtype), expected['dtype'])
        self.assertEqual(list(data.shape), expected['shape'])
        self.assertEqual(isinstance(actual, np.ma.MaskedArray), expected['masked'])
        np.testing.assert_array_equal(data, expected['values'])
        np.testing.assert_array_equal(np.ma.getmaskarray(actual), expected['mask'])

    def test_independent_oracle(self):
        cases = json.loads((Path(__file__).parents[1] / 'fixtures/color-rgb-diagnostics.json').read_text(encoding='utf-8'))
        for case in cases:
            if case['kind'] in ('mutation', 'metadata'):
                continue
            with self.subTest(case={k:v for k,v in case.items() if k in ('kind','dtype','channels','masked','policy','alpha_kind','value')}):
                events = []
                def callback(message, flags):
                    events.append(['call', message, flags, np.geterr()])
                class Log:
                    def write(self, message):
                        events.append(['log', message])
                kwargs = dict(bytes=True)
                policy = case.get('policy', 'warn')
                if case['kind'] == 'floating':
                    source = case['input']
                    data = np.array(source['values'], dtype=source['dtype'])
                    if source['masked']:
                        data = np.ma.array(data, mask=source['mask'])
                    kwargs['norm'] = False
                else:
                    data = np.ones((1, 1, 3), dtype=np.uint8)
                    kind, value = case['alpha_kind'], case['value']
                    kwargs['alpha'] = value if kind == 'python' else np.float16(value) if kind == 'numpy16' else np.float64(value) if kind == 'numpy64' else np.array(value) if kind == 'array' else [value]
                    if kind.startswith('masked'):
                        kwargs['alpha'] = np.ma.array(float(value), mask=True) if kind == 'masked0' else np.ma.array([float(value)], mask=[True]) if kind == 'masked1' else np.ma.masked
                    elif kind in ('int16', 'uint8', 'array_int16'):
                        kwargs['alpha'] = np.int16(value) if kind == 'int16' else np.uint8(value) if kind == 'uint8' else np.array(value, dtype=np.int16)
                previous = np.geterrcall()
                np.seterrcall(Log() if policy == 'log' else callback)
                error = None
                try:
                    with warnings.catch_warnings(record=True) as records, np.errstate(all=policy):
                        warnings.simplefilter('always')
                        try:
                            output = call(data, **kwargs)
                        except Exception as exc:
                            error = [type(exc).__name__, str(exc)]
                        observed = [[type(w.message).__name__, str(w.message)] for w in records]
                finally:
                    np.seterrcall(previous)
                self.assertEqual(error, case.get('error'))
                self.assertEqual(observed, case['warnings'])
                self.assertEqual(events, case.get('events', []))
                if 'output' in case:
                    self.assert_encoded(output, case['output'])
                if 'after' in case:
                    self.assert_encoded(data, case['after'])

    def test_rgba_ignores_alpha_and_retains_identity(self):
        class Poison:
            def __array__(self, *args, **kwargs):
                raise AssertionError('RGBA must ignore alpha')
            def __mul__(self, other):
                raise AssertionError('RGBA must ignore alpha')
        for dtype, byte in [('float32', False), ('uint8', True)]:
            value = np.ones((1, 1, 4), dtype=dtype)
            self.assertIs(call(value, alpha=Poison(), bytes=byte), value)

    def test_callback_source_stages(self):
        cases = json.loads((Path(__file__).parents[1] / 'fixtures/color-rgb-diagnostics.json').read_text(encoding='utf-8'))
        for case in cases:
            if case['kind'] != 'mutation':
                continue
            mutation = case['mutation']
            with self.subTest(mutation=mutation):
                data = np.full((1,2,3), .2, dtype=np.float16) if mutation == 'float_alpha' else np.ones((1,2,3), dtype=np.uint8) if mutation == 'byte_alpha' else np.ma.array([[[np.finfo(float).max,.2,.3,1],[.1,.2,.3,1]]], mask=[[[False,False,False,False],[True,False,False,False]]])
                if mutation == 'masked_private':
                    data.data[0,1,1] = np.nan
                events = []
                def callback(message, flags):
                    events.append([message, flags, np.geterr()])
                    if mutation == 'float_alpha':
                        data[0,0,0] = np.nan
                        data[0,1,:] = .7
                    elif mutation == 'byte_alpha':
                        data.fill(7 if message == 'overflow' else 9)
                    else:
                        data.data.fill(.25)
                        data.mask[:] = False
                        data.mask[0,0,1] = True
                previous = np.geterrcall()
                np.seterrcall(callback)
                error = None
                try:
                    with np.errstate(all='call'):
                        try:
                            output = call(data, alpha=np.float64(1e308) if mutation in ('float_alpha','byte_alpha') else None, bytes=mutation != 'float_alpha', norm=False)
                        except Exception as exc:
                            error = [type(exc).__name__, str(exc)]
                finally:
                    np.seterrcall(previous)
                self.assertEqual(error, case.get('error'))
                self.assertEqual(events, case['events'])
                if 'output' in case:
                    self.assert_encoded(output, case['output'])
                self.assert_encoded(data, case['after'])

    def test_mask_storage_byte_order_identity(self):
        cases = json.loads((Path(__file__).parents[1] / 'fixtures/color-rgb-diagnostics.json').read_text(encoding='utf-8'))
        for case in cases:
            if case['kind'] != 'metadata':
                continue
            with self.subTest(dtype=case['dtype'], byte=case['byte'], mask=case['maskkind']):
                data = np.ma.array(np.ones((1,1,4), dtype=case['dtype']), mask=np.ma.nomask if case['maskkind'] == 'nomask' else np.full((1,1,4), case['maskkind'] == 'true'))
                output = call(data, bytes=case['byte'])
                self.assert_encoded(output, case['output'])
                self.assert_encoded(data, case['after'])
                self.assertEqual(output is data, case['identity'])
                self.assertEqual(output.mask is np.ma.nomask, case['nomask'])


if __name__ == '__main__':
    unittest.main()
