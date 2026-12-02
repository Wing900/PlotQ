"""Native standard location-event inversion; explicit user transform callbacks."""
from .facade import _scale
from .frontend.figure_authority import authority
from .frontend.scale_transforms import apply as transform_values
import numpy as np


def _standard_chain(axes):
    transform=axes.transData
    return (getattr(transform,'_a',None) is axes.transScale
            and getattr(getattr(transform,'_b',None),'_a',None) is axes.transLimits
            and getattr(getattr(transform,'_b',None),'_b',None) is axes.transAxes)


def set_inaxes(event, axes, xy=None):
    event.inaxes=axes
    if axes is None:
        return
    pixel=xy if xy is not None else (event.x,event.y)
    try:
        if axes.name not in ('rectilinear','3d'):
            if type(axes).__module__.startswith('matplotlib.'):
                raise NotImplementedError('Native location query for this built-in projection is not yet implemented')
            event.xdata,event.ydata=axes.transData.inverted().transform(pixel)
            return
        if not _standard_chain(axes):
            # Artist-assigned transform is an explicit user extension boundary.
            event.xdata,event.ydata=axes.transData.inverted().transform(pixel)
            return
        owner=authority(axes.get_figure(root=True))
        view=owner.view(axes,'scene3d' if axes.name=='3d' else 'cartesian2d')
        extents=axes._viewLim.extents
        limits=[[extents[0],extents[2]],[extents[1],extents[3]],[0.,1.]]
        scales=[dict(kind='linear') for _ in range(3)]
        if axes.name!='3d':
            scales[:2]=[_scale(axis) for axis in (axes.xaxis,axes.yaxis)]
        blended = axes.transScale._child
        transforms = [getattr(blended, name, None) for name in ('_x','_y')]
        transforms = [transform if transform is not None else axis.get_transform()
                      for transform,axis in zip(transforms,(axes.xaxis,axes.yaxis))]
        custom = (any(scale['kind']=='user_transformed' for scale in scales)
                  or any('inverted' in vars(transform) for transform in transforms))
        bbox = tuple(axes.bbox.extents)
        inverses = None
        if custom:
            # Reuse the standard Artist's lazy transformed Bbox authority.
            # Blended transforms call non_affine on four corner coordinates.
            box = axes.transLimits._boxin
            if box._invalid:
                points=box._bbox.get_points()
                corners=[[points[0,0],points[1,0],points[0,0],points[1,0]],
                         [points[0,1],points[0,1],points[1,1],points[1,1]]]
                transformed=transform_values(blended,np.asarray(corners).T)
                values=[transformed[:,index] for index in (0,1)]
                original=[[points[0,0],points[1,0]],[points[0,1],points[1,1]]]
                bounds=owner.session.query_navigation(dict(operation='event_bounds',view=view,
                    original=original,transformed=[np.ma.getdata(value) for value in values],
                    masked=[np.ma.getmaskarray(value) for value in values]))['bounds']
                box._points=np.asarray(bounds).T.copy()
                box._invalid=0
            points=box._points
            limits[:2]=[[points[0,0],points[1,0]],[points[0,1],points[1,1]]]
            scales=[dict(kind='linear') for _ in range(3)]
            inverses=blended.inverted()
        location=owner.session.query_navigation(dict(operation='event_point',view=view,
                  point=pixel,bbox=bbox,limits=limits,scales=scales))['point']
        if inverses is not None:
            location=transform_values(inverses,np.asarray([location]))[0]
        event.xdata,event.ydata=location
    except ValueError:
        pass
