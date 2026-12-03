from pathlib import Path
import importlib.util,json,unittest,matplotlib
from matplotlib_gx.facade_color_lut import create_lookup_table
ROOT=Path(__file__).resolve().parents[2]
spec=importlib.util.spec_from_file_location('oracle',ROOT/'tools/color_lookup_query_oracle.py');oracle=importlib.util.module_from_spec(spec);spec.loader.exec_module(oracle)
class LookupQuery(unittest.TestCase):
    def test_provider(self):
        failures=[]
        for case in json.loads((ROOT/'tests/fixtures/color-lookup-query.json').read_text()):
            actual=oracle.run(case['spec'],create_lookup_table)
            if actual!=case['expected']:failures.append((case['spec'],actual,case['expected']))
        self.assertEqual(len(failures),0,repr(failures[:12])+f" ({len(failures)} differences)")
if __name__=='__main__':unittest.main()
