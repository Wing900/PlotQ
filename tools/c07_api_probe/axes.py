"""Observe official multi-Axes construction, sharing and lifecycle."""
import math
import warnings

import numpy as np

from .common import CaseResult, agg_figure

MODES = ("none", "all", "row", "col", True)


def _label(mode):
    return "true" if mode is True else mode


def _expected_shared(mode):
    if mode in (True, "all"):
        groups = [0, 0, 0, 0]
    elif mode == "row":
        groups = [0, 0, 1, 1]
    elif mode == "col":
        groups = [0, 1, 0, 1]
    else:
        groups = [0, 1, 2, 3]
    return [[a == b for b in groups] for a in groups]


def _bounds(box):
    return [float(v) for v in box.bounds]


def _close(a, b):
    return len(a) == len(b) and all(math.isclose(x, y, rel_tol=1e-12, abs_tol=1e-12) for x, y in zip(a, b))


def _sharing(xmode, ymode):
    with agg_figure() as (fig, canvas):
        axs = list(fig.subplots(2, 2, sharex=xmode, sharey=ymode).flat)
        for ax in axs:
            ax.plot([0, 1], [0, 1])
            ax.set_xlim(0, 1)
            ax.set_ylim(0, 1)
        axs[0].set_xlim(10, 20)
        axs[0].set_ylim(30, 40)
        canvas.draw()
        ex, ey = _expected_shared(xmode), _expected_shared(ymode)
        mx = [[b in a.get_shared_x_axes().get_siblings(a) for b in axs] for a in axs]
        my = [[b in a.get_shared_y_axes().get_siblings(a) for b in axs] for a in axs]
        tx = [[a.xaxis.major is b.xaxis.major and a.xaxis.minor is b.xaxis.minor for b in axs] for a in axs]
        ty = [[a.yaxis.major is b.yaxis.major and a.yaxis.minor is b.yaxis.minor for b in axs] for a in axs]
        xl = [list(map(float, ax.get_xlim())) for ax in axs]
        yl = [list(map(float, ax.get_ylim())) for ax in axs]
        xlabels = [any(label.get_visible() for label in ax.get_xticklabels()) for ax in axs]
        ylabels = [any(label.get_visible() for label in ax.get_yticklabels()) for ax in axs]
        with warnings.catch_warnings(record=True) as caught:
            warnings.simplefilter("always", UserWarning)
            axs[0].set_xlim(7, 7)
        expanded = list(map(float, axs[0].get_xlim()))
        expected = {"x_shared": ex, "y_shared": ey, "x_tickers_match": True, "y_tickers_match": True,
                    "x_limits_match": True, "y_limits_match": True,
                    "x_labels": [False, False, True, True] if xmode in (True, "all", "col") else [True] * 4,
                    "y_labels": [True, False, True, False] if ymode in (True, "all", "row") else [True] * 4,
                    "equal_limit_warning": True, "equal_limit_expanded": True}
        observed = {"x_shared": mx, "y_shared": my, "x_tickers_match": tx == ex, "y_tickers_match": ty == ey,
                    "x_limits_match": all(_close(v, [10, 20] if ex[0][i] else [0, 1]) for i, v in enumerate(xl)),
                    "y_limits_match": all(_close(v, [30, 40] if ey[0][i] else [0, 1]) for i, v in enumerate(yl)),
                    "x_labels": xlabels, "y_labels": ylabels,
                    "equal_limit_warning": any("identical low and high" in str(w.message) for w in caught),
                    "equal_limit_expanded": all(math.isfinite(v) for v in expanded) and expanded[0] < 7 < expanded[1]}
        return CaseResult(f"axes.share.{_label(xmode)}.{_label(ymode)}", expected, observed,
                          {"x_limits": xl, "y_limits": yl, "expanded_xlim": expanded,
                           "positions": [_bounds(ax.get_position()) for ax in axs]})


