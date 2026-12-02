"""Independent Linear/MaxN direct entry and extension-dispatch acceptance."""
import argparse
import hashlib
import json
from pathlib import Path
import sys
import warnings
from types import SimpleNamespace


def configurations():
    for count in [0, 1, 5, 11]:
        yield dict(kind='linear', count=count)
    for bins in ['auto', 3, 9]:
        for minimum in [1, 2, 5]:
            for prune in [None, 'lower', 'upper', 'both']:
                for integer in [False, True]:
                    for symmetric in [False, True]:
                        for three_d in [False, True]:
                            yield dict(kind='max_n', bins=bins, minimum=minimum, prune=prune,
                                       integer=integer, symmetric=symmetric, three_d=three_d)


def evaluate():
    import matplotlib as mpl
    from matplotlib import ticker
    import numpy as np
    rows = []
    for config in configurations():
        for rounding in ['data', 'round_numbers']:
            mpl.rcParams['axes.autolimit_mode'] = rounding
            for limits in [(0., 1.), (-2.1, 9.7), (1e6, 1e6+4), (1., 1.),
                           (float('nan'), 1.), (-float('inf'), float('inf'))]:
                if config['kind'] == 'linear':
                    locator = ticker.LinearLocator(config['count'])
                else:
                    locator = ticker.MaxNLocator(config['bins'], min_n_ticks=config['minimum'],
                        prune=config['prune'], integer=config['integer'], symmetric=config['symmetric'])
                    locator.create_dummy_axis()
                    if config['three_d']:
                        locator.axis.axes = SimpleNamespace(name='3d')
                values = locator.tick_values(*limits)
                rows.append(dict(values=np.asarray(values).tolist(), type=type(values).__name__,
                                 dtype=str(getattr(values, 'dtype', ''))))
    # Both preset and raw-tick overrides keep their object/exception contracts.
    preset = ['opaque preset']
    locator = ticker.LinearLocator(5, presets={(0., 1.): preset})
    assert locator.tick_values(0., 1.) is preset
    trace = []
    original = np.array([-4., -1., 0., 2.])
    class Extension(ticker.MaxNLocator):
        def _raw_ticks(self, low, high):
            trace.append([low, high])
            return original
    extension = Extension(prune='both')
    selected = extension.tick_values(2., -2.)
    assert np.shares_memory(selected, original)
    rows.append(dict(preset_identity=True, extension_trace=trace, selected=selected.tolist()))
    for bins in [4, 'auto']:
        for behavior in ['raise', 'return', 'mutate']:
            trace = []
            sentinel = RuntimeError('tick-space sentinel')
            locator = ticker.MaxNLocator(bins)
            class SpaceAxis:
                def get_tick_space(self):
                    trace.append('get_tick_space')
                    if behavior == 'raise':
                        raise sentinel
                    if behavior == 'mutate':
                        locator.set_params(nbins=2, steps=[1, 3, 10], min_n_ticks=3, integer=True)
                        self.axes = SimpleNamespace(name='3d')
                    return 6
            locator.set_axis(SpaceAxis())
            try:
                result = locator.tick_values(0., 17.)
                outcome = dict(values=result.tolist())
            except Exception as error:
                outcome = dict(error=type(error).__name__, identity=error is sentinel)
            outcome.update(space_trace=trace, bins=locator._nbins,
                           integer=locator._integer, steps=locator._steps.tolist())
            rows.append(outcome)
    mpl.rcParams['axes.autolimit_mode'] = 'data'
    for kind, counts in [('linear', [0, 1, 3, 11, -1]), ('max_n', [3, 10])]:
        for count in counts:
            for limits in [(-1e308, 1e308), (1.6e308, 1.7e308), (1e300, 1.1e300)]:
                for policy in ['warn', 'raise', 'call', 'ignore']:
                    callbacks = []
                    old_callback = np.seterrcall(lambda text, flags: callbacks.append([text, flags]))
                    try:
                        with np.errstate(all=policy), warnings.catch_warnings(record=True) as caught:
                            warnings.simplefilter('always')
                            try:
                                locator = ticker.LinearLocator(count) if kind == 'linear' else ticker.MaxNLocator(count)
                                result = locator.tick_values(*limits)
                                row = dict(values=np.asarray(result).tolist(), type=type(result).__name__)
                            except Exception as error:
                                row = dict(error=type(error).__name__, message=str(error))
                        row.update(callbacks=callbacks, warnings=[str(w.message) for w in caught])
                        rows.append(row)
                    finally:
                        np.seterrcall(old_callback)
    return rows


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('mode', choices=['capture', 'check'])
    parser.add_argument('--fixture', type=Path, required=True)
    parser.add_argument('--site', type=Path)
    parser.add_argument('--static-site', type=Path)
    parser.add_argument('--report', type=Path)
    args = parser.parse_args()
    if args.site:
        sys.path.insert(0, str(args.site.resolve()))
    if args.static_site:
        sys.path.insert(0, str(args.static_site.resolve()))
    import matplotlib as mpl
    import numpy as np
    mpl.rcdefaults()
    if args.mode == 'capture':
        assert mpl.__version__ == '3.11.2'
        results = evaluate()
        args.fixture.write_text(json.dumps(results, indent=2)+'\n', encoding='utf-8', newline='\n')
        print('captured', len(results))
        return
    from matplotlib_gx import _native
    actual = evaluate()
    expected = json.loads(args.fixture.read_text(encoding='utf-8'))
    for index, (a, b) in enumerate(zip(actual, expected)):
        if 'values' in a:
            np.testing.assert_allclose(a.pop('values'), b.pop('values'), rtol=2e-14, atol=1e-15, err_msg=str(index))
        assert a == b, (index, a, b)
    import inspect
    from matplotlib import ticker
    for method in [ticker.LinearLocator.tick_values, ticker.MaxNLocator.tick_values, ticker.MaxNLocator._raw_ticks]:
        assert 'matplotlib_gx.facade_locator' in inspect.getsource(method)
    result = dict(cases=len(actual), static_source=True, matplotlib=mpl.__version__,
        oracle_sha256=hashlib.sha256(args.fixture.read_bytes()).hexdigest(),
        native_sha256=hashlib.sha256(Path(_native.__file__).read_bytes()).hexdigest())
    args.report.write_text(json.dumps(result, indent=2)+'\n', encoding='utf-8', newline='\n')
    print(result)


if __name__ == '__main__':
    main()
