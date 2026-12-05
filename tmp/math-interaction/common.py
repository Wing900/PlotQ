from pathlib import Path
import numpy as np,json,math
ROOT=Path(__file__).resolve().parent
N=129;W=1920;H=1080
xy=np.linspace(-2,2,N);X,Y=np.meshgrid(xy,xy);R=np.hypot(X,Y)
ids=np.arange(N*N).reshape(N,N);a=ids[:-1,:-1].ravel();b=a+1;c=a+N;d=c+1
TRI=np.stack([np.stack([a,b,c],1),np.stack([b,d,c],1)],1).reshape(-1,3)
BASE=np.array([.26,.62,.6]);LIGHT=np.array([-.36,-.48,.8])
def mesh(p):
    z=p['a']*np.sin(p['k']*R-p['phase'])*np.exp(-.18*R*R)
    grid=np.stack([X,Y,z],axis=-1).reshape(-1,3)
    faces=grid[TRI];norm=np.cross(faces[:,1]-faces[:,0],faces[:,2]-faces[:,0]);norm/=np.linalg.norm(norm,axis=1)[:,None]
    shade=.35+.65*np.maximum(0,norm@LIGHT)
    return faces,shade[:,None]*BASE
def params(mode,index,count):
    t=math.tau*index/count
    return dict(a=.65 if mode=='rotate' else .55+.25*math.sin(t),
                k=3.5 if mode=='rotate' else 3+.6*math.cos(t),
                phase=.4 if mode=='rotate' else .4+t,
                angle=50+index%count if mode!='deform' else 80)
def reference():return dict(a=.65,k=3.5,phase=.4,angle=80)
