"""Independent ScalarFormatter callback resizing and broadcast source audit."""
import argparse
import hashlib
import json
from pathlib import Path
import sys
import warnings


def capture():
    import numpy as np
    from matplotlib.ticker import ScalarFormatter
    rows = []
    for method in ['_compute_offset', '_set_order_of_magnitude', '_set_format']:
        for shape in [(3,), (1, 3), (3, 1)]:
            for action in ['empty', 'single', 'two', 'grow', 'matrix', 'reshape', 'replace']:
                for when in [1, 2]:
                    for policy in ['mutate', 'mutate_raise']:
                        source = np.array([1., 2., 3.], dtype='float16').reshape(shape).copy()
                        formatter = ScalarFormatter()
                        formatter.create_dummy_axis()
                        formatter.axis.get_view_interval = lambda: (-1e10, 1e10)
                        formatter._locs = source
                        formatter.offset = 1e10 if method == '_set_format' else 0
                        formatter._orderOfMagnitude = 0
                        formatter._format = 'sentinel'
                        trace = []
                        sentinel = RuntimeError('resize callback sentinel')
                        def callback(message, flags):
                            trace.append([message, flags])
                            if len(trace) == when:
                                if action == 'replace':
                                    formatter._locs = np.array([9., 10.], dtype='float16')
                                elif action == 'reshape':
                                    source.shape = (3, 1) if source.shape != (3, 1) else (1, 3)
                                else:
                                    target = {'empty': (0,), 'single': (1,), 'two': (2,),
                                              'grow': (4,), 'matrix': (2, 2)}[action]
                                    source.resize(target, refcheck=False)
                                if policy == 'mutate_raise':
                                    raise sentinel
                        old = np.seterr(all='call')
                        oldcall = np.seterrcall(callback)
                        error = identity = None
                        with warnings.catch_warnings(record=True) as recorded:
                            warnings.simplefilter('always')
                            try:
                                getattr(formatter, method)()
                            except Exception as exc:
                                error = [type(exc).__name__, str(exc)]
                                identity = exc is sentinel
                        np.seterr(**old)
                        np.seterrcall(oldcall)
                        rows.append(dict(method=method, shape=shape, action=action, when=when,
                                         policy=policy, trace=trace, error=error, identity=identity,
                                         warnings=[str(w.message) for w in recorded],
                                         offset=str(formatter.offset), order=str(formatter._orderOfMagnitude),
                                         format=formatter._format, locs_shape=formatter._locs.shape,
                                         locs=formatter._locs.tobytes().hex()))
    return json.loads(json.dumps(rows))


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
