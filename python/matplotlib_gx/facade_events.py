"""Native standard location-event inversion; explicit user transform callbacks."""
from .facade import _scale
from .frontend.figure_authority import authority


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
            for index,axis in enumerate((axes.xaxis,axes.yaxis)):
                scales[index]=_scale(axis)
                if scales[index]['kind']=='user_transformed':
                    limits[index]=axis.get_transform().transform(limits[index])
        location=owner.session.query_navigation(dict(operation='event_point',view=view,
                  point=pixel,bbox=tuple(axes.bbox.extents),limits=limits,scales=scales))['point']
        for index,axis in enumerate((axes.xaxis,axes.yaxis)):
            if scales[index]['kind']=='user_transformed':
                location[index]=axis.get_transform().inverted().transform([location[index]])[0]
        event.xdata,event.ydata=location
    except ValueError:
        pass
