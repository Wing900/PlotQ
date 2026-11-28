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

    def check_font(self, prop):
        if (font_manager.findfont(prop) != self.font_file
                or prop.get_style() != "normal"
                or prop.get_weight() not in ("normal", "regular", 400)):
            raise UnsupportedProfileError("GX initial text profile requires DejaVu Sans Regular")

    def get_text_width_height_descent(self, s, prop, ismath):
        if ismath:
            raise UnsupportedProfileError("GX initial text profile does not support math/TeX")
        self.check_font(prop)
        return self.native.measure_text(s, prop.get_size_in_points())

    def points_to_pixels(self, points):
        return points * self.dpi / 72.0

    def get_canvas_width_height(self):
        return self.width, self.height

    def flipy(self):
        return False
