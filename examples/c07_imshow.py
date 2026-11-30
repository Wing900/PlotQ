"""Standard AxesImage: scalar LUT + RGB, mixed artists and official setters."""
import argparse
import json
from pathlib import Path
import numpy as np
import matplotlib
matplotlib.use('module://matplotlib_gx.frontend.backend', force=True)
from matplotlib import pyplot as plt
from PIL import Image


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--output', type=Path, required=True)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=False)
    fig, axes = plt.subplots(1, 2, figsize=(9, 4), dpi=120)
    x = np.linspace(-3, 3, 72)
    y = np.linspace(-2, 2, 48)
    xx, yy = np.meshgrid(x, y)
    scalar = np.sin(xx*2) * np.cos(yy*2) * np.exp(-.12*(xx**2+yy**2))
    heat = axes[0].imshow(scalar, origin='lower', extent=(-3,3,-2,2),
                          interpolation='nearest', cmap='viridis', vmin=-1, vmax=1)
    axes[0].plot(x, .7*np.sin(x*2), color='white', linewidth=2, zorder=3)
    axes[0].scatter([-2,0,2], [1.2,0,-1.2], s=60, color='#ffcc33', edgecolors='none', zorder=4)
    rows, cols = np.indices((48,72))
    rgb = np.stack((np.broadcast_to(np.linspace(20,240,72,dtype=np.uint8),(48,72)),
                    np.broadcast_to(np.linspace(220,30,48,dtype=np.uint8)[:,None],(48,72)),
                    np.where((rows//6+cols//6)%2,200,60).astype(np.uint8)),axis=-1)
    photo = axes[1].imshow(rgb, origin='upper', extent=(0,6,0,4), interpolation='nearest')
    axes[1].invert_xaxis()
    axes[0].set(title='Scalar image + line + scatter', xlabel='X', ylabel='Y')
    axes[1].set(title='RGB image / reversed X', xlabel='X', ylabel='Y')
    fig.subplots_adjust(left=.08,right=.97,bottom=.16,top=.86,wspace=.27)
    canvas = fig.canvas
    canvas.draw()
    first = canvas.buffer_rgba()
    Image.fromarray(first).save(args.output/'first.png')
    accepted = canvas._gx_images.stats()['accepted_data_bytes']
    canvas.draw()
    stable = dict(canvas._gx_receipt)
    heat.set_cmap('plasma')
    heat.set_clim(-.8,.8)
    photo.set_data(np.roll(rgb, 12, axis=1))
    canvas.draw()
    updated = canvas.buffer_rgba()
    Image.fromarray(updated).save(args.output/'updated.png')
    evidence = dict(artists=[type(heat).__name__,type(photo).__name__],
                    renderer=canvas._gx_renderer.stats(), receipt=canvas._gx_receipt,
                    stable=stable, images=canvas._gx_images.stats(),
                    accepted_data_delta=canvas._gx_images.stats()['accepted_data_bytes']-accepted,
                    changed_channel_bytes=int(np.count_nonzero(first != updated)))
    plt.close(fig)
    evidence['closed'] = canvas._gx_images.stats()['closed']
    (args.output/'evidence.json').write_text(json.dumps(evidence,indent=2)+'\n',encoding='utf-8')
    (args.output/'index.html').write_text('<meta charset="utf-8"><title>GX standard imshow</title>'
        '<style>body{font:18px sans-serif;background:#eee}img{max-width:100%}</style>'
        '<h1>Standard Axes.imshow / native GPU</h1><h2>First</h2><img src="first.png">'
        '<h2>Updated cmap / clim / RGB data</h2><img src="updated.png">',encoding='utf-8')
    print(json.dumps(evidence,indent=2))


if __name__ == '__main__':
    main()
