#!/usr/bin/env python3
"""Mask-based curve checks: coverage radius, gaps and endpoint bounds.

Whole-image MAE cannot see a missing curve segment: the missing area is tiny
next to the antialiasing difference along the rest of the stroke. This script
instead compares foreground masks. For a radius r it dilates the candidate mask
with a (2r+1) square structuring element and counts reference foreground pixels
that stay uncovered. A zero count at r=1 bounds the directed distance by
sqrt(2) px, which is the screen-space claim the flattening tolerance makes.

It also emits the negative-control comparison that proves the metric can fail:
the coarse-tolerance and missing-segment cases must need a much larger radius
than their matched controls.
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path

import numpy as np
from PIL import Image, ImageFilter

FOREGROUND_THRESHOLD = 250
MAX_RADIUS = 24


def foreground(path: Path) -> np.ndarray:
    image = np.asarray(Image.open(path).convert("RGB"))
    return (image < FOREGROUND_THRESHOLD).any(axis=2)


def coverage_radius(source: np.ndarray, target: np.ndarray) -> tuple[int, int]:
    """Smallest square-dilation radius r with source covered by dilating target."""
    if not source.any():
        return 0, 0
    if not target.any():
        return MAX_RADIUS, int(source.sum())
    for radius in range(0, MAX_RADIUS + 1):
        if radius == 0:
            mask = target
        else:
            size = 2 * radius + 1
            dilated = Image.fromarray((target.astype(np.uint8) * 255), mode="L")
            dilated = dilated.filter(ImageFilter.MaxFilter(size))
            mask = np.asarray(dilated) > 0
        uncovered = int((source & ~mask).sum())
        if uncovered == 0:
            return radius, 0
    return MAX_RADIUS, int((source & ~mask).sum())


def load_json(path: Path) -> dict:
    return json.loads(path.read_text(encoding="utf-8"))


def frame_mask(run: Path, case: str) -> dict:
    directory = run / "cases" / case / "frame-0"
    reference = foreground(directory / "reference.png")
    candidate = foreground(directory / "candidate.png")
    ref_radius, ref_uncovered = coverage_radius(reference, candidate)
    cand_radius, cand_uncovered = coverage_radius(candidate, reference)


    def bbox(mask: np.ndarray) -> list[int] | None:
        ys, xs = np.nonzero(mask)
        if xs.size == 0:
            return None
        return [int(xs.min()), int(ys.min()), int(xs.max()) + 1, int(ys.max()) + 1]

    return {
        "case": case,
        "reference_foreground_pixels": int(reference.sum()),
        "candidate_foreground_pixels": int(candidate.sum()),
        "reference_uncovered_radius": ref_radius,
        "reference_uncovered_pixels": ref_uncovered,
        "candidate_uncovered_radius": cand_radius,
        "candidate_uncovered_pixels": cand_uncovered,
        "reference_bbox": bbox(reference),
        "candidate_bbox": bbox(candidate),
    }


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("run_directory", type=Path)
    args = parser.parse_args()
    run = args.run_directory.resolve(strict=True)
    cases = sorted(
        directory.parent.name
        for directory in (run / "cases").glob("*/frame-0")
        if (directory / "reference.png").exists()
        and (directory / "candidate.png").exists()
    )
    if not cases:
        raise RuntimeError("no comparable frames found")
    records = [frame_mask(run, case) for case in cases]
    # Negative controls compare the reference of a control case with the
    # candidate of a case that shares its style, view and size but perturbs one
    # input property. A same-image check cannot see these failures.
    controls = [
        ("wrong sampling", "curve-quad-basic", "curve-neg-coarse-80px"),
        ("missing segment", "curve-mixed-line", "curve-neg-missing-segment"),
        ("missing closing edge", "close-triangle", "close-neg-missing-edge"),
        ("cap on a closed seam", "close-rect", "close-neg-round-cap"),
        ("bridged subpaths", "close-multi-subpath", "close-neg-joined"),
    ]
    by_case = {record["case"]: record for record in records}
    negatives = []
    for name, control, negative in controls:
        if control not in by_case or negative not in by_case:
            continue
        control_directory = run / "cases" / control / "frame-0"
        negative_directory = run / "cases" / negative / "frame-0"
        reference = foreground(control_directory / "reference.png")
        candidate = foreground(negative_directory / "candidate.png")
        control_reference = foreground(control_directory / "reference.png")
        control_candidate = foreground(control_directory / "candidate.png")
        control_radius, _ = coverage_radius(control_reference, control_candidate)
        radius, uncovered = coverage_radius(reference, candidate)
        negatives.append(
            {
                "control": name,
                "control_case": control,
                "negative_case": negative,
                "control_radius": control_radius,
                "negative_radius": radius,
                "negative_uncovered_pixels": uncovered,
                "detected": radius > control_radius,
            }
        )
    summary = {
        "schema_version": 1,
        "status": "REVIEW_REQUIRED",
        "scope": (
            "foreground-mask coverage at square-dilation radii; a zero uncovered "
            "count at r bounds the directed distance by sqrt(2)*r px"
        ),
        "max_control_radius": max(
            (record["reference_uncovered_radius"] for record in records),
            default=0,
        ),
        "negative_controls": negatives,
        "frames": records,
    }
    with (run / "curve-checks.json").open("x", encoding="utf-8") as stream:
        json.dump(summary, stream, ensure_ascii=False, indent=2)
    print(
        "%s %-30s %6s %8s %6s %s"
        % ("case", "", "refr", "uncovered", "candr", "bbox")
    )
    for record in records:
        print(
            "%-36s %6d %8d %6d %s"
            % (
                record["case"],
                record["reference_uncovered_radius"],
                record["reference_uncovered_pixels"],
                record["candidate_uncovered_radius"],
                record["reference_bbox"] == record["candidate_bbox"],
            )
        )
    for negative in negatives:
        print(
            "negative control %-18s %-28s control_r=%d negative_r=%d uncovered=%d detected=%s"
            % (
                negative["control"],
                negative["negative_case"],
                negative["control_radius"],
                negative["negative_radius"],
                negative["negative_uncovered_pixels"],
                negative["detected"],
            )
        )
    print(f"wrote {run / 'curve-checks.json'}")


if __name__ == "__main__":
    main()
