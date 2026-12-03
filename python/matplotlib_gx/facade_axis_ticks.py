"""Axis tick publication with native interval selection and live API dispatch.

Locator and formatter implementations own their computation entrypoints. This
adapter only orders their calls, publishes tick state and declares transformed
positions to the Figure's native selection service.
"""
from matplotlib import rcParams, ticker
from .frontend.figure_authority import authority


def _update_group(axis, which):
    # Resolve each attribute at its source call boundary: major callbacks can
    # replace the minor locator/formatter or change its visibility parameters.
    if (not axis._tick_group_visible(getattr(axis, f'_{which}_tick_kw'))
            or isinstance(getattr(axis, f'get_{which}_locator')(), ticker.NullLocator)):
        return []
    locations = getattr(axis, f'get_{which}ticklocs')()
    labels = getattr(axis, which).formatter.format_ticks(locations)
    ticks = getattr(axis, f'get_{which}_ticks')(len(locations))
    for tick, location, label in zip(ticks, locations, labels):
        tick.update_position(location)
        tick.label1.set_text(label)
        tick.label2.set_text(label)
    return ticks


def update_ticks(axis):
    major = _update_group(axis, 'major')
    minor = _update_group(axis, 'minor')
    ticks = [*major, *minor]
    if not ticks:
        return []
    view = tuple(axis.get_view_interval())
    session = authority(axis.get_figure(root=True)).session
    view = session.query_tick_selection(dict(
        operation='interval', view=view, automargin3d=hasattr(axis, 'axes')
        and axis.axes.name == '3d' and rcParams['axes3d.automargin']))['view']
    interval = axis.get_transform().transform(view)
    selected = []
    for tick in ticks:
        try:
            location = axis.get_transform().transform(tick.get_loc())
        except AssertionError:
            continue
        # Consume each transformed result before invoking the next transform.
        # A user transform may reuse storage or mutate the interval in a callback.
        if session.query_tick_selection(dict(
                operation='contains', view=interval, location=location))['contains']:
            selected.append(tick)
    return selected
