"""Public Text geometry from native composition and renderer measurements."""
from matplotlib import font_manager
from matplotlib.transforms import Bbox
from matplotlib.text import _get_text_metrics_with_cache
from .frontend.figure_authority import authority
from .frontend.font_declarations import configure_primary, identity


def get_layout(artist, renderer):
    figure = artist.get_figure(root=True)
    owner = authority(figure)
    lines = artist._get_wrapped_text().split('\n')
    prop = artist._fontproperties
    ascent = descent = gap = None
    if not artist.get_usetex():
        if hasattr(renderer, '_get_font_height_metrics'):
            ascent, descent, gap = renderer._get_font_height_metrics(prop)
        if ascent is None:
            configure_primary(owner)
            path = font_manager.fontManager._find_fonts_by_props(prop)[0]
            metrics = owner.session.declared_font_height(
                identity(path, owner.font_identities), prop.get_size_in_points(), figure.dpi)
            if metrics is not None:
                ascent, descent, gap = metrics
    fallback = None
    if ascent is None or descent is None:
        _, height, descent = _get_text_metrics_with_cache(
            renderer, 'lp', prop, ismath='TeX' if artist.get_usetex() else False, dpi=figure.dpi)
        fallback = (height, descent)
    measurements = []
    for line in lines:
        clean, math = artist._preprocess_math(line)
        measurements.append(_get_text_metrics_with_cache(renderer, clean, prop,
            ismath=math, dpi=figure.dpi) if clean else (0., 0., 0.))
    description = dict(measurements=measurements,
        font_height=(ascent, descent, gap) if fallback is None else None, font_fallback=fallback,
        angle=artist.get_rotation(), ha=artist.get_horizontalalignment(),
        va=artist.get_verticalalignment(), malign=artist._get_multialignment(),
        mode=artist.get_rotation_mode(),
        spacing=None if artist.get_usetex() or artist._linespacing == 'normal' else artist._linespacing)
    bounds, positions, corner, size = owner.session.compose_text(description)
    info = [(line, (w, a, d), (x, y)) for line, (w, a, d, x, y) in zip(lines, positions)]
    return Bbox.from_bounds(*bounds), info, (tuple(corner), tuple(size))
