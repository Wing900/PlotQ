"""Fixed-source facade checks against independently captured upstream results."""
import json
from pathlib import Path
import unittest
from unittest.mock import patch
import numpy as np
import matplotlib
from matplotlib import colors
from matplotlib.colorizer import Colorizer


class StaticColorFacade(unittest.TestCase):
    def test_frozen_oracle(self):
        self.assertIn('+gx.', matplotlib.__version__)
        cases = json.loads((Path(__file__).parents[1] / 'fixtures/color-facade.json').read_text())['cases']
        for case in cases:
            with self.subTest(kind=case['kind'], dtype=case['dtype'], case=case.get('name')):
                x = np.array(case['input'], dtype=case['dtype'])
                if case['kind'] == 'norm' or case['masked']:
                    x = np.ma.array(x, mask=case['mask'])
                if case['kind'] == 'norm':
                    norm = getattr(colors, case['name'])(*case['args'])
                    y = norm.inverse(x) if case['inverse'] else norm(x, case['clip'])
                else:
                    y = Colorizer._pass_image_data(x, .7, case['bytes'], case['norm'])
                    self.assertEqual(y is x, case['identity'])
                    np.testing.assert_array_equal(np.ma.getdata(x), np.array(case['source'], dtype=case['dtype']))
                    np.testing.assert_array_equal(np.ma.getmaskarray(x), case['source_mask'])
                self.assertEqual(str(np.asarray(y).dtype), case['result_dtype'])
                np.testing.assert_array_equal(np.ma.getmaskarray(y), case['result_mask'])
                mask = ~np.array(case['result_mask'])
                np.testing.assert_allclose(np.ma.getdata(y)[mask], np.array(case['result'])[mask], rtol=2e-3 if case['result_dtype']=='float16' else 2e-6, atol=1e-12)

    def test_numerical_body_guards(self):
        def forbidden(*args, **kwargs):
            raise AssertionError('removed upstream numeric body reached')
        with patch.object(colors, '_create_lookup_table', forbidden), patch.object(np, 'interp', forbidden), patch.object(np, 'clip', forbidden):
            cmap = colors.LinearSegmentedColormap.from_list('probe', ['red', 'blue'], N=17)
            cmap(np.array([0., .5, 1.]))
            cmap.set_gamma(.7)
            norm = colors.TwoSlopeNorm(0, -1, 2)
            norm(np.array([-.5, 0., 1.]))
            colors.Normalize(-1, 2)(np.array([-.5, 0., 1.]), clip=True)
            Colorizer(norm=colors.PowerNorm(.7, -1, 2), cmap=cmap).to_rgba(np.array([-.5, 0., 1.]))


if __name__ == '__main__':
    unittest.main()
