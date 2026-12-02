"""Independent affine inverse scalar/array/masked source-loop capture."""
from pathlib import Path
import json
import warnings
import numpy as np
import matplotlib
from matplotlib.colors import Normalize

assert matplotlib.__version__ == '3.11.2'


def encoded(value):
    data = np.asarray(np.ma.getdata(value))
    return dict(type=type(value).__name__, dtype=str(data.dtype), shape=list(data.shape),
                values=data.tolist(), mask=np.ma.getmaskarray(value).tolist())


cases = []
for dtype in ('float16', 'float32', 'float64'):
    for kind in ('scalar', 'zero_dimensional', 'array', 'masked', 'masked_scalar'):
        for bounds in ('ordinary', 'span_overflow', 'span_invalid', 'add_invalid'):
            for policy in ('ignore', 'warn', 'raise', 'call', 'log'):
                raw = np.finfo(dtype).max if bounds == 'ordinary' else 1 if bounds == 'add_invalid' else 0
                value = np.dtype(dtype).type(raw) if kind == 'scalar' else np.array(raw, dtype=dtype) if kind == 'zero_dimensional' else np.array([raw, 1], dtype=dtype)
                if kind == 'masked':
                    value = np.ma.array(value, mask=[False, True])
                if kind == 'masked_scalar':
                    value = np.ma.array(raw, dtype=dtype, mask=True)
                low, high = (0, 2) if bounds == 'ordinary' else (-1e308, 1e308) if bounds == 'span_overflow' else (np.inf, 0) if bounds == 'add_invalid' else (np.inf, np.inf)
                case = dict(dtype=dtype, kind=kind, bounds=bounds, policy=policy)
                events = []
                def callback(message, flags):
                    events.append(['call', message, flags, np.geterr()])
                class Log:
                    def write(self, message):
                        events.append(['log', message])
                previous = np.geterrcall()
                np.seterrcall(Log() if policy == 'log' else callback)
                try:
                    with warnings.catch_warnings(record=True) as records, np.errstate(all=policy):
                        warnings.simplefilter('always')
                        try:
                            case['output'] = encoded(Normalize(low, high).inverse(value))
                        except Exception as exc:
                            case['error'] = [type(exc).__name__, str(exc)]
                        case['warnings'] = [[type(w.message).__name__, str(w.message)] for w in records]
                finally:
                    np.seterrcall(previous)
                case['events'] = events
                cases.append(case)
for mutation in ('span', 'multiply', 'addition'):
    low, high = (-1e308, 1e308) if mutation == 'span' else (0, 2) if mutation == 'multiply' else (-1e308, 0)
    value = np.ma.array([.5, 1] if mutation == 'span' else [np.finfo(float).max, .5] if mutation == 'multiply' else [-1., 0.], mask=[False, True])
    norm = Normalize(low, high)
    events = []
    def callback(message, flags):
        events.append([message, flags, np.geterr(), encoded(value)])
        value.data[:] = [.25, .75]
        value.mask[:] = [True, False]
        norm.vmin, norm.vmax = 0, 1
    previous = np.geterrcall()
    np.seterrcall(callback)
    case = dict(kind='mutation', mutation=mutation)
    try:
        with np.errstate(all='call'):
            try:
                case['output'] = encoded(norm.inverse(value))
            except Exception as exc:
                case['error'] = [type(exc).__name__, str(exc)]
    finally:
        np.seterrcall(previous)
    case['events'] = events
    case['after'] = encoded(value)
    cases.append(case)
Path('tests/fixtures/color-inverse-diagnostics.json').write_text(json.dumps(cases, indent=2, allow_nan=True)+'\n', encoding='utf-8', newline='\n')
print('captured', len(cases), 'affine inverse policy cases')
