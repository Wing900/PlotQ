#!/usr/bin/env python3
"""Static consistency check for ``scenes/image-scenes.json``.

This script reads the neutral scene file and nothing else. It recomputes the
draw order and the integer scissor rectangle for every slot with the published
Agg rule, then compares them with the ``expected`` block an operator will
compare images against. It also checks that every ROI lies inside its frame and
that every negative control names a real ROI and real slots.

It renders nothing, imports no product code, opens no image and writes no
evidence. Run it after editing the scene file so an arithmetic typo cannot turn
into a false image mismatch later:

    python reference/check_scenes.py scenes/image-scenes.json

Exit code 0 means the file is internally consistent. It is not a pass, a
measurement or an acceptance result.

Scissor rule (Agg parity, ``RendererAgg::set_clipbox`` plus
``agg::rect_base::normalize``):

    left   = floor(clamp(min_x, 0, width)  + 0.5)
    right  = floor(clamp(max_x, 0, width)  + 0.5)
    top    = floor(clamp(height - max_y, 0, height) + 0.5)
    bottom = floor(clamp(height - min_y, 0, height) + 0.5)
    empty when right <= left or bottom <= top
"""

from __future__ import annotations

import json
import math
import sys
from pathlib import Path

ORDER_MUTATIONS = {
    "order_grouped_by_kind",
    "order_reverse_ties",
    "order_insertion_only",
    "order_slot_only",
}
COMPOSITE_SCHEMA = "gx.c04.composite_image_scenes/1"
OTHER_MUTATIONS = {
    "clip_override",
    "unclip_slots",
    "zip_clip_table_unfiltered",
    "expand_clips",
    "frame_replacement",
    "duplicate_blend",
    "missing_clear",
}


def round_edge(value: float) -> int:
    return math.floor(value + 0.5)


def scissor(rect: dict, width: int, height: int) -> list[int] | None:
    # ClipRect::from_display_pixels normalises reversed edges by swapping each
    # axis, the same operation as agg::rect_base::normalize.
    x0, x1 = sorted((float(rect["x0"]), float(rect["x1"])))
    y0, y1 = sorted((float(rect["y0"]), float(rect["y1"])))
    left = round_edge(min(max(x0, 0.0), float(width)))
    right = round_edge(min(max(x1, 0.0), float(width)))
    top = round_edge(min(max(float(height) - y1, 0.0), float(height)))
    bottom = round_edge(min(max(float(height) - y0, 0.0), float(height)))
    if right <= left or bottom <= top:
        return None
    return [left, top, right - left, bottom - top]


def sorted_artists(artists: list[dict]) -> list[dict]:
    return sorted(artists, key=lambda a: (a["zorder"], a["insertion_index"], a["slot"]))


