"""Independent square-viewport oracle for the standard Axes3D override."""
import argparse
import itertools
import json
from contextlib import ExitStack
from pathlib import Path
from unittest.mock import patch
import numpy as np
from matplotlib.figure import Figure
from matplotlib.transforms import Bbox, BboxBase

FIXTURE = Path(__file__).parents[1] / 'fixtures' / 'aspect3d-facade.json'


def evaluate(case, provider=None, guard=False):
    fig = Figure(figsize=case['size'], dpi=case['dpi'])
    panel = fig.subfigures(1, 2)[1] if case['subfigure'] else fig
    axes = panel.add_axes([.13, .17, .73, .69], projection='3d')
    axes.set_anchor(tuple(case['anchor']) if isinstance(case['anchor'], list) else case['anchor'])
    axes.set_box_aspect(case['box'])
    axes.set_xlim(8, -3)
    axes.set_ylim(.2, .8)
    axes.set_zlim(-10, 20)
    position = Bbox.from_bounds(.2, .25, .6, .5) if case['explicit'] else None
    with ExitStack() as stack:
        if guard:
            def forbidden(*args, **kwargs):
                raise AssertionError('old 3D aspect solver executed')
            for name in ('shrunk_to_aspect', 'anchored'):
                stack.enter_context(patch.object(BboxBase, name, forbidden))
        if provider:
            provider(axes, position)
        else:
            axes.apply_aspect(position)
    return dict(position=axes._position.bounds, limits=[axes.get_xlim(), axes.get_ylim(), axes.get_zlim()])


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--capture', action='store_true')
    parser.add_argument('--provider', action='store_true')
    args = parser.parse_args()
    if args.capture:
        cases = [dict(size=size, dpi=dpi, anchor=anchor, subfigure=subfigure,
                      box=box, explicit=explicit)
                 for size, dpi, anchor, subfigure, box, explicit in itertools.product(
                     [(7, 4), (3, 8)], [72, 144], ['C', 'NE', (.2, .8)],
                     [False, True], [(1, 1, 1), (2, 3, 4)], [False, True])]
        rows = [dict(case=case, expected=evaluate(case)) for case in cases]
        FIXTURE.write_text(json.dumps(rows, indent=2), encoding='utf-8', newline='\n')
        print('captured', len(rows))
        return
    provider = None
    if args.provider:
        from matplotlib_gx.facade_aspect3d import apply_aspect
        provider = apply_aspect
    rows = json.loads(FIXTURE.read_text(encoding='utf-8'))
    for index, row in enumerate(rows):
        actual = evaluate(row['case'], provider, guard=True)
        for key in actual:
            np.testing.assert_allclose(actual[key], row['expected'][key], rtol=3e-14, atol=3e-14, err_msg=f'{index}/{key}')
    print('verified', len(rows), '3D aspect cases')


if __name__ == '__main__':
    main()
