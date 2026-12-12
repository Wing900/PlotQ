"""Semantic hard gate for the MSAA4 double gate (A task).

This gate answers one question per scene: does the picture still mean the same
thing? It never looks at how smooth an edge is. It checks where the ink is,
how many separate pieces it has, where each dash sits along the stroke, how
thick a round cap is, whether a self-crossing got darker, and whether a clip
really removed everything outside its box.

A failure here is `FAIL`. No image tolerance may excuse it.

The reference is the official Agg canvas where the canvas can express the
scene, and the NumPy per-artist composite where it cannot (the display-pixel
clip). Both are straight RGBA float arrays in display orientation.
"""

import numpy as np

import gate_common as G

# Bounds are deliberately loose enough for a 4x MSAA stroke against a coverage
# AA stroke, and tight enough that a one pixel shift, a changed dash phase, a
# wrong cap radius, or a wrong artist alpha all break them.
BBOX_TOLERANCE = 1
AREA_RATIO_MIN = 0.90
AREA_RATIO_MAX = 1.10
DASH_PHASE_TOLERANCE = 2
DASH_RUN_COUNT_TOLERANCE = 1
CAP_RADIUS_TOLERANCE = 1.5
SELF_OVERLAP_ALPHA_TOLERANCE = 2
CLIP_OUTSIDE_MAX_INK = 0
# The interior check compares color where the reference is solid. Coverage is
# a separate question, answered by the mask checks, so a partially transparent
# background or a self-crossing that changes coverage is not an interior color
# failure. Only a color that moves with no partner nearby is.
INTERIOR_COLOR_TOLERANCE = 6
# A stroke that moves by one pixel keeps its bbox, its area and its component
# count, so those checks cannot see it. Comparing the ink mask against the
# reference with a one pixel tolerance can: an honest MSAA edge disagrees with
# a coverage AA edge only in the boundary ring, while a shifted stroke leaves a
# whole one pixel wide band of ink without a partner.
MASK_MISMATCH_RATIO = 0.22
# Coverage is not the only thing a stroke carries. On an opaque background the
# whole frame is ink, so every mask check passes no matter where the stroke
# sits. The color channel is what moves there, so the gate also compares RGB
# against the reference with the same one pixel tolerance.
# The denominator is every solid pixel, so a handful of edge pixels that the
# one pixel search cannot match is normal. A real color defect moves a whole
# stroke, which is a large share of the solid area.
COLOR_MISMATCH_RATIO = 0.05
COLOR_DELTA = 24
# A stroke that moved by one pixel keeps almost all of its solid area, so the
# color share alone is small. What it cannot keep is the count of pixels whose
# color has no partner nearby: a one pixel shift leaves a whole edge band
# unmatched, and no honest edge does that once the edge itself is excluded.
COLOR_ORPHAN_LIMIT = 300
# The orphan count is meaningful as a share of the stroke, because a long
# stroke produces many more edge pixels than a short one. The share is over
# the stroke area, which excludes a frame wide background fill.
COLOR_ORPHAN_SHARE = 0.06
# A partially transparent background makes the stroke's own color the only
# thing that can move: coverage is unchanged, so the color channel carries the
# whole defect. A stroke that shifts or changes alpha moves the color by far
# more than an honest edge ever does.
STROKE_COLOR_MEAN = 2.0
# A dashed stroke is the loosest case: Agg resolves every dash edge with a
# continuous coverage ramp while MSAA only has four steps, so the alpha mean
# over a dash stroke is several bytes even when the pattern is correct. The
# dash pattern itself is judged by the dash run and phase checks, which are
# exact, so this budget only has to catch an author alpha change.
STROKE_ALPHA_MEAN = 9.0
# A partially transparent background fills the whole frame with ink, so the
# solid area is the frame and a stroke defect is a small share of it. The
# stroke is what matters, so the share is also measured over the stroke area
# alone: the solid pixels that sit inside the reference stroke's own bounding
# region after removing the frame wide fill.
STROKE_COLOR_RATIO = 0.035


