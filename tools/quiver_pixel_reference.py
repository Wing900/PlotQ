"""Independent-process old/new Quiver solver comparison on one GX renderer.

The reference adapter lives under tests/fixtures and never enters the wheel.
"""
import argparse
import hashlib
import importlib.util
import json
from pathlib import Path

import numpy as np
import matplotlib
matplotlib.use('module://matplotlib_gx.frontend.backend', force=True)
from matplotlib import pyplot as plt
from matplotlib_gx import _native
from matplotlib_gx.frontend import semantics


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--mode', choices=['native', 'reference'], required=True)
    parser.add_argument('--output', type=Path, required=True)
    args = parser.parse_args()
    assert matplotlib.__version__ == '3.11.2'
    root = Path(__file__).resolve().parents[1]
    fixture = root / 'tests/fixtures/quiver-reference/adapter.py'
    if args.mode == 'reference':
        spec = importlib.util.spec_from_file_location(
            'matplotlib_gx.frontend.artists._quiver_reference', fixture)
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
        semantics._QuiverAdapter = module._QuiverAdapter
    args.output.mkdir(parents=True, exist_ok=True)
    frames = []
    for i in range(12):
        fig, ax = plt.subplots(figsize=(5, 4), dpi=[72, 100, 150][i % 3])
        ax.set(xlim=(-2, 2), ylim=(-1.5, 1.5), xlabel='x', ylabel='y', title='Vector field')
        angle = ['uv', 'xy', np.array([90., 0., -45.])][i % 3]
        q = ax.quiver([-.7, .2, .7], [-.2, .4, -.4],
                      np.ma.array([.7, .0001, -.4], mask=[False, False, i % 4 == 0]),
                      [.3, .0002, .2], angles=angle,
                      units=['width', 'height', 'inches', 'xy'][i % 4],
                      scale_units=['xy', None, 'width'][i % 3],
                      scale=None if i % 4 == 1 else 2., width=.035,
                      pivot=['tail', 'middle', 'tip'][i % 3],
                      color=['red', 'blue', 'green'], edgecolor='black', linewidth=.7)
        for update in range(3):
            if update == 1:
                q.set_UVC([.4, .0001, .2], [.7, .0002, -.3])
                q.set_offsets([[.2, -.4], [-.8, .2], [.6, .3]])
            elif update == 2:
                q.set_facecolor(['green', 'red', 'blue'])
                q.set_linewidth(.9)
                ax.set_xlim(2, -2)
                fig.set_dpi(fig.dpi * 1.2)
            fig.canvas.draw()
            pixels = np.asarray(fig.canvas.buffer_rgba()).copy()
            name = f'{i:02d}-{update}.npy'
            np.save(args.output / name, pixels)
            frames.append(dict(file=name, shape=list(pixels.shape),
                               sha256=hashlib.sha256(pixels.tobytes()).hexdigest()))
        plt.close(fig)
    manifest = dict(mode=args.mode, matplotlib=matplotlib.__version__,
                    binary_sha256=hashlib.sha256(Path(_native.__file__).read_bytes()).hexdigest(),
                    reference_sha256=hashlib.sha256(fixture.read_bytes()).hexdigest(), frames=frames)
    (args.output / 'manifest.json').write_text(json.dumps(manifest, indent=2), encoding='utf-8')
    print(json.dumps(dict(mode=args.mode, frames=len(frames), binary_sha256=manifest['binary_sha256'])))


if __name__ == '__main__':
    main()
