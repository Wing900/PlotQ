"""Axis-aligned Rectangle faces and bounded centered miter borders via native Rect."""
import math
import numpy as np
from matplotlib.patches import Rectangle
from ..errors import UnsupportedProfileError


def describe_rectangle(artist, clip, dpi):
    def fail(message):
        raise UnsupportedProfileError('PlotQ rectangle profile: ' + message)
    if type(artist) is not Rectangle:
        fail('requires exact Rectangle')
    if artist.get_angle() != 0:
        fail('rotation is unsupported')
    if artist.get_hatch() or artist.get_path_effects() or artist.get_sketch_params():
        fail('hatches, effects and sketch are unsupported')
    if artist.get_agg_filter() is not None or artist.get_rasterized():
        fail('filters and rasterization requests are unsupported')
    if artist.get_linestyle() not in ('solid', '-'):
        fail('requires solid borders')
    width = artist.get_linewidth()
    if not math.isfinite(width) or width < 0 or not math.isfinite(dpi) or dpi <= 0:
        fail('requires finite nonnegative linewidth and positive DPI')
    transform = artist.get_transform()
    if not transform.is_affine:
        fail('requires an affine transform')
    matrix = transform.get_affine().get_matrix()
    if not np.all(np.isfinite(matrix)) or matrix[0, 1] != 0 or matrix[1, 0] != 0:
        fail('requires finite independent x/y scales')
    # Only two constant-size corners, never a user-point path traversal.
    corners = transform.transform([[0., 0.], [1., 1.]])
    if not np.all(np.isfinite(corners)):
        fail('nonfinite bounds')
    low, high = np.minimum(corners[0], corners[1]), np.maximum(corners[0], corners[1])
    face, edge = tuple(artist.get_facecolor()), tuple(artist.get_edgecolor())
    if not np.all(np.isfinite([face, edge])):
        fail('nonfinite color')
    result = []

    def rect(bounds, color):
        result.append(dict(kind='rect', bounds=tuple(map(float, bounds)), color=color, clip=clip))

    if artist.get_fill():
        rect((*low, *high), face)
    if width and edge[3]:
        if artist.get_joinstyle() != 'miter' or artist.get_capstyle() != 'butt':
            fail('requires miter joins and default butt caps')
        if not artist.get_antialiased() or artist.get_snap() is True:
            fail('requires antialiasing and snap=None/False')
        pixels = width * dpi / 72.
        if not math.isfinite(pixels) or pixels > min(high-low) or min(high-low) <= 0:
            fail('degenerate or overly thick borders are unsupported')
        half = pixels / 2.
        x0, y0 = low
        x1, y1 = high
        # Four disjoint strips partition a centered miter ring. Corners belong
        # to top/bottom only, so transparent edge colors blend once per sample.
        rect((x0-half, y0-half, x1+half, y0+half), edge)
        rect((x0-half, y1-half, x1+half, y1+half), edge)
        rect((x0-half, y0+half, x0+half, y1-half), edge)
        rect((x1-half, y0+half, x1+half, y1-half), edge)
    return result
