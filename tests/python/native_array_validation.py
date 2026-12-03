"""Shared validation parity, masked reduction policy and adapter scan guards."""
import ast
from pathlib import Path
import subprocess
import unittest
from unittest.mock import patch
import warnings
import numpy as np
from matplotlib_gx.frontend.array_validation import all_values
from matplotlib_gx.frontend.artists import paths

ROOT = Path(__file__).resolve().parents[2]


def reference(values, rule):
    if rule == 'finite': return bool(np.isfinite(values).all())
    if rule == 'positive': return bool(np.all(np.isfinite(values) & (values > 0)))
    if rule == 'nonnegative': return bool(np.all(np.isfinite(values) & (values >= 0)))
    if rule == 'not_negative': return not bool(np.any(values < 0))
    if rule == 'unit': return bool(np.isfinite(values).all()) and not bool(np.any((values < 0) | (values > 1)))
    if rule == 'zero': return not bool(np.any(values != 0))
    if rule == 'truth': return bool(np.all(values))
    raise AssertionError(rule)


def outcome(function):
    with warnings.catch_warnings(record=True) as caught, np.errstate(all='raise'):
        warnings.simplefilter('always')
        try: value = ('ok', function())
        except Exception as error: value = (type(error).__name__, str(error))
        return value, [(type(item.message).__name__, str(item.message)) for item in caught]


class ArrayValidation(unittest.TestCase):
    def test_independent_reductions(self):
        inputs = []
        for dtype in ['bool', 'int8', 'uint8', 'int64', 'uint64', 'float16', 'float32', 'float64', '>f8']:
            for values in [[], [0], [1], [0, 1, 2], [1, 2, 3]]:
                array = np.asarray(values, dtype=dtype)
                inputs.extend([array, array[::-1], np.repeat(array, 2)[::2],
                    np.ma.array(array, mask=True), np.ma.array(array, mask=False),
                    np.ma.array(array, mask=np.arange(len(array)) % 2 == 0)])
        special = np.array([0, 1, 0x3ff0000000000000, 0x7fefffffffffffff,
            0x7ff0000000000000, 0x7ff0000000000001, 0x7ff8000000000001,
            0x8000000000000000, 0x8000000000000001, 0xbff0000000000000,
            0xfff0000000000000, 0xfff0000000000001], dtype=np.uint64).view(np.float64)
        inputs.extend([special, special[::-1]])
        inputs.extend(special[i:i+1] for i in range(len(special)))
        inputs.append(np.ma.array([], mask=np.ma.nomask))
        for integer, floating, bits in [('uint16', 'float16', 0x7c01),
                                       ('uint32', 'float32', 0x7f800001)]:
            value = np.array([bits], dtype=integer).view(floating)
            inputs.extend([value, np.ma.array(value, mask=True), np.ma.array(value, mask=False)])
        unaligned = np.ndarray((3,), dtype=np.float64, buffer=bytearray(25), offset=1)
        unaligned[:] = [1, 0, -1]; inputs.append(unaligned)
        count = 0
        for values in inputs:
            for rule in ['finite', 'positive', 'nonnegative', 'not_negative', 'unit', 'zero', 'truth']:
                self.assertEqual(outcome(lambda: all_values(values, rule)),
                                 outcome(lambda: reference(values, rule)), (values, rule))
                count += 1
        print(dict(reduction_cases=count))

    def test_truth_diagnostic_callback(self):
        values = np.array([0x7ff0000000000001, 0], dtype=np.uint64).view(np.float64)
        def run(function):
            events = []
            with np.errstate(invalid='call', call=lambda message, flags: events.append((message, flags))):
                result = function()
            return result, events
        self.assertEqual(run(lambda: all_values(values, 'truth')), run(lambda: reference(values, 'truth')))

    def test_frozen_rgba_and_old_scan_guard(self):
        source = subprocess.check_output(['git', 'show', '671d5c8:python/matplotlib_gx/frontend/artists/paths.py'], cwd=ROOT)
        body = [node for node in ast.parse(source).body if isinstance(node, ast.FunctionDef)
                and node.name in ('_rgba', '_fail')]
        scope = dict(np=np, UnsupportedProfileError=paths.UnsupportedProfileError)
        exec(compile(ast.Module(body=body, type_ignores=[]), 'frozen-rgba', 'exec'), scope)
        values = [[], [1, 2, 3], [0, 0, 0, 1], [-0., 1., .5, 1.], [-1, 0, 0, 1],
                  [np.nan, 0, 0, 1], [np.inf, 0, 0, 1], ['red'], [[0, 0, 0, 1]]]
        for value in values:
            self.assertEqual(outcome(lambda: paths._rgba(value)), outcome(lambda: scope['_rgba'](value)))
        with patch.object(np, 'isfinite', side_effect=AssertionError('old finite scan')):
            self.assertEqual(paths._rgba([0., .5, 1., 1.]), (0., .5, 1., 1.))
            adapter = paths._PathsAdapter(None, None, None)
            self.assertEqual(adapter._sync_geometry([], (1., 1.), [], [], []), [])
            for widths in [np.ma.array([7.], mask=True), np.ma.array([-1., 1.], mask=[True, False])]:
                with self.assertRaisesRegex(paths.UnsupportedProfileError, 'invalid widths'):
                    adapter._sync_geometry([], (1., 1.), [], [], widths)


if __name__ == '__main__': unittest.main()
