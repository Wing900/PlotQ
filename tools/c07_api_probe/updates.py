"""Observe Line2D copying, invalidation, Setter and Getter behavior."""
import numpy as np
from matplotlib.lines import Line2D

from .common import CaseResult


def collect_updates() -> list[CaseResult]:
    cases = []
    x = np.arange(3.0)
    line = Line2D(x, x + 1)
    stored = line.get_xdata(orig=True)
    x[0] = 99
    cases.append(CaseResult("updates.copy_input",
        {"shared": False, "input_mutation_visible": False},
        {"shared": bool(np.shares_memory(x, stored)), "input_mutation_visible": bool(stored[0] == 99)}))

    same = stored is line.get_xdata(orig=True)
    stored[1] = 77
    cases.append(CaseResult("updates.getter_identity",
        {"same_original": True, "original_mutation_visible": True},
        {"same_original": same, "original_mutation_visible": bool(line.get_xdata(orig=True)[1] == 77)}))
    processed = line.get_xdata(orig=False).copy()
    stored[2] = 55
    unchanged = np.array_equal(line.get_xdata(orig=False), processed)
    line.recache_always()
    cases.append(CaseResult("updates.cached_original_mutation",
        {"cached_unchanged": True, "recache_visible": True},
        {"cached_unchanged": bool(unchanged), "recache_visible": bool(line.get_xdata(orig=False)[2] == 55)}))

    base = np.arange(12.0)
    view = base[::2]
    line = Line2D(view, np.arange(6.0))
    cases.append(CaseResult("updates.strided_input",
        {"input_contiguous": False, "stored_shared": False, "processed_shared": False},
        {"input_contiguous": bool(view.flags.c_contiguous),
         "stored_shared": bool(np.shares_memory(view, line.get_xdata(orig=True))),
         "processed_shared": bool(np.shares_memory(base, line.get_xdata(orig=False)))}))
    empty = Line2D([], []).get_xydata()
    nonfinite = Line2D([0, np.nan, np.inf, 3], [0, 1, 2, 3]).get_xydata()
    cases.append(CaseResult("updates.empty_nonfinite",
        {"empty_shape": [0, 2], "finite_x": [True, False, False, True]},
        {"empty_shape": list(empty.shape), "finite_x": np.isfinite(nonfinite[:, 0]).tolist()}))

    line = Line2D([0, 1], [0, 1])
    originals = line.get_data(orig=True)
    kept, stale = [], []
    for setter, value in ((line.set_color, "red"), (line.set_linewidth, 3), (line.set_visible, False)):
        line.stale = False
        setter(value)
        current = line.get_data(orig=True)
        kept.append(all(a is b for a, b in zip(current, originals)))
        stale.append(line.stale)
    line.stale = False
    line.set_color("red")
    repeated = line.stale
    line.stale = False
    line.set_data([2, 3], [3, 4])
    replaced = all(a is not b for a, b in zip(line.get_data(orig=True), originals))
    cases.append(CaseResult("updates.style_preserves_data",
        {"style_keeps_originals": True, "data_replaces_originals": True, "style_stale": True, "data_stale": True, "repeated_color_stale": True},
        {"style_keeps_originals": all(kept), "data_replaces_originals": replaced,
         "style_stale": all(stale), "data_stale": line.stale, "repeated_color_stale": repeated}))

    line = Line2D([0, 1], [0, 1])
    notifications = []
    observer = line.add_callback(lambda artist: notifications.append(artist))
    try:
        line.set_color("red")
        line.set_xdata([2, 3])
        setters = len(notifications)
        line.pchanged()
        cases.append(CaseResult("updates.callbacks",
            {"setter_notifications": 0, "explicit_notifications": 1},
            {"setter_notifications": setters, "explicit_notifications": len(notifications) - setters}))
    finally:
        line.remove_callback(observer)

    notifications = []
    old_callback = line.stale_callback
    line.stale_callback = lambda artist, value: notifications.append(value)
    try:
        line.set_color("blue")
        normal = len(notifications)
        line.set_animated(True)
        notifications.clear()
        line.set_xdata([4, 5])
        cases.append(CaseResult("updates.animated",
            {"normal_notifications": 1, "animated_notifications": 0},
            {"normal_notifications": normal, "animated_notifications": len(notifications)}))
    finally:
        line.stale_callback = old_callback
        line.set_animated(False)

    line = Line2D([], [])
    line.set_data([0, 1, 2], [0, 1])
    error = None
    try:
        line.get_xydata()
    except ValueError as exc:
        error = type(exc).__name__
    cases.append(CaseResult("updates.deferred_shape_error",
        {"setter_succeeded": True, "original_lengths": [3, 2], "processed_error": "ValueError"},
        {"setter_succeeded": True, "original_lengths": [len(v) for v in line.get_data(orig=True)], "processed_error": error}))
    return cases
