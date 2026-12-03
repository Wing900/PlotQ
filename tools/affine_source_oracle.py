"""Freeze official affine outputs, then check an untouched source/native wheel pair."""
import argparse
import hashlib
import json
from pathlib import Path
import sys
import warnings


def capture():
    import numpy as np
    import matplotlib
    from matplotlib import transforms as tr
    from matplotlib.path import Path as MplPath

    def stored(value):
        data = np.ascontiguousarray(np.ma.getdata(value))
        result = dict(shape=list(data.shape), dtype=data.dtype.str, bytes=data.tobytes().hex())
        if np.ma.isMaskedArray(value):
            result['mask'] = np.asarray(value.mask).tolist()
        return result

    def outcome(function):
        with warnings.catch_warnings(record=True) as caught, np.errstate(all='warn'):
            warnings.simplefilter('always')
            try:
                value = function()
                if isinstance(value, MplPath):
                    result = dict(vertices=stored(value.vertices), codes=stored(value.codes),
                                  interpolation=value._interpolation_steps)
                else:
                    result = dict(value=stored(value))
            except Exception as error:
                result = dict(error=type(error).__name__, message=str(error))
            result['warnings'] = [(type(w.message).__name__, str(w.message)) for w in caught]
            return result

    def unaligned(array):
        output = np.ndarray(array.shape, dtype=array.dtype,
                            buffer=bytearray(array.nbytes + 1), offset=1)
        output[...] = array
        return output

    points = np.array([[0., -0.], [1., 2.], [-3.5, 4.25], [1e-200, -1e200]])
    matrices = dict(identity=np.eye(3), general=np.array([[2., .5, -3.], [-.75, -2., 4.], [0., 0., 1.]]),
                    bottom_ignored=np.array([[1., 2., 3.], [4., 5., 6.], [np.nan, np.inf, 0.]]))
    declarations = dict(f64=points, f32=points[:3].astype('f4'), f16=points[:3].astype('f2'),
                        integer=np.arange(8).reshape(4, 2), boolean=points.astype(bool),
                        sequence=points.tolist(), reverse=points[::-1], fortran=np.asfortranarray(points),
                        unaligned=unaligned(points), swapped=points.astype('>f8'),
                        one=points[1], empty=np.empty((0, 2)), empty_wide=np.empty((0, 5)),
                        empty_1d=np.empty(0), rank_zero=np.array(1.), rank_three=np.ones((2, 2, 2)),
                        bad_columns=np.ones((2, 3)), bad_length=np.ones(3),
                        nonfinite=np.array([[np.inf, 1.], [-np.inf, np.nan], [1., -0.]]),
                        subnormal=np.array([[5e-324, -5e-324], [1e308, -1e308]]),
                        masked=np.ma.array(points, mask=[[0, 1], [1, 0], [0, 0], [1, 1]]))
    cases = []

    def add(name, function):
        cases.append(dict(name=name, expected=outcome(function)))

    for name, matrix in matrices.items():
        for point_name, declaration in declarations.items():
            add(f'module/{name}/{point_name}', lambda p=declaration, m=matrix: tr.affine_transform(p, m))
            add(f'class/{name}/{point_name}', lambda p=declaration, m=matrix: tr.Affine2D(m).transform_affine(p))
        path = MplPath(points, [1, 2, 2, 79], _interpolation_steps=3)
        add(f'path/{name}', lambda p=path, m=matrix: tr.Affine2D(m).transform_path_affine(p))

    for name, matrix in dict(none=None, sequence=np.eye(3).tolist(), integer=np.eye(3, dtype='i4'),
                             f32=np.eye(3, dtype='f4'), complex=np.eye(3, dtype='c16'),
                             object=np.eye(3, dtype=object), wrong_shape=np.eye(2),
                             unaligned=unaligned(np.eye(3)), swapped=np.eye(3).astype('>f8')).items():
        add(f'matrix/{name}', lambda m=matrix: tr.affine_transform(points, m))

    trace = []

    class ArrayInput:
        def __init__(self, name, value):
            self.name, self.value = name, value

        def __array__(self, dtype=None, copy=None):
            trace.append((self.name, str(dtype), copy))
            return np.asarray(self.value, dtype=dtype)

    add('protocol/array', lambda: tr.affine_transform(ArrayInput('points', points), ArrayInput('matrix', np.eye(3))))
    cases[-1]['expected']['trace'] = trace.copy()

    class Getter(tr.Affine2D):
        def get_matrix(self):
            trace.append('get_matrix')
            return super().get_matrix()

    trace.clear()
    add('protocol/getter', lambda: Getter().transform_affine(points))
    cases[-1]['expected']['trace'] = trace.copy()
    source = points.copy()
    output = tr.affine_transform(source, np.eye(3))
    before = output.copy()
    source[:] = 42
    assert not np.shares_memory(output, source)
    np.testing.assert_array_equal(output, before)
    return dict(matplotlib=matplotlib.__version__, numpy=np.__version__, cases=cases,
                ownership=True, transforms_sha256=hashlib.sha256(Path(tr.__file__).read_bytes()).hexdigest())


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--freeze', type=Path)
    parser.add_argument('--fixture', type=Path)
    parser.add_argument('--matplotlib-site', type=Path)
    parser.add_argument('--native-site', type=Path)
    parser.add_argument('--report', type=Path)
    args = parser.parse_args()
    if args.matplotlib_site:
        sys.path[:0] = [str(args.matplotlib_site.resolve()), str(args.native_site.resolve())]
    actual = capture()
    if args.freeze:
        assert actual['matplotlib'] == '3.11.2', actual['matplotlib']
        args.freeze.write_text(json.dumps(actual, indent=2) + '\n', encoding='utf-8', newline='\n')
        print(json.dumps(dict(frozen=len(actual['cases']), matplotlib=actual['matplotlib'])))
        return
    from unittest.mock import patch
    import numpy as np
    from matplotlib import _path, transforms
    from matplotlib.path import Path as MplPath
    from matplotlib_gx import _native, facade_affine
    assert transforms.affine_transform is facade_affine.affine_transform
    with patch.object(_path, 'affine_transform', side_effect=AssertionError('old affine kernel')), \
            patch.object(_native, 'affine_transform', wraps=_native.affine_transform) as observed:
        points = np.array([[1., 2.], [3., 4.]])
        transforms.affine_transform(points, np.eye(3))
        transforms.Affine2D().transform_affine(points)
        transforms.Affine2D().transform_path_affine(MplPath(points))
        assert observed.call_count == 3
    expected = json.loads(args.fixture.read_text(encoding='utf-8'))
    # JSON canonicalization also normalizes warning/trace tuples to lists.
    actual = json.loads(json.dumps(actual))
    assert len(actual['cases']) == len(expected['cases'])
    failures = [dict(name=e['name'], expected=e['expected'], actual=a['expected'])
                for e, a in zip(expected['cases'], actual['cases'], strict=True)
                if e != a]
    report = dict(cases=len(actual['cases']), failures=failures, ownership=actual['ownership'],
                  native_entry_calls=observed.call_count, old_kernel_guard=True,
                  matplotlib=actual['matplotlib'], numpy=actual['numpy'],
                  fixture_sha256=hashlib.sha256(args.fixture.read_bytes()).hexdigest(),
                  transforms_sha256=actual['transforms_sha256'])
    args.report.write_text(json.dumps(report, indent=2) + '\n', encoding='utf-8', newline='\n')
    print(json.dumps(dict(cases=report['cases'], failures=len(failures))))
    for failure in failures[:5]:
        print(json.dumps(failure))
    if failures:
        raise SystemExit(1)


if __name__ == '__main__':
    main()
