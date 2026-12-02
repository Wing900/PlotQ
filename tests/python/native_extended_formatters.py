"""Frozen official outputs; execute only the native implementation under test."""
import json
import builtins
from pathlib import Path
import unittest
import numpy as np
from matplotlib_gx import _native

class ExtendedFormatters(unittest.TestCase):
    def test_frozen_official_labels_and_state(self):
        cases=json.loads((Path(__file__).resolve().parents[1]/'fixtures/extended-formatter-oracle/cases.json').read_text(encoding='utf-8'))
        session=_native.NativeFigureSession()
        for i,c in enumerate(cases):
            locator=dict(kind='fixed',locations=c['locations'])
            if 'integer_dtype' in c:
                locator.update(integer_locations=np.asarray(c['locations'],dtype=c['integer_dtype']),bins=c['bins'])
            if 'expected_error' in c:
                with self.assertRaises(getattr(builtins,c['expected_error']),msg=str(i)):
                    session.query_axis(dict(view=tuple(c['view']),locator=locator,formatter=c['formatter']))
                continue
            result=session.query_axis(dict(view=tuple(c['view']),locator=locator,formatter=c['formatter']))
            if 'expected_locations' in c:self.assertEqual(result['locations'],c['expected_locations'],(i,c))
            self.assertEqual(result['labels'],c['labels'],(i,c))
            self.assertEqual(result['offset'],c['offset'],(i,c))
            for k,v in c['state'].items():
                actual=result['formatter_state'][k]
                if k=='_labelled':actual=sorted(actual)
                self.assertEqual(actual,v,(i,k,c))
            if c['formatter']['kind'] in ('scalar','engineering'):
                descriptor=dict(c['formatter'],operation='offset',current_offset=c['state']['offset'],current_order=c['state']['_orderOfMagnitude'])
                offset=session.query_axis(dict(view=(-30.,70.),locator=dict(kind='fixed',locations=c['locations']),formatter=descriptor))
                self.assertEqual(offset['offset'],c['offset'],(i,'offset-only'))
                self.assertEqual(offset['formatter_state'],{})

if __name__=='__main__':unittest.main()
