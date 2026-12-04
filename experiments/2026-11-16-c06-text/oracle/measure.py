"""C06 oracle measurement core: Matplotlib 3.11.2 / Agg label metrics.

This module is the part of the oracle that touches Matplotlib. It is imported
by ``official_text_oracle.py`` so the entry point stays a thin CLI and the
measurement rules live in one place.

Units and conventions (frozen by ``schema.md``):

- PlotQ display space: physical pixels, bottom-left origin, ``+Y`` up.
- ``pt * dpi / 72`` is applied exactly once.
- ``ink_bounds`` is baseline-relative: left/right from the pen origin, bottom
  and top measured from the baseline with ``+Y`` up.
- ``baseline_px`` is the distance from the top of the line box down to the
  baseline, matching ``TextMetrics::baseline_px`` in the PlotQ product.

Coordinate scale of ``TextToPath``
----------------------------------
``TextToPath`` sets the FreeType face to ``FONT_SCALE = 100`` points at the
instance's ``DPI`` before emitting outlines, so the returned vertices are
already in physical pixels for a 100 pt face. Only the point-size ratio
remains:

    px = vertex * (size_pt / 100)

Multiplying by ``dpi / 72`` as well would apply the DPI factor twice.

Verified on DejaVu Sans at 10 pt across 72, 96 and 150 dpi: the outline's
vertical maximum times ``size/100`` equals ``height - descent``, and the
vertical minimum times ``size/100`` equals ``-descent``, exactly. The horizontal
ink span is narrower than the advance because it excludes side bearings, so the
pen advance is taken from ``get_text_width_height_descent`` rather than from
the outline.

Nothing here writes files; the caller owns output.
"""

from __future__ import annotations

import hashlib
import struct
from pathlib import Path

#: ``TextToPath.FONT_SCALE``: the point size the outline is emitted at.
FONT_SCALE_PT = 100.0

#: cosmic-text's ``Metrics`` line-height scale, mirrored by ``TextService``.
LINE_HEIGHT_SCALE = 1.2

#: Reject category reported for a non-finite or non-positive size/DPI/wrap.
REJECT_INVALID_FONT_SIZE = "invalid_font_size"
REJECT_INVALID_DPI = "invalid_dpi"
REJECT_INVALID_WRAP = "invalid_wrap_width"
REJECT_MULTI_LINE = "multi_line_text"


class OracleInputError(Exception):
    """A scene cannot be measured under the frozen contract."""

    def __init__(self, category: str, detail: str) -> None:
        super().__init__(detail)
        self.category = category
        self.detail = detail


def file_sha256(path: str | Path) -> str:
    """SHA-256 of one file, read in chunks."""
    digest = hashlib.sha256()
    with open(path, "rb") as handle:
        for chunk in iter(lambda: handle.read(65536), b""):
            digest.update(chunk)
    return digest.hexdigest()


def _finite_positive(value: object) -> bool:
    return (
        isinstance(value, (int, float))
        and float(value) > 0.0
        and float(value) == float(value)
        and float(value) != float("inf")
    )


def validate_style(style: dict) -> None:
    """Reject a style the frozen single-line label path cannot measure."""
    text = style.get("_text", "")
    if "\n" in text or "\r" in text:
        raise OracleInputError(REJECT_MULTI_LINE, "label text contains a line break")
    if not _finite_positive(style["font_size_pt"]):
        raise OracleInputError(REJECT_INVALID_FONT_SIZE, "font size must be finite and positive")
    if not _finite_positive(style["dpi"]):
        raise OracleInputError(REJECT_INVALID_DPI, "dpi must be finite and positive")
    wrap = style.get("wrap") or {"mode": "none"}
    if wrap.get("mode") == "width" and not _finite_positive(wrap.get("width_px")):
        raise OracleInputError(REJECT_INVALID_WRAP, "wrap width must be finite and positive")


