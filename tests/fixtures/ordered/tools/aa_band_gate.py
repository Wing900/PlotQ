"""AA aware image gate for the MSAA4 double gate (A task).

This gate answers the second question: given that the picture means the same
thing, does it differ only where a 4x MSAA stroke and a coverage AA stroke are
allowed to differ?

The allowed region is the 1 px ring around the reference foreground. Inside
that ring the gate measures the coverage difference and compares it to a
frozen per-family budget. Outside the ring every strong difference must be
zero, because that is where a real defect would show up: a shifted stroke, a
missing segment, a leaked fill, a wrong background.

The budget is frozen per scene family. Each family is a set of scenes that
share the same stroke topology, so one number covers all of them:

    straight    a straight stroke, no dash, no round cap
    dash        a dashed stroke
    curve       a cubic path
    round       a stroke with round caps and joins
    overlap     a self-crossing stroke
    opaque      a fully opaque stroke on a transparent background
"""

import numpy as np

import gate_common as G
from semantic_gate import visible_artists, self_crossing

# Strong difference: a byte jump that no antialiasing difference can reach on
# its own once the pixel is more than one pixel away from the reference edge.
STRONG_DELTA = 24

# Per-family budgets. `alpha_mae` is measured over the boundary ring only,
# `outside_strong` is the number of strong pixels allowed outside the ring and
# must be zero for every family, and `area_ratio` bounds how much ink the
# stroke may gain or lose at its edge.
# Each budget sits between the largest honest measurement and the smallest
# deliberate defect for that family, with a margin on both sides. The numbers
# come from tools/calibrate_gates.py and are frozen in
# tmp/ordered-route-final/a/calibration.md.
FAMILY_BUDGETS = {
    "straight": {"alpha_mae": 7.0, "outside_strong": 0, "area_ratio": 0.09},
    "dash": {"alpha_mae": 33.0, "outside_strong": 0, "area_ratio": 0.12},
    "curve": {"alpha_mae": 5.5, "outside_strong": 0, "area_ratio": 0.02},
    "round": {"alpha_mae": 12.0, "outside_strong": 0, "area_ratio": 0.02},
    "overlap": {"alpha_mae": 4.5, "outside_strong": 0, "area_ratio": 0.02},
    "opaque": {"alpha_mae": 20.0, "outside_strong": 0, "area_ratio": 0.02},
    "clip": {"alpha_mae": 7.0, "outside_strong": 0, "area_ratio": 0.09},
}


def family_of(scene):
    artists = visible_artists(scene)
    style = artists[0]["style"] if artists else {}
    if any(a["style"].get("dash") for a in artists):
        return "dash"
    if any(a.get("clip") is not None for a in artists):
        return "clip"
    if any(a["kind"] == "path" for a in artists):
        return "curve"
    if style.get("solid_capstyle") == "round" or style.get("solid_joinstyle") == "round":
        return "round"
    if self_crossing(artists):
        return "overlap"
    if style.get("alpha") in (None, 1.0, 1):
        return "opaque"
    return "straight"


def evaluate(ref_rgba, got_rgba, scene):
    family = family_of(scene)
    budget = FAMILY_BUDGETS[family]

    ref_alpha = ref_rgba[:, :, 3]
    got_alpha = got_rgba[:, :, 3]
    ref_mask = G.foreground(ref_alpha)
    got_mask = G.foreground(got_alpha)

    band = G.boundary_band(ref_mask, 1)
    outside = ~G.dilate(ref_mask, 1)

    delta = np.abs(ref_alpha - got_alpha)
    band_delta = delta[band] if band.any() else np.zeros(1)
    outside_strong = int(((delta > STRONG_DELTA) & outside).sum())

    ref_area = G.area(ref_mask)
    got_area = G.area(got_mask)
    area_ratio = abs(got_area - ref_area) / ref_area if ref_area else 0.0

    alpha_mae = float(band_delta.mean()) if band_delta.size else 0.0
    alpha_max = float(band_delta.max()) if band_delta.size else 0.0

    failures = []
    if outside_strong > budget["outside_strong"]:
        failures.append(
            {
                "check": "outside_strong",
                "got": outside_strong,
                "budget": budget["outside_strong"],
            }
        )
    if alpha_mae > budget["alpha_mae"]:
        failures.append(
            {"check": "band_alpha_mae", "got": round(alpha_mae, 3), "budget": budget["alpha_mae"]}
        )
    if area_ratio > budget["area_ratio"]:
        failures.append(
            {
                "check": "area_ratio",
                "got": round(area_ratio, 4),
                "budget": budget["area_ratio"],
            }
        )

    return {
        "gate": "aa",
        "family": family,
        "passed": not failures,
        "failures": failures,
        "measurements": {
            "band_pixels": int(band.sum()),
            "outside_pixels": int(outside.sum()),
            "band_alpha_mae": round(alpha_mae, 3),
            "band_alpha_max": alpha_max,
            "outside_strong": outside_strong,
            "area_ratio": round(area_ratio, 4),
            "budget": budget,
        },
    }
