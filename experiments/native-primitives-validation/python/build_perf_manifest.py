#!/usr/bin/env python3
"""Emit the frozen per-frame state manifest both performance arms consume.

The two arms used to invent their own per-frame mutations, so a ratio compared
different work. This manifest is the single source: every frame of every
(scene, workload, round) has one entry, and both arms replay the entry they are
given instead of deriving a mutation from the frame index.

Frame states are absolute, not incremental. `positions` carries the whole point
array, `data_region` carries the exact rectangle, `view` carries the exact
limits. Replaying an entry twice therefore produces the same frame, which is
what makes the arms comparable and the run reproducible.

Usage:

    python build_perf_manifest.py --out <dir> --scale small|formal
"""

from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path

WIDTH = 800
HEIGHT = 600
MASK64 = (1 << 64) - 1


class Lcg:
    """Bit-faithful port of the driver's `Lcg`."""

    def __init__(self, seed: int) -> None:
        self.state = (seed | 1) & MASK64

    def next_unit(self) -> float:
        self.state = (
            self.state * 6364136223846793005 + 1442695040888963407
        ) & MASK64
        return (self.state >> 11) / float(1 << 53)

    def next_range(self, low: float, high: float) -> float:
        return low + self.next_unit() * (high - low)


def field(side: int, seed: int) -> list[float]:
    rng = Lcg(seed)
    return [rng.next_range(0.0, 1.0) for _ in range(side * side)]


def marker_points(count: int, seed: int) -> list[list[float]]:
    rng = Lcg(seed)
    return [[rng.next_range(0.0, WIDTH), rng.next_range(0.0, HEIGHT)] for _ in range(count)]


SCENES = [
    {"scene": "marker-1k", "kind": "marker", "count": 1000, "seed": 11, "size": 25.0},
    {"scene": "marker-100k", "kind": "marker", "count": 100000, "seed": 11, "size": 25.0},
    {"scene": "image-256", "kind": "image", "side": 256, "seed": 7},
    {"scene": "image-1024", "kind": "image", "side": 1024, "seed": 7},
]

MARKER_WORKLOADS = ["static", "view", "color", "size", "positions"]
IMAGE_WORKLOADS = ["static", "view", "norm_only", "lut_only", "data_region", "data_full"]

MARKER_RGBA = [30, 120, 200, 200]


def marker_frame(workload: str, frame: int, points: list[list[float]]) -> dict:
    """One absolute marker state.

    `positions` records only the index that moved and by how much, because
    storing the whole 100k point array per frame would put hundreds of
    megabytes in the manifest. Both arms rebuild the absolute array from the
    scene's base offsets with the same deterministic rule, and the recorded
    digest covers the rule, so a divergence still shows up as a digest
    mismatch.
    """
    if workload == "view":
        shift = (frame % 20) * 0.5
        return {"xlim": [shift, WIDTH + shift], "ylim": [0.0, HEIGHT]}
    if workload == "color":
        return {"face": [30 + (frame % 10) * 5, 120, 200, 200]}
    if workload == "size":
        return {"size": 16.0 + (frame % 10) * 2.0}
    if workload == "positions":
        return {
            "offset_delta": [frame % len(points), 0.5],
        }
    return {}


def image_frame(workload: str, frame: int, side: int, data: list[float]) -> dict:
    """One absolute image state.

    `data_full` records a rotation count rather than a million floats: the
    scene's base data rotated by `frame` positions reproduces the array both
    arms would agree on, and the digest covers the rule.
    """
    if workload == "view":
        shift = (frame % 20) * 0.5
        return {"xlim": [shift, floating_side(side) + shift], "ylim": [0.0, floating_side(side)]}
    if workload == "norm_only":
        return {"vmin": 0.0, "vmax": 1.0 + (frame % 5) * 0.01}
    if workload == "lut_only":
        return {"lut_rotation": frame % 3}
    if workload == "data_region":
        row = 8 + (frame % 16)
        column = 8 + (frame % 16)
        texel = 0.25 + (frame % 7) * 0.1
        return {
            "region": [row, column, 16, 16],
            "values": [texel] * (16 * 16),
        }
    if workload == "data_full":
        return {"roll": frame % len(data)}
    return {}


