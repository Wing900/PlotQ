"""Independent dtype coverage for ndarray ufunc-extension callbacks."""
import argparse
import hashlib
import json
from pathlib import Path
import sys
import warnings


def capture():
    import numpy as np
    from matplotlib.ticker import LogitFormatter
    rows = []
    for policy in ['ignore','warn','raise']:
        for dtype in ['float16','float32','float64','int8','int16','int32','int64','complex64','complex128']:
            for raw in ([0,1,2,-1,127] if np.dtype(dtype).kind in 'iu' else [0., .1, .13, .5, float('nan')]):
                for shape in [(), (1,), (2,)]:
                    for wrap in [False, True]:
                        for fail_at in [0,1,4]:
                            trace = []
                            sentinel = RuntimeError('ufunc extension sentinel')
                            class Box(np.ndarray):
                                def __array_ufunc__(self, ufunc, method, *inputs, **kwargs):
                                    trace.append([ufunc.__name__, method])
                                    if fail_at and len(trace) == fail_at:
                                        raise sentinel
                                    inputs = tuple(np.asarray(v) if isinstance(v, Box) else v for v in inputs)
                                    result = getattr(ufunc, method)(*inputs, **kwargs)
                                    return result.view(Box) if wrap and isinstance(result, np.ndarray) else result
                            item = np.full(shape, raw, dtype=dtype).view(Box)
                            formatter = LogitFormatter(minor=True, minor_number=1)
                            error = identity = None
                            with np.errstate(all=policy), warnings.catch_warnings(record=True) as recorded:
                                warnings.simplefilter('always')
                                try:
                                    formatter.set_locs([item])
                                except Exception as exc:
                                    error = [type(exc).__name__, str(exc)]
                                    identity = exc is sentinel
                            rows.append(dict(policy=policy, dtype=dtype, raw=str(raw), shape=list(shape), wrap=wrap, fail_at=fail_at,
                                             trace=trace, error=error, identity=identity,
                                             warnings=[str(w.message) for w in recorded],
                                             labelled=sorted(map(str, formatter._labelled)),
                                             locs=(formatter._locs.tobytes().hex() if isinstance(formatter._locs, np.ndarray)
                                                   else repr(formatter._locs))))
    return rows


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--fixture', type=Path, required=True)
    parser.add_argument('--matplotlib-site', type=Path)
    parser.add_argument('--native-site', type=Path)
    parser.add_argument('--report', type=Path)
    args = parser.parse_args()
    if args.matplotlib_site:
        sys.path[:0] = [str(args.matplotlib_site.resolve()), str(args.native_site.resolve())]
    import matplotlib
    rows = capture()
    if not args.matplotlib_site:
        assert matplotlib.__version__ == '3.11.2'
        args.fixture.write_text(json.dumps(rows, indent=2)+'\n', encoding='utf-8', newline='\n')
        print('captured', len(rows))
        return
    expected = json.loads(args.fixture.read_text(encoding='utf-8'))
    assert len(expected) == len(rows)
    differences = [dict(expected=a, actual=b) for a, b in zip(expected, rows) if a != b]
    from matplotlib_gx import _native
    report = dict(cases=len(rows), differences=differences, accepted=not differences,
                  fixture_sha256=hashlib.sha256(args.fixture.read_bytes()).hexdigest(),
                  native_sha256=hashlib.sha256(Path(_native.__file__).read_bytes()).hexdigest())
    args.report.write_text(json.dumps(report, indent=2)+'\n', encoding='utf-8', newline='\n')
    print(dict(cases=len(rows), differences=len(differences)))
    if differences:
        raise SystemExit(1)


if __name__ == '__main__':
    main()
