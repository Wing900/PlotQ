"""Bivariate metadata and user callback dispatch over typed CPU color kernels."""
import numpy as np
from . import _native


def image_initialize(cmap, lut, shape, origin, name):
    from matplotlib.colors import BivarColormap
    lut = np.array(lut, copy=True)
    if lut.ndim != 3 or lut.shape[2] not in (3, 4):
        raise ValueError('The lut must be an array of shape (n, m, 3) or (n, m, 4)',
                         ' or a PIL.image encoded as RGB or RGBA')
    cmap._lut = _native.ColorTable.bivariate_image(lut)
    BivarColormap.__init__(cmap, lut.shape[0], lut.shape[1], shape, origin, name=name)


def segmented_initialize(cmap):
    cmap._lut = _native.ColorTable.bivariate_segmented(cmap.patch, cmap.N)
    cmap._isinit = True


def clip(cmap, values):
    first_mask, second_mask = _native.ColorTable.bivariate_clip(values[0], values[1], cmap.shape, (cmap.N, cmap.M))
    if cmap.shape == 'circle':
        values[0].mask = first_mask
        values[1].mask = second_mask


def call(cmap, values, alpha=None, bytes=False):
    if len(values) != 2:
        raise ValueError(f'For a `BivarColormap` the data must have a first dimension 2, not {len(values)}')
    if not cmap._isinit:
        cmap._init()
    first = np.ma.array(values[0], copy=True)
    second = np.ma.array(values[1], copy=True)
    cmap._clip((first, second))
    owner = _native.ColorTable.bivariate_map(cmap._lut, (first, second), cmap._rgba_bad, cmap._rgba_outside)
    if bytes:
        owner.bytes()
    if alpha is not None:
        alpha = np.asarray(alpha)
        if alpha.shape not in [(), first.shape]:
            raise ValueError(f'alpha is array-like but its shape {alpha.shape} does not match that of X[0] {first.shape}')
        owner.opacity(alpha, bytes, cmap._rgba_bad)
    rgba = owner.query()
    return rgba if np.iterable(values[0]) else tuple(rgba)
