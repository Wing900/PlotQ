"""Observable mutable-array boundaries for native multivariate colors."""
import unittest
import warnings
import numpy as np
from matplotlib import colors
from matplotlib_gx import facade_color
from matplotlib_gx.facade_color_multi import multivar_call


class TypedColor(unittest.TestCase):
    def test_mask_shared_with_input(self):
        cm = colors.ListedColormap(['red', 'blue'])
        value = np.ma.array([.1, .8], mask=[True, False])
        _, bad = facade_color.lookup(cm, value)
        self.assertTrue(np.shares_memory(bad, value.mask))
        bad[1] = True
        np.testing.assert_array_equal(value.mask, [True, True])

    def test_composition_mutates_first_input_mask(self):
        class Native(colors.ListedColormap):
            def _get_rgba_and_mask(self, value, alpha=None, bytes=False):
                return facade_color.lookup(self, value, alpha, bytes)
        native = colors.MultivarColormap([Native(['red', 'blue']), Native(['green', 'yellow'])], 'sRGB_add')
        baseline = colors.MultivarColormap([colors.ListedColormap(['red', 'blue']), colors.ListedColormap(['green', 'yellow'])], 'sRGB_add')
        def inputs():return [np.ma.array([.1,.8], mask=[True,False]), np.ma.array([.1,.8], mask=[False,True])]
        left, right = inputs(), inputs()
        expected = baseline(right)
        actual = multivar_call(native, left)
        np.testing.assert_array_equal(actual, expected)
        np.testing.assert_array_equal(left[0].mask, right[0].mask)
        self.assertTrue(left[0].mask.all())

    def test_lut_byte_cast(self):
        cm = colors.ListedColormap(['red', 'blue'])
        cm._init()
        for values in [[-1.1,1.1,1e10,1], [float('nan'),float('inf'),-float('inf'),1]]:
            cm._lut[0] = values
            with warnings.catch_warnings():
                warnings.simplefilter('ignore')
                expected = cm._get_rgba_and_mask(np.array([0]), bytes=True)[0]
            actual = facade_color.lookup(cm, np.array([0]), bytes=True)[0]
            np.testing.assert_array_equal(actual, expected)

    def test_rgb_byte_cast(self):
        from matplotlib.colorizer import Colorizer
        for dtype in ['float16', 'float32', 'float64']:
            with warnings.catch_warnings():
                warnings.simplefilter('ignore')
                image=np.array([[[-1.1,1.1,1e10,1]]], dtype=dtype)
                expected=Colorizer._pass_image_data(image.copy(),None,True,False)
                actual=facade_color.image_rgba(image.copy(),bytes=True,norm=False)
            np.testing.assert_array_equal(actual,expected)

    def test_return_identity_and_bad_callback(self):
        class Cached(colors.Colormap):
            def __init__(self, rgba):super().__init__('cached');self.rgba=rgba
            def _get_rgba_and_mask(self, value, **kwargs):return self.rgba, np.array([False])
        class Observe(colors.MultivarColormap):
            def get_bad(self):
                self.observed=self[0].rgba.copy()
                return super().get_bad()
        cm=Observe([Cached(np.array([[.5,.4,.3,1]])),Cached(np.array([[.2,.3,.4,1]]))], 'sRGB_sub')
        first=cm[0].rgba
        result=multivar_call(cm,[np.array([0]),np.array([0])],clip=False)
        self.assertIs(result,first)
        np.testing.assert_allclose(cm.observed,[[-.3,-.3,-.3,1]])

    def test_bad_callback_mask_mutation(self):
        class Cached(colors.Colormap):
            def __init__(self):super().__init__('cached');self.rgba=np.array([[.2,.3,.4,1.]]);self.mask=np.array([False])
            def _get_rgba_and_mask(self,value,**kwargs):return self.rgba,self.mask
        class Observe(colors.MultivarColormap):
            def get_bad(self):
                self[0].mask[0]=True
                return [1.,0.,0.,1.]
        cm=Observe([Cached(),Cached()],'sRGB_add')
        np.testing.assert_array_equal(multivar_call(cm,[np.array([0])]*2),[[1,0,0,1]])

    def test_static_numeric_guard(self):
        import matplotlib
        if '+gx.' not in matplotlib.__version__:self.skipTest('requires static source wheel')
        from unittest.mock import patch
        cm=colors.MultivarColormap([colors.ListedColormap(['red']),colors.ListedColormap(['blue'])],'sRGB_add')
        for component in cm:component._init()
        with patch('numpy.clip',side_effect=AssertionError('old NumPy clip')):
            result=cm([np.array([.2]),np.array([.3])],alpha=.5,bytes=True)
        np.testing.assert_array_equal(result,[[255,0,255,127]])


if __name__=='__main__':unittest.main()
