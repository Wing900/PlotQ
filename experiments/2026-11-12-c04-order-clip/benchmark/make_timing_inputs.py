#!/usr/bin/env python3
"""Generate the frozen C04 composite paired-benchmark inputs.

The two files are the *complete* workload: geometry, order and the two update
states each frame alternates between. Both the PlotQ candidate and the official
Agg baseline read the same file, so neither side derives state from the other.

Usage:
    python experiments/2026-11-12-c04-order-clip/benchmark/make_timing_inputs.py

Existing files are verified, not overwritten: a changed generated value means
the evidence that cites the old SHA-256 is no longer the same workload.
"""

from __future__ import annotations

import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SCENES = ROOT / "scenes"

SCHEMA = "gx.c04.composite_timing/1"
ENDPOINT = "update_and_draw_to_render_target_completion"
WARMUP_FRAMES = 5
MEASURED_FRAMES = 40

FRAME = {
    "width": 640,
    "height": 480,
    "dpi": 100,
    "sample_count": 4,
    "background": "#ffffff",
}


def artist(
    slot: int,
    kind: str,
    zorder: float,
    insertion_index: int,
    alpha: float,
    linewidth_pt: float,
    color: str,
    cap: str,
    join: str,
    *,
    dash: dict | None = None,
    clip: dict | None = None,
    points: list[list[float]] | None = None,
    commands: list[dict] | None = None,
) -> dict:
    style: dict = {
        "linewidth_pt": linewidth_pt,
        "color": color,
        "solid_capstyle": cap,
        "solid_joinstyle": join,
        "miter_limit": 4.0,
    }
    if dash is not None:
        style["dash"] = dash
    value: dict = {
        "slot": slot,
        "kind": kind,
        "zorder": zorder,
        "insertion_index": insertion_index,
        "alpha": alpha,
        "style": style,
        "clip": clip,
    }
    if kind == "line":
        if points is None or commands is not None:
            raise ValueError(f"slot {slot}: a line needs points only")
        value["points"] = points
    else:
        if commands is None or points is not None:
            raise ValueError(f"slot {slot}: a path needs commands only")
        value["commands"] = commands
    return value


def base_artists() -> list[dict]:
    return [
        artist(
            0,
            "line",
            1.0,
            0,
            0.9,
            16.0,
            "#d62728",
            "round",
            "round",
            points=[[80.0, 120.0], [520.0, 120.0]],
        ),
        artist(
            1,
            "line",
            2.0,
            1,
            0.6,
            12.0,
            "#1f77b4",
            "butt",
            "miter",
            dash={
                "pattern": [6.0, 4.0],
                "offset_points": 0.0,
                "cap": "round",
                "join": "round",
                "miter_limit": 4.0,
            },
            points=[[120.0, 300.0], [480.0, 360.0]],
        ),
        artist(
            2,
            "path",
            3.0,
            2,
            1.0,
            10.0,
            "#2ca02c",
            "round",
            "round",
            commands=[
                {"code": "move", "points": [[160.0, 400.0]]},
                {
                    "code": "cubic",
                    "points": [[240.0, 240.0], [400.0, 400.0], [520.0, 180.0]],
                },
            ],
        ),
        artist(
            3,
            "line",
            4.0,
            3,
            0.45,
            28.0,
            "#9467bd",
            "butt",
            "miter",
            clip={"x0": 180.0, "y0": 80.0, "x1": 300.0, "y1": 400.0},
            points=[[200.0, 60.0], [200.0, 420.0]],
        ),
        artist(
            4,
            "line",
            0.5,
            4,
            0.5,
            40.0,
            "#ff7f0e",
            "butt",
            "miter",
            points=[[320.0, 40.0], [320.0, 440.0]],
        ),
    ]


def alpha_state() -> list[dict]:
    """Same geometry, different resolved alpha per artist."""
    artists = base_artists()
    for entry, alpha in zip(artists, [0.35, 1.0, 0.55, 0.8, 0.25]):
        entry["alpha"] = alpha
    return artists


def geometry_state() -> list[dict]:
    """Same artist count and command shape, different geometry."""
    artists = base_artists()
    artists[0]["points"] = [[80.0, 90.0], [500.0, 90.0]]
    artists[1]["points"] = [[120.0, 330.0], [440.0, 300.0]]
    artists[2]["commands"] = [
        {"code": "move", "points": [[160.0, 400.0]]},
        {"code": "cubic", "points": [[220.0, 300.0], [380.0, 360.0], [500.0, 220.0]]},
    ]
    artists[3]["points"] = [[220.0, 60.0], [220.0, 420.0]]
    artists[4]["points"] = [[300.0, 40.0], [300.0, 440.0]]
    return artists


def workload(identifier: str, purpose: str, artists_alt: list[dict]) -> dict:
    return {
        "schema": SCHEMA,
        "id": identifier,
        "purpose": purpose,
        "mode": "update",
        "endpoint": ENDPOINT,
        "warmup_frames": WARMUP_FRAMES,
        "measured_frames": MEASURED_FRAMES,
        "frame": FRAME,
        "units": {
            "frame": "physical pixels, Agg display pixels at dpi 100",
            "artist": "display pixels, y measured from the bottom edge",
            "alpha": "resolved Artist alpha in 0..=1, applied once per artist",
            "update": "odd frames replace every artist's state with artists_alt",
        },
        "artists": base_artists(),
        "artists_alt": artists_alt,
    }


def write(path: Path, value: dict) -> None:
    text = json.dumps(value, indent=2, ensure_ascii=False) + "\n"
    if path.exists():
        existing = path.read_text(encoding="utf-8")
        if existing != text:
            raise SystemExit(
                f"{path} differs from the generator; frozen inputs are not rewritten"
            )
        print(f"verified {path.relative_to(ROOT.parents[2])}")
        return
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("x", encoding="utf-8", newline="\n") as stream:
        stream.write(text)
    print(f"wrote {path.relative_to(ROOT.parents[2])}")


def main() -> int:
    write(
        SCENES / "timing-alpha.json",
        workload(
            "composite-alpha",
            "Five ordered composite layers; odd frames change every resolved "
            "artist alpha and nothing else, so the measured update is the "
            "composite uniform and its one blend per layer.",
            alpha_state(),
        ),
    )
    write(
        SCENES / "timing-geometry.json",
        workload(
            "composite-geometry",
            "The same five layers; odd frames move every artist's geometry while "
            "the artist count, command shape and clip stay fixed, so the measured "
            "update is the resident-buffer re-upload plus the coverage re-raster.",
            geometry_state(),
        ),
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
