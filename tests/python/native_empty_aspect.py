"""Frozen official empty-viewport box-aspect oracle, independent of GPU state."""
import argparse
import itertools
import json
from pathlib import Path
from unittest.mock import patch

import matplotlib
import numpy as np
from matplotlib.figure import Figure
from matplotlib.transforms import Bbox, BboxBase

FIXTURE = Path(__file__).parents[1] / 'fixtures' / 'empty-aspect.json'


def evaluate(case, guard=False):
    fig = Figure(figsize=case['size'])
    panel = fig.subfigures(1, 2)[1] if case['subfigure'] else fig
    axes = panel.add_axes([.13, .17, .73, .69], projection=case['projection'])
    axes.set_anchor(tuple(case['anchor']) if isinstance(case['anchor'], list) else case['anchor'])
    axes.set_xlim(8, -3)
    axes.set_ylim(.2, .8)
    axes.set_aspect('equal', adjustable='box')
    if case['projection'] == '3d':
        axes.set_zlim(-10, 20)
        axes.set_box_aspect((2, 3, 4))
    bounds = [.2, .25, *case['extent']]
    if case['explicit']:
        position = Bbox.from_bounds(*bounds)
    else:
        axes.set_position(bounds)
        position = None

    def forbidden(*args, **kwargs):
        raise AssertionError('old box-aspect solver executed')

    if guard:
        with patch.object(BboxBase, 'shrunk_to_aspect', forbidden), \
                patch.object(BboxBase, 'anchored', forbidden):
            axes.apply_aspect(position)
    else:
        axes.apply_aspect(position)
    limits = [axes.get_xlim(), axes.get_ylim()]
    if case['projection'] == '3d':
        limits.append(axes.get_zlim())
    return dict(position=axes._position.bounds, limits=limits)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--capture', action='store_true')
    args = parser.parse_args()
    if args.capture:
        assert matplotlib.__version__ == '3.11.2', matplotlib.__version__
        cases = [dict(size=size, anchor=anchor, extent=extent, explicit=explicit,
                      subfigure=subfigure, projection=projection)
                 for size, anchor, extent, explicit, subfigure, projection in itertools.product(
                     [(7, 4), (3, 8)], ['C', 'NE', (.2, .8)],
                     [(0., .4), (.4, 0.), (0., 0.)], [False, True],
                     [False, True], [None, '3d'])]
        rows = [dict(case=case, expected=evaluate(case)) for case in cases]
        FIXTURE.write_text(json.dumps(dict(version=matplotlib.__version__, rows=rows), indent=2),
                           encoding='utf-8', newline='\n')
        print('captured', len(rows), 'official empty box-aspect cases')
        return
    fixture = json.loads(FIXTURE.read_text(encoding='utf-8'))
    assert fixture['version'] == '3.11.2'
    for index, row in enumerate(fixture['rows']):
        actual = evaluate(row['case'], guard=True)
        for key in actual:
            np.testing.assert_allclose(actual[key], row['expected'][key],
                                       rtol=3e-14, atol=3e-14, err_msg=f'{index}/{key}')
    print('verified', len(fixture['rows']), 'empty box-aspect cases with old helpers blocked')


if __name__ == '__main__':
    main()
