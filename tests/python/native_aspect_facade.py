"""Frozen official aspect oracle, including callback order and empty extents."""
import argparse
import itertools
import json
import logging
from pathlib import Path
import warnings
from contextlib import ExitStack
from unittest.mock import patch
import numpy as np
from matplotlib.figure import Figure

FIXTURE = Path(__file__).parents[1] / 'fixtures' / 'aspect-facade.json'


def cases():
    for scale, adjustable, reverse, data, anchor in itertools.product(
            ['linear', 'log', 'symlog', 'asinh', 'logit', 'function'],
            ['box', 'datalim'], [False, True], ['empty', 'finite', 'cross_domain'], ['C', 'SW']):
        yield dict(scale=scale, adjustable=adjustable, reverse=reverse, data=data, anchor=anchor,
                   share='', box_aspect=None, aspect=1.4, subfigure=False)
    for share, box_aspect, aspect in itertools.product(['x', 'y', 'xy', 'twin'], [None, .7], [1.4, 'auto']):
        yield dict(scale='linear', adjustable='datalim', reverse=True, data='finite', anchor='NE',
                   share=share, box_aspect=box_aspect, aspect=aspect, subfigure=True)


def run_case(case, provider=None, guard=False):
    fig = Figure(figsize=(7, 4), dpi=133)
    panel = fig.subfigures(1, 2)[1] if case['subfigure'] else fig
    axes = panel.add_axes([.13, .17, .73, .69])
    sibling = panel.add_axes([.1, .1, .2, .2])
    trace = []
    for name in 'xy':
        scale = case['scale']
        kwargs = {}
        if scale == 'function':
            def forward(values, name=name):
                trace.append(['forward', name, np.asarray(values).tolist()])
                return -np.asarray(values) * 2
            def inverse(values, name=name):
                trace.append(['inverse', name, np.asarray(values).tolist()])
                return -np.asarray(values) / 2
            kwargs['functions'] = (forward, inverse)
        getattr(axes, 'set_'+name+'scale')(scale, **kwargs)
        limits = [.15, .83] if scale == 'logit' else ([.3, 27.] if scale == 'log' else [-2., 8.])
        if name == 'y':
            limits = [.2, .7] if scale == 'logit' else ([.6, 12.] if scale == 'log' else [-1., 3.])
        getattr(axes, 'set_'+name+'lim')(limits[::-1] if case['reverse'] else limits)
    if case['data'] != 'empty':
        values = [[.25, .3], [.7, .6]] if case['scale'] == 'logit' else [[.4, .7], [7., 2.]]
        if case['data'] == 'cross_domain':
            values = [[-1., -2.], [2., 3.]]
        axes.update_datalim(values)
    if case['share'] == 'twin':
        axes._twinned_axes.join(axes, sibling)
    else:
        for name in case['share']:
            getattr(sibling, 'share'+name)(axes)
    if case['box_aspect'] is not None:
        axes.set_box_aspect(case['box_aspect'])
    axes.set_aspect(case['aspect'], adjustable=case['adjustable'], anchor=case['anchor'])
    for label, target in [('source', axes), ('sibling', sibling)]:
        for name in 'xy':
            target.callbacks.connect(name+'lim_changed', lambda ax, label=label, name=name:
                                     trace.append(['callback', label, name, list(ax.get_xlim()), list(ax.get_ylim())]))
    trace.clear()
    error = None
    with warnings.catch_warnings(), ExitStack() as stack:
        warnings.simplefilter('ignore')
        if guard:
            from matplotlib import scale as mscale
            from matplotlib.transforms import BboxBase
            def forbidden(*args, **kwargs):
                raise AssertionError('old builtin aspect solver executed')
            for transform in (mscale.LogTransform, mscale.SymmetricalLogTransform,
                              mscale.AsinhTransform, mscale.LogitTransform):
                stack.enter_context(patch.object(transform, 'transform_non_affine', forbidden))
            for method in ('shrunk_to_aspect', 'anchored'):
                stack.enter_context(patch.object(BboxBase, method, forbidden))
        try:
            if provider is None:
                axes.apply_aspect()
            else:
                provider(axes)
        except Exception as exc:
            error = [type(exc).__name__, str(exc)]
    # Read active position without triggering a second apply_aspect call.
    return dict(position=axes._position.bounds, limits=[axes.get_xlim(), axes.get_ylim()],
                sibling=[sibling.get_xlim(), sibling.get_ylim()], trace=trace, error=error)


def compare(actual, expected, path=''):
    if isinstance(expected, dict):
        for key in expected:
            compare(actual[key], expected[key], path+'/'+key)
    elif isinstance(expected, (list, tuple)):
        assert len(actual) == len(expected), (path, actual, expected)
        for index, (a, e) in enumerate(zip(actual, expected)):
            compare(a, e, path+'/'+str(index))
    elif isinstance(expected, (float, int)):
        np.testing.assert_allclose(actual, expected, rtol=3e-12, atol=3e-12, equal_nan=True, err_msg=path)
    else:
        assert actual == expected, (path, actual, expected)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--capture', action='store_true')
    parser.add_argument('--provider', action='store_true')
    args = parser.parse_args()
    logging.getLogger('matplotlib.axes._base').setLevel(logging.ERROR)
    if args.capture:
        rows = [dict(case=case, expected=run_case(case)) for case in cases()]
        FIXTURE.write_text(json.dumps(rows, indent=2, allow_nan=True), encoding='utf-8', newline='\n')
        print('captured', len(rows))
        return
    provider = None
    if args.provider:
        from matplotlib_gx.facade_aspect import apply_aspect
        provider = apply_aspect
    rows = json.loads(FIXTURE.read_text(encoding='utf-8'))
    for index, row in enumerate(rows):
        compare(run_case(row['case'], provider, guard=True), row['expected'], str(index))
    print('verified', len(rows), 'aspect cases with callback traces')


if __name__ == '__main__':
    main()
