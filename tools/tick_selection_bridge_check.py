"""Native tick selection against independent numpy/Matplotlib predicates."""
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
    from matplotlib.transforms import _interval_contains_close
    from matplotlib_gx._native import NativeFigureSession
    session=NativeFigureSession()
    values=np.array([-np.inf,-10,-1,-1e-5,0,1e-5,1,10,np.inf,np.nan])
    count=0
    for major in (values,np.array([0.,-0.,np.nan,-np.nan]),np.array([])):
        actual=session.query_tick_selection(dict(operation='major_count',view=[0,1],major=major))['count']
        assert actual==len(np.unique(major))
    with np.errstate(invalid='ignore'):
        for view in itertools.product(values,repeat=2):
            visible=[i for i,value in enumerate(values) if _interval_contains_close(view,value)]
            actual=session.query_tick_selection(dict(operation='visible',view=view,locations=values))['indices']
            assert actual==visible,(view,actual,visible)
            for major in (values,values[2:4],np.array([]),np.array([np.inf])):
                lo,hi=sorted(view)
                expected=np.flatnonzero(~np.isclose(values[:,None],major[None,:],
                    atol=(hi-lo)*1e-5,rtol=0).any(axis=1)).tolist()
                actual=session.query_tick_selection(dict(operation='minor',view=view,minor=values,major=major))['indices']
                assert actual==expected,(view,major,actual,expected)
                count+=1
    print(f'{count} minor and 100 visibility predicate cases passed')


if __name__=='__main__':main()
