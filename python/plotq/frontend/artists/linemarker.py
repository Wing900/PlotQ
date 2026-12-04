"""Line2D markers use original official vertices, independently of drawstyle."""
import numbers
import numpy as np
from matplotlib.colors import to_rgba
from matplotlib.lines import _mark_every_path
from matplotlib.path import Path
from matplotlib.transforms import TransformedPath
from .pathcollection import _CollectionAdapter, _CANONICAL
from ..errors import UnsupportedProfileError


def profile(line, dpi):
    code = line.get_marker()
    if code in (None, 'None', '', ' '):
        return None
    if code not in ('o', 's', '^', '_', '|') or line.get_fillstyle() not in ('full', 'none'):
        raise UnsupportedProfileError('PlotQ line markers require o/s/^/_/| and full/none fillstyle')
    marker = line._marker
    path = marker.get_path().transformed(marker.get_transform())
    reference = _CANONICAL[code]
    if not np.array_equal(path.vertices,reference.vertices) or not np.array_equal(path.codes,reference.codes):
        raise UnsupportedProfileError('PlotQ line markers exclude custom MarkerStyle transforms')
    size, width = line.get_markersize(), line.get_markeredgewidth()
    if not np.isfinite([size, width, dpi]).all() or min(size, width) < 0 or dpi <= 0:
        raise UnsupportedProfileError('PlotQ line markers require finite nonnegative size/width')
    def color(value):
        return tuple(round(v * 255) for v in to_rgba(value, line.get_alpha()))
    return (code, float(size ** 2), float(dpi)), (
        (0,0,0,0) if code in ('_', '|') else color(line.get_markerfacecolor()),
        color(line.get_markeredgecolor()), float(width))


class _LineMarkerAdapter(_CollectionAdapter):
    def __init__(self, artist, session):
        super().__init__(artist, session)
        self._xy = self._selection_key = self._selected = None
        self._transform_source = self._marker_transform = self._points_transform = None

    def _input(self, dpi):
        geometry, style = profile(self._artist, dpi)
        xy = self._artist.get_xydata()
        transform = self._artist.get_transform()
        if not transform.is_affine:
            if xy is not self._transform_source or transform is not self._marker_transform:
                self._points_transform = TransformedPath(Path(xy), transform)
                self._transform_source, self._marker_transform = xy, transform
            points, transform = self._points_transform.get_transformed_points_and_affine()
            xy = points.vertices
        every = self._artist.get_markevery()
        # Array/list sampling keys remain vectorized; float spacing follows
        # official display-distance sampling and must respond to view changes.
        if every is None or isinstance(every, slice):
            key = (repr(every),)
        else:
            selection = np.asarray(every)
            key = (type(every),selection.shape,selection.dtype.str,selection.tobytes())
        if isinstance(every, numbers.Real) and not isinstance(every, numbers.Integral) or (
                isinstance(every, tuple) and any(isinstance(v, numbers.Real) and not isinstance(v, numbers.Integral) for v in every)):
            key += (transform.get_affine().get_matrix().tobytes(),
                    self._artist.axes.bbox.bounds)
        if xy is not self._xy or key != self._selection_key:
            selected = xy if every is None or len(xy) == 0 else _mark_every_path(
                every, Path(xy), transform, self._artist.axes).vertices
            finite = np.isfinite(selected).all(axis=1)
            self._selected = selected if finite.all() else selected[finite]
            self._xy, self._selection_key = xy, key
        return geometry, style, self._selected

    def close(self):
        try:
            super().close()
        finally:
            self._xy = self._selected = self._selection_key = None
            self._transform_source = self._marker_transform = self._points_transform = None
