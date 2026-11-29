"""Axis-aligned filled Rectangle Artists using the existing native Rect."""
import numpy as np
from matplotlib.patches import Rectangle
from ..errors import UnsupportedProfileError


def describe_rectangle(artist, clip):
    def fail(message):
        raise UnsupportedProfileError('GX rectangle profile: ' + message)
    if type(artist) is not Rectangle:
        fail('requires exact Rectangle')
    if artist.get_angle() != 0:
        fail('rotation is unsupported')
    if artist.get_hatch() or artist.get_path_effects() or artist.get_sketch_params():
        fail('hatches, effects and sketch are unsupported')
    if artist.get_agg_filter() is not None or artist.get_rasterized():
        fail('filters and rasterization requests are unsupported')
    if artist.get_linewidth() and artist.get_edgecolor()[3]:
        fail('visible borders are not yet supported')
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
    color = tuple(artist.get_facecolor())
    if not np.all(np.isfinite(color)):
        fail('nonfinite color')
    if not artist.get_fill():
        return []
    return [dict(kind='rect', bounds=(float(low[0]), float(low[1]), float(high[0]), float(high[1])),
                 color=color, clip=clip)]
