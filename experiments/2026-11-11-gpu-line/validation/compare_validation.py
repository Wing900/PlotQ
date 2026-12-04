#!/usr/bin/env python3
"""Compare GPU line candidates with locked official Agg references.

The script writes diff images, per-frame metrics and a summary. No image
threshold is frozen here; clean cases remain REVIEW_REQUIRED, while hard
identity/ROI/dimension failures are reported as FAIL.
"""

from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path

import numpy as np
from PIL import Image


def load_json(path: Path) -> dict:
    return json.loads(path.read_text(encoding="utf-8"))


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def metrics(reference: np.ndarray, candidate: np.ndarray, bounds: list[int]) -> dict:
    left, top, right, bottom = bounds
    if left >= right or top >= bottom or right > reference.shape[1] or bottom > reference.shape[0]:
        raise ValueError(f"invalid ROI bounds: {bounds}")
    ref = reference[top:bottom, left:right, :3].astype(np.int16)
    cand = candidate[top:bottom, left:right, :3].astype(np.int16)
    difference = np.abs(ref - cand)
    per_pixel_max = difference.max(axis=2)
    pixels = int((right - left) * (bottom - top))
    changed = per_pixel_max != 0
    outliers = per_pixel_max > 16
    ref_foreground = (ref < 250).any(axis=2)
    cand_foreground = (cand < 250).any(axis=2)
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
        "maximum_rgb_difference": int(per_pixel_max.max()) if pixels else 0,
        "changed_pixel_fraction": float(changed.mean()) if pixels else 0.0,
        "fraction_pixels_max_rgb_difference_above_16": float(outliers.mean()) if pixels else 0.0,
        "reference_foreground_pixels": int(ref_foreground.sum()),
        "candidate_foreground_pixels": int(cand_foreground.sum()),
        "reference_foreground_bbox": bbox(ref_foreground),
        "candidate_foreground_bbox": bbox(cand_foreground),
        "alpha_equal": bool(np.array_equal(reference[top:bottom, left:right, 3], candidate[top:bottom, left:right, 3])),
    }


