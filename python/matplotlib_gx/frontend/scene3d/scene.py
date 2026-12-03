"""Atomic scene staging, camera extraction and fixed-corner teaching axes."""
import numpy as np
from matplotlib.colors import to_rgba
from mpl_toolkits.mplot3d import Axes3D
from mpl_toolkits.mplot3d.art3d import Line3D, Path3DCollection, Poly3DCollection
from ..errors import UnsupportedProfileError as Unsupported
from .lines import prepare_line
from .collections import prepare_scatter, prepare_surface


def is_3d(figure):
    return any(isinstance(ax, Axes3D) for ax in figure.axes)


def validate_figure(figure):
    if not figure.patch.get_visible() or not figure.patch.get_fill():
        raise Unsupported('GX 3D requires a visible filled Figure background')
    if len(figure.axes) != 1 or type(figure.axes[0]) is not Axes3D:
        raise Unsupported('GX 3D requires one official Axes3D per Figure')
    if figure.get_layout_engine() is not None:
        raise Unsupported('GX 3D excludes automatic layout engines')
    if any(a.get_visible() for a in [*figure.texts, *figure.images, *figure.artists, *figure.legends, *figure.patches, *figure.subfigs]):
        raise Unsupported('GX 3D Figure supports Axes3D only')
    return validate_axes(figure.axes[0])


def validate_axes(ax):
    if type(ax) is not Axes3D:
        raise Unsupported("GX 3D requires standard Axes3D")
    if any(getattr(ax, f'get_{axis}scale')() != 'linear' for axis in 'xyz'):
        raise Unsupported('GX 3D requires linear XYZ axes')
    if ax._vertical_axis != 2:
        raise Unsupported('GX 3D requires vertical_axis="z"')
    if ax._focal_length not in (1., np.inf):
        raise Unsupported('GX 3D requires default perspective focal length')
    if any(a.get_visible() and not a.get_animated() for a in [*ax.texts, *ax.images, *ax.patches, *ax.artists, *ax.child_axes]):
        raise Unsupported('GX 3D excludes custom Artists, text and nested axes')
    if ax.get_legend() is not None or any(t.get_text() for t in [ax.title, ax._left_title, ax._right_title]):
        raise Unsupported('GX 3D currently supports axis labels only')
    return ax


class Scene:
    def __init__(self):
        self.snapshots = {}
        self.next_id = 1
        self.ids = {}
        # Input receipt precedes GPU acceptance. Until commit, a later draw may
        # undo a received change and must redeclare the complete desired input.
        self.unaccepted_geometry = False

    def prepare(self, figure, renderer):
        return self.prepare_axes(validate_figure(figure), renderer)

    def prepare_axes(self, ax, renderer):
        """Adapt one official Axes3D after Figure-owned aspect/layout."""
        validate_axes(ax)
        figure = ax.figure
        ax._unstale_viewLim()
        locator = ax.get_axes_locator()
        ax.apply_aspect(locator(ax, renderer) if locator else None)
        limits = tuple(tuple(getattr(ax, f'get_{axis}lim')()) for axis in 'xyz')
        camera = dict(limits=limits, normalized_box_aspect=tuple(ax.get_box_aspect()),
                      elev=ax.elev, azim=ax.azim, roll=ax.roll, distance=ax._dist,
                      projection='ortho' if ax._focal_length == float('inf') else 'persp')
        snapshots, identities, active, changes = {}, {}, [], []
        for artist in sorted([*ax.lines, *ax.collections], key=lambda a: a.get_zorder()):
            if not ax.get_visible() or not artist.get_visible() or artist.get_animated():
                continue
            previous = self.snapshots.get(artist)
            if type(artist) is Line3D:
                snap = prepare_line(artist, previous)
                if not snap.visible or len(snap.xyz) < 2:
                    continue
                kind, style = 'line', (snap.color, snap.width_points, snap.cap, snap.join, figure.dpi)
                payload = dict(width=renderer.points_to_pixels(snap.width_points), cap=snap.cap, join=snap.join)
            elif type(artist) is Path3DCollection:
                snap = prepare_scatter(artist, previous)
                kind, style = 'scatter', (snap.color, snap.size, figure.dpi)
                payload = dict(diameter=renderer.points_to_pixels(snap.size))
                if not len(snap.xyz):
                    continue
            elif type(artist) is Poly3DCollection:
                snap = prepare_surface(artist, previous)
                kind, style = 'mesh', (snap.color,)
                payload = dict(indices=snap.indices)
                if not len(snap.indices):
                    continue
            else:
                raise Unsupported(f'GX 3D excludes {type(artist).__name__}')
            old = self.ids.get(artist)
            if old is None:
                identity = self.next_id
                self.next_id += 1
            else:
                identity = old[0]
            if self.unaccepted_geometry or previous is None or snap.xyz is not previous.xyz or old[1] != style:
                geometry = None if (not self.unaccepted_geometry and kind == 'line'
                                    and previous is not None and snap.xyz is previous.xyz) else snap.xyz
                changes.append(dict(id=identity, kind=kind, xyz=geometry, color=snap.color, **payload))
            snapshots[artist], identities[artist] = snap, (identity, style)
            active.append(identity)
        labels = []
        enabled = ax.get_visible() and ax._axis3don
        # Demand validation uses existing bbox metadata only. Fully off-target
        # labels were never consumed by this profile; native owns their geometry.
        on_target = (ax.bbox.x1 > 0 and ax.bbox.x0 < renderer.width
                     and ax.bbox.y1 > 0 and ax.bbox.y0 < renderer.height)
        if enabled and on_target:
            for index, axis in enumerate([ax.xaxis, ax.yaxis, ax.zaxis]):
                label = axis.label
                if label.get_visible() and label.get_text():
                    renderer.check_font(label.get_fontproperties())
                    if label.get_usetex() or label.get_path_effects() or '$' in label.get_text():
                        raise Unsupported('GX 3D labels require plain text')
                    labels.append(dict(axis=index, text=label.get_text(), size=label.get_fontsize(),
                                       color=to_rgba(label.get_color(), label.get_alpha())))
        description = dict(camera=camera,
                           viewport_input=dict(axes=tuple(ax.bbox.extents), projected=tuple(ax._viewLim.extents)),
                           axes_decorations=dict(enabled=enabled, labels=labels),
                           active=active, changes=changes)
        # Keep the journal set across failures in this view or any later view.
        # It contains no source copies and stable/camera-only frames leave it idle.
        self.unaccepted_geometry |= bool(changes) or active != [row[0] for row in self.ids.values()]
        return description, (snapshots, identities, ax)

    def commit(self, pending, query):
        self.snapshots, self.ids, ax = pending
        self.unaccepted_geometry = False
        # Boundary conversion of native query arrays; no matrix solve occurs here.
        ax.M = np.asarray(query['matrix'], dtype=np.float64)
        ax.invM = np.asarray(query['inverse_matrix'], dtype=np.float64)
        ax._view_u, ax._view_v, ax._view_w = np.asarray(query['view_basis'], dtype=np.float64)

    def close(self):
        self.snapshots.clear()
        self.ids.clear()
        self.unaccepted_geometry = False
