"""FancyArrowPatch's official per-component fill flags and display geometry."""
import numpy as np
from .paths import _PathsAdapter, profile


class _ArrowAdapter(_PathsAdapter):
    def __init__(self, artist, lines, fills):
        super().__init__(artist, lines, fills)
        self._key = None
        self._paths = self._fillable = ()

    def sync(self):
        if self.closed:
            raise RuntimeError("PlotQ arrow adapter closed")
        a = self.artist
        profile(a, geometry=False)
        key = (a.figure.dpi, a.get_transform().get_matrix().tobytes())
        if a.stale or key != self._key or a.patchA is not None or a.patchB is not None:
            # get_path() combines unfilled shafts and filled heads and loses
            # their fill flags. Match FancyArrowPatch.draw's component API.
            paths, fillable = a._get_path_in_displaycoord()
            if not np.iterable(fillable):
                paths, fillable = [paths], [fillable]
            self._paths, self._fillable = tuple(paths), tuple(fillable)
            self._key = key
        faces = [a.get_facecolor() if fill and a.get_fill() else (0., 0., 0., 0.)
                 for fill in self._fillable]
        width = a.get_linewidth() if a.get_linestyle() not in ('None', 'none', '', ' ') else 0.
        return self._sync_geometry(self._paths, (1., 1.), faces, [a.get_edgecolor()],
                                   [width], force_coded=True)

    def close(self):
        super().close()
        self._key = None
        self._paths = self._fillable = ()
