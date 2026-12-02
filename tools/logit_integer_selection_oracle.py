"""Independent typed integer and mixed scalar Logit publication contracts."""
import argparse
import json
from pathlib import Path
import warnings
import sys
from ticker_direct_oracle import encode


def capture(path, implementation=None, report=None):
    import matplotlib as mpl
    import numpy as np
    from matplotlib.ticker import LogitFormatter
    if implementation is None:
        assert mpl.__version__ == '3.11.2'
    declarations = []
    for dtype in ['int8', 'uint8', 'int16', 'uint16', 'int32', 'uint32', 'int64', 'uint64', 'bool']:
        limits = [False, True] if dtype == 'bool' else [np.iinfo(dtype).min, np.iinfo(dtype).max]
        cases = [[], [0], [0, 1], limits, [limits[-1], 0, 1]]
        for index, values in enumerate(cases):
            declarations.append((f'{dtype}-{index}', np.asarray(values, dtype=dtype)))
    declarations += [('python-float', [.13, .25, .4]), ('python-large-float', [1e308, .13]),
                     ('numpy-large-float', [np.float64(1e308), .13]),
                     ('mixed-float', [np.float16(.13), np.float32(.25), .4]),
                     ('python-integer', [2, 3, 4]), ('python-large-integer', [2**80, 0, 1])]
    rows = []
    for name, original in declarations:
        for minor in [False, True]:
            for number in [0, 1, 4]:
                for policy in ['warn', 'raise', 'call', 'ignore']:
                    formatter = LogitFormatter(minor=minor, minor_number=number)
                    labelled = formatter._labelled
                    labelled.add('sentinel')
                    trace = []
                    previous = np.seterrcall(lambda error, flags: trace.append([error, flags]))
                    try:
                        with np.errstate(all=policy), warnings.catch_warnings(record=True) as caught:
                            warnings.simplefilter('always')
                            try:
                                if implementation is None:
                                    formatter.set_locs(original)
                                else:
                                    implementation(formatter, original)
                                outcome = {}
                            except Exception as error:
                                outcome = dict(error=type(error).__name__, args=error.args)
                        items = [[type(v).__name__, encode(v)] for v in formatter._labelled]
                        items.sort(key=lambda value: str(value))
                        outcome.update(labelled=items, set_identity=formatter._labelled is labelled,
                                       locations=encode(formatter._locs), callbacks=trace,
                                       warnings=[str(w.message) for w in caught])
                    finally:
                        np.seterrcall(previous)
                    rows.append(dict(name=name, minor=minor, number=number, policy=policy, outcome=outcome))
    for dtype in ['uint16', 'uint32', 'uint64']:
        for mutation in ['none', 'next-value', 'raise']:
            original = np.array([int(np.iinfo(dtype).max)-8, 1, 0], dtype=dtype)
            formatter = LogitFormatter(minor=True, minor_number=4)
            formatter._labelled.add('sentinel')
            trace = []
            sentinel = RuntimeError('integer scalar publication sentinel')
            def callback(error, flags):
                trace.append([error, flags])
                if mutation == 'next-value':
                    original[1] = 2
                elif mutation == 'raise':
                    raise sentinel
            previous = np.seterrcall(callback)
            try:
                with np.errstate(all='call'):
                    try:
                        if implementation is None:
                            formatter.set_locs(original)
                        else:
                            implementation(formatter, original)
                        outcome = {}
                    except Exception as error:
                        outcome = dict(error=type(error).__name__, args=error.args, sentinel=error is sentinel)
                items = [[type(v).__name__, encode(v)] for v in formatter._labelled]
                items.sort(key=lambda value: str(value))
                outcome.update(labelled=items, callbacks=trace, original=encode(original), locations=encode(formatter._locs))
            finally:
                np.seterrcall(previous)
            rows.append(dict(scenario='callback-before-next-item', dtype=dtype, mutation=mutation, outcome=outcome))
    if implementation is None:
        path.write_text(json.dumps(dict(matplotlib=mpl.__version__, numpy=np.__version__, python=sys.version, cases=rows), indent=2)+'\n',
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
