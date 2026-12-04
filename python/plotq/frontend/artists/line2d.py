"""Synchronize the frozen Line2D profile without changing public methods.

The native store owns copied processed coordinates. Holding the previous Path
strongly makes identity comparison immune to Python address reuse. A changed
Path is an explicit O(N) data update; styles are constant-size metadata. Direct
in-place Path.vertices edits have no notification and are outside this profile.
"""
from matplotlib.colors import to_rgba
from matplotlib.lines import Line2D, AxLine

from plotq import _native


class _LineAdapter:
    """Private future Canvas hook; callers continue using standard Setters."""

    def __init__(self, artist: Line2D, session: _native.LineSession, *, canvas_markers=False):
        if type(artist) is not Line2D and not (canvas_markers and type(artist) is AxLine):
            raise TypeError("PlotQ line adapter requires an exact matplotlib.lines.Line2D")
        self._artist = artist
        self._session = session
        self._line_id = None
        self._revision = None
        self._path = None
        self._style = None
        self._closed = False
        self._canvas_markers = canvas_markers
        self._display_key = None
        self._display_path = None

    def _processed_path(self):
        path = self._artist.get_path()
        if type(self._artist) is AxLine:
            # AxLine's official transform may be singular for horizontal or
            # vertical lines. Transform its TWO endpoints, never invert it.
            transform = self._artist.get_transform()
            key = (path, transform.get_matrix().tobytes())
            if key != self._display_key:
                self._display_path = transform.transform_path(path)
                self._display_key = key
            return self._display_path
        if self._canvas_markers and not self._artist.get_transform().is_affine:
            return self._artist._get_transformed_path().get_transformed_path_and_affine()[0]
        return path

    def sync(self) -> int:
        """Commit changed processed data/style; cache only successful commits.

        No-op synchronization still checks owner liveness and revision, so an
        external remove/commit cannot silently revive or overwrite native data.
        """
        if self._closed:
            raise RuntimeError("PlotQ line adapter is closed")
        if self._session.stats()["closed"]:
            raise RuntimeError("PlotQ line session is closed")
        artist = self._artist
        if not self._canvas_markers and artist.get_drawstyle() != "default":
            raise ValueError("PlotQ standalone line adapter supports only default drawstyle")
        if not self._canvas_markers and artist.get_linestyle() not in ("-", "None"):
            raise ValueError("PlotQ standalone line adapter supports only solid or no-line linestyle")
        if not self._canvas_markers and artist.get_marker() not in (None, "None", "", " "):
            raise ValueError("PlotQ standalone line adapter requires separate marker dispatch")
        style = (
            to_rgba(artist.get_color(), artist.get_alpha()),
            artist.get_linewidth(),
            bool(artist.get_visible() and artist.get_linestyle() != "None"),
        )
        # Official recache may fail here (e.g. incompatible x/y lengths).
        # Neither native state nor successful-cache markers have changed yet.
        path = self._processed_path()
        changed_data = path is not self._path
        changed_style = style != self._style
        color, width, visible = style
        if self._line_id is None:
            line_id = self._session.create_line(
                path.vertices, color=color, width_points=width, visible=visible,
            )
            revision = 0
        else:
            line_id = self._line_id
            changes = {}
            if changed_data:
                changes["xy"] = path.vertices
            if changed_style:
                changes.update(color=color, width_points=width, visible=visible)
            info = self._session.update_line(line_id, self._revision, **changes)
            revision = info["revision"]
        self._line_id = line_id
        self._revision = revision
        self._path = path
        self._style = style
        return line_id

    def close(self) -> None:
        """Remove owned native data and release Artist/Path/session references.

        External session closure or prior removal is tolerated during teardown;
        synchronization after adapter closure always fails.
        """
        if self._closed:
            return
        try:
            if self._line_id is not None and not self._session.stats()["closed"]:
                self._session.remove_line(self._line_id)
        finally:
            self._closed = True
            self._artist = None
            self._path = None
            self._style = None
            self._session = None
            self._display_key = self._display_path = None
