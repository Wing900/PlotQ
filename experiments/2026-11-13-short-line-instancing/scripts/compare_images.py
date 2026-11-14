#!/usr/bin/env python3
"""Compare raw RGBA captures across arms and across frame states.

Two independent checks:

* **Arm comparison.** For each scene, every pair of arms that captured the same
  frame state. Byte-identical pairs are reported as such; differing pairs get
  the differing byte count, the max per-channel delta, and whether the
  differences stay near stroke edges.
* **State comparison.** For each scene and arm, `state-a` against `state-a2`
  (the same state rendered twice) must be byte-identical, and `state-a` against
  `state-b` shows whether the alternate state changes a pixel.

A `--runs` directory adds a lifecycle trace check: convergence, capacity
monotonicity, and that every rejected encode is followed by a recovered step.

Usage:
    python scripts/compare_images.py --images ../../output/2026-11-14/<run>/images
    python scripts/compare_images.py --images .../images --runs .../runs
"""

from __future__ import annotations

import argparse
import hashlib
import json
from collections import defaultdict
from pathlib import Path

ARMS = ["c0", "c0-opaque", "e1", "e2"]
STATES = ["state-a", "state-b", "state-a2"]


def load(path: Path) -> tuple[int, int, bytes]:
    raw = path.read_bytes()
    width, height = 640, 480
    expected = width * height * 4
    if len(raw) != expected:
        raise SystemExit(f"{path}: {len(raw)} bytes, expected {expected}")
    return width, height, raw


def background_mask(width: int, height: int, rgba: bytes) -> bytearray:
    """Mark pixels that are pure background."""
    mask = bytearray(width * height)
    for index in range(width * height):
        offset = index * 4
        if rgba[offset] == 255 and rgba[offset + 1] == 255 and rgba[offset + 2] == 255:
            mask[index] = 1
    return mask


def near_background(width: int, height: int, mask: bytearray) -> bytearray:
    """Mark pixels with a background pixel in their 8-neighbourhood."""
    result = bytearray(width * height)
    for y in range(height):
        row = y * width
        for x in range(width):
            if mask[row + x]:
                result[row + x] = 1
                continue
            for dy in (-1, 0, 1):
                ny = y + dy
                if ny < 0 or ny >= height:
                    continue
                for dx in (-1, 0, 1):
                    nx = x + dx
                    if nx < 0 or nx >= width:
                        continue
                    if mask[ny * width + nx]:
                        result[row + x] = 1
                        break
                if result[row + x]:
                    break
    return result


def compare(left: bytes, right: bytes, width: int, height: int) -> dict:
    differing = 0
    max_delta = 0
    delta_histogram: dict[int, int] = defaultdict(int)
    differing_pixels = 0
    differing_indices: list[int] = []
    for index in range(width * height):
        offset = index * 4
        pixel_differs = False
        for channel in range(4):
            a = left[offset + channel]
            b = right[offset + channel]
            delta = abs(a - b)
            if delta:
                pixel_differs = True
                delta_histogram[delta] += 1
                if delta > max_delta:
                    max_delta = delta
                differing += 1
        if pixel_differs:
            differing_pixels += 1
            differing_indices.append(index)

    edge = near_background(width, height, background_mask(width, height, left))
    edge_union = near_background(width, height, background_mask(width, height, right))
    for index in range(width * height):
        if edge_union[index]:
            edge[index] = 1
    off_edge = [index for index in differing_indices if not edge[index]]

    return {
        "differing_bytes": differing,
        "differing_pixels": differing_pixels,
        "differing_pixels_off_edge": len(off_edge),
        "total_pixels": width * height,
        "max_channel_delta": max_delta,
        "delta_histogram": dict(sorted(delta_histogram.items())),
    }


def parse_stem(stem: str) -> tuple[str, str, str, str | None]:
    """Split `<scene>.<arm>.r<round>[.<state>]` into its parts.

    Scene ids carry no dots, so the first three segments are always scene, arm
    and round. Anything after that is a frame-state label.
    """
    parts = stem.split(".")
    if len(parts) < 3:
        raise SystemExit(f"unexpected image name: {stem}")
    scene, arm, round_label = parts[0], parts[1], parts[2]
    state = ".".join(parts[3:]) if len(parts) > 3 else None
    return scene, arm, round_label, state


