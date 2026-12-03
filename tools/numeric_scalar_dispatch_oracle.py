"""Independent mixed builtin scalar operator dispatch against pinned NumPy."""
import argparse
import hashlib
import json
import operator
import struct
from pathlib import Path
import warnings
import numpy as np


def values():
    result = []
    seen = set()
    for code in '?bBhHiIlLqQefdgFDG':
        dtype = np.dtype(code)
        if dtype.type in seen:
            continue
        seen.add(dtype.type)
        if dtype.kind == 'b':
            samples = [False, True]
        elif dtype.kind in 'iu':
            info = np.iinfo(dtype)
            samples = [info.min, 0, 1, 2, info.max]
        else:
            info = np.finfo(dtype)
            samples = [-0., 1., -.125, info.max, info.smallest_subnormal, np.inf, np.nan]
            if dtype.kind == 'c':
                samples += [1 + 2j, complex(np.inf, np.nan), complex(-0., -1.)]
        for index, sample in enumerate(samples):
            result.append((f'{dtype.type.__name__}/{index}', dtype.type(sample)))
        if dtype.kind == 'f':
            component = np.dtype('f' + str(dtype.itemsize))
            bits = {2: [0x7e23, 0xfc45], 4: [0x7fc00123, 0xff800456],
                    8: [0x7ff8000000000123, 0xfff0000000000456]}[dtype.itemsize]
            for index, bits in enumerate(bits):
                raw = np.array(bits, dtype=f'u{dtype.itemsize}').view(component)[()]
                if dtype.type is not component.type:
                    raw = np.asarray(raw).view(dtype)[()]
                result.append((f'{dtype.type.__name__}/nan/{index}', raw))
    qnan = struct.unpack('>d', bytes.fromhex('7ff8000000000123'))[0]
    snan = struct.unpack('>d', bytes.fromhex('fff0000000000456'))[0]
    for index, sample in enumerate([False, True, 0, 1, -1, 256, -(2**63),
                                    2**64 - 1, 2**64, 10**1000,
                                    0., -0., 1.25, 1e300, 1e-300, np.inf, np.nan,
                                    1 + 2j, complex(np.inf, np.nan),
                                    complex(qnan, 1.), complex(snan, qnan),
                                    complex(np.inf, snan)]):
        result.append((f'python/{type(sample).__name__}/{index}', sample))
    return result


def pairs():
    samples = values()
    for aname, a in samples:
        for bname, b in samples:
            if isinstance(a, np.generic) or isinstance(b, np.generic):
                yield f'{aname}+{bname}', a, b
    rng = np.random.default_rng(171023)
    dtypes = [np.dtype(code) for code in 'bBhHiIlLqQefdgFDG']
    for index in range(4000):
        a_dtype, b_dtype = (dtypes[int(rng.integers(len(dtypes)))] for _ in range(2))
        a = np.frombuffer(rng.bytes(a_dtype.itemsize), dtype=a_dtype)[0]
        b = np.frombuffer(rng.bytes(b_dtype.itemsize), dtype=b_dtype)[0]
        if index % 4 == 0:
            b = b.item()
        yield f'random/{index}/{type(a).__name__}/{type(b).__name__}', a, b


def stored(value):
    record = dict(type=type(value).__name__)
    if isinstance(value, np.generic):
        record.update(dtype=value.dtype.str, bytes=value.tobytes().hex())
    elif type(value) in (int, bool):
        record['integer'] = str(value)
    elif type(value) is float:
        record['bytes'] = struct.pack('>d', value).hex()
    elif type(value) is complex:
        record['bytes'] = struct.pack('>dd', value.real, value.imag).hex()
    else:
        raise AssertionError(f'unhandled reference result type: {type(value)}')
    return record


def capture(native):
    if native:
        from matplotlib_gx.frontend.numeric_scalar_stages import operation as apply
    else:
        operators = dict(add=operator.add, subtract=operator.sub, multiply=operator.mul)
        def apply(a, b, name):
            return operators[name](a, b)
    result = []
    for name, a, b in pairs():
        for operation in ('add', 'subtract', 'multiply'):
            with warnings.catch_warnings(record=True) as caught, np.errstate(all='warn'):
                warnings.simplefilter('always')
                try:
                    record = stored(apply(a, b, operation))
                except Exception as error:
                    record = dict(error=type(error).__name__, message=str(error))
                record['warnings'] = [(type(w.message).__name__, str(w.message)) for w in caught]
            result.append(dict(name=f'{name}/{operation}', result=record))
    for scenario in ('cast_changes_policy', 'cast_changes_callback', 'cast_raises'):
        trace = []
        # Cast quiets the signaling real component; the main operation can still
        # overflow in the independent imaginary component.
        a = np.array([0x7f800123, 0x7f7fffff], dtype='u4').view('c8')[0]
        b = np.float64(1e308)
        def second(description, flags):
            trace.append(['second', description, flags, np.geterr()])
        def callback(description, flags):
            trace.append(['first', description, flags, np.geterr()])
            if scenario == 'cast_changes_policy':
                np.seterr(over='raise')
            elif scenario == 'cast_changes_callback':
                np.seterrcall(second)
            else:
                raise RuntimeError('cast callback stopped operation')
        original = np.geterrcall()
        try:
            with np.errstate(all='call'):
                np.seterrcall(callback)
                try:
                    record = stored(apply(a, b, 'multiply'))
                except Exception as error:
                    record = dict(error=type(error).__name__, message=str(error))
                record.update(trace=trace, policy=np.geterr())
        finally:
            np.seterrcall(original)
        result.append(dict(name=f'callback/{scenario}', result=record))
    return result


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--write', type=Path)
    parser.add_argument('--check', type=Path)
    parser.add_argument('--report', type=Path)
    args = parser.parse_args()
    cases = capture(args.check is not None)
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
