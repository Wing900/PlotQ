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
from unittest.mock import patch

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
    parser.add_argument('--extended', action='store_true')
    parser.add_argument('--require-match', action='store_true')
    args = parser.parse_args()
    assert matplotlib.__version__ == '3.11.2', matplotlib.__version__
    rows = []
    for dtype in ('float16', 'float32', 'float64', 'int8', 'int16', 'int32',
                  'int64', 'uint64', 'complex64', 'complex128', 'clongdouble', 'bool'):
        data = [1+100j, 2+0j, 3+0j, 4+100j] if np.dtype(dtype).kind == 'c' else [8, 4, 2, 7, 1, 6]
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
    if args.extended:
        from matplotlib.figure import Figure
        from matplotlib_gx.facade_ticker import locate
        axis = Figure().subplots().xaxis
        rng = np.random.default_rng(20261203)
        for dtype in ('complex64', 'complex128', 'clongdouble'):
            # The real component is half of the complex storage width.
            real_dtype = np.dtype('float32' if dtype == 'complex64' else 'float64')
            info = np.finfo(real_dtype)
            samples = [np.array(data, dtype=dtype) for data in (
                [], [0j], [complex(np.inf, np.nan), 2j, complex(np.nan, 0), 1j],
                [complex(info.max, info.max), 2j, 3j, complex(info.max, 0)],
                [complex(info.smallest_subnormal, info.smallest_subnormal), 0j, 1j, -0j])]
            for _ in range(100):
                components = rng.standard_normal((64, 2)).astype(real_dtype)
                samples.append(components.reshape(-1).view(dtype))
                angles = rng.uniform(-np.pi, np.pi, 64)
                components = np.column_stack((np.cos(angles), np.sin(angles))).astype(real_dtype)
                samples.append(components.reshape(-1).view(dtype))
            for index, source in enumerate(samples):
                for storage in ('contiguous', 'reverse', 'readonly', 'endian', 'unaligned',
                                'endian_reverse', 'unaligned_reverse'):
                    data = source.copy()
                    if storage == 'reverse':
                        data = data[::-1]
                    elif storage == 'readonly':
                        data.setflags(write=False)
                    elif storage.startswith('endian'):
                        data = data.astype(data.dtype.newbyteorder('>'))
                    elif storage.startswith('unaligned'):
                        target = np.ndarray(data.shape, dtype=data.dtype,
                                            buffer=bytearray(data.nbytes+1), offset=1)
                        target[:] = data
                        data = target
                    if storage.endswith('_reverse'):
                        data = data[::-1]
                    for bins in (None, 2, 3, 8):
                        locator = ticker.FixedLocator(data, nbins=bins)
                        locator.set_axis(axis)
                        with np.errstate(all='warn'):
                            expected = observe(locator, lambda obj: obj.tick_values(None, None))
                            with patch.object(np, 'abs', side_effect=AssertionError('old absolute loop')):
                                actual = observe(locator, lambda obj: facade_locator.fixed_values(obj, None, None))
                                adapted = observe(locator, lambda obj: locate(axis, obj))
                        rows.append(dict(dtype=dtype, sample=index, bins=bins, storage=storage,
                                         matches=actual == expected and adapted == expected,
                                         expected=expected, actual=actual, adapted=adapted))
    digest = lambda path: hashlib.sha256(Path(path).read_bytes()).hexdigest()
    report = dict(status='direct entrypoint capability comparison; source activation remains separate',
                  matplotlib=matplotlib.__version__, numpy=np.__version__,
                  absolute_dispatch={key: np._core._multiarray_umath.__cpu_targets_info__['absolute'][key]['current']
                                     for key in ('Ff', 'Dd')},
                  upstream_method_sha256=hashlib.sha256(inspect.getsource(ticker.FixedLocator.tick_values).encode()).hexdigest(),
                  native_sha256=digest(_native.__file__),
                  provider_sha256=digest(facade_locator.__file__),
                  cases=len(rows), differences=sum(not row['matches'] for row in rows),
                  passed=sum(row['matches'] for row in rows),
                  mismatches=[row for row in rows if not row['matches']])
    args.report.write_text(json.dumps(report, indent=2)+'\n', encoding='utf-8')
    print(json.dumps({key: report[key] for key in ('cases', 'differences')}))
    if args.require_match:
        assert not report['differences']


if __name__ == '__main__':
    main()
