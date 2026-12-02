"""Independent plain Asinh operation values, payloads, messages, and callbacks."""
import argparse
import json
from pathlib import Path
import warnings
import numpy as np
from matplotlib import scale
ROOT=Path(__file__).resolve().parents[1]
FIXTURE=ROOT/'tests/fixtures/scale-stages.json'

def input_array(dtype,profile,layout):
    dtype=np.dtype(dtype)
    if dtype.kind=='f':
        values=np.array([.25,2.,-3.,0.],dtype=dtype)
        if profile=='extreme':
            info=np.finfo(dtype);values=np.array([info.max,info.smallest_subnormal,np.inf,np.nan],dtype=dtype)
            values.view('u'+str(dtype.itemsize))[-1]={2:0x7c01,4:0x7f800001,8:0x7ff0000000000001}[dtype.itemsize]
    else:
        values=np.array([0,1,2,3] if dtype.kind!='b' else [0,1,0,1],dtype=dtype)
        if profile=='extreme' and dtype.kind!='b':values[-1]=np.iinfo(dtype).max
    if layout=='scalar':return values[:1].reshape(())
    if layout=='scalar_last':return values[-1:].reshape(())
    if layout=='numpy_scalar':return values[-1]
    if layout=='strided':return values[::-1]
    if layout=='matrix':return values.reshape(2,2).T
    if layout=='empty':return values[:0]
    return values

def width(kind):
    return {'float':lambda:2.,'large':lambda:1e300,'int':lambda:2,
            'f16':lambda:np.float16(2),'f32':lambda:np.float32(2),'f64':lambda:np.float64(2),
            'a16':lambda:np.array(2,dtype='f2'),'a64':lambda:np.array(2.),'v64':lambda:np.array([2.])}[kind]()

def execute(case,provider=None):
    values=input_array(case['dtype'],case['profile'],case['layout'])
    transform=(scale.InvertedAsinhTransform if case['inverse'] else scale.AsinhTransform)(width(case['width']))
    events=[]; previous=np.geterrcall(); result=None
    try:
        with warnings.catch_warnings(record=True) as caught, np.errstate(all='warn'):
            warnings.simplefilter('always')
            result=transform.transform_non_affine(values) if provider is None else provider(transform,values,inverse=case['inverse'])
            events=[str(w.message) for w in caught]
        result_array=np.asarray(result)
        return dict(shape=list(result_array.shape),dtype=str(result_array.dtype),bits=result_array.tobytes().hex(),scalar=isinstance(result,np.generic),events=events)
    except Exception as error:
        return dict(error=type(error).__name__,message=str(error),events=events)
    finally:np.seterrcall(previous)

def main():
    parser=argparse.ArgumentParser();parser.add_argument('mode',choices=['capture','check']);args=parser.parse_args()
    if args.mode=='capture':
        rows=[]
        for dtype in ['float16','float32','float64','int8','int64','uint64','bool']:
            for profile in ['normal','extreme']:
                for layout in ['scalar','scalar_last','numpy_scalar','vector','strided','matrix','empty']:
                    for w in ['float','large','int','f16','f32','f64','a16','a64','v64']:
                        for inverse in [False,True]:
                            case=dict(dtype=dtype,profile=profile,layout=layout,width=w,inverse=inverse)
                            rows.append(dict(case=case,expected=execute(case)))
        FIXTURE.write_text(json.dumps(rows,indent=2)+'\n',encoding='utf-8',newline='\n');print('captured',len(rows));return
    from matplotlib_gx.frontend.scale_stages import asinh
    rows=json.loads(FIXTURE.read_text(encoding='utf-8'));failures=[]
    for row in rows:
        actual=execute(row['case'],asinh)
        if actual!=row['expected']:failures.append(dict(case=row['case'],actual=actual,expected=row['expected']))
    print(json.dumps(dict(cases=len(rows),failures=len(failures),examples=failures[:8]),indent=2))
    if failures:raise SystemExit(1)
if __name__=='__main__':main()
