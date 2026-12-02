from pathlib import Path
import importlib.util,json,unittest,matplotlib
from matplotlib_gx.facade_color_circle import clip
from matplotlib_gx.facade_normalization import linear
ROOT=Path(__file__).resolve().parents[2]
spec=importlib.util.spec_from_file_location('oracle',ROOT/'tools/color_unaligned_writes_oracle.py');oracle=importlib.util.module_from_spec(spec);spec.loader.exec_module(oracle)
spec=importlib.util.spec_from_file_location('compare',ROOT/'tests/python/native_color_bivariate_diagnostics.py');compare=importlib.util.module_from_spec(spec);spec.loader.exec_module(compare)
class Unaligned(unittest.TestCase):
    def test_reference(self):
        for case in json.loads((ROOT/'tests/fixtures/color-unaligned-writes.json').read_text()):
            with self.subTest(**case['spec']):compare.same(self,oracle.run(case['spec'],clip,linear),case['expected'])
    def test_static(self):
        if '+gx.' not in matplotlib.__version__:self.skipTest('requires static source')
        for case in json.loads((ROOT/'tests/fixtures/color-unaligned-writes.json').read_text()):
            with self.subTest(**case['spec']):compare.same(self,oracle.run(case['spec']),case['expected'])
if __name__=='__main__':unittest.main()
