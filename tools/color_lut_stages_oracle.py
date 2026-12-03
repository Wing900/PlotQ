"""Pinned segmented LUT initialization, raw gamma and callback source references."""
from pathlib import Path
import json,warnings
import numpy as np
from matplotlib.colors import LinearSegmentedColormap


def encoded(value):
    a=np.asarray(value)
    return dict(dtype=str(a.dtype),shape=list(a.shape),bits=a.tobytes().hex(),values=a.tolist())


def gamma(spec):
    value={'one':1.,'zero':0.,'negative':-1.,'nan':np.nan,'infinity':np.inf,'huge_int':10**1000,'typed':np.float32(.5),'array':np.array(.5),'row':np.full((1,5),.5),'column':np.full((2,1),.5),'cube':np.full((1,1,1),.5),'signaling':np.asarray(0x7f800123,dtype=np.uint32).view(np.float32)[()]} [spec]
    return value


def run(spec, initialize=None):
    dtype=spec['dtype']; events=[];calls=[]
    values=np.array([[0,0,0],[.25,.1,.8],[1,1,1]],dtype=dtype)
    if spec['kind']=='extreme':
        values[1,1:]=[np.finfo(dtype).max,-np.finfo(dtype).max]
    if spec['kind'] in ('signaling','signaling_y1','callback_cast_policy'):
        values.view({'float16':np.uint16,'float32':np.uint32,'float64':np.uint64}[dtype])[1,1 if spec['kind']=='signaling' else 2]={'float16':0x7c01,'float32':0x7f800001,'float64':0x7ff0000000000001}[dtype]
    if spec['kind']=='complex_values':values[1,1:]=[.2+.3j,.8-.25j]
    if spec['kind']=='complex_coordinates':values[1,0]=.25+.125j
    if spec['kind'].startswith('complex_snan_'):
        component=np.uint32 if dtype=='complex64' else np.uint64
        storage=values.view(component)
        location={'complex_snan_y0':(1,2),'complex_snan_y1':(1,4),'complex_snan_x':(1,0),'complex_snan_endpoint':(0,0)}[spec['kind']]
        storage[location]=0x7f800123 if dtype=='complex64' else 0x7ff0000000000123
    segments={name:values for name in ('red','green','blue')}
    cm=LinearSegmentedColormap('source',segments,N=spec['count'],gamma=gamma(spec['gamma']))
    if spec['kind'] in ('callable','complex_callable','callback_row','callback_column','callback_cube','callback_gamma','callback_count'):
        def red(positions):
            calls.append(['red',encoded(positions)])
            if spec['kind']=='callback_gamma':cm._gamma=2.
            if spec['kind']=='callback_count':cm.N=2
            if spec['kind']=='callback_row':return positions.reshape(1,-1)
            if spec['kind']=='callback_column':return positions.reshape(-1,1)
            if spec['kind']=='callback_cube':return positions.reshape(1,1,-1)
            return positions.astype(dtype)+.25j if spec['kind']=='complex_callable' else positions
        def green(positions):
            calls.append(['green',encoded(positions)])
            return positions
        segments.update(red=red,green=green,blue=lambda positions:positions)
    def callback(message,flags):
        events.append([message,flags,np.geterr(),cm._isinit,hasattr(cm,'_lut')])
        if spec['kind']=='callback_cast_policy' and len(events)==2:np.seterr(all='raise')
    previous=np.geterrcall();np.seterrcall(callback)
    result={}
    try:
        with warnings.catch_warnings(record=True) as records,np.errstate(all=spec['policy']):
            warnings.simplefilter('always')
            try:
                if initialize is None:cm._init()
                else:initialize(cm)
            except Exception as exc:result['error']=[type(exc).__name__,str(exc)]
            result['warnings']=[[type(w.message).__name__,str(w.message)] for w in records]
    finally:np.seterrcall(previous)
    result.update(events=events,calls=calls,inited=cm._isinit,has_lut=hasattr(cm,'_lut'))
    if hasattr(cm,'_lut'):result['lut']=encoded(cm._lut)
    return result


if __name__=='__main__':
    import matplotlib
    assert matplotlib.__version__=='3.11.2'
    cases=[]
    for dtype in ('float16','float32','float64'):
        for count in (-4,-3,-1,0,1,2,5):
            for gamma_name in ('one','zero','negative','nan','infinity','huge_int','typed','array','signaling'):
                for kind in ('segments','callable'):
                    for policy in ('ignore','warn','raise','call'):
                        spec=dict(dtype=dtype,count=count,gamma=gamma_name,kind=kind,policy=policy)
                        cases.append(dict(spec=spec,expected=run(spec)))
    for dtype in ('float16','float32','float64'):
        for kind in ('extreme','signaling','signaling_y1','callback_cast_policy','callback_gamma','callback_count'):
            for policy in ('ignore','warn','raise','call'):
                spec=dict(dtype=dtype,count=5,gamma='one',kind=kind,policy=policy)
                cases.append(dict(spec=spec,expected=run(spec)))
    for dtype in ('bool','int8','uint8','int16','uint16','int32','uint32','int64','uint64'):
        for count in (0,1,2,5,129):
            for policy in ('ignore','warn','raise','call'):
                spec=dict(dtype=dtype,count=count,gamma='one',kind='segments',policy=policy)
                cases.append(dict(spec=spec,expected=run(spec)))
    for dtype in ('complex64','complex128'):
        for count in (0,1,2,5):
            for kind in ('segments','complex_values','complex_coordinates','complex_callable','complex_snan_y0','complex_snan_y1','complex_snan_x','complex_snan_endpoint'):
                for policy in ('ignore','warn','raise','call'):
                    spec=dict(dtype=dtype,count=count,gamma='one',kind=kind,policy=policy)
                    cases.append(dict(spec=spec,expected=run(spec)))
    for count in (0,1,2,5):
        for kind in ('callback_row','callback_column','callback_cube'):
            for policy in ('ignore','warn','raise','call'):
                spec=dict(dtype='float64',count=count,gamma='one',kind=kind,policy=policy)
                cases.append(dict(spec=spec,expected=run(spec)))
    for count in (1,5):
        for gamma_name in ('row','column','cube'):
            for kind in ('segments','callable'):
                for policy in ('ignore','warn','raise','call'):
                    spec=dict(dtype='float64',count=count,gamma=gamma_name,kind=kind,policy=policy)
                    cases.append(dict(spec=spec,expected=run(spec)))
    Path('tests/fixtures/color-lut-stages.json').write_text(json.dumps(cases,indent=2,allow_nan=True)+'\n',encoding='utf8',newline='\n')
    print('captured',len(cases),'segmented LUT source cases')
