"""Independent natural-log source modes, including full half storage."""
import argparse
import hashlib
import json
from pathlib import Path
import struct
import numpy as np
ROOT=Path(__file__).resolve().parents[1]


def cases(precision):
    uint=np.dtype('u'+str(precision//8));dtype=np.dtype('f'+str(precision//8))
    if precision==16:return np.arange(65536,dtype=uint)
    rng=np.random.default_rng(0xF32F1 if precision==32 else 0xF64F1)
    random=rng.integers(0,np.iinfo(uint).max,size=65536 if precision==32 else 16384,dtype=uint)
    normal=np.array([0.,-0.,1.,-1.,2.,3.,10.,np.inf,-np.inf,np.nan,np.finfo(dtype).tiny,np.finfo(dtype).smallest_subnormal,np.finfo(dtype).max],dtype=dtype).view(uint)
    signaling=np.array([0x7f800001,0xff800001] if precision==32 else [0x7ff0000000000001,0xfff0000000000001],dtype=uint)
    one=0x3f800000 if precision==32 else 0x3ff0000000000000
    near=np.arange(one-4096,one+4097,dtype=uint)
    return np.unique(np.concatenate([random,normal,signaling,near]))


def main():
    parser=argparse.ArgumentParser();parser.add_argument('mode',choices=['capture','check']);parser.add_argument('--baseline',action='store_true');args=parser.parse_args()
    name='natural_log_system_reference.bin' if args.baseline else 'natural_log_reference.bin'
    fixture=ROOT/'src-core/gx-engine/src/numeric/transcendental'/name
    if args.mode=='capture':
        dispatch=np._core._multiarray_umath.__cpu_targets_info__['log']['ff']['current']
        assert dispatch==('baseline(X86_V2)' if args.baseline else 'X86_V3'),dispatch
        result=bytearray();old=np.geterrcall();flags=[0]
        try:
            with np.errstate(all='call'):
                np.seterrcall(lambda m,f:flags.__setitem__(0,flags[0]|f))
                for precision in ([32] if args.baseline else [16,32,64]):
                    uint=np.dtype('u'+str(precision//8));dtype=np.dtype('f'+str(precision//8))
                    source_mode=int(precision==32 and not args.baseline)
                    for word in cases(precision):
                        data=np.array([word],dtype=uint).view(dtype);flags[0]=0
                        output=np.log(data)
                        result.extend(struct.pack('<BBQQB',precision,source_mode,int(word),int(output.view(uint)[0]),flags[0]))
        finally:np.seterrcall(old)
        fixture.write_bytes(result)
        if not args.baseline:
            fma=bytearray()
            for precision,mode,word,output,status in struct.iter_unpack('<BBQQB',result):
                if precision==32 and mode==1:fma.extend(struct.pack('<IIB',word,output,status))
            (ROOT/'src-core/gx-numeric-runtime/tests/numpy_log_fma_reference.bin').write_bytes(fma)
            (ROOT/'reports/native-numpy-log-fma-oracle.json').write_text(json.dumps(dict(cases=len(fma)//9,sha256=hashlib.sha256(fma).hexdigest(),numpy=np.__version__),indent=2)+'\n',encoding='utf-8',newline='\n')
        report=dict(cases=len(result)//19,sha256=hashlib.sha256(result).hexdigest(),numpy=np.__version__,dispatch=dispatch)
        (ROOT/'reports'/('native-'+name+'.json')).write_text(json.dumps(report,indent=2)+'\n',encoding='utf-8',newline='\n')
        print(json.dumps(report));return
    from matplotlib_gx import _native
    rows=list(struct.iter_unpack('<BBQQB',fixture.read_bytes()));bad=[];layouts=0
    for precision in [16,32,64]:
        group=[r for r in rows if r[0]==precision]
        if not group:continue
        uint=np.dtype('u'+str(precision//8));dtype=np.dtype('f'+str(precision//8))
        data=np.array([r[2] for r in group],dtype=uint).view(dtype);expected=np.array([r[3] for r in group],dtype=uint)
        for step in [1,2,-1]:
            layouts+=1
            actual,event=_native.numeric_unary(data[::step],'log',source_mode='numpy_fma32' if group[0][1] else 'system')
            flags=0
            for row in group[::step]:flags|=row[4]
            differences=np.flatnonzero(actual.view(uint)!=expected[::step])
            if len(differences) or flags!=event[1]:bad.append(dict(precision=precision,step=step,values=len(differences),flags=[event[1],flags],examples=differences[:5].tolist()))
    print(json.dumps(dict(cases=len(rows),layouts=layouts,failures=bad),indent=2))
    if bad:raise SystemExit(1)


if __name__=='__main__':main()
