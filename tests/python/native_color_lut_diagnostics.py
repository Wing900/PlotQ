"""LUT error-policy stages, including conversions of unselected rows."""
import json
from pathlib import Path
import unittest,warnings
import numpy as np
import matplotlib
from matplotlib import colors
from matplotlib_gx.facade_color import lookup


def call(cmap,*args,**kwargs):
    return cmap._get_rgba_and_mask(*args,**kwargs) if '+gx.' in matplotlib.__version__ else lookup(cmap,*args,**kwargs)


class LutDiagnostics(unittest.TestCase):
    def test_independent_policies(self):
        fixture=json.loads((Path(__file__).parents[1]/'fixtures/color-lut-diagnostics.json').read_text(encoding='utf-8'))
        for case in fixture:
            with self.subTest(dtype=case['dtype'],kind=case['kind'],policy=case['policy']):
                kind,dtype=case['kind'],case['dtype']
                cm=colors.ListedColormap([] if kind=='zero_inf' else ['red','blue']);cm._init()
                data=np.array([0.,.9],dtype=dtype);mask=[False,False];byte=False
                if kind=='zero_inf':data[0]=np.inf
                if kind=='scale_overflow':data[0]=np.finfo(dtype).max
                if kind=='unused_lut_invalid':cm._lut[0,0]=np.nan;data[:]=.9;byte=True
                if kind=='unused_lut_overflow':cm._lut[0,0]=np.finfo(float).max;data[:]=.9;byte=True
                if kind=='explicit_mask_nan':data[1]=np.nan;mask=[True,False]
                if kind=='large_factor':cm.N=65535
                value=np.ma.array(data,mask=mask)
                events=[]
                def callback(message,flags):events.append(['call',message,flags])
                class Log:
                    def write(self,message):events.append(['log',message])
                previous=np.geterrcall();np.seterrcall(Log() if case['policy']=='log' else callback)
                error=None;rgba=None;bad=None
                try:
                    with warnings.catch_warnings(record=True)as records,np.errstate(all=case['policy']):
                        warnings.simplefilter('always')
                        try:rgba,bad=call(cm,value,bytes=byte)
                        except Exception as exc:error=[type(exc).__name__,str(exc)]
                        observed=[[type(w.message).__name__,str(w.message)]for w in records]
                finally:np.seterrcall(previous)
                self.assertEqual(error,case.get('error'))
                self.assertEqual(events,case['events']);self.assertEqual(observed,case['warnings'])
                if 'output' in case:
                    self.assertEqual(str(rgba.dtype),case['output']['dtype']);self.assertEqual(list(rgba.shape),case['output']['shape'])
                    np.testing.assert_array_equal(rgba,case['output']['values']);np.testing.assert_array_equal(bad,case['mask'])

    def test_callback_reads_live_mask_count_lut_and_zero_dimensional_alpha(self):
        cm=colors.ListedColormap(['red','blue']);cm._init()
        values=np.ma.array([np.finfo(np.float32).max,.75],dtype=np.float32,mask=[False,False])
        alpha=np.array(.2)
        def callback(message,flags):
            values.mask[0]=True;values.data[1]=.1;cm.N=1
            cm._lut[4]=[0,1,0,1];cm._lut[3]=[1,1,0,1];alpha[...]=.8
        previous=np.geterrcall();np.seterrcall(callback)
        try:
            with np.errstate(all='call'):rgba,bad=call(cm,values,alpha=alpha)
        finally:np.seterrcall(previous)
        np.testing.assert_array_equal(rgba,[[0,1,0,.8],[1,1,0,.8]])
        np.testing.assert_array_equal(bad,[True,False])

    def test_byte_copy_and_live_bad_mask(self):
        cm=colors.ListedColormap(['red','blue']);cm._init();cm._lut[0,0]=1e308
        values=np.ma.array([.9,.9],mask=[True,False])
        def callback(message,flags):values.mask[1]=True;cm._lut[1]=[1,0,0,1]
        previous=np.geterrcall();np.seterrcall(callback)
        try:
            with np.errstate(all='call'):rgba,bad=call(cm,values,alpha=.5,bytes=True)
        finally:np.seterrcall(previous)
        np.testing.assert_array_equal(rgba,np.zeros((2,4),dtype=np.uint8))
        np.testing.assert_array_equal(bad,[True,True])

    def test_alpha_conversion_changes_live_transparent_bad_row(self):
        cm=colors.ListedColormap(['red','blue'],bad='red');cm._init()
        class Alpha:
            def __array__(self,dtype=None,copy=None):
                cm._lut[-1]=0
                return np.array(.5,dtype=dtype)
        rgba,bad=call(cm,np.ma.array([.2],mask=[True]),alpha=Alpha())
        np.testing.assert_array_equal(rgba,[[0,0,0,0]])
        np.testing.assert_array_equal(bad,[True])

    def test_empty_query_still_converts_scalar_alpha(self):
        cm=colors.ListedColormap(['red'])
        with np.errstate(invalid='raise'):
            with self.assertRaisesRegex(FloatingPointError,'invalid value encountered in cast'):
                call(cm,np.array([]),alpha=np.array(np.nan),bytes=True)
        cm._init();cm._lut=np.empty((0,4))
        with self.assertRaises(IndexError):call(cm,np.array([]),alpha=.5,bytes=True)

    def test_typed_alpha_and_replaced_lut(self):
        for dtype in ['float16','float32','>f8','uint16']:
            cm=colors.ListedColormap(['red','blue']);cm._init();cm._lut=cm._lut.astype(dtype)
            for byte in [False,True]:
                rgba,_=call(cm,np.array([.2]),alpha=np.array(.3333,dtype=np.float16),bytes=byte)
                expected=np.array([[1,0,0,np.float16(.3333)]],dtype=dtype)
                if byte:expected=np.array([[255,0,0,int(np.float16(np.float16(.3333)*np.float16(255)))]],dtype=np.uint8)
                np.testing.assert_array_equal(rgba,expected)
                self.assertEqual(rgba.dtype,expected.dtype)


if __name__=='__main__':unittest.main()
