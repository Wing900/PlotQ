"""Static generated ScaleNorm cutover against independent source-oracle fixtures."""
import functools
import json
from pathlib import Path
import sys
import unittest
from unittest.mock import patch
import numpy as np
import matplotlib
from matplotlib import colors, scale
sys.path.insert(0, str(Path(__file__).resolve().parents[2]/'tools'))
from color_scale_oracle import make


class StaticScaleColor(unittest.TestCase):
    def test_fixed_oracle(self):
        self.assertIn('+gx.', matplotlib.__version__)
        fixture = json.loads((Path(__file__).parents[1]/'fixtures/color-scale-facade.json').read_text())
        for case in fixture['cases']:
            with self.subTest(spec=case['spec'],dtype=case['dtype'],inverse=case['inverse'],clip=case['clip']):
                value = np.ma.array(case['values'],dtype=case['dtype'],mask=case['mask'])
                norm = make(case['spec'])
                result = norm.inverse(value) if case['inverse'] else norm(value,case['clip'])
                self.assertEqual(str(np.asarray(result).dtype),case['output_dtype'])
                np.testing.assert_array_equal(np.ma.getmaskarray(result),case['output_mask'])
                valid = ~np.array(case['output_mask'], dtype=bool)
                np.testing.assert_allclose(np.asarray(result)[valid],np.array(case['output'])[valid],rtol=2e-3 if case['dtype']=='float16' else 2e-6,atol=1e-12)

    def test_custom_base_callback_order(self):
        seen = []
        class Base(colors.Normalize):
            def autoscale_None(self, value):
                seen.append(np.asarray(value).tolist())
                super().autoscale_None(value)
        cls = colors.make_norm_from_scale(functools.partial(scale.FuncScale, functions=(np.log, np.exp)), Base)
        norm = cls()
        with np.errstate(all='ignore'):
            norm.autoscale_None(np.array([-1., 0., 1., 2.]))
        self.assertEqual(seen, [[1., 2.]])
        self.assertEqual((norm.vmin, norm.vmax), (1., 2.))
        class MutatingBase(colors.Normalize):
            def process_value(self, value):
                self.vmax = 100.
                return colors.Normalize.process_value(value)
        cls = colors.make_norm_from_scale(functools.partial(scale.FuncScale, functions=(lambda x: x * 2, lambda x: x / 2)), MutatingBase)
        norm = cls(1., 3.)
        self.assertEqual(norm.inverse(.5), 2.)
        self.assertEqual(norm.vmax, 100.)

    def test_old_numeric_guards(self):
        def forbidden(*args,**kwargs):raise AssertionError('old ScaleNorm numerical body reached')
        with patch.object(scale.LogTransform,'transform_non_affine',forbidden), patch.object(scale.InvertedLogTransform,'transform_non_affine',forbidden), patch.object(np,'extract',forbidden), patch.object(np,'clip',forbidden):
            for spec in [dict(kind='log'),dict(kind='functionlog'),dict(kind='function')]:
                norm = make(spec)
                norm.vmin = norm.vmax = None
                result = norm(np.array([.2,.5,2.]),clip=True)
                norm.inverse(result)


if __name__ == '__main__':unittest.main()
