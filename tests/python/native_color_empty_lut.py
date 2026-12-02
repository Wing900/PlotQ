"""Standard zero-size colormaps and ordered channel callback validation."""
import json
from pathlib import Path
import sys
import unittest
import numpy as np
from matplotlib import colors
from matplotlib_gx import facade_color as native
sys.path.insert(0,str(Path(__file__).resolve().parents[2]/'tools'))
from color_empty_lut_oracle import make


class EmptyLut(unittest.TestCase):
    def initialize(self,cmap,family):native.initialize(cmap,family)
    def lookup(self,cmap,value,alpha,byte):return native.lookup(cmap,value,alpha,byte)
    def update_extremes(self,cmap):native.update_extremes(cmap)

    def test_fixed_oracle(self):
        fixture=json.loads((Path(__file__).parents[1]/'fixtures/color-empty-lut.json').read_text())
        for case in fixture['cases']:
            cmap=make(case['kind'])
            family='listed' if case['kind']=='listed' else 'segmented'
            with self.subTest(kind=case['kind'],dtype=case['input_dtype'],alpha=case['alpha'],byte=case['bytes']):
                if 'error' in case:
                    with self.assertRaises(ValueError):self.initialize(cmap,family)
                    continue
                self.initialize(cmap,family)
                lut=cmap._lut
                for phase,bad in [('initial',None),('bad_red','red'),('bad_blue','blue')]:
                    if bad:
                        cmap._rgba_bad=colors.to_rgba(bad)
                        self.update_extremes(cmap)
                    expected=case[phase]
                    value=np.array(expected['values'],dtype=case['input_dtype'])
                    if case['masked']: value=np.ma.array(value,mask=expected['mask'])
                    with np.errstate(all='ignore'):
                        rgba,bad_mask=self.lookup(cmap,value,case['alpha'],case['bytes'])
                    self.assertEqual(str(rgba.dtype),expected['dtype'])
                    np.testing.assert_array_equal(rgba,expected['result'])
                    np.testing.assert_array_equal(bad_mask,expected['bad_mask'])
                    np.testing.assert_array_equal(cmap._lut,expected['lut'])
                    self.assertIs(cmap._lut,lut)

    def test_failure_stops_later_callbacks(self):
        seen=[]
        def green(values):seen.append('green');return values
        cmap=colors.LinearSegmentedColormap('bad',dict(red=((.2,0,0),(1,1,1)),green=green,blue=green),N=4)
        with self.assertRaises(ValueError):self.initialize(cmap,'segmented')
        self.assertEqual(seen,[])
        self.assertFalse(cmap._isinit)
        self.assertFalse(hasattr(cmap,'_lut'))

    def test_custom_extremes_called_once_after_publication(self):
        seen=[]
        class Custom(colors.ListedColormap):
            def _update_lut_extremes(self):
                seen.append((self._isinit,self._lut.copy()))
                super()._update_lut_extremes()
        cmap=Custom([],bad='red')
        self.initialize(cmap,'listed')
        self.assertEqual(len(seen),1)
        self.assertTrue(seen[0][0])
        np.testing.assert_array_equal(seen[0][1],np.zeros((3,4)))


if __name__ == '__main__':unittest.main()
