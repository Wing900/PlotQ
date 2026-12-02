"""Frozen standard autoscale transactions, user dtype callbacks and lazy queries."""
import argparse
import datetime
import itertools
import json
import warnings
from contextlib import ExitStack
from pathlib import Path
from unittest.mock import patch
import numpy as np
from matplotlib import dates, ticker, scale as mscale, rc_context
from matplotlib.figure import Figure
from matplotlib.projections.polar import RadialLocator
from native_aspect_facade import compare

FIXTURE = Path(__file__).parents[1] / 'fixtures' / 'autoscale-facade.json'


def cases():
    scales = ['linear', 'log', 'symlog', 'asinh', 'logit', 'function', 'function32', 'function16', 'function_int', 'functionlog']
    for index, (scale, data, margin, tight, rounding) in enumerate(itertools.product(
            scales, ['finite', 'empty', 'single'], [0., .05, -.1, 'float32'], [False, True], [False, True])):
        yield dict(scale=scale, data=data, margin=margin, tight=tight, rounding=rounding,
                   shared=['', 'same', 'cross'][index % 3], reverse=bool(index % 2),
                   sticky=bool(index % 4), projection='rectilinear', operation='direct', locator='default')
    for projection, scale, margin in itertools.product(['3d', 'polar'], ['linear', 'log', 'symlog', 'function32', 'functionlog'], [0., .05, -.1]):
        yield dict(scale=scale, data='finite', margin=margin, tight=False, rounding=False,
                   shared='', reverse=True, sticky=False, projection=projection, operation='direct', locator='default')
    for locator, data, rounding in itertools.product(['date', 'category', 'multiple', 'linear', 'symlog', 'custom'], ['finite', 'single'], [False, True]):
        yield dict(scale='linear', data=data, margin=.05, tight=False, rounding=rounding,
                   shared='same', reverse=False, sticky=True, projection='rectilinear', operation='direct', locator=locator)
    for scale, margin in itertools.product(scales, ['array0','array1']):
        yield dict(scale=scale, data='finite', margin=margin, tight=True, rounding=False,
                   shared='same', reverse=False, sticky=False, projection='rectilinear', operation='direct', locator='default')
    for scale, shared in itertools.product(scales, ['', 'same', 'cross']):
        yield dict(scale=scale, data='finite', margin=.05, tight=False, rounding=False,
                   shared=shared, reverse=False, sticky=True, projection='rectilinear', operation='query', locator='default')


