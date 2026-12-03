"""Annotation input publication with shared native coordinate arithmetic."""
from matplotlib.text import Annotation
from ..errors import UnsupportedProfileError
from ..affine_declarations import points_scale, scaled_translation


def profile(artist):
    if type(artist) is not Annotation:
        raise UnsupportedProfileError("GX annotation requires exact Annotation")
    if (not isinstance(artist.xycoords, str) or artist.xycoords != "data"
            or not isinstance(artist.anncoords, str)
            or artist.anncoords not in ("data", "offset points", "offset pixels")):
        raise UnsupportedProfileError("GX annotation requires data xy and data/offset points/offset pixels text")
    if artist.arrowprops is not None or artist.get_bbox_patch() is not None:
        raise UnsupportedProfileError("GX annotation profile excludes arrows and text boxes")


def prepare(artist, renderer):
    profile(artist)
    if renderer is None:
        renderer = artist.get_figure(root=True)._get_renderer()
    clipping = artist.get_annotation_clip()
    if clipping or (clipping is None and artist.xycoords == 'data'):
        if not artist.axes.contains_point(_position(artist)):
            return False
    coords = artist.anncoords
    if coords == 'data':
        transform = artist.axes.transData
    elif coords in ('offset points', 'offset pixels'):
        origin = _position(artist)
        scale = points_scale(artist.get_figure(root=True).dpi) if coords == 'offset points' else None
        transform = scaled_translation(scale, origin)
    else:
        raise UnsupportedProfileError('GX annotation coordinate profile changed during input callbacks')
    artist.set_transform(transform)
    return True


def _position(artist):
    x, y = artist.xy
    x = float(artist.convert_xunits(x))
    y = float(artist.convert_yunits(y))
    return artist.axes.transData.transform((x, y))
