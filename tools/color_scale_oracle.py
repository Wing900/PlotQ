"""Independent standard ScaleNorm oracle; run with unmodified Matplotlib 3.11.2."""
import functools
import json
from pathlib import Path
import matplotlib
from matplotlib import colors, scale
import numpy as np


def make(spec):
    kind = spec['kind']
    if kind == 'log': return colors.LogNorm(.1, 10)
    if kind == 'symlog': return colors.SymLogNorm(1, vmin=-10, vmax=10)
    if kind == 'asinh': return colors.AsinhNorm(1, vmin=-10, vmax=10)
    if kind == 'log_base':
        cls = colors.make_norm_from_scale(functools.partial(scale.LogScale, base=spec['base'], nonpositive=spec['nonpositive']))(colors.Normalize)
        return cls(.1, 10)
    if kind == 'logit':
        cls = colors.make_norm_from_scale(functools.partial(scale.LogitScale, nonpositive=spec['nonpositive']))(colors.Normalize)
        return cls(.1, .9)
    if kind == 'linear':
        return colors.make_norm_from_scale(scale.LinearScale)(colors.Normalize)(-10, 10)
    if kind == 'function': return colors.FuncNorm((lambda x: x * 2 + 1, lambda x: (x - 1) / 2), -10, 10)
    if kind == 'decreasing': return colors.FuncNorm((lambda x: -x, lambda x: -x), -10, 10)
    if kind == 'functionlog':
        cls = colors.make_norm_from_scale(functools.partial(scale.FuncScaleLog, functions=(lambda x: x * 2, lambda x: x / 2), base=2))(colors.Normalize)
        return cls(.1, 10)
    raise AssertionError(kind)


if __name__ == '__main__':
    assert matplotlib.__version__ == '3.11.2'
    assert np.__version__ == '2.5.4'
    specs = [dict(kind=kind) for kind in ['log', 'symlog', 'asinh', 'linear', 'function', 'decreasing', 'functionlog']]
    specs += [dict(kind='log_base', base=base, nonpositive=mode) for base in [.5,2,3,np.e,10] for mode in ['mask','clip']]
    specs += [dict(kind='logit', nonpositive=mode) for mode in ['mask','clip']]
    cases = []
    for spec in specs:
        for dtype in ['float16','float32','float64']:
            for inverse in [False,True]:
                for shape in ['vector', 'empty', 'scalar']:
                    for clip in ([False,True] if shape == 'vector' else [False]):
                        values = [-2,0,.2,.5,1,2,np.nan,np.inf] if shape == 'vector' else ([] if shape == 'empty' else .5)
                        value = np.ma.array(values, dtype=dtype, mask=[0,0,1,0,0,0,0,0] if shape == 'vector' else False)
                        norm = make(spec)
                        result = norm.inverse(value) if inverse else norm(value,clip)
                        cases.append(dict(spec=spec, dtype=dtype, inverse=inverse, clip=clip,
                                          values=value.data.tolist(), mask=np.ma.getmaskarray(value).tolist(),
                                          output=np.ma.getdata(result).tolist(), output_mask=np.ma.getmaskarray(result).tolist(),
                                          output_dtype=str(np.asarray(result).dtype)))
    path = Path(__file__).resolve().parents[1]/'tests/fixtures/color-scale-facade.json'
    path.write_text(json.dumps(dict(upstream=matplotlib.__version__,numpy=np.__version__,cases=cases),indent=2)+'\n',newline='\n')
    print(f'{len(cases)} independent ScaleNorm API cases')
