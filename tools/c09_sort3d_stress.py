"""Generate f64 depth-key stress cases outside the visibility contract."""
import argparse
from pathlib import Path

import matplotlib
import numpy as np

from c09_sort3d_f64_control import project
from c09_sort3d_oracle import scene


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--output', type=Path, required=True)
    args = parser.parse_args()
    if (matplotlib.__version__, np.__version__) != ('3.11.2', '2.5.4'):
        raise SystemExit('Use the pinned baseline environment')
    _, ax = scene(0, 'persp')
    w = ax.get_proj()[3]
    eye_x = -w[3] / w[0]
    cases = [
        ('ortho', 45, [[0.75 + e, -0.75, 0.] for e in [0., 1e-8, 2e-8, -1e-8, 1e-6]]),
        ('persp', 0, [[eye_x - e, 0., 0.] for e in [1e-3, 1e-4, 2e-4, 1e-5, 3e-5]]),
        ('ortho', 0, [[(i % 2) * 0.5, (i - 64) / 128, 0.] for i in range(128)]),
    ]
    rows = []
    for projection, azim, pts in cases:
        xyz, projected = project(pts, azim, projection)
        depths = projected[:, 2]
        assert np.isfinite(depths).all()
        order = np.ma.argsort(np.ma.array(depths))[::-1]
        csv = lambda values: ','.join(map(str, values.tolist()))
        rows.append('\t'.join([projection, '0', str(azim), 'scatter', csv(depths),
                               csv(order), csv(xyz.ravel())]))
    args.output.write_text('\n'.join(rows) + '\n', encoding='utf-8', newline='\n')


if __name__ == '__main__':
    main()