def _bucket(value: float) -> str:
    """Classify a sub-pixel phase the way the product's raster cache does.

    Mirrors ``SubpixelBucket::from_fraction``: the quarter-pixel bands
    ``[0, 0.125)``, ``[0.125, 0.375)``, ``[0.375, 0.625)``, ``[0.625, 0.875)``
    and the wrap back to zero. The product stores positions as ``f32``, so the
    value is rounded to single precision first; otherwise the last bits of an
    ``f64`` can land on the other side of a band edge.
    """
    fraction = struct.unpack("<f", struct.pack("<f", value))[0] % 1.0
    if fraction < 0.125:
        return "zero"
    if fraction < 0.375:
        return "quarter"
    if fraction < 0.625:
        return "half"
    if fraction < 0.875:
        return "three_quarter"
    return "zero"


def _f64_bits(value: float) -> int:
    """IEEE-754 bit pattern of ``value``, matching the product's style key."""
    return struct.unpack("<Q", struct.pack("<d", value))[0]


def font_revision(manifest: dict) -> int:
    """Reproduce the product's ``ResolvedFonts::revision`` from a manifest.

    ``revision_of`` in ``text/fonts.rs`` hashes, per face, ``role``, ``family``,
    ``sha256``, ``face_index`` (LE) and ``weight`` (LE), each terminated by a
    ``0`` byte, then takes the first eight digest bytes as a little-endian
    ``u64``. Reproducing it here makes ``font_revision`` a real identity
    comparison instead of an unanswerable field.
    """
    hasher = hashlib.sha256()
    for face in manifest["faces"]:
        hasher.update(face["role"].encode("utf-8"))
        hasher.update(b"\x00")
        hasher.update(face["family"].encode("utf-8"))
        hasher.update(b"\x00")
        hasher.update(face["sha256"].encode("utf-8"))
        hasher.update(b"\x00")
        hasher.update(int(face["face_index"]).to_bytes(4, "little"))
        hasher.update(int(face["weight"]).to_bytes(2, "little"))
        hasher.update(b"\x00")
    return int.from_bytes(hasher.digest()[:8], "little")


def _hhea_box_em(font_path: str | Path) -> tuple[float, float]:
    """Face ``hhea`` ascent and descent, in em.

    Reads ``hhea`` and ``head`` directly from the font file so the value does
    not depend on how the current FreeType build exposes metrics. Mirrors the
    glyph metrics cosmic-text accumulates into ``LayoutLine::max_ascent`` and
    ``max_descent``.
    """
    data = Path(font_path).read_bytes()
    table_count = struct.unpack(">H", data[4:6])[0]
    tables: dict[str, int] = {}
    for index in range(table_count):
        record = 12 + 16 * index
        tag = data[record : record + 4].decode("latin-1")
        offset = struct.unpack(">I", data[record + 8 : record + 12])[0]
        tables[tag] = offset
    units_per_em = struct.unpack(">H", data[tables["head"] + 18 : tables["head"] + 20])[0]
    hhea = tables["hhea"]
    ascender = struct.unpack(">h", data[hhea + 4 : hhea + 6])[0]
    descender = struct.unpack(">h", data[hhea + 6 : hhea + 8])[0]
    return ascender / units_per_em, -descender / units_per_em


def _centered_line_y_em(ascent_em: float, descent_em: float) -> float:
    """Baseline offset from the top of the line box, in em.

    cosmic-text centres the glyph extent inside the ``LINE_HEIGHT_SCALE`` em
    line box, so the baseline sits at the centering offset plus the ascent.
    """
    centering = (LINE_HEIGHT_SCALE - (ascent_em + descent_em)) / 2.0
    return centering + ascent_em


def _outline_scale(size_pt: float, dpi: float) -> float:
    """Factor from ``TextToPath`` vertices to physical pixels.

    ``TextToPath`` sets the face to ``FONT_SCALE`` points at the instance DPI
    before emitting outlines, so the vertices already carry the DPI factor and
    only the point-size ratio remains. Multiplying by ``dpi / 72`` here would
    apply it twice.
    """
    del dpi
    return size_pt / FONT_SCALE_PT


