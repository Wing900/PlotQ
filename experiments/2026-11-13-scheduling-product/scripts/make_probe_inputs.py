#!/usr/bin/env python3
"""Generate the adapter-contract probe workloads for round 2.

These are deliberately small, exact-geometry inputs whose expected pixel
results can be hand-computed. They exist so C can check what a candidate
adapter actually does with width_points/DPI, color, alpha, rank order and
state hashing, independent of any candidate's own expected values.

Usage:
    make_probe_inputs.py <out-dir>
"""

from __future__ import annotations

import json
import sys
from pathlib import Path

SCHEMA = "gx.scheduling.workload/1"
FRAME = {
    "width": 640,
    "height": 480,
    "dpi": 100.0,
    "sample_count": 4,
    "background": [255, 255, 255, 255],
}

RED = [1.0, 0.0, 0.0, 1.0]
BLUE = [0.0, 0.0, 1.0, 1.0]
GREEN = [0.0, 1.0, 0.0, 1.0]
BLACK = [0.0, 0.0, 0.0, 1.0]

TAB_RED = [0.8392156862745098, 0.15294117647058825, 0.1568627450980392, 1.0]
TAB_BLUE = [0.12156862745098039, 0.4666666666666667, 0.7058823529411765, 1.0]


def artist(
    index: int,
    points,
    color,
    width_points: float = 2.0,
    cap: str = "butt",
    join: str = "bevel",
    alt_points=None,
    clip=None,
    dash=None,
) -> dict:
    return {
        "id": f"a{index}",
        "rank": index,
        "zorder": float(index),
        "insertion_index": index,
        "color": color,
        "width_points": width_points,
        "cap": cap,
        "join": join,
        "miter_limit": 4.0,
        "dash": dash,
        "clip": clip,
        "points": points,
        "alt_points": points if alt_points is None else alt_points,
    }


def workload(ident: str, scenario: str, semantic: str, mode: str, alpha: float, artists: list) -> dict:
    return {
        "schema": SCHEMA,
        "id": ident,
        "scenario": scenario,
        "semantic": semantic,
        "mode": mode,
        "alpha": alpha,
        "frame": dict(FRAME),
        "warmup_frames": 3,
        "measured_frames": 20,
        "artists": artists,
    }


def horizontal(y: float, x0: float = 100.0, x1: float = 540.0):
    return [[x0, y], [x1, y]]


