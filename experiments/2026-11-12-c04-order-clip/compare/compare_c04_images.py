#!/usr/bin/env python3
"""Compare the PlotQ C04 candidates with the official Agg references.

Inputs, all inside one run directory created by the reference entry:

    reference/<scene>/frame-<i>/reference.png
    reference/<scene>/frame-<i>/baseline-identity.json
    reference/<scene>/frame-<i>/negative/<control>.png
    candidate/<scene>/frame-<i>/candidate.png
    candidate/<scene>/frame-<i>/gx-render.json
    candidate/run.json, reference/run.json

Outputs:

    compare/<scene>/frame-<i>/diff.png
    compare/<scene>/frame-<i>/metrics.json
    comparison.json, comparison.md

The script reports hard failures only for identity, dimension, declared ROI
invariants and scene-sensitivity failures. It freezes no image threshold: a
frame that passes every hard check is ``REVIEW_REQUIRED``, never ``PASS``.

Usage:
    .venv-baseline/Scripts/python.exe compare/compare_c04_images.py \
        scenes/image-scenes.json --run output/c04-order-clip-<stamp>
"""

from __future__ import annotations

import argparse
import hashlib
import json
import sys
from pathlib import Path

import numpy as np
from PIL import Image

SSIM_BLOCK = 8
SSIM_C1 = (0.01 * 255.0) ** 2
SSIM_C2 = (0.03 * 255.0) ** 2
FOREGROUND_THRESHOLD = 250


