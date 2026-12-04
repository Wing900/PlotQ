"""Common standard 2D APIs on PlotQ; PNGs use explicit RGBA readback, not savefig."""
import argparse
import json
from pathlib import Path
import numpy as np
import matplotlib
matplotlib.use('module://plotq.frontend.backend', force=True)
from matplotlib import pyplot as plt
from matplotlib.patches import Polygon
from PIL import Image


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--output',type=Path,required=True)
    out=parser.parse_args().output;out.mkdir(parents=True,exist_ok=True)
    fig, grid=plt.subplots(4,3,figsize=(13.5,12),dpi=96)
    fig.subplots_adjust(hspace=.6,wspace=.35)
    axes=grid.ravel()
    x=np.linspace(0,1,21)
    line,=axes[0].plot(x,.5+.3*np.sin(6*x),'-o',markersize=5,markevery=2,color='royalblue')
    axes[0].set_title('plot: markers + sampling')
    axes[1].step(x[:8],x[:8]**2,where='mid',color='crimson',marker='s',markersize=5)
    axes[1].plot(x,.2*x,'--',color='black')
    axes[1].set_title('step + dashed line')
    scatter=axes[2].scatter(x,.5+.3*np.cos(6*x),s=np.linspace(20,300,len(x)),c=x,cmap='viridis',edgecolors='black',linewidths=.5)
    axes[2].set_title('scatter: size + cmap arrays')
    axes[3].hist([.1,.12,.2,.25,.3,.3,.4,.6,.7,.8,.9],bins=[0,.2,.4,.6,.8,1],color='darkorange',edgecolor='none')
    axes[3].set_title('hist: official binning + bars')
    band=axes[4].fill_between(x,.3+.1*np.sin(6*x),.7+.1*np.sin(6*x),color='cornflowerblue',alpha=.7,edgecolor='none')
    axes[4].plot(x,.5+.1*np.sin(6*x),color='navy')
    axes[4].set_title('fill_between + Line2D')
    polygon=Polygon([[.1,.2],[.8,.1],[.9,.6],[.4,.9]],facecolor='gold',edgecolor='navy',linewidth=2)
    axes[5].add_patch(polygon);axes[5].set(xlim=(0,1),ylim=(0,1))
    axes[5].set_title('Polygon: fill + boundary')
    axes[6].errorbar([.2,.5,.8],[.3,.6,.4],xerr=.07,yerr=.12,fmt='o',capsize=5,capthick=2,color='crimson')
    axes[6].set_title('errorbar: x/y + caps')
    axes[7].stem([.1,.3,.5,.7,.9],[.3,.7,.5,.9,.4],linefmt='g-',markerfmt='go',basefmt='k-')
    axes[7].set_title('stem: official container')
    axes[8].boxplot([[.1,.2,.3,.4,.8],[.2,.3,.5,.6,.9]],patch_artist=True,
                    boxprops={'facecolor':'lightblue','edgecolor':'navy'},medianprops={'color':'crimson'})
    axes[8].set_title('boxplot: PathPatch + lines')
    stairs=axes[9].stairs([.3,.7,.5,.8],[0,.25,.5,.75,1],baseline=0,fill=True,facecolor='mediumseagreen',edgecolor='none')
    axes[9].set_title('stairs: StepPatch')
    axes[10].stackplot(x,.2+.1*np.sin(6*x),.3+.1*np.cos(6*x),colors=['coral','slateblue'],edgecolor='none')
    axes[10].set_title('stackplot: multiple regions')
    values=np.sin(np.linspace(0,6,32))[None,:]*np.cos(np.linspace(0,6,24))[:,None]
    image=axes[11].imshow(values.astype(np.float32),interpolation='nearest',origin='lower',cmap='magma',aspect='auto')
    axes[11].set_title('imshow: scalar + LUT')
    sessions=[fig.canvas._gx_session,fig.canvas._gx_collections,fig.canvas._gx_fills,fig.canvas._gx_images]
    try:
        fig.canvas.draw();first=fig.canvas.buffer_rgba()
        Image.fromarray(first).save(out/'first.png')
        accepted=[s.stats()['accepted_data_bytes']for s in sessions]
        fig.canvas.draw();stable=dict(fig.canvas._gx_receipt)
        stable_deltas=[s.stats()['accepted_data_bytes']-old for s,old in zip(sessions,accepted)]
        line.set_ydata(.5+.3*np.cos(6*x));line.set_markerfacecolor('gold')
        scatter.set_sizes(np.linspace(300,20,len(x)));scatter.set_cmap('plasma')
        band.set_facecolor('mediumseagreen')
        polygon.set_xy([[.15,.1],[.85,.2],[.75,.85],[.25,.7]])
        stairs.set_data(values=[.7,.4,.8,.5]);image.set_clim(-.5,.5)
        fig.canvas.draw();updated=fig.canvas.buffer_rgba();receipt=dict(fig.canvas._gx_receipt)
        Image.fromarray(updated).save(out/'updated.png')
        evidence=dict(dimensions=list(updated.shape),stable=stable,updated=receipt,
                      stable_accepted_data_deltas=stable_deltas,changed_channel_bytes=int(np.count_nonzero(first!=updated)))
    finally:
        plt.close(fig)
    evidence['all_sessions_closed']=all(s.stats()['closed']for s in sessions)
    (out/'evidence.json').write_text(json.dumps(evidence,indent=2)+'\n',encoding='utf-8')
    (out/'index.html').write_text('<!doctype html><meta charset="utf-8"><title>PlotQ common 2D gallery</title><style>body{font:16px system-ui;background:#eee}img{max-width:100%}</style><h1>Standard Matplotlib / PlotQ common 2D</h1><h2>First frame</h2><img src="first.png"><h2>Standard setter updates</h2><img src="updated.png">',encoding='utf-8')
    print(json.dumps(evidence,indent=2))


if __name__=='__main__':
    main()
