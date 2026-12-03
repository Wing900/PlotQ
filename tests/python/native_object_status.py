from pathlib import Path
import importlib.util,json,unittest
import numpy as np
from matplotlib_gx import _native
from matplotlib_gx.frontend.numeric_diagnostics import publish
ROOT=Path(__file__).resolve().parents[2]
spec=importlib.util.spec_from_file_location('oracle',ROOT/'tools/object_status_oracle.py');oracle=importlib.util.module_from_spec(spec);spec.loader.exec_module(oracle)
def subtract(left,right):
    policy=np.geterr()
    left=_native.ColorTable.lut_values(left);right=_native.ColorTable.lut_values(right)
    result=left.binary(right,'subtract')
    publish([result.event()],policy=policy)
    return result
class ObjectStatus(unittest.TestCase):
    def test_source_lifetime(self):
        failures=[]
        for case in json.loads((ROOT/'tests/fixtures/object-status.json').read_text()):
            actual=oracle.run(case['spec'],subtract)
            if actual!=case['expected']:failures.append((case['spec'],actual,case['expected']))
        self.assertEqual(len(failures),0,repr(failures[:6])+f' ({len(failures)} differences)')
if __name__=='__main__':unittest.main()
