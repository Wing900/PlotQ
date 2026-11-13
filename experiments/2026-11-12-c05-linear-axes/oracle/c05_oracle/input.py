"""Neutral input schema, frozen configuration and reject resolution.

This module imports only the standard library. It validates the scene file
before Matplotlib is imported, so malformed input cannot start a renderer.
"""

from __future__ import annotations

import copy
import math
from typing import Any, NoReturn

SCHEMA_VERSION = 1
SUITE_ID = "c05-linear-axes"

EXPECTED_RCPARAMS: dict[str, Any] = {
    "axes.unicode_minus": True,
    "axes.formatter.useoffset": True,
    "axes.formatter.limits": [-5, 6],
    "axes.formatter.offset_threshold": 4,
    "axes.formatter.use_locale": False,
    "axes.formatter.use_mathtext": False,
    "text.usetex": False,
    "axes.autolimit_mode": "data",
    "axes.grid": False,
    "axes.linewidth": 0.8,
    "axes.spines.bottom": True,
    "axes.spines.top": True,
    "axes.spines.left": True,
    "axes.spines.right": True,
    "xtick.alignment": "center",
    "ytick.alignment": "center_baseline",
    "font.family": ["sans-serif"],
    "font.sans-serif": ["DejaVu Sans"],
    "font.size": 10.0,
}

EXPECTED_LOCATOR = {
    "kind": "max_n",
    "steps": None,
    "integer": False,
    "symmetric": False,
    "prune": "none",
    "min_n_ticks": 2,
}

EXPECTED_FORMATTER = {
    "use_math_text": False,
    "use_locale": False,
    "usetex": False,
}


def fail(message: str) -> NoReturn:
    raise SystemExit(message)


def check_mapping(actual: dict[str, Any], expected: dict[str, Any], label: str) -> None:
    if set(actual) != set(expected):
        fail(f"{label} keys differ: {sorted(set(actual) ^ set(expected))}")
    for key, expected_value in expected.items():
        if actual[key] != expected_value:
            fail(f"{label}.{key}: expected {expected_value!r}, got {actual[key]!r}")


def validate_frozen(frozen: dict[str, Any]) -> None:
    if frozen.get("display_units") != "physical_pixels":
        fail("frozen.display_units must be physical_pixels")
    if frozen.get("origin") != "bottom_left":
        fail("frozen.origin must be bottom_left")
    if frozen.get("x_axis_direction") != "right" or frozen.get("y_axis_direction") != "up":
        fail("frozen axis directions must be right/up")
    if frozen.get("device_pixel_ratio_applied") is not False:
        fail("frozen.device_pixel_ratio_applied must be false")
    if frozen.get("points_to_pixels") != "pt * dpi / 72, applied once at the display boundary":
        fail("frozen.points_to_pixels differs from schema.md")
    if frozen.get("axes_rect_convention") != "[left_px, bottom_px, width_px, height_px]":
        fail("frozen.axes_rect_convention differs from schema.md")
    if frozen.get("spine_sides") != ["bottom", "top", "left", "right"]:
        fail("frozen.spine_sides differs from schema.md")
    if frozen.get("spine_position") != "outward 0 pt":
        fail("frozen.spine_position differs from schema.md")
    if frozen.get("major_tick_sides") != ["bottom", "left"]:
        fail("frozen.major_tick_sides differs from schema.md")
    if frozen.get("major_label_sides") != ["bottom", "left"]:
        fail("frozen.major_label_sides differs from schema.md")
    if frozen.get("minor_ticks") != "disabled" or frozen.get("grid") != "disabled":
        fail("frozen minor ticks and grid must be disabled")
    check_mapping(frozen.get("rcparams", {}), EXPECTED_RCPARAMS, "frozen.rcparams")
    check_mapping(frozen.get("locator", {}), EXPECTED_LOCATOR, "frozen.locator")
    check_mapping(frozen.get("formatter", {}), EXPECTED_FORMATTER, "frozen.formatter")


def is_number(value: Any) -> bool:
    return isinstance(value, (int, float)) and not isinstance(value, bool)


def finite_number(value: Any, label: str) -> float:
    if not is_number(value) or not math.isfinite(float(value)):
        fail(f"{label} must be a finite number")
    return float(value)


def positive_number(value: Any, label: str) -> float:
    number = finite_number(value, label)
    if number <= 0.0:
        fail(f"{label} must be positive")
    return number


def non_negative_number(value: Any, label: str) -> float:
    number = finite_number(value, label)
    if number < 0.0:
        fail(f"{label} must be non-negative")
    return number


def require_keys(mapping: Any, keys: tuple[str, ...], label: str) -> None:
    if not isinstance(mapping, dict):
        fail(f"{label} must be an object")
    missing = [key for key in keys if key not in mapping]
    if missing:
        fail(f"{label} is missing keys: {missing}")


