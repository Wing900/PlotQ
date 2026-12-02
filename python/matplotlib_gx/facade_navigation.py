"""Standard event choreography around native camera/navigation proposals."""
import types
import warnings
from matplotlib import rcParams
from .facade import _scale
from .frontend.figure_authority import authority
from .frontend.scale_transforms import apply as transform_values


def _owner(axes):
    owner = authority(axes.get_figure(root=True))
    return owner, owner.view(axes, 'scene3d')


def _viewport(axes):
    return dict(bbox=tuple(axes.bbox.extents), projected=tuple(axes._viewLim.extents))


def _state(axes, *, read_limits=True):
    owner, view = _owner(axes)
    axis_objects = (axes.xaxis, axes.yaxis, axes.zaxis)
    scales = [_scale(axis) for axis in axis_objects]
    limits = [[0., 1.]] * 3
    reversed_bounds = [False] * 3
    if read_limits:
        limits = []
        for index, (name, axis, scale) in enumerate(zip('xyz', axis_objects, scales)):
            values = getattr(axes, 'get_'+name+'lim3d')()
            reversed_bounds[index] = values[0] > values[1]
            if scale['kind'] == 'user_transformed':
                values = transform_values(axis.get_transform(), values)
            limits.append(values)
    return owner, dict(view=view, limits=limits, scales=scales, bounds_reversed=reversed_bounds,
        minpos=[axes.xy_dataLim.minposx, axes.xy_dataLim.minposy, axes.zz_dataLim.minposx],
        basis=[axes._view_u, axes._view_v, axes._view_w],
        box_aspect=axes._box_aspect, distance=axes._dist, **_viewport(axes))


def _apply(axes, limits, *, auto=None):
    axis_objects=(axes.xaxis, axes.yaxis, axes.zaxis)
    limits=list(limits)
    custom=[_scale(axis)['kind']=='user_transformed' for axis in axis_objects]
    for index,axis in enumerate(axis_objects):
        if custom[index]:
            limits[index]=transform_values(axis.get_transform(), limits[index], inverse=True)
    minimum=(axes.xy_dataLim.minposx,axes.xy_dataLim.minposy,axes.zz_dataLim.minposx)
    for index,axis in enumerate(axis_objects):
        if custom[index]:
            limits[index]=axis._scale.limit_range_for_scale(*limits[index],minimum[index])
    for name,values in zip('xyz',limits):
        getattr(axes,'set_'+name+'lim3d')(*values,auto=auto)


def start_pan(axes, x, y, button):
    # Snapshot only raw metadata; native inversion consumes this frozen viewport.
    axes._pan_start = types.SimpleNamespace(x=x, y=y, **_viewport(axes))


def drag_pan(axes, button, key, x, y):
    owner,view=_owner(axes)
    previous=axes._pan_start
    geometry=owner.session.query_navigation(dict(operation='pan_coordinates',view=view,
        pixel=[x,y],previous_pixel=[previous.x,previous.y],bbox=previous.bbox,
        projected=previous.projected,key=key or ''))
    axes._sx,axes._sy=geometry['position']
    axes.start_pan(x,y,button)
    if not geometry['changed']:
        return
    owner,declaration=_state(axes)
    declaration.update(operation='pan_delta',delta=geometry['delta'])
    _apply(axes,owner.session.query_navigation(declaration)['limits'])