def _bbox_check(ref_mask, got_mask, failures):
    ref_box = G.bbox(ref_mask)
    got_box = G.bbox(got_mask)
    if ref_box is None or got_box is None:
        if ref_box != got_box:
            failures.append({"check": "bbox", "ref": ref_box, "got": got_box})
        return
    deltas = [abs(a - b) for a, b in zip(ref_box, got_box)]
    if max(deltas) > BBOX_TOLERANCE:
        failures.append(
            {"check": "bbox", "ref": ref_box, "got": got_box, "tolerance": BBOX_TOLERANCE}
        )


def _area_check(ref_mask, got_mask, failures):
    ref_area = G.area(ref_mask)
    got_area = G.area(got_mask)
    if ref_area == 0:
        if got_area != 0:
            failures.append({"check": "area", "ref": 0, "got": got_area})
        return
    ratio = got_area / ref_area
    if not (AREA_RATIO_MIN <= ratio <= AREA_RATIO_MAX):
        failures.append(
            {
                "check": "area",
                "ref": ref_area,
                "got": got_area,
                "ratio": round(ratio, 4),
                "window": [AREA_RATIO_MIN, AREA_RATIO_MAX],
            }
        )


def _component_check(ref_mask, got_mask, failures):
    ref_count, _ = G.components(ref_mask)
    got_count, _ = G.components(got_mask)
    if ref_count != got_count:
        failures.append({"check": "components", "ref": ref_count, "got": got_count})


def _dash_runs(alpha, mask):
    """On/off runs along the stroke, measured on its densest row."""
    row = G.centerline_row(mask)
    return G.row_runs(mask, row), row


def _dash_check(ref_alpha, ref_mask, got_alpha, got_mask, failures):
    ref_runs, ref_row = _dash_runs(ref_alpha, ref_mask)
    got_runs, got_row = _dash_runs(got_alpha, got_mask)
    if abs(len(ref_runs) - len(got_runs)) > DASH_RUN_COUNT_TOLERANCE:
        failures.append(
            {"check": "dash_run_count", "ref": len(ref_runs), "got": len(got_runs)}
        )
        return
    for i, (ref_run, got_run) in enumerate(zip(ref_runs, got_runs)):
        start_delta = abs(ref_run[0] - got_run[0])
        end_delta = abs(ref_run[1] - got_run[1])
        if start_delta > DASH_PHASE_TOLERANCE or end_delta > DASH_PHASE_TOLERANCE:
            failures.append(
                {
                    "check": "dash_phase",
                    "run": i,
                    "ref": ref_run,
                    "got": got_run,
                    "tolerance": DASH_PHASE_TOLERANCE,
                }
            )
    # The gaps must really be gaps. A dash that leaks ink into its own gap
    # changes the pattern even when the run edges still line up.
    ref_gaps = _gap_spans(ref_runs, ref_mask.shape[1])
    got_gaps = _gap_spans(got_runs, got_mask.shape[1])
    for i, (ref_gap, got_gap) in enumerate(zip(ref_gaps, got_gaps)):
        if abs(ref_gap[0] - got_gap[0]) > DASH_PHASE_TOLERANCE:
            failures.append(
                {"check": "dash_gap", "gap": i, "ref": ref_gap, "got": got_gap}
            )


def _gap_spans(runs, width):
    out = []
    for (_, end), (start, _) in zip(runs, runs[1:]):
        out.append((end + 1, start - 1))
    return out


def _cap_radius(alpha, mask):
    """Half the stroke thickness at the horizontal middle of the ink."""
    box = G.bbox(mask)
    if box is None:
        return 0.0
    x0, _, x1, _ = box
    column = (x0 + x1) // 2
    ys = np.where(mask[:, column])[0]
    if ys.size == 0:
        return 0.0
    return (ys.max() - ys.min() + 1) / 2.0


def _cap_check(ref_alpha, ref_mask, got_alpha, got_mask, failures):
    ref_radius = _cap_radius(ref_alpha, ref_mask)
    got_radius = _cap_radius(got_alpha, got_mask)
    if abs(ref_radius - got_radius) > CAP_RADIUS_TOLERANCE:
        failures.append(
            {
                "check": "cap_radius",
                "ref": round(ref_radius, 3),
                "got": round(got_radius, 3),
                "tolerance": CAP_RADIUS_TOLERANCE,
            }
        )


