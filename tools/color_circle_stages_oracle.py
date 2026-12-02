"""Independent masked circular-domain operation ordering and policy capture."""
from pathlib import Path
import json,warnings
import numpy as np
from matplotlib.colors import BivarColormapFromImage


def encoded(value):
    a=np.asarray(np.ma.getdata(value))
    return dict(dtype=str(a.dtype),shape=list(a.shape),values=a.tolist(),mask=np.ma.getmaskarray(value).tolist(),nomask=np.ma.getmask(value) is np.ma.nomask, bits=a.view(np.dtype(f"u{a.dtype.itemsize}").newbyteorder(a.dtype.byteorder)).tolist())


def run(spec, clip=None):
    dtype,kind,dimension=spec['dtype'],spec['kind'],spec['dimension']
    raw=[.5,.9,-1.]
    if kind=='overflow':raw=[np.finfo(dtype).max,.5,-np.finfo(dtype).max]
    if kind=='nonfinite':raw=[np.inf,np.nan,-np.inf]
    shape=() if dimension==0 else (3,) if dimension==1 else (1,3)
    x=np.ma.array(raw[0] if dimension==0 else np.array(raw).reshape(shape),dtype=dtype)
    y=np.ma.array(.9 if dimension==0 else np.full(shape,.9),dtype=dtype)
    if kind=='snan':
        unsigned,bit = {'float16':('uint16',0x7c01),'float32':('uint32',0x7f800001),'float64':('uint64',0x7ff0000000000001)}[dtype]
        x.data.view(unsigned).flat[0]=bit
    if kind in ('masked','hardmasked'):
        x.mask=True if dimension==0 else np.array([True,False,True]).reshape(shape)
    if kind=='hardmasked':x.harden_mask()
    layout=spec.get('layout')
    if layout=='empty':
        x=np.ma.array(np.empty((2,0),dtype=dtype));y=np.ma.array(np.empty((2,0),dtype=dtype))
    elif layout=='strided':
        x=np.ma.array(np.repeat(x.data,2)[::2],mask=np.ma.getmaskarray(x))
        y=np.ma.array(np.repeat(y.data,2)[::2],mask=np.ma.getmaskarray(y))
    elif layout=='endian':
        x=x.astype(np.dtype(dtype).newbyteorder('>'));y=y.astype(np.dtype(dtype).newbyteorder('>'))
    elif layout=='broadcast':
        x=np.ma.array([[.1],[.9]],dtype=dtype);y=np.ma.array([[.1,.9]],dtype=dtype)
    elif layout=='mismatch':
        x=np.ma.array([.1,.9],dtype=dtype)
    elif layout=='mixed':
        y=y.astype('float32' if dtype=='float16' else 'float16')
    cm=BivarColormapFromImage(np.ones((3,3,4)),shape=spec['shape'])
    result={};events=[]
    def callback(message,flags):
        events.append([message,flags,encoded(x),encoded(y),np.geterr()])
        if spec.get('mutation'):
            x.data[...] = .25
            y.mask=True
    previous=np.geterrcall();np.seterrcall(callback)
    try:
        with warnings.catch_warnings(record=True) as records,np.errstate(all=spec['policy']):
            warnings.simplefilter('always')
            try:
                if clip is None:cm._clip((x,y))
                else:clip(cm,(x,y))
            except Exception as exc:result['error']=[type(exc).__name__,str(exc)]
            result['warnings']=[[type(w.message).__name__,str(w.message)] for w in records]
    finally:np.seterrcall(previous)
    result.update(first=encoded(x),second=encoded(y),events=events)
    return result

if __name__=='__main__':
    import matplotlib
    assert matplotlib.__version__=='3.11.2'
    cases=[]
    for dtype in ('float16','float32','float64'):
        for dimension in (0,1,2):
            for shape in ('circle','circleignore'):
                for kind in ('ordinary','overflow','nonfinite','masked','hardmasked','snan'):
                    for policy in ('ignore','warn','raise','call'):
                        spec=dict(dtype=dtype,dimension=dimension,shape=shape,kind=kind,policy=policy)
                        cases.append(dict(spec=spec,expected=run(spec)))
    for dtype in ('float16','float32','float64'):
        for shape in ('circle','circleignore'):
            for policy in ('ignore','warn','raise','call'):
                for layout in ('empty','strided','endian','broadcast','mismatch','mixed'):
                    spec=dict(dtype=dtype,dimension=1,shape=shape,kind='ordinary',policy=policy,layout=layout)
                    cases.append(dict(spec=spec,expected=run(spec)))
    for dimension in (0,1,2):
        spec=dict(dtype='float64',dimension=dimension,shape='circle',kind='overflow',policy='call',mutation=True)
        cases.append(dict(spec=spec,expected=run(spec)))
    spec=dict(dtype='float16',dimension=1,shape='circle',kind='overflow',policy='call',mutation=True)
    cases.append(dict(spec=spec,expected=run(spec)))
    Path('tests/fixtures/color-circle-stages.json').write_text(json.dumps(cases,indent=2,allow_nan=True)+'\n',encoding='utf8',newline='\n')
    print('captured',len(cases),'circle operation cases')
