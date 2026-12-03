"""Ordered translate/scale provider equivalence; source cutover is separate."""
import argparse
import json
import warnings
from pathlib import Path
import numpy as np
from matplotlib.transforms import Affine2D


def capture(provider):
    if provider:
        from matplotlib_gx.facade_affine import translate, scale
        methods = dict(translate=translate, scale=scale)
    else:
        methods = dict(translate=Affine2D.translate, scale=Affine2D.scale)
    records = []
    def case(name, matrix, method, args, callback=False, readonly=False):
        trace = []
        class Transform(Affine2D):
            def invalidate(self):
                trace.append('invalidate')
                super().invalidate()
        transform = Transform()
        if callback:
            class Matrix(np.ndarray):
                def __setitem__(self, key, value):
                    trace.append(['write', list(key)])
                    super().__setitem__(key, value)
                    if len(trace) == 1:
                        transform._mtx = np.full((3, 3), 7., dtype=self.dtype)
                        trace.append('replace matrix')
            matrix = matrix.view(Matrix)
        if readonly:
            matrix.flags.writeable = False
        transform.set_matrix(matrix)
        transform._invalid = 0
        inverse = transform._inverted = object()
        trace.clear()
        with warnings.catch_warnings(record=True) as caught, np.errstate(all='warn'):
            warnings.simplefilter('always')
            try:
                returned = methods[method](transform, *args)
                result = dict(returned_self=returned is transform)
            except Exception as error:
                result = dict(error=type(error).__name__, message=str(error))
            result.update(original=matrix.tobytes().hex(), current=transform._mtx.tobytes().hex(),
                          dtype=transform._mtx.dtype.str, same=matrix is transform._mtx,
                          invalid=transform._invalid, inverse=transform._inverted is inverse,
                          trace=trace, warnings=[(type(w.message).__name__, str(w.message)) for w in caught])
        records.append(dict(name=name, result=result))
    rng = np.random.default_rng(14928135)
    for dtype in ['f2','f4','f8','>f8','i1','u1','i8','u8','c8','c16']:
        for index in range(60):
            matrix = rng.integers(0, 12, size=(3, 3)).astype(dtype)
            for method in methods:
                args = ((2, 3) if index % 3 == 0 else
                        (.25, -1.5) if index % 3 == 1 else
                        (np.float32(np.inf), np.float64(np.nan)))
                case(f'{dtype}/{index}/{method}', matrix.copy(), method, args)
        for method in methods:
            for readonly, callback in [(True, False), (False, True)]:
                case(f'{dtype}/{method}/{readonly}/{callback}', np.ones((3,3),dtype=dtype),
                     method, (2., 3.), callback, readonly)
    return records


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--write', type=Path)
    parser.add_argument('--check', type=Path)
    parser.add_argument('--report', type=Path)
    args = parser.parse_args()
    actual = json.loads(json.dumps(capture(args.check is not None)))
    if args.write:
        args.write.write_text(json.dumps(actual, indent=2)+'\n', encoding='utf-8')
    if args.check:
        expected = json.loads(args.check.read_text(encoding='utf-8'))
        assert len(expected) == len(actual)
        differences = [dict(expected=e, actual=a) for e,a in zip(expected,actual) if e != a]
        args.report.write_text(json.dumps(dict(cases=len(actual), differences=differences),indent=2)+'\n',encoding='utf-8')
        print(dict(cases=len(actual), differences=len(differences)))
        raise SystemExit(bool(differences))
    print(dict(cases=len(actual)))
