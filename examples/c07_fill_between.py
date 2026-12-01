"""Standard fill_between / fill_betweenx, official path updates and mixed artists."""
import argparse
import json
from pathlib import Path
import numpy as np
import matplotlib
matplotlib.use('module://matplotlib_gx.frontend.backend',force=True)
from matplotlib import pyplot as plt
from PIL import Image


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--output',type=Path,required=True)
    args=parser.parse_args();args.output.mkdir(parents=True,exist_ok=False)
    fig,axes=plt.subplots(1,2,figsize=(9,4),dpi=120)
    x=np.linspace(0,6,120)
    middle=.3*np.sin(x*1.8)
    band=axes[0].fill_between(x,middle-.45,middle+.45,color='#47a9db',edgecolor='none',zorder=2)
    axes[0].plot(x,middle,color='#17385f',linewidth=2,zorder=3)
    axes[0].set(title='fill_between / standard set_data',xlabel='X',ylabel='Y',ylim=(-1.2,1.2))
    y=np.linspace(0,6,120)
    side=axes[1].fill_betweenx(y,1+.25*np.sin(y*2),2+.25*np.sin(y*2),color='#eaa053',edgecolor='none',alpha=.65,zorder=2)
    axes[1].plot(1.5+.25*np.sin(y*2),y,color='#844126',linewidth=2,zorder=3)
    axes[1].invert_yaxis()
    axes[1].set(title='fill_betweenx / reversed Y',xlabel='X',ylabel='Y',xlim=(.3,2.7))
    for ax in axes:ax.grid(color='#dddddd',linewidth=.7,zorder=0)
    fig.subplots_adjust(left=.08,right=.97,bottom=.16,top=.84,wspace=.28)
    canvas=fig.canvas;canvas.draw();first=canvas.buffer_rgba();Image.fromarray(first).save(args.output/'first.png')
    accepted=canvas._gx_fills.stats()['accepted_data_bytes'];canvas.draw();stable=dict(canvas._gx_receipt)
    band.set_data(x,middle-.65,middle+.25);band.set_facecolor('#a57bd4')
    side.set_facecolor('#5aa87d')
    canvas.draw();updated=canvas.buffer_rgba();Image.fromarray(updated).save(args.output/'updated.png')
    evidence=dict(artists=[type(band).__name__,type(side).__name__],renderer=canvas._gx_renderer.stats(),receipt=canvas._gx_receipt,stable=stable,fills=canvas._gx_fills.stats(),accepted_data_delta=canvas._gx_fills.stats()['accepted_data_bytes']-accepted,changed_channel_bytes=int(np.count_nonzero(first!=updated)))
    plt.close(fig);evidence['closed']=canvas._gx_fills.stats()['closed']
    (args.output/'evidence.json').write_text(json.dumps(evidence,indent=2)+'\n',encoding='utf-8')
    (args.output/'index.html').write_text('<meta charset="utf-8"><title>GX fill_between</title><style>body{font:18px sans-serif;background:#eee}img{max-width:100%}</style><h1>Standard fill_between / fill_betweenx</h1><h2>First</h2><img src="first.png"><h2>Updated official paths / facecolors</h2><img src="updated.png">',encoding='utf-8')
    print(json.dumps(evidence,indent=2))


if __name__=='__main__':main()