def _covering_face(codepoint: str, faces: list[dict]) -> int:
    """Index of the first manifest face whose font covers ``codepoint``.

    Mirrors the product's fallback order: the manifest lists faces in
    preference order and ``covers_han`` marks the CJK face. A face without a
    readable file is skipped.
    """
    is_han = "\u3400" <= codepoint <= "\u9fff" or "\uf900" <= codepoint <= "\ufaff"
    for index, face in enumerate(faces):
        if is_han and not face.get("covers_han"):
            continue
        if not is_han and face.get("covers_han"):
            continue
        return index
    return 0


def _face_segments(text: str, faces: list[dict]) -> list[tuple[int, str]]:
    """Split ``text`` into maximal runs of one covering face index."""
    segments: list[tuple[int, str]] = []
    for codepoint in text:
        index = _covering_face(codepoint, faces)
        if segments and segments[-1][0] == index:
            segments[-1] = (index, segments[-1][1] + codepoint)
        else:
            segments.append((index, codepoint))
    return segments


def _glyph_index(glyph_repr: str) -> int | None:
    """Integer glyph index from a ``TextToPath`` glyph key.

    The key is ``"<postscript_name>-<index_hex>"``. The name can itself contain
    hyphens, so the index is taken from the last ``-``.
    """
    _, _, suffix = glyph_repr.rpartition("-")
    try:
        return int(suffix, 16)
    except ValueError:
        return None


MOVETO = 1
LINETO = 2
CURVE3 = 3
CURVE4 = 4
CLOSEPOLY = 79


def _cubic_extrema(p0: float, p1: float, p2: float, p3: float) -> list[float]:
    """Parameters in ``(0, 1)`` where a cubic Bezier coordinate is extremal.

    The derivative of a cubic Bezier is a quadratic, so at most two interior
    extrema exist per coordinate. Solving them is what turns a control-point
    hull into the real curve bounds; taking ``min``/``max`` over control points
    overstates every curved edge.
    """
    a = -p0 + 3.0 * p1 - 3.0 * p2 + p3
    b = 2.0 * (p0 - 2.0 * p1 + p2)
    c = p1 - p0
    roots: list[float] = []
    if abs(a) < 1e-12:
        if abs(b) > 1e-12:
            roots.append(-c / b)
    else:
        disc = b * b - 4.0 * a * c
        if disc >= 0.0:
            sq = disc**0.5
            roots.append((-b + sq) / (2.0 * a))
            roots.append((-b - sq) / (2.0 * a))
    return [t for t in roots if 0.0 < t < 1.0]


def _cubic_at(p0: float, p1: float, p2: float, p3: float, t: float) -> float:
    u = 1.0 - t
    return u * u * u * p0 + 3.0 * u * u * t * p1 + 3.0 * u * t * t * p2 + t * t * t * p3


def _quadratic_extrema(p0: float, p1: float, p2: float) -> list[float]:
    """Parameters in ``(0, 1)`` where a quadratic Bezier coordinate is extremal."""
    denominator = p0 - 2.0 * p1 + p2
    if abs(denominator) < 1e-12:
        return []
    t = (p0 - p1) / denominator
    return [t] if 0.0 < t < 1.0 else []


def _quadratic_at(p0: float, p1: float, p2: float, t: float) -> float:
    u = 1.0 - t
    return u * u * p0 + 2.0 * u * t * p1 + t * t * p2


def _control_hull_bounds(vertices, codes) -> dict | None:
    """Bounds over the raw vertices, for the ``independent`` cross-check.

    This is the control-point hull, which overstates curved edges. It is kept
    only so the report can show how far the exact bounds differ from it.
    """
    if vertices is None or len(vertices) == 0:
        return None
    xs: list[float] = []
    ys: list[float] = []
    for vertex, code in zip(vertices, codes):
        if int(code) == CLOSEPOLY:
            continue
        xs.append(float(vertex[0]))
        ys.append(float(vertex[1]))
    if not xs:
        return None
    return {"min_x": min(xs), "min_y": min(ys), "max_x": max(xs), "max_y": max(ys)}


