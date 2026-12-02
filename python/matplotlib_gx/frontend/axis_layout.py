"""Experimental per-draw builtin tick reuse; no state survives a transaction."""
from contextlib import contextmanager
from matplotlib.axis import XAxis, YAxis
from matplotlib.scale import LogScale, LinearScale
from matplotlib.ticker import (LogLocator, LogFormatterSciNotation, AutoLocator,
                               ScalarFormatter, NullLocator, NullFormatter)


def _default_linear(axis):
    return (type(axis) in (XAxis, YAxis) and
            type(axis._scale) is LinearScale and
            '_update_ticks' not in vars(axis) and
            type(axis.major.locator) is AutoLocator and
            type(axis.major.formatter) is ScalarFormatter and
            type(axis.minor.locator) is NullLocator and
            type(axis.minor.formatter) is NullFormatter and
            not any(name in vars(obj)
                    for obj in (axis.major.locator, axis.major.formatter,
                                axis.minor.locator, axis.minor.formatter)
                    for name in ('__call__', 'tick_values', 'set_locs', 'format_ticks')))


@contextmanager
def log_layout_frame(axes):
    """Existing log contract plus isolated default linear Axes.

    Evaluate eligibility before installing overrides. A custom sibling locator
    may mutate another axis, so the new linear domain excludes shared Axes and
    requires both axes to use the exact builtin default locators/formatters.
    The legacy internal function name is retained for the unchanged caller.
    """
    linear = (all(_default_linear(a) for a in (axes.xaxis, axes.yaxis)) and
              len(axes.get_shared_x_axes().get_siblings(axes)) == 1 and
              len(axes.get_shared_y_axes().get_siblings(axes)) == 1)
    changed = []
    try:
        for axis in (axes.xaxis, axes.yaxis):
            log = (type(axis._scale) is LogScale and
                   all(type(ticker.locator) is LogLocator and
                       type(ticker.formatter) is LogFormatterSciNotation
                       for ticker in (axis.major, axis.minor)))
            if (type(axis) not in (XAxis, YAxis) or '_update_ticks' in vars(axis)
                    or not (log or linear)):
                continue
            original = axis._update_ticks
            cache = []

            def update(original=original, cache=cache):
                if not cache:
                    cache.append(original())
                return cache[0]

            axis._update_ticks = update
            changed.append(axis)
        yield
    finally:
        for axis in changed:
            del axis._update_ticks


def prepare_axis(axis, renderer):
    ticks = axis._update_ticks()
    boxes1, boxes2 = axis._get_ticklabel_bboxes(ticks, renderer)
    axis._update_label_position(renderer)
    axis._update_offset_text_position(boxes1, boxes2)
    axis.offsetText.set_text(axis.major.formatter.get_offset())
    return ticks
