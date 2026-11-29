"""Official PathCollection semantics for the scalar circle/square profile."""
import numpy as np
from matplotlib.collections import PathCollection
from matplotlib.markers import MarkerStyle
from ..errors import UnsupportedProfileError

_CANONICAL = {}
for _code in ('o', 's'):
    _marker = MarkerStyle(_code)
    _CANONICAL[_code] = _marker.get_path().transformed(_marker.get_transform())


def _fail(message):
    raise UnsupportedProfileError('GX scatter profile: ' + message)


def profile(artist, dpi):
    """Constant-size style/path validation; never traverses user offsets."""
    if type(artist) is not PathCollection:
        _fail('requires exact PathCollection')
    if artist.get_array() is not None:
        _fail('scalar-mapped colors are unsupported')
    if artist.get_hatch() or artist.get_path_effects() or artist.get_sketch_params():
        _fail('hatches, effects and sketch are unsupported')
    if artist.get_agg_filter() is not None or artist.get_rasterized():
        _fail('filters and rasterization requests are unsupported')
    if artist.get_capstyle() is not None or artist.get_joinstyle() is not None:
        _fail('custom edge cap/join styles are unsupported')
    paths = artist.get_paths()
    if len(paths) != 1:
        _fail('requires one canonical circle or square path')
    path = paths[0]
    shape = next((code for code, ref in _CANONICAL.items()
                  if np.array_equal(path.vertices, ref.vertices) and
                  np.array_equal(path.codes, ref.codes)), None)
    if shape is None:
        _fail('only canonical circle and square markers are supported')
    if not artist.get_transform().is_affine or not np.array_equal(
            artist.get_transform().get_affine().get_matrix(), np.eye(3)):
        _fail('custom marker transforms are unsupported')
    sizes = artist.get_sizes()
    if len(sizes) != 1 or not np.isfinite(sizes[0]) or sizes[0] < 0:
        _fail('requires one finite nonnegative scalar size')
    widths = artist.get_linewidths()
    if len(widths) != 1 or not np.isfinite(widths[0]) or widths[0] < 0:
        _fail('requires one finite nonnegative edge width')
    dashes = artist.get_linestyles()
    if len(dashes) != 1 or dashes[0][1] is not None:
        _fail('dashed edges are unsupported')
    aa = artist.get_antialiaseds()
    if len(aa) != 1 or not aa[0]:
        _fail('requires uniform antialiased markers')

    def color(values):
        if len(values) == 0:
            return (0, 0, 0, 0)
        if values.shape != (1, 4) or not np.all(np.isfinite(values)) or np.any((values < 0) | (values > 1)):
            _fail('requires a uniform finite RGBA color')
        return tuple(int(round(float(v) * 255)) for v in values[0])

    return (shape, float(sizes[0]), float(dpi)), (
        color(artist.get_facecolors()), color(artist.get_edgecolors()), float(widths[0]))


def ranges(artist, width, height):
    transform = artist.get_offset_transform()
    if not transform.is_affine:
        _fail('offset transform must be affine')
    matrix = transform.get_affine().get_matrix()
    if not np.all(np.isfinite(matrix)) or matrix[0, 1] != 0 or matrix[1, 0] != 0 or matrix[0, 0] == 0 or matrix[1, 1] == 0:
        _fail('requires independent finite x/y affine offset scales')
    edges = transform.inverted().transform([[0, 0], [width, height]])
    return (float(edges[0, 0]), float(edges[1, 0]), float(edges[0, 1]), float(edges[1, 1]))


class _CollectionAdapter:
    def __init__(self, artist, session):
        self._artist = artist
        self._session = session
        self._collection_id = None
        self._revision = None
        self._offsets = None
        self._geometry = None
        self._style = None
        self._closed = False

    def sync(self, dpi):
        if self._closed or self._session.stats()['closed']:
            raise RuntimeError('GX collection adapter/session closed')
        geometry, style = profile(self._artist, dpi)
        offsets = self._artist.get_offsets()
        changed = offsets is not self._offsets
        points = None
        if changed:
            if np.ma.isMaskedArray(offsets) and np.any(np.ma.getmask(offsets)):
                _fail('masked offsets are unsupported')
            points = np.asarray(offsets, dtype=np.float64)
            if not np.all(np.isfinite(points)):
                _fail('nonfinite offsets are unsupported')
        if self._collection_id is None:
            self._collection_id = self._session.create_collection(
                points, geometry=geometry, face=style[0], edge=style[1], linewidth=style[2])
            self._revision = 0
            self._offsets, self._geometry, self._style = offsets, geometry, style
        else:
            current = self._session.info(self._collection_id)
            if current['revision'] != self._revision:
                raise ValueError('GX collection revision conflict')
            if changed:
                current = self._session.set_offsets(self._collection_id, self._revision, points)
                self._revision, self._offsets = current['revision'], offsets
            if geometry != self._geometry:
                current = self._session.set_geometry(self._collection_id, self._revision, *geometry)
                self._revision, self._geometry = current['revision'], geometry
            if style != self._style:
                current = self._session.set_style(self._collection_id, self._revision,
                                                 style[0], edge=style[1], linewidth=style[2])
                self._revision, self._style = current['revision'], style
        return self._collection_id

    def close(self):
        if self._closed:
            return
        try:
            if self._collection_id is not None and not self._session.stats()['closed']:
                self._session.remove_collection(self._collection_id)
        finally:
            self._closed = True
            self._artist = self._session = self._offsets = None
