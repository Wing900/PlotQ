"""Independent NumPy scalar-subclass dtype and callback audit."""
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
    for base in [np.complex64, np.complex128, np.clongdouble, np.float16, np.float32, np.float64, np.longdouble, np.int8, np.int16, np.int32, np.int64, np.uint8, np.uint16, np.uint32, np.uint64]:
      for raw in ([0j, 1j, .13+.04j, .5+0j, complex(float('nan'), 0)] if issubclass(base, np.complexfloating) else ([0, 1, 10, 100, int(np.iinfo(base).min), int(np.iinfo(base).max)] if issubclass(base, np.integer) else [0., .1, .13, .5, float('nan')])):
        for behavior in ['complex', 'real', 'self']:
            for fail_at in range(10):
                trace = []
                sentinel = RuntimeError('complex extension sentinel')
                def record(name):
                    trace.append(name)
                    if fail_at and len(trace) == fail_at:
                        raise sentinel
                class Box(base):
                    __hash__ = base.__hash__
                    def __complex__(self):
                        record('complex')
                        return complex(self.real, self.imag)
                    def __eq__(self, value):
                        record('eq')
                        return base.__eq__(self, value)
                    def __abs__(self):
                        record('abs')
                        return base.__abs__(self)
                    def __rsub__(self, value):
                        record('rsub')
                        result = base.__rsub__(self, value)
                        return result.real if behavior == 'real' else (Box(result) if behavior == 'self' else result)
                    def __rmul__(self, value):
                        record('rmul')
                        result = base.__rmul__(self, value)
                        return result.real if behavior == 'real' else (Box(result) if behavior == 'self' else result)
                    def __round__(self, ndigits=None):
                        record('round')
                        raw = float(self.real) if issubclass(base, np.complexfloating) else base.__float__(self)
                        return round(raw, ndigits)
                    def __float__(self):
                        record('float')
                        return float(self.real) if issubclass(base, np.complexfloating) else base.__float__(self)
                source = [Box(raw)]
                formatter = LogitFormatter(minor=True, minor_number=1)
                error = identity = None
                with np.errstate(all='ignore'), warnings.catch_warnings(record=True) as recorded:
                    warnings.simplefilter('always')
                    try:
                        formatter.set_locs(source)
                    except Exception as exc:
                        error = [type(exc).__name__, str(exc)]
                        identity = exc is sentinel
                rows.append(dict(dtype=base.__name__, raw=str(raw), behavior=behavior, fail_at=fail_at,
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
