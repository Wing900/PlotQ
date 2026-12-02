"""Native color error policies must preserve operation order and written arrays."""
import json
from pathlib import Path
import unittest
import warnings
import numpy as np
from matplotlib import colors
import matplotlib
from matplotlib_gx.facade_color_multi import multivar_call as _provider


def multivar_call(cmap,*args,**kwargs):
    return cmap(*args,**kwargs) if "+gx." in matplotlib.__version__ else _provider(cmap,*args,**kwargs)


class Component(colors.Colormap):
    def __init__(self,array):super().__init__('cached');self.array=array
    def _get_rgba_and_mask(self,value,**kw):return self.array,np.zeros(self.array.shape[:-1],dtype=bool)


class ColorDiagnostics(unittest.TestCase):
    def test_independent_policy_and_writeback(self):
        fixture=json.loads((Path(__file__).parents[1]/'fixtures/color-diagnostics.json').read_text(encoding='utf-8'))
        for case in fixture:
            with self.subTest(dtype=case['dtype'],kind=case['kind'],policy=case['policy']):
                left=np.array(case['left'],dtype=case['dtype']);right=np.array(case['right'],dtype=case['dtype'])
                events=[]
                class Log:
                    def write(self,message):events.append(['log',message])
                def callback(message,flags):events.append(['call',message,flags])
                old=np.geterrcall();np.seterrcall(Log() if case['policy']=='log' else callback)
                error=None;output=None
                try:
                    with warnings.catch_warnings(record=True) as records,np.errstate(all=case['policy']):
                        warnings.simplefilter('always')
                        cmap=colors.MultivarColormap([Component(left)]+[Component(right)]*(case['components']-1),case['mode'])
                        try:output=multivar_call(cmap,[np.array([0])]*case['components'],alpha=case['alpha'],clip=case['clip'],bytes=case['kind']=='cast_invalid')
                        except Exception as exc:error=[type(exc).__name__,str(exc)]
                        observed_warnings=[[type(w.message).__name__,str(w.message)]for w in records]
                finally:np.seterrcall(old)
                self.assertEqual(error,case.get('error'))
                self.assertEqual(events,case['events'])
                self.assertEqual(observed_warnings,case['warnings'])
                np.testing.assert_array_equal(left,case['written'])
                if 'output' in case:np.testing.assert_array_equal(output,case['output'])

    def test_callback_mutation_and_operation_policy_snapshot(self):
        left=np.array([[np.finfo(float).max,np.inf,.4,1.]])
        right=np.array([[np.finfo(float).max,-np.inf,.1,3.]])
        events=[]
        def callback(message,flags):
            events.append((message,flags))
            if message=='overflow':
                left[0,3]=2;right[0,3]=4;np.seterr(all='raise')
            if message=='invalid value':left[0,1]=.25
        previous=np.geterrcall();np.seterrcall(callback)
        try:
            with np.errstate(all='call'):
                cmap=colors.MultivarColormap([Component(left),Component(right)],'sRGB_add')
                output=multivar_call(cmap,[np.array([0])]*2)
        finally:np.seterrcall(previous)
        self.assertEqual(events,[('overflow',10),('invalid value',10)])
        np.testing.assert_array_equal(left,[[np.inf,.25,.5,8.]])
        np.testing.assert_array_equal(output,[[1.,.25,.5,1.]])

    def test_callback_exception_stops_before_alpha(self):
        left=np.array([[np.finfo(float).max,0.,0.,2.]])
        right=np.array([[np.finfo(float).max,0.,0.,3.]])
        def callback(*unused):raise RuntimeError('user callback')
        previous=np.geterrcall();np.seterrcall(callback)
        try:
            with np.errstate(all='call'):
                cmap=colors.MultivarColormap([Component(left),Component(right)],'sRGB_add')
                with self.assertRaisesRegex(RuntimeError,'user callback'):multivar_call(cmap,[np.array([0])]*2)
        finally:np.seterrcall(previous)
        np.testing.assert_array_equal(left,[[np.inf,0.,0.,2.]])


if __name__=='__main__':unittest.main()
