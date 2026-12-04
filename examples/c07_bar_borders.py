"""PlotQ standard bar borders: opaque, translucent, hollow and Setter updates."""
import argparse
import json
from pathlib import Path
import numpy as np
import matplotlib
matplotlib.use('module://plotq.frontend.backend', force=True)
from matplotlib import pyplot as plt
from PIL import Image


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--output', type=Path, required=True)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=False)
    fig, axes = plt.subplots(1, 2, figsize=(9, 4), dpi=120)
    bars = axes[0].bar([0, 1, 2], [2, 3, -1], color='#65b7e5',
                       edgecolor='#153b60', linewidth=3, zorder=3)
    hollow = axes[1].barh([0, 1, 2], [2, 3, 1.5], facecolor='none',
                          edgecolor=(.05, .45, .3, .6), linewidth=5, zorder=3)
    axes[0].set(title='Centered miter border', xlabel='Category', ylabel='Value', ylim=(-1.5, 4.))
    axes[1].set(title='Hollow / translucent edges', xlabel='Value', ylabel='Category', xlim=(-.3, 3.7))
    axes[1].invert_yaxis()
    for ax in axes:
        ax.grid(color='#dddddd', linewidth=.7, zorder=0)
    fig.subplots_adjust(left=.08, right=.97, bottom=.17, top=.84, wspace=.28)
    canvas = fig.canvas
    canvas.draw()
    first = canvas.buffer_rgba()
    Image.fromarray(first).save(args.output/'first.png')
    bars[1].set_height(3.5)
    bars[1].set_edgecolor('#a51432')
    bars[1].set_facecolor('#fda4af')
    bars[1].set_linewidth(5)
    hollow[1].set_edgecolor((.8, .2, .05, .5))
    hollow[1].set_linewidth(8)
    canvas.draw()
    updated = canvas.buffer_rgba()
    Image.fromarray(updated).save(args.output/'updated.png')
    evidence = dict(renderer=canvas._gx_renderer.stats(), receipt=canvas._gx_receipt,
                    changed_channel_bytes=int(np.count_nonzero(first != updated)))
    plt.close(fig)
    evidence['closed'] = canvas._gx_renderer.stats()['closed']
    (args.output/'evidence.json').write_text(json.dumps(evidence, indent=2)+'\n', encoding='utf-8')
    (args.output/'index.html').write_text('<meta charset="utf-8"><title>PlotQ bordered bars</title>'
        '<style>body{font:18px sans-serif;background:#eee}img{max-width:100%}</style>'
        '<h1>PlotQ standard bordered bar / barh</h1><h2>First</h2><img src="first.png">'
        '<h2>Updated height / width / colors</h2><img src="updated.png">', encoding='utf-8')
    print(json.dumps(evidence, indent=2))


if __name__ == '__main__':
    main()
