"""Official Artist semantics to typed Rust descriptors; no user-point loops."""
import math
import numpy as np
from matplotlib.colors import to_rgba
from matplotlib.lines import Line2D, AxLine
from matplotlib.collections import PathCollection, FillBetweenPolyCollection, PolyCollection, LineCollection, QuadMesh
from plotq import _native
from .artists.pathcollection import profile as collection_profile, ranges as collection_ranges, _ScatterAdapter
from matplotlib.text import Text, Annotation
from .artists.annotation import profile as annotation_profile, prepare as prepare_annotation
from matplotlib.axis import Axis
from matplotlib.spines import Spine
from matplotlib.colorbar import _ColorbarSpine
from matplotlib.patches import Rectangle, FancyArrowPatch
from .artists.arrow import _ArrowAdapter
from matplotlib.markers import MarkerStyle
from .errors import UnsupportedProfileError
from .artists.rectangle import describe_rectangle
from .artists.linemarker import profile as line_marker_profile, _LineMarkerAdapter
from .artists.paths import PATCH_TYPES, COLLECTION_TYPES, profile as paths_profile, ranges as paths_ranges, _PathsAdapter
from .artists.fillbetween import profile as fill_profile, ranges as fill_ranges, _FillAdapter
from matplotlib.image import AxesImage
from .artists.axesimage import profile as image_profile, ranges as image_ranges, _ImageAdapter
from .artists.quadmesh import profile as grid_profile, ranges as grid_ranges, _GridAdapter
from matplotlib.quiver import Quiver
from .artists.quiver import profile as quiver_profile, _QuiverAdapter
from .axis_layout import prepare_axis, log_layout_frame
from .scales import validate_axes, validate_line, line_affine


def _drawn(artist):
    """Match the nonanimated Artist selection of an ordinary Figure draw."""
    return artist.get_visible() and not artist.get_animated()


def _clip(artist):
    if not artist.get_clip_on():
        return None
    if artist.get_clip_path() is not None:
        raise UnsupportedProfileError("PlotQ initial profile supports rectangular clipping only")
    box = artist.get_clip_box()
    return None if box is None else tuple(map(float, box.extents))


def _color(artist, color):
    return tuple(to_rgba(color, artist.get_alpha()))


def _text(artist, renderer):
    if not _drawn(artist) or not artist.get_text():
        return []
    if type(artist) is Annotation and not prepare_annotation(artist, renderer):
        return []
    if artist.get_usetex() or artist.get_path_effects() or artist.get_bbox_patch() is not None:
        raise UnsupportedProfileError("PlotQ initial text profile excludes TeX, effects and text boxes")
    renderer.check_font(artist.get_fontproperties())
    if artist.get_rotation() % 360 not in (0, 90, 180, 270):
        raise UnsupportedProfileError("PlotQ initial text profile supports quarter turns")
    # Official layout determines multiline offsets, alignment and rotation.
    _, info, _ = artist._get_layout(renderer)
    position = artist.get_transform().transform(artist.get_unitless_position())
    result = []
    for line, _, (x, y) in info:
        clean, ismath = artist._preprocess_math(line)
        point = (float(position[0] + x), float(position[1] + y))
        if not all(math.isfinite(v) for v in point):
            continue
        if ismath:
            parsed = renderer.numeric_math(clean, artist.get_fontproperties())
            angle = math.radians(artist.get_rotation())
            cosine, sine = math.cos(angle), math.sin(angle)
            for _, size, codepoint, _, ox, oy in parsed.glyphs:
                result.append(dict(kind='text', text=chr(codepoint),
                    position=(point[0]+ox*cosine-oy*sine, point[1]+ox*sine+oy*cosine),
                    size=size, color=_color(artist, artist.get_color()), ha='left', va='baseline',
                    angle=artist.get_rotation(), clip=_clip(artist)))
            continue
        result.append(dict(kind="text", text=clean, position=point,
                           size=artist.get_fontsize(), color=_color(artist, artist.get_color()),
                           ha="left", va="baseline", angle=artist.get_rotation(), clip=_clip(artist)))
    return result


def _stroke(xy, artist, color, width, clip=None):
    return dict(kind="stroke", xy=np.asarray(xy, dtype=float).tolist(),
                color=_color(artist, color), width=float(width), clip=clip)


