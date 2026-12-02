from pathlib import Path
import importlib.util,json,unittest
import numpy as np
from matplotlib_gx import _native
from matplotlib_gx.frontend.numeric_diagnostics import publish
ROOT=Path(__file__).resolve().parents[2]
spec=importlib.util.spec_from_file_location('oracle',ROOT/'tools/color_scalar_difference_oracle.py');oracle=importlib.util.module_from_spec(spec);spec.loader.exec_module(oracle)
spec=importlib.util.spec_from_file_location('compare',ROOT/'tests/python/native_color_bivariate_diagnostics.py');compare=importlib.util.module_from_spec(spec);spec.loader.exec_module(compare)
owner=_native.ColorTable.affine_values(np.ones(1))
def native(high,low,scalar):
    output,event=owner.difference(high,low,scalar)
    publish([event])
    return output
class ScalarDifference(unittest.TestCase):
    def test_reference(self):
        for case in json.loads((ROOT/'tests/fixtures/color-scalar-difference.json').read_text()):
            with self.subTest(**case['spec']):compare.same(self,oracle.run(case['spec'],native),case['expected'])
if __name__=='__main__':unittest.main()
