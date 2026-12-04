"""Official Quiver geometry with retained native Path ownership."""
import numpy as np
from time import perf_counter_ns
from matplotlib.path import Path
from matplotlib.quiver import Quiver
from ..errors import UnsupportedProfileError
from .paths import _PathsAdapter


def _closed_arrow_path(points):
    # Official _h_arrows emits eight vertices for its short-vector dot: the
    # six-corner ring followed by a repeated first edge (angles 0..7*pi/3).
    # Remove only that redundant traversal, retaining the six original corners.
    # Trig closure differs by a few f64 ulps; the tolerance is numerical, far
    # below a physical pixel, and never applies to arbitrary user polygons.
    if len(points) == 8:
        tolerance = 16 * np.finfo(float).eps * max(1., float(np.abs(points).max()))
        if np.all(np.abs(points[-2:] - points[:2]) <= tolerance):
            closed = np.concatenate((points[:6], points[:1]))
            return Path(closed, closed=True)
    return Path(points)


def profile(artist):
    if type(artist) is not Quiver:
        raise UnsupportedProfileError("PlotQ vector field requires exact Quiver")
    if (artist.get_hatch() or artist.get_path_effects() or artist.get_agg_filter()
            or artist.get_rasterized() or artist.get_sketch_params()):
        raise UnsupportedProfileError("PlotQ Quiver excludes hatch/effects/filter/rasterization/sketch")
    if artist.get_snap() is True or not np.all(artist.get_antialiaseds()):
        raise UnsupportedProfileError("PlotQ Quiver requires antialiasing and no forced snap")
    if len(artist.get_transforms()):
        raise UnsupportedProfileError("PlotQ Quiver excludes additional per-path transforms")
    if not artist.get_offset_transform().is_affine:
        raise UnsupportedProfileError("PlotQ Quiver requires affine offsets")
    if any(dash[1] is not None for dash in artist.get_linestyles()):
        raise UnsupportedProfileError("PlotQ Quiver excludes dashed boundaries")


class _QuiverAdapter(_PathsAdapter):
    def __init__(self, artist, lines, fills):
        super().__init__(artist, lines, fills)
        self._geometry_key = None
        self._paths = ()
        self._sources = ()
        self.solve_ns = self.geometry_ns = 0

    def _key(self):
        a = self.artist
        return (id(a.U), id(a.V), id(a.Umask), id(a.get_offsets()),
            a.angles if isinstance(a.angles, str) else id(a.angles),
            a.scale, a.scale_units, a.units, a.width, a.pivot,
            a.headwidth, a.headlength, a.headaxislength, a.minshaft, a.minlength,
            a.figure.dpi, tuple(a.axes.bbox.bounds), tuple(a.axes.viewLim.bounds),
            a.axes.transData.get_matrix().tobytes(),
            a.get_offset_transform().get_matrix().tobytes())

    def sync(self):
        if self.closed:
            raise RuntimeError("PlotQ Quiver adapter closed")
        a = self.artist
        profile(a)
        self.solve_ns = self.geometry_ns = 0
        if self._key() != self._geometry_key:
            started = perf_counter_ns()
            # Match Quiver.draw, including autoscale, aspect, angles and Umask.
            a._init()
            vertices = a._make_verts(a.XY, a.U, a.V, a.angles)
            # Keep the official get_paths() result consistent with a draw.
            a.set_verts(vertices, closed=False)
            solved = perf_counter_ns()
            plain = np.asarray(np.ma.filled(vertices, np.nan), dtype=float)
            offsets = np.asarray(np.ma.filled(a.get_offsets(), np.nan), dtype=float)
            if len(offsets) != len(plain):
                raise UnsupportedProfileError("PlotQ Quiver requires one offset per vector")
            transformed = a.get_transform().transform(plain.reshape(-1, 2)).reshape(plain.shape)
            transformed += a.get_offset_transform().transform(offsets)[:, None, :]
            valid = np.isfinite(transformed).all(axis=(1, 2))
            self._paths = tuple(_closed_arrow_path(points) if visible else Path(np.empty((0, 2)))
                                for points, visible in zip(transformed, valid))
            # Strong references prevent recycled identities from hitting cache.
            self._sources = (a.U, a.V, a.Umask, a.get_offsets(), a.angles)
            self._geometry_key = self._key()
            self.solve_ns = solved - started
            self.geometry_ns = perf_counter_ns() - solved
        a.update_scalarmappable()
        return self._sync_geometry(self._paths, (1., 1.), a.get_facecolors(),
                                   a.get_edgecolors(), a.get_linewidths())

    def close(self):
        super().close()
        self._paths = self._sources = ()
        self._geometry_key = None
