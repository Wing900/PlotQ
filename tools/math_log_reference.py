"""Capture official ticks/transforms/vector numeric layout on GX or Agg."""
import argparse
import json
from pathlib import Path
import sys


def main():
    parser = argparse.ArgumentParser(__doc__)
    parser.add_argument('--backend', choices=('gx', 'agg'), required=True)
    parser.add_argument('--output', type=Path, required=True)
    args = parser.parse_args(); args.output.mkdir(parents=True, exist_ok=False)
    import matplotlib
    matplotlib.use('module://matplotlib_gx.frontend.backend' if args.backend == 'gx' else 'Agg')
    import numpy as np
    from matplotlib import pyplot as plt
    from matplotlib.mathtext import MathTextParser
    from PIL import Image
    parser = MathTextParser('path')
    rows = []
    try:
        for entry in ('semilogx', 'semilogy', 'loglog'):
            fig, ax = plt.subplots(figsize=(6, 4), dpi=100)
            xy = np.array([[1, 1], [2, 8], [10, 3], [50, 30], [100, 100]], dtype=float)
            getattr(ax, entry)(*xy.T, 'o-', color='blue')
            ax.set(xlim=(.5, 150), ylim=(.5, 150))
            for phase in ('initial', 'view', 'reverse-resize'):
                if phase == 'view': ax.set_xlim(1.5, 120); ax.set_ylim(1.2, 120)
                if phase == 'reverse-resize':
                    ax.invert_xaxis(); ax.invert_yaxis(); fig.set_size_inches(7, 5); fig.set_dpi(125)
                fig.canvas.draw()
                renderer = fig.canvas.get_renderer()
                row = dict(entry=entry, phase=phase, transformed=ax.transData.transform(xy).tolist(), axes=[])
                for axis in (ax.xaxis, ax.yaxis):
                    labels = axis.get_ticklabels()
                    axis_data = dict(ticks=axis.get_majorticklocs().tolist(), labels=[t.get_text() for t in labels], numeric=[])
                    for label in labels:
                        text = label.get_text()
                        if not text.startswith('$'): continue
                        result = (parser.parse(text, fig.dpi, label.get_fontproperties()) if args.backend == 'agg'
                                  else renderer.numeric_math(text, label.get_fontproperties()))
                        axis_data['numeric'].append(dict(text=text, metrics=list(map(float, result[:3])),
                            glyphs=[[float(size), int(code), int(index), float(x), float(y)]
                                    for font, size, code, index, x, y in result.glyphs]))
                    row['axes'].append(axis_data)
                rows.append(row)
                Image.fromarray(np.asarray(fig.canvas.buffer_rgba())).save(args.output/f'{entry}-{phase}.png')
            plt.close(fig)
        if args.backend == 'gx': assert 'matplotlib.backends.backend_agg' not in sys.modules
    finally:
        plt.close('all')
        (args.output/'results.json').write_text(json.dumps(rows,indent=2),encoding='utf-8')


if __name__ == '__main__':
    main()
