"""Official separable log transforms with explicit data-domain ownership."""
import weakref
import numpy as np
from matplotlib.scale import LinearScale, LogScale
from .errors import UnsupportedProfileError

_validated = weakref.WeakKeyDictionary()


def validate_axes(axes):
    if axes.name != 'rectilinear' or any(type(axis._scale) not in (LinearScale, LogScale)
                                       for axis in (axes.xaxis, axes.yaxis)):
        raise UnsupportedProfileError('PlotQ axes require standard rectilinear linear/log scales')


def validate_line(line):
    transform = line.get_transform()
    if transform.is_affine:
        return
    axes = line.axes
    if not any(transform is candidate for candidate in
               (axes.transData, axes.get_xaxis_transform(), axes.get_yaxis_transform())):
        raise UnsupportedProfileError('PlotQ log lines require official data or axis transforms')
    dimensions = transform.contains_branch_seperately(axes.transData)
    logs = tuple(in_data and type(axis._scale) is LogScale
                 for in_data, axis in zip(dimensions, (axes.xaxis, axes.yaxis)))
    path = line.get_path()
    cached = _validated.get(line)
    if cached is not None and cached[0] is path and cached[1] == logs:
        return
    for column, logarithmic in enumerate(logs):
        if logarithmic:
            values = path.vertices[:, column]
            if not np.all(np.isfinite(values) & (values > 0)):
                raise UnsupportedProfileError('PlotQ log coordinates require positive finite data; nonpositive/masked data are rejected')
    _validated[line] = (path, logs)


def line_affine(line):
    """Native coordinates already contain the official non-affine component."""
    return line.get_transform().get_affine()
