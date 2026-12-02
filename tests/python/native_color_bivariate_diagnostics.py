"""Compare native bivariate staged operations to pinned official fixtures."""
from pathlib import Path
import importlib.util
import json
import unittest
import numpy as np
import matplotlib
from matplotlib_gx.facade_color_bivariate import call

ROOT=Path(__file__).resolve().parents[2]
spec=importlib.util.spec_from_file_location('oracle', ROOT/'tools/color_bivariate_diagnostics_oracle.py')
oracle=importlib.util.module_from_spec(spec)
spec.loader.exec_module(oracle)


def same(test, actual, expected):
    if isinstance(expected, dict):
        test.assertEqual(actual.keys(), expected.keys())
        for key in expected: same(test, actual[key], expected[key])
    elif isinstance(expected, list):
        test.assertEqual(len(actual),len(expected))
        for a,b in zip(actual,expected):same(test,a,b)
    elif isinstance(expected,float):
        np.testing.assert_equal(actual,expected)
    else:test.assertEqual(actual,expected)


class BivariateDiagnostics(unittest.TestCase):
    def test_reference(self):
        cases=json.loads((ROOT/'tests/fixtures/color-bivariate-diagnostics.json').read_text())
        for case in cases:
            with self.subTest(**case['spec']):
                same(self,oracle.run(case['spec'],call),case['expected'])
    def test_static(self):
        if '+gx.' not in matplotlib.__version__:
            self.skipTest('requires static source')
        cases=json.loads((ROOT/'tests/fixtures/color-bivariate-diagnostics.json').read_text())
        for case in cases:
            with self.subTest(**case['spec']):
                same(self,oracle.run(case['spec']),case['expected'])

if __name__=='__main__':unittest.main()
