"""Independent scalar colormap diagnostics and live-declaration callback oracle."""
from pathlib import Path
import json,warnings
import numpy as np
import matplotlib
from matplotlib import colors
assert matplotlib.__version__=='3.11.2'

def encode(a):return dict(dtype=str(np.asarray(a).dtype),shape=list(np.shape(a)),values=np.asarray(a).tolist())
result=[]
for dtype in ['float16','float32','float64']:
 for kind in ['zero_inf','scale_overflow','unused_lut_invalid','unused_lut_overflow','explicit_mask_nan','large_factor']:
  for policy in ['ignore','warn','raise','call','log']:
   cm=colors.ListedColormap([] if kind=='zero_inf' else ['red','blue']);cm._init()
   data=np.array([0.,.9],dtype=dtype);mask=[False,False];byte=False
   if kind=='zero_inf':data[0]=np.inf
   if kind=='scale_overflow':data[0]=np.finfo(dtype).max
   if kind=='unused_lut_invalid':cm._lut[0,0]=np.nan;data[:]=.9;byte=True
   if kind=='unused_lut_overflow':cm._lut[0,0]=np.finfo(float).max;data[:]=.9;byte=True
   if kind=='explicit_mask_nan':data[1]=np.nan;mask=[True,False]
   if kind=='large_factor':cm.N=65535
   value=np.ma.array(data,mask=mask)
   item=dict(dtype=dtype,kind=kind,policy=policy,events=[])
   def callback(message,flags):item['events'].append(['call',message,flags])
   class Log:
    def write(self,message):item['events'].append(['log',message])
   previous=np.geterrcall();np.seterrcall(Log() if policy=='log' else callback)
   try:
    with warnings.catch_warnings(record=True)as records,np.errstate(all=policy):
     warnings.simplefilter('always')
     try:
      rgba,bad=cm._get_rgba_and_mask(value,bytes=byte)
      item['output']=encode(rgba);item['mask']=np.asarray(bad).tolist()
     except Exception as e:item['error']=[type(e).__name__,str(e)]
     item['warnings']=[[type(w.message).__name__,str(w.message)]for w in records]
   finally:np.seterrcall(previous)
   result.append(item)
Path('tests/fixtures/color-lut-diagnostics.json').write_text(json.dumps(result,indent=2,allow_nan=True)+'\n',encoding='utf-8',newline='\n')
print('captured',len(result),'LUT policy cases')
