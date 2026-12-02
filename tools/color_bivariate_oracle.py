"""Independent public bivariate API fixture, with provider and static verification."""
from pathlib import Path
import argparse,json,warnings
import numpy as np
import matplotlib
from matplotlib import colors


def encode(value):
    a=np.asarray(value)
    return dict(dtype=str(a.dtype),shape=list(a.shape),values=a.tolist())


def cases(image_class,segmented_class):
    result=[]
    for family in ['image','segmented']:
      for shape in ['square','ignore','circle','circleignore']:
       for dtype in ['uint8','int16','uint64','float16','float32','float64']:
        for input_dtype in ['float16','float32','float64','int64','uint64']:
         for byte in [False,True]:
          lut=(np.arange(3*4*3)*.07).astype(dtype).reshape(3,4,3)
          cm=(image_class(lut,shape=shape) if family=='image' else segmented_class(lut,N=5,shape=shape))
          input_vals=[-.1,0.,.2,.5,1.,1.1,float('nan'),float('inf')] if np.dtype(input_dtype).kind=='f' else [0,1,2,3,100,2**63-1]
          a=np.ma.array(input_vals,dtype=input_dtype);b=np.ma.array(np.resize([.3,.6,.9],a.shape),dtype=input_dtype)
          item=dict(id=f'{family}/{shape}/{dtype}/{input_dtype}/{byte}')
          try:item['output']=encode(cm((a,b),alpha=.3,bytes=byte))
          except Exception as e:item['error']=type(e).__name__
          result.append(item)
    for shape in ['square','circle','ignore','circleignore']:
     for mask in [False,True]:
      for alpha in [None,0.,np.array([.2,.3,.4],dtype=np.float16)]:
       cm=image_class(np.arange(2*3*4,dtype=np.float32).reshape(2,3,4)*.03,shape=shape)
       a=np.ma.array([-.5,np.nan,.8],mask=[mask,False,False]);b=np.ma.array([.5,.5,.8])
       item=dict(id=f'mask/{shape}/{mask}/{encode(alpha) if alpha is not None else None}')
       try:item['output']=encode(cm((a,b),alpha=alpha))
       except Exception as e:item['error']=type(e).__name__
       result.append(item)
    for shape in ['square','ignore','circle','circleignore']:
     for dimensions in [(),(0,),(2,0),(2,1)]:
      for byte in [False,True]:
       for alpha in [None,np.int8(1),False,np.float16(.37)]:
        cm=image_class(np.arange(2*3*4,dtype=np.float16).reshape(2,3,4)*.03,shape=shape)
        a=np.full(dimensions,.2,dtype=np.float32)
        b=np.full((1,3) if dimensions==(2,1) else dimensions,.8,dtype=np.float32)
        item=dict(id=f'edge/{shape}/{dimensions}/{byte}/{encode(alpha) if alpha is not None else None}')
        try:item['output']=encode(cm((a,b),alpha=alpha,bytes=byte))
        except Exception as e:item['error']=type(e).__name__
        result.append(item)
    for shape in ['square','ignore','circle','circleignore']:
     for dtype in ['float16','float32','float64']:
      for masked in [False,True]:
       rng=np.random.default_rng(731)
       a=np.ma.array(rng.uniform(-.4,1.4,256).astype(dtype))
       b=np.ma.array(rng.uniform(-.4,1.4,256).astype(dtype))
       if masked:a.mask=np.arange(256)%7==0;b.mask=np.arange(256)%11==0
       cm=image_class(np.arange(16*17*4,dtype=np.float64).reshape(16,17,4)/1088,shape=shape)
       item=dict(id=f'dense/{shape}/{dtype}/{masked}')
       try:item['output']=encode(cm((a,b)))
       except Exception as e:item['error']=type(e).__name__
       result.append(item)
    return result


def check(actual,expected,path=''):
    if isinstance(expected,dict):
        assert actual.keys()==expected.keys(),(path,actual,expected)
        for key in expected:check(actual[key],expected[key],path+'/'+key)
    elif isinstance(expected,list):
        assert len(actual)==len(expected),path
        for i,(a,e) in enumerate(zip(actual,expected)):check(a,e,path+'/'+str(i))
    elif isinstance(expected,float):np.testing.assert_allclose(actual,expected,rtol=0,atol=0,equal_nan=True,err_msg=path)
    else:assert actual==expected,(path,actual,expected)


if __name__=='__main__':
    parser=argparse.ArgumentParser();parser.add_argument('--capture',action='store_true');parser.add_argument('--static',action='store_true');args=parser.parse_args()
    path=Path('tests/fixtures/color-bivariate.json')
    image,segmented=colors.BivarColormapFromImage,colors.SegmentedBivarColormap
    if not args.capture and not args.static:
        from matplotlib_gx import facade_color_bivariate as native
        class NativeImage(image):
            def __init__(self,lut,shape='square',origin=(0,0),name='from image'):native.image_initialize(self,lut,shape,origin,name)
            def _clip(self,values):return native.clip(self,values)
            def __call__(self,values,alpha=None,bytes=False):return native.call(self,values,alpha,bytes)
        class NativeSegmented(segmented):
            def _init(self):native.segmented_initialize(self)
            def _clip(self,values):return native.clip(self,values)
            def __call__(self,values,alpha=None,bytes=False):return native.call(self,values,alpha,bytes)
        image,segmented=NativeImage,NativeSegmented
    with warnings.catch_warnings():
        warnings.simplefilter('ignore');result=cases(image,segmented)
    if args.capture:
        assert matplotlib.__version__=='3.11.2'
        path.write_text(json.dumps(result,indent=2,allow_nan=True)+'\n',encoding='utf-8',newline='\n')
        print('captured',len(result))
    else:
        check(result,json.loads(path.read_text(encoding='utf-8')));print('passed',len(result))
