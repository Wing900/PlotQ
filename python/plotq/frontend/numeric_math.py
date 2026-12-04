"""Bounded numeric scientific notation using official vector math layout."""
import os
import re
import matplotlib as mpl
from matplotlib.ft2font import LoadFlags
from matplotlib.mathtext import MathTextParser
from .errors import UnsupportedProfileError

_SCIENTIFIC = re.compile(r'\$\\mathdefault\{(?:[0-9.+−-]+)(?:\\times[0-9.]+)?(?:\^\{[0-9.+−-]+\})?\}\$')
_parser = MathTextParser('path')


def layout(text, prop, dpi, font_file):
    if not _SCIENTIFIC.fullmatch(text):
        raise UnsupportedProfileError('PlotQ math supports numeric scientific tick notation only; arbitrary MathText/TeX is unsupported')
    # Matplotlib 3.11.2 parse() imports backend_agg unconditionally to choose
    # raster hinting, even for vector output. Enter its unchanged cached vector
    # implementation directly with the documented vector NO_HINTING flag.
    result = _parser._parse_cached(text, dpi, prop.copy(),
                                   mpl.rcParams['text.antialiased'], LoadFlags.NO_HINTING)
    # The normal case is the same canonical font filename. Avoid filesystem
    # identity queries for every digit on every frame; resolve aliases only
    # when the names differ. No font or layout result is replaced here.
    if result.rects or any(glyph[0].fname != font_file and
                           not os.path.samefile(glyph[0].fname, font_file) for glyph in result.glyphs):
        raise UnsupportedProfileError('PlotQ numeric math requires the configured regular font and glyph-only layout')
    return result
