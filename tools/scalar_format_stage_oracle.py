"""Independent ScalarFormatter private-stage diagnostics and callback ordering."""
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
    set_format = ScalarFormatter._set_format if implementation is None else implementation
    mpl.rcdefaults()
    rows = []
    for dtype in ['float64', 'float32', 'float16']:
        for values in [[], [1.], [0., 1.], [1., 1.], [float('nan'), 1.],
                       [float('inf'), 1.], [1e-38, 2e-38], [-1e308, 1e308]]:
            for order in [-5, 0, 5, 500]:
                for offset in [0., 1e300, np.float64(0.), np.float64(1e300)]:
                    for policy in ['warn', 'raise', 'call', 'ignore']:
                        formatter = ScalarFormatter()
                        formatter.create_dummy_axis()
                        formatter._format = 'previous format'
                        with np.errstate(all='ignore'):
                            formatter._locs = np.asarray(values, dtype=dtype)
                        formatter.offset = offset
                        formatter._orderOfMagnitude = order
                        trace = []
                        previous = np.seterrcall(lambda error, flags: trace.append([error, flags]))
                        try:
                            with np.errstate(all=policy), warnings.catch_warnings(record=True) as caught:
                                warnings.simplefilter('always')
                                try:
                                    set_format(formatter)
                                    outcome = {}
                                except Exception as error:
                                    outcome = dict(error=type(error).__name__, args=error.args)
                            outcome.update(format=formatter._format, callbacks=trace,
                                           warnings=[str(w.message) for w in caught])
                        finally:
                            np.seterrcall(previous)
                        rows.append(dict(locations=encode(formatter._locs), offset=offset,
                                         order=order, offset_type=type(offset).__name__, policy=policy, outcome=outcome))
    for dtype in ['int8', 'uint8', 'int16', 'uint16', 'int32', 'uint32', 'int64', 'uint64', 'bool']:
        limits = [False, True] if dtype == 'bool' else [np.iinfo(dtype).min, np.iinfo(dtype).max]
        for offset in [0, 1, -1, 2**80, np.int64(1), True]:
            for order in [0, 5]:
                for policy in ['warn', 'raise']:
                    formatter = ScalarFormatter()
                    formatter.create_dummy_axis()
                    formatter._locs = np.array(limits, dtype=dtype)
                    formatter.offset = offset
                    formatter._orderOfMagnitude = order
                    formatter._format = 'previous format'
                    with np.errstate(all=policy), warnings.catch_warnings(record=True) as caught:
                        warnings.simplefilter('always')
                        try:
                            set_format(formatter)
                            outcome = {}
                        except Exception as error:
                            outcome = dict(error=type(error).__name__, args=error.args)
                    outcome.update(format=formatter._format, warnings=[str(w.message) for w in caught])
                    rows.append(dict(locations=encode(formatter._locs), offset=encode(offset),
                        offset_type=type(offset).__name__, order=order, policy=policy, outcome=outcome))
    # A cast callback runs before the source reads _orderOfMagnitude.
    formatter = ScalarFormatter()
    formatter.create_dummy_axis()
    formatter._locs = np.array([1., 2.], dtype='float32')
    formatter.offset = 1e300
    formatter._orderOfMagnitude = 0
    formatter._format = 'previous format'
    trace = []
    def callback(error, flags):
        trace.append([error, flags])
        formatter._orderOfMagnitude = 500
    previous = np.seterrcall(callback)
    try:
        with np.errstate(all='call'):
            try:
                set_format(formatter)
                outcome = {}
            except Exception as error:
                outcome = dict(error=type(error).__name__, args=error.args)
        outcome.update(format=formatter._format, order=formatter._orderOfMagnitude, callbacks=trace)
        rows.append(dict(scenario='callback-before-exponent-read', outcome=outcome))
    finally:
        np.seterrcall(previous)
    # Weak-scalar conversion emits diagnostics before the source array loop.
    # An in-place mutation affects subtraction; replacing the owner attribute
    # retains the local array captured at method entry.
    for mutation in ['inplace-inf', 'inplace-nan', 'replace-owner']:
        class TracedFormatter(ScalarFormatter):
            def __init__(self):
                self.access = []
                super().__init__()
            @property
            def _orderOfMagnitude(self):
                self.access.append('read-order')
                return self._trace_order
            @_orderOfMagnitude.setter
            def _orderOfMagnitude(self, value):
                self._trace_order = value
        formatter = TracedFormatter()
        formatter.create_dummy_axis()
        formatter._locs = np.array([1., 2.], dtype='float32')
        formatter.offset = 1e300
        formatter._orderOfMagnitude = 0
        formatter._format = 'previous format'
        def mutate(error, flags):
            formatter.access.append([error, flags])
            if mutation == 'replace-owner':
                formatter._locs = np.array([99., 100.], dtype='float32')
            else:
                formatter._locs[0] = np.inf if mutation == 'inplace-inf' else np.nan
        previous = np.seterrcall(mutate)
        try:
            with np.errstate(all='call'):
                try:
                    set_format(formatter)
                    outcome = {}
                except Exception as error:
                    outcome = dict(error=type(error).__name__, args=error.args)
            outcome.update(format=formatter._format, trace=formatter.access,
                           locations=encode(formatter._locs))
            rows.append(dict(scenario='cast-before-array-loop', mutation=mutation, outcome=outcome))
        finally:
            np.seterrcall(previous)
    if implementation is not None:
        expected = json.loads(path.read_text(encoding='utf-8'))['cases']
        assert len(rows) == len(expected)
        for index, (actual, reference) in enumerate(zip(rows, expected)):
            assert json.dumps(actual, sort_keys=True) == json.dumps(reference, sort_keys=True), (index, actual, reference)
        from matplotlib_gx import _native
        import hashlib
        result = dict(cases=len(rows), oracle_sha256=hashlib.sha256(path.read_bytes()).hexdigest(), native_sha256=hashlib.sha256(Path(_native.__file__).read_bytes()).hexdigest())
        report.write_text(json.dumps(result, indent=2)+'\n', encoding='utf-8', newline='\n')
        print(result)
    else:
        path.write_text(json.dumps(dict(matplotlib=mpl.__version__, cases=rows), indent=2)+'\n',
                        encoding='utf-8', newline='\n')
        print('captured', len(rows))



if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--fixture', type=Path, required=True)
    parser.add_argument('--site', type=Path)
    parser.add_argument('--report', type=Path)
    args = parser.parse_args()
    if args.site:
        import sys
        sys.path.insert(0, str(args.site.resolve()))
        from matplotlib_gx.facade_formatter import scalar_set_format
        capture(args.fixture, scalar_set_format, args.report)
    else:
        capture(args.fixture)