def evaluate(case, provider=False, guard=False):
    trace = []
    fig = Figure(figsize=(6, 4), dpi=100)
    axes = fig.add_subplot(projection=case['projection'])
    sibling = None
    scale = case['scale']
    actual_scale = 'function' if scale in ('function32', 'function16', 'function_int') else scale
    kwargs = {}
    if scale.startswith('function'):
        dtype = dict(function32=np.float32, function16=np.float16, function_int=np.int16).get(scale)
        def forward(values):
            array = np.asarray(values)
            trace.append(['forward', array.dtype.name, array.tolist()])
            result = array * 2 if scale == 'functionlog' else -array * 2
            return result.astype(dtype) if dtype else result
        def inverse(values):
            array = np.asarray(values)
            trace.append(['inverse', array.dtype.name, array.tolist()])
            return array / 2 if scale == 'functionlog' else -array / 2
        kwargs['functions'] = (forward, inverse)
    if case['projection'] != 'polar':
        axes.set_xscale(actual_scale, **kwargs)
    axes.set_yscale(actual_scale, **kwargs)
    if case['projection'] == '3d':
        axes.set_zscale(actual_scale, **kwargs)
    if case['reverse']:
        axes.invert_xaxis()
    if case['shared']:
        other_fig = Figure() if case['shared'] == 'cross' else fig
        sibling = other_fig.add_subplot(212)
        sibling.sharex(axes)
        other_fig.canvas.draw_idle = lambda: trace.append(['draw_idle'])
    values = np.array([.15, .75]) if scale == 'logit' else (np.array([.2, 8.]) if scale in ('log', 'functionlog') else np.array([-2., 8.]))
    if case['data'] == 'single':
        values = values[:1]
    if case['data'] != 'empty':
        plotted = list(datetime.datetime(2024, 1, day) for day in (1, 3))[:len(values)] if case['locator'] == 'date' else (['first', 'second'][:len(values)] if case['locator'] == 'category' else values)
        if case['projection'] == '3d':
            line, = axes.plot(plotted, values, values)
        else:
            line, = axes.plot(plotted, values)
        if case['sticky'] and case['locator'] not in ('date', 'category'):
            line.sticky_edges.x[:] = values.tolist()
        if sibling is not None:
            sibling.plot(plotted, values)
    if case['locator'] == 'date':
        axes.xaxis.set_major_locator(dates.DayLocator(interval=3))
    elif case['locator'] == 'multiple':
        axes.xaxis.set_major_locator(ticker.MultipleLocator(2.5, offset=.25))
    elif case['locator'] == 'linear':
        axes.xaxis.set_major_locator(ticker.LinearLocator(7))
    elif case['locator'] == 'symlog':
        axes.xaxis.set_major_locator(ticker.SymmetricalLogLocator(base=10, linthresh=2))
    elif case['locator'] == 'custom':
        class UserLocator(ticker.Locator):
            def nonsingular(self, lo, hi):
                trace.append(['locator', float(lo), float(hi)])
                return lo-1, hi+1
            def view_limits(self, lo, hi):
                trace.append(['view_limits', type(lo).__name__, type(hi).__name__, float(lo), float(hi)])
                return lo-.25, hi+.25
            def __call__(self):
                return []
        axes.xaxis.set_major_locator(UserLocator())
    margin = np.float32(.07) if case['margin'] == 'float32' else (np.array(.07) if case['margin']=='array0' else np.array([.07]) if case['margin']=='array1' else case['margin'])
    axes.set_xmargin(margin)
    axes.set_ymargin(margin)
    if case['projection'] == '3d':
        axes.set_zmargin(margin)
    for label, target in [('source', axes), ('sibling', sibling)]:
        if target is None:
            continue
        for name in target._axis_names:
            target.callbacks.connect(name+'lim_changed', lambda ax, label=label, name=name:
                trace.append(['callback', label, name, ax._axis_map[name].get_view_interval().tolist()]))
    trace.clear()
    error = None
    with warnings.catch_warnings(record=True) as caught, ExitStack() as stack:
        warnings.simplefilter('always')
        if guard:
            for cls in (ticker.Locator, ticker.LogLocator, ticker.LogitLocator, dates.DateLocator, dates.AutoDateLocator, RadialLocator):
                def forbidden(*args, cls=cls, **kwargs):
                    raise AssertionError('old '+cls.__name__+'.nonsingular executed')
                stack.enter_context(patch.object(cls, 'nonsingular', forbidden))
            for cls in (ticker.Locator, ticker.MaxNLocator, ticker.LogLocator, ticker.SymmetricalLogLocator,
                        ticker.LinearLocator, ticker.MultipleLocator, RadialLocator):
                def forbidden(*args, cls=cls, **kwargs):
                    raise AssertionError('old '+cls.__name__+'.view_limits executed')
                stack.enter_context(patch.object(cls, 'view_limits', forbidden))
            for cls in (mscale.LogTransform, mscale.SymmetricalLogTransform, mscale.AsinhTransform, mscale.LogitTransform,
                        mscale.InvertedLogTransform, mscale.InvertedSymmetricalLogTransform, mscale.InvertedAsinhTransform, mscale.LogisticTransform):
                def forbidden(*args, cls=cls, **kwargs):
                    raise AssertionError('old '+cls.__name__+' transform executed')
                stack.enter_context(patch.object(cls, 'transform_non_affine', forbidden))
        try:
            if provider:
                from matplotlib_gx.facade_autoscale import autoscale_view
                autoscale_view(axes, tight=case['tight'])
            elif case['operation'] == 'query':
                axes.get_xlim()
            else:
                axes.autoscale_view(tight=case['tight'])
        except Exception as exc:
            error = [type(exc).__name__, str(exc)]
    return dict(error=error, warnings=[[type(w.message).__name__, str(w.message)] for w in caught],
                limits=[axis.get_view_interval().tolist() for axis in axes._axis_map.values()],
                stale=dict(axes._stale_viewlims), tight=axes._tight, trace=trace,
                sibling=None if sibling is None else sibling.xaxis.get_view_interval().tolist())


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--capture', action='store_true')
    parser.add_argument('--provider', action='store_true')
    args = parser.parse_args()
    if args.capture:
        rows = []
        for case in cases():
            with rc_context({'axes.autolimit_mode':'round_numbers' if case['rounding'] else 'data'}):
                rows.append(dict(case=case, expected=evaluate(case)))
        FIXTURE.write_text(json.dumps(rows, indent=2, allow_nan=True), encoding='utf-8', newline='\n')
        print('captured', len(rows))
        return
    rows = json.loads(FIXTURE.read_text(encoding='utf-8'))
    checked = 0
    for index, row in enumerate(rows):
        case = row['case']
        if args.provider and (case['operation'] == 'query' or case['projection'] == '3d'):
            continue  # These require the actual static method dispatch.
        with rc_context({'axes.autolimit_mode':'round_numbers' if case['rounding'] else 'data'}):
            actual = evaluate(case, args.provider, guard=not args.provider)
        compare(actual, row['expected'], str(index))
        checked += 1
    print('verified', checked, 'autoscale transactions')


if __name__ == '__main__':
    main()