SSIM_BLOCK = 8
SSIM_C1 = (0.01 * 255.0) ** 2
SSIM_C2 = (0.03 * 255.0) ** 2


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
            bx = ref[top : top + block_y, left : left + block_x]
            by = cand[top : top + block_y, left : left + block_x]
            n = float(block_y * block_x)
            mx = float(bx.sum()) / n
            my = float(by.sum()) / n
            vx = max(float((bx * bx).sum()) / n - mx * mx, 0.0)
            vy = max(float((by * by).sum()) / n - my * my, 0.0)
            covariance = float((bx * by).sum()) / n - mx * my
            numerator = (2.0 * mx * my + SSIM_C1) * (2.0 * covariance + SSIM_C2)
            denominator = (mx * mx + my * my + SSIM_C1) * (vx + vy + SSIM_C2)
            scores.append(numerator / denominator)
    if not scores:
        return 0.0
    return float(np.mean(scores))


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("run_directory", type=Path)
    args = parser.parse_args()
    run = args.run_directory.resolve(strict=True)
    cases_root = run / "cases"
    frames = []
    hard_failures = []
    for frame_path in sorted(cases_root.glob("*/frame-*/frame.json")):
        directory = frame_path.parent
        frame = load_json(frame_path)
        case = directory.parent.name
        frame_id = directory.name
        reference_path = directory / "reference.png"
        candidate_path = directory / "candidate.png"
        render_path = directory / "gx-render.json"
        identity_path = directory / "baseline-identity.json"
        record = {"case": case, "frame": frame_id, "path": str(directory.relative_to(run))}
        if not reference_path.exists() or not candidate_path.exists():
            record["status"] = "NOT_RUN"
            record["missing"] = {
                "reference": not reference_path.exists(),
                "candidate": not candidate_path.exists(),
            }
            hard_failures.append(f"{case}/{frame_id}: missing image")
            frames.append(record)
            continue
        reference = np.asarray(Image.open(reference_path).convert("RGBA"))
        candidate = np.asarray(Image.open(candidate_path).convert("RGBA"))
        record["reference_shape"] = list(reference.shape)
        record["candidate_shape"] = list(candidate.shape)
        if reference.shape != candidate.shape:
            record["status"] = "FAIL"
            hard_failures.append(f"{case}/{frame_id}: dimension mismatch")
            frames.append(record)
            continue
        if identity_path.exists():
            identity = load_json(identity_path)
            if identity.get("reference_sha256") != sha256(reference_path):
                hard_failures.append(f"{case}/{frame_id}: reference hash mismatch")
            if identity.get("input_sha256") != sha256(frame_path):
                hard_failures.append(f"{case}/{frame_id}: input hash mismatch")
        if render_path.exists():
            render = load_json(render_path)
            if render.get("candidate_sha256") != sha256(candidate_path):
                hard_failures.append(f"{case}/{frame_id}: candidate hash mismatch")
        full = metrics(reference, candidate, [0, 0, reference.shape[1], reference.shape[0]])
        rois = []
        for roi in frame.get("rois", []):
            roi_metrics = metrics(reference, candidate, roi["bounds"])
            roi_metrics["name"] = roi["name"]
            roi_metrics["invariant"] = roi["invariant"]
            if roi["invariant"] == "empty" and roi_metrics["candidate_foreground_pixels"] != 0:
                hard_failures.append(f"{case}/{frame_id}: ROI {roi['name']} is not empty")
            rois.append(roi_metrics)
        diff = np.abs(
            reference[:, :, :3].astype(np.int16) - candidate[:, :, :3].astype(np.int16)
        ).max(axis=2).astype(np.uint8)
        diff_path = directory / "diff.png"
        if diff_path.exists():
            raise FileExistsError(f"diff already exists: {diff_path}")
        Image.fromarray(diff, mode="L").save(diff_path)
        record.update(
            {
                "status": "REVIEW_REQUIRED",
                "whole_image": full,
                "critical_regions": rois,
                "ssim": ssim(reference, candidate),
                "diff": str(diff_path.relative_to(run)),
            }
        )
        (directory / "metrics.json").write_text(
            json.dumps(record, indent=2, ensure_ascii=False) + "\n", encoding="utf-8"
        )
        frames.append(record)
    status = "FAIL" if hard_failures else "REVIEW_REQUIRED"
    comparison = {
        "schema_version": 1,
        "status": status,
        "scope": "GPU line offscreen candidates versus locked official Matplotlib 3.11.2/Agg",
        "thresholds": None,
        "note": "No image threshold is frozen. Clean cases remain REVIEW_REQUIRED; hard identity/ROI/dimension failures are FAIL.",
        "hard_failures": hard_failures,
        "frames": frames,
    }
    (run / "comparison.json").write_text(
        json.dumps(comparison, indent=2, ensure_ascii=False) + "\n", encoding="utf-8"
    )
    lines = [
        "# GPU line image comparison",
        "",
        f"- Status: `{status}`",
        "- Thresholds: none frozen",
        "- Reference: official Matplotlib 3.11.2 / Agg",
        "- Candidate: PlotQ offscreen GPU line, MSAA 4x",
        "",
        "| case/frame | MAE | RMSE | max | changed | ref FG | cand FG | ROI hard fail |",
        "|---|---:|---:|---:|---:|---:|---:|---:|",
    ]
    for record in frames:
        if "whole_image" not in record:
            lines.append(f"| {record['case']}/{record['frame']} | - | - | - | - | - | - | missing |")
            continue
        whole = record["whole_image"]
        roi_fail = any(
            roi["invariant"] == "empty" and roi["candidate_foreground_pixels"] != 0
            for roi in record["critical_regions"]
        )
        lines.append(
            "| {case}/{frame} | {mae:.4f} | {rmse:.4f} | {maxdiff} | {changed:.6f} | {ref_fg} | {cand_fg} | {roi} |".format(
                case=record["case"],
                frame=record["frame"],
                mae=whole["rgb_mae"],
                rmse=whole["rgb_rmse"],
                maxdiff=whole["maximum_rgb_difference"],
                changed=whole["changed_pixel_fraction"],
                ref_fg=whole["reference_foreground_pixels"],
                cand_fg=whole["candidate_foreground_pixels"],
                roi="yes" if roi_fail else "no",
            )
        )
    if hard_failures:
        lines.extend(["", "## Hard failures", ""])
        lines.extend(f"- {failure}" for failure in hard_failures)
    lines.extend(
        [
            "",
            "Agg versus MSAA edge coverage is expected to differ. This table does not approve an image threshold or claim acceptance PASS.",
            "",
        ]
    )
    (run / "summary.md").write_text("\n".join(lines), encoding="utf-8")
    print(f"comparison status={status} frames={len(frames)} hard_failures={len(hard_failures)}")


if __name__ == "__main__":
    main()