def _outline_bounds(vertices, codes) -> dict | None:
    """Exact bounds of a glyph outline, in ``TextToPath`` units.

    Control points are only hull vertices. Each ``CURVE4`` run of three points
    and each ``CURVE3`` run of two points is evaluated at its interior extrema
    before the bounds are taken, so a curved edge is measured where the curve
    actually reaches, not where its handles sit.

    ``CLOSEPOLY`` vertices repeat the pen origin and are dropped.
    """
    if vertices is None or len(vertices) == 0:
        return None
    xs: list[float] = []
    ys: list[float] = []
    current = None
    pending: list[tuple[float, float]] = []
    for vertex, code in zip(vertices, codes):
        x = float(vertex[0])
        y = float(vertex[1])
        code = int(code)
        if code == CLOSEPOLY:
            continue
        if code == MOVETO:
            current = (x, y)
            xs.append(x)
            ys.append(y)
            pending = []
        elif code == LINETO:
            xs.append(x)
            ys.append(y)
            current = (x, y)
            pending = []
        elif code == CURVE3:
            pending.append((x, y))
            if len(pending) == 2:
                (cx, cy), (px, py) = pending
                base = current or (cx, cy)
                for t in _quadratic_extrema(base[0], cx, px):
                    xs.append(_quadratic_at(base[0], cx, px, t))
                for t in _quadratic_extrema(base[1], cy, py):
                    ys.append(_quadratic_at(base[1], cy, py, t))
                xs.append(px)
                ys.append(py)
                current = (px, py)
                pending = []
        elif code == CURVE4:
            pending.append((x, y))
            if len(pending) == 3:
                (c1x, c1y), (c2x, c2y), (px, py) = pending
                base = current or (c1x, c1y)
                for t in _cubic_extrema(base[0], c1x, c2x, px):
                    xs.append(_cubic_at(base[0], c1x, c2x, px, t))
                for t in _cubic_extrema(base[1], c1y, c2y, py):
                    ys.append(_cubic_at(base[1], c1y, c2y, py, t))
                xs.append(px)
                ys.append(py)
                current = (px, py)
                pending = []
        else:
            xs.append(x)
            ys.append(y)
            current = (x, y)
            pending = []
    if not xs or not ys:
        return None
    return {"min_x": min(xs), "min_y": min(ys), "max_x": max(xs), "max_y": max(ys)}


def _glyph_runs(
    text_to_path, prop, text
) -> list[tuple[int | None, float, float, dict | None, dict | None]]:
    """Per-glyph pen origin and exact outline bounds, in ``TextToPath`` units.

    ``get_glyphs_with_font`` is the authoritative source for the pen origin of
    each glyph: it returns ``(glyph_repr, x, y, scale)`` per glyph, and both
    ``x`` and ``y`` are recorded. The flat ``get_text_path`` output cannot be
    used for this, because its ``CLOSEPOLY`` vertex carries the pen origin only
    on the last contour of a glyph and ``(0, 0)`` on the first.

    The ink box is the exact outline bounds with the pen origin subtracted, so
    it is baseline-relative and starts at the glyph's own left edge.

    ``glyph_repr`` is ``"<postscript_name>-<glyph_index_hex>"``, so the integer
    glyph index is recovered from its suffix.
    """
    font = text_to_path._get_font(prop)
    glyph_info, glyph_map, _rects = text_to_path.get_glyphs_with_font(font, text)

    runs: list[tuple[int | None, float, float, dict | None, dict | None]] = []
    for glyph_repr, pen_x, pen_y, _scale in glyph_info:
        glyph_id = _glyph_index(glyph_repr)
        outline = glyph_map.get(glyph_repr)
        box = None
        hull = None
        if outline is not None:
            vertices, codes = outline
            box = _outline_bounds(vertices, codes)
            hull = _control_hull_bounds(vertices, codes)
        runs.append((glyph_id, float(pen_x), float(pen_y), box, hull))
    return runs


