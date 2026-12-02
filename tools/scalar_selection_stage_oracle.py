"""Frozen official ScalarFormatter offset/order state and diagnostic contracts."""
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
    scenarios = [([], [0., 1.]), ([1.], [0., 2.]),
                 ([1., 2.], [0., 3.]), ([-2., 1.], [-3., 3.]),
                 ([10000., 10001.], [10000., 10001.]),
                 ([99999., 100001.], [99998., 100002.]),
                 ([-100001., -99999.], [-100002., -99998.]),
                 ([0., 1.], [3., 2.]),
                 ([float('nan'), 1.], [0., 2.]),
                 ([float('inf'), 1.], [0., 2.]),
                 ([1e-30, 2e-30], [0., 3e-30]),
                 ([1e308, 1.1e308], [1e308, 1.1e308])]
    for method in ['_compute_offset', '_set_order_of_magnitude']:
        for dtype in ['float16', 'float32', 'float64', 'int64', 'uint64']:
            for scenario, (values, view) in enumerate(scenarios):
                if dtype.startswith(('int', 'uint')) and (scenario >= 8 or (dtype == 'uint64' and scenario in (3, 6))):
                    continue
                if dtype != 'float64' and scenario == 11:
                    continue
                for threshold in [1, 4, 8]:
                    for policy in ['warn', 'raise', 'call', 'ignore']:
                        formatter = ScalarFormatter()
                        trace = []
                        class Axis:
                            def get_view_interval(self):
                                trace.append('view')
                                return np.array(view)
                        formatter.axis = Axis()
                        with np.errstate(all='ignore'):
                            formatter._locs = np.array(values, dtype=dtype)
                        formatter.offset = 7
                        formatter._orderOfMagnitude = 99
                        formatter._offset_threshold = threshold
                        old = np.seterrcall(lambda error, flags: trace.append([error, flags]))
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
                                    outcome = dict(error=type(error).__name__, args=error.args)
                            outcome.update(offset=encode(formatter.offset),
                                           offset_type=type(formatter.offset).__name__,
                                           order=encode(formatter._orderOfMagnitude),
                                           trace=trace, warnings=[str(w.message) for w in caught])
                        finally:
                            np.seterrcall(old)
                        rows.append(dict(method=method, dtype=dtype, scenario=scenario,
                                         threshold=threshold, policy=policy, outcome=outcome))
    for method, values, view, dtype, view_dtype in [
        ('_compute_offset', [1e308, 1.1e308], [1e308, 1.1e308], 'float64', 'float64'),
        ('_set_order_of_magnitude', [-1e308, 1e308], [-1e308, 1e308], 'float64', 'float64'),
        ('_set_order_of_magnitude', [1.], [1., 1.], 'float64', 'float64'),
        ('_set_order_of_magnitude', [-(2**63)], [-float(2**63), 0.], 'int64', 'float64'),
        ('_set_order_of_magnitude', [-60000., 60000.], [-60000., 60000.], 'float64', 'float16'),
        ('_set_order_of_magnitude', [-3e38, 3e38], [-3e38, 3e38], 'float64', 'float32'),
    ]:
        formatter = ScalarFormatter()
        class TypedAxis:
            def get_view_interval(self):
                return np.asarray(view, dtype=view_dtype)
        formatter.axis = TypedAxis()
        formatter._locs = np.asarray(values, dtype=dtype)
        formatter.offset = 7 if dtype != 'int64' else 0
        formatter._offset_threshold = 4
        formatter._orderOfMagnitude = 99
        trace = []
        def callback(error, flags):
            trace.append([error, flags])
            formatter._offset_threshold = 1
            formatter._powerlimits = (-100, 100)
        previous = np.seterrcall(callback)
        try:
            with np.errstate(all='call'):
                try:
                    if implementation is None:
                        getattr(formatter, method)()
                    else:
                        implementation[method](formatter)
                    outcome = {}
                except Exception as error:
                    outcome = dict(error=type(error).__name__, args=error.args)
            outcome.update(offset=encode(formatter.offset), offset_type=type(formatter.offset).__name__,
                           order=encode(formatter._orderOfMagnitude), trace=trace,
                           threshold=formatter._offset_threshold, limits=formatter._powerlimits)
            rows.append(dict(method=method, scenario='late-policy-and-error', values=values, dtype=dtype, view_dtype=view_dtype, outcome=outcome))
        finally:
            np.seterrcall(previous)
    if implementation is None:
        path.write_text(json.dumps(dict(matplotlib=mpl.__version__, cases=rows), indent=2)+'\n',
                        encoding='utf-8', newline='\n')
        print('captured', len(rows))
    else:
        reference = json.loads(path.read_text(encoding='utf-8'))['cases']
        assert len(reference) == len(rows)
        for index, (actual, expected) in enumerate(zip(rows, reference)):
            assert json.dumps(actual, sort_keys=True) == json.dumps(expected, sort_keys=True), (index, actual, expected)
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