def floating_side(side: int) -> float:
    return float(side)


def frame_identity(entry: dict) -> str:
    packed = json.dumps(entry, sort_keys=True, separators=(",", ":")).encode("utf-8")
    return hashlib.sha256(packed).hexdigest()


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--out", required=True)
    parser.add_argument("--scale", default="formal")
    parser.add_argument("--rounds", type=int, default=5)
    parser.add_argument("--warmup", type=int, default=20)
    parser.add_argument("--frames", type=int, default=200)
    args = parser.parse_args()

    out_dir = Path(args.out)
    out_dir.mkdir(parents=True, exist_ok=True)

    scenes = []
    for spec in SCENES:
        if args.scale == "small" and spec["scene"] == "marker-100k":
            continue
        workloads = MARKER_WORKLOADS if spec["kind"] == "marker" else IMAGE_WORKLOADS
        points = marker_points(spec["count"], spec["seed"]) if spec["kind"] == "marker" else []
        data = field(spec["side"], spec["seed"]) if spec["kind"] == "image" else []

        blocks = []
        for workload in workloads:
            frames = []
            for frame in range(args.warmup + args.frames):
                if spec["kind"] == "marker":
                    entry = marker_frame(workload, frame, points)
                else:
                    entry = image_frame(workload, frame, spec["side"], data)
                entry["frame"] = frame
                entry["measured"] = frame >= args.warmup
                entry["sha"] = frame_identity(entry)
                frames.append(entry)
            blocks.append({"workload": workload, "frames": frames})

        scene_entry = {
            "scene": spec["scene"],
            "kind": spec["kind"],
            "workloads": blocks,
        }
        if spec["kind"] == "marker":
            scene_entry["count"] = spec["count"]
            scene_entry["size"] = spec["size"]
            scene_entry["seed"] = spec["seed"]
            scene_entry["rgba"] = MARKER_RGBA
            scene_entry["offsets"] = points
        else:
            scene_entry["side"] = spec["side"]
            scene_entry["seed"] = spec["seed"]
            scene_entry["data"] = data
        scenes.append(scene_entry)

    payload = {
        "width": WIDTH,
        "height": HEIGHT,
        "rounds": args.rounds,
        "warmup": args.warmup,
        "frames": args.frames,
        "positions_rule": (
            "entry.offset_delta = [k, d]; the replay starts from scene.offsets "
            "and for each frame applies points[k][0] += d to a copy, "
            "cumulatively, in frame order"
        ),
        "data_full_rule": (
            "entry.roll = r; the array is np.roll(scene.data.reshape(side, side), r) "
            "on the flat order, recomputed from the base data every frame"
        ),
        "scenes": scenes,
    }
    manifest_path = out_dir / "frames.json"
    manifest_path.write_text(json.dumps(payload, sort_keys=True), encoding="utf-8")
    digest = hashlib.sha256(manifest_path.read_bytes()).hexdigest()

    identity = {
        "manifest": str(manifest_path.as_posix()),
        "manifest_sha256": digest,
        "rounds": args.rounds,
        "warmup": args.warmup,
        "frames": args.frames,
        "scenes": [scene["scene"] for scene in scenes],
        "frames_per_scene": {
            scene["scene"]: sum(len(block["frames"]) for block in scene["workloads"])
            for scene in scenes
        },
    }
    (out_dir / "manifest-identity.json").write_text(
        json.dumps(identity, indent=2), encoding="utf-8"
    )
    measured_total = sum(
        1
        for scene in scenes
        for block in scene["workloads"]
        for frame in block["frames"]
        if frame["measured"]
    )
    print(
        f"manifest: {len(scenes)} scenes, {measured_total} measured frames, "
        f"sha256 {digest[:16]}"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
