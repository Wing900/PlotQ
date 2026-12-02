"""Freeze display-distance sampling from the isolated Matplotlib baseline."""
import hashlib
import json
from pathlib import Path

import matplotlib
import matplotlib.lines as lines
import numpy as np
from matplotlib.figure import Figure
from matplotlib.path import Path as MplPath
from matplotlib.transforms import Affine2D


def rust(value):
    if isinstance(value, (list, tuple, np.ndarray)):
        return '[' + ', '.join(rust(item) for item in value) + ']'
    if np.isnan(value):
        return 'f64::NAN'
    return repr(float(value))


def main():
    assert matplotlib.__version__ == '3.11.2'
    root = Path(__file__).resolve().parents[1]
    sources = [np.array([[0., 0.], [1., 0.], [1., 2.], [3., 2.], [4., 3.]]),
               np.array([[0., 0.], [0., 0.], [1., 2.], [np.nan, 0.], [3., -2.], [3., -2.], [7., 1.]]),
               np.array([[0., 0.], [.5, .25], [1., .75], [1.5, 1.], [3., 4.]])]
    output = ['// Generated from isolated Matplotlib 3.11.2; exact selected indices.']
    for index, points in enumerate(sources):
        output += ['#[rustfmt::skip]', f'const POINTS_{index}: &[[f64; 2]] = &{rust(points)};']
    output += ['#[rustfmt::skip]', 'const REFERENCE: &[SelectionCase] = &[']
    count = 0
    for index, points in enumerate(sources):
        for affine in ([10., 0., 0., 20., 2., 3.], [100., 0., 0., -30., 0., 0.], [2., 3., -1., 4., 10., -5.]):
            transform = Affine2D.from_values(*affine)
            for size in ([600., 400.], [50., 80.]):
                figure = Figure(figsize=(size[0]/100, size[1]/100), dpi=100)
                ax = figure.add_axes([0., 0., 1., 1.])
                for start in (-.3, 0., .1, 1.):
                    for step in (1e-12, .01, .1, 1., 10.):
                        selected = lines._mark_every_path((start, step), MplPath(points), transform, ax).vertices
                        indices = [int(np.nonzero(np.all(points == point, axis=1))[0][0]) for point in selected]
                        output.append(f'    (POINTS_{index}, {start!r}, {step!r}, {rust(affine)}, {rust(size)}, &{indices!r}),')
                        count += 1
    output += ['];', '']
    destination = root / 'src-core/gx-engine/src/geometry/markevery/selection_reference.rs'
    destination.parent.mkdir(parents=True, exist_ok=True)
    destination.write_text('\n'.join(output), encoding='utf-8', newline='\n')
    manifest = dict(matplotlib=matplotlib.__version__, numpy=np.__version__, cases=count,
                    lines_sha256=hashlib.sha256(Path(lines.__file__).read_bytes()).hexdigest(),
                    fixture_sha256=hashlib.sha256(destination.read_bytes()).hexdigest())
    (root / 'reports/native-markevery-reference.json').write_text(json.dumps(manifest, indent=2)+'\n', encoding='utf-8', newline='\n')
    print(json.dumps(manifest))


if __name__ == '__main__':
    main()
