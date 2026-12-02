"""Native scalar repr against independent frozen NumPy outputs."""
import json
from pathlib import Path
import unittest
from matplotlib_gx import _native

class TypedRepr(unittest.TestCase):
    def test_frozen_representations(self):
        cases=json.loads((Path(__file__).resolve().parents[1]/'fixtures/typed-formatter-repr/cases.json').read_text(encoding='utf-8'))
        session=_native.NativeFigureSession()
        for c in cases:
            result=session.query_axis(dict(view=(-1.,1.),locator=dict(kind='fixed',locations=c['values']),formatter=dict(kind='format_str',format='%r',value_type=c['dtype'])))
            failures=[(v,a,b) for v,a,b in zip(c['values'],result['labels'],c['labels']) if a!=b]
            self.assertEqual(failures[:12],[],(c['dtype'],len(failures)))

if __name__=='__main__':unittest.main()