def main() -> int:
    out = Path(sys.argv[1])
    out.mkdir(parents=True, exist_ok=True)
    written = []

    # 1. width probe: one horizontal line, 2.0 pt at 100 dpi -> 2.78 px.
    #    Used to measure the effective stroke width in device pixels.
    probes = {
        "probe-width-w2p0": (2.0, horizontal(240.0)),
        "probe-width-w1p0": (1.0, horizontal(240.0)),
        "probe-width-w4p0": (4.0, horizontal(240.0)),
        "probe-width-w8p0": (8.0, horizontal(240.0)),
    }
    for ident, (width_points, points) in probes.items():
        data = workload(
            ident,
            "Probe",
            "opaque",
            "static",
            1.0,
            [artist(0, points, BLACK, width_points=width_points)],
        )
        path = out / f"{ident}.json"
        path.write_text(json.dumps(data, indent=1) + "\n", encoding="utf-8")
        written.append(path)

    # 2. pure red/blue hand-computed case: two artists, disjoint masks,
    #    alpha 0.5, opaque white background. Per-sample painter order and
    #    resolve-before-blend are both computable by hand.
    data = workload(
        "probe-rb-hand",
        "Probe",
        "transparent",
        "static",
        0.5,
        [
            artist(0, [[100.0, 200.0], [300.0, 200.0]], RED),
            artist(1, [[340.0, 200.0], [540.0, 200.0]], BLUE),
        ],
    )
    path = out / "probe-rb-hand.json"
    path.write_text(json.dumps(data, indent=1) + "\n", encoding="utf-8")
    written.append(path)

    # 3. real palette case: same geometry, tab:red / tab:blue at alpha 0.5.
    data = workload(
        "probe-palette",
        "Probe",
        "transparent",
        "static",
        0.5,
        [
            artist(0, [[100.0, 200.0], [300.0, 200.0]], TAB_RED),
            artist(1, [[340.0, 200.0], [540.0, 200.0]], TAB_BLUE),
        ],
    )
    path = out / "probe-palette.json"
    path.write_text(json.dumps(data, indent=1) + "\n", encoding="utf-8")
    written.append(path)

    # 4. order probe: same mask, red then blue vs blue then red.
    #    A correct painter-order implementation must differ between the two.
    for ident, colors in (
        ("probe-order-rb", (RED, BLUE)),
        ("probe-order-br", (BLUE, RED)),
    ):
        data = workload(
            ident,
            "Probe",
            "transparent",
            "static",
            0.5,
            [
                artist(0, [[200.0, 240.0], [440.0, 240.0]], colors[0]),
                artist(1, [[200.0, 240.0], [440.0, 240.0]], colors[1]),
            ],
        )
        path = out / f"{ident}.json"
        path.write_text(json.dumps(data, indent=1) + "\n", encoding="utf-8")
        written.append(path)

    # 5. update probe: two states with different geometry, alternating.
    data = workload(
        "probe-update",
        "Probe",
        "transparent",
        "update",
        0.5,
        [
            artist(
                0,
                horizontal(200.0),
                RED,
                alt_points=horizontal(280.0),
            ),
            artist(
                1,
                horizontal(260.0),
                BLUE,
                alt_points=horizontal(340.0),
            ),
        ],
    )
    path = out / "probe-update.json"
    path.write_text(json.dumps(data, indent=1) + "\n", encoding="utf-8")
    written.append(path)

    # 6. clip probe: a line that extends past the clip rectangle.
    data = workload(
        "probe-clip",
        "Probe",
        "opaque",
        "static",
        1.0,
        [
            artist(
                0,
                [[100.0, 240.0], [540.0, 240.0]],
                BLACK,
                clip={"x": 200.0, "y": 200.0, "width": 100.0, "height": 80.0},
            )
        ],
    )
    path = out / "probe-clip.json"
    path.write_text(json.dumps(data, indent=1) + "\n", encoding="utf-8")
    written.append(path)

    # 7. dash probe: a dash pattern that the depth route must reject.
    data = workload(
        "probe-dash",
        "Probe",
        "opaque",
        "static",
        1.0,
        [
            artist(
                0,
                horizontal(240.0),
                BLACK,
                dash={"pattern": [4.0, 2.0], "offset": 0.0, "cap": "butt", "join": "bevel"},
            )
        ],
    )
    path = out / "probe-dash.json"
    path.write_text(json.dumps(data, indent=1) + "\n", encoding="utf-8")
    written.append(path)

    # 8. rank-collision probe: two artists with identical rank. A correct
    #    adapter must reject as invalid; a broken one would merge them.
    data = workload(
        "probe-rank-collision",
        "Probe",
        "transparent",
        "static",
        0.5,
        [
            artist(0, [[200.0, 240.0], [440.0, 240.0]], RED),
            artist(1, [[200.0, 240.0], [440.0, 240.0]], BLUE),
        ],
    )
    data["artists"][1]["rank"] = 0
    path = out / "probe-rank-collision.json"
    path.write_text(json.dumps(data, indent=1) + "\n", encoding="utf-8")
    written.append(path)

    # 9. order-disagreement probe: zorder/insertion_index disagree with rank.
    data = workload(
        "probe-order-disagree",
        "Probe",
        "transparent",
        "static",
        0.5,
        [
            artist(0, [[200.0, 240.0], [440.0, 240.0]], RED),
            artist(1, [[200.0, 240.0], [440.0, 240.0]], BLUE),
        ],
    )
    data["artists"][0]["zorder"] = 5.0
    data["artists"][1]["zorder"] = 1.0
    path = out / "probe-order-disagree.json"
    path.write_text(json.dumps(data, indent=1) + "\n", encoding="utf-8")
    written.append(path)

    for path in written:
        print(path)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