def _decoration_line(line, renderer):
    if not _drawn(line):
        return []
    result = []
    path = line.get_path()
    xy = line.get_transform().transform(path.vertices)
    if line.get_linestyle() not in ("None", " ", ""):
        if line.get_linestyle() != "-":
            raise UnsupportedProfileError("PlotQ initial grid profile requires solid lines")
        result.append(_stroke(xy, line, line.get_color(), line.get_linewidth(), _clip(line)))
    if line.get_marker() not in (None, "None", " ", ""):
        marker = MarkerStyle(line.get_marker())
        vertices = marker.get_transform().transform(marker.get_path().vertices)
        if len(vertices) != 2 or len(xy) != 1:
            raise UnsupportedProfileError("PlotQ decoration profile requires standard line ticks")
        vertices = vertices * renderer.points_to_pixels(line.get_markersize()) + xy[0]
        result.append(_stroke(vertices, line, line.get_markeredgecolor(), line.get_markeredgewidth(), _clip(line)))
    return result


def _axis(axis, renderer, ticks):
    result = []
    for tick in ticks:
        if not tick.get_visible():
            continue
        for line in (tick.gridline, tick.tick1line, tick.tick2line):
            result.extend(_decoration_line(line, renderer))
        for text in (tick.label1, tick.label2):
            result.extend(_text(text, renderer))
    result.extend(_text(axis.label, renderer))
    result.extend(_text(axis.get_offset_text(), renderer))
    return result


def validate_background(patch):
    """Validate the shared rectangle background profile for every view type."""
    if patch.get_hatch() or patch.get_path_effects() or patch.get_sketch_params():
        raise UnsupportedProfileError("PlotQ initial background profile excludes hatches and effects")
    if patch.get_linewidth() and patch.get_edgecolor()[3]:
        raise UnsupportedProfileError("PlotQ initial background profile excludes patch borders; use standard spines")

def validate_support(figure, axes=None):
    axes = tuple(figure.axes) if axes is None else tuple(axes)
    if figure.get_layout_engine() is not None:
        raise UnsupportedProfileError("PlotQ initial profile excludes automatic layout engines")
    if any(_drawn(a) for a in [*figure.images, *figure.artists, *figure.legends,
                               *figure.patches, *figure.subfigs]):
        raise UnsupportedProfileError("PlotQ initial Figure profile supports Axes and plain text")
    if not figure.patch.get_visible() or not figure.patch.get_fill():
        raise UnsupportedProfileError("PlotQ initial profile requires a visible filled Figure background")
    for patch in (figure.patch, *(ax.patch for ax in axes if _drawn(ax))):
        validate_background(patch)
    for text in [*figure.texts, *(t for ax in axes if _drawn(ax) for t in ax.texts)]:
        if _drawn(text):
            if type(text) is Annotation:
                annotation_profile(text)
            elif type(text) is not Text:
                raise UnsupportedProfileError("PlotQ text profile requires Text or supported Annotation")
    for ax in axes:
        if not _drawn(ax):
            continue
        if any(_drawn(child) for child in ax.child_axes):
            raise UnsupportedProfileError("PlotQ initial profile excludes nested child/inset Axes")
        validate_axes(ax)
        for collection in ax.collections:
            if _drawn(collection):
                if type(collection) is Quiver:
                    quiver_profile(collection)
                elif type(collection) is FillBetweenPolyCollection:
                    if not hasattr(_native, 'FillSession'):
                        raise UnsupportedProfileError('PlotQ fill_between requires a fill-enabled render wheel')
                    fill_profile(collection)
                    paths_profile(collection, geometry=False)
                    fill_ranges(collection, figure.bbox.width, figure.bbox.height)
                elif type(collection) is QuadMesh:
                    grid_profile(collection)
                    grid_ranges(collection, figure.bbox.width, figure.bbox.height)
                elif type(collection) in COLLECTION_TYPES:
                    paths_profile(collection, geometry=False)
                    paths_ranges(collection, figure.bbox.width, figure.bbox.height)
                else:
                    if not hasattr(_native, 'CollectionSession'):
                        raise UnsupportedProfileError('PlotQ scatter requires marker-enabled render')
                    collection_profile(collection, figure.dpi, vector=True)
                    collection_ranges(collection, figure.bbox.width, figure.bbox.height)
                _clip(collection)
        for patch in ax.patches:
            if _drawn(patch):
                if type(patch) in PATCH_TYPES:
                    paths_profile(patch, geometry=False)
                    if type(patch) is not FancyArrowPatch:
                        paths_ranges(patch, figure.bbox.width, figure.bbox.height)
                    _clip(patch)
                else:
                    describe_rectangle(patch, _clip(patch), figure.dpi)
        for image in ax.images:
            if _drawn(image):
                if not hasattr(_native, 'ImageSession'):
                    raise UnsupportedProfileError('PlotQ imshow requires an image-enabled render wheel')
                image_profile(image)
                image_ranges(image, figure.bbox.width, figure.bbox.height)
                _clip(image)
        if any(_drawn(a) for a in [*ax.artists,
                                   *ax.tables, *([] if ax.get_legend() is None else [ax.get_legend()])]):
            raise UnsupportedProfileError("PlotQ initial profile supports lines, axes and plain text only")
        for line in ax.lines:
            if not _drawn(line):
                continue
            if type(line) not in (Line2D, AxLine):
                raise UnsupportedProfileError("PlotQ line profile requires Line2D or AxLine")
            marker = line_marker_profile(line, figure.dpi)
            if type(line) is AxLine and marker is not None:
                raise UnsupportedProfileError("PlotQ AxLine profile excludes endpoint markers")
            if marker is not None and not hasattr(_native, 'CollectionSession'):
                raise UnsupportedProfileError('PlotQ line markers require marker-enabled render')
            if line.get_path_effects() or line.get_sketch_params() or line.get_gapcolor() is not None:
                raise UnsupportedProfileError("PlotQ initial line profile excludes effects/sketch/gapcolor")
            if line.get_solid_capstyle() != "projecting" or line.get_solid_joinstyle() != "round":
                # Standard defaults are carried explicitly by the native descriptor.
                if line.get_solid_capstyle() not in ("butt", "round", "projecting") or line.get_solid_joinstyle() not in ("miter", "round", "bevel"):
                    raise UnsupportedProfileError("unsupported cap/join")
            transform = line.get_transform()
            validate_line(line)
            _clip(line)