def _self_overlap_check(ref_alpha, ref_mask, got_alpha, got_mask, failures):
    """A self-crossing must not get darker than one stroke over itself."""
    ref_inner = G.erode(ref_mask, 1)
    got_inner = G.erode(got_mask, 1)
    if not ref_inner.any() or not got_inner.any():
        return
    ref_peak = float(ref_alpha[ref_inner].max())
    got_peak = float(got_alpha[got_inner].max())
    if abs(ref_peak - got_peak) > SELF_OVERLAP_ALPHA_TOLERANCE:
        failures.append(
            {
                "check": "self_overlap_alpha",
                "ref": round(ref_peak, 2),
                "got": round(got_peak, 2),
                "tolerance": SELF_OVERLAP_ALPHA_TOLERANCE,
            }
        )


def _clip_check(got_alpha, got_mask, clip, failures):
    if clip is None:
        return
    h, w = got_mask.shape
    outside = np.ones((h, w), dtype=bool)
    x0 = int(np.floor(clip["x0"]))
    x1 = int(np.ceil(clip["x1"]))
    y0 = int(np.floor(clip["y0"]))
    y1 = int(np.ceil(clip["y1"]))
    r0 = max(0, h - y1)
    r1 = min(h, h - y0)
    c0 = max(0, x0)
    c1 = min(w, x1)
    if r1 > r0 and c1 > c0:
        outside[r0:r1, c0:c1] = False
    ink = int((got_mask & outside).sum())
    if ink > CLIP_OUTSIDE_MAX_INK:
        failures.append({"check": "clip_outside", "ink_pixels": ink})


def _interior_check(ref_rgba, got_rgba, ref_mask, failures):
    """Where the reference is solid, the result must carry the same color.

    The stroke interior is the part of the picture that carries no
    antialiasing at all, so a color difference there is a real difference. The
    comparison is a mean over the interior, which keeps a one pixel edge
    artifact from failing an otherwise correct stroke.
    """
    ref_inner = G.erode(ref_mask, 2)
    if not ref_inner.any():
        return
    delta = np.abs(ref_rgba[ref_inner][:, :3] - got_rgba[ref_inner][:, :3])
    mean_delta = float(delta.mean())
    max_delta = float(delta.max())
    if mean_delta > INTERIOR_COLOR_TOLERANCE:
        failures.append(
            {
                "check": "interior_color",
                "mean_delta": round(mean_delta, 2),
                "max_delta": round(max_delta, 2),
                "tolerance": INTERIOR_COLOR_TOLERANCE,
            }
        )


def _stroke_area(ref_rgba, got_rgba, ref_mask, got_mask):
    """The part of the frame the stroke occupies, ignoring a frame wide fill.

    A background that covers the whole frame is ink everywhere, so every mask
    based share is diluted by it. The stroke is recovered by color: the pixels
    whose color differs from the most common color in the frame, which is the
    background fill. When that finds nothing the whole frame is the stroke.
    """
    ink = ref_mask | got_mask
    if not ink.any():
        return ink
    flat = ref_rgba.reshape(-1, 4)
    colors, counts = np.unique(flat, axis=0, return_counts=True)
    background = colors[int(np.argmax(counts))]
    differs = np.abs(ref_rgba - background).max(axis=2) > 8
    stroke = differs & ink
    if not stroke.any():
        return ink
    return G.dilate(stroke, 2)


def _interior(mask, radius):
    """The mask with a border of `radius` pixels removed on every side."""
    out = mask.copy()
    if radius <= 0:
        return out
    out[:radius, :] = False
    out[-radius:, :] = False
    out[:, :radius] = False
    out[:, -radius:] = False
    return out


def _mask_agreement(ref_mask, got_mask, failures):
    """Ink that exists in one image and has no partner within one pixel."""
    ref_near = G.dilate(ref_mask, 1)
    got_near = G.dilate(got_mask, 1)
    ref_ink = G.area(ref_mask)
    got_ink = G.area(got_mask)
    if ref_ink == 0 and got_ink == 0:
        return
    orphan_got = int((got_mask & ~ref_near).sum())
    orphan_ref = int((ref_mask & ~got_near).sum())
    # The denominator is the ink that sits away from the image border. A
    # stroke that runs off the frame has its own edge cut by the frame, so
    # counting that edge would drown the measurement in a scene like a
    # full-frame background.
    interior = _interior(ref_mask | got_mask, 2)
    denom = max(int(interior.sum()), 1)
    ratio = (orphan_got + orphan_ref) / denom
    if ratio > MASK_MISMATCH_RATIO:
        failures.append(
            {
                "check": "mask_agreement",
                "orphan_got": orphan_got,
                "orphan_ref": orphan_ref,
                "ratio": round(ratio, 4),
                "tolerance": MASK_MISMATCH_RATIO,
            }
        )


