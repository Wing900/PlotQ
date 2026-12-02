"""Native fixed selection retains standard mutable-array and view semantics."""
import unittest
from unittest.mock import patch
import numpy as np
from matplotlib import ticker
from matplotlib.figure import Figure
from matplotlib_gx import facade_ticker

class FixedAliases(unittest.TestCase):
    def test_source_identity_subsample_alias_and_nonfinite_selection(self):
        for dtype in ['float16','float32','float64','int64','uint64']:
            for bins in [None,2,3,8]:
                for readonly in [False,True]:
                    source=np.asarray([8,4,2,7,1,6],dtype=dtype)
                    locator=ticker.FixedLocator(source,nbins=bins)
                    axis=Figure().subplots().xaxis;locator.set_axis(axis)
                    source.setflags(write=not readonly)
                    expected=locator()
                    with patch.object(ticker.FixedLocator,'tick_values',side_effect=AssertionError('old fixed solve')):
                        actual=facade_ticker.locate(axis,locator)
                    np.testing.assert_array_equal(actual,expected)
                    self.assertEqual(actual.dtype,expected.dtype)
                    self.assertEqual(actual.flags.writeable,expected.flags.writeable)
                    self.assertEqual(np.shares_memory(actual,source),np.shares_memory(expected,source))
                    if bins is None:self.assertIs(actual,locator.locs)
                    if not readonly:
                        actual[0]=12
                        self.assertEqual(expected[0],12)
        for source in [[1.,2.,np.nan,3.,.1], [np.inf,-np.inf,1.,2.], [np.nan,2.,1.], []]:
            for bins in [None,2,3]:
                locator=ticker.FixedLocator(source,nbins=bins)
                axis=Figure().subplots().xaxis;locator.set_axis(axis)
                np.testing.assert_array_equal(facade_ticker.locate(axis,locator),locator())

if __name__=='__main__':unittest.main()
