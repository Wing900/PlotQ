"""Retain official FillBetweenPolyCollection paths; Rust owns triangulation."""
import numpy as np
from matplotlib.collections import FillBetweenPolyCollection
from matplotlib.path import Path
from matplotlib.transforms import IdentityTransform
from ..errors import UnsupportedProfileError
from .axesimage import ranges


def profile(artist):
    if type(artist) is not FillBetweenPolyCollection:
        raise UnsupportedProfileError('PlotQ fill requires exact FillBetweenPolyCollection')
    if artist.get_hatch() or artist.get_path_effects() or artist.get_agg_filter() or artist.get_rasterized() or artist.get_sketch_params():
        raise UnsupportedProfileError('PlotQ fill excludes hatch/effects/filter/rasterization/sketch')
    if artist.get_snap() is True:
        raise UnsupportedProfileError('PlotQ fill excludes forced pixel snapping')
    if artist.get_array() is not None:
        raise UnsupportedProfileError('PlotQ fill excludes scalar-mapped colors')
    alpha = artist.get_alpha()
    if alpha is not None and not np.isscalar(alpha):
        raise UnsupportedProfileError('PlotQ fill requires scalar alpha')
    faces = artist.get_facecolors()
    if len(faces) > 1 or not np.isfinite(faces).all() or np.any((faces < 0) | (faces > 1)):
        raise UnsupportedProfileError('PlotQ fill requires empty or one uniform finite facecolor')
    if any(dash[1] is not None for dash in artist.get_linestyles()):
        raise UnsupportedProfileError('PlotQ fill profile excludes dashed polygon edges')
    if not np.all(artist.get_antialiaseds()):
        raise UnsupportedProfileError('PlotQ fill requires antialiasing enabled')
    offsets = artist.get_offsets()
    if np.any(offsets != 0) or not isinstance(artist.get_offset_transform(), IdentityTransform) or len(artist.get_transforms()):
        raise UnsupportedProfileError('PlotQ fill excludes offsets and per-path transforms')
    paths = tuple(artist.get_paths())
    for path in paths:
        if path.codes is not None and (path.codes[0] != Path.MOVETO or
                np.any(~np.isin(path.codes[1:], [Path.LINETO, Path.CLOSEPOLY])) or
                np.any(path.codes[1:-1] == Path.CLOSEPOLY)):
            raise UnsupportedProfileError('PlotQ fill requires simple linear closed paths')
    return paths, tuple(np.rint(faces[0] * 255).astype(int)) if len(faces) else (0,0,0,0)


class _FillAdapter:
    def __init__(self, artist, session):
        self._artist, self._session = artist, session
        self._paths = self._color = self._id = None
        self._revision = 0
        self._closed = False

    def sync(self):
        if self._closed:
            raise RuntimeError('PlotQ fill adapter closed')
        paths, color = profile(self._artist)
        changed = self._paths is None or len(paths) != len(self._paths) or any(a is not b for a,b in zip(paths,self._paths))
        if changed:
            # Per-Path descriptors only: no Python traversal of user vertices.
            vertices = [path.vertices for path in paths]
        if self._id is None:
            self._id = self._session.create_collection(vertices, color, allow_collapsed=True)
            self._paths, self._color = paths, color
        else:
            current = self._session.info(self._id)
            if current['revision'] != self._revision:
                raise ValueError('PlotQ fill revision conflict')
            if changed:
                current = self._session.set_paths(self._id,self._revision,vertices,allow_collapsed=True)
                self._revision, self._paths = current['revision'], paths
            if color != self._color:
                current = self._session.set_color(self._id,self._revision,color)
                self._revision, self._color = current['revision'], color
        return self._id

    def close(self):
        if self._closed:
            return
        try:
            if self._id is not None and not self._session.stats()['closed']:
                self._session.remove_collection(self._id)
        finally:
            self._closed = True
            self._artist = self._session = self._paths = None