def on_move(axes, event):
    if not axes.button_pressed or axes.get_navigate_mode() is not None or axes.M is None:
        return
    if event.xdata is None or event.inaxes != axes:
        return
    if axes.button_pressed not in axes._rotate_btn and axes.button_pressed in axes._pan_btn:
        owner, view = _owner(axes)
        previous = owner.session.query_navigation(dict(operation='project', view=view,
                   point=[axes._sx, axes._sy], **_viewport(axes)))['point']
        axes.start_pan(*previous, 2)
        axes.drag_pan(2, None, event.x, event.y)
        axes.end_pan()
        axes._sx, axes._sy = event.xdata, event.ydata
        axes.get_figure(root=True).canvas.draw_idle()
        return
    owner, declaration = _state(axes, read_limits=axes.button_pressed not in axes._rotate_btn and axes.button_pressed in axes._zoom_btn)
    if axes.button_pressed in axes._rotate_btn or axes.button_pressed not in axes._zoom_btn:
        declaration['scales']=[dict(kind='linear')]*3
    declaration.update(operation='motion', button=axes.button_pressed,
        previous=[axes._sx, axes._sy], position=[event.xdata, event.ydata], pixel=[event.x,event.y],
        in_axes=True, has_matrix=True, toolbar_active=False,
        angles=[axes.elev, axes.azim, axes.roll], pseudo_size=[axes._pseudo_w,axes._pseudo_h],
        rotate_buttons=axes._rotate_btn, pan_buttons=axes._pan_btn, zoom_buttons=axes._zoom_btn,
        style=rcParams['axes3d.mouserotationstyle'],trackball_size=rcParams['axes3d.trackballsize'],
        trackball_border=rcParams['axes3d.trackballborder'],snap_degrees=rcParams['axes3d.snap_rotation'],
        control=getattr(event,'key',None)=='control')
    result=owner.session.query_navigation(declaration)
    if 'angles' in result:
        if result['ambiguous']:
            warnings.warn('Quaternion rotation between antiparallel vectors is ambiguous',UserWarning,stacklevel=2)
        axes.view_init(*result['angles'],vertical_axis=axes._axis_names[axes._vertical_axis],share=True)
        axes.stale=True
    elif 'limits' in result:
        _apply(axes,result['limits'])
    if result['draw_idle']:
        axes._sx,axes._sy=result['position']
        axes.get_figure(root=True).canvas.draw_idle()


def scale_axis_limits(axes, x, y, z):
    owner,declaration=_state(axes)
    declaration.update(operation='scale',factors=[x,y,z])
    _apply(axes,owner.session.query_navigation(declaration)['limits'])


def zoom_data_limits(axes, u, v, w):
    owner,declaration=_state(axes)
    equal=dict(equal=[True,True,True],equalxy=[True,True,False],equalxz=[True,False,True],equalyz=[False,True,True]).get(axes._aspect,[False]*3)
    declaration.update(operation='zoom',factors=[u,v,w],equal_axes=equal)
    _apply(axes,owner.session.query_navigation(declaration)['limits'])


def set_lims_from_transformed(axes, xmin, xmax, ymin, ymax, zmin, zmax):
    owner,declaration=_state(axes,read_limits=False)
    declaration.update(operation='inverse_limits',limits=[[xmin,xmax],[ymin,ymax],[zmin,zmax]])
    _apply(axes,owner.session.query_navigation(declaration)['limits'])


def set_view_from_bbox(axes, bbox, direction='in', mode=None, twinx=False, twiny=False):
    owner,view=_owner(axes)
    result=owner.session.query_navigation(dict(operation='rectangle',view=view,selection=bbox,
                   direction=direction,mode=mode or '',**_viewport(axes)))
    axes.start_pan(*result['center'],2)
    axes.drag_pan(2,None,*result['axes_center'])
    axes.end_pan()
    axes._zoom_data_limits(result['factor'],result['factor'],result['factor'])


def wheel(axes, step):
    owner,declaration=_state(axes)
    declaration.update(operation='wheel',step=step)
    result=owner.session.query_navigation(declaration)
    if 'limits' in result:
        _apply(axes,result['limits'],auto=False)
        axes.get_figure(root=True).canvas.draw_idle()


def camera_location(axes):
    import numpy as np
    owner,declaration=_state(axes)
    declaration.update(operation='camera_location',focal_length=axes._focal_length)
    return np.asarray(owner.session.query_navigation(declaration)['point'])


def calc_coord(axes, x, y, renderer=None):
    import numpy as np
    owner,declaration=_state(axes)
    declaration.update(operation='pane',point=[x,y],focal_length=axes._focal_length,
                       matrix=axes.M,inverse_matrix=axes.invM)
    result=owner.session.query_navigation(declaration)
    location=result['point']
    for index,axis in enumerate((axes.xaxis,axes.yaxis,axes.zaxis)):
        if _scale(axis)['kind']=='user_transformed':
            location[index]=transform_values(axis.get_transform(), [location[index]], inverse=True)[0]
    return np.asarray(location),result['pane']