def describe_axes(ax, renderer, adapters, session):
    """Adapt one Axes; the Figure coordinator owns layout and retirement."""
    from .artists.line2d import _LineAdapter
    figure = ax.figure
    result = []
    ax._unstale_viewLim()
    # Match Axes.draw: Figure's initial aspect pass does not replace the
    # per-Axes locator pass after resolving stale shared view limits.
    locator = ax.get_axes_locator()
    ax.apply_aspect(locator(ax, renderer) if locator else None)
    axis_ticks = {}
    if ax.axison:
        with log_layout_frame(ax):
            for axis in (ax.xaxis, ax.yaxis):
                if axis.get_visible():
                    axis_ticks[axis] = prepare_axis(axis, renderer)
            ax._update_title_position(renderer)
    if ax.axison and ax.get_frame_on() and ax.patch.get_visible() and ax.patch.get_fill():
        if type(ax.patch) is not Rectangle:
            raise UnsupportedProfileError("PlotQ requires rectangular Axes background")
        result.append(dict(kind="rect", bounds=tuple(map(float, ax.bbox.extents)),
                           color=tuple(ax.patch.get_facecolor()), clip=None))
    children = [c for c in ax.get_children() if c is not ax.patch]
    for child in sorted(children, key=lambda a: a.get_zorder()):
        if not _drawn(child):
            continue
        if isinstance(child, Axis):
            if ax.axison:
                result.extend(_axis(child, renderer, axis_ticks[child]))
        elif isinstance(child, Spine):
            if ax.axison and ax.get_frame_on():
                if child.get_linestyle() not in ("solid", "-") or child.get_path_effects():
                    raise UnsupportedProfileError("PlotQ initial spines require solid strokes without effects")
                # Colorbar owns an explicit outline Path and intentionally
                # bypasses Spine's axis-dependent location adjustment.
                if type(child) is not _ColorbarSpine:
                    child._adjust_location()
                xy = child.get_transform().transform(child.get_path().vertices)
                result.append(_stroke(xy, child, child.get_edgecolor(), child.get_linewidth(), _clip(child)))
        elif isinstance(child, Text):
            result.extend(_text(child, renderer))
        elif type(child) is Rectangle:
            result.extend(describe_rectangle(child, _clip(child), figure.dpi))
        elif type(child) is Quiver:
            path_adapters = renderer.canvas._gx_path_adapters
            adapter = path_adapters.get(child)
            if adapter is None:
                adapter = path_adapters[child] = _QuiverAdapter(child, session, renderer.canvas._gx_fills)
            for kind, native_id in adapter.sync():
                item = dict(kind=kind, id=native_id, ranges=(0., renderer.width, 0., renderer.height), clip=_clip(child))
                if kind == 'line':
                    item.update(cap=child.get_capstyle() or 'butt', join=child.get_joinstyle() or 'round')
                result.append(item)
        elif type(child) is QuadMesh:
            path_adapters = renderer.canvas._gx_path_adapters
            adapter = path_adapters.get(child)
            if adapter is None:
                adapter = path_adapters[child] = _GridAdapter(child, renderer.canvas._gx_fills)
            view = grid_ranges(child, renderer.width, renderer.height)
            result.append(dict(kind='fill', id=adapter.sync(), ranges=view, clip=_clip(child)))
        elif type(child) in (*PATCH_TYPES, *COLLECTION_TYPES):
            path_adapters = renderer.canvas._gx_path_adapters
            adapter = path_adapters.get(child)
            if adapter is None:
                adapter_type = _ArrowAdapter if type(child) is FancyArrowPatch else _PathsAdapter
                adapter = path_adapters[child] = adapter_type(child, session, renderer.canvas._gx_fills)
            view = ((0., renderer.width, 0., renderer.height) if type(child) is FancyArrowPatch
                    else paths_ranges(child, renderer.width, renderer.height))
            for kind, native_id in adapter.sync():
                item = dict(kind=kind, id=native_id, ranges=view, clip=_clip(child))
                if kind == 'line':
                    item.update(cap=child.get_capstyle() or 'butt', join=child.get_joinstyle() or 'round')
                result.append(item)
        elif type(child) is AxesImage:
            image_adapters = renderer.canvas._gx_image_adapters
            adapter = image_adapters.get(child)
            if adapter is None:
                adapter = image_adapters[child] = _ImageAdapter(child, renderer.canvas._gx_images)
            image_id, extent, alpha = adapter.sync()
            result.append(dict(kind='image', id=image_id, extent=extent, alpha=alpha,
                               ranges=image_ranges(child, renderer.width, renderer.height), clip=_clip(child)))
        elif type(child) is FillBetweenPolyCollection:
            fill_adapters = renderer.canvas._gx_fill_adapters
            adapter = fill_adapters.get(child)
            if adapter is None:
                adapter = fill_adapters[child] = _FillAdapter(child,renderer.canvas._gx_fills)
            fill_id = adapter.sync()
            view = fill_ranges(child,renderer.width,renderer.height)
            result.append(dict(kind='fill',id=fill_id,ranges=view,clip=_clip(child)))
            path_adapters = renderer.canvas._gx_path_adapters
            border = path_adapters.get(child)
            if border is None:
                border = path_adapters[child] = _PathsAdapter(child, session, renderer.canvas._gx_fills)
            for kind, native_id in border.sync():
                result.append(dict(kind=kind,id=native_id,ranges=view,cap='butt',join='miter',clip=_clip(child)))
        elif type(child) is PathCollection:
            collection_adapters = renderer.canvas._gx_collection_adapters
            adapter = collection_adapters.get(child)
            if adapter is None:
                adapter = collection_adapters[child] = _ScatterAdapter(child, renderer.canvas._gx_collections)
            collection_id = adapter.sync(figure.dpi)
            result.append(dict(kind='marker', id=collection_id,
                               ranges=collection_ranges(child, renderer.width, renderer.height),
                               clip=_clip(child)))
        elif type(child) in (Line2D, AxLine):
            adapter = adapters.get(child)
            if adapter is None:
                adapter = adapters[child] = _LineAdapter(child, session, canvas_markers=True)
            line_id = adapter.sync()
            transform = line_affine(child) if type(child) is Line2D else None
            matrix = transform.get_affine().get_matrix() if transform is not None else np.eye(3)
            if matrix[0, 1] != 0 or matrix[1, 0] != 0 or matrix[0, 0] == 0 or matrix[1, 1] == 0:
                raise UnsupportedProfileError("PlotQ initial transforms require independent finite x/y affine scales")
            # Invert the official affine at the four viewport edges. No
            # user-point traversal or replacement autoscale/tick algorithm.
            edges = np.array([[0, 0], [renderer.width, renderer.height]], dtype=float)
            if transform is not None:
                edges = transform.inverted().transform(edges)
            dashed = child.is_dashed() and child.get_linewidth() > 0
            item = dict(kind="line", id=line_id,
                        ranges=(float(edges[0, 0]), float(edges[1, 0]), float(edges[0, 1]), float(edges[1, 1])),
                        cap=child.get_dash_capstyle() if dashed else child.get_solid_capstyle(),
                        join=child.get_dash_joinstyle() if dashed else child.get_solid_joinstyle(), clip=_clip(child))
            if dashed:
                # Official pattern already includes rcParams/linewidth scaling;
                # native LineDash applies width once, so pass its inverse.
                offset, pattern = child._dash_pattern
                width = child.get_linewidth()
                item['dash'] = (offset / width, tuple(v / width for v in pattern))
            result.append(item)
            marker_adapters = renderer.canvas._gx_line_marker_adapters
            if line_marker_profile(child, figure.dpi) is not None:
                marker_adapter = marker_adapters.get(child)
                if marker_adapter is None:
                    marker_adapter = marker_adapters[child] = _LineMarkerAdapter(child,renderer.canvas._gx_collections)
                marker_id = marker_adapter.sync(figure.dpi)
                result.append(dict(kind='marker',id=marker_id,
                                   ranges=result[-1]['ranges'],clip=_clip(child)))
        else:
            raise UnsupportedProfileError(f"PlotQ unsupported Axes artist: {type(child).__name__}")
    return result


