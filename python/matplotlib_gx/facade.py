"""Static Matplotlib source facade provider ABI 1; no runtime method replacement."""
import math
import numpy as np
from matplotlib import scale as mscale
from .frontend.figure_authority import authority
from .frontend.scale_transforms import apply as transform_values

PROVIDER_ABI = 1


def _scale(axis):
    scale = axis._scale
    kinds = {mscale.LinearScale: 'linear', mscale.LogScale: 'log',
             mscale.SymmetricalLogScale: 'symlog', mscale.AsinhScale: 'asinh',
             mscale.LogitScale: 'logit'}
    try:
        kind = kinds[type(scale)]
    except KeyError:
        return dict(kind='user_transformed')
    from .frontend.scale_transforms import declaration
    transform = getattr(scale, '_transform', None)
    if ('get_transform' in vars(axis) or 'get_transform' in vars(scale)
            or (transform is not None and declaration(transform) is None)):
        return dict(kind='user_transformed')
    result = dict(kind=kind)
    for name in dict(log=('base',), symlog=('base', 'linthresh', 'linscale'),
                     asinh=('linear_width',)).get(kind, ()):
        result[name] = getattr(scale, name)
    return result


def get_proj(axes):
    owner = authority(axes.get_figure(root=True))
    owner.view(axes, 'scene3d')
    axis_objects = (axes.xaxis, axes.yaxis, axes.zaxis)
    # Each source axis transform publishes its numeric events before the next
    # axis reads limits. Projection consumes the already transformed declarations.
    scales = [dict(kind='user_transformed') for _ in axis_objects]
    limits = []
    for name, axis in zip('xyz', axis_objects):
        transform = axis.get_transform()
        values = getattr(axes, 'get_'+name+'lim3d')()
        limits.append(transform_values(transform, values))
    query = owner.session.query_standard_camera(dict(
        limits=limits, scales=scales,
        normalized_box_aspect=axes._box_aspect, vertical_axis=axes._vertical_axis,
        elev=axes.elev, azim=axes.azim, roll=axes.roll, distance=axes._dist,
        projection='ortho' if math.isinf(axes._focal_length) else 'persp',
        focal_length=axes._focal_length))
    axes._view_u, axes._view_v, axes._view_w = np.asarray(query['view_basis'])
    return np.asarray(query['matrix'])


def set_box_aspect(axes, aspect, *, zoom=1):
    owner = authority(axes.get_figure(root=True))
    values = None if aspect is None else np.asarray(aspect, dtype=float)
    normalized, stored = owner.session.box_aspect_declaration(
        values, zoom, axes._vertical_axis)
    if values is not None:
        values[...] = normalized  # Preserve the standard float-array writeback contract.
    axes._box_aspect = np.asarray(stored)
    axes.stale = True