def digest(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def compare_arms(grouped: dict[str, dict[str, Path]]) -> dict:
    """Arm-versus-arm comparison for one frame state."""
    entry: dict[str, object] = {"arms": sorted(grouped)}
    hashes = {arm: digest(path) for arm, path in grouped.items()}
    entry["hashes"] = hashes
    pairs = {}
    for left in ARMS:
        for right in ARMS:
            if left >= right or left not in grouped or right not in grouped:
                continue
            if hashes[left] == hashes[right]:
                pairs[f"{left}:{right}"] = {"identical": True}
                continue
            width, height, left_bytes = load(grouped[left])
            _, _, right_bytes = load(grouped[right])
            detail = compare(left_bytes, right_bytes, width, height)
            detail["identical"] = False
            pairs[f"{left}:{right}"] = detail
    entry["pairs"] = pairs
    return entry


def compare_states(states: dict[str, Path]) -> dict:
    """Within one arm: A versus A2 must match; A versus B may differ."""
    hashes = {state: digest(path) for state, path in states.items()}
    entry: dict[str, object] = {"states": sorted(states), "hashes": hashes}
    if "state-a" in states and "state-a2" in states:
        entry["a_equals_a2"] = hashes["state-a"] == hashes["state-a2"]
    if "state-a" in states and "state-b" in states:
        entry["a_equals_b"] = hashes["state-a"] == hashes["state-b"]
        if not entry["a_equals_b"]:
            width, height, left = load(states["state-a"])
            _, _, right = load(states["state-b"])
            entry["a_vs_b"] = compare(left, right, width, height)
    return entry


def compare_lifecycle(runs: Path) -> dict:
    """Check one or more lifecycle traces."""
    traces = {}
    for path in sorted(runs.glob("*.lifecycle.json")):
        trace = json.loads(path.read_text())
        rows = trace["rows"]
        steps = [row["step"] for row in rows]
        problems: list[str] = []

        if steps != list(range(len(rows))):
            problems.append("step numbers are not contiguous from zero")
        if not trace["converged"]:
            problems.append("first and regrown 512-artist frames diverge")
        if trace["first_512_sha256"] != trace["regrown_512_sha256"]:
            problems.append("512 sha256 values disagree with the converged flag")

        for index, row in enumerate(rows):
            if row["encode_error"] and index + 1 < len(rows):
                if not rows[index + 1]["recovered"]:
                    problems.append(
                        f"step {row['step']} rejected and step "
                        f"{rows[index + 1]['step']} did not report recovery"
                    )
            if row["recovered"] and (index == 0 or not rows[index - 1]["encode_error"]):
                problems.append(
                    f"step {row['step']} claims recovery with no preceding rejection"
                )

        for previous, current in zip(rows, rows[1:]):
            if current["point_capacity"] < previous["point_capacity"]:
                problems.append(
                    f"point capacity shrank at step {current['step']}"
                )
            if current["descriptor_capacity"] < previous["descriptor_capacity"]:
                problems.append(
                    f"descriptor capacity shrank at step {current['step']}"
                )

        rejected = [row["step"] for row in rows if row["encode_error"]]
        recovered = [row["step"] for row in rows if row["recovered"]]
        growths = sum(row["growths"] for row in rows)
        traces[path.name] = {
            "steps": len(rows),
            "converged": trace["converged"],
            "first_512_sha256": trace["first_512_sha256"],
            "regrown_512_sha256": trace["regrown_512_sha256"],
            "rejected_steps": rejected,
            "recovered_steps": recovered,
            "total_growths": growths,
            "peak_point_capacity": max(row["point_capacity"] for row in rows),
            "peak_descriptor_capacity": max(row["descriptor_capacity"] for row in rows),
            "problems": problems,
        }
    return traces


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--images", required=True)
    parser.add_argument("--runs", default=None)
    parser.add_argument("--out", default=None)
    args = parser.parse_args()

    directory = Path(args.images).resolve()
    if not directory.is_dir():
        raise SystemExit(f"missing directory: {directory}")

    base: dict[str, dict[str, Path]] = defaultdict(dict)
    states: dict[tuple[str, str], dict[str, Path]] = defaultdict(dict)
    for path in sorted(directory.glob("*.rgba")):
        stem = path.name[: -len(".rgba")]
        scene, arm, round_label, state = parse_stem(stem)
        if state is None:
            base[f"{scene}.{round_label}"][arm] = path
        elif state in STATES:
            states[(f"{scene}.{round_label}", arm)][state] = path

    report: dict[str, object] = {"arms": {}, "states": {}, "lifecycle": {}}

    for key, arms in sorted(base.items()):
        entry = compare_arms(arms)
        report["arms"][key] = entry
        print(f"\n{key}")
        for pair, detail in entry["pairs"].items():
            if detail["identical"]:
                print(f"  {pair}: identical")
            else:
                print(
                    f"  {pair}: {detail['differing_pixels']} px differ "
                    f"({detail['differing_pixels_off_edge']} off edge), "
                    f"max delta {detail['max_channel_delta']}, "
                    f"{detail['differing_bytes']} bytes"
                )

    for (key, arm), captured in sorted(states.items()):
        entry = compare_states(captured)
        report["states"][f"{key}.{arm}"] = entry
        a2 = entry.get("a_equals_a2")
        ab = entry.get("a_equals_b")
        print(
            f"\n{key} {arm}: A==A2 {a2}, A==B {ab}"
            + (
                f", B differs in {entry['a_vs_b']['differing_pixels']} px "
                f"(max delta {entry['a_vs_b']['max_channel_delta']})"
                if "a_vs_b" in entry
                else ""
            )
        )

    if args.runs:
        runs = Path(args.runs).resolve()
        if not runs.is_dir():
            raise SystemExit(f"missing directory: {runs}")
        traces = compare_lifecycle(runs)
        report["lifecycle"] = traces
        for name, detail in traces.items():
            print(
                f"\n{name}: {detail['steps']} steps, converged {detail['converged']}, "
                f"growths {detail['total_growths']}, "
                f"peak point capacity {detail['peak_point_capacity']}, "
                f"peak descriptor capacity {detail['peak_descriptor_capacity']}"
            )
            if detail["problems"]:
                for problem in detail["problems"]:
                    print(f"  PROBLEM {problem}")
            else:
                print("  no problems")

    destination = (
        Path(args.out) if args.out else directory.parent / "image_comparison.json"
    )
    destination.write_text(json.dumps(report, indent=2))
    print(f"\nwrote {destination}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
