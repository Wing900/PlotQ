"""Independent official/provider comparison at complex absolute warning boundaries."""
import argparse
import hashlib
import json
from pathlib import Path
import warnings

import matplotlib
from matplotlib import ticker
import numpy as np
from matplotlib_gx.facade_locator import fixed_values


def evaluate(implementation, action, policy, tiny, dtype):
    info = np.finfo(np.float32 if dtype == 'complex64' else np.float64)
    scalar = info.smallest_subnormal if tiny else info.max
    source = np.full(9, complex(scalar, scalar), dtype=dtype)[::-1]
    locator = ticker.FixedLocator(source, nbins=2)
    trace = []

    def callback(description, flags):
        trace.append([description, flags])
        if len(trace) != 1:
            return
        if action == 'mutate':
            source[:] = np.arange(1, 10) + 1j
        elif action == 'replace':
            locator.locs = np.array([9j, 1j, 8j, 2j, 7j, 3j, 6j, 4j, 5j], dtype='complex64')
            locator.nbins = 8  # The source loop retains its initial stride.
        elif action == 'ignore':
            np.seterr(all='ignore')
        elif action == 'raise_next':
            np.seterr(all='raise')
        elif action == 'abort':
            raise RuntimeError('explicit warning callback failure')

    def exceeded(values):
        trace.append(['exceeds', values.tobytes().hex(), bool(np.shares_memory(values, source))])
        return values

    locator.raise_if_exceeds = exceeded
    previous = np.geterrcall()
    np.seterrcall(callback)
    try:
        with np.errstate(all=policy), warnings.catch_warnings(record=True) as events:
            warnings.simplefilter('always')
            try:
                result = implementation(locator)
                outcome = dict(bytes=result.tobytes().hex(), dtype=result.dtype.str,
                               shares_source=bool(np.shares_memory(result, source)),
                               shares_current=bool(np.shares_memory(result, locator.locs)))
            except Exception as error:
                outcome = dict(error=type(error).__name__, message=str(error))
        outcome.update(trace=trace, warnings=[(type(e.message).__name__, str(e.message)) for e in events],
                       source=source.tobytes().hex(), current=locator.locs.tobytes().hex())
        return outcome
    finally:
        np.seterrcall(previous)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--report', type=Path, required=True)
    args = parser.parse_args()
    assert matplotlib.__version__ == '3.11.2'
    rows = []
    for dtype in ('complex64', 'complex128', 'clongdouble'):
        for action in ('none', 'mutate', 'replace', 'ignore', 'raise_next', 'abort'):
            for policy in ('warn', 'raise', 'call', 'ignore'):
                for tiny in (False, True):
                    expected = evaluate(lambda loc: loc.tick_values(None, None), action, policy, tiny, dtype)
                    actual = evaluate(lambda loc: fixed_values(loc, None, None), action, policy, tiny, dtype)
                    rows.append(dict(dtype=dtype, action=action, policy=policy, tiny=tiny, expected=expected,
                                     actual=actual, matches=actual == expected))
    from matplotlib_gx import _native
    report = dict(cases=len(rows), differences=sum(not row['matches'] for row in rows),
                  absolute_dispatch=np._core._multiarray_umath.__cpu_targets_info__['absolute']['Ff']['current'],
                  native_sha256=hashlib.sha256(Path(_native.__file__).read_bytes()).hexdigest(),
                  mismatches=[row for row in rows if not row['matches']])
    args.report.write_text(json.dumps(report, indent=2)+'\n', encoding='utf-8')
    print(json.dumps({key: report[key] for key in ('cases', 'differences')}))
    assert not report['differences']


if __name__ == '__main__':
    main()
