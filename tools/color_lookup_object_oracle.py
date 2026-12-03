"""Object-loop LUT declarations: retain Python scalar types and explicit hooks."""
from pathlib import Path
import json,warnings
import numpy as np
from matplotlib.colors import _create_lookup_table

def encode(value):
    if isinstance(value,np.ndarray):
        return dict(dtype=str(value.dtype),shape=list(value.shape),items=[encode(v) for v in value.flat])
    if type(value).__name__=='Probe':return dict(type='Probe',value=repr(value.value))
    if isinstance(value,np.generic):
        return dict(type=type(value).__name__,bits=value.tobytes().hex())
    if type(value) in (float,complex):
        return dict(type=type(value).__name__,value=repr(value))
    return dict(type=type(value).__name__,value=str(value))

def run(spec,lookup=None):
    kind=spec['kind']; calls=[]
    class Probe:
        def __init__(self,value):self.value=value
        def __float__(self):calls.append(['float',repr(self.value)]);return float(self.value)
        def __repr__(self):return f'Probe({self.value!r})'
    import operator
    for name in ('add','sub','mul','truediv','pow','lt','le','gt','ge','eq','ne'):
        def method(self,other,_name=name,_reverse=False):
            value=other.value if type(other) is Probe else other
            calls.append([('r' if _reverse else '')+_name,repr(self.value),repr(value)])
            a,b=(value,self.value) if _reverse else (self.value,value)
            result=getattr(operator,_name)(a,b)
            return result if _name in ('lt','le','gt','ge','eq','ne') else Probe(result)
        setattr(Probe,'__'+name+'__',method)
        if name in ('add','sub','mul','truediv','pow'):
            def reverse(self,other,_method=method):return _method(self,other,_reverse=True)
            setattr(Probe,'__r'+name+'__',reverse)
    data=np.array([[0,0,0],[.5,.2,.8],[1,1,1]],dtype=object)
    if kind=='probe':data=np.array([[Probe(v) for v in row] for row in data],dtype=object)
    if kind.startswith('snan'):
        width=kind[4:];dtype=getattr(np,'float'+width);uint=getattr(np,'uint'+width)
        raw={'16':0x7c01,'32':0x7f800123,'64':0x7ff0000000000123}[width]
        data[1,1]=np.asarray(raw,dtype=uint).view(dtype)[()]
    if kind=='nan':data[1,1]=float('nan')
    if kind=='infinity':data[1,1]=float('inf')
    if kind=='huge':data[1,1]=10**1000
    if kind=='integers':data=np.array([[0,0,0],[0,2**100,2**100+1],[1,1,1]],dtype=object)
    if kind=='numpy':data=np.array([[0,0,0],[.5,np.float32(.2),np.float32(.8)],[1,1,1]],dtype=object)
    if kind=='complex':data[1,1:]=[.2+.3j,.8-.2j]
    if kind=='none':data[1,1]=None
    if kind=='string':data[1,1]='0.2'
    if kind=='callback':
        def callback(v):calls.append(encode(v));return v.astype(object)
        data=callback
    gamma={'float':.5,'object':np.array(.5,dtype=object),'int':2,'row':np.full((1,5),.5,dtype=object),'column':np.full((2,1),.5,dtype=object),'complex_object':np.array(.5+.2j,dtype=object),'huge_object':np.array(10**1000,dtype=object)}[spec['gamma']]
    result={}
    if spec.get('initialize'):
        from matplotlib.colors import LinearSegmentedColormap
        cm=LinearSegmentedColormap('object',dict(red=data,green=data,blue=data),N=spec['count'],gamma=gamma)
        initializer=lookup
        def lookup(count,data,gamma):
            try:
                if initializer is None:cm._init()
                else:initializer(cm)
                return cm._lut
            finally:result['state']=[cm._isinit,hasattr(cm,'_lut')]
    with warnings.catch_warnings(record=True) as records,np.errstate(all=spec['policy']):
        warnings.simplefilter('always')
        try:result['value']=encode((lookup or _create_lookup_table)(spec['count'],data,gamma))
        except Exception as exc:result['error']=[type(exc).__name__,str(exc)]
        result['warnings']=[[type(w.message).__name__,str(w.message)] for w in records]
    result['calls']=calls
    return result

if __name__=='__main__':
    import matplotlib
    assert matplotlib.__version__=='3.11.2'
    cases=[]
    for kind in ('floats','integers','numpy','complex','none','string','callback','probe','snan16','snan32','snan64','nan','infinity','huge'):
        for count in (0,1,2,5):
            for gamma in ('float','object','int','row','column','complex_object','huge_object'):
                for policy in ('ignore','warn','raise'):
                    spec=dict(kind=kind,count=count,gamma=gamma,policy=policy)
                    cases.append(dict(spec=spec,expected=run(spec)))
    Path('tests/fixtures/color-lookup-object.json').write_text(json.dumps(cases,indent=2)+'\n',newline='\n')
    initial=[]
    for case in cases:
        spec=dict(case['spec'],initialize=True)
        initial.append(dict(spec=spec,expected=run(spec)))
    Path('tests/fixtures/color-init-object.json').write_text(json.dumps(initial,indent=2)+'\n',newline='\n')
    print(len(cases),len(initial))
