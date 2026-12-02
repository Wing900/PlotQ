"""Standard Axes aspect facade: declarations, user callbacks, and publication."""
import logging
from matplotlib.transforms import Bbox
from .facade import _scale
from .frontend.figure_authority import authority
from .frontend.scale_transforms import apply as transform_values

_log = logging.getLogger('matplotlib.axes._base')


def apply_aspect(axes, position=None):
    if position is None:
        position = axes.get_position(original=True)
    aspect = axes.get_aspect()
    if aspect == 'auto' and axes._box_aspect is None:
        axes._set_position(position, which='active')
        return
    if axes._adjustable == 'box' and axes in axes._twinned_axes:
        raise RuntimeError("Adjustable 'box' is not allowed in a twinned Axes; use 'datalim' instead")
    owner = authority(axes.get_figure(root=True))
    anchor = axes.get_anchor()
    if isinstance(anchor, str):
        anchor = Bbox.coefs[anchor]
    declaration = dict(
        operation='prepare', position=position.bounds,
        figure_size=axes.get_figure(root=False).bbox.size,
        aspect=None if aspect == 'auto' else aspect,
        box_aspect=axes._box_aspect, adjustable=axes._adjustable,
        anchor=anchor, shared=[axes in axes._shared_axes[name] for name in 'xy'],
        twinned=axes in axes._twinned_axes,
        autoscale=[axes.get_autoscalex_on(), axes.get_autoscaley_on()],
        scales=[dict(kind='linear'), dict(kind='linear')], clip=[True, True],
        view=[[0., 1.], [0., 1.]],
    )
    axis_objects = (axes.xaxis, axes.yaxis)

    def views():
        scales = [_scale(axis) for axis in axis_objects]
        pairs = []
        for axis, scale, bounds in zip(axis_objects, scales, (axes.get_xbound, axes.get_ybound)):
            pair = bounds()
            if scale['kind'] == 'user_transformed':
                pair = transform_values(axis.get_transform(), pair)
            pairs.append(pair)
        declaration.update(scales=scales, view=pairs,
                           clip=[getattr(axis.get_transform(), '_clip', False)
                                 for axis in axis_objects])

    if axes._adjustable == 'box':
        from matplotlib.axes import Axes
        if getattr(axes.get_data_ratio, '__func__', None) is Axes.get_data_ratio:
            views()
        else:
            # Explicit user-defined ratio callback retains its standard boundary.
            declaration['view'] = [[0., 1.], [0., axes.get_data_ratio()]]
    result = owner.session.query_aspect(declaration)
    axes._set_position(Bbox.from_bounds(*result['position']), which='active')
    if axes._adjustable == 'box' or aspect == 'auto':
        return
    views()
    declaration['operation'] = 'probe'
    if not owner.session.query_aspect(declaration)['requires_data']:
        return
    data = [axes.dataLim.intervalx, axes.dataLim.intervaly]
    for index, (axis, scale) in enumerate(zip(axis_objects, declaration['scales'])):
        if scale['kind'] == 'user_transformed':
            data[index] = transform_values(axis.get_transform(), data[index])
    if all(declaration['shared']):
        raise RuntimeError("set_aspect(..., adjustable='datalim') or axis('equal') are not allowed when both axes are shared.  Try set_aspect(..., adjustable='box').")
    declaration.update(operation='solve', data=data)
    result = owner.session.query_aspect(declaration)
    index = result['changed_axis']
    if index is None:
        return
    limits = result['limits']
    if result['fixed_limit_overridden'] is not None:
        _log.warning('Ignoring fixed %s limits to fulfill fixed data aspect with adjustable data limits.', 'xy'[index])
    if declaration['scales'][index]['kind'] == 'user_transformed':
        limits = transform_values(axis_objects[index].get_transform(), limits, inverse=True)
    (axes.set_xbound, axes.set_ybound)[index](limits)
