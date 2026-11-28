"""Controlled GX / official Agg heart rasterization comparison."""
import argparse
from pathlib import Path
import json
import time

parser = argparse.ArgumentParser()
parser.add_argument('--backend', choices=['gx', 'agg'], required=True)
parser.add_argument('--dpi', type=int, required=True)
parser.add_argument('--output', type=Path, default=Path('output/c07-closure/heart-comparison'))
args = parser.parse_args()
import matplotlib
matplotlib.use('module://matplotlib_gx.frontend.backend' if args.backend == 'gx' else 'Agg')
from matplotlib import pyplot as plt
import numpy as np
from PIL import Image

out = args.output
out.mkdir(parents=True, exist_ok=True)
t = np.linspace(0, 2*np.pi, 1600)
x = 16*np.sin(t)**3
y = 13*np.cos(t)-5*np.cos(2*t)-2*np.cos(3*t)-np.cos(4*t)
fig, ax = plt.subplots(figsize=(8,7), dpi=args.dpi)
fig.patch.set_facecolor('#101629')
ax.set_facecolor('#101629')
for scale, color in [(1., '#ff527e'),(.84,'#ff995e'),(.68,'#ffd76a'),(.52,'#74e6c4'),(.36,'#78bbff')]:
    ax.plot(x*scale,y*scale,color=color,linewidth=3)
ax.set_xlim(-20,20)
ax.set_ylim(-21,18)
ax.set_axis_off()
ax.set_title('GX!',color='white',fontsize=26,pad=16)
ax.text(0,-19.4,'GPU',color='#b9c9eb',ha='center',fontsize=11)
try:
    start=time.perf_counter()
    fig.canvas.draw()
    pixels=np.asarray(fig.canvas.buffer_rgba()).copy()
    stem=f'{args.backend}-{args.dpi}'
    image=Image.fromarray(pixels)
    image.save(out/f'{stem}.png')
    # Identical physical crop bounds; nearest-neighbor exposes actual raster pixels.
    crop=image.crop(tuple(round(v*args.dpi/120) for v in (425,65,535,135)))
    crop.resize((660,420),Image.Resampling.NEAREST).save(out/f'{stem}-crop.png')
    info={'backend':args.backend,'dpi':args.dpi,'shape':list(pixels.shape),
          'matplotlib':matplotlib.__version__,'elapsed_draw_and_readback_s':time.perf_counter()-start,
          'axes_bounds':list(ax.bbox.bounds),'title_bounds':list(ax.title.get_window_extent().bounds)}
    if args.backend=='gx':
        info['native']=fig.canvas._gx_renderer.stats()
    (out/f'{stem}.json').write_text(json.dumps(info,indent=2),encoding='utf-8')
    print(json.dumps(info))
finally:
    plt.close(fig)
