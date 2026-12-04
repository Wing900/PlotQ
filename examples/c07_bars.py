"""Standard bar/barh via PlotQ, explicit RGBA readback to PNG."""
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
    bars = axes[0].bar([0, 1, 2, 3], [2, 3, -1, 1.5], color='#2584c6', edgecolor='none', zorder=3)
    axes[0].bar([0, 1], [.8, .5], bottom=[2, 3], color='#f59e0b', edgecolor='none', zorder=3)
    horizontal = axes[1].barh([0, 1, 2, 3], [2, -1, 3, 1.5], color='#0e9f6e', edgecolor='none', zorder=3)
    axes[1].invert_yaxis()
    axes[0].set(title='Standard bar: signed / stacked', xlabel='Category', ylabel='Value', ylim=(-1.5, 4.5))
    axes[1].set(title='Standard barh: reversed Y', xlabel='Value', ylabel='Category', xlim=(-1.5, 4.))
    for ax in axes:
        ax.grid(color='#dddddd', linewidth=.7, zorder=0)
    fig.subplots_adjust(left=.08, right=.97, bottom=.17, top=.84, wspace=.28)
    canvas = fig.canvas
    canvas.draw()
    first = canvas.buffer_rgba()
    Image.fromarray(first).save(args.output/'first.png')
    bars[3].set_height(3.8)
    bars[3].set_facecolor('#e84855')
    horizontal[1].set_width(-.6)
    horizontal[2].set_facecolor('#f59e0b')
    canvas.draw()
    updated = canvas.buffer_rgba()
    Image.fromarray(updated).save(args.output/'updated.png')
    evidence = dict(renderer=canvas._gx_renderer.stats(), latest_receipt=canvas._gx_receipt,
                    changed_channel_bytes=int(np.count_nonzero(first != updated)),
                    returns=[type(bars).__name__, type(horizontal).__name__])
    plt.close(fig)
    evidence['closed'] = canvas._gx_renderer.stats()['closed']
    (args.output/'evidence.json').write_text(json.dumps(evidence, indent=2)+'\n', encoding='utf-8')
    (args.output/'index.html').write_text('<meta charset="utf-8"><title>PlotQ standard bars</title>'
        '<style>body{font:18px sans-serif;background:#eee}img{max-width:100%}</style>'
        '<h1>PlotQ standard bar / barh</h1><h2>First</h2><img src="first.png">'
        '<h2>Updated height / width / color</h2><img src="updated.png">', encoding='utf-8')
    print(json.dumps(evidence, indent=2))


if __name__ == '__main__':
    main()
