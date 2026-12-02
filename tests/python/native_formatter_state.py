"""Published formatter state retains standard aliases and scalar promotion."""
import unittest
import numpy as np
from matplotlib import ticker
from matplotlib.figure import Figure
from matplotlib_gx import facade_ticker

class FormatterState(unittest.TestCase):
    def test_locations_offset_types_and_minor_set_identity(self):
        factories=[ticker.ScalarFormatter,lambda:ticker.EngFormatter(useOffset=True),
                   ticker.PercentFormatter,ticker.NullFormatter,ticker.LogFormatter,
                   lambda:ticker.LogitFormatter(minor=True)]
        for factory in factories:
            for dtype in [np.float16,np.float32,np.float64]:
                values=np.array([.2,.3,.4,.6,.7],dtype=dtype)
                axis=Figure().subplots().xaxis;axis.set_view_interval(.1,.9)
                expected=factory();expected.set_axis(axis);labels=expected.format_ticks(values)
                actual=factory();actual.set_axis(axis)
                labelled=getattr(actual,'_labelled',None)
                self.assertEqual(facade_ticker.format_ticks(axis,actual,values),labels)
                self.assertEqual(actual._locs is values,expected._locs is values)
                if isinstance(actual._locs,np.ndarray):self.assertEqual(actual._locs.dtype,expected._locs.dtype)
                if labelled is not None:self.assertIs(actual._labelled,labelled)
        axis=Figure().subplots().xaxis;axis.set_view_interval(1e9,1e9+10)
        values=np.linspace(1e9,1e9+10,6)
        expected=ticker.ScalarFormatter();expected.set_axis(axis);expected.format_ticks(values)
        actual=ticker.ScalarFormatter();actual.set_axis(axis);facade_ticker.format_ticks(axis,actual,values)
        self.assertIs(type(actual.offset),type(expected.offset))
        self.assertEqual(actual(np.float32(1e9)),expected(np.float32(1e9)))

if __name__=='__main__':unittest.main()
