"""Bivariate metadata and user callback dispatch over typed CPU color kernels."""
import numpy as np
from . import _native
from .frontend.numeric_diagnostics import publish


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
    if cmap.shape in ('circle', 'circleignore'):
        from .facade_color_circle import clip as circle_clip
        return circle_clip(cmap, values)
    _native.ColorTable.bivariate_clip(values[0], values[1], cmap.shape, (cmap.N, cmap.M))


def call(cmap, values, alpha=None, bytes=False):
    if len(values) != 2:
        raise ValueError(f'For a `BivarColormap` the data must have a first dimension 2, not {len(values)}')
    if not cmap._isinit:
        cmap._init()
    first = np.ma.array(values[0], copy=True)
    second = np.ma.array(values[1], copy=True)
    cmap._clip((first, second))
    if not first.dtype.isnative:
        first = first.byteswap().view(first.dtype.newbyteorder())
    if not second.dtype.isnative:
        second = second.byteswap().view(second.dtype.newbyteorder())
    for coordinate, dimension in ((first, 'N'), (second, 'M')):
        if coordinate.dtype.kind == 'f':
            axis = _native.ColorTable.bivariate_axis(coordinate)
            policy = np.geterr()
            separate = coordinate.ndim == 0 or (coordinate.ndim == 1 and coordinate.size <= np.getbufsize())
            publish([axis.prepare(getattr(cmap, dimension), separate)])
            publish([axis.scale()], policy=policy)
            publish([axis.upper(getattr(cmap, dimension))])
    indices = _native.ColorTable.bivariate_indices(first, second, (cmap.N, cmap.M))
    owner = indices.take(cmap._lut)
    publish([owner.assign(cmap._rgba_outside, False)])
    publish([owner.assign(cmap._rgba_bad, True)])
    if bytes:
        publish([owner.multiply_bytes()])
        publish([owner.cast_bytes()])
    if alpha is not None:
        masked = np.ma.isMaskedArray(alpha)
        mask = np.ma.getmask(alpha) if masked else None
        alpha = np.asarray(alpha)
        opacity = _native.ColorTable.values(alpha)
        opacity.clip()
        if bytes:
            event = opacity.multiply_masked_bytes(mask) if masked else opacity.multiply_bytes()
            if not masked and alpha.ndim == 0:
                event = ('scalar multiply', *event[1:])
            publish([event])
        if alpha.shape not in [(), first.shape]:
            raise ValueError(f'alpha is array-like but its shape {alpha.shape} does not match that of X[0] {first.shape}')
        publish([owner.alpha(opacity)])
        owner.clear_bad(cmap._rgba_bad)
    rgba = owner.query()
    return rgba if np.iterable(values[0]) else tuple(rgba)
