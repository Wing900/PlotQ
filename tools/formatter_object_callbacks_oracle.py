"""Pin object callback ordering and exception identity at scalar stages."""
import argparse
import hashlib
import json
from pathlib import Path
import sys


def capture():
    import numpy as np
    from matplotlib import ticker
    rows=[]
    for method in ['_compute_offset','_set_order_of_magnitude','_set_format']:
        for offset in [0., 10000.]:
            for values in [[10000.,10001.,10002.],[-1.,0.,1.],[]]:
                for fail_at in [None,*range(1,25)]:
                    trace=[]
                    sentinel=RuntimeError('object callback sentinel')
                    def record(name,*args):
                        trace.append([name,*args])
                        if len(trace)==fail_at: raise sentinel
                    class Box:
                        def __init__(self,value): self.value=value
                        def raw(self,other): return other.value if isinstance(other,Box) else float(other)
                        def __le__(self,other):
                            record('le',self.value,self.raw(other));return self.value<=self.raw(other)
                        def __ge__(self,other):
                            record('ge',self.value,self.raw(other));return self.value>=self.raw(other)
                        def __eq__(self,other):
                            record('eq',self.value,self.raw(other));return self.value==self.raw(other)
                        def __abs__(self):
                            record('abs',self.value);return Box(abs(self.value))
                        def __float__(self):
                            record('float',self.value);return float(self.value)
                        def __lt__(self,other):
                            record('lt',self.value,self.raw(other));return self.value<self.raw(other)
                        def __sub__(self,other):
                            record('sub',self.value,self.raw(other));return Box(self.value-self.raw(other))
                        def __truediv__(self,other):
                            record('div',self.value,self.raw(other));return Box(self.value/self.raw(other))
                        def __mul__(self,other):
                            record('mul',self.value,self.raw(other));return Box(self.value*self.raw(other))
                        def rint(self):
                            record('rint',self.value);return Box(round(self.value))
                    formatter=ticker.ScalarFormatter()
                    formatter.create_dummy_axis();formatter.axis.set_view_interval(-20000.,20000.)
                    formatter._locs=np.array([Box(x) for x in values],object)
                    formatter.offset=offset;formatter._orderOfMagnitude=0;formatter._format='sentinel'
                    error=None;identity=None
                    try: getattr(formatter,method)()
                    except Exception as exc:
                        error=[type(exc).__name__,str(exc)];identity=exc is sentinel
                    rows.append(dict(method=method,offset=offset,values=values,fail_at=fail_at,trace=trace,
                        error=error,identity=identity,result_offset=float(formatter.offset),order=int(formatter._orderOfMagnitude),format=formatter._format))
    return rows


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('--fixture',type=Path,required=True)
    p.add_argument('--matplotlib-site',type=Path)
    p.add_argument('--native-site',type=Path)
    p.add_argument('--report',type=Path)
    args=p.parse_args()
    if args.matplotlib_site: sys.path[:0]=[str(args.matplotlib_site.resolve()),str(args.native_site.resolve())]
    import matplotlib
    actual=capture()
    if not args.matplotlib_site:
        assert matplotlib.__version__=='3.11.2'
        args.fixture.write_text(json.dumps(actual,indent=2)+'\n',encoding='utf-8',newline='\n')
        print('captured',len(actual));return
    expected=json.loads(args.fixture.read_text(encoding='utf-8'))
    differences=[dict(expected=a,actual=b) for a,b in zip(expected,actual) if a!=b]
    from matplotlib_gx import _native
    args.report.write_text(json.dumps(dict(cases=len(actual),differences=differences,accepted=not differences,
        oracle_sha256=hashlib.sha256(args.fixture.read_bytes()).hexdigest(),
        native_sha256=hashlib.sha256(Path(_native.__file__).read_bytes()).hexdigest()),indent=2)+'\n',encoding='utf-8',newline='\n')
    print(dict(cases=len(actual),differences=len(differences)))


if __name__=='__main__': main()
