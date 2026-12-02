"""Official setter oracle: warnings, shared callbacks, dates and user extensions."""
import argparse
import datetime
import itertools
import json
import warnings
from contextlib import ExitStack
from pathlib import Path
from unittest.mock import patch
import numpy as np
from matplotlib import ticker, dates
from matplotlib.figure import Figure
from matplotlib.projections.polar import RadialLocator
from native_aspect_facade import compare

FIXTURE = Path(__file__).parents[1] / 'fixtures' / 'range-setter-facade.json'


def cases():
    pairs = [(None, None), (-3, 9), (2, 2), (1e-30, 1e-30), (9, -3), (.2, .8), (-1, -1), (0, 1), (float('nan'), 1)]
    for scale, pair, shared, emit, auto in itertools.product(
            ['linear', 'log', 'symlog', 'asinh', 'logit', 'function', 'functionlog'],
            pairs, ['', 'same', 'cross'], [False, True], [None, True]):
        yield dict(scale=scale, pair=pair, shared=shared, emit=emit, auto=auto, locator='default', axis='x')
    for locator, pair in itertools.product(['auto_date', 'day', 'month', 'year', 'microsecond', 'category', 'custom'],
                                         [(2, 2), (9, -3), (None, None)]):
        yield dict(scale='linear', pair=pair, shared='same', emit=True, auto=None, locator=locator, axis='x')
    for scale, locator, pair in itertools.product(['linear', 'log', 'logit'],
            ['log_base2', 'log_basehalf', 'logit_locator', 'maxn', 'linear_locator', 'multiple', 'fixed'],
            [(0, 0), (2, 2), (-1, 1), (1e-30, 1e-30)]):
        yield dict(scale=scale, pair=pair, shared='', emit=True, auto=None, locator=locator, axis='x')
    for scale, pair in itertools.product(['linear', 'log'], pairs):
        yield dict(scale=scale, pair=pair, shared='', emit=True, auto=False, locator='default', axis='y', projection='polar')
    for pair in pairs:
        yield dict(scale='linear', pair=pair, shared='', emit=True, auto=False, locator='default', axis='z')


def evaluate(case, provider=None, guard=False):
    fig = Figure()
    axes = fig.add_subplot(projection='3d' if case['axis'] == 'z' else case.get('projection'))
    trace = []
    name = case['axis']
    axis = axes._axis_map[name]
    scale = case['scale']
    kwargs = dict(functions=(lambda x: np.asarray(x) * 2, lambda x: np.asarray(x) / 2)) if scale.startswith('function') else {}
    getattr(axes, 'set_'+name+'scale')(scale, **kwargs)
    initial = (.2, .8) if scale == 'logit' else ((.2, 8.) if scale in ('log', 'functionlog') else (-2., 8.))
    getattr(axes, 'set_'+name+'lim')(initial)
    sibling = None
    if case['shared']:
        other_fig = Figure() if case['shared'] == 'cross' else fig
        sibling = other_fig.add_subplot()
        sibling.sharex(axes)
        other_fig.canvas.draw_idle = lambda: trace.append(['draw_idle'])
    kind = case['locator']
    if kind in ('auto_date', 'day', 'month', 'year', 'microsecond'):
        locator = {'auto_date':dates.AutoDateLocator, 'day':dates.DayLocator,
                   'month':dates.MonthLocator, 'year':dates.YearLocator,
                   'microsecond':dates.MicrosecondLocator}[kind]()
        axis.set_major_locator(locator)
    elif kind in ('log_base2', 'log_basehalf', 'logit_locator', 'maxn', 'linear_locator', 'multiple', 'fixed'):
        locator = dict(log_base2=lambda: ticker.LogLocator(base=2), log_basehalf=lambda: ticker.LogLocator(base=.5),
                       logit_locator=ticker.LogitLocator, maxn=ticker.MaxNLocator,
                       linear_locator=ticker.LinearLocator, multiple=ticker.MultipleLocator,
                       fixed=lambda: ticker.FixedLocator([1, 2]))[kind]()
        axis.set_major_locator(locator)
    elif kind == 'category':
        axes.plot(['first', 'second'], [1, 2])
    elif kind == 'custom':
        class UserLocator(ticker.Locator):
            def nonsingular(self, lo, hi):
                trace.append(['user_locator', lo, hi])
                return lo-1, hi+2
            def __call__(self):
                return []
        axis.set_major_locator(UserLocator())
    for label, target in [('source', axes), ('sibling', sibling)]:
        if target is None:
            continue
        target.callbacks.connect(name+'lim_changed', lambda ax, label=label:
            trace.append(['callback', label, list(ax._axis_map[name].get_view_interval()),
                          ax._axis_map[name]._get_autoscale_on()]))
    # Clear pre-existing lazy autoscale to isolate exactly one setter transaction.
    for target in (axes, sibling):
        if target is not None:
            target._stale_viewlims[name] = False
            target._unstale_viewLim()
    trace.clear()
    result = error = None
    with warnings.catch_warnings(record=True) as caught, ExitStack() as stack:
        warnings.simplefilter('always')
        if guard:
            for cls in (ticker.Locator, ticker.LogLocator, ticker.LogitLocator,
                        dates.DateLocator, dates.AutoDateLocator, RadialLocator):
                def forbidden(*args, cls=cls, **kwargs):
                    raise AssertionError('old '+cls.__name__+'.nonsingular executed')
                stack.enter_context(patch.object(cls, 'nonsingular', forbidden))
        try:
            if provider:
                result = provider(axis, *case['pair'], emit=case['emit'], auto=case['auto'])
            else:
                result = axis._set_lim(*case['pair'], emit=case['emit'], auto=case['auto'])
        except Exception as exc:
            error = [type(exc).__name__, str(exc)]
    return dict(result=result, error=error, warnings=[[type(w.message).__name__, str(w.message)] for w in caught],
                limits=axis.get_view_interval().tolist(), auto=axis._get_autoscale_on(),
                stale=axes._stale_viewlims[name], sibling=None if sibling is None else sibling.xaxis.get_view_interval().tolist(),
                trace=trace)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--capture', action='store_true')
    parser.add_argument('--provider', action='store_true')
    args = parser.parse_args()
    if args.capture:
        rows = [dict(case=case, expected=evaluate(case)) for case in cases()]
        FIXTURE.write_text(json.dumps(rows, indent=2, allow_nan=True), encoding='utf-8', newline='\n')
        print('captured', len(rows))
        return
    provider = None
    if args.provider:
        from matplotlib_gx.facade_range import set_lim
        provider = set_lim
    rows = json.loads(FIXTURE.read_text(encoding='utf-8'))
    for index, row in enumerate(rows):
        compare(evaluate(row['case'], provider, guard=not args.provider), row['expected'], str(index))
    print('verified', len(rows), 'range setter transactions')


if __name__ == '__main__':
    main()
