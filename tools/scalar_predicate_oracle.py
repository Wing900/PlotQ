"""Independent weak-view cast, live-array mutation and failure ordering oracle."""
import argparse
import json
from pathlib import Path
import warnings
from ticker_direct_oracle import encode


def capture(path, implementation=None, report=None):
    import matplotlib as mpl
    import numpy as np
    from matplotlib.ticker import ScalarFormatter
    if implementation is None:
        assert mpl.__version__ == '3.11.2'
    mpl.rcdefaults()
    rows = []
    for method in ['_compute_offset', '_set_order_of_magnitude']:
        for dtype in ['float16', 'float32', 'float64']:
            for view_kind in ['python', 'numpy64']:
                for mutation in ['none', 'nan-first', 'nan-second', 'replace-owner', 'raise']:
                    for policy in ['warn', 'raise', 'call', 'ignore']:
                        formatter = ScalarFormatter()
                        original = np.asarray([1., 2.], dtype=dtype)
                        formatter._locs = original
                        formatter.offset = 0
                        formatter._orderOfMagnitude = 19
                        trace = []
                        sentinel = RuntimeError('predicate callback sentinel')
                        class Axis:
                            def get_view_interval(self):
                                trace.append('view')
                                view = [-1e300, 1e300]
                                return np.asarray(view) if view_kind == 'numpy64' else view
                        formatter.axis = Axis()
                        def callback(error, flags):
                            trace.append([error, flags])
                            if mutation == 'nan-first':
                                original[0] = np.nan
                            elif mutation == 'nan-second':
                                original[1] = np.nan
                            elif mutation == 'replace-owner':
                                formatter._locs = np.asarray([20., 21.], dtype=dtype)
                            elif mutation == 'raise':
                                raise sentinel
                        previous = np.seterrcall(callback)
                        try:
                            with np.errstate(all=policy), warnings.catch_warnings(record=True) as caught:
                                warnings.simplefilter('always')
                                try:
                                    if implementation is None:
                                        getattr(formatter, method)()
                                    else:
                                        implementation[method](formatter)
                                    outcome = {}
                                except Exception as error:
                                    outcome = dict(error=type(error).__name__, args=error.args,
                                                   sentinel=error is sentinel)
                            outcome.update(offset=encode(formatter.offset), order=formatter._orderOfMagnitude,
                                           trace=trace, original=encode(original), locations=encode(formatter._locs),
                                           same_array=formatter._locs is original,
                                           warnings=[str(w.message) for w in caught])
                        finally:
                            np.seterrcall(previous)
                        rows.append(dict(method=method, dtype=dtype, view_kind=view_kind,
                                         mutation=mutation, policy=policy, outcome=outcome))
    if implementation is None:
        path.write_text(json.dumps(dict(matplotlib=mpl.__version__, cases=rows), indent=2)+'\n',
                        encoding='utf-8', newline='\n')
        print('captured', len(rows))
    else:
        expected = json.loads(path.read_text(encoding='utf-8'))['cases']
        assert len(expected) == len(rows)
        for index, (actual, reference) in enumerate(zip(rows, expected)):
            assert json.dumps(actual, sort_keys=True) == json.dumps(reference, sort_keys=True), (index, actual, reference)
        import hashlib
        from matplotlib_gx import _native
        result = dict(cases=len(rows), oracle_sha256=hashlib.sha256(path.read_bytes()).hexdigest(),
                      native_sha256=hashlib.sha256(Path(_native.__file__).read_bytes()).hexdigest())
        report.write_text(json.dumps(result, indent=2)+'\n', encoding='utf-8', newline='\n')
        print(result)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--fixture', type=Path, required=True)
    parser.add_argument('--site', type=Path)
    parser.add_argument('--report', type=Path)
    args = parser.parse_args()
    implementation = None
    if args.site:
        import sys
        sys.path.insert(0, str(args.site.resolve()))
        from matplotlib_gx.facade_formatter import scalar_compute_offset, scalar_set_order
        implementation = dict(_compute_offset=scalar_compute_offset, _set_order_of_magnitude=scalar_set_order)
    capture(args.fixture, implementation, args.report)
