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
from matplotlib_gx import _native
from ..array_validation import all_values


@dataclass(frozen=True, eq=False)
class CollectionSnapshot:
    xyz: np.ndarray
    color: tuple
    size: float = 0
    indices: np.ndarray | None = None


def _common(artist):
    if not artist.get_clip_on() or not all_values(artist.get_antialiaseds(), 'truth'):
        raise Unsupported('GX 3D collections require antialiasing and Axes clipping')
    if artist.get_transform() is not artist.axes.transData and type(artist.get_transform()) is not IdentityTransform:
        raise Unsupported('GX 3D collections exclude custom transforms')
    if (artist.get_path_effects() or artist.get_sketch_params() or artist.get_hatch()
            or artist.get_clip_path() is not None or getattr(artist, '_axlim_clip', False)):
        raise Unsupported('GX 3D collections exclude effects, hatching and custom/axlim clipping')
    if artist.get_array() is not None:
        raise Unsupported('GX 3D collections require explicit uniform color, without cmap')


def _color(colors, name):
    colors = np.asarray(colors)
    if colors.shape != (1, 4) or not all_values(colors, 'finite') or colors[0, 3] != 1:
        raise Unsupported(f'GX {name} requires one opaque color')
    return tuple(colors[0])


def prepare_scatter(artist, previous=None):
    _common(artist)
    if artist.get_offset_transform() is not artist.axes.transData:
        raise Unsupported('GX scatter3d requires the standard offset transform')
    if artist.get_depthshade():
        raise Unsupported('GX scatter3d requires depthshade=False')
    paths = artist.get_paths()
    marker = MarkerStyle('o')
    circle = marker.get_path().transformed(marker.get_transform())
    if (len(paths) != 1 or not np.array_equal(paths[0].vertices, circle.vertices)
            or not np.array_equal(paths[0].codes, circle.codes)):
        raise Unsupported('GX scatter3d requires circular markers')
    sizes = np.asarray(artist.get_sizes())
    if sizes.shape != (1,) or not all_values(sizes, 'positive'):
        raise Unsupported('GX scatter3d requires one positive size')
    color = _color(Collection.get_facecolor(artist), 'scatter3d')
    edges = Collection.get_edgecolor(artist)
    widths = artist.get_linewidths()
    # Same-color borders are represented exactly by enlarging the disk.
    if len(widths) != 1 or not all_values(widths, 'nonnegative'):
        raise Unsupported('GX scatter3d requires one finite nonnegative edge width')
    border = 0.
    if len(edges) and widths[0] > 0:
        if _color(edges, 'scatter3d edge') != color:
            raise Unsupported('GX scatter3d requires edgecolors="none" or the face color')
        border = float(widths[0])
    if previous is not None and not artist.stale:
        xyz = previous.xyz
    else:
        xyz = _coordinates(tuple(artist._offsets3d), None if previous is None else previous.xyz)
    return CollectionSnapshot(xyz, color, float(np.sqrt(sizes[0]) + border))


def prepare_surface(artist, previous=None):
    _common(artist)
    color = _color(artist._facecolor3d, 'surface (color=..., shade=False)')
    edges = artist._edgecolor3d
    if len(edges) and not all_values(np.asarray(edges)[:, 3], 'zero') and not all_values(artist.get_linewidths(), 'zero'):
        raise Unsupported('GX surface excludes polygon edge strokes')
    if getattr(artist, '_codes3d', None) is not None:
        raise Unsupported('GX surface excludes custom polygon codes')
    if previous is not None and not artist.stale:
        return CollectionSnapshot(previous.xyz, color, indices=previous.indices)
    faces = np.asarray(artist._faces, dtype=np.float64)
    if faces.ndim != 3 or faces.shape[2] != 3:
        raise Unsupported('GX surface requires official polygon faces')
    xyz, indices = _native.scene_surface_geometry(
        faces, np.asarray(artist._invalid_vertices),
        None if previous is None else previous.xyz,
        None if previous is None else previous.indices)
    return CollectionSnapshot(xyz, color, indices=indices)
