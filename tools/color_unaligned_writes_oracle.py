"""Independent unaligned ndarray writeback and untouched signaling-NaN storage."""
from pathlib import Path
import json,warnings
import numpy as np
from matplotlib.colors import Normalize,BivarColormapFromImage


def unaligned(data,dtype,scalar=False):
    data=np.asarray(data,dtype=dtype)
    result=np.ndarray(data.shape,dtype=data.dtype,buffer=bytearray(data.nbytes+1),offset=1)
    result[...] = data
    assert not result.flags.aligned
    return result


def encoded(value):
    a=np.asarray(np.ma.getdata(value))
    return dict(dtype=str(a.dtype),shape=list(a.shape),values=a.tolist(),bits=a.view(f'u{a.dtype.itemsize}').tolist(),mask=np.ma.getmaskarray(value).tolist())


def run(spec, circle=None, linear=None):
    dtype=spec['dtype'];kind=spec['kind']
    data=unaligned(.5 if kind=='scalar_snan' else [.1,.5,1.5],dtype)
    if kind=='scalar_snan':
        dt,bits={'float16':('u2',0x7c01),'float32':('u4',0x7f800001),'float64':('u8',0x7ff0000000000001)}[dtype]
        data.view(dt)[...]=bits
    x=np.ma.array(data,copy=False)
    y=np.ma.array(unaligned(.5 if kind=='scalar_snan' else [.2,.5,.9],dtype),copy=False)
    result={};events=[]
    def callback(message,flags):events.append([message,flags,encoded(x),np.geterr()])
    previous=np.geterrcall();np.seterrcall(callback)
    try:
        with warnings.catch_warnings(record=True) as records,np.errstate(all=spec['policy']):
            warnings.simplefilter('always')
            try:
                if kind=='normalize':
                    class Direct(Normalize):
                        @staticmethod
                        def process_value(value):
                            if value is x:return x,False
                            return Normalize.process_value(value)
                    norm=Direct(0.,2.)
                    output=norm(x) if linear is None else linear(norm,x)
                    result['output']=encoded(output)
                else:
                    cmap=BivarColormapFromImage(np.ones((3,3,4)),shape='circle')
                    if circle is None:cmap._clip((x,y))
                    else:circle(cmap,(x,y))
            except Exception as exc:result['error']=[type(exc).__name__,str(exc)]
            result['warnings']=[[type(w.message).__name__,str(w.message)] for w in records]
    finally:np.seterrcall(previous)
    result.update(x=encoded(x),y=encoded(y),events=events,aligned=x.data.flags.aligned)
    return result

if __name__=='__main__':
    import matplotlib
    assert matplotlib.__version__=='3.11.2'
    cases=[]
    for dtype in ('float16','float32','float64'):
        for kind in ('ordinary','scalar_snan','normalize'):
            for policy in ('ignore','warn','raise','call'):
                spec=dict(dtype=dtype,kind=kind,policy=policy)
                cases.append(dict(spec=spec,expected=run(spec)))
    Path('tests/fixtures/color-unaligned-writes.json').write_text(json.dumps(cases,indent=2,allow_nan=True)+'\n',encoding='utf8',newline='\n')
    print('captured',len(cases),'unaligned write cases')
