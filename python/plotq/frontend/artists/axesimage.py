"""Official AxesImage adapter; only small LUTs are mapped in Python."""
import math
import numpy as np
from matplotlib.image import AxesImage
from matplotlib.colors import Normalize, ListedColormap, LinearSegmentedColormap
from matplotlib.colorizer import Colorizer
from ..errors import UnsupportedProfileError


def profile(artist):
    if type(artist) is not AxesImage:
        raise UnsupportedProfileError('PlotQ image requires exact AxesImage')
    if artist.get_interpolation() != 'nearest':
        raise UnsupportedProfileError('PlotQ image profile requires interpolation="nearest"')
    if artist.get_path_effects() or artist.get_agg_filter() or artist.get_rasterized() or artist.get_sketch_params():
        raise UnsupportedProfileError('PlotQ image profile excludes effects/filters/rasterization/sketch')
    if type(artist.colorizer) is not Colorizer:
        raise UnsupportedProfileError('PlotQ image excludes custom Colorizer subclasses')
    if type(artist.norm) is not Normalize:
        raise UnsupportedProfileError('PlotQ scalar image requires exact Normalize')
    alpha = artist.get_alpha()
    if alpha is not None and (not np.isscalar(alpha) or not math.isfinite(float(alpha)) or not 0 <= alpha <= 1):
        raise UnsupportedProfileError('PlotQ image requires scalar finite alpha')
    extent = tuple(map(float, artist.get_extent()))
    if not all(map(math.isfinite, extent)) or extent[0] == extent[1] or extent[2] == extent[3]:
        raise UnsupportedProfileError('PlotQ image requires finite nondegenerate extent')
    data = artist.get_array()
    if data is None or data.ndim not in (2, 3) or any(n == 0 for n in data.shape):
        raise UnsupportedProfileError('PlotQ image requires nonempty scalar or RGB/RGBA matrix')
    if data.ndim == 3 and (data.shape[2] not in (3, 4) or data.dtype != np.uint8):
        raise UnsupportedProfileError('PlotQ RGB/RGBA image requires uint8 channels')
    if data.ndim == 2 and data.dtype.kind not in 'biuf':
        raise UnsupportedProfileError('PlotQ scalar image requires real numeric data')
    if data.ndim == 2:
        lo, hi = artist.norm.vmin, artist.norm.vmax
        if lo is None or hi is None or not all(math.isfinite(float(v)) for v in (lo, hi)) or lo > hi:
            raise UnsupportedProfileError('PlotQ scalar image requires finite ordered Normalize bounds')
        cmap = artist.get_cmap()
        if type(cmap) not in (ListedColormap, LinearSegmentedColormap):
            raise UnsupportedProfileError('PlotQ image requires a standard discrete colormap')
        if not 2 <= cmap.N <= 4096:
            raise UnsupportedProfileError('PlotQ image LUT requires 2..4096 bins')
        # The official colormap owns its exact bins and under/over/bad colors.
        lut = np.vstack((cmap(np.arange(cmap.N), bytes=True),
                         cmap(np.array([-1., 2., np.nan]), bytes=True)))
        norm = (float(lo), float(hi), bool(artist.norm.clip))
    else:
        norm = (0., 1., False)
        lut = np.full((5, 4), 255, dtype=np.uint8)
    config = dict(origin=artist.origin, norm=norm, lut=lut)
    key = (artist.origin, norm, lut.tobytes())
    return data, config, key, extent, 1. if alpha is None else float(alpha)


def ranges(artist, width, height):
    transform = artist.get_transform()
    if not transform.is_affine:
        raise UnsupportedProfileError('PlotQ image requires axis-aligned affine transform')
    m = transform.get_affine().get_matrix()
    if not np.isfinite(m).all() or m[0, 1] != 0 or m[1, 0] != 0 or m[0, 0] == 0 or m[1, 1] == 0:
        raise UnsupportedProfileError('PlotQ image requires independent finite x/y scales')
    edges = transform.inverted().transform([[0, 0], [width, height]])
    return (float(edges[0,0]), float(edges[1,0]), float(edges[0,1]), float(edges[1,1]))


class _ImageAdapter:
    def __init__(self, artist, session):
        self._artist, self._session = artist, session
        self._id = self._data = self._key = None
        self._revision = 0
        self._closed = False

    def sync(self):
        if self._closed:
            raise RuntimeError('PlotQ image adapter closed')
        data, config, key, extent, alpha = profile(self._artist)
        changed = data is not self._data
        if changed:
            plain = np.asarray(data)
            if plain.ndim == 2:
                with np.errstate(over='ignore', invalid='ignore'):
                    # Matplotlib owns the invalid-value mask. NaN is the native
                    # scalar image bad-color sentinel, independent of norm.clip.
                    plain = np.asarray(np.ma.filled(np.ma.asarray(data, dtype=np.float64), np.nan), dtype=np.float32)
                if np.isinf(plain).any():
                    raise UnsupportedProfileError('PlotQ scalar image requires finite f32-representable pixels')
            elif np.ma.isMaskedArray(data) and np.any(np.ma.getmaskarray(data)):
                raise UnsupportedProfileError('PlotQ RGB/RGBA image profile excludes masked channels')
        if self._id is None:
            self._id = self._session.create_image(plain, config)
            self._data, self._key = data, key
        else:
            current = self._session.info(self._id)
            if current['revision'] != self._revision:
                raise ValueError('PlotQ image revision conflict')
            if changed:
                current = self._session.set_data(self._id, self._revision, plain)
                self._revision, self._data = current['revision'], data
            if key != self._key:
                current = self._session.set_style(self._id, self._revision, config)
                self._revision, self._key = current['revision'], key
        return self._id, extent, alpha

    def close(self):
        if self._closed:
            return
        try:
            if self._id is not None and not self._session.stats()['closed']:
                self._session.remove_image(self._id)
        finally:
            self._closed = True
            self._artist = self._session = self._data = None
