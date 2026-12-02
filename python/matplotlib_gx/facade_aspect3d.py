"""3D square viewport declaration using the shared native aspect solver."""
from matplotlib.transforms import Bbox
from .frontend.figure_authority import authority


def apply_aspect(axes, position=None):
    if position is None:
        position = axes.get_position(original=True)
    anchor = axes.get_anchor()
    if isinstance(anchor, str):
        anchor = Bbox.coefs[anchor]
    result = authority(axes.get_figure(root=True)).session.query_aspect(dict(
        operation='prepare', position=position.bounds,
        figure_size=axes.get_figure(root=False).bbox.size,
        aspect=1., box_aspect=None, adjustable='box', anchor=anchor,
        shared=[False, False], twinned=False, autoscale=[False, False],
        scales=[dict(kind='linear'), dict(kind='linear')], clip=[False, False],
        view=[[0., 1.], [0., 1.]],
    ))
    axes._set_position(Bbox.from_bounds(*result['position']), which='active')
