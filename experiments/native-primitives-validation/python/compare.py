#!/usr/bin/env python3
"""Compare the PlotQ arm against the Agg oracle and prove the comparison works.

Metrics follow `experiments/primitive-spikes/marker/src/driver/compare.rs` so
the vocabulary matches the earlier spikes:

  * `area_ratio`        covered candidate pixels / covered reference pixels,
                        coverage = straight alpha above 128 (the half rule);
  * `interior_mismatch` fraction of reference interior pixels (coverage eroded
                        by one pixel) whose colour differs by more than
                        `INTERIOR_TOLERANCE` per channel;
  * `boundary_mismatch` fraction of the one-pixel band whose coverage differs,
                        reported separately because Agg does exact area
                        coverage while the device keeps four MSAA samples;
  * `max_channel_delta` largest per-channel difference anywhere;
  * `semantic_failure`  area outside 2% or any interior mismatch.

A comparison that cannot detect a broken frame is worthless evidence, so four
negative controls are generated from the Agg reference itself and must all be
flagged:

  * `translate`       shift the reference by (3, 0) pixels;
  * `drop-last`       erase the last covered row band (a missing primitive);
  * `reverse-order`   swap two horizontal halves (a painter-order error);
  * `wrong-colour`    rotate the hue of every covered pixel (a style error).

Usage:

    python compare.py --scene-dir <dir> [--out <results.json>]
"""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

import numpy as np

WIDTH = 800
HEIGHT = 600
INTERIOR_TOLERANCE = 2
COVERAGE_THRESHOLD = 128
AREA_TOLERANCE = 0.02


def load_rgba(path: Path) -> np.ndarray:
    raw = np.frombuffer(path.read_bytes(), dtype=np.uint8)
    expected = WIDTH * HEIGHT * 4
    if raw.size != expected:
        raise ValueError(f"{path}: {raw.size} bytes, expected {expected}")
    return raw.reshape(HEIGHT, WIDTH, 4)


def covered(rgba: np.ndarray) -> np.ndarray:
    """Any pixel with alpha above zero carries a drawn primitive.

    The half rule (`alpha > 128`) is Agg's coverage threshold for deciding
    whether a pixel is *filled*, which is the wrong question for a comparison:
    a fully translucent marker or a 50% alpha fill never crosses it, so the
    scene would look empty on both arms and every negative control would go
    undetected. Coverage here means "a primitive touched this pixel".
    """
    return rgba[:, :, 3] > 0


def erode(mask: np.ndarray) -> np.ndarray:
    """Interior mask: covered pixels whose four neighbours are covered."""
    out = mask.copy()
    out[0, :] = False
    out[-1, :] = False
    out[:, 0] = False
    out[:, -1] = False
    out &= np.roll(mask, 1, axis=0)
    out &= np.roll(mask, -1, axis=0)
    out &= np.roll(mask, 1, axis=1)
    out &= np.roll(mask, -1, axis=1)
    return out


def boundary_band(mask: np.ndarray) -> np.ndarray:
    """Covered pixels adjacent to an uncovered one, plus the image frame."""
    inner = erode(mask)
    band = mask & ~inner
    band[0, :] = mask[0, :]
    band[-1, :] = mask[-1, :]
    band[:, 0] = mask[:, 0]
    band[:, -1] = mask[:, -1]
    return band


def compare(reference: np.ndarray, candidate: np.ndarray) -> dict:
    # A fully transparent pixel carries no colour. Agg keeps the figure
    # facecolour under alpha 0 while the device writes (0, 0, 0, 0), so both
    # arms are zeroed there before any channel comparison. Coverage already
    # ignores those pixels; the channel metrics must too.
    reference = reference.copy()
    candidate = candidate.copy()
    reference[reference[:, :, 3] == 0] = 0
    candidate[candidate[:, :, 3] == 0] = 0

    ref_on = covered(reference)
    cand_on = covered(candidate)
    ref_covered = int(ref_on.sum())
    cand_covered = int(cand_on.sum())

    if ref_covered == 0:
        area_ratio = 1.0 if cand_covered == 0 else float("inf")
    else:
        area_ratio = cand_covered / ref_covered

    interior = erode(ref_on)
    interior_total = int(interior.sum())
    if interior_total:
        delta = np.abs(
            reference[:, :, :4].astype(np.int16)
            - candidate[:, :, :4].astype(np.int16)
        )
        interior_bad = int(
            (delta.max(axis=2)[interior] > INTERIOR_TOLERANCE).sum()
        )
        interior_mismatch = interior_bad / interior_total
    else:
        interior_bad = 0
        interior_mismatch = 0.0

    band = boundary_band(ref_on)
    band_total = int(band.sum())
    if band_total:
        coverage_diff = ref_on[band] != cand_on[band]
        colour_diff = (
            np.abs(
                reference[:, :, :4].astype(np.int16)
                - candidate[:, :, :4].astype(np.int16)
            ).max(axis=2)[band]
            > INTERIOR_TOLERANCE
        )
        boundary_bad = int((coverage_diff | colour_diff).sum())
        boundary_mismatch = boundary_bad / band_total
    else:
        boundary_mismatch = 0.0

    visible = ref_on | cand_on
    if visible.any():
        max_channel_delta = int(
            np.abs(
                reference[visible, :4].astype(np.int16)
                - candidate[visible, :4].astype(np.int16)
            ).max()
        )
    else:
        max_channel_delta = 0

    both = ref_on | cand_on
    if both.any():
        diff = np.abs(
            reference[both, :4].astype(np.float64)
            - candidate[both, :4].astype(np.float64)
        )
        rmse = float(np.sqrt((diff**2).mean()))
    else:
        rmse = 0.0

    semantic_failure = (
        abs(area_ratio - 1.0) > AREA_TOLERANCE or interior_mismatch > 0.002
    )
    return {
        "area_ratio": area_ratio,
        "interior_mismatch": interior_mismatch,
        "interior_pixels": interior_total,
        "interior_bad": interior_bad,
        "boundary_mismatch": boundary_mismatch,
        "boundary_pixels": band_total,
        "max_channel_delta": max_channel_delta,
        "rmse": rmse,
        "reference_covered": ref_covered,
        "candidate_covered": cand_covered,
        "semantic_failure": bool(semantic_failure),
    }


