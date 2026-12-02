"""Official simple linear Path ownership; loops are over paths, never vertices."""
import numpy as np
from matplotlib.path import Path
from matplotlib.patches import Polygon, PathPatch, StepPatch, Wedge, Ellipse, Circle, FancyArrow, FancyArrowPatch
from matplotlib.contour import QuadContourSet
from matplotlib.collections import PolyCollection, LineCollection, FillBetweenPolyCollection, PolyQuadMesh
from ... import _native
from .axesimage import ranges
from ..errors import UnsupportedProfileError
from ..scalar_colors import update_scalarmappable

PATCH_TYPES = (Polygon, PathPatch, StepPatch, Wedge, Ellipse, Circle, FancyArrow, FancyArrowPatch)
COLLECTION_TYPES = (PolyCollection, LineCollection, QuadContourSet, PolyQuadMesh)


def _fail(message):
    raise UnsupportedProfileError('GX linear paths: ' + message)


def _linear(path):
    codes = path.codes
    if codes is not None and len(codes):
        if codes[0] != Path.MOVETO or np.any(~np.isin(codes[1:], [Path.LINETO, Path.CLOSEPOLY])) or np.any(codes[1:-1] == Path.CLOSEPOLY):
            _fail('curves, compound subpaths and interior CLOSEPOLY unsupported')
    return codes is not None and len(codes) > 0 and codes[-1] == Path.CLOSEPOLY


def profile(artist, *, geometry=True):
    if type(artist) not in (*PATCH_TYPES, *COLLECTION_TYPES, FillBetweenPolyCollection):
        _fail('unsupported exact Artist type')
    if artist.get_hatch() or artist.get_path_effects() or artist.get_agg_filter() or artist.get_rasterized() or artist.get_sketch_params():
        _fail('hatch/effects/filter/rasterization/sketch unsupported')
    if artist.get_snap() is True:
        _fail('forced pixel snapping unsupported')
    if type(artist) in PATCH_TYPES:
        if type(artist) is FancyArrowPatch:
            # FancyArrowPatch.draw installs this before resolving display-unit
            # mutation_scale / shrink. The native backend consumes its Path.
            artist._dpi_cor = artist.figure.dpi / 72
        paths = (artist.get_path(),) if geometry else ()
        if not artist.get_antialiased(): _fail('antialiasing required')
        if artist.get_linestyle() not in ('solid','-','None','none','', ' '):
            _fail('dashed boundaries unsupported')
        if artist.get_joinstyle() != 'miter' and type(artist) is not FancyArrowPatch:
            _fail('patch boundary requires miter join')
    else:
        update_scalarmappable(artist)
        if not np.all(artist.get_antialiaseds()) and not (type(artist) is PolyQuadMesh or (type(artist) is QuadContourSet and artist.filled)):
            _fail('antialiasing required')
        if np.any(artist.get_offsets() != 0) or len(artist.get_transforms()):
            _fail('offsets/per-path transforms unsupported')
        if not artist.get_offset_transform().is_affine or not np.array_equal(artist.get_offset_transform().get_affine().get_matrix(),np.eye(3)):
            _fail('offset transform unsupported')
        if any(dash[1] is not None for dash in artist.get_linestyles()):
            _fail('dashed collections unsupported')
        paths = tuple(artist.get_paths()) if geometry else ()
    return paths


def _rgba(values):
    a = np.asarray(values, dtype=float)
    if a.shape != (4,) or not np.isfinite(a).all() or np.any((a < 0) | (a > 1)):
        _fail('requires finite RGBA channels in [0,1]')
    return tuple(map(float,a))


class _OwnedPath:
    def __init__(self, lines, fills):
        self.lines, self.fills = lines, fills
        self.line_id = self.fill_id = None
        self.line_revision = self.fill_revision = 0
        self.path = self.vertices = self.outline = None
        self.fill_path = self.line_path = None
        self.fill_color = self.line_style = None

    def sync(self, path, face, edge, width):
        if path is not self.path:
            closed = _linear(path)
            # CLOSEPOLY's final coordinate is a placeholder, not a vertex.
            self.vertices = path.vertices[:-1] if closed else path.vertices
            if closed and len(self.vertices) > 1:
                ring = self.vertices[np.r_[True,np.any(np.diff(self.vertices,axis=0) != 0,axis=1)]]
                if len(ring) > 1 and np.array_equal(ring[-1],ring[0]): ring=ring[:-1]
                # The reusable linear stroke treats endpoints as open. Place
                # its seam inside an edge so every official corner receives
                # an interior join; no coordinate transform or offset geometry.
                midpoint = ring[0] * .5 + ring[1] * .5 if len(ring) > 1 else ring[0]
                self.outline = np.concatenate((midpoint[None],ring[1:],ring[:1],midpoint[None]))
            else:
                self.outline = self.vertices
            self.path = path
        result = []
        if face is not None and face[3] > 0 and len(self.vertices):
            color = tuple(round(v * 255) for v in face)
            if self.fill_id is None:
                self.fill_id = self.fills.create_collection([self.vertices], color)
                self.fill_path, self.fill_color = path, color
            else:
                current = self.fills.info(self.fill_id)
                if current['revision'] != self.fill_revision:
                    raise ValueError('GX path fill revision conflict')
                if self.fill_path is not path:
                    current = self.fills.set_paths(self.fill_id,self.fill_revision,[self.vertices])
                    self.fill_revision, self.fill_path = current['revision'],path
                if self.fill_color != color:
                    current = self.fills.set_color(self.fill_id,self.fill_revision,color)
                    self.fill_revision,self.fill_color = current['revision'],color
            result.append(('fill',self.fill_id))
        if edge[3] > 0 and width > 0 and len(self.outline):
            style = (edge,float(width))
            if self.line_id is None:
                self.line_id = self.lines.create_line(self.outline,color=edge,width_points=width)
                self.line_path, self.line_style = path,style
            else:
                changes = {}
                if self.line_path is not path: changes['xy'] = self.outline
                if self.line_style != style: changes.update(color=edge,width_points=width)
                current = self.lines.update_line(self.line_id,self.line_revision,**changes)
                self.line_revision,self.line_path,self.line_style = current['revision'],path,style
            result.append(('line',self.line_id))
        return result

    def close(self):
        try:
            if self.line_id is not None and not self.lines.stats()['closed']:
                self.lines.remove_line(self.line_id)
        finally:
            if self.fill_id is not None and not self.fills.stats()['closed']:
                self.fills.remove_collection(self.fill_id)
            self.path = self.vertices = self.outline = None


