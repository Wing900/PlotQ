"""Multivariate callbacks over the shared native typed color authority."""
import numpy as np
from . import _native


def multivar_call(cmap, values, alpha=None, bytes=False, clip=True):
    if len(values) != len(cmap):
        raise ValueError(f'For the selected colormap the data must have a first dimension {len(cmap)}, not {len(values)}')
    rgba, bad = cmap[0]._get_rgba_and_mask(values[0], bytes=False)
    owner = _native.ColorTable.composition(rgba, bad)
    for component, value in zip(cmap[1:], values[1:]):
        rgba, bad = component._get_rgba_and_mask(value, bytes=False)
        owner.accumulate(rgba, bad)
    result = owner.finish(cmap.combination_mode == 'sRGB_sub', cmap.get_bad, alpha, clip, bytes)
    return result if np.iterable(values[0]) else tuple(result)
