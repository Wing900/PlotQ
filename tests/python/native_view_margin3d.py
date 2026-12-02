"""Frozen public 3D limit setter oracle, including user callbacks and scalar promotion."""
import argparse
import itertools
import json
import warnings
from pathlib import Path
import numpy as np
from matplotlib import rc_context
from matplotlib.figure import Figure
from native_aspect_facade import compare

FIXTURE = Path(__file__).parents[1] / 'fixtures' / 'view-margin3d.json'


def evaluate(case, provider=False):
    axes = Figure().add_subplot(projection='3d')
    trace = []
    scale = case['scale']
    actual = 'function' if scale in ('function32', 'function16', 'function_int') else scale
    options = {}
    if scale.startswith('function'):
        dtype = dict(function32=np.float32, function16=np.float16, function_int=np.int16).get(scale)
        def forward(values):
            array = np.asarray(values)
            trace.append(['forward', array.dtype.name, array.tolist()])
            output = array * 2 if scale == 'functionlog' else -array * 2
            return output.astype(dtype) if dtype else output
        def inverse(values):
            array = np.asarray(values)
            trace.append(['inverse', array.dtype.name, array.tolist()])
            return array / 2 if scale == 'functionlog' else -array / 2
        options['functions'] = (forward, inverse)
    name = case['axis']
    getattr(axes, 'set_'+name+'scale')(actual, **options)
    pair = [.2, .8] if scale == 'logit' else [1, 8]
    if case['pair_type'] == 'numpy32':
        pair = np.asarray(pair, dtype=np.float32)
    elif case['pair_type'] == 'mixed':
        pair = [float(pair[0]), np.float32(pair[1])]
    if case['reverse']:
        pair = pair[::-1]
    margin = np.float32(.07) if case['margin'] == 'numpy32' else case['margin']
    axes.callbacks.connect(name+'lim_changed', lambda ax:
        trace.append(['callback', ax._axis_map[name].get_view_interval().tolist()]))
    accepted = np.eye(4) * 7
    axes.M = accepted.copy()
    axes.invM = accepted.copy()
    trace.clear()
    output = error = None
    with warnings.catch_warnings(record=True) as caught:
        warnings.simplefilter('always')
        try:
            if provider:
                from matplotlib_gx.facade_autoscale import set_lim3d
                output = set_lim3d(axes, axes._axis_map[name], *pair, view_margin=margin, auto=None)
            else:
                output = getattr(axes, 'set_'+name+'lim')(*pair, view_margin=margin, auto=None)
        except Exception as exc:
            error = [type(exc).__name__, str(exc)]
    np.testing.assert_array_equal(axes.M, accepted)
    np.testing.assert_array_equal(axes.invM, accepted)
    return dict(output=output, error=error, limits=axes._axis_map[name].get_view_interval().tolist(),
                warnings=[[type(w.message).__name__, str(w.message)] for w in caught], trace=trace)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--capture', action='store_true')
    parser.add_argument('--provider', action='store_true')
    args = parser.parse_args()
    if args.capture:
        rows = []
        scales = ['linear', 'log', 'symlog', 'asinh', 'logit', 'function', 'function32', 'function16', 'function_int', 'functionlog']
        for index, (scale, pair_type, margin, automargin) in enumerate(itertools.product(
                scales, ['python', 'numpy32', 'mixed'], [None, 0, .02, -.1, 'numpy32'], [False, True])):
            case = dict(scale=scale, pair_type=pair_type, margin=margin, automargin=automargin,
                        reverse=bool(index % 2), axis='xyz'[index % 3])
            with rc_context({'axes3d.automargin':automargin}):
                rows.append(dict(case=case, expected=evaluate(case)))
        FIXTURE.write_text(json.dumps(rows, indent=2, allow_nan=True, default=lambda value: value.item()), encoding='utf-8', newline='\n')
        print('captured', len(rows))
        return
    rows = json.loads(FIXTURE.read_text(encoding='utf-8'))
    for index, row in enumerate(rows):
        with rc_context({'axes3d.automargin':row['case']['automargin']}):
            actual = evaluate(row['case'], args.provider)
        compare(actual, row['expected'], str(index))
    print('verified', len(rows), '3D margin setters; accepted matrices unchanged')


if __name__ == '__main__':
    main()