def validate_axis_spec(spec: Any, frozen: dict[str, Any], label: str) -> None:
    require_keys(spec, ("limits", "locator", "formatter", "tick"), label)
    limits = spec["limits"]
    if not isinstance(limits, list) or len(limits) != 2:
        fail(f"{label}.limits must have two entries")
    low = finite_number(limits[0], f"{label}.limits[0]")
    high = finite_number(limits[1], f"{label}.limits[1]")
    if low == high:
        fail(f"{label}.limits must have a non-zero span")

    locator = spec["locator"]
    if not isinstance(locator, dict):
        fail(f"{label}.locator must be an object")
    expected_locator = dict(EXPECTED_LOCATOR)
    expected_locator["nbins"] = locator.get("nbins") if isinstance(locator, dict) else None
    check_mapping(locator, expected_locator, f"{label}.locator")
    if not isinstance(locator["nbins"], int) or isinstance(locator["nbins"], bool):
        fail(f"{label}.locator.nbins must be an integer")
    if locator["nbins"] < 1:
        fail(f"{label}.locator.nbins must be at least 1")
    if not isinstance(locator["min_n_ticks"], int) or locator["min_n_ticks"] < 1:
        fail(f"{label}.locator.min_n_ticks must be a positive integer")
    for key in ("integer", "symmetric"):
        if not isinstance(locator[key], bool):
            fail(f"{label}.locator.{key} must be a boolean")
    if locator["steps"] is not None:
        fail(f"{label}.locator.steps must be null in the first slice")

    formatter = spec["formatter"]
    require_keys(
        formatter,
        ("use_offset", "scientific", "power_limits", "offset_threshold"),
        f"{label}.formatter",
    )
    use_offset = formatter["use_offset"]
    if not isinstance(use_offset, dict):
        fail(f"{label}.formatter.use_offset must be an object")
    mode = use_offset.get("mode")
    if mode not in ("auto", "disabled", "fixed"):
        fail(f"{label}.formatter.use_offset.mode is invalid")
    if mode == "fixed":
        finite_number(use_offset.get("value"), f"{label}.formatter.use_offset.value")
    if not isinstance(formatter["scientific"], bool):
        fail(f"{label}.formatter.scientific must be a boolean")
    power_limits = formatter["power_limits"]
    if not isinstance(power_limits, list) or len(power_limits) != 2:
        fail(f"{label}.formatter.power_limits must have two entries")
    lower = power_limits[0]
    upper = power_limits[1]
    if (
        not isinstance(lower, int)
        or isinstance(lower, bool)
        or not isinstance(upper, int)
        or isinstance(upper, bool)
        or lower > upper
    ):
        fail(f"{label}.formatter.power_limits must be ordered integers")
    threshold = formatter["offset_threshold"]
    if not isinstance(threshold, int) or isinstance(threshold, bool) or threshold < 0:
        fail(f"{label}.formatter.offset_threshold must be a non-negative integer")

    tick = spec["tick"]
    require_keys(
        tick,
        ("direction", "length_pt", "width_pt", "pad_pt", "labelsize_pt"),
        f"{label}.tick",
    )
    if tick["direction"] not in ("in", "out", "inout"):
        fail(f"{label}.tick.direction is invalid")
    non_negative_number(tick["length_pt"], f"{label}.tick.length_pt")
    width = finite_number(tick["width_pt"], f"{label}.tick.width_pt")
    pad = finite_number(tick["pad_pt"], f"{label}.tick.pad_pt")
    if width < 0.0 or pad < 0.0:
        fail(f"{label}.tick width and pad must be non-negative")
    positive_number(tick["labelsize_pt"], f"{label}.tick.labelsize_pt")


def validate_solved_scene(scene: dict[str, Any], frozen: dict[str, Any]) -> None:
    label = f"scene[{scene.get('id', '?')}]"
    require_keys(scene, ("id", "canvas", "axes_rect_px", "x", "y"), label)
    if not isinstance(scene["id"], str) or not scene["id"]:
        fail(f"{label}.id must be a non-empty string")
    canvas = scene["canvas"]
    require_keys(canvas, ("width_px", "height_px", "dpi"), f"{label}.canvas")
    for key in ("width_px", "height_px"):
        value = canvas[key]
        if not isinstance(value, int) or isinstance(value, bool) or value <= 0:
            fail(f"{label}.canvas.{key} must be a positive integer")
    positive_number(canvas["dpi"], f"{label}.canvas.dpi")

    rect = scene["axes_rect_px"]
    if not isinstance(rect, list) or len(rect) != 4:
        fail(f"{label}.axes_rect_px must have four entries")
    left = finite_number(rect[0], f"{label}.axes_rect_px[0]")
    bottom = finite_number(rect[1], f"{label}.axes_rect_px[1]")
    width = positive_number(rect[2], f"{label}.axes_rect_px[2]")
    height = positive_number(rect[3], f"{label}.axes_rect_px[3]")
    if (
        left < 0.0
        or bottom < 0.0
        or left + width > canvas["width_px"]
        or bottom + height > canvas["height_px"]
    ):
        fail(f"{label}.axes_rect_px must lie inside the canvas")

    validate_axis_spec(scene["x"], frozen, f"{label}.x")
    validate_axis_spec(scene["y"], frozen, f"{label}.y")