class _CodedPath:
    """Official Path identity; all user control-point processing stays in Rust."""
    def __init__(self, lines, fills):
        self.lines, self.fills = lines, fills
        self.native = self.path = None

    def sync(self, path, face, edge, width, scale):
        color = tuple(round(v * 255) for v in face) if face is not None else (0, 0, 0, 0)
        if self.native is None:
            if not color[3] and not (edge[3] and width): return []
            self.native = _native.RenderPath(self.fills, self.lines, path.vertices, path.codes,
                                            scale, color, edge, width)
        else:
            changes = dict(vertices=path.vertices, codes=path.codes) if path is not self.path else {}
            self.native.sync(self.fills, self.lines, scale, color, edge, width, **changes)
        self.path = path
        info = self.native.info()
        result = [('fill', info['id'])] if info['fill_visible'] else []
        if info['line_id'] is not None: result.append(('line', info['line_id']))
        return result

    def close(self):
        if self.native is not None: self.native.close(self.fills, self.lines)
        self.native = self.path = None


class _PathsAdapter:
    def __init__(self, artist, lines, fills):
        self.artist,self.lines,self.fills = artist,lines,fills
        self.records = []
        self.closed = False

    def sync(self):
        if self.closed: raise RuntimeError('GX path adapter closed')
        paths = profile(self.artist)
        matrix = self.artist.get_transform().get_affine().get_matrix()
        scale = (float(matrix[0, 0]), float(matrix[1, 1]))
        is_patch = type(self.artist) in PATCH_TYPES
        if is_patch:
            faces = [_rgba(self.artist.get_facecolor())] if self.artist.get_fill() else []
            edges = [_rgba(self.artist.get_edgecolor())]
            widths = [self.artist.get_linewidth() if self.artist.get_linestyle() not in ('None','none','',' ') else 0.]
        else:
            faces = [] if type(self.artist) in (LineCollection,FillBetweenPolyCollection) else self.artist.get_facecolors()
            edges,widths = self.artist.get_edgecolors(),self.artist.get_linewidths()
        result = self._sync_geometry(paths, scale, faces, edges, widths,
            force_coded=type(self.artist) in (PathPatch, Wedge, Ellipse, Circle, QuadContourSet, FancyArrowPatch))
        return result

    def _sync_geometry(self, paths, scale, faces, edges, widths, *, force_coded=False):
        """Reusable resident ownership after an adapter resolves official geometry."""
        if not np.isfinite(widths).all() or np.any(np.asarray(widths) < 0): _fail('invalid widths')
        while len(self.records) < len(paths): self.records.append(None)
        result = []
        for index,path in enumerate(paths):
            face = _rgba(faces[index % len(faces)]) if len(faces) else None
            edge = _rgba(edges[index % len(edges)]) if len(edges) else (0.,0.,0.,0.)
            width = float(widths[index % len(widths)]) if len(widths) else 0.
            coded = force_coded or (path.codes is not None and np.any(~np.isin(path.codes[1:], [Path.LINETO, Path.CLOSEPOLY])))
            cls = _CodedPath if coded else _OwnedPath
            record = self.records[index]
            if record is None or type(record) is not cls:
                replacement = cls(self.lines, self.fills)
                items = replacement.sync(path, face, edge, width, scale) if coded else replacement.sync(path, face, edge, width)
                if record is not None: record.close()
                self.records[index] = replacement
            else:
                items = record.sync(path, face, edge, width, scale) if coded else record.sync(path, face, edge, width)
            result.extend(items)
        while len(self.records) > len(paths):
            record = self.records.pop()
            if record is not None: record.close()
        return result

    def close(self):
        if self.closed: return
        try:
            for record in self.records:
                if record is not None: record.close()
        finally:
            self.closed=True
            self.records.clear()
            self.artist=self.lines=self.fills=None
