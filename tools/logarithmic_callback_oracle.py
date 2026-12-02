"""Official inverse-binary logarithm callback and wrapping order."""
import argparse
import json
from pathlib import Path
import numpy as np
from matplotlib import scale
FIXTURE=Path(__file__).resolve().parents[1]/'tests/fixtures/logarithmic-callbacks.json'


def execute(case,provider=None):
    dtype=np.dtype(case['dtype'])
    values=np.array([np.finfo(dtype).max,-np.finfo(dtype).max,2.],dtype=dtype)
    if case['masked']:values=np.ma.array(values,mask=[False,True,False],fill_value=7.)
    transform=scale.InvertedLogTransform(2)
    events=[];old=np.geterrcall();result=None;error=None;calls=0
    def callback(message,flags):
        nonlocal calls
        events.append([message,flags,np.geterr()]);calls+=1
        if calls!=1:return
        if case['action']=='policy':np.seterr(all='ignore')
        if case['action']=='data':np.asarray(values)[...]=0
        if case['action']=='mask' and case['masked']:values.mask[...]=True
        if case['action']=='fill' and case['masked']:values.fill_value=11.
        if case['action']=='raise':raise RuntimeError('log callback stopped')
    try:
        with np.errstate(all='call'):
            np.seterrcall(callback)
            try:result=transform.transform(values) if provider is None else provider(transform,values)
            except Exception as failure:error=[type(failure).__name__,str(failure)]
            policy=np.geterr()
    finally:np.seterrcall(old)
    out=None if result is None else dict(bits=np.asarray(result).tobytes().hex(),mask=np.ma.getmaskarray(result).tolist(),fill=str(getattr(result,'fill_value',None)),type=type(result).__name__)
    return dict(events=events,error=error,result=out,policy=policy,input=np.asarray(values).tobytes().hex(),input_mask=np.ma.getmaskarray(values).tolist())


def main():
    parser=argparse.ArgumentParser();parser.add_argument('mode',choices=['capture','check']);args=parser.parse_args()
    if args.mode=='capture':
        rows=[]
        for dtype in ['float16','float32','float64']:
            for masked in [False,True]:
                for action in ['observe','policy','data','mask','fill','raise']:
                    case=dict(dtype=dtype,masked=masked,action=action);rows.append(dict(case=case,expected=execute(case)))
        FIXTURE.write_text(json.dumps(rows,indent=2)+'\n',encoding='utf-8',newline='\n');print('captured',len(rows));return
    from matplotlib_gx.frontend.scale_transforms import apply
    bad=[];rows=json.loads(FIXTURE.read_text())
    for row in rows:
        actual=execute(row['case'],apply)
        if actual!=row['expected']:bad.append(dict(case=row['case'],actual=actual,expected=row['expected']))
    print(json.dumps(dict(cases=len(rows),failures=len(bad),examples=bad[:3]),indent=2))
    if bad:raise SystemExit(1)


if __name__=='__main__':main()