def retire_adapters(figure, renderer, adapters):
    """Retire removed Artists once per Figure; visibility preserves ownership."""
    live = {line for ax in figure.axes for line in ax.lines if type(line) in (Line2D, AxLine)}
    for removed in set(adapters) - live:
        adapters.pop(removed).close()
    marker_adapters = renderer.canvas._gx_line_marker_adapters
    for removed in set(marker_adapters) - live:
        marker_adapters.pop(removed).close()
    path_adapters = renderer.canvas._gx_path_adapters
    live_paths = {c for ax in figure.axes for c in [*ax.patches,*ax.collections]
                  if type(c) in (*PATCH_TYPES,*COLLECTION_TYPES,FillBetweenPolyCollection,QuadMesh,Quiver)}
    for removed in set(path_adapters) - live_paths:
        path_adapters.pop(removed).close()
    collection_adapters = renderer.canvas._gx_collection_adapters
    live_collections = {c for ax in figure.axes for c in ax.collections if type(c) is PathCollection}
    for removed in set(collection_adapters) - live_collections:
        collection_adapters.pop(removed).close()
    image_adapters = renderer.canvas._gx_image_adapters
    live_images = {image for ax in figure.axes for image in ax.images if type(image) is AxesImage}
    for removed in set(image_adapters) - live_images:
        image_adapters.pop(removed).close()
    fill_adapters = renderer.canvas._gx_fill_adapters
    live_fills = {c for ax in figure.axes for c in ax.collections if type(c) is FillBetweenPolyCollection}
    for removed in set(fill_adapters) - live_fills:
        fill_adapters.pop(removed).close()


def authorities(renderer):
    """Borrow native session authorities once for the complete Figure."""
    description = {}
    if renderer.canvas._gx_fills is not None:
        description['fills'] = renderer.canvas._gx_fills
    if renderer.canvas._gx_images is not None:
        description['images'] = renderer.canvas._gx_images
    if renderer.canvas._gx_collections is not None:
        description['collections'] = renderer.canvas._gx_collections
    return description


def describe(figure, renderer, adapters, session):
    """Compatibility description; shares the per-Axes adapters."""
    result = []
    if figure.patch.get_visible():
        result.append(dict(kind="rect", bounds=tuple(map(float, figure.bbox.extents)),
                           color=tuple(figure.patch.get_facecolor()), clip=None))
    for artist in figure._get_draw_artists(renderer):
        if not _drawn(artist):
            continue
        if isinstance(artist, Text):
            result.extend(_text(artist, renderer))
        elif artist in figure.axes:
            result.extend(describe_axes(artist, renderer, adapters, session))
    retire_adapters(figure, renderer, adapters)
    return dict(items=result, **authorities(renderer))
