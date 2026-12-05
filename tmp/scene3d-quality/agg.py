from pathlib import Path
import json
import numpy as np
from PIL import Image
from matplotlib.figure import Figure
from matplotlib.backends.backend_agg import FigureCanvasAgg
from mpl_toolkits.mplot3d.art3d import Poly3DCollection
ROOT=Path(__file__).resolve().parent
data=np.fromfile(ROOT/'mesh.bin',dtype='<f4').reshape(-1,3,6)
faces=data[:,:,:3].astype(float);colors=data[:,0,3:].astype(float)
cameras=json.loads((ROOT/'cameras.json').read_text())
for i,camera in enumerate(cameras):
    for antialias,name in [(False,'agg'),(True,'agg-aa')]:
        fig=Figure(figsize=(19.2,10.8),dpi=100,facecolor='white');canvas=FigureCanvasAgg(fig)
        ax=fig.add_axes([0,0,1,1],projection='3d',proj_type='ortho');ax.set_axis_off()
        ax.set(xlim=(-2,2),ylim=(-2,2),zlim=(-1.25,1.25))
        ax.view_init(elev=camera['elev'],azim=camera['azim'])
        canvas.draw() # Apply Matplotlib's square Axes viewport before adapting it.
        # Match projected coordinates to the EXACT full-frame native camera.
        # This changes viewport mapping only; camera and depth ordering stay shared.
        native=np.array(camera['wgpu_clip']);m=np.array(camera['data_to_clip'])
        origin=ax.transData.transform([0,0]);unit=ax.transData.transform([1,1])-origin
        m[0]=(960/unit[0])*native[0]+((960-origin[0])/unit[0])*native[3]
        m[1]=(540/unit[1])*native[1]+((540-origin[1])/unit[1])*native[3]
        ax.get_proj=lambda:m
        poly=Poly3DCollection(faces,facecolors=colors,edgecolors='none',linewidths=0,
                             antialiaseds=antialias,zsort='average',shade=False)
        ax.add_collection3d(poly,autolim=False);canvas.draw()
        Image.fromarray(np.asarray(canvas.buffer_rgba())).convert('RGB').save(ROOT/f'{name}-view{i}.png')
        points=np.vstack([faces.reshape(-1,3)[:10],np.eye(3)])
        q=np.c_[points,np.ones(len(points))]@m.T
        screen=ax.transData.transform(q[:,:2]/q[:,3:4])
        truth=np.c_[points,np.ones(len(points))]@native.T
        expected=np.c_[960*(1+truth[:,0]/truth[:,3]),540*(1+truth[:,1]/truth[:,3])]
        print(name,i,'viewport max error',float(np.max(np.abs(screen-expected))),flush=True)
