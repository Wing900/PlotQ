"""Official PathCollection colors and retained native uniform/vector markers."""
import numpy as np
from matplotlib.collections import PathCollection
from matplotlib.markers import MarkerStyle
from ..errors import UnsupportedProfileError
from ..scalar_colors import mapping_owner, update_scalarmappable

_CANONICAL = {}
for _code in ('o', 's', '^', '_', '|'):
    _marker = MarkerStyle(_code)
    _CANONICAL[_code] = _marker.get_path().transformed(_marker.get_transform())


def _fail(message):
    raise UnsupportedProfileError('GX scatter profile: ' + message)


def profile(artist, dpi, *, vector=False):
    """Constant-size style/path validation; never traverses user offsets."""
    if type(artist) is not PathCollection:
        _fail('requires exact PathCollection')
    if not vector and artist.get_array() is not None:
        _fail('scalar-mapped colors require vector scatter synchronization')
    if artist.get_hatch() or artist.get_path_effects() or artist.get_sketch_params():
        _fail('hatches, effects and sketch are unsupported')
    if artist.get_agg_filter() is not None or artist.get_rasterized():
        _fail('filters and rasterization requests are unsupported')
    if artist.get_capstyle() is not None or artist.get_joinstyle() is not None:
        _fail('custom edge cap/join styles are unsupported')
    paths = artist.get_paths()
    if len(paths) != 1:
        _fail('requires one canonical o/s/^/_/| marker path')
    path = paths[0]
    shape = next((code for code, ref in _CANONICAL.items()
                  if np.array_equal(path.vertices, ref.vertices) and
                  np.array_equal(path.codes, ref.codes)), None)
    if shape is None:
        _fail('only canonical o/s/^/_/| markers are supported')
    if not artist.get_transform().is_affine or not np.array_equal(
            artist.get_transform().get_affine().get_matrix(), np.eye(3)):
        _fail('custom marker transforms are unsupported')
    sizes = artist.get_sizes()
    if (not vector and len(sizes) != 1) or not np.isfinite(sizes).all() or np.any(np.asarray(sizes) < 0):
        _fail('requires finite nonnegative sizes')
    widths = artist.get_linewidths()
    if (not vector and len(widths) != 1) or not np.isfinite(widths).all() or np.any(np.asarray(widths) < 0):
        _fail('requires finite nonnegative edge widths')
    dashes = artist.get_linestyles()
    if (not vector and len(dashes) != 1) or any(dash[1] is not None for dash in dashes):
        _fail('dashed edges are unsupported')
    aa = artist.get_antialiaseds()
    if len(aa) != 1 or not aa[0]:
        _fail('requires uniform antialiased markers')

    def color(values):
        if len(values) == 0:
            return (0, 0, 0, 0)
        if values.ndim != 2 or values.shape[1] != 4 or (not vector and len(values) != 1):
            _fail('requires finite RGBA colors')
        if not (vector and mapping_owner(artist) is not None):
            if not np.all(np.isfinite(values)) or np.any((values < 0) | (values > 1)):
                _fail('requires finite RGBA colors')
        return tuple(int(round(float(v) * 255)) for v in values[0])

    return (shape, float(sizes[0]) if len(sizes) else 0., float(dpi)), (
        color(artist.get_facecolors()), color(artist.get_edgecolors()), float(widths[0]) if len(widths) else 0.)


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

    def _input(self, dpi):
        geometry, style = profile(self._artist, dpi)
        return geometry, style, self._artist.get_offsets()

    def sync(self, dpi):
        if self._closed or self._session.stats()['closed']:
            raise RuntimeError('GX collection adapter/session closed')
        geometry, style, offsets = self._input(dpi)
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


class _ScatterAdapter(_CollectionAdapter):
    """Official ScalarMappable colors, optional native per-point attributes."""
    def __init__(self, artist, session):
        super().__init__(artist, session)
        self._vector = False
        self._sources = None
        self._source_offsets = None
        self._selected = self._selection = None

    def sync(self, dpi):
        if self._closed or self._session.stats()['closed']:
            raise RuntimeError('GX scatter adapter/session closed')
        if self._artist.stale or self._collection_id is None:
            update_scalarmappable(self._artist)
        geometry, style = profile(self._artist, dpi, vector=True)
        offsets = self._artist.get_offsets()
        values = (self._artist.get_sizes(), self._artist.get_facecolors(),
                  self._artist.get_edgecolors(), self._artist.get_linewidths())
        masked = np.ma.isMaskedArray(offsets) and np.any(np.ma.getmaskarray(offsets))
        self._vector = self._vector or any(len(v) > 1 for v in values) or masked or not np.isfinite(offsets).all() or self._artist.get_array() is not None
        if not self._vector:
            native_id = super().sync(dpi)
            self._source_offsets = offsets
            self._selected = np.asarray(np.ma.getdata(offsets),dtype=np.float64)
            self._selection = None
            self._sources = values
            return native_id
        changed = offsets is not self._source_offsets
        count = len(offsets)
        for value in values:
            if len(value) not in (0,1,count):
                _fail('attribute length must be 0,1 or number of offsets')
        if count and not len(values[0]): _fail('nonempty offsets require sizes')
        if changed:
            raw = np.asarray(np.ma.getdata(offsets),dtype=np.float64)
            keep = np.isfinite(raw).all(axis=1)
            if np.ma.isMaskedArray(offsets): keep &= ~np.ma.getmaskarray(offsets).any(axis=1)
            self._selected = raw if keep.all() else raw[keep]
            self._selection = keep
        style_changed = self._sources is None or any(a is not b for a,b in zip(values,self._sources))
        payload = None
        if changed or style_changed or self._collection_id is None:
            arrays = tuple(np.asarray(v,dtype=np.float64) for v in values)
            payload = tuple(v[self._selection] if self._selection is not None and len(v) == count and count > 1 else v for v in arrays)
        if self._collection_id is None:
            self._collection_id = self._session.create_collection(
                self._selected,geometry=geometry,face=style[0],edge=style[1],linewidth=style[2],point_styles=payload)
            self._revision=0
        else:
            current=self._session.info(self._collection_id)
            if current['revision'] != self._revision: raise ValueError('GX collection revision conflict')
            if changed or style_changed:
                current=self._session.set_point_styles(self._collection_id,self._revision,payload,
                                                       xy=self._selected if changed else None)
                self._revision=current['revision']
                self._source_offsets,self._sources=offsets,values
            if geometry != self._geometry:
                current=self._session.set_geometry(self._collection_id,self._revision,*geometry)
                self._revision=current['revision']
        self._source_offsets,self._sources,self._geometry=offsets,values,geometry
        return self._collection_id

    def close(self):
        try: super().close()
        finally: self._sources=self._source_offsets=self._selected=self._selection=None