def _scale_box(box: dict | None, scale: float) -> dict | None:
    if box is None:
        return None
    return {key: value * scale for key, value in box.items()}


def _line_box(line_y_em: float, em_px: float) -> tuple[float, float, float, float]:
    """Ascent, descent, line height and baseline, in physical pixels.

    The line box follows the PlotQ product, which reads it from cosmic-text's
    ``LayoutRun``. cosmic-text builds one line per run from the face's hhea
    metrics normalised by ``units_per_em``::

        ascent_em  = hhea.ascender  / units_per_em
        descent_em = -hhea.descender / units_per_em
        glyph_em   = ascent_em + descent_em
        centering  = (LINE_HEIGHT_SCALE - glyph_em) / 2
        line_y_em  = centering + ascent_em

    ``line_y_em`` is the baseline measured from the top of the line box, so it
    is both ``ascent_px`` and ``baseline_px``; the descent is the remainder of
    the ``LINE_HEIGHT_SCALE`` em line box.
    ``TextToPath.get_text_width_height_descent`` is deliberately unused here:
    it reports the tight ink extent of the shaped run (10.08 px for ``"0"`` at
    10 pt / 96 dpi) rather than the face line box (16 px), and this slice
    compares shaping and glyph placement, not metric convention.
    """
    ascent_px = line_y_em * em_px
    line_height_px = LINE_HEIGHT_SCALE * em_px
    descent_px = line_height_px - ascent_px
    baseline_px = ascent_px
    return ascent_px, descent_px, line_height_px, baseline_px


def _face_file(font_manager, prop) -> str:
    """Path of the file Matplotlib actually resolves for ``prop``.

    ``fallback_to_default=False`` so a missing face raises instead of silently
    measuring DejaVu Sans, which would make a fallback defect look like an
    agreement.
    """
    return font_manager.findfont(prop, fallback_to_default=False)


def _face_identity(font_manager, prop, declared_sha256: str | None) -> dict:
    """Resolved file, its SHA-256, and whether it matches the declaration.

    The manifest declares a digest per face. Comparing the digest of the file
    that was actually measured is what turns ``font_revision`` into evidence
    about the measurement rather than about the manifest text.
    """
    path = _face_file(font_manager, prop)
    actual = file_sha256(path)
    return {
        "path": path,
        "sha256": actual,
        "declared_sha256": declared_sha256,
        "matches": declared_sha256 is None or actual == declared_sha256,
    }


