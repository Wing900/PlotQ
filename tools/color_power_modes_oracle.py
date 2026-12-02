"""Independent ndarray power scalar-exponent versus array-exponent loops."""
from pathlib import Path
import json
import numpy as np
import matplotlib
from matplotlib.colors import PowerNorm

assert matplotlib.__version__ == '3.11.2'


def rust(value):
    value = float(value)
    if np.isnan(value):
        return 'f64::NAN'
    if np.isposinf(value):
        return 'f64::INFINITY'
    if np.isneginf(value):
        return 'f64::NEG_INFINITY'
    return repr(value)


lines = ['// Independent NumPy 2.5.4 ndarray power source-loop references.', '&[']
count = 0
for dtype, precision, tiny_power in [('float16','F16',-12), ('float32','F32',-74), ('float64','F64',-537)]:
    info = np.finfo(dtype)
    values = [0., -0., .25, .5, 1., 2., -1., float(info.max), float(info.tiny), float(info.smallest_subnormal), 2.**tiny_power, float('inf'), -float('inf'), float('nan')]
    for value in values:
        for gamma in [0., 1., -1., .5, 2., 3., 4., .1, -2.]:
            for scalar in [False, True]:
                a = np.array([value], dtype=dtype)
                b = np.array(gamma if scalar else [gamma], dtype=dtype)
                flags = []
                previous = np.geterrcall()
                np.seterrcall(lambda message, bits: flags.append(bits))
                try:
                    with np.errstate(all='call'):
                        output = np.power(a, b)[0]
                finally:
                    np.seterrcall(previous)
                bits = 0
                for flag in flags:
                    bits |= flag
                lines.append(f'    (Precision::{precision}, {rust(a[0])}, {rust(b.flat[0])}, {str(scalar).lower()}, {rust(output)}, {bits}),')
                count += 1
lines.append(']')
Path('src-core/gx-engine/src/color/power_reference.rs').write_text('\n'.join(lines)+'\n', encoding='utf-8', newline='\n')
print('captured', count, 'power source-loop cases')
cases = []
for dtype, tiny_power in [('float16', -12), ('float32', -74), ('float64', -537)]:
    info = np.finfo(dtype)
    data = np.array([info.smallest_subnormal, 2.**tiny_power, .25, 1, 2, info.max, np.inf], dtype=dtype)
    for data in (data, data[[1]], data[[5]]):
        for gamma in [0., 1., -1., .5, 2., 3.]:
            for array in [False, True]:
                for inverse in [False, True]:
                    exponent = np.array([gamma], dtype=dtype) if array else gamma
                    events = []
                    previous = np.geterrcall()
                    np.seterrcall(lambda message, flags: events.append([message, flags]))
                    case = dict(dtype=dtype, gamma=gamma, array=array, inverse=inverse, values=data.tolist())
                    try:
                        with np.errstate(all='call'):
                            try:
                                norm = PowerNorm(exponent, 0, 1)
                                output = norm.inverse(data) if inverse else norm(data)
                                case['output'] = dict(dtype=str(output.dtype), values=output.data.tolist(), mask=np.ma.getmaskarray(output).tolist())
                            except Exception as exc:
                                case['error'] = [type(exc).__name__, str(exc)]
                    finally:
                        np.seterrcall(previous)
                    case['events'] = events
                    cases.append(case)
Path('tests/fixtures/color-power-modes.json').write_text(json.dumps(cases, indent=2, allow_nan=True)+'\n', encoding='utf-8', newline='\n')
print('captured', len(cases), 'PowerNorm source-mode cases')