def collect_axes() -> list[CaseResult]:
    cases = []
    for rows, cols in ((1, 1), (1, 3), (3, 1), (2, 2)):
        for squeeze in (True, False):
            with agg_figure() as (fig, _):
                result = fig.subplots(rows, cols, squeeze=squeeze)
                array = np.asarray(result, dtype=object)
                axes = list(array.flat)
                shape = ([rows, cols] if not squeeze or (rows > 1 and cols > 1)
                         else [] if rows * cols == 1 else [rows * cols])
                cases.append(CaseResult(f"axes.shape.{rows}x{cols}.squeeze_{str(squeeze).lower()}",
                    {"shape": shape, "owned": True, "unique_count": rows * cols},
                    {"shape": list(array.shape),
                     "owned": all(ax.get_figure() is fig and ax in fig.axes for ax in axes),
                     "unique_count": len({id(ax) for ax in axes})},
                    {"positions": [_bounds(ax.get_position()) for ax in axes]}))
    cases.extend(_sharing(x, y) for x in MODES for y in MODES)

    with agg_figure() as (fig, _):
        a, b = fig.subplots(1, 2, width_ratios=[2, 1])
        ratio = a.get_position().width / b.get_position().width
        cases.append(CaseResult("axes.ratios", {"ratio_matches": True, "axes_count": 2},
            {"ratio_matches": math.isclose(ratio, 2, rel_tol=1e-12), "axes_count": len(fig.axes)},
            {"width_ratio": float(ratio)}))

    with agg_figure() as (fig, canvas):
        a = fig.add_axes([.1, .1, .6, .6], zorder=2)
        b = fig.add_axes([.3, .3, .6, .6], zorder=1)
        canvas.draw()
        order = [fig.axes.index(ax) for ax in sorted(fig.axes, key=lambda ax: ax.get_zorder())]
        cases.append(CaseResult("axes.overlap",
            {"distinct": True, "overlap": True, "insertion_order": True, "draw_order": [1, 0]},
            {"distinct": a is not b, "overlap": bool(a.bbox.overlaps(b.bbox)),
             "insertion_order": fig.axes == [a, b], "draw_order": order},
            {"positions": [_bounds(a.get_position()), _bounds(b.get_position())],
             "zorders": [float(ax.get_zorder()) for ax in fig.axes]}))

    with agg_figure(figsize=(4, 3), dpi=100) as (fig, _):
        ax = fig.add_axes([.1, .2, .6, .5])
        pos, pixels = _bounds(ax.get_position()), _bounds(ax.bbox)
        fig.set_size_inches(8, 6, forward=False)
        after = _bounds(ax.bbox)
        cases.append(CaseResult("axes.resize", {"normalized_unchanged": True, "pixels_doubled": True},
            {"normalized_unchanged": _close(pos, _bounds(ax.get_position())),
             "pixels_doubled": _close(after, [2 * v for v in pixels])},
            {"before_px": pixels, "after_px": after, "normalized": pos}))

    with agg_figure() as (fig, _):
        a, b = fig.subplots(1, 2, sharex=True)
        fig.delaxes(a)
        new = fig.add_subplot(1, 2, 1)
        cases.append(CaseResult("axes.delete_recreate",
            {"old_absent": True, "old_not_sibling": True, "new_distinct": True, "axes_count": 2},
            {"old_absent": a not in fig.axes, "old_not_sibling": a not in b.get_shared_x_axes().get_siblings(b),
             "new_distinct": new is not a, "axes_count": len(fig.axes)}))

    with agg_figure() as (fig, _):
        old = list(fig.subplots(2, 2).flat)
        fig.clear()
        cases.append(CaseResult("axes.clear", {"axes_count": 0, "old_absent": True},
            {"axes_count": len(fig.axes), "old_absent": all(ax not in fig.axes for ax in old)}))

    with agg_figure() as (first, _), agg_figure() as (second, _):
        a, b = first.subplots(), second.subplots()
        line, = b.plot([0, 1], [1, 2])
        b.set_xlim(0, 2)
        b.set_ylim(0, 3)
        a.plot([4, 5], [4, 5])
        a.set_xlim(20, 30)
        first.clear()
        cases.append(CaseResult("axes.two_figures",
            {"other_axes_preserved": True, "other_line_preserved": True, "other_limits_preserved": True},
            {"other_axes_preserved": second.axes == [b] and b.get_figure() is second,
             "other_line_preserved": list(b.lines) == [line] and np.array_equal(line.get_ydata(), [1, 2]),
             "other_limits_preserved": _close(b.get_xlim(), [0, 2]) and _close(b.get_ylim(), [0, 3])}))

    with agg_figure() as (fig, _):
        rect = [-.1, .2, .5, .5]
        ax = fig.add_axes(rect)
        cases.append(CaseResult("axes.outside", {"left_outside": True, "position_preserved": True},
            {"left_outside": bool(ax.bbox.x0 < 0), "position_preserved": _close(_bounds(ax.get_position()), rect)},
            {"position": _bounds(ax.get_position()), "bbox_px": _bounds(ax.bbox)}))
    return cases
