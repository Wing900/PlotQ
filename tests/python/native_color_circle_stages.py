from pathlib import Path
import importlib.util,json,unittest
from unittest.mock import patch
import matplotlib
import numpy as np
from matplotlib_gx.facade_color_circle import clip
ROOT=Path(__file__).resolve().parents[2]
spec=importlib.util.spec_from_file_location('oracle',ROOT/'tools/color_circle_stages_oracle.py');oracle=importlib.util.module_from_spec(spec);spec.loader.exec_module(oracle)
spec=importlib.util.spec_from_file_location('compare',ROOT/'tests/python/native_color_bivariate_diagnostics.py');compare=importlib.util.module_from_spec(spec);spec.loader.exec_module(compare)
class Circle(unittest.TestCase):
    def test_reference(self):
        for case in json.loads((ROOT/'tests/fixtures/color-circle-stages.json').read_text()):
            with self.subTest(**case['spec']):compare.same(self,oracle.run(case['spec'],clip),case['expected'])
    def test_static(self):
        if '+gx.' not in matplotlib.__version__:self.skipTest('requires static source')
        for case in json.loads((ROOT/'tests/fixtures/color-circle-stages.json').read_text()):
            with self.subTest(**case['spec']):compare.same(self,oracle.run(case['spec']),case['expected'])
    def test_static_guard(self):
        if '+gx.' not in matplotlib.__version__:self.skipTest('requires static source')
        from matplotlib.colors import BivarColormapFromImage
        cmap=BivarColormapFromImage(np.ones((3,3,4)),shape='circle')
        x=np.ma.array([-.1,.5,.9]);y=np.ma.array([.3,.5,.9])
        with patch('numpy.sqrt',side_effect=AssertionError('old sqrt')),patch('numpy.power',side_effect=AssertionError('old power')):
            cmap._clip((x,y))
if __name__=='__main__':unittest.main()
