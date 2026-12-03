"""Frozen scalar object-loop errors, including large integer logarithm bases."""
import argparse
import json
from pathlib import Path
import numpy as np
from matplotlib.scale import LogTransform

ROOT = Path(__file__).resolve().parents[1]
FIXTURE = ROOT/'tests/fixtures/scale-log-missing-method.json'


class EvilItem(np.ndarray):
    def item(self, *args):
        raise AssertionError("subclass item must not execute")


def execute(case, provider=None):
    try:
        if case['kind'] == 'base':
            base = [2**63-1, 2**63, 2**64-1, 2**64, 10**1000][case['value']]
            transform = LogTransform(base, nonpositive='mask')
            values = np.array([] if case['empty'] else [.5, 2., 4.], dtype=case['dtype'])
            if case['masked']:
                values = np.ma.array(values, mask=False, fill_value=7.)
            if provider is None:
                result = transform.transform_non_affine(values) if case['raw'] else transform.transform(values)
            else:
                result = provider(transform, values)
        else:
            value = [10**1000, 1., True, None, 'text'][case['value']]
            data = np.array(value, dtype=object)
            if case.get('evil_item'):
                data = data.view(EvilItem)
            result = getattr(np, case['operation'])(data) if provider is None else provider(data, case['operation'])
    except Exception as failure:
        cause = failure.__cause__
        return dict(error=[type(failure).__name__, str(failure)],
                    cause=None if cause is None else [type(cause).__name__, str(cause)],
                    suppressed=failure.__suppress_context__)
    data = np.asarray(result)
    return dict(dtype=str(data.dtype), bits=data.tobytes().hex(), mask=np.ma.getmaskarray(result).tolist(),
                fill=str(getattr(result, 'fill_value', None)))


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('mode', choices=['capture', 'check'])
    parser.add_argument('--report', type=Path)
    args = parser.parse_args()
    if args.mode == 'capture':
        cases = [dict(kind='base', value=value, dtype=dtype, masked=masked, raw=raw, empty=empty)
                 for value in range(5) for dtype in ['float16', 'float32', 'float64']
                 for masked in [False, True] for raw in [False, True] for empty in [False, True]]
        cases += [dict(kind='object', value=value, operation=operation)
                  for value in range(5) for operation in ['log', 'log2', 'log10', 'exp2', 'sinh', 'arcsinh']]
        cases += [dict(kind='object', value=1, operation='log', evil_item=True)]
        rows = [dict(case=case, expected=execute(case)) for case in cases]
        FIXTURE.write_text(json.dumps(rows, indent=2)+'\n', encoding='utf-8', newline='\n')
        print('captured', len(rows))
        return
    from matplotlib_gx.frontend.scale_transforms import apply, non_affine
    from matplotlib_gx import _native
    rows = json.loads(FIXTURE.read_text(encoding='utf-8'))
    bad = []
    for row in rows:
        case = row['case']
        provider = _native.numeric_unary if case['kind'] == 'object' else non_affine if case['raw'] else apply
        actual = execute(case, provider)
        if actual != row['expected']:
            bad.append(dict(case=case, actual=actual, expected=row['expected']))
    report = dict(cases=len(rows), failures=len(bad), examples=bad[:15])
    (args.report or ROOT/'reports/native-log-missing-method-audit.json').write_text(
        json.dumps(report, indent=2)+'\n', encoding='utf-8', newline='\n')
    print(dict(cases=len(rows), failures=len(bad)))
    if bad:
        raise SystemExit(1)


if __name__ == '__main__':
    main()
