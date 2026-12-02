"""Independent source-domain audit; mismatches are evidence, never acceptance."""
import argparse
import hashlib
from decimal import Decimal
import json
from pathlib import Path
import sys
import warnings


def capture():
    import numpy as np
    from matplotlib import ticker
    rows = []
    for dtype in ['float64', 'object', 'decimal']:
        for shape in [(3,), (1, 3), (3, 1), (0, 2)]:
            for method in ['_compute_offset', '_set_order_of_magnitude', '_set_format', 'set_locs']:
                values = [10000., 10001., 10002.] if method != 'set_locs' else [.13, .25, .4]
                if dtype == 'decimal':
                    values = list(map(lambda x: Decimal(str(x)), values))
                array = np.array(values if shape != (0, 2) else [], dtype='object' if dtype == 'decimal' else dtype).reshape(shape)
                formatter = ticker.LogitFormatter(minor=True, minor_number=1) if method == 'set_locs' else ticker.ScalarFormatter()
                formatter.create_dummy_axis()
                formatter.axis.set_view_interval(0., 20000.)
                formatter._locs = array
                formatter.offset = 0
                formatter._orderOfMagnitude = 0
                formatter._format = 'sentinel'
                error = None
                with warnings.catch_warnings(record=True) as events:
                    warnings.simplefilter('always')
                    try:
                        getattr(formatter, method)(array) if method == 'set_locs' else getattr(formatter, method)()
                    except Exception as exc:
                        error = [type(exc).__name__, str(exc)]
                rows.append(dict(dtype=dtype, shape=shape, method=method, error=error,
                                 warnings=[str(x.message) for x in events],
                                 offset=str(formatter.offset), order=str(formatter._orderOfMagnitude),
                                 format=formatter._format,
                                 labelled=sorted(map(str, getattr(formatter, '_labelled', [])))))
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
    actual = capture()
    if not args.matplotlib_site:
        assert matplotlib.__version__ == '3.11.2'
        args.fixture.write_text(json.dumps(actual, indent=2)+'\n', encoding='utf-8', newline='\n')
        print('captured', len(actual))
        return
    expected = json.loads(args.fixture.read_text(encoding='utf-8'))
    differences = [dict(expected=a, actual=b) for a,b in zip(expected,actual) if a != b]
    from matplotlib_gx import _native
    result = dict(cases=len(actual), differences=differences, accepted=not differences,
                  oracle_sha256=hashlib.sha256(args.fixture.read_bytes()).hexdigest(),
                  native_sha256=hashlib.sha256(Path(_native.__file__).read_bytes()).hexdigest())
    args.report.write_text(json.dumps(result,indent=2)+'\n',encoding='utf-8',newline='\n')
    print(dict(cases=len(actual), differences=len(differences)))


if __name__ == '__main__':
    main()
