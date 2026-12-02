"""Frozen official MaskedArray Asinh source stages and storage semantics."""
import argparse
import json
import warnings
from pathlib import Path
import numpy as np
from matplotlib import scale
FIXTURE=Path(__file__).resolve().parents[1]/'tests/fixtures/masked-asinh.json'


def execute(case, provider=None):
    dtype=np.dtype(case['dtype'])
    data=np.array([.25,0,2,-3] if dtype.kind=='f' else [0,1,2,3],dtype=dtype)
    if case['extreme'] and dtype.kind=='f':
        data=np.array([np.finfo(dtype).max,np.inf,np.nan,np.finfo(dtype).smallest_subnormal],dtype=dtype)
        data.view('u'+str(dtype.itemsize))[2]={2:0x7c01,4:0x7f800001,8:0x7ff0000000000001}[dtype.itemsize]
    elif case['extreme'] and dtype.kind!='b':
        data=np.array([np.iinfo(dtype).min,0,1,np.iinfo(dtype).max],dtype=dtype)
    if case['shape']=='scalar':data=data[2:3].reshape(())
    elif case['shape']=='matrix':data=data.reshape(2,2).T
    elif case['shape']=='empty':data=data[:0]
    if case['mask']=='none': mask=np.ma.nomask
    elif case['mask']=='all': mask=np.ones(data.shape,dtype=bool)
    else:
        mask=np.zeros(data.shape,dtype=bool);mask.flat[::2]=True
    values=np.ma.array(data,mask=mask,fill_value=7,hard_mask=case['hard'])
    width={'float':lambda:2.,'large':lambda:1e300,'tiny':lambda:1e-300,'f32':lambda:np.float32(2),'f64':lambda:np.float64(2),'f16':lambda:np.float16(2),
           'array':lambda:np.array(2.),'masked':lambda:np.ma.array(2.,mask=False),
           'masked_true':lambda:np.ma.array(2.,mask=True)}[case['width']]()
    t=(scale.InvertedAsinhTransform if case['inverse'] else scale.AsinhTransform)(width)
    if case.get('plain'):values=data
    previous=np.geterrcall();events=[];result=None;error=None
    try:
        with warnings.catch_warnings(record=True) as caught,np.errstate(all='warn'):
            warnings.simplefilter('always')
            try:result=(t.transform(values) if case.get('full') else t.transform_non_affine(values)) if provider is None else provider(t,values,inverse=case['inverse'])
            except Exception as failure:error=[type(failure).__name__,str(failure)]
            events=[str(w.message) for w in caught]
    finally:np.seterrcall(previous)
    if error:return dict(error=error,events=events)
    raw=np.asarray(np.ma.getdata(result))
    return dict(events=events,dtype=str(raw.dtype),shape=list(raw.shape),bits=raw.tobytes().hex(),
                mask=np.ma.getmaskarray(result).tolist(),nomask=np.ma.getmask(result) is np.ma.nomask,
                type=type(result).__name__,masked=result is np.ma.masked,
                fill=str(getattr(result,'fill_value',None)),hard=getattr(result,'hardmask',None),shared=getattr(result,'_sharedmask',None))


def main():
    parser=argparse.ArgumentParser();parser.add_argument('mode',choices=['capture','check']);args=parser.parse_args()
    if args.mode=='capture':
        rows=[]
        for dtype in ['float16','float32','float64','int8','int64','uint64','bool']:
            for extreme in [False,True]:
                for shape in ['vector','scalar','matrix','empty']:
                    for mask in ['none','partial','all']:
                        for width in ['float','large','tiny','f16','f32','f64','array','masked','masked_true']:
                            for inverse in [False,True]:
                                case=dict(dtype=dtype,extreme=extreme,shape=shape,mask=mask,width=width,inverse=inverse,hard=mask=='all')
                                rows.append(dict(case=case,expected=execute(case)))
                                if width in ('masked','masked_true'):
                                    case=dict(case,plain=True)
                                    rows.append(dict(case=case,expected=execute(case)))
        rows += [dict(case=dict(row['case'],full=True),expected=execute(dict(row['case'],full=True))) for row in list(rows)]
        FIXTURE.write_text(json.dumps(rows,indent=2)+'\n',encoding='utf-8',newline='\n');print('captured',len(rows));return
    from matplotlib_gx.frontend.scale_stages import asinh
    from matplotlib_gx.frontend.scale_transforms import apply
    rows=json.loads(FIXTURE.read_text());failed=[]
    for row in rows:
        actual=execute(row['case'],(lambda t,v,**kwargs:apply(t,v)) if row['case'].get('full') else asinh)
        if actual!=row['expected']:failed.append(dict(case=row['case'],actual=actual,expected=row['expected']))
    print(json.dumps(dict(cases=len(rows),failures=len(failed),examples=failed[:5]),indent=2))
    if failed:raise SystemExit(1)
if __name__=='__main__':main()
