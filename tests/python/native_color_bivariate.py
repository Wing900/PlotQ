"""Bivariate declaration ownership and static numerical guards."""
import unittest
from unittest.mock import patch
import numpy as np
import matplotlib
from matplotlib import colors
from matplotlib_gx import facade_color_bivariate as native


class Bivariate(unittest.TestCase):
    def test_image_copy_and_dtype(self):
        for dtype in ['uint8','uint64','float16','float32','>f8']:
            source=np.arange(24,dtype=dtype).reshape(2,3,4)
            cm=colors.BivarColormapFromImage.__new__(colors.BivarColormapFromImage)
            native.image_initialize(cm,source,'square',(0,0),'typed')
            self.assertEqual(cm._lut.dtype,np.dtype('float32' if dtype=='uint8' else dtype))
            self.assertFalse(np.shares_memory(source,cm._lut))
            source.flat[0]=17
            self.assertEqual(cm._lut.flat[0],0)

    def test_mutable_lut_and_clip_callback(self):
        seen=[]
        class Custom(colors.BivarColormapFromImage):
            def _clip(self,values):
                seen.append(values[0].data.copy())
                values[0].data[0]=.9
                native.clip(self,values)
        cm=Custom(np.zeros((2,3,4),dtype=np.float16))
        cm._lut[1,1]=[.1,.2,.3,.4]
        values=(np.array([.2]),np.array([.5]))
        first=native.call(cm,values)
        np.testing.assert_array_equal(first,cm._lut[1,1][None,:])
        np.testing.assert_array_equal(values[0],[.2])
        cm._lut[1,1]=[.4,.3,.2,.1]
        np.testing.assert_array_equal(native.call(cm,values),cm._lut[1,1][None,:])
        self.assertEqual(len(seen),2)

    def test_empty_strides(self):
        cm=colors.BivarColormapFromImage(np.ones((2,3,4)))
        for shape in [(0,),(2,0),(0,3)]:
            result=native.call(cm,(np.empty(shape),np.empty(shape)))
            self.assertEqual(result.shape,shape+(4,))

    def test_explicit_mask_nan_error(self):
        cm=colors.BivarColormapFromImage(np.ones((2,3,4)))
        first=np.ma.array([.2,np.nan],mask=[True,False])
        with self.assertRaises(IndexError):native.call(cm,(first,np.array([.5,.5])))

    def test_shared_empty_writeback_rejects_readonly(self):
        from matplotlib_gx.facade_color_multi import multivar_call
        class Cached(colors.Colormap):
            def __init__(self):
                super().__init__('empty');self.rgba=np.empty((2,0,4));self.rgba.flags.writeable=False
            def _get_rgba_and_mask(self,value,**kwargs):return self.rgba,np.zeros((2,0),dtype=bool)
        cm=colors.MultivarColormap([Cached(),Cached()],'sRGB_add')
        with self.assertRaises(ValueError):multivar_call(cm,[np.empty((2,0))]*2)

    def test_static_numerical_guard(self):
        if '+gx.' not in matplotlib.__version__:self.skipTest('requires static source')
        cm=colors.SegmentedBivarColormap(np.ones((2,2,3)),N=5)
        with patch('numpy.clip',side_effect=AssertionError('old clip')),patch('numpy.linspace',side_effect=AssertionError('old linspace')):
            result=cm((np.array([.2]),np.array([.3])),alpha=.5,bytes=True)
        np.testing.assert_array_equal(result,[[255,255,255,127]])


if __name__=='__main__':unittest.main()
