"""Identical transparent color scenes for the explicitly authorized Agg/GX comparison."""
import argparse
import hashlib
import json
from pathlib import Path
import numpy as np
import matplotlib


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--backend', choices=['agg', 'gx'], required=True)
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--variant', choices=['basic', 'mixed'], default='basic')
    args = parser.parse_args()
    matplotlib.use('Agg' if args.backend == 'agg' else 'module://matplotlib_gx.frontend.backend', force=True)
    from matplotlib import pyplot as plt
    from matplotlib.patches import Rectangle
    from PIL import Image
    args.output.mkdir(parents=True, exist_ok=True)
    fig, axes = plt.subplots(1, 5, figsize=(12, 3), dpi=100)
    red, blue, alpha = ('red', 'blue', .5) if args.variant == 'basic' else ((.2,.6,.8),(.7,.3,.1),.35)
    if args.variant == 'mixed':
        fig.set_facecolor('#305070')
        for ax in axes:
            ax.set_facecolor('#8090a0')
    fig.subplots_adjust(left=.04, right=.99, bottom=.17, top=.85, wspace=.35)
    names = ['Line', 'Fill', 'Scatter', 'Image', 'Text']
    for ax, name in zip(axes, names):
        ax.set(xlim=(0., 1.), ylim=(0., 1.), title=name)
        ax.set_xticks([0., .5, 1.]); ax.set_yticks([0., .5, 1.])
    axes[0].plot([.1, .9], [.5, .5], color=red, alpha=alpha, linewidth=30)
    axes[0].plot([.5, .9], [.5, .5], color=blue, alpha=alpha, linewidth=30)
    axes[1].add_patch(Rectangle((.1, .15), .8, .7, facecolor=red, edgecolor='none', alpha=alpha))
    axes[1].add_patch(Rectangle((.5, .15), .4, .7, facecolor=blue, edgecolor='none', alpha=alpha))
    axes[2].scatter([.3, .7], [.5, .5], s=3000, facecolors=[red,blue],
                    edgecolors='none' if args.variant == 'basic' else blue, linewidths=4, alpha=alpha)
    rgba = np.zeros((8,8,4), dtype=np.uint8); rgba[...,0] = 255; rgba[...,3] = 128
    axes[3].imshow(rgba, extent=(.1,.9,.15,.85), interpolation='nearest', origin='lower', aspect='auto')
    axes[4].text(.5, .5, 'MMMM', ha='center', va='center', fontsize=28, color='black', alpha=.5)
    fig.canvas.draw()
    pixels = np.asarray(fig.canvas.buffer_rgba()).copy()
    samples = {}
    for index, positions in {0:[(.3,.5),(.7,.5)],1:[(.3,.5),(.7,.5)],2:[(.3,.5),(.7,.5)],3:[(.3,.5)]}.items():
        for position in positions:
            x,y = axes[index].transData.transform(position)
            samples[f'{names[index]}/{position}'] = pixels[pixels.shape[0]-1-int(y),int(x)].tolist()
    x0,y0 = axes[4].transData.transform((.1,.35)); x1,y1 = axes[4].transData.transform((.9,.65))
    crop = pixels[pixels.shape[0]-int(y1):pixels.shape[0]-int(y0),int(x0):int(x1),:3]
    samples['Text/darkest_rgb'] = crop.reshape(-1,3).min(axis=0).tolist()
    Image.fromarray(pixels).save(args.output/(args.backend+'.png'))
    np.save(args.output/(args.backend+'.npy'),pixels)
    result = dict(backend=args.backend,variant=args.variant,matplotlib=matplotlib.__version__,samples=samples,
                  preview_source_sha256=hashlib.sha256(Path(__file__).read_bytes()).hexdigest())
    if args.backend == 'gx':
        from matplotlib_gx import _native
        result['native_sha256'] = hashlib.sha256(Path(_native.__file__).read_bytes()).hexdigest()
    (args.output/(args.backend+'.json')).write_text(json.dumps(result,indent=2)+'\n',encoding='utf-8')
    print(json.dumps(result))
    plt.close(fig)


if __name__ == '__main__':
    main()