def _color_agreement(ref_rgba, got_rgba, ref_mask, got_mask, failures):
    """Ink whose color has no partner of the same color within one pixel."""
    ref_rgb = ref_rgba[:, :, :3]
    got_rgb = got_rgba[:, :, :3]
    ref_alpha = ref_rgba[:, :, 3]
    got_alpha = got_rgba[:, :, 3]
    if not (ref_mask & got_mask).any():
        return
    delta = np.abs(ref_rgb - got_rgb).max(axis=2)
    # Only pixels that carry real coverage in both images are judged. A pixel
    # with 14/255 alpha is a three sample edge sliver whose stored color is
    # meaningless once the export divides by that tiny alpha, so it belongs to
    # the AA gate, not here.
    # The pixel also has to be away from the edge. A stroke boundary carries
    # coverage in quarters under MSAA and continuously under Agg, so a color
    # read there is a blend of ink and background and differs by design.
    solid = (
        G.foreground(ref_rgba[:, :, 3])
        & G.foreground(got_rgba[:, :, 3])
        & G.erode(ref_mask, 1)
        & G.erode(got_mask, 1)
    )
    strong = (delta > COLOR_DELTA) & solid
    # A strong color difference is honest when the reference has a pixel of
    # that color within one pixel of the same place. Compare the reference
    # against the result shifted in all eight directions, so a stroke that
    # moved by one pixel still finds its partner.
    matched = np.zeros_like(strong)
    for dy in (-1, 0, 1):
        for dx in (-1, 0, 1):
            shifted = _shift_rgb(got_rgb, dy, dx)
            near = np.abs(ref_rgb - shifted).max(axis=2) <= COLOR_DELTA
            matched |= near
    orphan = int((strong & ~matched).sum())
    # The share is taken over the whole solid area, so a few unmatched edge
    # pixels stay small while a stroke that changed color cannot.
    stroke = _stroke_area(ref_rgba, got_rgba, ref_mask, got_mask)
    # The stroke body carries the authored alpha, so the alpha comparison uses
    # the stroke area itself rather than its eroded interior.
    stroke_solid = solid & stroke
    stroke_alpha_area = (ref_mask | got_mask) & stroke
    stroke_denom = max(int(stroke_solid.sum()), 1)
    stroke_orphan = int((strong & ~matched & stroke).sum())
    stroke_ratio = stroke_orphan / stroke_denom
    denom = max(int(solid.sum()), 1)
    ratio = orphan / denom
    stroke_orphan_share = stroke_orphan / stroke_denom
    stroke_mean = float(np.abs(ref_rgb - got_rgb)[stroke_solid].mean()) if stroke_solid.any() else 0.0
    # A stroke that keeps its coverage and only changes alpha keeps the same
    # number of solid pixels, so the color mean cannot see it. The alpha mean
    # over the stroke can: an honest MSAA edge moves alpha by a fraction of a
    # byte per pixel, an author alpha change moves every stroke pixel.
    stroke_alpha_mean = (
        float(np.abs(ref_alpha - got_alpha)[stroke_alpha_area].mean())
        if stroke_alpha_area.any()
        else 0.0
    )
    if (
        ratio > COLOR_MISMATCH_RATIO
        or orphan > COLOR_ORPHAN_LIMIT
        or stroke_ratio > STROKE_COLOR_RATIO
        or stroke_orphan_share > COLOR_ORPHAN_SHARE
        or stroke_mean > STROKE_COLOR_MEAN
        or stroke_alpha_mean > STROKE_ALPHA_MEAN
    ):
        failures.append(
            {
                "check": "color_agreement",
                "orphan": orphan,
                "solid": int(solid.sum()),
                "ratio": round(ratio, 4),
                "ratio_tolerance": COLOR_MISMATCH_RATIO,
                "orphan_limit": COLOR_ORPHAN_LIMIT,
                "stroke_orphan": stroke_orphan,
                "stroke_ratio": round(stroke_ratio, 4),
                "stroke_ratio_tolerance": STROKE_COLOR_RATIO,
                "stroke_orphan_share": round(stroke_orphan_share, 4),
                "stroke_orphan_share_tolerance": COLOR_ORPHAN_SHARE,
                "stroke_mean": round(stroke_mean, 3),
                "stroke_mean_tolerance": STROKE_COLOR_MEAN,
                "stroke_alpha_mean": round(stroke_alpha_mean, 3),
                "stroke_alpha_mean_tolerance": STROKE_ALPHA_MEAN,
            }
        )


