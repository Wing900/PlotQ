"""Standard wrapping callbacks; candidate selection and geometry live in Rust."""
from matplotlib import cbook
from matplotlib.text import _get_text_metrics_with_cache
from . import _native
from .frontend.figure_authority import authority


def get_wrapped_text(artist):
    if not artist.get_wrap() or artist.get_usetex():
        return artist.get_text()
    width = artist._get_wrap_line_width()
    return authority(artist.get_figure(root=True)).session.wrap_text(
        artist.get_text(), width, artist._get_rendered_text_width)


def get_wrap_line_width(artist):
    position = artist.get_transform().transform(artist.get_position())
    box = artist.get_figure().get_window_extent()
    alignment = artist.get_horizontalalignment()
    artist.set_rotation_mode('anchor')
    angle = artist.get_rotation()
    left = artist._get_dist_to_box(angle, *position, box)
    opposite = _native.text_wrap_geometry(dict(operation='opposite', angle=angle))
    right = artist._get_dist_to_box(opposite, *position, box)
    return _native.text_wrap_geometry(dict(operation='width', left=left, right=right,
                                           alignment=alignment))


def get_dist_to_box(artist, rotation, x0, y0, figure_box):
    return _native.text_wrap_geometry(dict(operation='distance', angle=rotation,
        position=(x0, y0), bounds=figure_box.extents))


def get_rendered_text_width(artist, text):
    width, _, _ = _get_text_metrics_with_cache(artist._renderer, text,
        artist.get_fontproperties(), cbook.is_math_text(text), artist.get_figure(root=True).dpi)
    return int(_native.text_wrap_geometry(dict(operation='ceil', width=width)))
