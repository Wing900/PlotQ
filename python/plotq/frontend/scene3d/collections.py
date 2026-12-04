"""Version-pinned reads of official 3D collection state (Matplotlib 3.11.2).

There is no public XYZ/face getter. Read these fields only here; user updates
remain public set_offsets + set_3d_properties or remove + plot_surface.
"""
from dataclasses import dataclass
import numpy as np
from matplotlib.collections import Collection
from matplotlib.markers import MarkerStyle
from matplotlib.transforms import IdentityTransform
from ..errors import UnsupportedProfileError as Unsupported
from .lines import _coordinates


@dataclass(frozen=True, eq=False)
class CollectionSnapshot:
    xyz: np.ndarray
    color: tuple
    size: float = 0
    indices: np.ndarray | None = None


def _common(artist):
    if not artist.get_clip_on() or not np.all(artist.get_antialiaseds()):
        raise Unsupported('PlotQ 3D collections require antialiasing and Axes clipping')
    if artist.get_transform() is not artist.axes.transData and type(artist.get_transform()) is not IdentityTransform:
        raise Unsupported('PlotQ 3D collections exclude custom transforms')
    if (artist.get_path_effects() or artist.get_sketch_params() or artist.get_hatch()
            or artist.get_clip_path() is not None or getattr(artist, '_axlim_clip', False)):
        raise Unsupported('PlotQ 3D collections exclude effects, hatching and custom/axlim clipping')
    if artist.get_array() is not None:
        raise Unsupported('PlotQ 3D collections require explicit uniform color, without cmap')


def _color(colors, name):
    colors = np.asarray(colors)
    if colors.shape != (1, 4) or not np.isfinite(colors).all() or colors[0, 3] != 1:
        raise Unsupported(f'PlotQ {name} requires one opaque color')
    return tuple(colors[0])


def prepare_scatter(artist, previous=None):
    _common(artist)
    if artist.get_offset_transform() is not artist.axes.transData:
        raise Unsupported('PlotQ scatter3d requires the standard offset transform')
    if artist.get_depthshade():
        raise Unsupported('PlotQ scatter3d requires depthshade=False')
    paths = artist.get_paths()
    marker = MarkerStyle('o')
    circle = marker.get_path().transformed(marker.get_transform())
    if (len(paths) != 1 or not np.array_equal(paths[0].vertices, circle.vertices)
            or not np.array_equal(paths[0].codes, circle.codes)):
        raise Unsupported('PlotQ scatter3d requires circular markers')
    sizes = np.asarray(artist.get_sizes())
    if sizes.shape != (1,) or not np.isfinite(sizes).all() or sizes[0] <= 0:
        raise Unsupported('PlotQ scatter3d requires one positive size')
    color = _color(Collection.get_facecolor(artist), 'scatter3d')
    edges = Collection.get_edgecolor(artist)
    widths = artist.get_linewidths()
    # Same-color borders are represented exactly by enlarging the disk.
    if len(widths) != 1 or not np.isfinite(widths).all() or widths[0] < 0:
        raise Unsupported('PlotQ scatter3d requires one finite nonnegative edge width')
    border = 0.
    if len(edges) and widths[0] > 0:
        if _color(edges, 'scatter3d edge') != color:
            raise Unsupported('PlotQ scatter3d requires edgecolors="none" or the face color')
        border = float(widths[0])
    if previous is not None and not artist.stale:
        xyz = previous.xyz
    else:
        xyz = _coordinates(tuple(artist._offsets3d))
        if previous is not None and np.array_equal(xyz, previous.xyz):
            xyz = previous.xyz
    return CollectionSnapshot(xyz, color, float(np.sqrt(sizes[0]) + border))


def prepare_surface(artist, previous=None):
    _common(artist)
    color = _color(artist._facecolor3d, 'surface (color=..., shade=False)')
    edges = artist._edgecolor3d
    if len(edges) and np.any(np.asarray(edges)[:, 3]) and np.any(artist.get_linewidths()):
        raise Unsupported('PlotQ surface excludes polygon edge strokes')
    if getattr(artist, '_codes3d', None) is not None:
        raise Unsupported('PlotQ surface excludes custom polygon codes')
    if previous is not None and not artist.stale:
        return CollectionSnapshot(previous.xyz, color, indices=previous.indices)
    faces = np.asarray(artist._faces, dtype=np.float64)
    if faces.ndim != 3 or faces.shape[2] != 3:
        raise Unsupported('PlotQ surface requires official polygon faces')
    n, k, _ = faces.shape
    invalid = np.broadcast_to(artist._invalid_vertices, (n, k))
    valid = ~invalid
    if not np.isfinite(faces[valid]).all():
        raise Unsupported('PlotQ surface requires finite vertices')
    # Official plot_surface already selected row/column strides. Triangulate
    # those exact perimeters; never sample the source grid a second time.
    counts = valid.sum(axis=1)
    if np.any(counts < 3) or np.any(valid != (np.arange(k) < counts[:, None])):
        raise Unsupported('PlotQ surface requires contiguous polygon perimeters')
    xyz = np.array(faces.reshape(-1, 3), copy=True)
    xyz[invalid.reshape(-1)] = 0  # ragged padding is not referenced by indices
    if n * k > np.iinfo(np.uint32).max:
        raise Unsupported('PlotQ surface exceeds index capacity')
    starts = np.arange(n, dtype=np.uint32)[:, None] * k
    steps = np.arange(1, max(1, k-1), dtype=np.uint32)[None, :]
    a, b = np.broadcast_arrays(starts, starts + steps)
    triangles = np.stack([a, b, b+1], axis=-1)
    indices = np.ascontiguousarray(triangles[steps + 1 < counts[:, None]].reshape(-1), dtype=np.uint32)
    xyz.flags.writeable = indices.flags.writeable = False
    if previous is not None and np.array_equal(xyz, previous.xyz) and np.array_equal(indices, previous.indices):
        xyz, indices = previous.xyz, previous.indices
    return CollectionSnapshot(xyz, color, indices=indices)
