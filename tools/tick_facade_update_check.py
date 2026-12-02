"""Direct update facade parity; test-local location hooks exercise the adapter."""
import argparse
import itertools
from pathlib import Path
import sys
from unittest.mock import patch


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--site',type=Path,required=True)
    args=parser.parse_args()
    sys.path.insert(0,str(args.site.resolve()))
    from matplotlib import ticker as t
    from matplotlib.figure import Figure
    from matplotlib_gx import facade_ticker as native
    formatters=[lambda:t.ScalarFormatter(),lambda:t.ScalarFormatter(useMathText=True),
        lambda:t.ScalarFormatter(useLocale=True),lambda:t.ScalarFormatter(usetex=True),
        lambda:t.EngFormatter('Hz',useOffset=True),
        lambda:t.PercentFormatter(),lambda:t.FixedFormatter(['a','b','c']),
        lambda:t.LogFormatter(),lambda:t.LogFormatterExponent(),
        lambda:t.LogFormatterMathtext(),lambda:t.LogFormatterSciNotation(),
        lambda:t.LogitFormatter()]
    def capture(ticks):
        return [(tick.get_loc(),tick.label1.get_text(),tick.label2.get_text()) for tick in ticks]
    count=0
    for formatter,limits in itertools.product(formatters,[(.01,.99),(.1,9.5),(9.5,.1),(1e6,1e6+5)]):
        axes=Figure().subplots()
        axes.set_xlim(limits)
        axis=axes.xaxis
        axis.set_major_formatter(formatter())
        axis.set_minor_locator(t.AutoMinorLocator())
        expected=capture(axis._update_ticks())
        expected_offset=axis.major.formatter.get_offset()
        with patch.object(axis,'get_majorticklocs',lambda:native.major_locations(axis)), \
                patch.object(axis,'get_minorticklocs',lambda:native.minor_locations(axis)):
            actual=capture(native.update_ticks(axis))
        assert actual==expected,(type(axis.major.formatter).__name__,limits,actual,expected)
        assert axis.major.formatter.get_offset()==expected_offset
        if isinstance(axis.major.formatter,t.ScalarFormatter):
            assert native.formatter_offset(axis.major.formatter)==expected_offset
            axes.set_xlim(.02,.98)
            assert native.formatter_offset(axis.major.formatter)==axis.major.formatter.get_offset()
        count+=1
    print(f'{count} direct Axis update facade cases passed')


if __name__=='__main__':main()
