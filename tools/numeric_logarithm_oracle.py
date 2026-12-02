"""Freeze exact baseline log2/log10 values/status before runtime adoption."""
import argparse
import hashlib
import json
from pathlib import Path
import struct
import numpy as np

ROOT=Path(__file__).resolve().parents[1]
FIXTURE=ROOT/'src-core/gx-engine/src/numeric/transcendental/log_cast_reference.bin'


def main():
    parser=argparse.ArgumentParser();parser.add_argument('mode',choices=['capture','check']);args=parser.parse_args()
    if args.mode=='capture':
        rows=bytearray();rng=np.random.default_rng(0xC3102);flags=[0]
        previous=np.geterrcall()
        try:
            with np.errstate(all='call'):
                np.seterrcall(lambda message,status:flags.__setitem__(0,flags[0]|status))
                for precision in [16,32,64]:
                    utype=np.dtype('u'+str(precision//8));dtype=np.dtype('f'+str(precision//8))
                    if precision==16:bits=np.arange(65536,dtype=utype)
                    else:
                        random=rng.integers(0,np.iinfo(utype).max,size=16384,dtype=utype)
                        special=np.array([0.,-0.,1.,-1.,2.,10.,np.inf,-np.inf,np.nan,np.finfo(dtype).tiny,np.finfo(dtype).smallest_subnormal,np.finfo(dtype).max],dtype=dtype).view(utype)
                        signaling=np.array([0x7f800001,0xff800001] if precision==32 else [0x7ff0000000000001,0xfff0000000000001],dtype=utype)
                        bits=np.concatenate([random,special,signaling])
                    for operation in [2,10]:
                        fn=np.log2 if operation==2 else np.log10
                        for word in bits:
                            value=np.array([word],dtype=utype).view(dtype)
                            flags[0]=0;output=fn(value)
                            rows.extend(struct.pack('<BBQQB',precision,operation,int(word),int(output.view(utype)[0]),flags[0]))
        finally:np.seterrcall(previous)
        FIXTURE.write_bytes(rows)
        report=dict(numpy=np.__version__,cases=len(rows)//19,sha256=hashlib.sha256(rows).hexdigest(),
                    dispatch={k:np._core._multiarray_umath.__cpu_targets_info__[k] for k in ['log','log2','log10','exp']})
        (ROOT/'reports/native-logarithm-runtime-oracle.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf-8',newline='\n')
        print(report['cases']);return
    from matplotlib_gx import _native
    rows=list(struct.iter_unpack('<BBQQB',FIXTURE.read_bytes()));failures=[]
    for precision in [16,32,64]:
        for operation in [2,10]:
            group=[r for r in rows if r[:2]==(precision,operation)]
            dtype=np.dtype('f'+str(precision//8));utype=np.dtype('u'+str(precision//8))
            source=np.array([r[2] for r in group],dtype=utype).view(dtype)
            expected=np.array([r[3] for r in group],dtype=utype)
            for stride in [1,2,-1]:
                data=source[::stride];reference=expected[::stride]
                result,event=_native.numeric_unary(data,'log2' if operation==2 else 'log10')
                difference=np.flatnonzero(result.view(utype)!=reference)
                status=0
                for row in group[::stride]:status|=row[4]
                if len(difference) or event[1]!=status:
                    failures.append(dict(precision=precision,operation=operation,stride=stride,values=len(difference),status=[event[1],status]))
    print(json.dumps(dict(cases=len(rows),layouts=18,failures=failures),indent=2))
    if failures:raise SystemExit(1)


if __name__=='__main__':main()
