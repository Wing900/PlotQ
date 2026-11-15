"""Negative cases for the MSAA4 double gate calibration (A task).

The gate is only worth something if it rejects real defects. This module
builds defects on purpose, one per family, and the calibration script checks
that both gates fail on every one of them:

    shift       the whole stroke moves by one pixel
    phase       the dash pattern starts two points later
    radius      a round cap grows by three pixels
    alpha       the artist alpha drifts by five percent
    missing     one segment of a multi-segment stroke is dropped
    leak        ink appears outside the clip box

Each defect is applied to the scene spec, the reference is re-rendered with
the official Agg canvas or the NumPy composite, and the gate is asked whether
it catches the difference. A defect that slips through means the budget is
too loose.
"""

import copy

import numpy as np

import compare_alpha_rgba as C


def shift(scene, dx=1, dy=0):
    out = copy.deepcopy(scene)
    for artist in out["frames"][0]["artists"]:
        if artist.get("points"):
            artist["points"] = [[x + dx, y + dy] for x, y in artist["points"]]
        if artist.get("commands"):
            for command in artist["commands"]:
                command["points"] = [[x + dx, y + dy] for x, y in command["points"]]
    return out


def phase(scene, delta=2.0):
    out = copy.deepcopy(scene)
    for artist in out["frames"][0]["artists"]:
        dash = artist.get("style", {}).get("dash")
        if dash:
            dash["offset_points"] = dash.get("offset_points", 0.0) + delta
    return out


def radius(scene, delta=3.0):
    out = copy.deepcopy(scene)
    for artist in out["frames"][0]["artists"]:
        style = artist.get("style", {})
        if style.get("solid_capstyle") == "round":
            style["linewidth_pt"] = style["linewidth_pt"] + 2.0 * delta
    return out


def alpha(scene, delta=0.05):
    """Drift the artist alpha, including the implicit 1.0 of an opaque artist."""
    out = copy.deepcopy(scene)
    for artist in out["frames"][0]["artists"]:
        style = artist.get("style", {})
        current = style.get("alpha")
        base = 1.0 if current is None else current
        style["alpha"] = min(1.0, max(0.0, base - delta))
    return out


def missing(scene):
    out = copy.deepcopy(scene)
    for artist in out["frames"][0]["artists"]:
        points = artist.get("points") or []
        if len(points) >= 3:
            artist["points"] = points[:-1]
            break
    return out


def leak(scene):
    out = copy.deepcopy(scene)
    for artist in out["frames"][0]["artists"]:
        if artist.get("clip") is not None:
            artist["clip"] = None
            break
    return out


# One defect per family, chosen so the defect is expressible in that family.
# A clipped scene is the only one that can express a clip leak, and a scene
# whose stroke is a single two point segment cannot express a dropped segment,
# so the clip scene gets its own family instead of sharing `straight`.
FAMILY_DEFECTS = {
    "straight": [("shift", shift), ("alpha", alpha)],
    "dash": [("phase", phase), ("shift", shift)],
    "curve": [("shift", shift), ("alpha", alpha)],
    "round": [("radius", radius), ("shift", shift)],
    "overlap": [("missing", missing), ("alpha", alpha)],
    "opaque": [("shift", shift), ("alpha", alpha)],
    # A clip scene has no second artist and no dash, so its expressible
    # defects are the clip itself and the stroke geometry.
    "clip": [("leak", leak), ("alpha", alpha)],
}


def cases_for(family):
    return FAMILY_DEFECTS.get(family, [("shift", shift)])


def render_reference(scene, background_alpha):
    canvas, note = C.render_agg_canvas(scene)
    if canvas is not None and background_alpha >= 255:
        return canvas.astype(np.float64), "agg_canvas"
    composed, _ = C.render_agg_composed(scene)
    return composed.astype(np.float64), "agg_composed"
