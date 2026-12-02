"""CPU-only declaration dispatch checked against an independent official oracle."""
import unittest
from unittest.mock import patch
import numpy as np
from matplotlib import ticker
from matplotlib_gx import _native

class Axis:
    def get_view_interval(self): return (1., 12.)
    def get_data_interval(self): return (2., 10.)
    def get_tick_space(self): return 9
    def get_minpos(self): return .1
    def get_scale(self): return 'linear'
    def get_majorticklocs(self): return np.array([0., 2., 4., 6., 8., 10., 12.])

class NativeAxisQueries(unittest.TestCase):
    def test_all_declared_locator_families_and_formatters(self):
        axis=Axis()
        locators=[
            (dict(kind='null'),ticker.NullLocator()),
            (dict(kind='fixed',locations=[1.,3.,7.,12.]),ticker.FixedLocator([1.,3.,7.,12.])),
            (dict(kind='linear',count=7),ticker.LinearLocator(7)),
            (dict(kind='linear',count=7,presets=[((1.,12.),[2.,8.])]),ticker.LinearLocator(7,presets={(1.,12.):[2.,8.]})),
            (dict(kind='multiple',base=2.5,offset=.2),ticker.MultipleLocator(2.5,.2)),
            (dict(kind='index',base=2.,offset=.5),ticker.IndexLocator(2.,.5)),
            (dict(kind='auto'),ticker.AutoLocator()),
            (dict(kind='max_n'),ticker.MaxNLocator()),
            (dict(kind='max_n',bins=5,integer=True,prune='both'),ticker.MaxNLocator(5,integer=True,prune='both')),
            (dict(kind='auto_minor',locations=axis.get_majorticklocs(),divisions=4),ticker.AutoMinorLocator(4)),
            (dict(kind='log',base=10.,subs=[1.,2.],numticks=9,minpos=.1),ticker.LogLocator(10.,[1.,2.],numticks=9)),
            (dict(kind='symlog',base=10.,threshold=2.,subs=[1.,2.]),ticker.SymmetricalLogLocator(base=10.,linthresh=2.,subs=[1.,2.])),
            (dict(kind='asinh',base=10.,width=1.,numticks=11),ticker.AsinhLocator(1.)),
            (dict(kind='logit',bins=9,minpos=.1),ticker.LogitLocator(nbins=9)),
        ]
        formatters=[(dict(kind='null'),ticker.NullFormatter()),
                    (dict(kind='fixed',labels=['a','b'],offset='fixed-offset'),ticker.FixedFormatter(['a','b'])),
                    (dict(kind='scalar'),ticker.ScalarFormatter()),
                    (dict(kind='percent',maximum=12.),ticker.PercentFormatter(12.))]
        for name,cls in [('log',ticker.LogFormatter),('log_exponent',ticker.LogFormatterExponent),('log_mathtext',ticker.LogFormatterMathtext),('log_scientific',ticker.LogFormatterSciNotation)]:
            formatters.append((dict(kind=name),cls()))
        reference=[]
        for spec,locator in locators:
            locator.set_axis(axis); positions=np.asarray(locator(),dtype=float)
            for fmt,formatter in formatters:
                formatter.set_axis(axis)
                if fmt['kind']=='fixed':formatter.set_offset_string('fixed-offset')
                labels=formatter.format_ticks(positions);offset=formatter.get_offset()
                reference.append((spec,fmt,positions,labels,offset))
        session=_native.NativeFigureSession();before=session.identity()
        with patch.object(ticker.MaxNLocator,'tick_values',side_effect=AssertionError('old locator')),patch.object(ticker.ScalarFormatter,'format_ticks',side_effect=AssertionError('old formatter')):
            for spec,fmt,expected,labels,offset in reference:
                result=session.query_axis(dict(view=axis.get_view_interval(),data=axis.get_data_interval(),tick_space=9,locator=spec,formatter=fmt))
                np.testing.assert_allclose(result['locations'],expected,rtol=2e-13,atol=1e-14,err_msg=str(spec))
                self.assertEqual(result['labels'],labels,(spec,fmt))
                self.assertEqual(result['offset'],offset)
        self.assertEqual(session.identity(),before)

    def test_invalid_declarations_and_reentrant_setters_do_not_mutate_inputs(self):
        session=_native.NativeFigureSession();before=session.identity()
        declaration=dict(view=(0.,10.),locator=dict(kind='multiple',base=.001),formatter=dict(kind='null'),max_ticks=2)
        with self.assertRaises(ValueError):session.query_axis(declaration)
        class Reentrant:
            def __float__(self):
                session.allocate_views(['2d'])
                return 0.
        with self.assertRaises((ValueError,RuntimeError)):
            session.query_axis(dict(view=(Reentrant(),10.),locator=dict(kind='null'),formatter=dict(kind='null')))
        self.assertEqual(session.identity(),before)
        session.close()
        with self.assertRaises(ValueError):session.query_axis(declaration)

if __name__=='__main__':unittest.main()
