"""Standard curved/compound 2D APIs. PNGs use explicit RGBA, never savefig."""
import argparse
import json
from pathlib import Path
import numpy as np
import matplotlib
matplotlib.use('module://matplotlib_gx.frontend.backend',force=True)
from matplotlib import pyplot as plt
from matplotlib.path import Path as MPath
from matplotlib.patches import Wedge, Ellipse, PathPatch
from PIL import Image


def main():
    parser=argparse.ArgumentParser(description=__doc__);parser.add_argument('--output',type=Path,required=True)
    out=parser.parse_args().output;out.mkdir(parents=True,exist_ok=True)
    fig,grid=plt.subplots(2,3,figsize=(12,8),dpi=108);axes=grid.ravel();fig.subplots_adjust(hspace=.35,wspace=.3)
    wedges,_=axes[0].pie([2,3,4],labels=['A','B','C'],colors=['coral','gold','cornflowerblue'],wedgeprops={'edgecolor':'white','linewidth':2})
    axes[0].set_title('pie: official Wedge + labels')
    ring=Wedge((0,0),1,0,360,width=.3,facecolor='coral',edgecolor='navy',linewidth=2);axes[1].add_patch(ring)
    ellipse=Ellipse((0,0),.9,.55,facecolor='cornflowerblue',edgecolor='navy',linewidth=2);axes[1].add_patch(ellipse)
    axes[1].set(xlim=(-1.2,1.2),ylim=(-1.2,1.2),aspect='equal',title='Wedge hole + Ellipse')
    points=np.array([[-1,-1],[1,-1],[1,1],[-1,1],[0,0],[-.65,-.65],[-.65,.65],[.65,.65],[.65,-.65],[0,0],[-.25,-.25],[.25,-.25],[.25,.25],[-.25,.25],[0,0]],float)
    patch=PathPatch(MPath(points,np.tile([1,2,2,2,79],3)),facecolor='mediumseagreen',edgecolor='navy',linewidth=2)
    axes[2].add_patch(patch);axes[2].set(xlim=(-1.2,1.2),ylim=(-1.2,1.2),aspect='equal',title='nonzero winding: hole + island')
    v=np.linspace(-1.2,1.2,65);x,y=np.meshgrid(v,v);z=x*x+y*y
    filled=axes[3].contourf(x,y,z,levels=[.13,.4,.8,1.25,2.],cmap='viridis');axes[3].set_title('contourf: official cmap + holes')
    contour=axes[4].contour(x,y,z,levels=[.17,.43,.83,1.31],colors=['navy','crimson','green','darkorange'],linewidths=2)
    axes[4].set_title('contour: compound native outlines')
    bezier=PathPatch(MPath([[-.9,-.5],[-.5,1],[.5,1],[.9,-.5],[0,-.9],[-.9,-.5],[9,9]],[1,4,4,4,3,3,79]),facecolor='gold',edgecolor='navy',linewidth=3)
    axes[5].add_patch(bezier);axes[5].plot([-.9,.9],[-.5,-.5],'--',color='crimson')
    axes[5].set(xlim=(-1.2,1.2),ylim=(-1.2,1.2),title='CURVE3 + CURVE4 + Line2D')
    sessions=[fig.canvas._gx_session,fig.canvas._gx_collections,fig.canvas._gx_fills,fig.canvas._gx_images]
    try:
        fig.canvas.draw();first=fig.canvas.buffer_rgba();Image.fromarray(first).save(out/'first.png')
        accepted=[s.stats()['accepted_data_bytes']for s in sessions];fig.canvas.draw()
        stable=dict(fig.canvas._gx_receipt);deltas=[s.stats()['accepted_data_bytes']-n for s,n in zip(sessions,accepted)]
        wedges[0].set_facecolor('mediumseagreen');wedges[1].set_radius(.8)
        ring.set_width(.5);ellipse.set_width(.65);patch.set_facecolor('plum');filled.set_cmap('plasma');contour.set_linewidth(4)
        bezier.set_facecolor('coral');fig.canvas.draw();updated=fig.canvas.buffer_rgba();Image.fromarray(updated).save(out/'updated.png')
        evidence=dict(shape=list(first.shape),stable_source_deltas=deltas,stable_receipt=stable,update_receipt=dict(fig.canvas._gx_receipt),changed_channel_bytes=int(np.count_nonzero(first!=updated)),visual_inspection='not claimed: model cannot display image attachments')
    finally:
        plt.close(fig)
    evidence['closed']=[s.stats()['closed']for s in sessions]
    (out/'evidence.json').write_text(json.dumps(evidence,indent=2,allow_nan=False)+'\n',encoding='utf-8')
    (out/'index.html').write_text('<!doctype html><meta charset="utf-8"><title>GX curved and compound 2D</title><h1>Official pie / curved Path / contour</h1><p>Explicit RGBA readback; no Agg drawing or savefig.</p><h2>First</h2><img width="1296" src="first.png"><h2>Updated</h2><img width="1296" src="updated.png">',encoding='utf-8')
    print(json.dumps(evidence,indent=2))

if __name__=='__main__':main()