def as_float(value: Any, label: str) -> float:
    if is_number(value):
        return float(value)
    if value == "nan":
        return math.nan
    if value == "inf":
        return math.inf
    if value == "-inf":
        return -math.inf
    fail(f"{label} is not numeric")


def apply_override(document: Any, pointer: str, value: Any) -> None:
    if not pointer.startswith("/") or pointer == "/":
        fail(f"invalid JSON Pointer {pointer}")
    parts = [
        part.replace("~1", "/").replace("~0", "~")
        for part in pointer.split("/")[1:]
    ]
    target = document
    for part in parts[:-1]:
        if isinstance(target, list):
            target = target[int(part)]
        elif isinstance(target, dict):
            target = target[part]
        else:
            fail(f"JSON Pointer {pointer} crosses a scalar")
    last = parts[-1]
    if isinstance(target, list):
        target[int(last)] = value
    elif isinstance(target, dict):
        target[last] = value
    else:
        fail(f"JSON Pointer {pointer} ends on a scalar")


def reject_matches(scene: dict[str, Any], category: str) -> bool:
    canvas = scene.get("canvas", {})
    rect = scene.get("axes_rect_px", [])
    if category == "non_finite_limit":
        return any(
            not math.isfinite(as_float(value, "limit"))
            for axis in ("x", "y")
            for value in scene.get(axis, {}).get("limits", [])
        )
    if category == "zero_span_limit":
        return any(
            as_float(axis_spec["limits"][0], "low")
            == as_float(axis_spec["limits"][1], "high")
            for axis_spec in (scene.get("x", {}), scene.get("y", {}))
            if isinstance(axis_spec.get("limits"), list) and len(axis_spec["limits"]) == 2
        )
    if category == "non_positive_canvas":
        width = as_float(canvas.get("width_px"), "canvas.width_px")
        height = as_float(canvas.get("height_px"), "canvas.height_px")
        return width <= 0.0 or height <= 0.0
    if category == "non_finite_dpi":
        return not math.isfinite(as_float(canvas.get("dpi"), "canvas.dpi"))
    if category == "non_positive_dpi":
        return as_float(canvas.get("dpi"), "canvas.dpi") <= 0.0
    if category == "non_finite_axes_rect":
        return any(not math.isfinite(as_float(value, "rect")) for value in rect)
    if category == "non_positive_axes_size":
        return (
            as_float(rect[2], "rect.width") <= 0.0
            or as_float(rect[3], "rect.height") <= 0.0
        )
    if category == "axes_outside_canvas":
        width = as_float(canvas.get("width_px"), "canvas.width_px")
        height = as_float(canvas.get("height_px"), "canvas.height_px")
        return (
            as_float(rect[0], "rect.left") < 0.0
            or as_float(rect[1], "rect.bottom") < 0.0
            or as_float(rect[0], "rect.left") + as_float(rect[2], "rect.width") > width
            or as_float(rect[1], "rect.bottom") + as_float(rect[3], "rect.height") > height
        )
    if category == "invalid_tick_direction":
        return any(
            scene.get(axis, {}).get("tick", {}).get("direction")
            not in ("in", "out", "inout")
            for axis in ("x", "y")
        )
    if category == "negative_tick_length":
        return any(
            as_float(scene[axis]["tick"]["length_pt"], "length") < 0.0
            for axis in ("x", "y")
        )
    if category == "negative_tick_width":
        return any(
            as_float(scene[axis]["tick"]["width_pt"], "width") < 0.0
            for axis in ("x", "y")
        )
    if category == "negative_tick_pad":
        return any(
            as_float(scene[axis]["tick"]["pad_pt"], "pad") < 0.0
            for axis in ("x", "y")
        )
    if category == "non_positive_labelsize":
        return any(
            as_float(scene[axis]["tick"]["labelsize_pt"], "labelsize") <= 0.0
            for axis in ("x", "y")
        )
    if category == "zero_nbins":
        return any(scene[axis]["locator"]["nbins"] == 0 for axis in ("x", "y"))
    fail(f"unknown reject category {category}")


def resolve_reject(
    case: dict[str, Any],
    scenes_by_id: dict[str, dict[str, Any]],
    frozen: dict[str, Any],
) -> dict[str, Any]:
    base_id = case["base_scene_id"]
    if base_id not in scenes_by_id:
        fail(f"reject {case['id']} references missing base {base_id}")
    scene = copy.deepcopy(scenes_by_id[base_id])
    validate_solved_scene(scene, frozen)
    for override in case["overrides"]:
        apply_override(scene, override["path"], copy.deepcopy(override["value"]))
    if not reject_matches(scene, case["reject"]):
        fail(f"reject {case['id']} does not trigger {case['reject']}")
    return scene
