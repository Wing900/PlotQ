"""Capture ordered affine/PowerNorm arithmetic independently from native code."""
from pathlib import Path
import json
import warnings
import numpy as np
import matplotlib
from matplotlib.colors import Normalize, PowerNorm

assert matplotlib.__version__ == '3.11.2'


def encoded(value):
    data = np.asarray(np.ma.getdata(value))
    return dict(dtype=str(data.dtype), shape=list(data.shape), values=data.tolist(),
                mask=np.ma.getmaskarray(value).tolist())


cases = []
for dtype in ('float16', 'float32', 'float64'):
    for scenario in ('linear_span', 'linear_invalid', 'linear_inverse',
                     'power_span', 'power_underflow', 'power_inverse'):
        for policy in ('ignore', 'warn', 'raise', 'call', 'log'):
            maximum = float(np.finfo(dtype).max)
            data = np.ma.array([maximum, 0., np.nan], dtype=dtype, mask=[False, False, True])
            if scenario == 'linear_span':
                norm = Normalize(np.dtype(dtype).type(-maximum), np.dtype(dtype).type(maximum))
            elif scenario == 'linear_invalid':
                norm = Normalize(-np.inf, np.inf)
            elif scenario == 'linear_inverse':
                norm = Normalize(0, 2)
            elif scenario == 'power_span':
                norm = PowerNorm(.5, -maximum, maximum)
            elif scenario == 'power_underflow':
                data = np.ma.array([.001, .5, np.nan], dtype=dtype, mask=[False, False, True])
                norm = PowerNorm(100, 0, 1)
            else:
                norm = PowerNorm(.1, 0, 2)
            case = dict(dtype=dtype, scenario=scenario, policy=policy, input=encoded(data))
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
                        case['output'] = encoded(norm.inverse(data) if scenario.endswith('inverse') else norm(data))
                    except Exception as exc:
                        case['error'] = [type(exc).__name__, str(exc)]
                    case['warnings'] = [[type(w.message).__name__, str(w.message)] for w in records]
            finally:
                np.seterrcall(previous)
            case['events'] = events
            case['after'] = encoded(data)
            cases.append(case)
for dtype in ('float16', 'float32', 'float64'):
    for clip in (False, True):
        data = np.ma.array([-2, .3, np.nan], dtype=dtype, mask=[False, False, True])
        with np.errstate(all='ignore'):
            output = Normalize(.1, .7, clip=clip)(data)
        cases.append(dict(dtype=dtype, scenario='linear_clip', policy='ignore', clip=clip,
                          input=encoded(data), output=encoded(output), warnings=[], events=[]))
for policy in ('call', 'raise'):
    class Captured(Normalize):
        def process_value(self, value):
            result, scalar = super().process_value(value)
            if result.shape == (2,):
                self.prepared = result
            return result, scalar
    norm = Captured(-1e308, 1e308)
    events = []
    def callback(message, flags):
        events.append([message, flags, encoded(norm.prepared)])
        norm.prepared.data[:] = [.5, .25]
        norm.vmin, norm.vmax = 0, 1
    previous = np.geterrcall()
    np.seterrcall(callback)
    case = dict(scenario='linear_callback', policy=policy)
    try:
        with np.errstate(all=policy):
            try:
                case['output'] = encoded(norm([1e308, .5]))
            except Exception as exc:
                case['error'] = [type(exc).__name__, str(exc)]
    finally:
        np.seterrcall(previous)
    case['events'] = events
    case['prepared'] = encoded(norm.prepared)
    cases.append(case)
for policy in ('call', 'raise'):
    class Captured(Normalize):
        def process_value(self, value):
            result, scalar = super().process_value(value)
            if result.shape == (2,):
                self.prepared = result
            return result, scalar
    norm = Captured(0, 1e10, clip=True)
    data = np.ma.array([2, 3], dtype=np.float16, mask=[True, False])
    events = []
    def callback(message, flags):
        events.append([message, flags, encoded(norm.prepared)])
        norm.prepared.data[:] = [.25, .5]
        norm.prepared.mask[:] = [False, True]
    previous = np.geterrcall()
    np.seterrcall(callback)
    case = dict(scenario='linear_clip_callback', policy=policy)
    try:
        with np.errstate(all=policy):
            try:
                case['output'] = encoded(norm(data))
            except Exception as exc:
                case['error'] = [type(exc).__name__, str(exc)]
    finally:
        np.seterrcall(previous)
    case['events'] = events
    case['prepared'] = encoded(norm.prepared)
    cases.append(case)
for gamma_kind in ('python_int','python_float','numpy16','numpy64','array'):
    for policy in ('ignore','warn','raise','call','log'):
        gamma = 0 if gamma_kind == 'python_int' else 0. if gamma_kind == 'python_float' else np.float16(0) if gamma_kind == 'numpy16' else np.float64(0) if gamma_kind == 'numpy64' else np.array(0.)
        data = np.ma.array([.5, 2], dtype=np.float16)
        case = dict(dtype='float16', scenario='power_zero', gamma_kind=gamma_kind, policy=policy, input=encoded(data))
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
                    case['output'] = encoded(PowerNorm(gamma, 0, 1).inverse(data))
                except Exception as exc:
                    case['error'] = [type(exc).__name__, str(exc)]
                case['warnings'] = [[type(w.message).__name__, str(w.message)] for w in records]
        finally:
            np.seterrcall(previous)
        case['events'] = events
        cases.append(case)
for mutation in ('selection','cast','weak_cast','reciprocal'):
    class Captured(PowerNorm):
        def process_value(self, value):
            result, scalar = super().process_value(value)
            if result.shape == (2,):
                self.prepared = result
            return result, scalar
    gamma = 10 if mutation == 'selection' else 10**20 if mutation == 'weak_cast' else np.float64(0) if mutation == 'reciprocal' else np.float64(10)
    norm = Captured(gamma, 0, 1)
    events = []
    def callback(message, flags):
        events.append([message, flags, encoded(norm.prepared)])
        norm.prepared.data[:] = [-1, .1]
    previous = np.geterrcall()
    np.seterrcall(callback)
    case = dict(scenario='power_callback', mutation=mutation)
    try:
        with np.errstate(all='call'):
            try:
                invoke = norm.inverse if mutation == 'reciprocal' else norm
                case['output'] = encoded(invoke(np.array([1000, 2], dtype=np.float16)))
            except Exception as exc:
                case['error'] = [type(exc).__name__, str(exc)]
    finally:
        np.seterrcall(previous)
    case['events'] = events
    case['prepared'] = encoded(norm.prepared)
    cases.append(case)
for dtype in ('float16', 'float32', 'float64'):
    for clip in (False, True):
        data = np.ma.array([-2, .3, np.nan], dtype=dtype, mask=[False, False, True])
        with np.errstate(all='ignore'):
            output = PowerNorm(.5, .1, .7, clip=clip)(data)
        cases.append(dict(dtype=dtype, scenario='power_clip', policy='ignore', clip=clip,
                          input=encoded(data), output=encoded(output), warnings=[], events=[]))
path = Path('tests/fixtures/color-norm-diagnostics.json')
path.write_text(json.dumps(cases, indent=2, allow_nan=True)+'\n', encoding='utf-8', newline='\n')
print('captured', len(cases), 'normalization policy cases')
