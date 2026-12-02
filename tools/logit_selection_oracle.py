"""Freeze LogitFormatter selection-only state, diagnostics and partial failures."""
import argparse
import json
from pathlib import Path
import warnings


def capture(path, implementation=None, report=None):
    import matplotlib as mpl
    import numpy as np
    from matplotlib.ticker import LogitFormatter
    if implementation is None:
        assert mpl.__version__ == '3.11.2'
    mpl.rcdefaults()
    rows = []
    scenarios = [[], [.001, .01, .1, .5, .9, .99], [.02, .13, .25, .43, .61, .87],
                 [float('nan'), .13, .25], [.13, .25, float('nan')],
                 [float('inf'), .13, .25], [.13, 0., 1., -.1, 1.1], [.13]*8]
    for dtype in ['float64', 'float32', 'float16']:
        for values in scenarios:
            for minor in [False, True]:
                for threshold in [4, 25]:
                    for number in [0, 1, 3, 6]:
                        for policy in ['warn', 'raise', 'call', 'ignore']:
                            locs = np.array(values, dtype=dtype)
                            formatter = LogitFormatter(minor=minor, minor_threshold=threshold, minor_number=number)
                            labelled = formatter._labelled
                            labelled.add('old sentinel')
                            trace = []
                            previous = np.seterrcall(lambda error, flags: trace.append([error, flags]))
                            try:
                                with np.errstate(all=policy), warnings.catch_warnings(record=True) as caught:
                                    warnings.simplefilter('always')
                                    try:
                                        if implementation is None:
                                            formatter.set_locs(locs)
                                        else:
                                            implementation(formatter, locs)
                                        outcome = {}
                                    except Exception as error:
                                        outcome = dict(error=type(error).__name__, args=error.args)
                                labels = []
                                for item in formatter._labelled:
                                    value = float(item)
                                    labels.append([type(item).__name__, 'nan' if np.isnan(value) else value])
                                labels.sort(key=lambda v: (isinstance(v[1], str), str(v[1]) if isinstance(v[1], str) else v[1]))
                                outcome.update(labelled=labels, set_identity=formatter._labelled is labelled,
                                    copied_locs=formatter._locs is not locs, dtype=formatter._locs.dtype.name,
                                    callbacks=trace, warnings=[str(w.message) for w in caught])
                            finally:
                                np.seterrcall(previous)
                            rows.append(dict(values=values, dtype=dtype, minor=minor,
                                threshold=threshold, number=number, policy=policy, outcome=outcome))
    for dtype in ['float64', 'float32', 'float16']:
        for count in [6, 65, 129]:
            for kind in ['normal', 'nan', 'zero']:
                for number in [-1, 0, 3]:
                    for mutation in ['none', 'replace-empty', 'replace-long', 'modify-original', 'raise']:
                        trace = []
                        class TracedFormatter(LogitFormatter):
                            @property
                            def _minor_number(self):
                                trace.append('number')
                                return self._traced_number
                            @_minor_number.setter
                            def _minor_number(self, value):
                                self._traced_number = value
                        locs = np.linspace(.02, .87, count, dtype=dtype)
                        if kind == 'nan':
                            locs[-1] = np.nan
                        elif kind == 'zero':
                            locs[-1] = 0
                        formatter = TracedFormatter(minor=True, minor_threshold=1000, minor_number=number)
                        labelled = formatter._labelled
                        labelled.add('old sentinel')
                        sentinel = RuntimeError('Logit callback sentinel')
                        def callback(error, flags):
                            trace.append([error, flags])
                            if mutation == 'replace-empty':
                                formatter._locs = np.array([], dtype=dtype)
                            elif mutation == 'replace-long':
                                formatter._locs = np.zeros(count + 1, dtype=dtype)
                            elif mutation == 'modify-original':
                                locs[0] = .777
                            elif mutation == 'raise':
                                raise sentinel
                        previous = np.seterrcall(callback)
                        try:
                            with np.errstate(all='call'):
                                try:
                                    if implementation is None:
                                        formatter.set_locs(locs)
                                    else:
                                        implementation(formatter, locs)
                                    outcome = {}
                                except Exception as error:
                                    outcome = dict(error=type(error).__name__, args=error.args, sentinel=error is sentinel)
                            labels = []
                            for item in formatter._labelled:
                                value = float(item)
                                labels.append([type(item).__name__, 'nan' if np.isnan(value) else value])
                            labels.sort(key=lambda v: (isinstance(v[1], str), str(v[1]) if isinstance(v[1], str) else v[1]))
                            outcome.update(labelled=labels, set_identity=formatter._labelled is labelled,
                                           owner_count=len(formatter._locs), callbacks=trace)
                        finally:
                            np.seterrcall(previous)
                        rows.append(dict(scenario='late-owner-reads', dtype=dtype, count=count, kind=kind,
                                         number=number, mutation=mutation, outcome=outcome))
    for dtype, bits, storage in [('float16', 0x7c01, 'uint16'),
                                 ('float32', 0x7f800001, 'uint32'),
                                 ('float64', 0x7ff0000000000001, 'uint64')]:
        for first in [False, True]:
            for policy in ['warn', 'raise', 'call', 'ignore']:
                locs = np.array([.13, .25, .4], dtype=dtype)
                locs[0 if first else -1] = np.array([bits], dtype=storage).view(dtype)[0]
                formatter = LogitFormatter(minor=True, minor_number=1)
                trace = []
                previous = np.seterrcall(lambda error, flags: trace.append([error, flags]))
                try:
                    with np.errstate(all=policy), warnings.catch_warnings(record=True) as caught:
                        warnings.simplefilter('always')
                        try:
                            if implementation is None:
                                formatter.set_locs(locs)
                            else:
                                implementation(formatter, locs)
                            outcome = {}
                        except Exception as error:
                            outcome = dict(error=type(error).__name__, args=error.args)
                    outcome.update(labelled_count=len(formatter._labelled), callbacks=trace,
                                   warnings=[str(w.message) for w in caught])
                finally:
                    np.seterrcall(previous)
                rows.append(dict(scenario='signaling-nan', dtype=dtype, first=first, policy=policy, outcome=outcome))
    if implementation is None:
        path.write_text(json.dumps(dict(matplotlib=mpl.__version__, cases=rows), indent=2)+'\n',
                        encoding='utf-8', newline='\n')
        print('captured', len(rows))
    else:
        expected = json.loads(path.read_text(encoding='utf-8'))['cases']
        assert len(rows) == len(expected)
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
        from matplotlib_gx.facade_logit import logit_set_locs
        implementation = logit_set_locs
    capture(args.fixture, implementation, args.report)
