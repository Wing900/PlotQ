"""Colormap declarations with native numeric table initialization."""
import numpy as np
from matplotlib.colors import ListedColormap, LinearSegmentedColormap, to_rgba_array

from .. import _native


def colormap_lut(cmap, *, family=None):
    """Return the standard compatibility LUT, initializing built-ins natively."""
    if family is None and cmap._isinit:
        return cmap._lut
    sentinels = dict(bad=cmap._rgba_bad, under=cmap._rgba_under, over=cmap._rgba_over)
    if family == 'listed' or type(cmap) is ListedColormap:
        # Color-language parsing (named colors, hex strings, 'none', tuples)
        # is declaration preparation. Repetition/sentinels are native.
        parsed = np.asarray(to_rgba_array(cmap.colors), dtype=np.float64)
        table = _native.ColorTable.listed(cmap.N, parsed, sentinels)
    elif family == 'segmented' or type(cmap) is LinearSegmentedColormap:
        channels = []
        for name in ('red', 'green', 'blue', 'alpha'):
            data = cmap._segmentdata.get(name, ((0., 1., 1.), (1., 1., 1.)))
            callback = callable(data)
            if callback:
                # User channel functions remain an explicit callback boundary;
                # the gamma-adjusted positions and clipping are native.
                positions = _native.ColorTable.positions(cmap.N, 1. if name == 'alpha' else cmap._gamma)
                data = data(positions)
            declared = np.asarray(data)
            precision = {np.dtype('float16'): 'f16', np.dtype('float32'): 'f32'}.get(declared.dtype, 'f64')
            channels.append(dict(samples=callback, values=np.asarray(declared, dtype=np.float64), precision=precision))
        table = _native.ColorTable.segmented(cmap.N, cmap._gamma, channels, sentinels)
    else:
        cmap._ensure_inited()
        return cmap._lut
    # Build completely before publishing the compatibility array and init flag.
    cmap._lut = table.query_rgba()
    cmap._isinit = True
    return cmap._lut
