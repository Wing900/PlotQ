from pathlib import Path
import json,hashlib
import numpy as np
ROOT=Path(__file__).resolve().parent
triangles=[];colors=[];groups=[]
light=np.array([-.45,-.6,1.]);light/=np.linalg.norm(light)
def surface(name,p,n,color,wrap_u=True,wrap_v=True):
    start=len(triangles); nu,nv=p.shape[:2]
    for i in range(nu if wrap_u else nu-1):
        for j in range(nv if wrap_v else nv-1):
            a=(i,j);b=((i+1)%nu,j);c=(i,(j+1)%nv);d=((i+1)%nu,(j+1)%nv)
            for indices in [(a,b,c),(b,d,c)]:
                normal=np.mean([n[q] for q in indices],axis=0);normal/=max(np.linalg.norm(normal),1e-8)
                shade=.32+.68*max(0,float(normal@light))
                triangles.append([p[q] for q in indices]);colors.append(np.array(color)*shade)
    groups.append(dict(name=name,start=start,count=len(triangles)-start))
u=np.arange(112)*2*np.pi/112;v=np.arange(40)*2*np.pi/40
U,V=np.meshgrid(u,v,indexing='ij');R=1.25;r=.35
normals=np.stack([np.cos(U)*np.cos(V),np.sin(U)*np.cos(V),np.sin(V)],axis=-1)
p=np.stack([(R+r*np.cos(V))*np.cos(U),(R+r*np.cos(V))*np.sin(U),r*np.sin(V)],axis=-1)
surface('torus',p,normals,[.28,.65,.61])
t=np.arange(336)*2*np.pi/336
radius=R+.52*np.cos(3*t);dr=-1.56*np.sin(3*t)
c=np.stack([radius*np.cos(t),radius*np.sin(t),.52*np.sin(3*t)],axis=-1)
tangent=np.stack([dr*np.cos(t)-radius*np.sin(t),dr*np.sin(t)+radius*np.cos(t),1.56*np.cos(3*t)],axis=-1)
tangent/=np.linalg.norm(tangent,axis=1)[:,None]
normal=np.cross(tangent,np.array([0.,0.,1.]));normal/=np.linalg.norm(normal,axis=1)[:,None]
binormal=np.cross(tangent,normal);phi=np.arange(12)*2*np.pi/12
normals=np.cos(phi)[None,:,None]*normal[:,None,:]+np.sin(phi)[None,:,None]*binormal[:,None,:]
surface('winding tube',c[:,None,:]+.065*normals,normals,[.9,.48,.28])
u=np.arange(56)*2*np.pi/56;v=np.linspace(.001,np.pi-.001,29)
U,V=np.meshgrid(u,v,indexing='ij')
n=np.stack([np.sin(V)*np.cos(U),np.sin(V)*np.sin(U),np.cos(V)],axis=-1)
surface('sphere',n*.38+np.array([0,0,.08]),n,[.36,.4,.44],wrap_v=False)
vertices=np.asarray(triangles,dtype=np.float32)
rgb=np.repeat(np.asarray(colors,dtype=np.float32)[:,None,:],3,axis=1)
data=np.concatenate([vertices,rgb],axis=2).astype('<f4')
data.tofile(ROOT/'mesh.bin')
(ROOT/'scene.json').write_text(json.dumps({'size':[1920,1080],'triangles':len(triangles),'groups':groups,'mesh_sha256':hashlib.sha256((ROOT/'mesh.bin').read_bytes()).hexdigest(),'light':light.tolist(),'shading':'per-face baked Lambert colors, identical across all renderers','geometry':'torus + winding tube + sphere','opaque':True},indent=2))
print('Prepared',len(triangles),'shared triangles',flush=True)
