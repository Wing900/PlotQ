"""Pinned bivariate source-operation policy and callback fixtures."""
from pathlib import Path
import json
import warnings
import numpy as np
from matplotlib import colors


def encoded(value):
    a = np.asarray(np.ma.getdata(value))
    return dict(dtype=str(a.dtype), shape=list(a.shape), values=a.tolist(), mask=np.ma.getmaskarray(value).tolist())


def run(spec, call=None):
    dtype, scenario, policy = spec['dtype'], spec['scenario'], spec['policy']
    lut = np.ones((4, 3, 4), dtype=dtype)
    coords = []
    class Capture(colors.BivarColormapFromImage):
        def _clip(self, values):
            coords.extend(values)
    cm = Capture(lut)
    # Constructor preserves float input, and declares initialization eagerly.
    x = np.array([.25, .5, 1.], dtype=dtype)
    y = np.array([.25, .5, 1.], dtype=dtype)
    alpha = None
    as_bytes = False
    if scenario in ('scale', 'mutation_scale'):
        x[0] = np.finfo(dtype).max
    elif scenario in ('snan', 'snan_2d', 'snan_large', 'snan_mutation'):
        bits = {'float16': ('uint16', 0x7c01), 'float32': ('uint32', 0x7f800001), 'float64': ('uint64', 0x7ff0000000000001)}[dtype]
        x.view(bits[0])[0] = bits[1]
        if scenario == 'snan_2d':
            x, y = x.reshape(1, 3), y.reshape(1, 3)
        if scenario == 'snan_large':
            x, y = np.resize(x, 17), np.resize(y, 17)
        if scenario == 'snan_mutation':
            x[1] = np.finfo(dtype).max
    elif scenario == 'masked':
        x = np.ma.array([1., .5, np.nan], dtype=dtype, mask=[True, False, False])
    elif scenario in ('bytes', 'mutation_bytes'):
        cm._lut[1, 0] = np.finfo(dtype).max
        as_bytes = True
    elif scenario == 'bad':
        x[0] = np.nan
        cm._rgba_bad = (1e300, 0., 0., 1.)
    elif scenario == 'outside':
        x[0] = -1
        cm._rgba_outside = (1e300, 0., 0., 1.)
    elif scenario == 'alpha':
        as_bytes = True
        alpha = np.array([np.nan, .5, 1.], dtype=dtype)
    elif scenario == 'alpha_masked':
        as_bytes = True
        alpha = np.ma.array([.5, 1., np.nan], dtype=dtype, mask=[True, False, True])
    elif scenario == 'alpha_scalar':
        as_bytes = True
        alpha = np.dtype(dtype).type(np.nan)
    elif scenario == 'endian':
        x = x.astype(np.dtype(dtype).newbyteorder('>'))
        cm._lut = cm._lut.astype(np.dtype(dtype).newbyteorder('>'))
    result = {}
    events = []
    def callback(message, flags):
        events.append([message, flags, [encoded(v) for v in coords], np.geterr()])
        if scenario == 'snan_mutation':
            coords[0].data[:] = .25
            np.seterr(all='ignore')
        if scenario == 'mutation_scale':
            coords[0].data[:] = [1., 2., 4.]
            coords[0].mask = [False, True, False]
            cm._lut[:] = [.1, .2, .3, .4]
        if scenario == 'mutation_bytes':
            cm._rgba_bad = (0., 0., 0., 0.)
    buffer_size = np.setbufsize(16)
    previous = np.geterrcall()
    np.seterrcall(callback)
    try:
        with warnings.catch_warnings(record=True) as records, np.errstate(all=policy):
            warnings.simplefilter('always')
            try:
                output = cm((x, y), alpha=alpha, bytes=as_bytes) if call is None else call(cm, (x, y), alpha=alpha, bytes=as_bytes)
                result['output'] = encoded(output)
            except Exception as exc:
                result['error'] = [type(exc).__name__, str(exc)]
            result['warnings'] = [[type(w.message).__name__, str(w.message)] for w in records]
    finally:
        np.seterrcall(previous)
        np.setbufsize(buffer_size)
    result['events'] = events
    result['after'] = [encoded(v) for v in coords]
    return result


if __name__ == '__main__':
    import matplotlib
    assert matplotlib.__version__ == '3.11.2'
    cases = []
    for dtype in ('float16', 'float32', 'float64'):
        for scenario in ('ordinary', 'scale', 'snan', 'snan_2d', 'snan_large', 'snan_mutation', 'masked', 'bytes', 'bad', 'outside', 'alpha', 'alpha_masked', 'alpha_scalar', 'endian', 'mutation_scale', 'mutation_bytes'):
            for policy in ('ignore', 'warn', 'raise', 'call'):
                spec = dict(dtype=dtype, scenario=scenario, policy=policy)
                cases.append(dict(spec=spec, expected=run(spec)))
    Path('tests/fixtures/color-bivariate-diagnostics.json').write_text(json.dumps(cases, indent=2, allow_nan=True)+'\n', encoding='utf8', newline='\n')
    print('captured', len(cases))
