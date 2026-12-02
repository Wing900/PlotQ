"""Object-array Logit spacing callbacks and native partial-order sorting."""
import argparse
import hashlib
import json
import math
from pathlib import Path
import sys


def capture():
    import numpy as np
    from matplotlib.ticker import LogitFormatter
    rows=[]
    for values in [[.13,.25,.4],[.13,.21,.39,.28,.52,.61,.73,.84,.91]]:
        for number in [0,1,3]:
            for fail_at in [None,*range(1,25)]:
                trace=[];sentinel=RuntimeError('logit object callback sentinel')
                def record(op,*args):
                    trace.append([op,*map(float,args)])
                    if len(trace)==fail_at:raise sentinel
                class Box(float):
                    __hash__=float.__hash__
                    def __rtruediv__(self,other):
                        record('rdiv',other,self);return Box(float(other)/float(self))
                    def __sub__(self,other):
                        record('sub',self,other);return Box(float(self)-float(other))
                    def log(self):
                        record('log',self);return Box(math.log(float(self)))
                    def __neg__(self):
                        record('neg',self);return Box(-float(self))
                    def __add__(self,other):
                        record('add',self,other);return Box(float(self)+float(other))
                    def __radd__(self,other):
                        record('radd',other,self);return Box(float(other)+float(self))
                    def __le__(self,other):
                        record('le',self,other);return float(self)<=float(other)
                    def __ge__(self,other):
                        record('ge',self,other);return float(self)>=float(other)
                    def __lt__(self,other):
                        record('lt',self,other);return float(self)<float(other)
                    def __gt__(self,other):
                        record('gt',self,other);return float(self)>float(other)
                    def __eq__(self,other):
                        record('eq',self,other);return float(self)==float(other)
                source=np.array([Box(x) for x in values],object)
                f=LogitFormatter(minor=True,minor_number=number,minor_threshold=100)
                error=None;identity=None
                try:f.set_locs(source)
                except Exception as exc:error=[type(exc).__name__,str(exc)];identity=exc is sentinel
                rows.append(dict(values=values,number=number,fail_at=fail_at,error=error,identity=identity,
                    trace=trace,labelled=sorted(map(float,f._labelled)),locs=list(map(float,f._locs))))
    return rows


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('--fixture',type=Path,required=True);p.add_argument('--matplotlib-site',type=Path)
    p.add_argument('--native-site',type=Path);p.add_argument('--report',type=Path)
    args=p.parse_args()
    if args.matplotlib_site:sys.path[:0]=[str(args.matplotlib_site.resolve()),str(args.native_site.resolve())]
    import matplotlib
    actual=capture()
    if not args.matplotlib_site:
        assert matplotlib.__version__=='3.11.2'
        args.fixture.write_text(json.dumps(actual,indent=2)+'\n',encoding='utf-8',newline='\n');print('captured',len(actual));return
    expected=json.loads(args.fixture.read_text(encoding='utf-8'))
    differences=[dict(expected=a,actual=b) for a,b in zip(expected,actual) if a!=b]
    from matplotlib_gx import _native
    args.report.write_text(json.dumps(dict(cases=len(actual),differences=differences,accepted=not differences,
        oracle_sha256=hashlib.sha256(args.fixture.read_bytes()).hexdigest(),
        native_sha256=hashlib.sha256(Path(_native.__file__).read_bytes()).hexdigest()),indent=2)+'\n',encoding='utf-8',newline='\n')
    print(dict(cases=len(actual),differences=len(differences)))


if __name__=='__main__':main()
