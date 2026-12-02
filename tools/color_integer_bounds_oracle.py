"""Official PowerNorm integer-bound and scalar-subtraction references."""
from pathlib import Path
import json,warnings
import numpy as np
from matplotlib.colors import PowerNorm


def encoded(value):
    data=np.asarray(np.ma.getdata(value))
    return dict(dtype=str(data.dtype),shape=list(data.shape),values=data.tolist(),mask=np.ma.getmaskarray(value).tolist())


def run(spec, call=None):
    dtype=spec['bounds']
    info=np.iinfo(dtype)
    low,high=(0,2) if spec['range']=='ordinary' else (int(info.min),int(info.max)) if spec['range']=='full' else (int(info.max)-2,int(info.max))
    constructor=(lambda x:np.array(x,dtype=dtype)) if spec['kind']=='0d' else np.dtype(dtype).type
    norm=PowerNorm(2.,vmin=constructor(low),vmax=constructor(high))
    value=np.array([.25,.5,1],dtype=spec['dtype'])
    result={}
    with warnings.catch_warnings(record=True) as records,np.errstate(all=spec['policy']):
        warnings.simplefilter('always')
        try:
            if call is None: out=norm.inverse(value) if spec['inverse'] else norm(value)
            else:out=call(norm,value,spec['inverse'])
            result['output']=encoded(out)
        except Exception as exc:result['error']=[type(exc).__name__,str(exc)]
        result['warnings']=[[type(w.message).__name__,str(w.message)] for w in records]
    return result


if __name__=='__main__':
    import matplotlib
    assert matplotlib.__version__=='3.11.2'
    cases=[]
    for bounds in ('int8','uint8','int16','uint16','int32','uint32','int64','uint64'):
        for kind in ('scalar','0d'):
            for range_ in ('ordinary','full','near_max'):
                for dtype in ('float16','float32','float64'):
                    for inverse in (False,True):
                        for policy in ('ignore','warn','raise'):
                            spec=dict(bounds=bounds,kind=kind,range=range_,dtype=dtype,inverse=inverse,policy=policy)
                            cases.append(dict(spec=spec,expected=run(spec)))
    Path('tests/fixtures/color-integer-bounds.json').write_text(json.dumps(cases,indent=2,allow_nan=True)+'\n',encoding='utf8',newline='\n')
    print('captured',len(cases))
