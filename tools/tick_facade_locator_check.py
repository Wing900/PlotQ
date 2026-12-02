"""Independent standard Locator.__call__ versus native declaration adapter."""
import argparse
import itertools
from pathlib import Path
import sys


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--site',type=Path,required=True)
    args=parser.parse_args()
    sys.path.insert(0,str(args.site.resolve()))
    import numpy as np
    from matplotlib.figure import Figure
    from matplotlib import ticker as t
    from matplotlib_gx.facade_ticker import locate
    factories=[lambda:t.NullLocator(),lambda:t.FixedLocator([-.1,0,1,2,5,10]),
        lambda:t.FixedLocator([-.1,0,1,2,5,10],nbins=3),lambda:t.MultipleLocator(.3,offset=.1),
        lambda:t.LinearLocator(7),lambda:t.IndexLocator(.3,.1),lambda:t.AutoMinorLocator(),
        lambda:t.AutoLocator(),lambda:t.MaxNLocator(6,integer=True),lambda:t.LogLocator(),
        lambda:t.LogLocator(subs='auto'),lambda:t.SymmetricalLogLocator(base=10,linthresh=1),
        lambda:t.AsinhLocator(1),lambda:t.LogitLocator()]
    count=0
    for factory,limits in itertools.product(factories,[(.01,.99),(.1,9.5),(-3.5,8.5),(9.5,.1)]):
        figure=Figure(figsize=(5,4),dpi=100)
        axes=figure.subplots()
        axis=axes.xaxis
        axes.set_xlim(limits)
        axis.set_data_interval(*limits,ignore=True)
        locator=factory()
        axis.set_minor_locator(locator)
        if type(locator) is t.LogitLocator:
            axes.set_xlim(.01,.99)
        if type(locator) is t.LogLocator and min(limits)<=0:
            continue
        expected=locator()
        actual=locate(axis,locator)
        np.testing.assert_allclose(actual,expected,rtol=2e-13,atol=1e-13,
            err_msg=f'{type(locator).__name__} {limits}')
        count+=1
    print(f'{count} independent locator adapter cases passed')


if __name__=='__main__':main()
