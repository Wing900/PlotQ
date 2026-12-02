"""Freeze NumPy cast/ufunc policy and mutable-operand stage boundaries."""
import argparse
import json
from pathlib import Path
import numpy as np
from matplotlib import scale
ROOT=Path(__file__).resolve().parents[1]
FIXTURE=ROOT/'tests/fixtures/masked-scale-stage-callbacks.json'

def execute(case,provider=None):
    n=case['size']; weak=case['kind']=='weak'
    dtype='f2' if weak else 'f4'
    values=np.full(n,np.finfo(dtype).max,dtype=dtype)
    values.view('u2' if weak else 'u4')[-1]=0x7c01 if weak else 0x7f800001
    if case['matrix']:values=values.reshape(1,n)
    values=np.ma.array(values,mask=np.zeros(values.shape,dtype=bool))
    width=1e300 if weak else np.array(1e-300)
    transform=(scale.InvertedAsinhTransform if case['inverse'] else scale.AsinhTransform)(width)
    events=[];old_callback=np.geterrcall();old_size=np.getbufsize();result=None;error=None;count=0
    def replacement(message,flags):events.append(['replacement',message,flags,np.geterr()])
    def callback(message,flags):
        nonlocal count
        events.append(['callback',message,flags,np.geterr()]);count+=1
        if count!=1:return
        if case['action']=='policy':np.seterr(all='ignore')
        if case['action']=='replace':np.seterr(all='ignore');np.seterrcall(replacement)
        if case['action']=='array':values.data[...] = 0
        if case['action']=='mask':values.mask[...] = True
        if case['action']=='width':
            if weak: transform.linear_width=2.
            else: width[...] = 2
        if case['action']=='buffer':np.setbufsize(32)
        if case['action']=='raise':raise RuntimeError('stop source stage')
    try:
        with np.errstate(all='call'):
            np.setbufsize(16);np.seterrcall(callback)
            try:
                result=transform.transform_non_affine(values) if provider is None else provider(transform,values,inverse=case['inverse'])
            except Exception as exception:error=[type(exception).__name__,str(exception)]
            final_policy=np.geterr()
    finally:
        np.seterrcall(old_callback);np.setbufsize(old_size)
    output=None if result is None else dict(shape=list(np.shape(result)),dtype=str(np.asarray(result).dtype),bits=np.asarray(result).tobytes().hex(),mask=np.ma.getmaskarray(result).tolist(),type=type(result).__name__)
    return dict(events=events,result=output,error=error,policy=final_policy,width=np.asarray(width).tobytes().hex(),current_width=np.asarray(transform.linear_width).tobytes().hex(),input=np.asarray(values).tobytes().hex())

def main():
    parser=argparse.ArgumentParser();parser.add_argument('mode',choices=['capture','check']);args=parser.parse_args()
    if args.mode=='capture':
        cases=[dict(kind=kind,size=size,matrix=matrix,inverse=inverse,action=action)
               for kind in ['strong','weak'] for size in [16,17] for matrix in [False,True] for inverse in [False,True]
               for action in ['policy','replace','array','mask','width','buffer','raise']]
        FIXTURE.write_text(json.dumps([dict(case=c,expected=execute(c)) for c in cases],indent=2)+'\n',encoding='utf-8',newline='\n');print('captured',len(cases));return
    from matplotlib_gx.frontend.scale_stages import asinh
    cases=json.loads(FIXTURE.read_text(encoding='utf-8'));failures=[]
    for entry in cases:
        actual=execute(entry['case'],asinh)
        if actual!=entry['expected']:failures.append(dict(case=entry['case'],actual=actual,expected=entry['expected']))
    print(json.dumps(dict(cases=len(cases),failures=len(failures),examples=failures[:4]),indent=2))
    if failures:raise SystemExit(1)
if __name__=='__main__':main()
