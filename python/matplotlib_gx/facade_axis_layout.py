"""Standard Artist callbacks feeding native axis furniture calculations.

Measured extents retain their existing Text/transform authority. This provider
owns neither a font cache nor a layout cache.
"""
from .frontend.figure_authority import authority


def _query(artist, operation, **declaration):
    return authority(artist.get_figure(root=True)).session.query_axis_layout(
        dict(operation=operation, **declaration))


def _box(box):
    return tuple(box.extents)


def _furniture(axis, primary=(), secondary=(), aligned_primary=(),
               aligned_secondary=(), automatic=False, renderer=None):
    side = axis.get_label_position()
    spine = axis.axes.spines.get(side, axis.axes)
    outline = axis.axes.spines.get('outline')
    return _query(axis, 'furniture', side=side, automatic_label=automatic,
                  label_position=axis.label.get_position(),
                  offset_position=axis.offsetText.get_position(),
                  axes=_box(axis.axes.bbox),
                  label_spine=_box(spine.get_window_extent()) if automatic
                  else _box(axis.axes.bbox),
                  outline=_box(outline.get_window_extent()) if outline is not None
                  and axis.axis_name == 'y' and not automatic else None,
                  primary=list(map(_box, primary)), secondary=list(map(_box, secondary)),
                  aligned_primary=list(map(_box, aligned_primary)),
                  aligned_secondary=list(map(_box, aligned_secondary)),
                  offset_at_top=axis.axis_name == 'x' and getattr(axis, '_tick_position', 'bottom') == 'top',
                  label_pad_pt=axis.labelpad, offset_pad_pt=axis.OFFSETTEXTPAD,
                  dpi=axis.get_figure(root=True).dpi)


def update_label_position(axis, renderer):
    if not axis._autolabelpos:
        return
    primary, secondary = axis._get_tick_boxes_siblings(renderer=renderer)
    result = _furniture(axis, aligned_primary=primary, aligned_secondary=secondary,
                        automatic=True, renderer=renderer)
    axis.label.set_position(result['label_position'])


def update_offset_position(axis, bboxes, bboxes2):
    result = _furniture(axis, primary=bboxes, secondary=bboxes2)
    axis.offsetText.set_position(result['offset_position'])


def spine_window_extent(spine, renderer=None):
    from matplotlib.patches import Patch
    from matplotlib.transforms import Bbox
    spine._adjust_location()
    base = Patch.get_window_extent(spine, renderer=renderer)
    if spine.axis is None or not spine.axis.get_visible():
        return base
    drawn = spine.axis._update_ticks()
    representatives = [next(iter({*drawn} & {*group}), None)
                       for group in (spine.axis.majorTicks, spine.axis.minorTicks)]
    ticks = [(tick._size, tick._tickdir, tick.tick1line.get_visible(),
              tick.tick2line.get_visible()) for tick in representatives if tick is not None]
    if spine.spine_type not in ('left', 'right', 'top', 'bottom'):
        # Unpadded custom outlines preserve upstream union normalization.
        return Bbox.union([base])
    result = _query(spine, 'spine', base=_box(base), side=spine.spine_type,
                    dpi=spine.get_figure(root=True).dpi, axis_visible=True, ticks=ticks)
    return Bbox.from_extents(*result['bounds'])


def update_title_position(axes, renderer):
    if axes._autotitlepos is not None and not axes._autotitlepos:
        return
    titles = (axes.title, axes._left_title, axes._right_title)
    if not any(title.get_text() for title in titles):
        return
    siblings = set(axes.child_axes)
    siblings.update(axes._twinned_axes.get_siblings(axes))
    siblings.update(axes.get_figure(root=False)._align_label_groups['title'].get_siblings(axes))
    for child in axes.child_axes:
        locator = child.get_axes_locator()
        child.apply_aspect(locator(axes, renderer) if locator else None)
    tops = []
    for sibling in siblings:
        box = None
        if (sibling.xaxis.get_ticks_position() in ('top', 'unknown')
                or sibling.xaxis.get_label_position() == 'top'):
            box = sibling.xaxis.get_tightbbox(renderer)
        if box is None:
            box = sibling.spines.get('outline', sibling).get_window_extent()
        tops.append(box.ymax)
    top = _query(axes, 'title_top', tops=tops)['top']
    for title in titles:
        x, _ = title.get_position()
        title.set_position((x, 1.0))
        if title.get_text():
            for sibling in siblings:
                sibling.yaxis.get_tightbbox(renderer)
                offset = sibling.yaxis.offsetText
                if offset.get_visible() and offset.get_text():
                    offset_box = offset.get_tightbbox(renderer)
                    title_box = title.get_tightbbox(renderer)
                    top = _query(axes, 'title_collision', top=top,
                                 title=None if title_box is None else _box(title_box),
                                 offset=_box(offset_box))['top']
        if top < 0:
            return
        inverse = axes.transAxes.inverted().get_matrix()
        inverse_y = (inverse[1, 1], inverse[1, 2])
        y = _query(axes, 'title_raise', top=top,
                   bottom=title.get_window_extent(renderer).ymin,
                   inverse_axes_y=inverse_y, correction=False)['position']
        if y is not None:
            title.set_position((x, y))
            bottom = title.get_window_extent(renderer).ymin
            if bottom < top:
                y = _query(axes, 'title_raise', top=top,
                           bottom=title.get_window_extent(renderer).ymin,
                           inverse_axes_y=inverse_y, correction=True)['position']
                title.set_position((x, y))
    positions = _query(axes, 'align_titles',
                       positions=[title.get_position() for title in titles])['positions']
    for title, position in zip(titles, positions):
        title.set_position(position)
