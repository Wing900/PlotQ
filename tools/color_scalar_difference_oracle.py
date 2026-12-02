"""Independent exact-Python and NumPy scalar/0D subtraction fixture."""
from pathlib import Path
import json,warnings
import numpy as np


def value(spec):
    dtype, raw, form=spec
    if dtype=='int':return int(raw)
    if dtype=='float':return float(raw)
    return np.array(raw,dtype=dtype) if form=='array' else np.dtype(dtype).type(raw)


def encode(value):
    array=np.asarray(value)
    return dict(dtype=str(array.dtype),value=array.item())


def run(spec, native=None):
    high,low=value(spec['high']),value(spec['low'])
    result={}
    with warnings.catch_warnings(record=True) as records,np.errstate(all=spec['policy']):
        warnings.simplefilter('always')
        try:
            if native is None: output=high-low
            else:output=native(high,low,not isinstance(high,np.ndarray) and not isinstance(low,np.ndarray))
            result['output']=encode(output)
        except Exception as exc:result['error']=[type(exc).__name__,str(exc)]
        result['warnings']=[[type(w.message).__name__,str(w.message)] for w in records]
    return result

if __name__=='__main__':
    pairs=[]
    for dtype in ('int8','uint8','int16','uint16','int32','uint32','int64','uint64'):
        info=np.iinfo(dtype)
        for form in ('scalar','array'):
            for high,low in [(int(info.max),int(info.min)),(int(info.min),int(info.max)),(2,1)]:
                pairs.append(([dtype,high,form],[dtype,low,form]))
            pairs.append(([dtype,2,form],['int',1,'scalar']))
            pairs.append((['int',1,'scalar'],[dtype,2,form]))
            pairs.append(([dtype,2,form],['int',int(info.max)+1,'scalar']))
    for dtype in ('float16','float32','float64'):
        for form in ('scalar','array'):
            pairs.append(([dtype,float(np.finfo(dtype).max),form],[dtype,-float(np.finfo(dtype).max),form]))
            pairs.append(([dtype,float('inf'),form],[dtype,float('inf'),form]))
    pairs.extend([(['float',1e308,'scalar'],['float',-1e308,'scalar']),(['float',float('inf'),'scalar'],['float',float('inf'),'scalar'])])
    for high,low in [(10**1000+1,10**1000),(-10**1000,10**1000),(2**64-1,-2**63),(0,0),(-129,-128)]:
        pairs.append((['int',high,'scalar'],['int',low,'scalar']))
    cases=[]
    for high,low in pairs:
        for policy in ('ignore','warn','raise'):
            spec=dict(high=high,low=low,policy=policy)
            cases.append(dict(spec=spec,expected=run(spec)))
    Path('tests/fixtures/color-scalar-difference.json').write_text(json.dumps(cases,indent=2,allow_nan=True)+'\n',encoding='utf8',newline='\n')
    print('captured',len(cases))
