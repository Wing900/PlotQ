"""First Annotation profile, evaluated through official coordinate semantics."""
from matplotlib.text import Annotation
from ..errors import UnsupportedProfileError


def profile(artist):
    if type(artist) is not Annotation:
        raise UnsupportedProfileError("PlotQ annotation requires exact Annotation")
    if (not isinstance(artist.xycoords, str) or artist.xycoords != "data"
            or not isinstance(artist.anncoords, str)
            or artist.anncoords not in ("data", "offset points", "offset pixels")):
        raise UnsupportedProfileError("PlotQ annotation requires data xy and data/offset points/offset pixels text")
    if artist.arrowprops is not None or artist.get_bbox_patch() is not None:
        raise UnsupportedProfileError("PlotQ annotation profile excludes arrows and text boxes")


def prepare(artist, renderer):
    profile(artist)
    if not artist._check_xy(renderer):
        return False
    artist.update_positions(renderer)
    return True
