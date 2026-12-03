"""Pinned direct lookup-table return dtype, rank, storage and failure boundaries."""
from pathlib import Path
import json,warnings
import numpy as np
from matplotlib.colors import _create_lookup_table


def encoded(value):
    result_type=type(value).__name__
    value=np.asarray(value)
    return dict(type=result_type,dtype=str(value.dtype),shape=list(value.shape),bits=value.tobytes().hex())


def run(spec,lookup=None):
    dtype=spec['dtype'];kind=spec['kind'];events=[];calls=[]
    data=np.array([[0,0,0],[.25,.1,.8],[1,1,1]],dtype=dtype)
    if kind=='complex':data[1,1:]=[.2+.3j,.8-.25j]
    if kind=='endian':data=data.astype(data.dtype.newbyteorder('>'))
    if kind=='callable':
        def callback(positions):
            calls.append(encoded(positions));return positions
        data=callback
    if kind=='scalar':data=lambda positions:np.asarray(.25,dtype=dtype)
    if kind=='masked':data=lambda positions:np.ma.array(positions.astype(dtype),mask=True)
    if kind=='masked_snan':
        def masked(positions):
            values=positions.astype(dtype)
            if values.size and values.dtype.kind=='f':
                values.view({'float16':np.uint16,'float32':np.uint32,'float64':np.uint64}[dtype]).flat[0]={'float16':0x7c01,'float32':0x7f800123,'float64':0x7ff0000000000123}[dtype]
            return np.ma.array(values,mask=True)
        data=masked
    gamma={'one':1.,'row':np.full((1,5),.5),'column':np.full((2,1),.5),'huge':10**1000,'complex':.5+.2j,'complex64':np.complex64(.5+.2j),'complex_column':np.full((2,1),.5+.2j)}[spec['gamma']]
    result={}
    def diagnostic(message,flags):events.append([message,flags,np.geterr()])
    with warnings.catch_warnings(record=True) as records,np.errstate(all=spec['policy'],call=diagnostic):
        warnings.simplefilter('always')
        try:result['value']=encoded((lookup or _create_lookup_table)(spec['count'],data,gamma))
        except Exception as exc:result['error']=[type(exc).__name__,str(exc)]
        result['warnings']=[[type(w.message).__name__,str(w.message)] for w in records]
    result.update(events=events,calls=calls)
    return result


if __name__=='__main__':
    import matplotlib
    assert matplotlib.__version__=='3.11.2'
    cases=[]
    for dtype in ('bool','int8','uint64','float16','float32','float64','complex64','complex128'):
        for count in (-1,0,1,2,5,1.0,2.0):
            for kind in ('segments','endian','callable','scalar','masked','masked_snan'):
                for gamma in ('one','row','column','huge','complex','complex64','complex_column'):
                    for policy in ('warn','raise'):
                        spec=dict(dtype=dtype,count=count,kind=kind,gamma=gamma,policy=policy)
                        cases.append(dict(spec=spec,expected=run(spec)))
    Path('tests/fixtures/color-lookup-query.json').write_text(json.dumps(cases,indent=2,allow_nan=True)+'\n',newline='\n')
    print(len(cases))
