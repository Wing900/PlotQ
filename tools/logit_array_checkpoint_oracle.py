"""Pin array-valued generator predicates and diagnostic mutation checkpoints."""
import argparse
import hashlib
import json
from pathlib import Path
import sys
import warnings


def capture(extended=False):
    import numpy as np
    from matplotlib.ticker import LogitFormatter
    rows=[]
    for dtype in ['float16','float32','float64','int8','int16','int32','int64','uint64','complex64','complex128']:
        kind=np.dtype(dtype).kind
        values=[0,1,10] if kind in 'iu' else [0.,.1,.13,.5,float('nan'),float('inf')]
        if kind=='i':values.append(int(np.iinfo(dtype).min))
        if kind=='f':values.append(float(np.finfo(dtype).max))
        if kind=='c':values.extend([1j,.13j])
        if extended and kind=='i': values.append(int(np.iinfo(dtype).min)+1)
        if extended and kind in 'fc': values += ['snan-real'] + (['snan-imag'] if kind=='c' else [])
        layouts=['native','big-endian','unaligned','strided'] if extended else ['native']
        for value in values:
            for shape in [(),(1,),(2,)]:
                for layout in layouts:
                    for policy in ['ignore','call-mutate','call-raise']:
                        storage_dtype=np.dtype(dtype).newbyteorder('>' if layout=='big-endian' else '=')
                        if layout=='unaligned':
                            source=np.ndarray(shape,dtype=storage_dtype,buffer=bytearray((2 if shape==(2,) else 1)*storage_dtype.itemsize+1),offset=1)
                        elif layout=='strided':
                            source=np.empty(4 if shape==(2,) else 2,dtype=storage_dtype)[::2].reshape(shape)
                        else: source=np.empty(shape,dtype=storage_dtype)
                        if isinstance(value,str):
                            source[...] = 0
                            width=storage_dtype.itemsize//(2 if kind=='c' else 1)
                            raw_dtype=np.dtype('u'+str(width)).newbyteorder(storage_dtype.byteorder)
                            bits={2:0x7c01,4:0x7f800001,8:0x7ff0000000000001}[width]
                            temporary=np.zeros(1,dtype=storage_dtype)
                            temporary.view(raw_dtype)[1 if value=='snan-imag' else 0]=bits
                            source[...] = temporary[0]
                        else: source[...] = value
                        trace=[];sentinel=RuntimeError('array diagnostic sentinel')
                        def callback(message,flags):
                            trace.append([message,flags])
                            if policy=='call-raise':raise sentinel
                            source[...] = 1
                        old=np.seterr(all='call' if policy.startswith('call') else 'ignore')
                        oldcall=np.seterrcall(callback)
                        formatter=LogitFormatter(minor=True,minor_number=1)
                        error=None;identity=None
                        with warnings.catch_warnings(record=True) as recorded:
                            warnings.simplefilter('always')
                            try:formatter.set_locs([source])
                            except Exception as exc:error=[type(exc).__name__,str(exc)];identity=exc is sentinel
                        np.seterr(**old);np.seterrcall(oldcall)
                        rows.append(dict(**({'layout':layout,'source_bytes':source.tobytes().hex(),'locs_bytes':formatter._locs.tobytes().hex()} if extended else {}),dtype=dtype,value=str(value),shape=shape,policy=policy,
                            error=error,identity=identity,trace=trace,warnings=[str(x.message) for x in recorded],
                            source=source.tolist().__str__(),locs=formatter._locs.tolist().__str__(),
                            labelled=sorted(map(str,formatter._labelled))))
    return json.loads(json.dumps(rows))


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('--fixture',type=Path,required=True);p.add_argument('--matplotlib-site',type=Path)
    p.add_argument('--native-site',type=Path);p.add_argument('--report',type=Path)
    p.add_argument('--extended',action='store_true')
    args=p.parse_args()
    if args.matplotlib_site:sys.path[:0]=[str(args.matplotlib_site.resolve()),str(args.native_site.resolve())]
    import matplotlib
    actual=capture(args.extended)
    if not args.matplotlib_site:
        assert matplotlib.__version__=='3.11.2'
        args.fixture.write_text(json.dumps(actual,indent=2)+'\n',encoding='utf-8',newline='\n');print('captured',len(actual));return
    expected=json.loads(args.fixture.read_text(encoding='utf-8'))
    assert len(expected)==len(actual), (len(expected),len(actual))
    differences=[dict(expected=a,actual=b) for a,b in zip(expected,actual) if a!=b]
    from matplotlib_gx import _native
    args.report.write_text(json.dumps(dict(cases=len(actual),differences=differences,accepted=not differences,
        oracle_sha256=hashlib.sha256(args.fixture.read_bytes()).hexdigest(),
        native_sha256=hashlib.sha256(Path(_native.__file__).read_bytes()).hexdigest()),indent=2)+'\n',encoding='utf-8',newline='\n')
    print(dict(cases=len(actual),differences=len(differences)))


if __name__=='__main__':main()
