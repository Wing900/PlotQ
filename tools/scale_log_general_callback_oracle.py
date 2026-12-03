"""General logarithm underflow callbacks and source-state ordering oracle."""
import argparse
import json
from pathlib import Path
import numpy as np
from matplotlib.scale import LogTransform

ROOT = Path(__file__).resolve().parents[1]
FIXTURE = ROOT/'tests/fixtures/scale-log-general-callbacks.json'


def execute(case, provider=None):
    values = np.array([1.001, .9995, -1.], dtype='float16')
    if case['mask'] != 'plain':
        values = np.ma.array(values, mask=[False, False, True], fill_value=7., hard_mask=case['mask'] == 'hard')
    transform = LogTransform(np.float16(65504))
    events = []
    old = np.geterrcall()
    result = error = None
    def callback(message, flags):
        events.append([message, flags, np.geterr()])
        if len(events) != 1:
            return
        action = case['action']
        if action == 'policy': np.seterr(all='ignore')
        if action == 'data': np.asarray(values)[...] = -1
        if action == 'shape': values.shape = (1, 3)
        if action == 'mask' and case['mask'] != 'plain': values.mask[...] = True
        if action == 'fill' and case['mask'] != 'plain': values.fill_value = 11.
        if action == 'clip': transform._clip = False
        if action == 'base': transform.base = np.float16(2)
        if action == 'raise': raise RuntimeError('general logarithm callback stopped')
    try:
        with np.errstate(all='call'):
            np.seterrcall(callback)
            try:
                if provider is None:
                    result = transform.transform_non_affine(values) if case['raw'] else transform.transform(values)
                else:
                    result = provider(transform, values)
            except Exception as failure:
                error = [type(failure).__name__, str(failure)]
            policy = np.geterr()
    finally:
        np.seterrcall(old)
    output = None if result is None else dict(bits=np.asarray(result).tobytes().hex(),
        shape=list(np.shape(result)), mask=np.ma.getmaskarray(result).tolist(),
        fill=str(getattr(result, 'fill_value', None)), type=type(result).__name__)
    return dict(events=events, error=error, result=output, policy=policy,
                input=np.asarray(values).tobytes().hex(), input_shape=list(values.shape),
                input_mask=np.ma.getmaskarray(values).tolist(), clip=transform._clip, base=float(transform.base))


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('mode', choices=['capture', 'check'])
    parser.add_argument('--report', type=Path)
    args = parser.parse_args()
    if args.mode == 'capture':
        rows = []
        for mask in ['plain', 'soft', 'hard']:
            for raw in [False, True]:
                for action in ['observe', 'policy', 'data', 'shape', 'mask', 'fill', 'clip', 'base', 'raise']:
                    case = dict(mask=mask, raw=raw, action=action)
                    rows.append(dict(case=case, expected=execute(case)))
        FIXTURE.write_text(json.dumps(rows, indent=2)+'\n', encoding='utf-8', newline='\n')
        print('captured', len(rows))
        return
    from matplotlib_gx.frontend.scale_transforms import apply, non_affine
    rows = json.loads(FIXTURE.read_text(encoding='utf-8'))
    bad = []
    for row in rows:
        actual = execute(row['case'], non_affine if row['case']['raw'] else apply)
        if actual != row['expected']:
            bad.append(dict(case=row['case'], actual=actual, expected=row['expected']))
    report = dict(cases=len(rows), failures=len(bad), examples=bad[:15])
    (args.report or ROOT/'reports/native-log-general-callback-audit.json').write_text(
        json.dumps(report, indent=2)+'\n', encoding='utf-8', newline='\n')
    print(dict(cases=len(rows), failures=len(bad)))
    if bad:
        raise SystemExit(1)


if __name__ == '__main__':
    main()
