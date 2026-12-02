"""Raw Quiver declarations with resident native batch geometry."""
import numpy as np
from time import perf_counter_ns
from matplotlib.quiver import Quiver
from matplotlib.transforms import Affine2D
from ..errors import UnsupportedProfileError
from ..scalar_colors import update_scalarmappable

_EMPTY = np.empty(0, dtype=np.float64)


def profile(artist):
    if type(artist) is not Quiver:
        raise UnsupportedProfileError("GX vector field requires exact Quiver")
    if (artist.get_hatch() or artist.get_path_effects() or artist.get_agg_filter()
            or artist.get_rasterized() or artist.get_sketch_params()):
        raise UnsupportedProfileError("GX Quiver excludes hatch/effects/filter/rasterization/sketch")
    if artist.get_snap() is True:
        raise UnsupportedProfileError("GX Quiver excludes forced snap")
    if len(artist.get_transforms()):
        raise UnsupportedProfileError("GX Quiver excludes additional per-path transforms")
    if not artist.get_offset_transform().is_affine:
        raise UnsupportedProfileError("GX Quiver requires affine offsets")
    # Array-valued antialias/linestyle validation occurs at the native style boundary.


class _QuiverAdapter:
    def __init__(self, artist, lines, fills):
        self.artist, self.lines, self.fills = artist, lines, fills
        self.native = None
        self.closed = False
        self._source_key = self._geometry_key = self._appearance_key = None
        self._sources = self._appearance_sources = ()
        self._items = []
        self.solve_ns = self.geometry_ns = 0

    def _source(self):
        a = self.artist
        return (a.XY, a.U, a.V, a.Umask, a.get_offsets(), a.angles,
                np.ma.getmask(a.angles) if not isinstance(a.angles, str) else False)

    def _key(self):
        a = self.artist
        return (a.scale, a.scale_units, a.units, a.width, a.pivot,
                a.headwidth, a.headlength, a.headaxislength, a.minshaft, a.minlength,
                a.figure.dpi, tuple(a.axes.bbox.bounds), tuple(a.axes.viewLim.bounds),
                tuple(a.axes.dataLim.extents),
                a.get_offset_transform().get_matrix().tobytes(),
                tuple((axis.get_scale(), getattr(axis._scale, 'base', None),
                       getattr(axis.get_transform(), '_clip', True))
                      for axis in (a.axes.xaxis, a.axes.yaxis)))

    def _declaration(self, source):
        xy, u, v, mask, offsets, angles, angle_mask = source
        explicit = not isinstance(angles, str)
        return dict(xy=np.asarray(xy, dtype=np.float64),
                    u=np.asarray(u, dtype=np.float64), v=np.asarray(v, dtype=np.float64),
                    mask=mask, offsets=np.asarray(offsets, dtype=np.float64),
                    angle_mode='degrees' if explicit else angles,
                    angles=np.asarray(np.ma.getdata(angles), dtype=np.float64) if explicit else _EMPTY,
                    angle_mask=angle_mask)

    def _params(self):
        a = self.artist
        x0, y0, x1, y1 = map(float, a.axes.bbox.extents)
        matrix = a.get_offset_transform().get_matrix()
        axes = (a.axes.xaxis, a.axes.yaxis)
        return dict(scale=a.scale, width=a.width, units=a.units, scale_units=a.scale_units,
                    pivot=a.pivot, head=(a.headwidth, a.headlength, a.headaxislength,
                                        a.minshaft, a.minlength),
                    limits=(tuple(a.axes.viewLim.intervalx), tuple(a.axes.viewLim.intervaly)),
                    display=((x0, x1), (y0, y1)), axes_size=(x1-x0, y1-y0),
                    bases=tuple(getattr(axis._scale, 'base', None) for axis in axes),
                    log_clip=tuple(getattr(axis.get_transform(), '_clip', True) for axis in axes),
                    offset_transform=(matrix[0, 0], matrix[1, 0], matrix[0, 1],
                                      matrix[1, 1], matrix[0, 2], matrix[1, 2]),
                    data_extent_max=max(abs(float(v)) for v in a.axes.dataLim.extents),
                    dpi=a.figure.dpi)

    def sync(self):
        if self.closed:
            raise RuntimeError("GX Quiver adapter closed")
        a = self.artist
        profile(a)
        self.solve_ns = self.geometry_ns = 0
        source = self._source()
        source_key = tuple(map(id, source))
        geometry_key = self._key()
        update_scalarmappable(a)
        appearance_source = (a.get_facecolors(), a.get_edgecolors(), a.get_linewidths(),
                             a.get_antialiaseds(), a.get_linestyles())
        appearance_key = tuple(map(id, appearance_source))
        source_changed = source_key != self._source_key
        geometry_changed = source_changed or geometry_key != self._geometry_key
        appearance_changed = appearance_key != self._appearance_key
        if geometry_changed or appearance_changed:
            started = perf_counter_ns()
            payload = self._declaration(source) if source_changed else None
            params = self._params() if geometry_changed else None
            appearance = None
            if appearance_changed:
                faces, edges, widths, antialiased, linestyles = appearance_source
                appearance = dict(faces=np.asarray(faces, dtype=np.float64),
                                  edges=np.asarray(edges, dtype=np.float64),
                                  widths=np.asarray(widths, dtype=np.float64),
                                  antialiased=antialiased, linestyles=linestyles)
            if self.native is None:
                self.native = self.fills.create_quiver(self.lines, payload, params, appearance)
            else:
                self.native.sync(self.fills, self.lines, source=payload,
                                 params=params, appearance=appearance)
            self._items = self.native.items()
            if geometry_changed:
                info = self.native.info()
                a.scale, a.width, a.span = info['scale'], info['width'], info['span']
                a._trans_scale = info['pixels_per_unit']
                a.set_transform(Affine2D(info['transform']))
                a._dpi_at_last_init = a.figure.dpi
                # Native sequence constructs compatibility Path objects only on query.
                a._paths = self.native.paths()
                a._gx_quiver_paths = a._paths
                self.solve_ns = perf_counter_ns() - started
            self._sources, self._source_key = source, source_key
            self._geometry_key = self._key()
            self._appearance_sources = appearance_source
            self._appearance_key = appearance_key
        return self._items

    def close(self):
        if self.closed:
            return
        if self.native is not None:
            self.native.close(self.fills, self.lines)
        self.native = None
        self._sources = self._appearance_sources = ()
        self._items = []
        self.closed = True
        self.artist = self.lines = self.fills = None
