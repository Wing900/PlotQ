from pathlib import Path
import importlib.util,json,unittest,matplotlib
from matplotlib_gx.facade_color import initialize
ROOT=Path(__file__).resolve().parents[2]
spec=importlib.util.spec_from_file_location('oracle',ROOT/'tools/color_lut_stages_oracle.py');oracle=importlib.util.module_from_spec(spec);spec.loader.exec_module(oracle)
spec=importlib.util.spec_from_file_location('compare',ROOT/'tests/python/native_color_bivariate_diagnostics.py');compare=importlib.util.module_from_spec(spec);spec.loader.exec_module(compare)
class LutStages(unittest.TestCase):
    def test_old_numeric_entrypoints_are_unused(self):
        import numpy as np
        from contextlib import ExitStack
        from unittest.mock import patch
        from matplotlib.colors import LinearSegmentedColormap
        from matplotlib_gx.facade_color_lut import create_lookup_table
        for dtype in ('float16','float32','float64','complex64','complex128'):
            data=np.array([[0,0,0],[.25,.1,.8],[1,1,1]],dtype=dtype)
            cmap=LinearSegmentedColormap('guard',dict(red=data,green=data,blue=data),N=5)
            with ExitStack() as stack:
                for name in ('linspace','power','diff','searchsorted','clip','concatenate'):
                    stack.enter_context(patch.object(np,name,side_effect=AssertionError('old '+name)))
                result=create_lookup_table(5,data)
                self.assertEqual(result.shape,(5,))
                initialize(cmap,'segmented')
                self.assertTrue(cmap._isinit)
    def test_reference(self):
        for case in json.loads((ROOT/'tests/fixtures/color-lut-stages.json').read_text()):
            with self.subTest(**case['spec']):compare.same(self,oracle.run(case['spec'],lambda cm:initialize(cm,'segmented')),case['expected'])
    def test_static(self):
        if '+gx.' not in matplotlib.__version__:self.skipTest('requires static source')
        for case in json.loads((ROOT/'tests/fixtures/color-lut-stages.json').read_text()):
            with self.subTest(**case['spec']):compare.same(self,oracle.run(case['spec']),case['expected'])
if __name__=='__main__':unittest.main()
