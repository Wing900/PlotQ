"""Independent builtin logarithmic transforms, dtype/masks and source errors."""
import argparse
import collections
import json
import warnings
from pathlib import Path
import numpy as np
from matplotlib import scale

ROOT = Path(__file__).resolve().parents[1]
FIXTURE = ROOT / 'tests/fixtures/scale-logarithmic.json'


def transform(case):
    kind, parameter, mode = case['transform']
    if kind == 'log':
        if case.get('base_dtype', 'python') != 'python':
            parameter = np.dtype(case['base_dtype']).type(parameter)
        value = scale.LogTransform(parameter, nonpositive=mode)
    elif kind == 'symlog':
        value = scale.SymmetricalLogTransform(parameter, 2., 1.4)
    else:
        value = scale.LogitTransform(nonpositive=mode)
    return value.inverted() if case['inverse'] else value


def execute(case, provider=None):
    dtype = np.dtype(case['dtype'])
    if dtype.kind == 'f':
        data = np.array([-.5, 0., .25, .5, 1., 2., 3., 10.], dtype=dtype)
        if case['extreme']:
            info = np.finfo(dtype)
            data = np.array([-info.max, -info.smallest_subnormal, -0., info.smallest_subnormal,
                             info.max, np.inf, np.nan, np.nan], dtype=dtype)
            data.view(('>' if dtype.byteorder == '>' else '')+'u'+str(dtype.itemsize))[-1] = {2: 0x7c01, 4: 0x7f800001, 8: 0x7ff0000000000001}[dtype.itemsize]
    else:
        data = np.array([0, 1, 2, 3, 0, 1, 2, 3], dtype=dtype)
        if case['extreme'] and dtype.kind != 'b':
            data[0] = np.iinfo(dtype).min
            data[-1] = np.iinfo(dtype).max
    if case['shape'] == 'scalar': data = data[-1:].reshape(())
    elif case['shape'] == 'strided': data = data[::-2]
    elif case['shape'] == 'empty': data = data[:0]
    if case['mask'] != 'plain':
        mask = np.zeros(data.shape, dtype=bool)
        if case['mask'] in ('partial', 'hard'): mask.flat[::2] = True
        if case['mask'] == 'nomask': mask = np.ma.nomask
        data = np.ma.array(data, mask=mask, fill_value=7., hard_mask=case['mask'] == 'hard')
    instance = transform(case)
    output = None
    error = None
    with warnings.catch_warnings(record=True) as caught, np.errstate(all='warn'):
        warnings.simplefilter('always')
        try:
            output = (instance.transform_non_affine(data) if case.get('raw') else instance.transform(data)) if provider is None else provider(instance, data)
        except Exception as failure:
            error = [type(failure).__name__, str(failure)]
        events = [str(w.message) for w in caught]
    if error: return dict(error=error, events=events)
    raw = np.asarray(np.ma.getdata(output))
    return dict(events=events, dtype=str(raw.dtype), shape=list(raw.shape), bits=raw.tobytes().hex(),
                mask=np.ma.getmaskarray(output).tolist(), nomask=np.ma.getmask(output) is np.ma.nomask,
                type=type(output).__name__, fill=str(getattr(output, 'fill_value', None)))


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('mode', choices=['capture', 'check'])
    parser.add_argument('--proven-only', action='store_true')
    parser.add_argument('--report', type=Path)
    args = parser.parse_args()
    if args.mode == 'capture':
        transforms = [('log', base, mode) for base in [2., 3., np.e, 10.] for mode in ['mask', 'clip']]
        transforms += [('symlog', base, '') for base in [2., 10.]]
        transforms += [('logit', 0., mode) for mode in ['mask', 'clip']]
        rows = []
        for declaration in transforms:
            for inverse in [False, True]:
                for dtype in ['float16', 'float32', 'float64', 'int8', 'int64', 'uint64', 'bool']:
                    for extreme in [False, True]:
                        for shape in ['vector', 'scalar', 'strided', 'empty']:
                            for mask in ['plain', 'none', 'partial']:
                                case = dict(transform=declaration, inverse=inverse, dtype=dtype,
                                            extreme=extreme, shape=shape, mask=mask)
                                rows.append(dict(case=case, expected=execute(case)))
        rows += [dict(case=dict(row['case'],raw=True),expected=execute(dict(row['case'],raw=True)))
                 for row in list(rows) if row['case']['transform'][0] == 'log' and
                 ((row['case']['inverse'] and row['case']['transform'][1] == 2) or
                  (not row['case']['inverse'] and row['case']['transform'][1] in (2,10)))]
        FIXTURE.write_text(json.dumps(rows, indent=2)+'\n', encoding='utf-8', newline='\n')
        print('captured', len(rows)); return
    from matplotlib_gx.frontend.scale_transforms import apply, non_affine
    rows = json.loads(FIXTURE.read_text(encoding='utf-8'))
    if args.proven_only:
        rows = [row for row in rows if row['case']['transform'][0] == 'log' and
                ((row['case']['inverse'] and row['case']['transform'][1] == 2) or
                 (not row['case']['inverse'] and row['case']['transform'][1] in (2, 10)))]
    failures = []
    groups = collections.Counter()
    for row in rows:
        actual = execute(row['case'], non_affine if row['case'].get('raw') else apply)
        if actual != row['expected']:
            keys = sorted(k for k in actual.keys() | row['expected'].keys() if actual.get(k) != row['expected'].get(k))
            groups['/'.join([row['case']['transform'][0], str(row['case']['inverse']), ','.join(keys)])] += 1
            failures.append(dict(case=row['case'], actual=actual, expected=row['expected']))
    report = dict(cases=len(rows), failures=len(failures), groups=dict(groups), examples=failures[:12])
    output = args.report or ROOT/('reports/native-logarithmic-scale-proven.json' if args.proven_only else 'reports/native-logarithmic-scale-audit.json')
    output.write_text(json.dumps(report, indent=2)+'\n', encoding='utf-8', newline='\n')
    print(json.dumps({k:v for k,v in report.items() if k != 'examples'}, indent=2))
    if failures: raise SystemExit(1)


if __name__ == '__main__': main()