def check_scene(scene: dict, problems: list[str], composite: bool = False) -> int:
    where = scene["name"]
    frame = scene["frame"]
    width = int(frame["width"])
    height = int(frame["height"])

    if scene.get("image", True):
        for key in ("width", "height", "dpi", "sample_count", "background"):
            if key not in frame:
                problems.append(f"{where}: frame is missing {key}")

    images = 0
    frames = scene.get("frames", [])
    if frames and scene.get("image", True):
        images += len(frames)

    for index, block in enumerate(frames):
        label = f"{where}/frame-{index}"
        artists = block.get("artists", [])
        if not artists and not composite:
            problems.append(f"{label}: no artists")
            continue

        slots = sorted(artist["slot"] for artist in artists)
        if slots != list(range(len(artists))):
            problems.append(f"{label}: slot ids are not dense 0..{len(artists) - 1}: {slots}")

        line_indices = {}
        path_indices = {}
        for artist in artists:
            artist_where = f"{label}/slot-{artist['slot']}"
            kind = artist["kind"]
            if kind == "line":
                if not artist.get("points"):
                    problems.append(f"{artist_where}: line needs points")
                line_indices[artist["slot"]] = len(line_indices)
            elif kind == "path":
                if not artist.get("commands"):
                    problems.append(f"{artist_where}: path needs commands")
                if artist["commands"][0]["code"] != "move":
                    problems.append(f"{artist_where}: path must start with move")
                path_indices[artist["slot"]] = len(path_indices)
            else:
                problems.append(f"{artist_where}: unknown kind {kind}")
            style = artist.get("style", {})
            for key in ("linewidth_pt", "color", "solid_capstyle", "solid_joinstyle"):
                if key not in style:
                    problems.append(f"{artist_where}: style is missing {key}")
            if artist.get("clip") is None and "clip" not in artist:
                problems.append(f"{artist_where}: clip must be explicit, null or a rectangle")

        expected = block.get("expected", {})
        order = [artist["slot"] for artist in sorted_artists(artists)]
        if "order" in expected and expected["order"] != order:
            problems.append(f"{label}: expected.order {expected['order']} != {order}")

        by_slot = {artist["slot"]: artist for artist in artists}
        resolved = []
        draw_count = 0
        for slot in order:
            artist = by_slot[slot]
            rect = artist["clip"]
            if rect is None:
                resolved.append((slot, "unclipped", [0, 0, width, height]))
                if artist.get("visible", True):
                    draw_count += 1
                continue
            box = scissor(rect, width, height)
            if box is None:
                resolved.append((slot, "empty", None))
            else:
                resolved.append((slot, "scissor", box))
                if artist.get("visible", True):
                    draw_count += 1

        declared = expected.get("actions")
        if declared is None and not composite:
            problems.append(f"{label}: expected.actions is missing")
        elif declared is not None and len(declared) != len(resolved):
            problems.append(f"{label}: expected.actions has {len(declared)} rows, order has {len(resolved)}")
        elif declared is not None:
            for row, (slot, outcome, box) in zip(declared, resolved):
                if row.get("slot") != slot:
                    problems.append(f"{label}: action row slot {row.get('slot')} != draw order slot {slot}")
                if row.get("outcome") != outcome:
                    problems.append(
                        f"{label}/slot-{slot}: outcome {row.get('outcome')} != computed {outcome}"
                    )
                if outcome == "scissor" and row.get("scissor") != box:
                    problems.append(
                        f"{label}/slot-{slot}: scissor {row.get('scissor')} != computed {box}"
                    )
                if outcome == "empty" and "scissor" in row:
                    problems.append(f"{label}/slot-{slot}: empty row must not declare a scissor")
                if row.get("drawable", True) != by_slot[slot].get("visible", True):
                    problems.append(f"{label}/slot-{slot}: drawable flag disagrees with visible")
        if "draw_count" in expected and expected["draw_count"] != draw_count:
            problems.append(f"{label}: draw_count {expected['draw_count']} != computed {draw_count}")

        roi_names = set()
        for roi in block.get("rois", []):
            name = roi["name"]
            if name in roi_names:
                problems.append(f"{label}: duplicate roi name {name}")
            roi_names.add(name)
            left, top, right, bottom = roi["bounds"]
            if not (0 <= left < right <= width and 0 <= top < bottom <= height):
                problems.append(f"{label}/roi-{name}: bounds {roi['bounds']} outside {width}x{height}")
            if roi["expect"] not in {"background", "foreground", "contains_color", "absent_color", "expected_divergence"}:
                problems.append(f"{label}/roi-{name}: unknown expect {roi['expect']}")
            if roi["expect"] in {"contains_color", "absent_color"} and "color" not in roi:
                problems.append(f"{label}/roi-{name}: {roi['expect']} needs a color")
            if roi["expect"] == "expected_divergence" and not {"gx_expect", "reference_expect"} <= set(roi):
                problems.append(f"{label}/roi-{name}: expected_divergence needs gx_expect and reference_expect")

        for control in block.get("negative_controls", []):
            name = control["name"]
            kind = control["kind"]
            if kind not in ORDER_MUTATIONS | OTHER_MUTATIONS:
                problems.append(f"{label}/control-{name}: unknown kind {kind}")
            if control.get("frame") != index:
                problems.append(f"{label}/control-{name}: frame {control.get('frame')} != {index}")
            target = control.get("must_differ_in")
            if target not in roi_names:
                problems.append(f"{label}/control-{name}: must_differ_in {target} is not a roi of this frame")
            if int(control.get("min_changed_pixels", 0)) < 1:
                problems.append(f"{label}/control-{name}: min_changed_pixels must be at least 1")
            for item in control.get("clip_override", []):
                if item["slot"] not in by_slot or item["rect_from_slot"] not in by_slot:
                    problems.append(f"{label}/control-{name}: clip_override names an unknown slot")
            for slot in control.get("unclip_slots", []):
                if slot not in by_slot:
                    problems.append(f"{label}/control-{name}: unclip slot {slot} does not exist")
            for item in control.get("expand_clips", []):
                if item["slot"] not in by_slot:
                    problems.append(f"{label}/control-{name}: expand slot {item['slot']} does not exist")
                if float(item["expand_px"]) <= 0.0:
                    problems.append(f"{label}/control-{name}: expand_px must be positive")
            if kind == "frame_replacement" and control.get("use_frame_reference") != 0:
                problems.append(f"{label}/control-{name}: frame_replacement needs use_frame_reference")
            if kind == "missing_clear" and control.get("carry_from") is None:
                problems.append(f"{label}/control-{name}: missing_clear needs carry_from")

    if not scene.get("image", True):
        if frames:
            problems.append(f"{where}: logical-only scene must not declare frames")
        if not scene.get("logical_cases"):
            problems.append(f"{where}: logical-only scene needs logical_cases")
        for case in scene.get("logical_cases", []):
            if not {"name", "call", "expect"} <= set(case):
                problems.append(f"{where}: logical case {case.get('name')} is incomplete")

    return images


def main(argv: list[str]) -> int:
    if len(argv) != 1:
        print("usage: check_scenes.py <image-scenes.json>", file=sys.stderr)
        return 2
    path = Path(argv[0])
    document = json.loads(path.read_text(encoding="utf-8"))
    problems: list[str] = []
    images = 0
    names = set()
    composite = document.get("schema") == COMPOSITE_SCHEMA
    for scene in document.get("scenes", []):
        if scene["name"] in names:
            problems.append(f"duplicate scene name {scene['name']}")
        names.add(scene["name"])
        images += check_scene(scene, problems, composite)
    if not document.get("scenes"):
        problems.append("scene file has no scenes")

    print(f"scene file: {path}")
    print(f"scenes: {len(document.get('scenes', []))}, image frames: {images}")
    if problems:
        print(f"problems: {len(problems)}")
        for problem in problems:
            print(f"  - {problem}")
        return 1
    print("problems: 0")
    print("status: CONSISTENT (static data check only; nothing was rendered or measured)")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
