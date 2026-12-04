"""Extract official Line3D data without invoking its 2D projection cache."""

from dataclasses import dataclass, field

import numpy as np
from matplotlib.colors import to_rgba
from mpl_toolkits.mplot3d.art3d import Line3D

from ..errors import UnsupportedProfileError


@dataclass(frozen=True, eq=False)
class LineSnapshot:
    """Owned XYZ plus style in points, ready for a native scene transaction.

    Retain a snapshot only after native commit succeeds. Geometry identity is
    stable across camera changes and restyles with unchanged source values.
    Source references prevent identity reuse and never provide native storage.
    """

    xyz: np.ndarray
    color: tuple
    width_points: float
    visible: bool
    cap: str
    join: str
    sources: tuple = field(repr=False)


def _coordinates(sources):
    arrays = []
    for source in sources:
        if np.ma.isMaskedArray(source) and np.any(np.ma.getmaskarray(source)):
            raise UnsupportedProfileError("PlotQ Line3D requires unmasked finite XYZ")
        raw = np.asarray(source)
        if raw.ndim != 1 or raw.dtype.kind not in "iuf":
            raise UnsupportedProfileError("PlotQ Line3D requires one-dimensional numeric XYZ")
        array = np.asarray(raw, dtype=np.float64)
        if not np.isfinite(array).all():
            raise UnsupportedProfileError("PlotQ Line3D requires finite XYZ")
        arrays.append(array)
    if len({len(array) for array in arrays}) != 1:
        raise UnsupportedProfileError("PlotQ Line3D requires equal-length XYZ")
    # column_stack owns a C-contiguous copy; caller mutation cannot race native
    # consumption of an already prepared transaction.
    xyz = np.column_stack(arrays)
    xyz.flags.writeable = False
    return xyz


def prepare_line(artist, previous=None):
    """Validate and stage one line without changing Artist or native state.

    Empty and singleton lines are valid: the scene owner omits their stroke.
    Hidden lines are omitted by the scene owner before calling this function.
    Public setters mark the Artist stale; direct array mutation without a
    setter follows Matplotlib's cache invalidation contract.
    """
    if type(artist) is not Line3D:
        raise UnsupportedProfileError("PlotQ requires official Line3D")
    if artist.get_linestyle() != "-" or artist.get_drawstyle() != "default":
        raise UnsupportedProfileError("PlotQ Line3D requires a solid default stroke")
    if artist.get_marker() not in (None, "None", "", " "):
        raise UnsupportedProfileError("PlotQ Line3D markers require ax.scatter")
    if artist.get_path_effects() or artist.get_sketch_params():
        raise UnsupportedProfileError("PlotQ Line3D excludes path effects and sketching")
    if not artist.get_antialiased() or not artist.get_clip_on():
        raise UnsupportedProfileError("PlotQ Line3D requires antialiasing and Axes clipping")
    if artist.get_clip_path() is not None or getattr(artist, "_axlim_clip", False):
        raise UnsupportedProfileError("PlotQ Line3D excludes custom and axlim clipping")
    if artist.get_transform() is not artist.axes.transData:
        raise UnsupportedProfileError("PlotQ Line3D requires the standard data transform")
    color = tuple(to_rgba(artist.get_color(), artist.get_alpha()))
    if not np.isfinite(color).all() or color[3] != 1:
        raise UnsupportedProfileError("PlotQ Line3D requires an opaque finite color")
    width = float(artist.get_linewidth())
    if not np.isfinite(width) or width < 0:
        raise UnsupportedProfileError("PlotQ Line3D requires finite nonnegative width")
    sources = tuple(artist.get_data_3d())
    unchanged = previous is not None and all(
        current is old for current, old in zip(sources, previous.sources)
    )
    if unchanged and not artist.stale:
        xyz = previous.xyz
    else:
        xyz = _coordinates(sources)
        if previous is not None and np.array_equal(xyz, previous.xyz):
            xyz = previous.xyz
    return LineSnapshot(
        xyz, color, width,
        bool(artist.get_visible() and not artist.get_animated() and width > 0),
        artist.get_solid_capstyle(), artist.get_solid_joinstyle(),
        sources,
    )
