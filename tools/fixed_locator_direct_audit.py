"""Audit the pending direct FixedLocator provider against isolated official code.

Run with official Matplotlib 3.11.2 and only the native provider wheel on
PYTHONPATH. This reports capability gaps; it does not activate a source patch.
"""
import argparse
import hashlib
import inspect
import json
from pathlib import Path
import warnings

import matplotlib
from matplotlib import ticker
import numpy as np
from matplotlib_gx import _native
from matplotlib_gx import facade_locator


def observe(locator, implementation):
    with warnings.catch_warnings(record=True) as events:
        warnings.simplefilter('always')
        try:
            result = implementation(locator)
            outcome = dict(dtype=result.dtype.str, bytes=result.tobytes().hex(),
                           shape=result.shape, original=result is locator.locs,
                           shares_source=bool(np.shares_memory(result, locator.locs)),
                           writable=result.flags.writeable)
        except Exception as error:
            outcome = dict(error=type(error).__name__, message=str(error))
    outcome['warnings'] = [(type(event.message).__name__, str(event.message)) for event in events]
    return outcome


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--report', type=Path, required=True)
    args = parser.parse_args()
    assert matplotlib.__version__ == '3.11.2', matplotlib.__version__
    rows = []
    for dtype in ('float16', 'float32', 'float64', 'int8', 'int16', 'int32',
                  'int64', 'uint64', 'complex64', 'complex128', 'bool'):
        data = [1+100j, 2+0j, 3+0j, 4+100j] if dtype.startswith('complex') else [8, 4, 2, 7, 1, 6]
        for bins in (None, 2, 3, 8):
            for storage in ('contiguous', 'reverse', 'readonly'):
                source = np.array(data, dtype=dtype)
                if storage == 'reverse':
                    source = source[::-1]
                if storage == 'readonly':
                    source.setflags(write=False)
                locator = ticker.FixedLocator(source, nbins=bins)
                expected = observe(locator, lambda obj: obj.tick_values(None, None))
                actual = observe(locator, lambda obj: facade_locator.fixed_values(obj, None, None))
                rows.append(dict(dtype=dtype, bins=bins, storage=storage,
                                 matches=actual == expected, expected=expected, actual=actual))
    digest = lambda path: hashlib.sha256(Path(path).read_bytes()).hexdigest()
    report = dict(status='pending direct entrypoint audit; differences are unresolved',
                  matplotlib=matplotlib.__version__, numpy=np.__version__,
                  upstream_method_sha256=hashlib.sha256(inspect.getsource(ticker.FixedLocator.tick_values).encode()).hexdigest(),
                  native_sha256=digest(_native.__file__),
                  provider_sha256=digest(facade_locator.__file__),
                  cases=len(rows), differences=sum(not row['matches'] for row in rows),
                  passed=sum(row['matches'] for row in rows),
                  mismatches=[row for row in rows if not row['matches']])
    args.report.write_text(json.dumps(report, indent=2)+'\n', encoding='utf-8')
    print(json.dumps({key: report[key] for key in ('cases', 'differences')}))


if __name__ == '__main__':
    main()
