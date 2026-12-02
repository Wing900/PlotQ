"""Declare line content and alignment; native TextService composes the boxes."""
from collections import namedtuple
from matplotlib.transforms import Bbox
from .errors import UnsupportedProfileError
from .numeric_math import VectorParse

TextLayoutProduct = namedtuple('TextLayoutProduct', 'bbox info text_box scientific')


def layout(artist, renderer):
    renderer.check_font(artist.get_fontproperties())
    lines = artist._get_wrapped_text().split('\n')
    prepared = [artist._preprocess_math(line) for line in lines]
    if any(math == 'TeX' for _, math in prepared):
        raise UnsupportedProfileError('GX text layout excludes TeX')
    family = artist.get_fontproperties().get_math_fontfamily()
    description = dict(lines=prepared, size=artist.get_fontsize(), family=family,
        quad_candidates=renderer.scientific_quad_chains[family],
        angle=artist.get_rotation(), ha=artist.get_horizontalalignment(),
        va=artist.get_verticalalignment(), malign=artist._get_multialignment(),
        mode=artist.get_rotation_mode(),
        spacing=None if artist._linespacing == 'normal' else float(artist._linespacing))
    try:
        bounds, positioned, corner, size, scientific = renderer.native.layout_text(description)
    except ValueError as error:
        raise UnsupportedProfileError(f"GX text and numeric scientific layout: {error}") from error
    info = [(line, (w, a, d), (x, y))
            for line, (w, a, d, x, y) in zip(lines, positioned)]
    products = [None if item is None else VectorParse(
        item[0], item[1], item[2],
        [(None, point_size, code, glyph, x, y)
         for code, glyph, point_size, x, y in item[3]], []) for item in scientific]
    return TextLayoutProduct(Bbox.from_bounds(*bounds), info, (tuple(corner), tuple(size)), products)
