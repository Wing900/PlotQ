"""Standard alpha strokes, explicit RGBA exports and source-residency evidence.

Run against an isolated real render wheel via PYTHONPATH; no savefig/Agg path.
"""
import argparse
import json
from pathlib import Path
import numpy as np
import matplotlib
matplotlib.use('module://matplotlib_gx.frontend.backend',force=True)
from matplotlib import pyplot as plt
from matplotlib.collections import LineCollection
from matplotlib.patches import Circle,Wedge
from PIL import Image


def main():
    parser=argparse.ArgumentParser();parser.add_argument('--output',type=Path,required=True);args=parser.parse_args()
    out=args.output;out.mkdir(parents=True,exist_ok=True)
    fig,axes=plt.subplots(2,3,figsize=(13.5,9),dpi=96)
    for ax in axes.flat:ax.set(xlim=(0,1),ylim=(0,1))
    a,b,c,d,e,f=axes.flat
    retrace,=a.plot([.15,.85,.15],[.5,.5,.5],color='crimson',alpha=.4,linewidth=18,solid_capstyle='round')
    a.set_title('One path retraced: alpha union')
    b.plot([.15,.85],[.25,.75],color='red',alpha=.5,linewidth=20)
    b.plot([.15,.85],[.75,.25],color='blue',alpha=.5,linewidth=20)
    b.scatter([.25,.75],[.25,.75],s=600,c='gold',alpha=.6,zorder=4)
    b.set_title('Distinct paths / marker painter order')
    x=np.linspace(.1,.9,150);c.plot(x,.5+.25*np.sin(x*15),'--',color='purple',alpha=.45,linewidth=9,dash_capstyle='round')
    c.set_title('Dashed alpha / round caps')
    circle=Circle((.35,.5),.24,facecolor='none',edgecolor=(0,0,1,.5),linewidth=13)
    d.add_patch(circle);d.add_patch(Wedge((.65,.5),.25,30,330,width=.12,facecolor=(0,1,0,.3),edgecolor=(1,0,0,.55),linewidth=7))
    d.set_title('Curved retained outlines')
    segments=np.array([[[.15,.25],[.85,.25]],[[.15,.5],[.85,.5]],[[.15,.75],[.85,.75]]])
    collection=LineCollection(segments,colors=[(1,0,0,.2),(0,.6,0,.5),(0,0,1,.8)],linewidths=13)
    e.add_collection(collection);e.set_title('Official per-path collection alpha')
    band=f.fill_between(x,.4+.1*np.sin(x*10),.7+.1*np.sin(x*10),facecolor=(1,.7,0,.25),edgecolor=(0,0,.8,.5),linewidth=5)
    f.set_title('Fill-between alpha border')
    canvas=fig.canvas
    sessions=[canvas._gx_session,canvas._gx_fills,canvas._gx_images,canvas._gx_collections]
    source=lambda:[s.stats()['accepted_data_bytes']for s in sessions]
    canvas.draw();first=canvas.buffer_rgba();start=source();initial=dict(canvas._gx_receipt)
    Image.fromarray(first).save(out/'first.png')
    canvas.draw();stable=source();assert np.array_equal(first,canvas.buffer_rgba())
    retrace.set_alpha(.75);circle.set_edgecolor((0,0,1,.25))
    collection.set_colors([(1,0,0,.8),(0,.6,0,.2),(0,0,1,.5)]);band.set_edgecolor((.5,0,.8,.8))
    canvas.draw();updated=canvas.buffer_rgba();end=source();receipt=dict(canvas._gx_receipt)
    Image.fromarray(updated).save(out/'updated.png')
    metrics={'shape':list(first.shape),'changed_channel_bytes':int(np.count_nonzero(first!=updated)),
             'stable_source_delta':[b-a for a,b in zip(start,stable)],'style_source_delta':[b-a for a,b in zip(stable,end)],
             'initial_receipt':initial,'updated_receipt':receipt}
    assert metrics['stable_source_delta']==metrics['style_source_delta']==[0]*4
    assert metrics['changed_channel_bytes']>1000
    assert receipt['submissions']==receipt['command_buffers']==1
    plt.close(fig);metrics['closed']=[s.stats()['closed']for s in sessions];assert all(metrics['closed'])
    (out/'metrics.json').write_text(json.dumps(metrics,ensure_ascii=False,indent=2)+'\n',encoding='utf-8')
    (out/'index.html').write_text('<!doctype html><meta charset="utf-8"><title>C07 alpha strokes</title><h1>GX transparent standard strokes</h1><p>Explicit RGBA exports; submit does not prove scanout. No model visual acceptance.</p><h2>First</h2><img width="100%" src="first.png"><h2>Standard Setter updates</h2><img width="100%" src="updated.png">',encoding='utf-8')
    print(json.dumps(metrics,ensure_ascii=False,indent=2))
if __name__=='__main__':main()