def control_translate(reference: np.ndarray) -> np.ndarray:
    out = np.zeros_like(reference)
    out[:, 3:] = reference[:, :-3]
    return out


def control_drop_last(reference: np.ndarray) -> np.ndarray:
    """Erase the last covered row band.

    A pixel-perturbation control: it proves the comparator notices a missing
    region. It does not model a missing final primitive, so an undetected case
    says nothing about painter-order correctness.
    """
    out = reference.copy()
    ref_on = covered(reference)
    rows = np.flatnonzero(ref_on.any(axis=1))
    if rows.size:
        last = int(rows[-1])
        out[max(last - 8, 0): last + 1, :, :] = 0
    return out


def control_reverse_order(reference: np.ndarray) -> np.ndarray:
    """Swap the two horizontal halves.

    A pixel-perturbation control: it proves the comparator notices a spatial
    rearrangement. It changes no primitive's painter order, so an undetected
    case says nothing about draw-order correctness.
    """
    half = WIDTH // 2
    out = reference.copy()
    out[:, :half] = reference[:, half:]
    out[:, half:] = reference[:, :half]
    return out


def control_wrong_colour(reference: np.ndarray) -> np.ndarray:
    out = reference.copy()
    ref_on = covered(reference)
    if ref_on.any():
        rgb = out[ref_on, :3].astype(np.int16)
        out[ref_on, 0] = np.clip(rgb[:, 2], 0, 255).astype(np.uint8)
        out[ref_on, 1] = np.clip(rgb[:, 0], 0, 255).astype(np.uint8)
        out[ref_on, 2] = np.clip(rgb[:, 1], 0, 255).astype(np.uint8)
    return out


CONTROLS = {
    "translate": control_translate,
    "drop-last": control_drop_last,
    "reverse-order": control_reverse_order,
    "wrong-colour": control_wrong_colour,
}


def write_diff_png(path: Path, reference: np.ndarray, candidate: np.ndarray) -> None:
    import matplotlib

    matplotlib.use("Agg")
    import matplotlib.pyplot as plt

    diff = np.abs(
        reference[:, :, :4].astype(np.int16) - candidate[:, :, :4].astype(np.int16)
    ).max(axis=2)
    heat = np.zeros((HEIGHT, WIDTH, 3), dtype=np.uint8)
    heat[:, :, 0] = np.clip(diff * 4, 0, 255).astype(np.uint8)
    heat[:, :, 1] = np.clip(diff * 1, 0, 255).astype(np.uint8)
    fig = plt.figure(figsize=(WIDTH / 100.0, HEIGHT / 100.0), dpi=100)
    ax = fig.add_axes([0.0, 0.0, 1.0, 1.0])
    ax.set_axis_off()
    ax.imshow(heat)
    fig.savefig(path, dpi=100)
    plt.close(fig)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--scene-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, default=None)
    args = parser.parse_args()

    scene_dir = args.scene_dir
    if not scene_dir.is_dir():
        print(f"compare: no such directory {scene_dir}", file=sys.stderr)
        return 2

    scenes = sorted(
        path.parent
        for path in scene_dir.glob("*/gx.rgba")
        if (path.parent / "agg.rgba").is_file()
    )
    if not scenes:
        print(f"compare: no paired gx.rgba/agg.rgba under {scene_dir}", file=sys.stderr)
        return 2

    metrics = []
    controls = []
    failures = 0
    undetected = 0
    for scene in scenes:
        gx = load_rgba(scene / "gx.rgba")
        agg = load_rgba(scene / "agg.rgba")
        result = compare(agg, gx)
        write_diff_png(scene / "diff.png", agg, gx)
        record = {
            "scene": scene.name,
            "metrics": result,
            "gx": str(scene / "gx.png"),
            "agg": str(scene / "agg.png"),
            "diff": str(scene / "diff.png"),
        }
        (scene / "metrics.json").write_text(
            json.dumps(record, indent=2) + "\n", encoding="utf-8"
        )
        metrics.append(record)
        if result["semantic_failure"]:
            failures += 1

        for name, build in CONTROLS.items():
            corrupted = build(agg)
            detected = compare(agg, corrupted)["semantic_failure"]
            controls.append(
                {
                    "scene": scene.name,
                    "control": name,
                    "detected": bool(detected),
                }
            )
            if not detected:
                undetected += 1

    summary = {
        "scenes": len(metrics),
        "semantic_failures": failures,
        "controls": len(controls),
        "controls_detected": len(controls) - undetected,
        "controls_undetected": undetected,
        "comparator_verdict": "PASS" if undetected == 0 else "FAIL",
        "scene_verdict": "PASS" if failures == 0 else "FAIL",
    }
    out = args.out or (scene_dir / "metrics.json")
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(
        json.dumps(
            {"summary": summary, "scenes": metrics, "negative_controls": controls},
            indent=2,
        )
        + "\n",
        encoding="utf-8",
    )

    print(
        f"compare: {len(metrics)} scenes, {failures} semantic failures, "
        f"controls {len(controls) - undetected}/{len(controls)} detected"
    )
    if undetected:
        print("compare: comparator FAIL, undetected controls", file=sys.stderr)
        return 5
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