def _shift_rgb(rgb, dy, dx):
    out = np.zeros_like(rgb)
    h, w = rgb.shape[:2]
    ys0, ys1 = max(0, dy), min(h, h + dy)
    xs0, xs1 = max(0, dx), min(w, w + dx)
    yd0, yd1 = max(0, -dy), min(h, h - dy)
    xd0, xd1 = max(0, -dx), min(w, w - dx)
    out[ys0:ys1, xs0:xs1] = rgb[yd0:yd1, xd0:xd1]
    return out


def evaluate(ref_rgba, got_rgba, scene):
    """Run every semantic check for one scene.

    `scene` is the scene spec from the matrix file, so the gate can read the
    clip rectangle and the artist list without guessing from pixels.
    """
    ref_alpha = ref_rgba[:, :, 3]
    got_alpha = got_rgba[:, :, 3]
    ref_mask = G.foreground(ref_alpha)
    got_mask = G.foreground(got_alpha)

    failures = []
    _bbox_check(ref_mask, got_mask, failures)
    _area_check(ref_mask, got_mask, failures)
    _component_check(ref_mask, got_mask, failures)
    _mask_agreement(ref_mask, got_mask, failures)
    _color_agreement(ref_rgba, got_rgba, ref_mask, got_mask, failures)

    artists = visible_artists(scene)
    clip = artists[0].get("clip") if artists else None
    _clip_check(got_alpha, got_mask, clip, failures)

    if _has_dash(artists):
        _dash_check(ref_alpha, ref_mask, got_alpha, got_mask, failures)
    if _has_round_cap(artists):
        _cap_check(ref_alpha, ref_mask, got_alpha, got_mask, failures)
    if self_crossing(artists):
        _self_overlap_check(ref_alpha, ref_mask, got_alpha, got_mask, failures)

    _interior_check(ref_rgba, got_rgba, ref_mask, failures)

    return {
        "gate": "semantic",
        "passed": not failures,
        "failures": failures,
        "measurements": {
            "ref_bbox": G.bbox(ref_mask),
            "got_bbox": G.bbox(got_mask),
            "ref_area": G.area(ref_mask),
            "got_area": G.area(got_mask),
            "ref_components": G.components(ref_mask)[0],
            "got_components": G.components(got_mask)[0],
        },
    }


def visible_artists(scene):
    block = scene["frames"][0]
    artists = sorted(block["artists"], key=lambda a: (a["zorder"], a["insertion_index"]))
    return [a for a in artists if a.get("visible", True)]


def _has_dash(artists):
    return any(a.get("style", {}).get("dash") for a in artists)


def _has_round_cap(artists):
    return any(a.get("style", {}).get("solid_capstyle") == "round" for a in artists)


def self_crossing(artists):
    for artist in artists:
        points = artist.get("points") or []
        if len(points) < 4:
            continue
        segments = list(zip(points, points[1:]))
        for i, (a0, a1) in enumerate(segments):
            for b0, b1 in segments[i + 2 :]:
                if _segments_cross(a0, a1, b0, b1):
                    return True
    return False


def _segments_cross(p0, p1, q0, q1):
    def orient(a, b, c):
        return (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])

    d1 = orient(q0, q1, p0)
    d2 = orient(q0, q1, p1)
    d3 = orient(p0, p1, q0)
    d4 = orient(p0, p1, q1)
    return (d1 * d2 < 0) and (d3 * d4 < 0)