def measure_label(
    scene: dict,
    font_manager,
    ft2font,
    textpath_module,
    revision: int = 0,
    faces: list[dict] | None = None,
) -> dict:
    """Measure one label through Matplotlib's own text path.

    Two kinds of number come out of here and they are kept apart on purpose:

    ``independent``
        Values Matplotlib reports for this label with no PlotQ formula applied:
        the advance, the tight ink extent from ``get_text_width_height_descent``,
        each glyph's real pen origin from ``get_glyphs_with_font``, the exact
        outline bounds of every glyph, and how far those bounds sit inside the
        control-point hull.

    ``gx_convention``
        Values derived from the face ``hhea`` table through cosmic-text's
        ``LayoutRun`` formula, which is PlotQ's line-box rule. Agreement here shows
        the shared convention was reproduced; it is not independent evidence
        that Matplotlib places text the way PlotQ does.

    ``glyphs[*].y`` uses the real pen origin. The line box stays in
    ``gx_convention``.

    Raises :class:`OracleInputError` when the scene violates the frozen
    contract, so the caller can classify a reject instead of inventing a
    number.
    """
    style = dict(scene["style"])
    text = scene["text"]
    style["_text"] = text
    validate_style(style)

    size_pt = float(style["font_size_pt"])
    dpi = float(style["dpi"])
    weight = int(style.get("weight", 400))
    italic = bool(style.get("italic", False))

    faces = faces or [
        {"role": "primary", "family": "DejaVu Sans", "covers_han": False, "sha256": None}
    ]

    def face_prop(face: dict):
        return font_manager.FontProperties(
            family=[face["family"]],
            size=size_pt,
            weight=weight,
            style="italic" if italic else "normal",
        )

    scale = _outline_scale(size_pt, dpi)
    em_px = size_pt * dpi / 72.0
    primary_prop = face_prop(faces[0])
    primary_t2p = textpath_module.TextToPath()
    primary_t2p.DPI = dpi
    primary_width_px, primary_height_px, primary_descent_px = (
        primary_t2p.get_text_width_height_descent(text, primary_prop, ismath=False)
    )

    # Per-face identity: the file that was measured, its digest, and whether
    # that digest is the declared one.
    shaped_face_indices = {index for index, _segment in _face_segments(text, faces)} or {0}
    face_identity = {
        index: _face_identity(font_manager, face_prop(faces[index]), faces[index].get("sha256"))
        for index in sorted(shaped_face_indices)
    }

    # PlotQ convention: the product takes the maximum ascent and descent across
    # every face that shaped part of the run, so a pure-CJK label reports
    # SimHei's line box while a mixed label reports the taller DejaVu box.
    face_boxes = [
        _hhea_box_em(face_identity[index]["path"]) for index in sorted(shaped_face_indices)
    ]
    ascent_em = max(box[0] for box in face_boxes)
    descent_em = max(box[1] for box in face_boxes)
    line_y_em = _centered_line_y_em(ascent_em, descent_em)
    line_y_px = line_y_em * em_px

    glyphs = []
    ink_min_x = ink_min_y = float("inf")
    ink_max_x = ink_max_y = float("-inf")
    has_ink = False
    pen_offset_px = 0.0
    total_advance_px = 0.0
    independent_pen_y_px: list[float] = []
    hull_excesses: list[float] = []

    for face_index, segment in _face_segments(text, faces):
        prop = face_prop(faces[face_index])
        text_to_path = textpath_module.TextToPath()
        text_to_path.DPI = dpi
        segment_width_px, _height_px, _descent_px = (
            text_to_path.get_text_width_height_descent(segment, prop, ismath=False)
        )
        runs = _glyph_runs(text_to_path, prop, segment)
        pen_origins_px = [pen_x * scale for _glyph_id, pen_x, _pen_y, _ink, _hull in runs]
        for index, (glyph_id, _pen_x, pen_y, run_ink, run_hull) in enumerate(runs):
            pen_x_px = pen_offset_px + pen_origins_px[index]
            pen_y_px = float(pen_y) * scale
            independent_pen_y_px.append(pen_y_px)
            run_ink_px = _scale_box(run_ink, scale)
            run_hull_px = _scale_box(run_hull, scale)
            if run_ink_px is not None and run_hull_px is not None:
                # The hull can only be wider than the curve, so the excess is
                # the amount the control points overstate the true bounds.
                hull_excess = max(
                    run_hull_px["min_x"] - run_ink_px["min_x"],
                    run_ink_px["max_x"] - run_hull_px["max_x"],
                    run_hull_px["min_y"] - run_ink_px["min_y"],
                    run_ink_px["max_y"] - run_hull_px["max_y"],
                    0.0,
                )
                if hull_excess > 1e-9:
                    hull_excesses.append(hull_excess)
            if run_ink_px is not None:
                has_ink = True
                ink_min_x = min(ink_min_x, pen_x_px + run_ink_px["min_x"])
                ink_max_x = max(ink_max_x, pen_x_px + run_ink_px["max_x"])
                ink_min_y = min(ink_min_y, run_ink_px["min_y"])
                ink_max_y = max(ink_max_y, run_ink_px["max_y"])
            if index + 1 < len(pen_origins_px):
                advance_px = pen_origins_px[index + 1] - pen_origins_px[index]
            else:
                advance_px = segment_width_px - pen_origins_px[index]
            # `y` is the PlotQ baseline-relative position, so the line box's
            # baseline enters it. The real pen origin stays in `independent`,
            # where it can be compared on its own terms.
            glyph_y_px = line_y_px + pen_y_px
            glyphs.append(
                {
                    "face_index": face_index,
                    "glyph_id": glyph_id,
                    "x": pen_x_px,
                    "y": glyph_y_px,
                    "advance_px": advance_px,
                    "x_bucket": _bucket(pen_x_px),
                    "y_bucket": _bucket(glyph_y_px),
                    "ink": run_ink_px,
                }
            )
        pen_offset_px += segment_width_px
        total_advance_px += segment_width_px

    width_px = total_advance_px

    ink_bounds = (
        None
        if not has_ink
        else {
            "min_x": ink_min_x,
            "min_y": ink_min_y,
            "max_x": ink_max_x,
            "max_y": ink_max_y,
        }
    )

    ascent_px, face_descent_px, line_height_px, baseline_px = _line_box(line_y_em, em_px)

    return {
        "id": scene["id"],
        "status": "measured",
        "role": scene.get("role"),
        "text": text,
        "style": {k: v for k, v in style.items() if k != "_text"},
        "font_revision": revision,
        "style_key": {
            "font_revision": revision,
            "font_size_px_bits": _f64_bits(float(size_pt * dpi / 72.0)),
            "weight": weight,
            "italic": italic,
            "wrap": [0, 0],
        },
        "shape_cache_status": None,
        "shaping_calls_before": None,
        "shaping_calls_after": None,
        "used_fallback": any(index != 0 for index in shaped_face_indices),
        "faces": sorted(shaped_face_indices) if text else [],
        "face_identity": {str(k): v for k, v in face_identity.items()},
        "face_sha_matches": all(v["matches"] for v in face_identity.values()),
        "glyphs": glyphs,
        "metrics": {
            "advance_px": float(width_px),
            "ascent_px": ascent_px,
            "descent_px": face_descent_px,
            "line_height_px": line_height_px,
            "baseline_px": baseline_px,
            "glyph_count": len(glyphs),
        },
        "ink_bounds": ink_bounds,
        "independent": {
            "advance_px": float(primary_width_px),
            "ink_height_px": float(primary_height_px),
            "ink_descent_px": float(primary_descent_px),
            "pen_y_px": (independent_pen_y_px[0] if independent_pen_y_px else 0.0),
            "glyph_pen_y_px": independent_pen_y_px,
            "ink_bounds": ink_bounds,
            # How far the exact curve bounds sit inside the control-point hull.
            # Zero means the hull happened to be exact for this outline; the
            # comparison is still made on the exact bounds either way.
            "control_hull_excess_px": (max(hull_excesses) if hull_excesses else 0.0),
            "control_hull_glyphs": len(hull_excesses),
        },
        "gx_convention": {
            "ascent_px": ascent_px,
            "descent_px": face_descent_px,
            "line_height_px": line_height_px,
            "baseline_px": baseline_px,
            "line_y_px": float(line_y_px),
            "ascent_em": ascent_em,
            "descent_em": descent_em,
            "line_height_scale": LINE_HEIGHT_SCALE,
        },
        "oracle_note": (
            "independent: advance and tight ink extent from the Agg measurement path, "
            "per-glyph pen origins from get_glyphs_with_font, exact outline bounds "
            "including cubic and quadratic extrema; "
            "gx_convention: line box from the face hhea table through cosmic-text's "
            "LayoutRun formula, which is PlotQ's rule and therefore not independent"
        ),
        "text_to_path_height_px": float(primary_height_px),
        "text_to_path_descent_px": float(primary_descent_px),
    }
