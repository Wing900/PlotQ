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
        """Use immutable vertical metrics from the shared native font resource."""
        self.check_font(prop)
        return self.native.font_height_metrics(prop.get_size_in_points())

    def layout_text(self, artist):
        from .text_layout import layout
        return layout(artist, self)

    def numeric_math(self, s, prop):
        from .numeric_math import layout
        return layout(s, prop, self.native, self.scientific_quad_chains, self.scientific_fonts)

    def points_to_pixels(self, points):
        return points * self.dpi / 72.0

    def get_canvas_width_height(self):
        return self.width, self.height

    def flipy(self):
        return False
