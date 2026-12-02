"""Independent sampling values and ordered warn/raise/call publication."""
import argparse
import json
from pathlib import Path
import sys
import warnings


def evaluate(sample):
    import numpy as np
    rows = []
    for policy in ['warn', 'raise', 'call', 'ignore']:
        for limits in [(0., 1.), (-1e308, 1e308), (1.6e308, 1.7e308),
                       (0., 5e-324), (float('nan'), 1.), (0., float('inf'))]:
            for count in [0, 1, 2, 3, 11]:
                callbacks = []
                previous = np.seterrcall(lambda error, flags: callbacks.append([error, flags]))
                try:
                    with np.errstate(all=policy), warnings.catch_warnings(record=True) as caught:
                        warnings.simplefilter('always')
                        try:
                            row = dict(values=np.asarray(sample(*limits, count)).tolist())
                        except Exception as error:
                            row = dict(error=type(error).__name__, message=str(error))
                    row.update(callbacks=callbacks, warnings=[str(w.message) for w in caught])
                    rows.append(row)
                finally:
                    np.seterrcall(previous)
    return rows


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('mode', choices=['capture', 'check'])
    parser.add_argument('--fixture', type=Path, required=True)
    parser.add_argument('--site', type=Path)
    parser.add_argument('--report', type=Path)
    args = parser.parse_args()
    if args.site:
        sys.path.insert(0, str(args.site.resolve()))
    import numpy as np
    if args.mode == 'capture':
        rows = evaluate(np.linspace)
        args.fixture.write_text(json.dumps(dict(numpy=np.__version__, cases=rows), indent=2)+'\n', encoding='utf-8', newline='\n')
        print('captured', len(rows))
        return
    from matplotlib_gx import _native
    from matplotlib_gx.frontend.numeric_diagnostics import publish
    def sample(start, stop, count):
        product = _native.ticker_query(dict(operation='locator_linear', view=(start, stop), count=count))
        publish(product['diagnostics'])
        return product['locations']
    actual = evaluate(sample)
    expected = json.loads(args.fixture.read_text(encoding='utf-8'))['cases']
    for index, (a, b) in enumerate(zip(actual, expected)):
        if 'values' in a and 'values' in b:
            np.testing.assert_array_equal(a.pop('values'), b.pop('values'), err_msg=str(index))
        assert a == b, (index, a, b)
    import hashlib
    result = dict(cases=len(actual), exact_values_and_diagnostics=True,
        native_sha256=hashlib.sha256(Path(_native.__file__).read_bytes()).hexdigest())
    args.report.write_text(json.dumps(result, indent=2)+'\n', encoding='utf-8', newline='\n')
    print(result)


if __name__ == '__main__':
    main()
