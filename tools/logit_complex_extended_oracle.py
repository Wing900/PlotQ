"""Independent extended complex Logit domain and callback-state audit."""
import argparse
import hashlib
import json
from pathlib import Path
import random
import sys
import warnings


def scenarios(np):
    for dtype, uint, patterns in [
        ('complex64', 'u4', [0, 0x80000000, 1, 0x007fffff, 0x00800000,
                            0x3f800000, 0x7f7fffff, 0x7f800000, 0xff800000,
                            0x7fc00123, 0x7f800123, 0xff800123]),
        ('complex128', 'u8', [0, 0x8000000000000000, 1, 0x000fffffffffffff,
                             0x0010000000000000, 0x3ff0000000000000,
                             0x7fefffffffffffff, 0x7ff0000000000000,
                             0xfff0000000000000, 0x7ff8000000000123,
                             0x7ff0000000000123, 0xfff0000000000123]),
    ]:
        for i, real in enumerate(patterns):
            for j, imaginary in enumerate(patterns):
                value = np.array([real, imaginary], dtype=uint).view(dtype)[0]
                yield f'{dtype}:{i}:{j}:scalar', [value]
                yield f'{dtype}:{i}:{j}:spacing', [.13, value, .27+.02j]
    rng = random.Random(1965)
    for size in [3, 8, 32, 80]:
        for sample in range(8):
            values = [.13] + [complex(rng.uniform(-2, 2), rng.uniform(-1, 1))
                              for _ in range(size-1)]
            if sample % 2:
                values[size//2] = complex(float('nan'), 0)
                values[-1] = 0j
            yield f'long:{size}:{sample}', values


def capture():
    import numpy as np
    from matplotlib.ticker import LogitFormatter
    rows = []
    for name, values in scenarios(np):
        policies = ['ignore', 'call', 'raise']
        if name.startswith('long:'):
            policies += ['resize', 'replace', 'number', 'source']
        for policy in policies:
            source = list(values)
            formatter = LogitFormatter(minor=True, minor_number=3, minor_threshold=100)
            trace = []
            sentinel = RuntimeError('complex callback sentinel')
            def callback(message, flags):
                trace.append([message, flags])
                if policy == 'raise':
                    raise sentinel
                if len(trace) == 1:
                    if policy == 'resize':
                        formatter._locs.resize((1,), refcheck=False)
                    elif policy == 'replace':
                        formatter._locs = np.array([.2, .3, .4])
                    elif policy == 'number':
                        formatter._minor_number = 1
                    elif policy == 'source':
                        source[-1] = .77
            previous = np.seterr(all='ignore' if policy == 'ignore' else 'call')
            previous_callback = np.seterrcall(callback)
            error = identity = None
            with warnings.catch_warnings(record=True) as recorded:
                warnings.simplefilter('always')
                try:
                    formatter.set_locs(source)
                except Exception as exc:
                    error = [type(exc).__name__, str(exc)]
                    identity = exc is sentinel
            np.seterr(**previous)
            np.seterrcall(previous_callback)
            rows.append(dict(name=name, policy=policy, error=error, identity=identity,
                             trace=trace, warnings=[str(w.message) for w in recorded],
                             labelled=sorted(map(str, formatter._labelled)),
                             locs_dtype=getattr(getattr(formatter._locs, 'dtype', None), 'str', None),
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
