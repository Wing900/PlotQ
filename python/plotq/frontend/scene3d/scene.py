"""Atomic scene staging, camera extraction and fixed-corner teaching axes."""
import numpy as np
from matplotlib.colors import to_rgba
from mpl_toolkits.mplot3d import Axes3D, proj3d
from mpl_toolkits.mplot3d.art3d import Line3D, Path3DCollection, Poly3DCollection
from ..errors import UnsupportedProfileError as Unsupported
from .lines import prepare_line
from .collections import prepare_scatter, prepare_surface


def is_3d(figure):
    return any(isinstance(ax, Axes3D) for ax in figure.axes)


def validate_figure(figure):
    if not figure.patch.get_visible() or not figure.patch.get_fill():
        raise Unsupported('PlotQ 3D requires a visible filled Figure background')
    if len(figure.axes) != 1 or type(figure.axes[0]) is not Axes3D:
        raise Unsupported('PlotQ 3D requires one official Axes3D per Figure')
    if figure.get_layout_engine() is not None:
        raise Unsupported('PlotQ 3D excludes automatic layout engines')
    if any(a.get_visible() for a in [*figure.texts, *figure.images, *figure.artists, *figure.legends, *figure.patches, *figure.subfigs]):
        raise Unsupported('PlotQ 3D Figure supports Axes3D only')
    return validate_axes(figure.axes[0])


def validate_axes(ax):
    if type(ax) is not Axes3D:
        raise Unsupported("PlotQ 3D requires standard Axes3D")
    if any(getattr(ax, f'get_{axis}scale')() != 'linear' for axis in 'xyz'):
        raise Unsupported('PlotQ 3D requires linear XYZ axes')
    if ax.roll != 0 or ax._vertical_axis != 2:
        raise Unsupported('PlotQ 3D requires roll=0 and vertical_axis="z"')
    if ax._focal_length not in (1., np.inf):
        raise Unsupported('PlotQ 3D requires default perspective focal length')
    if any(a.get_visible() and not a.get_animated() for a in [*ax.texts, *ax.images, *ax.patches, *ax.artists, *ax.child_axes]):
        raise Unsupported('PlotQ 3D excludes custom Artists, text and nested axes')
    if ax.get_legend() is not None or any(t.get_text() for t in [ax.title, ax._left_title, ax._right_title]):
        raise Unsupported('PlotQ 3D currently supports axis labels only')
    return ax


class Scene:
    def __init__(self):
        self.snapshots = {}
        self.axes_key = None
        self.next_id = 1
        self.ids = {}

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
        aspect = np.asarray(ax.get_box_aspect())
        zoom = float(np.linalg.norm(aspect) / (1.8294640721620434 * 25/24))
        if not np.isfinite(limits).all() or any(a == b for a,b in limits):
            raise Unsupported('PlotQ 3D requires finite nonzero axis spans')
        if not np.isfinite([ax.elev, ax.azim, ax._dist, zoom]).all() or zoom <= 0 or ax._dist <= 0:
            raise Unsupported('PlotQ 3D requires finite camera parameters')
        # Official transform includes Axes position and default projected limits.
        display = ax.transData.inverted().transform([[0,0], [renderer.width, renderer.height]])
        bounds = display.T.tolist()
        camera = dict(limits=limits, box_aspect=aspect.tolist(), zoom=zoom,
                      elev=ax.elev, azim=ax.azim, distance=ax._dist,
                      projection='ortho' if np.isinf(ax._focal_length) else 'persp')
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
                raise Unsupported(f'PlotQ 3D excludes {type(artist).__name__}')
            old = self.ids.get(artist)
            if old is None:
                identity = self.next_id
                self.next_id += 1
            else:
                identity = old[0]
            if previous is None or snap.xyz is not previous.xyz or old[1] != style:
                geometry = None if kind == 'line' and previous is not None and snap.xyz is previous.xyz else snap.xyz
                changes.append(dict(id=identity, kind=kind, xyz=geometry, color=snap.color, **payload))
            snapshots[artist], identities[artist] = snap, (identity, style)
            active.append(identity)
        axes_key = (limits, figure.dpi, ax.get_visible(), ax._axis3don)
        labels = []
        # C09 visibility contract: fixed-corner triad plus labeled endpoints.
        matrix = ax.get_proj()
        on_target = (ax.bbox.x1 > 0 and ax.bbox.x0 < renderer.width
                     and ax.bbox.y1 > 0 and ax.bbox.y0 < renderer.height)
        if ax.get_visible() and ax._axis3don:
            origin = np.array(limits)[:,0]
            endpoints = []
            segments = []
            for i, axis in enumerate([ax.xaxis, ax.yaxis, ax.zaxis]):
                end = origin.copy()
                end[i] = limits[i][1]
                endpoints.append(end)
                segments.extend([origin.copy(), end, [np.nan]*3])
                label = axis.label
                if on_target and label.get_visible() and label.get_text():
                    renderer.check_font(label.get_fontproperties())
                    if label.get_usetex() or label.get_path_effects() or '$' in label.get_text():
                        raise Unsupported('PlotQ 3D labels require plain text')
                    p = proj3d.proj_transform(*end, matrix)
                    x, y = ax.transData.transform(p[:2])
                    width, height, descent = renderer.get_text_width_height_descent(label.get_text(), label.get_fontproperties(), False)
                    x = float(np.clip(x + 6, 2, max(2, renderer.width-width-2)))
                    y = float(np.clip(y + 6, height + 2, max(height+2, renderer.height-height-2)))
                    labels.append(dict(text=label.get_text(), position=(x,y), size=label.get_fontsize(), color=to_rgba(label.get_color(), label.get_alpha())))
            active.insert(0, 0)
            if axes_key != self.axes_key:
                changes.insert(0, dict(id=0, kind='line', xyz=np.asarray(segments[:-1], dtype=np.float64), color=(.25,.25,.25,1.), width=renderer.points_to_pixels(.8), cap='butt', join='miter'))
        x0,y0,x1,y1 = ax.bbox.extents
        left, right = (int(np.clip(v, 0, renderer.width)) for v in (np.floor(x0), np.ceil(x1)))
        top, bottom = (int(np.clip(v, 0, renderer.height)) for v in (np.floor(renderer.height-y1), np.ceil(renderer.height-y0)))
        description = dict(camera=camera, bounds=bounds, clip=(left,top,right-left,bottom-top), active=active, changes=changes, labels=labels)
        return description, (snapshots, identities, axes_key, ax, matrix)

    def commit(self, pending):
        self.snapshots, self.ids, self.axes_key, ax, matrix = pending
        ax.M = matrix
        ax.invM = np.linalg.inv(matrix)

    def close(self):
        self.snapshots.clear()
        self.ids.clear()
        self.axes_key = None
