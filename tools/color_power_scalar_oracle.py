"""Pinned PowerNorm raw Python scalar boundaries and per-operation policy."""
from pathlib import Path
import json
import warnings
import numpy as np
import matplotlib
from matplotlib.colors import PowerNorm

assert matplotlib.__version__ == '3.11.2'
gammas = [0, 0., -0., False, 10**20, 10**30, 10**300, 10**1000,
          -10**20, -10**300, -10**1000, 1e20, 1e300, -1e300,
          float('inf'), -float('inf'), 1e-300, -1e-300]
cases = []
for dtype in ('float16', 'float32', 'float64'):
    for gamma in gammas:
        for inverse in (False, True):
            for policy in ('ignore', 'warn', 'raise', 'call', 'log'):
                value = np.array([-.25, .25, .5, 1, 2], dtype=dtype)
                case = dict(dtype=dtype, gamma=gamma, inverse=inverse, policy=policy)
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
                            norm = PowerNorm(gamma, 0, 1)
                            result = norm.inverse(value) if inverse else norm(value)
                            case['output'] = dict(dtype=str(result.dtype), values=np.ma.getdata(result).tolist(), mask=np.ma.getmaskarray(result).tolist())
                        except Exception as exc:
                            case['error'] = [type(exc).__name__, str(exc)]
                        case['warnings'] = [[type(w.message).__name__, str(w.message)] for w in records]
                finally:
                    np.seterrcall(previous)
                case['events'] = events
                cases.append(case)
Path('tests/fixtures/color-power-scalar-diagnostics.json').write_text(json.dumps(cases, indent=2, allow_nan=True)+'\n', encoding='utf-8', newline='\n')
print('captured', len(cases), 'raw Python gamma cases')
