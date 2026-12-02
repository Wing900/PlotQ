"""Independent NumPy floating-error policy and mutation ordering for color ops."""
from pathlib import Path
import json,warnings
import numpy as np
import matplotlib
from matplotlib import colors
assert matplotlib.__version__=='3.11.2'

class Component(colors.Colormap):
 def __init__(self,array):super().__init__('cached');self.array=array
 def _get_rgba_and_mask(self,value,**kw):return self.array,np.zeros(self.array.shape[:-1],dtype=bool)

def encode(a):return np.asarray(a).tolist()

cases=[]
for dtype in ['float16','float32','float64']:
 finfo=np.finfo(dtype)
 for kind in ['add_overflow','alpha_overflow','underflow','alpha_invalid','combined','cast_invalid','opacity_overflow','opacity_underflow','subtract_overflow']:
  for policy in ['ignore','warn','raise','call','log']:
   left=np.array([[.2,.3,.4,1]],dtype=dtype);right=np.array([[.1,.1,.1,1]],dtype=dtype)
   if kind=='add_overflow':left[0,:3]=finfo.max;right[0,:3]=finfo.max
   if kind=='alpha_overflow':left[0,3]=finfo.max;right[0,3]=finfo.max
   if kind=='underflow':left[0,3]=finfo.tiny;right[0,3]=finfo.tiny
   if kind=='alpha_invalid':left[0,3]=np.inf;right[0,3]=0
   if kind=='combined':left[0,:2]=[finfo.max,np.inf];right[0,:2]=[finfo.max,-np.inf]
   if kind=='cast_invalid':left[0,0]=np.nan
   alpha=None;clip=True;components=2;mode='sRGB_add'
   if kind=='opacity_overflow':left[0,3]=finfo.max;alpha=2.;clip=False
   if kind=='opacity_underflow':left[0,3]=finfo.tiny;alpha=float(finfo.tiny);clip=False
   if kind=='subtract_overflow':left[0,:3]=-finfo.max;right[0,:3]=0;components=33;mode='sRGB_sub'
   item=dict(dtype=dtype,kind=kind,policy=policy,left=encode(left),right=encode(right),alpha=alpha,clip=clip,components=components,mode=mode,events=[])
   class Log:
    def write(self,message):item['events'].append(['log',message])
   def callback(message,flags):item['events'].append(['call',message,flags])
   previous=np.geterrcall();np.seterrcall(Log() if policy=='log' else callback)
   try:
    with warnings.catch_warnings(record=True) as records,np.errstate(all=policy):
     warnings.simplefilter('always')
     cm=colors.MultivarColormap([Component(left)]+[Component(right)]*(components-1),mode)
     try:item['output']=encode(cm([np.array([0])]*components,alpha=alpha,clip=clip,bytes=kind=='cast_invalid'))
     except Exception as error:item['error']=[type(error).__name__,str(error)]
     item['warnings']=[[type(w.message).__name__,str(w.message)]for w in records]
   finally:np.seterrcall(previous)
   item['written']=encode(left)
   cases.append(item)
p=Path('tests/fixtures/color-diagnostics.json');p.write_text(json.dumps(cases,indent=2,allow_nan=True)+'\n',encoding='utf-8',newline='\n')
print('captured',len(cases),'color policy/mutation cases')
