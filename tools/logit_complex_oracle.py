"""Independent scalar-complex and mixed-list Logit source-domain audit."""
import argparse
import hashlib
import json
from pathlib import Path
import sys
import warnings


def capture():
    import numpy as np
    from matplotlib.ticker import LogitFormatter
    rows=[]
    for name,constructor in [('python',complex),('complex64',np.complex64),('complex128',np.complex128)]:
        for value in [0,1,1j,-1j,.1j,.13+.04j,.5+0j,complex(float('inf'),0),complex(float('nan'),0)]:
            for prefix in [None,.13,.1]:
                for carrier in ['list','array']:
                    for number in [1,3]:
                        for policy in ['ignore','call','raise-callback']:
                            values=([prefix] if prefix is not None else [])+[constructor(value)]
                            if carrier=='array':values=np.array(values)
                            formatter=LogitFormatter(minor=True,minor_number=number)
                            trace=[];sentinel=RuntimeError('complex diagnostic sentinel')
                            def callback(message,flags):
                                trace.append([message,flags])
                                if policy=='raise-callback':raise sentinel
                            old=np.seterr(all='ignore' if policy=='ignore' else 'call');oldcall=np.seterrcall(callback)
                            error=None;identity=None
                            with warnings.catch_warnings(record=True) as recorded:
                                warnings.simplefilter('always')
                                try:formatter.set_locs(values)
                                except Exception as exc:error=[type(exc).__name__,str(exc)];identity=exc is sentinel
                            np.seterr(**old);np.seterrcall(oldcall)
                            rows.append(dict(dtype=name,value=str(value),prefix=prefix,carrier=carrier,number=number,policy=policy,
                                error=error,identity=identity,trace=trace,warnings=[str(x.message) for x in recorded],
                                labelled=sorted(map(str,formatter._labelled)),locs_dtype=formatter._locs.dtype.str,
                                locs=formatter._locs.tobytes().hex()))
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
    expected=json.loads(args.fixture.read_text(encoding='utf-8'));assert len(expected)==len(actual)
    differences=[dict(expected=a,actual=b) for a,b in zip(expected,actual) if a!=b]
    from matplotlib_gx import _native
    args.report.write_text(json.dumps(dict(cases=len(actual),differences=differences,accepted=not differences,
        oracle_sha256=hashlib.sha256(args.fixture.read_bytes()).hexdigest(),
        native_sha256=hashlib.sha256(Path(_native.__file__).read_bytes()).hexdigest()),indent=2)+'\n',encoding='utf-8',newline='\n')
    print(dict(cases=len(actual),differences=len(differences)))
    if differences:
        raise SystemExit(1)


if __name__=='__main__':main()
