"""Independent rotate boundary oracle: bytes, identity, callbacks and failures."""
import argparse
import hashlib
import json
import math
import os
from pathlib import Path
import struct
import warnings

import numpy as np
from matplotlib.transforms import Affine2D


def capture(provider=False):
    if provider:
        from matplotlib_gx.facade_affine import rotate
    else:
        rotate = Affine2D.rotate
    records = []

    def scalar(value):
        if type(value) in (float, np.float64):
            return dict(real=struct.pack('>d', value).hex())
        if type(value) is complex:
            return dict(complex=[scalar(value.real), scalar(value.imag)])
        if isinstance(value, (int, np.integer, bool)):
            return dict(integer=str(value))
        return dict(type=type(value).__name__, text=str(value))

    def stored(matrix):
        if not isinstance(matrix, np.ndarray):
            return dict(type=type(matrix).__name__)
        result = dict(shape=matrix.shape, dtype=matrix.dtype.str)
        if matrix.dtype.kind == 'O':
            result['values'] = [scalar(value) for value in matrix.flat]
        else:
            result['bytes'] = matrix.tobytes().hex()
        return result

    def case(name, matrix, theta, setup=None):
        trace = []

        class Transform(Affine2D):
            def invalidate(self):
                trace.append('invalidate')
                super().invalidate()

        obj = Transform()
        obj.set_matrix(matrix)
        obj._invalid = 0
        inverse = obj._inverted = object()
        trace.clear()
        if setup is not None:
            theta = setup(obj, trace)
        before = obj._mtx
        with warnings.catch_warnings(record=True) as caught, np.errstate(all='warn'):
            warnings.simplefilter('always')
            try:
                returned = rotate(obj, theta)
                result = dict(returned_self=returned is obj)
            except Exception as error:
                result = dict(error=type(error).__name__, message=str(error))
            result.update(matrix=stored(obj._mtx), original=stored(before),
                          same_matrix=obj._mtx is before,
                          inverse_retained=obj._inverted is inverse,
                          invalid=obj._invalid, trace=trace,
                          warnings=[(type(w.message).__name__, str(w.message)) for w in caught])
        records.append(dict(name=name, result=result))

    base = np.array([[1., -2., .125], [3.25, -0., -8.], [0., 0., 1.]])
    angles = [0., -0., .25, math.pi/2, math.pi, -12., 1e-300, 1e300,
              float('nan'), float('inf'), -float('inf')]
    for dtype in ['f2', 'f4', 'f8', '>f8', 'i8', 'u8', 'c8', 'c16', 'O']:
        source = base if dtype not in ['i8', 'u8'] else np.abs(base)
        for index, theta in enumerate(angles):
            case(f'dtype/{dtype}/{index}', source.astype(dtype), theta)
    for value in [np.nan, np.inf, -np.inf, 1e308, -1e308, 5e-324, -0.]:
        for dtype in ['f8', 'c16']:
            matrix = base.astype(dtype)
            matrix[0, 1] = value
            if dtype == 'c16':
                matrix[1, 0] = complex(0., value)
            case(f'nonfinite/{dtype}/{value}', matrix, .75)
    nan_values = [struct.unpack('>d', bytes.fromhex(bits))[0] for bits in
                  ['7ff8000000000123', 'fff8000000000456', '7ff0000000000789']]
    for dtype in ['f8', 'c16']:
        for index, value in enumerate(nan_values):
            for row in range(2):
                for column in range(3):
                    matrix = base.astype(dtype)
                    matrix[row, column] = value
                    case(f'nan-storage/{dtype}/{index}/{row}/{column}', matrix, .75)
    for index, value in enumerate(nan_values):
        case(f'nan-angle/{index}', base.copy(), value)
    rng = np.random.default_rng(40931)
    for index in range(400):
        matrix = rng.uniform(-1e4, 1e4, size=(3, 3))
        if index % 2:
            matrix = matrix + 1j * rng.uniform(-10, 10, size=(3, 3))
        case(f'random/{index}', matrix, rng.uniform(-1e100, 1e100))
    for name, theta in dict(integer=2, boolean=True, np32=np.float32(.2), np64=np.float64(.2),
                            array0=np.array(.2), array1=np.array([.2]), array2=np.array([.2,.3]),
                            string='0.2', none=None, complex=1j, huge=10**1000).items():
        case(f'angle/{name}', base.copy(), theta)
    for name, matrix in dict(transposed=base.T, negative=base[::-1],
                              short=np.eye(2), long=np.eye(4), bad_rows=np.ones((3, 2)),
                              no_matrix=None).items():
        case(f'storage/{name}', matrix, .3)
    readonly = base.copy()
    readonly.flags.writeable = False
    case('storage/readonly', readonly, .3)
    unaligned = np.ndarray((3, 3), dtype='f8', buffer=bytearray(73), offset=1)
    unaligned[:] = base
    case('storage/unaligned', unaligned, .3)

    def angle_callback(obj, trace):
        class Angle:
            count = 0
            def __float__(self):
                self.count += 1
                trace.append(['float', self.count])
                obj._mtx = base.copy() * self.count
                return self.count / 10
        return Angle()
    case('callback/angle', base.copy(), None, angle_callback)

    for stop in [None, 0, 1, 4]:
        def writes(obj, trace, stop=stop):
            class Matrix(np.ndarray):
                def __setitem__(self, key, value):
                    trace.append(['write', list(key), scalar(value)])
                    if stop is not None and len(trace) == stop+1:
                        raise RuntimeError('intentional matrix write failure')
                    super().__setitem__(key, value)
            obj._mtx = base.copy().view(Matrix)
            return .3
        case(f'callback/writes/{stop}', base.copy(), None, writes)

    if os.name == 'nt':
        import ctypes
        crt = ctypes.CDLL('ucrtbase.dll')
        control = crt._controlfp_s
        control.argtypes = [ctypes.POINTER(ctypes.c_uint), ctypes.c_uint, ctypes.c_uint]
        control.restype = ctypes.c_int
        current = ctypes.c_uint()
        assert control(ctypes.byref(current), 0, 0) == 0
        original_mode = current.value
        for mode in [0x100, 0x200]:  # _RC_DOWN / _RC_UP, _MCW_RC = 0x300.
            def rounding_write(obj, trace, mode=mode):
                class Matrix(np.ndarray):
                    def __setitem__(self, key, value):
                        super().__setitem__(key, value)
                        if key == (0, 0):
                            assert control(ctypes.byref(current), mode, 0x300) == 0
                            trace.append('rounding changed after first write')
                obj._mtx = base.copy().view(Matrix)
                return .3
            try:
                case(f'callback/rounding/{mode}', base.copy(), None, rounding_write)
            finally:
                assert control(ctypes.byref(current), original_mode, 0x300) == 0

    def foreign(obj, trace):
        class Number(float):
            def __rmul__(self, left):
                trace.append(['multiply', float(self), scalar(left)])
                return left * float(self)
        obj._mtx = np.array([[Number(value) for value in row] for row in base], dtype=object)
        return .3
    case('callback/foreign_scalar', base.copy(), None, foreign)
    for returned in [7, True, 10**1000]:
        def returned_integer(obj, trace, returned=returned):
            class Number:
                def __repr__(self):
                    return 'ForeignProduct()'
                def __rmul__(self, left):
                    trace.append('foreign product')
                    return returned
            obj._mtx = np.full((3, 3), Number(), dtype=object)
            return .3
        case(f'callback/returned-integer/{type(returned).__name__}/{returned.bit_length()}',
             base.copy(), None, returned_integer)
    for value in [10**1000, 'x', None, 1+2j]:
        matrix = base.astype(object)
        matrix[1, 1] = value
        case(f'object/{type(value).__name__}', matrix, .3)
    return records


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--write', type=Path)
    parser.add_argument('--check', type=Path)
    parser.add_argument('--report', type=Path)
    parser.add_argument('--provider', action='store_true')
    args = parser.parse_args()
    cases = capture(args.provider)
    result = dict(cases=cases, source_sha256=hashlib.sha256(Path(__file__).read_bytes()).hexdigest())
    if args.write:
        args.write.parent.mkdir(parents=True, exist_ok=True)
        args.write.write_text(json.dumps(result, indent=2)+'\n', encoding='utf-8')
    if args.check:
        expected = json.loads(args.check.read_text(encoding='utf-8'))['cases']
        actual = json.loads(json.dumps(cases))
        assert len(expected) == len(actual)
        differences = [dict(name=a['name'], expected=e['result'], actual=a['result'])
                       for e,a in zip(expected,actual) if e != a]
        report = dict(cases=len(cases), differences=differences,
                      source_sha256=result['source_sha256'],
                      reference_sha256=hashlib.sha256(args.check.read_bytes()).hexdigest())
        if args.report:
            args.report.write_text(json.dumps(report, indent=2)+'\n', encoding='utf-8')
        print(json.dumps(dict(cases=len(cases), differences=len(differences))))
        raise SystemExit(bool(differences))
    print(json.dumps(dict(cases=len(cases))))
