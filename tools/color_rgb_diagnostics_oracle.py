"""Independent Colorizer RGB error-policy, alpha-kind and mutable-input oracle."""
from pathlib import Path
import json,warnings
import numpy as np
import matplotlib
from matplotlib.colorizer import Colorizer
assert matplotlib.__version__=='3.11.2'

def encoded(value):
 a=np.asarray(np.ma.getdata(value));return dict(dtype=str(a.dtype),shape=list(a.shape),values=a.tolist(),mask=np.ma.getmaskarray(value).tolist(),masked=isinstance(value,np.ma.MaskedArray))
result=[]
for dtype in ['float16','float32','float64']:
 for channels in [3,4]:
  for masked in [False,True]:
   for policy in ['ignore','warn','raise','call','log']:
    data=np.array([[[np.finfo(dtype).max,.2,.3,1][:channels]]],dtype=dtype)
    if masked:data=np.ma.array(data,mask=np.array([[[True,False,False,False][:channels]]]))
    events=[]
    def callback(message,flags):events.append(['call',message,flags,np.geterr()])
    class Log:
     def write(self,message):events.append(['log',message])
    previous=np.geterrcall();np.seterrcall(Log() if policy=='log' else callback)
    item=dict(kind='floating',dtype=dtype,channels=channels,masked=masked,policy=policy,input=encoded(data))
    try:
     with warnings.catch_warnings(record=True)as records,np.errstate(all=policy):
      warnings.simplefilter('always')
      try:item['output']=encoded(Colorizer._pass_image_data(data,bytes=True,norm=False))
      except Exception as e:item['error']=[type(e).__name__,str(e)]
      item['warnings']=[[type(w.message).__name__,str(w.message)]for w in records]
    finally:np.seterrcall(previous)
    item['events']=events;item['after']=encoded(data);result.append(item)
for alpha_kind in ['python','numpy16','numpy64','array','list']:
 for value in [-.1,.5,1.1,float('nan'),float('inf')]:
  data=np.ones((1,1,3),dtype=np.uint8)
  alpha=value if alpha_kind=='python' else np.float16(value)if alpha_kind=='numpy16'else np.float64(value)if alpha_kind=='numpy64'else np.array(value)if alpha_kind=='array'else[value]
  item=dict(kind='alpha',alpha_kind=alpha_kind,value=value)
  with warnings.catch_warnings(record=True)as records,np.errstate(all='warn'):
   warnings.simplefilter('always')
   try:item['output']=encoded(Colorizer._pass_image_data(data,alpha=alpha,bytes=True))
   except Exception as e:item['error']=[type(e).__name__,str(e)]
   item['warnings']=[[type(w.message).__name__,str(w.message)]for w in records]
  result.append(item)
for value in [1e20,1e100,-1e100,1e300,10**30,10**300,*[(2**bits-1)/255 for bits in (31,63)],*[(2**bits)/255 for bits in (31,63)],*[-(2**bits)/255 for bits in (31,63)],*[-(2**bits+1)/255 for bits in (31,63)],*[sign*(2**bits//255+offset) for bits in (31,63) for sign in (-1,1) for offset in (0,1)]]:
 item=dict(kind='alpha',alpha_kind='python',value=value)
 with warnings.catch_warnings(record=True)as records,np.errstate(all='warn'):
  warnings.simplefilter('always')
  try:item['output']=encoded(Colorizer._pass_image_data(np.ones((1,1,3),dtype=np.uint8),alpha=value,bytes=True))
  except Exception as e:item['error']=[type(e).__name__,str(e)]
  item['warnings']=[[type(w.message).__name__,str(w.message)]for w in records]
 result.append(item)
for alpha_kind in ['masked0','masked1','masked_constant','int16','uint8','array_int16']:
 for value in [0,2,255]:
  alpha=np.ma.array(float(value),mask=True)if alpha_kind=='masked0'else np.ma.array([float(value)],mask=[True])if alpha_kind=='masked1'else np.ma.masked if alpha_kind=='masked_constant'else np.int16(value)if alpha_kind=='int16'else np.uint8(value)if alpha_kind=='uint8'else np.array(value,dtype=np.int16)
  item=dict(kind='alpha',alpha_kind=alpha_kind,value=value)
  with warnings.catch_warnings(record=True)as records,np.errstate(all='warn'):
   warnings.simplefilter('always')
   try:item['output']=encoded(Colorizer._pass_image_data(np.ones((1,1,3),dtype=np.uint8),alpha=alpha,bytes=True))
   except Exception as e:item['error']=[type(e).__name__,str(e)]
   item['warnings']=[[type(w.message).__name__,str(w.message)]for w in records]
  result.append(item)
for mutation in ['float_alpha','byte_alpha','masked_restore','masked_private']:
 data=np.full((1,2,3),.2,dtype=np.float16)if mutation=='float_alpha'else np.ones((1,2,3),dtype=np.uint8)if mutation=='byte_alpha'else np.ma.array([[[np.finfo(float).max,.2,.3,1],[.1,.2,.3,1]]],mask=[[[False,False,False,False],[True,False,False,False]]])
 if mutation=='masked_private':data.data[0,1,1]=np.nan
 item=dict(kind='mutation',mutation=mutation);events=[]
 def callback(message,flags):
  events.append([message,flags,np.geterr()])
  if mutation=='float_alpha':data[0,0,0]=np.nan;data[0,1,:]=.7
  elif mutation=='byte_alpha':data.fill(7 if message=='overflow' else 9)
  else:data.data.fill(.25);data.mask[:]=False;data.mask[0,0,1]=True
 previous=np.geterrcall();np.seterrcall(callback)
 try:
  with np.errstate(all='call'):
   try:item['output']=encoded(Colorizer._pass_image_data(data,alpha=np.float64(1e308)if mutation in ['float_alpha','byte_alpha']else None,bytes=mutation!='float_alpha',norm=False))
   except Exception as e:item['error']=[type(e).__name__,str(e)]
 finally:np.seterrcall(previous)
 item['events']=events;item['after']=encoded(data);result.append(item)
for dtype in ['uint8','float16','>f8']:
 for byte in [False,True]:
  for maskkind in ['nomask','false','true']:
   data=np.ma.array(np.ones((1,1,4),dtype=dtype),mask=np.ma.nomask if maskkind=='nomask'else np.full((1,1,4),maskkind=='true'))
   output=Colorizer._pass_image_data(data,bytes=byte)
   result.append(dict(kind='metadata',dtype=dtype,byte=byte,maskkind=maskkind,output=encoded(output),after=encoded(data),identity=output is data,nomask=output.mask is np.ma.nomask))
Path('tests/fixtures/color-rgb-diagnostics.json').write_text(json.dumps(result,indent=2,allow_nan=True)+'\n',encoding='utf-8',newline='\n')
print('captured',len(result),'RGB policy/alpha-kind cases')
