"""Standard Axes.scatter -> PlotQ GPU -> explicit PNG readback (no Agg)."""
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
    fig, axes = plt.subplots(1, 2, sharey=True, figsize=(9, 4), dpi=120)
    t = np.linspace(0, 2*np.pi, 48, endpoint=False)
    points = np.column_stack((.5+.34*np.cos(t), .5+.34*np.sin(t)))
    circle = axes[0].scatter(points[:, 0], points[:, 1], s=70, color='#e84855',
                             edgecolors='#8b1635', linewidths=.6, marker='o', zorder=3)
    square = axes[1].scatter(points[:, 0], points[:, 1], s=55, color='#2584c6',
                             edgecolors='#123d69', linewidths=.6, marker='s', zorder=3)
    for ax in axes:
        ax.plot([.12, .88], [.25, .75], color='#444444', linewidth=2, zorder=2)
        ax.set(xlim=(0, 1), ylim=(0, 1), xlabel='Official data coordinates')
        ax.grid(color='#dddddd', linewidth=.7)
    axes[0].set(title='Circle: official PathCollection', ylabel='Shared linear Y')
    axes[1].set_title('Square: independent reversed X')
    axes[1].invert_xaxis()
    fig.subplots_adjust(left=.08, right=.97, bottom=.17, top=.84, wspace=.18)
    canvas = fig.canvas
    canvas.draw()
    first = canvas.buffer_rgba()
    Image.fromarray(first).save(args.output/'first.png')
    initial = canvas._gx_collections.stats()['accepted_data_bytes']
    canvas.draw()
    stable = dict(canvas._gx_receipt)
    circle.set_offsets(np.column_stack((.5+.30*np.cos(t), .5+.24*np.sin(t))))
    circle.set_facecolor('#f59e0b')
    square.set_sizes([100])
    square.set_facecolor('#0e9f6e')
    canvas.draw()
    updated = canvas.buffer_rgba()
    Image.fromarray(updated).save(args.output/'updated.png')
    evidence = dict(adapter=canvas._gx_renderer.stats(), latest_receipt=canvas._gx_receipt,
                    stable_receipt=stable, changed_channel_bytes=int(np.count_nonzero(first != updated)),
                    accepted_coordinate_bytes=canvas._gx_collections.stats()['accepted_data_bytes']-initial,
                    official_return_types=[type(circle).__name__, type(square).__name__])
    plt.close(fig)
    evidence['closed'] = canvas._gx_collections.stats()['closed']
    (args.output/'evidence.json').write_text(json.dumps(evidence, indent=2)+'\n', encoding='utf-8')
    (args.output/'index.html').write_text('<meta charset="utf-8"><title>PlotQ standard scatter</title>'
        '<style>body{font:18px sans-serif;background:#eee}img{max-width:100%}</style>'
        '<h1>PlotQ: standard Axes.scatter, native GPU, 4x MSAA</h1>'
        '<h2>First frame</h2><img src="first.png"><h2>Updated offsets / colors / sizes</h2>'
        '<img src="updated.png">', encoding='utf-8')
    print(json.dumps(evidence, indent=2))


if __name__ == '__main__':
    main()
