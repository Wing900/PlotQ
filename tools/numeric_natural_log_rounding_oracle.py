"""Independent Windows UCRT rounding controls around NumPy and native queries."""
import argparse
import ctypes
import json
from pathlib import Path
import numpy as np
FIXTURE=Path(__file__).resolve().parents[1]/'tests/fixtures/natural-log-rounding.json'


def execute(mode,dtype,operation,bits,source_mode,provider=None):
    data=np.array([bits],dtype='u'+str(np.dtype(dtype).itemsize)).view(dtype)
    runtime=ctypes.CDLL('ucrtbase.dll')
    before=runtime.fegetround();callback=np.geterrcall();flags=[]
    try:
        assert runtime.fesetround(mode)==0
        with np.errstate(all='call'):
            np.seterrcall(lambda message,status:flags.append(status))
            if provider is None:
                output=getattr(np,operation)(data)
                status=flags[0] if flags else 0
            else:
                output,event=provider(data,operation,source_mode=source_mode);status=event[1]
            result=dict(bits=output.tobytes().hex(),flags=status,rounding=runtime.fegetround())
        return result
    finally:
        runtime.fesetround(before);np.seterrcall(callback)


def main():
    parser=argparse.ArgumentParser();parser.add_argument('mode',choices=['capture','check']);parser.add_argument('--baseline',action='store_true');args=parser.parse_args()
    fixture=FIXTURE.with_name('natural-log-system-rounding.json') if args.baseline else FIXTURE
    if args.mode=='capture':
        rows=[]
        for dtype in (['float32'] if args.baseline else ['float16','float32','float64']):
            bits=np.array([0.,-0.,1.,-1.,.5,1.125,2.,3.,10.,np.inf,np.nan,np.finfo(dtype).smallest_subnormal,np.finfo(dtype).max],dtype=dtype).view('u'+str(np.dtype(dtype).itemsize)).tolist()
            bits += [{'float16':0x7c01,'float32':0x7f800001,'float64':0x7ff0000000000001}[dtype]]
            for mode in [0,256,512,768]:
                for operation in ['log']:
                    for value in bits:
                        case=dict(mode=mode,dtype=dtype,operation=operation,bits=value,source_mode='numpy_fma32' if dtype=='float32' and not args.baseline else 'system')
                        rows.append(dict(case=case,expected=execute(**case)))
        fixture.write_text(json.dumps(rows,indent=2)+'\n',encoding='utf-8',newline='\n');print('captured',len(rows));return
    from matplotlib_gx import _native
    bad=[];rows=json.loads(fixture.read_text())
    for row in rows:
        actual=execute(**row['case'],provider=_native.numeric_unary)
        if actual!=row['expected']:bad.append(dict(case=row['case'],actual=actual,expected=row['expected']))
    print(json.dumps(dict(cases=len(rows),failures=len(bad),examples=bad[:4]),indent=2))
    if bad:raise SystemExit(1)


if __name__=='__main__':main()
