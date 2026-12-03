"""Independent NumPy scalar arithmetic reference: storage and ordered diagnostics.

This validates the already-promoted leaf ABI, not operand promotion or the
Affine2D standard entrypoints. Each process imports exactly one provider.
"""
import argparse
import hashlib
import json
import operator
import os
from pathlib import Path
import warnings

import numpy as np


def operands():
    rng = np.random.default_rng(613038)
    for dtype in ['bool', 'i1', 'u1', 'i2', 'u2', 'i4', 'u4', 'i8', 'u8']:
        dtype = np.dtype(dtype)
        if dtype.kind == 'b':
            values = [False, True]
        else:
            limits = np.iinfo(dtype)
            values = sorted(set([limits.min, limits.min + 1, 0, 1, 2,
                                 limits.max // 2, limits.max - 1, limits.max]))
            if dtype.kind == 'i':
                values.extend([-1, -2])
        for i, a in enumerate(values):
            for j, b in enumerate(values):
                yield f'{dtype.name}/boundary/{i}/{j}', dtype.type(a), dtype.type(b)
        for i in range(100):
            if dtype.kind == 'b':
                break
            pair = np.frombuffer(rng.bytes(2 * dtype.itemsize), dtype=dtype)
            yield f'{dtype.name}/random/{i}', *pair
    for dtype in ['f2', 'f4', 'f8', 'c8', 'c16']:
        dtype = np.dtype(dtype)
        component = np.dtype('f4' if dtype == np.dtype('c8') else
                             'f8' if dtype == np.dtype('c16') else dtype)
        info = np.finfo(component)
        values = [0., -0., 1., -1., 2., .1, info.max, -info.max,
                  info.tiny, -info.tiny, info.smallest_subnormal,
                  -info.smallest_subnormal, np.inf, -np.inf, np.nan]
        # Distinct quiet/signaling payloads are declared directly in storage.
        uint = np.dtype(f'u{component.itemsize}')
        bits = {2: [0x7e23, 0xfe45, 0x7c67],
                4: [0x7fc00123, 0xffc00456, 0x7f800789],
                8: [0x7ff8000000000123, 0xfff8000000000456, 0x7ff0000000000789]}
        values.extend(np.array(bits[component.itemsize], dtype=uint).view(component))
        if dtype.kind == 'c':
            parts = np.zeros((len(values) * 3, 2), dtype=component)
            for i, entry in enumerate(values):
                parts[i * 3] = [entry, 0.]
                parts[i * 3 + 1] = [0., entry]
                parts[i * 3 + 2] = [entry, -1.25]
            values = list(parts.view(dtype).reshape(-1))
        else:
            values = list(np.array(values, dtype=dtype))
        for i, a in enumerate(values):
            for j, b in enumerate(values):
                yield f'{dtype.name}/boundary/{i}/{j}', a, b
        for i in range(500):
            pair = np.frombuffer(rng.bytes(2 * dtype.itemsize), dtype=dtype)
            yield f'{dtype.name}/random/{i}', *pair


def capture(native, *, floating_only=False):
    if native:
        from matplotlib_gx import _native
        from matplotlib_gx.frontend.numeric_diagnostics import publish

        def apply(name, a, b):
            result, event = _native.numeric_scalar_binary(np.asarray(a), np.asarray(b), name)
            publish([event])
            return result
    else:
        operators = dict(add=operator.add, subtract=operator.sub, multiply=operator.mul)

        def apply(name, a, b):
            return operators[name](a, b)

    records = []
    for name, a, b in operands():
        if floating_only and (a.dtype.kind not in 'fc' or '/random/' not in name):
            continue
        for operation in ['add', 'subtract', 'multiply']:
            # Bool subtraction has no numeric loop. Its public TypeError belongs
            # to the future promotion/operator-dispatch layer, outside this ABI.
            if a.dtype.kind == 'b' and operation == 'subtract':
                continue
            with warnings.catch_warnings(record=True) as caught, np.errstate(all='warn'):
                warnings.simplefilter('always')
                try:
                    result = apply(operation, a, b)
                    result = dict(type=type(result).__name__, dtype=result.dtype.str,
                                  bytes=result.tobytes().hex())
                except Exception as error:
                    result = dict(error=type(error).__name__, message=str(error))
                result['warnings'] = [(type(w.message).__name__, str(w.message)) for w in caught]
            records.append(dict(name=f'{name}/{operation}', result=result))
    return records


def rounding_capture(native):
    """Changing caller rounding cannot be hidden by precomputed real results."""
    if os.name != 'nt':
        raise RuntimeError('rounding reference requires the pinned Windows runtime')
    import ctypes
    runtime = ctypes.CDLL('ucrtbase')
    control = runtime._controlfp_s
    control.argtypes = [ctypes.POINTER(ctypes.c_uint), ctypes.c_uint, ctypes.c_uint]
    control.restype = ctypes.c_int
    current = ctypes.c_uint()
    if control(ctypes.byref(current), 0, 0) != 0:
        raise RuntimeError('cannot read caller rounding mode')
    original = current.value
    records = []
    try:
        for mode in [0, 0x100, 0x200, 0x300]:
            if control(ctypes.byref(current), mode, 0x300) != 0:
                raise RuntimeError('cannot set caller rounding mode')
            for record in capture(native, floating_only=True):
                record['name'] = f'rounding/{mode}/{record["name"]}'
                records.append(record)
            if control(ctypes.byref(current), 0, 0) != 0 or current.value & 0x300 != mode:
                raise RuntimeError('scalar evaluation changed the caller rounding mode')
    finally:
        if control(ctypes.byref(current), original, 0x300) != 0:
            raise RuntimeError('cannot restore caller rounding mode')
    return records


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--write', type=Path)
    parser.add_argument('--check', type=Path)
    parser.add_argument('--report', type=Path)
    parser.add_argument('--rounding-modes', action='store_true')
    args = parser.parse_args()
    cases = (rounding_capture if args.rounding_modes else capture)(args.check is not None)
    identity = dict(source_sha256=hashlib.sha256(Path(__file__).read_bytes()).hexdigest(),
                    numpy_version=np.__version__)
    if args.write:
        args.write.parent.mkdir(parents=True, exist_ok=True)
        args.write.write_text(json.dumps(dict(cases=cases, **identity), indent=2)+'\n', encoding='utf-8')
    if args.check:
        expected = json.loads(args.check.read_text(encoding='utf-8'))['cases']
        actual = json.loads(json.dumps(cases))
        assert len(expected) == len(actual)
        differences = [dict(name=a['name'], expected=e['result'], actual=a['result'])
                       for e, a in zip(expected, actual) if e != a]
        report = dict(cases=len(cases), differences=differences,
                      reference_sha256=hashlib.sha256(args.check.read_bytes()).hexdigest(), **identity)
        if args.report:
            args.report.write_text(json.dumps(report, indent=2)+'\n', encoding='utf-8')
        print(json.dumps(dict(cases=len(cases), differences=len(differences))))
        raise SystemExit(bool(differences))
    print(json.dumps(dict(cases=len(cases))))