def sha256_file(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def load_json(path: Path) -> dict:
    return json.loads(path.read_text(encoding="utf-8"))


def write_new(path: Path, data: bytes) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("xb") as stream:
        stream.write(data)


def write_new_json(path: Path, value: object) -> None:
    write_new(path, (json.dumps(value, indent=2, ensure_ascii=False) + "\n").encode("utf-8"))


def hex_rgb(text: str) -> np.ndarray:
    body = text.lstrip("#")
    return np.array([int(body[i : i + 2], 16) for i in (0, 2, 4)], dtype=np.int16)


def metrics(reference: np.ndarray, candidate: np.ndarray, bounds: list[int]) -> dict:
    left, top, right, bottom = bounds
    if left >= right or top >= bottom or right > reference.shape[1] or bottom > reference.shape[0]:
        raise ValueError(f"invalid ROI bounds {bounds}")
    ref = reference[top:bottom, left:right, :3].astype(np.int16)
    cand = candidate[top:bottom, left:right, :3].astype(np.int16)
    difference = np.abs(ref - cand)
    per_pixel_max = difference.max(axis=2)
    pixels = int((right - left) * (bottom - top))
    changed = per_pixel_max != 0
    outliers = per_pixel_max > 16
    ref_foreground = (ref < FOREGROUND_THRESHOLD).any(axis=2)
    cand_foreground = (cand < FOREGROUND_THRESHOLD).any(axis=2)

    def bbox(mask: np.ndarray) -> list[int] | None:
        ys, xs = np.nonzero(mask)
        if xs.size == 0:
            return None
        return [int(xs.min()), int(ys.min()), int(xs.max()) + 1, int(ys.max()) + 1]

    return {
        "bounds": [left, top, right, bottom],
        "pixels": pixels,
        "rgb_mae": float(difference.mean()),
        "rgb_rmse": float(np.sqrt(np.mean(difference.astype(np.float64) ** 2))),
        "maximum_rgb_difference": int(per_pixel_max.max()),
        "changed_pixels": int(changed.sum()),
        "changed_pixel_fraction": float(changed.mean()),
        "fraction_pixels_max_rgb_difference_above_16": float(outliers.mean()),
        "reference_foreground_pixels": int(ref_foreground.sum()),
        "candidate_foreground_pixels": int(cand_foreground.sum()),
        "reference_foreground_bbox": bbox(ref_foreground),
        "candidate_foreground_bbox": bbox(cand_foreground),
        "alpha_equal": bool(
            np.array_equal(
                reference[top:bottom, left:right, 3],
                candidate[top:bottom, left:right, 3],
            )
        ),
    }


def luma(image: np.ndarray) -> np.ndarray:
    rgb = image[:, :, :3].astype(np.float64)
    return (299.0 * rgb[:, :, 0] + 587.0 * rgb[:, :, 1] + 114.0 * rgb[:, :, 2]) / 1000.0


def ssim(reference: np.ndarray, candidate: np.ndarray) -> float:
    """Luma SSIM over non-overlapping 8x8 blocks; partial edge blocks are ignored."""
    ref = luma(reference)
    cand = luma(candidate)
    height, width = ref.shape
    block_y = min(SSIM_BLOCK, height)
    block_x = min(SSIM_BLOCK, width)
    scores = []
    for top in range(0, height - block_y + 1, block_y):
        for left in range(0, width - block_x + 1, block_x):
            block_ref = ref[top : top + block_y, left : left + block_x]
            block_cand = cand[top : top + block_y, left : left + block_x]
            count = float(block_y * block_x)
            mean_ref = float(block_ref.sum()) / count
            mean_cand = float(block_cand.sum()) / count
            var_ref = max(float((block_ref * block_ref).sum()) / count - mean_ref * mean_ref, 0.0)
            var_cand = max(float((block_cand * block_cand).sum()) / count - mean_cand * mean_cand, 0.0)
            covariance = float((block_ref * block_cand).sum()) / count - mean_ref * mean_cand
            numerator = (2.0 * mean_ref * mean_cand + SSIM_C1) * (2.0 * covariance + SSIM_C2)
            denominator = (
                mean_ref * mean_ref + mean_cand * mean_cand + SSIM_C1
            ) * (var_ref + var_cand + SSIM_C2)
            scores.append(numerator / denominator)
    return float(np.mean(scores)) if scores else 0.0


def region(image: np.ndarray, bounds: list[int]) -> np.ndarray:
    left, top, right, bottom = bounds
    return image[top:bottom, left:right, :3].astype(np.int16)


def count_foreground(image: np.ndarray, bounds: list[int]) -> int:
    return int((region(image, bounds) < FOREGROUND_THRESHOLD).any(axis=2).sum())


def count_color(image: np.ndarray, bounds: list[int], color: str, tolerance: int) -> int:
    target = hex_rgb(color)
    difference = np.abs(region(image, bounds) - target)
    return int((difference.max(axis=2) <= tolerance).sum())


def check_expect(
    name: str,
    expect: str,
    bounds: list[int],
    candidate: np.ndarray,
    reference: np.ndarray,
    background: np.ndarray,
    roi: dict,
) -> list[str]:
    """Return the hard failures for one declared ROI."""
    failures = []
    tolerance = int(roi.get("tolerance_rgb", 8))
    minimum = int(roi.get("min_pixels", 1))
    if expect == "background":
        changed = int((np.abs(region(candidate, bounds) - background).max(axis=2) > 0).sum())
        if changed:
            failures.append(f"ROI {name}: {changed} candidate pixel(s) differ from the clear color")
    elif expect == "foreground":
        found = count_foreground(candidate, bounds)
        if found < minimum:
            failures.append(f"ROI {name}: candidate foreground pixels {found} < {minimum}")
    elif expect == "contains_color":
        found = count_color(candidate, bounds, roi["color"], tolerance)
        if found < minimum:
            failures.append(
                f"ROI {name}: candidate pixels within {tolerance} of {roi['color']} is {found} < {minimum}"
            )
    elif expect == "absent_color":
        found = count_color(candidate, bounds, roi["color"], tolerance)
        if found:
            failures.append(
                f"ROI {name}: candidate has {found} pixel(s) within {tolerance} of {roi['color']}"
            )
    elif expect == "expected_divergence":
        gx_expect = roi["gx_expect"]
        reference_expect = roi["reference_expect"]
        failures.extend(
            check_expect(
                f"{name}(gx)",
                gx_expect,
                bounds,
                candidate,
                reference,
                background,
                roi,
            )
        )
        failures.extend(
            check_expect(
                f"{name}(reference)",
                reference_expect,
                bounds,
                reference,
                candidate,
                background,
                roi,
            )
        )
        if int((np.abs(region(candidate, bounds) - region(reference, bounds)).max(axis=2) > 0).sum()) == 0:
            failures.append(f"ROI {name}: declared divergence but the images are identical there")
    else:
        failures.append(f"ROI {name}: unknown expect {expect!r}")
    return failures


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("scenes", type=Path)
    parser.add_argument("--run", type=Path, required=True)
    arguments = parser.parse_args(argv)

    run = arguments.run.resolve()
    scenes_bytes = arguments.scenes.read_bytes()
    scenes_sha256 = hashlib.sha256(scenes_bytes).hexdigest()
    document = json.loads(scenes_bytes.decode("utf-8"))
    scenes = {scene["name"]: scene for scene in document["scenes"]}

    reference_run_path = run / "reference" / "run.json"
    candidate_run_path = run / "candidate" / "run.json"
    hard_failures: list[str] = []
    missing: list[str] = []
    if not reference_run_path.exists():
        missing.append("reference/run.json")
    if not candidate_run_path.exists():
        missing.append("candidate/run.json")
    if missing:
        record = {
            "schema": "gx.c04.order_clip.comparison/1",
            "status": "NOT_RUN",
            "missing": missing,
            "note": "No comparison was attempted. Run the reference entry and the PlotQ driver first.",
            "thresholds": None,
        }
        write_new_json(run / "comparison.json", record)
        print(f"NOT_RUN: missing {', '.join(missing)}")
        return 0

    reference_run = load_json(reference_run_path)
    candidate_run = load_json(candidate_run_path)
    for label, record in (("reference", reference_run), ("candidate", candidate_run)):
        recorded = record.get("identity", {}).get("scenes_sha256") if label == "reference" else None
        recorded = recorded or record.get("scenes_sha256")
        if recorded != scenes_sha256:
            hard_failures.append(f"{label}: scenes sha256 {recorded} != {scenes_sha256}")
        if record.get("source_commit") not in {None, reference_run.get("identity", {}).get("source_commit")}:
            hard_failures.append(f"{label}: source_commit disagrees with the reference entry")

    candidate_identity = candidate_run.get("source_identity") or {}
    if not candidate_identity:
        hard_failures.append("candidate: run.json has no source_identity")
    else:
        before = candidate_identity.get("before") or {}
        after = candidate_identity.get("after") or {}
        if candidate_identity.get("verified") != "unchanged":
            hard_failures.append(
                f"candidate: source identity verification is "
                f"{candidate_identity.get('verified')!r}"
            )
        for field in ("source_sha256", "program_sha256", "lock_sha256", "input_sha256"):
            if not before.get(field) or before.get(field) != after.get(field):
                hard_failures.append(
                    f"candidate: source identity {field} is missing or changed during the run"
                )
        if before.get("input_sha256") != scenes_sha256:
            hard_failures.append("candidate: input hash disagrees with the scene file")

    frames = []
    incomplete = False
    for scene in document["scenes"]:
        if not scene.get("image", True):
            frames.append(
                {
                    "scene": scene["name"],
                    "status": "NOT_APPLICABLE",
                    "note": "logical-only scene; the PlotQ driver records typed rejections in "
                    "candidate/logical/<scene>.json and Agg has no equivalent input",
                }
            )
            continue
        background = hex_rgb(scene["frame"]["background"])
        for block in scene["frames"]:
            frame_id = block["index"]
            relative = f"{scene['name']}/frame-{frame_id}"
            directory = run / "compare" / scene["name"] / f"frame-{frame_id}"
            reference_path = run / "reference" / scene["name"] / f"frame-{frame_id}" / "reference.png"
            candidate_path = run / "candidate" / scene["name"] / f"frame-{frame_id}" / "candidate.png"
            reference_record_path = (
                run / "reference" / scene["name"] / f"frame-{frame_id}" / "baseline-identity.json"
            )
            candidate_record_path = (
                run / "candidate" / scene["name"] / f"frame-{frame_id}" / "gx-render.json"
            )
            record: dict = {"scene": scene["name"], "frame": frame_id, "path": relative}
            absent = [
                str(path.relative_to(run))
                for path in (
                    reference_path,
                    candidate_path,
                    reference_record_path,
                    candidate_record_path,
                )
                if not path.exists()
            ]
            if absent:
                record["status"] = "NOT_RUN"
                record["missing"] = absent
                incomplete = True
                frames.append(record)
                continue

            reference = np.asarray(Image.open(reference_path).convert("RGBA"))
            candidate = np.asarray(Image.open(candidate_path).convert("RGBA"))
            record["reference_shape"] = list(reference.shape)
            record["candidate_shape"] = list(candidate.shape)
            if reference.shape != candidate.shape:
                record["status"] = "FAIL"
                hard_failures.append(f"{relative}: dimension mismatch")
                frames.append(record)
                continue

            reference_record = load_json(reference_record_path)
            candidate_record = load_json(candidate_record_path)
            if reference_record.get("reference_sha256") != sha256_file(reference_path):
                hard_failures.append(f"{relative}: reference hash mismatch")
            if candidate_record.get("candidate_sha256") != sha256_file(candidate_path):
                hard_failures.append(f"{relative}: candidate hash mismatch")
            declared_order = block.get("expected", {}).get("order")
            if declared_order and reference_record.get("paint_order") != declared_order:
                hard_failures.append(
                    f"{relative}: reference paint order {reference_record.get('paint_order')} "
                    f"!= declared {declared_order}"
                )

            failures: list[str] = []
            whole = metrics(reference, candidate, [0, 0, reference.shape[1], reference.shape[0]])
            rois = []
            for roi in block.get("rois", []):
                roi_metrics = metrics(reference, candidate, roi["bounds"])
                roi_metrics["name"] = roi["name"]
                roi_metrics["expect"] = roi["expect"]
                roi_metrics["note"] = roi.get("note", "")
                failures.extend(
                    check_expect(
                        roi["name"],
                        roi["expect"],
                        roi["bounds"],
                        candidate,
                        reference,
                        background,
                        roi,
                    )
                )
                rois.append(roi_metrics)

            controls = []
            for control in block.get("negative_controls", []):
                control_path = (
                    run
                    / "reference"
                    / scene["name"]
                    / f"frame-{frame_id}"
                    / "negative"
                    / f"{control['name']}.png"
                )
                if not control_path.exists():
                    controls.append(
                        {
                            "name": control["name"],
                            "status": "NOT_RUN",
                            "missing": str(control_path.relative_to(run)),
                        }
                    )
                    failures.append(f"negative control {control['name']}: image missing")
                    continue
                negative = np.asarray(Image.open(control_path).convert("RGBA"))
                if negative.shape != reference.shape:
                    failures.append(f"negative control {control['name']}: dimension mismatch")
                    continue
                roi_bounds = next(
                    (
                        roi["bounds"]
                        for roi in block.get("rois", [])
                        if roi["name"] == control["must_differ_in"]
                    ),
                    None,
                )
                if roi_bounds is None:
                    failures.append(
                        f"negative control {control['name']}: {control['must_differ_in']} is not a declared roi"
                    )
                    continue
                sensitivity = metrics(reference, negative, roi_bounds)
                separation = metrics(candidate, negative, roi_bounds)
                if sensitivity["changed_pixels"] < int(control["min_changed_pixels"]):
                    failures.append(
                        f"negative control {control['name']}: only "
                        f"{sensitivity['changed_pixels']} changed pixel(s) in "
                        f"{control['must_differ_in']}, the scene cannot detect this error"
                    )
                controls.append(
                    {
                        "name": control["name"],
                        "kind": control["kind"],
                        "status": "REVIEW_REQUIRED",
                        "must_differ_in": control["must_differ_in"],
                        "min_changed_pixels": control["min_changed_pixels"],
                        "reference_vs_negative": sensitivity,
                        "candidate_vs_negative": separation,
                        "why": control.get("why", ""),
                    }
                )

            diff = np.abs(
                reference[:, :, :3].astype(np.int16) - candidate[:, :, :3].astype(np.int16)
            ).max(axis=2).astype(np.uint8)
            diff_path = directory / "diff.png"
            write_new(diff_path, _encode_png(diff))

            record.update(
                {
                    "status": "FAIL" if failures else "REVIEW_REQUIRED",
                    "whole_image": whole,
                    "ssim": ssim(reference, candidate),
                    "critical_regions": rois,
                    "negative_controls": controls,
                    "diff": str(diff_path.relative_to(run)),
                    "hard_failures": failures,
                }
            )
            hard_failures.extend(f"{relative}: {failure}" for failure in failures)
            write_new_json(directory / "metrics.json", record)
            frames.append(record)

    if hard_failures:
        status = "FAIL"
    elif incomplete:
        status = "INCOMPLETE"
    elif all(frame.get("status") == "NOT_APPLICABLE" for frame in frames):
        status = "NOT_RUN"
    else:
        status = "REVIEW_REQUIRED"
    comparison = {
        "schema": "gx.c04.order_clip.comparison/1",
        "status": status,
        "scope": "PlotQ C04 ordered clipped frames versus locked official Matplotlib 3.11.2/Agg",
        "thresholds": None,
        "note": "No image threshold is frozen. Clean frames stay REVIEW_REQUIRED; identity, "
        "dimension, declared ROI and scene-sensitivity failures are FAIL; a frame without both "
        "images makes the whole comparison INCOMPLETE.",
        "scenes_sha256": scenes_sha256,
        "candidate_source_identity": candidate_identity,
        "hard_failures": hard_failures,
        "frames": frames,
    }
    write_new_json(run / "comparison.json", comparison)
    write_new(run / "comparison.md", _markdown(comparison, reference_run).encode("utf-8"))
    print(f"status {status}")
    for failure in hard_failures:
        print(f"  - {failure}")
    return 0


def _encode_png(gray: np.ndarray) -> bytes:
    import io

    buffer = io.BytesIO()
    Image.fromarray(gray, mode="L").save(buffer, format="PNG")
    return buffer.getvalue()


def _markdown(comparison: dict, reference_run: dict) -> str:
    identity = reference_run.get("identity", {})
    lines = [
        "# C04 order and clip image comparison",
        "",
        f"- Status: `{comparison['status']}`",
        "- Thresholds: none frozen",
        f"- Reference: Matplotlib {identity.get('matplotlib_version')} / {identity.get('backend')}",
        f"- Matplotlib file: `{identity.get('matplotlib_file')}`",
        "- Candidate: PlotQ offscreen `draw_frame_ordered`, MSAA 4x",
        f"- Scenes sha256: `{comparison['scenes_sha256']}`",
        "",
        "| scene/frame | status | MAE | RMSE | max | changed | SSIM |",
        "|---|---|---:|---:|---:|---:|---:|",
    ]
    for frame in comparison["frames"]:
        label = frame.get("scene", "?") + "/" + str(frame.get("frame", "-"))
        if "whole_image" not in frame:
            lines.append(f"| {label} | {frame.get('status')} | - | - | - | - | - |")
            continue
        whole = frame["whole_image"]
        lines.append(
            f"| {label} | {frame['status']} | {whole['rgb_mae']:.4f} | "
            f"{whole['rgb_rmse']:.4f} | {whole['maximum_rgb_difference']} | "
            f"{whole['changed_pixels']} | {frame['ssim']:.6f} |"
        )
    lines.extend(["", "## Hard failures", ""])
    if comparison["hard_failures"]:
        lines.extend(f"- {failure}" for failure in comparison["hard_failures"])
    else:
        lines.append("- none")
    lines.extend(
        [
            "",
            "A clean report is `REVIEW_REQUIRED`: it records measurements, it does not approve a baseline.",
            "",
        ]
    )
    return "\n".join(lines)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
