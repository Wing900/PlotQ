"""Standard grid APIs on GX; all PNGs are explicit RGBA readbacks."""
import argparse,json
from pathlib import Path
import numpy as np
import matplotlib
matplotlib.use('module://matplotlib_gx.frontend.backend',force=True)
from matplotlib import pyplot as plt
from PIL import Image


def main():
    parser=argparse.ArgumentParser(description=__doc__);parser.add_argument('--output',type=Path,required=True)
    out=parser.parse_args().output;out.mkdir(parents=True,exist_ok=True)
    fig,grid=plt.subplots(2,3,figsize=(12,8),dpi=108);axes=grid.ravel();fig.subplots_adjust(hspace=.4,wspace=.3)
    v=np.linspace(0,1,17);x,y=np.meshgrid(v,v);z=np.sin(7*x[:-1,:-1])*np.cos(6*y[:-1,:-1])
    flat=axes[0].pcolormesh(x,y,z,cmap='viridis');axes[0].set_title('pcolormesh: flat + default snap')
    centers=np.linspace(.05,.95,10);xx,yy=np.meshgrid(centers,centers)
    nearest=axes[1].pcolormesh(centers,centers,np.sin(9*xx)*np.cos(8*yy),shading='nearest',cmap='magma');axes[1].set_title('nearest: official boundary expansion')
    rgba=np.stack([x[:-1,:-1],y[:-1,:-1],np.full_like(z,.8),np.full_like(z,.65)],axis=-1)
    rgb=axes[2].pcolormesh(x,y,rgba,snap=False);axes[2].set_title('RGBA + linear-light face alpha')
    small=np.arange(49,dtype=float).reshape(7,7);masked=np.ma.array(small,mask=(np.indices((7,7)).sum(axis=0)%4==0))
    poly=axes[3].pcolor(masked,cmap='plasma',edgecolors='black',linewidth=.7);axes[3].set_title('pcolor: official masks + solid edges')
    warped=axes[4].pcolormesh(x+.06*np.sin(6*y),y+.05*np.sin(5*x),z,cmap='coolwarm',snap=False)
    axes[4].set_title('nonrectangular native cells')
    masks=np.ma.array(z,mask=(x[:-1,:-1]-.5)**2+(y[:-1,:-1]-.5)**2<.08)
    mixed=axes[5].pcolormesh(x,y,masks,cmap='cividis')
    axes[5].plot(v,.5+.25*np.sin(6*v),'-o',color='crimson',markersize=4,zorder=3)
    axes[5].set_title('masked QuadMesh + Line2D + markers')
    sessions=[fig.canvas._gx_session,fig.canvas._gx_collections,fig.canvas._gx_fills,fig.canvas._gx_images]
    try:
        fig.canvas.draw();first=fig.canvas.buffer_rgba();Image.fromarray(first).save(out/'first.png')
        accepted=[s.stats()['accepted_data_bytes']for s in sessions];fig.canvas.draw()
        stable=dict(fig.canvas._gx_receipt);deltas=[s.stats()['accepted_data_bytes']-n for s,n in zip(sessions,accepted)]
        flat.set_array(-z);nearest.set_cmap('viridis');rgba=rgba.copy();rgba[...,3]=.9;rgb.set_array(rgba)
        poly.set_cmap('viridis');warped.set_cmap('plasma');mixed.set_cmap('magma')
        fig.canvas.draw();updated=fig.canvas.buffer_rgba();Image.fromarray(updated).save(out/'updated.png')
        evidence=dict(shape=list(first.shape),stable_source_deltas=deltas,stable_receipt=stable,update_source_deltas=[s.stats()['accepted_data_bytes']-n for s,n in zip(sessions,accepted)],update_receipt=dict(fig.canvas._gx_receipt),changed_channel_bytes=int(np.count_nonzero(first!=updated)),visual_inspection='not claimed: model cannot display image attachments',performance='one native Fill handle/draw per QuadMesh cell, no throughput claim')
    finally:plt.close(fig)
    evidence['closed']=[s.stats()['closed']for s in sessions]
    (out/'evidence.json').write_text(json.dumps(evidence,indent=2,allow_nan=False)+'\n',encoding='utf-8')
    (out/'index.html').write_text('<!doctype html><meta charset="utf-8"><title>GX standard grids</title><h1>pcolor / pcolormesh</h1><p>Official Artists and mapping; explicit RGBA readback.</p><h2>First</h2><img width="1296" src="first.png"><h2>Updated</h2><img width="1296" src="updated.png">',encoding='utf-8')
    print(json.dumps(evidence,indent=2))

if __name__=='__main__':main()
