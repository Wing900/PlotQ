"""Rust text metrics behind Matplotlib's official layout implementation."""
from matplotlib.backend_bases import RendererBase
from matplotlib import font_manager
from .errors import UnsupportedProfileError


class MetricsRenderer(RendererBase):
    def __init__(self, native, width, height, dpi, font_file):
        super().__init__()
        self.native = native
        self.width, self.height, self.dpi = width, height, dpi
        self.font_file = font_file
        self._validated_fonts = set()
        self._font_height_units = None
        self._font_height_loaded = False

    def begin_frame(self):
        """Font-manager changes between draws must be observed on the next draw."""
        self._validated_fonts.clear()

    def check_font(self, prop):
        if prop in self._validated_fonts:
            return
        if (font_manager.findfont(prop) != self.font_file
                or prop.get_style() != "normal"
                or prop.get_weight() not in ("normal", "regular", 400)):
            raise UnsupportedProfileError("GX initial text profile requires DejaVu Sans Regular")
        # FontProperties is mutable; cache a detached value, never the caller's
        # object. The cache only lives for this synchronous frame.
        self._validated_fonts.add(prop.copy())

    def get_text_width_height_descent(self, s, prop, ismath):
        self.check_font(prop)
        if ismath:
            parsed = self.numeric_math(s, prop)
            return parsed.width, parsed.height, parsed.depth
        return self.native.measure_text(s, prop.get_size_in_points())

    def _get_font_height_metrics(self, prop):
        """Supply Matplotlib's font-height hook from the bound face's SFNT.

        Keep font-wide units once per renderer. Text._get_layout still owns
        line spacing, alignment and rotation, and point size/DPI scale on each
        call. Match its OS/2 -> hhea selection and missing-table fallback.
        """
        self.check_font(prop)
        if not self._font_height_loaded:
            font = font_manager.get_font(self.font_file)
            for table_name, gap, ascent, descent in (
                    ('OS/2', 'sTypoLineGap', 'sTypoAscender', 'sTypoDescender'),
                    ('hhea', 'lineGap', 'ascent', 'descent')):
                table = font.get_sfnt_table(table_name)
                if table is not None:
                    units = font.get_sfnt_table('head')['unitsPerEm']
                    self._font_height_units = (
                        table[ascent], -table[descent], table[gap], units)
                    break
            self._font_height_loaded = True
        if self._font_height_units is None:
            return None, None, None
        ascent, descent, gap, units = self._font_height_units
        scale = 1 / units * prop.get_size_in_points() * self.dpi / 72
        return ascent * scale, descent * scale, gap * scale

    def numeric_math(self, s, prop):
        from .numeric_math import layout
        return layout(s, prop, self.native, self.scientific_quad_chains)

    def points_to_pixels(self, points):
        return points * self.dpi / 72.0

    def get_canvas_width_height(self):
        return self.width, self.height

    def flipy(self):
        return False
