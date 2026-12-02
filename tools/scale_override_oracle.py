"""Independent standard Transform dispatch oracle for instance-owned hooks."""
import argparse
import json
from pathlib import Path
import numpy as np
from matplotlib import scale, transforms

ROOT = Path(__file__).resolve().parents[1]
FIXTURE = ROOT / 'tests/fixtures/scale-overrides.json'

def make(kind, events):
    def user(values):
        events.append(['func', list(np.shape(values))])
        return np.asarray(values).copy()
    return {
        'identity': lambda: transforms.IdentityTransform(),
        'log': lambda: scale.LogTransform(2),
        'inverse_log': lambda: scale.InvertedLogTransform(2),
        'symlog': lambda: scale.SymmetricalLogTransform(10, 1, 1),
        'inverse_symlog': lambda: scale.InvertedSymmetricalLogTransform(10, 1, 1),
        'asinh': lambda: scale.AsinhTransform(2),
        'inverse_asinh': lambda: scale.InvertedAsinhTransform(2),
        'logit': lambda: scale.LogitTransform(),
        'logistic': lambda: scale.LogisticTransform(),
        'composite': lambda: scale.FuncTransform(user, user) + scale.AsinhTransform(2),
    }[kind]()

def execute(case, apply=None):
    events = []
    transform = make(case['kind'], events)
    target = getattr(transform, '_'+case['target']) if case['target'] else transform
    hook = case['hook']
    if hook == 'get_affine':
        def affine():
            events.append(['get_affine'])
            return transforms.Affine2D().scale(2)
        target.get_affine = affine
    elif hook == 'inverted':
        def inverted():
            events.append(['inverted'])
            def custom(values):
                events.append(['inverse_transform', list(np.shape(values))])
                return np.full_like(np.asarray(values), 5.)
            return scale.FuncTransform(custom, custom)
        target.inverted = inverted
    elif hook:
        def callback(values):
            events.append([hook, list(np.shape(values))])
            return np.full_like(np.asarray(values), 3.)
        setattr(target, hook, callback)
    values = np.array(case['values'], dtype=np.float64)
    try:
        if apply is None:
            result = (transform.inverted() if case['inverse'] else transform).transform(values)
        else:
            result = apply(transform, values, inverse=case['inverse'])
        return dict(events=events, values=np.asarray(result).tolist(), dtype=str(np.asarray(result).dtype))
    except Exception as error:
        return dict(events=events, error=type(error).__name__, message=str(error))

def cases():
    for kind in ['identity','log','inverse_log','symlog','inverse_symlog','asinh','inverse_asinh','logit','logistic','composite']:
        for target in ['', 'a', 'b'] if kind == 'composite' else ['']:
            for hook in ['', 'transform','transform_non_affine','transform_affine','inverted','get_affine']:
                for inverse in [False, True]:
                    for values in [[.2, .5, .8], [.2, 2., 7.], 2., [[.2], [2.], [7.]], []]:
                        yield dict(kind=kind, target=target, hook=hook, inverse=inverse, values=values)

def main():
    parser=argparse.ArgumentParser()
    parser.add_argument('mode', choices=['capture','check'])
    args=parser.parse_args()
    if args.mode == 'capture':
        data=dict(numpy=np.__version__, cases=[dict(case=c, expected=execute(c)) for c in cases()])
        FIXTURE.write_text(json.dumps(data, indent=2)+'\n', encoding='utf-8', newline='\n')
        print(f"captured {len(data['cases'])} cases")
        return
    from matplotlib_gx.frontend.scale_transforms import apply
    failures=[]
    data=json.loads(FIXTURE.read_text(encoding='utf-8'))
    for entry in data['cases']:
        actual=execute(entry['case'], apply)
        expected=entry['expected']
        if actual.get('events') != expected.get('events') or actual.get('error') != expected.get('error') or actual.get('message') != expected.get('message') or actual.get('dtype') != expected.get('dtype'):
            failures.append(dict(case=entry['case'], actual=actual, expected=expected))
        elif 'values' in actual and not np.allclose(actual['values'],expected['values'],rtol=2e-14,atol=1e-14,equal_nan=True):
            failures.append(dict(case=entry['case'], actual=actual, expected=expected))
    print(json.dumps(dict(cases=len(data['cases']), failures=len(failures), examples=failures[:8]), indent=2))
    if failures: raise SystemExit(1)
if __name__ == '__main__': main()
