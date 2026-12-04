"""Agg-only draw reference facts, without a GUI coalescing or PlotQ claim."""
import hashlib
import math
from pathlib import Path

import matplotlib as mpl
from matplotlib.font_manager import FontProperties
import numpy as np

from .common import CaseResult, agg_figure


def collect_draw() -> list[CaseResult]:
    cases = []
    with agg_figure() as (fig, canvas):
        ax = fig.subplots()
        ax.plot([10, 20], [2, 4])
        # Labeled private diagnostics avoid materializing limits via get_xlim.
        pending = all(ax._stale_viewlims.values())
        before = ax._viewLim.intervalx.copy()
        canvas.draw()
        after = ax.get_xlim()
        cases.append(CaseResult("draw.lazy_limits",
            {"pending_before": True, "resolved_after": True, "range_contains_data": True, "range_changed": True},
            {"pending_before": pending, "resolved_after": not any(ax._stale_viewlims.values()),
             "range_contains_data": bool(math.isfinite(after[0]) and math.isfinite(after[1]) and after[0] <= 10 < 20 <= after[1]),
             "range_changed": not np.array_equal(before, after)},
            {"before_xlim": before.tolist(), "after_xlim": list(map(float, after)),
             "diagnostic_fields": ["Axes._stale_viewlims", "Axes._viewLim"]}))

    with agg_figure() as (fig, canvas):
        ax = fig.subplots()
        line, = ax.plot([0, 1], [0, 1])
        canvas.draw()
        line.set_data([10, 20, 30], [5, 6, 7])
        before = line.stale
        canvas.draw()
        xy = line.get_xydata()
        cases.append(CaseResult("draw.processed_data",
            {"processed_matches": True, "stale_before": True, "stale_after": False},
            {"processed_matches": bool(np.array_equal(xy, [[10, 5], [20, 6], [30, 7]])),
             "stale_before": before, "stale_after": line.stale}, {"processed_xy": xy.tolist()}))

    with agg_figure() as (fig, canvas):
        fig.subplots().plot([0, 1], [0, 1])
        events = []
        observer = canvas.mpl_connect("draw_event", events.append)
        try:
            canvas.draw()
            first = len(events)
            canvas.draw()
            increment = len(events) - first
            correct_canvas = all(event.canvas is canvas and event.canvas.figure is fig for event in events)
            correct_renderer = all(event.renderer is canvas.get_renderer() for event in events)
        finally:
            canvas.mpl_disconnect(observer)
        before = len(events)
        canvas.draw()
        cases.append(CaseResult("draw.event",
            {"first_count": 1, "second_increment": 1, "correct_canvas": True, "correct_renderer": True, "disconnect_stops_notifications": True},
            {"first_count": first, "second_increment": increment, "correct_canvas": correct_canvas,
             "correct_renderer": correct_renderer, "disconnect_stops_notifications": len(events) == before}))

    with agg_figure() as (fig, canvas):
        line, = fig.subplots().plot([0, 1], [0, 1])
        canvas.draw()
        clean = not fig.stale
        line.set_color("red")
        marked = fig.stale
        canvas.draw()
        cases.append(CaseResult("draw.stale",
            {"initially_clean": True, "style_marks_stale": True, "draw_clears": True},
            {"initially_clean": clean, "style_marks_stale": marked, "draw_clears": not fig.stale}))

    with agg_figure(figsize=(2, 2), dpi=100, facecolor="white") as (fig, canvas):
        ax = fig.add_axes([0, 0, 1, 1])
        ax.set_axis_off()
        ax.set_xlim(0, 1)
        ax.set_ylim(0, 1)
        line, = ax.plot([.1, .9], [.2, .8], color="red", linewidth=4)
        canvas.draw()
        before = np.asarray(canvas.buffer_rgba()).copy()
        line.set_color("blue")
        canvas.draw()
        after = np.asarray(canvas.buffer_rgba()).copy()
        cases.append(CaseResult("draw.rgba",
            {"pixels_changed": True, "shape": [200, 200, 4], "dtype": "uint8"},
            {"pixels_changed": not np.array_equal(before, after), "shape": list(after.shape), "dtype": str(after.dtype)},
            {"before_sha256": hashlib.sha256(before.tobytes()).hexdigest(),
             "after_sha256": hashlib.sha256(after.tobytes()).hexdigest()}))

    with agg_figure() as (fig, canvas):
        fig.subplots()
        events = []
        observer = canvas.mpl_connect("draw_event", events.append)
        calls = 0
        try:
            for _ in range(2):
                canvas.draw_idle()
                calls += 1
            cases.append(CaseResult("draw.idle_agg",
                {"sequential_calls": 2, "events": 2, "canvas_matches": True},
                {"sequential_calls": calls, "events": len(events), "canvas_matches": all(e.canvas is canvas for e in events)},
                {"scope": "Sequential Agg calls, not a GUI event-loop coalescing test."}))
        finally:
            canvas.mpl_disconnect(observer)

    font_path = Path(mpl.get_data_path()) / "fonts/ttf/DejaVuSans.ttf"
    font_hash = hashlib.sha256(font_path.read_bytes()).hexdigest()
    font = FontProperties(fname=str(font_path), size=12)
    points, metrics = [], []
    for dpi in (72, 144):
        with agg_figure(figsize=(2, 2), dpi=dpi) as (_, canvas):
            renderer = canvas.get_renderer()
            points.append(float(renderer.points_to_pixels(10)))
            metrics.append([float(v) for v in renderer.get_text_width_height_descent("PlotQ C07", font, False)])
    cases.append(CaseResult("draw.metrics",
        {"points_match": True, "finite_nonzero_metrics": True, "larger_dpi_wider": True, "font_identity_recorded": True},
        {"points_match": all(math.isclose(a, b, rel_tol=1e-12) for a, b in zip(points, (10, 20))),
         "finite_nonzero_metrics": all(all(math.isfinite(v) for v in row) and row[0] > 0 and row[1] > 0 and row[2] >= 0 for row in metrics),
         "larger_dpi_wider": metrics[1][0] > metrics[0][0], "font_identity_recorded": len(font_hash) == 64},
        {"font_file": str(font_path), "font_sha256": font_hash, "size_pt": 12, "text": "PlotQ C07", "dpi": [72, 144],
         "points_px": points, "width_height_descent_px": metrics}))
    return cases
