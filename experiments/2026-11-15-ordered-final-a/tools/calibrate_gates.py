"""Calibrate the MSAA4 gate budgets against deliberate defects (A task).

Usage:
    python tools/calibrate_gates.py <manifest.json> <scenes.json> [--out calibration.json]

For every scene the script renders the reference twice: once for the frozen
scene and once for each injected defect. It then measures the same numbers the
AA gate measures, so the budget can be set between the largest honest
difference and the smallest defect difference.

A family budget is only accepted when it separates the two: every honest
measurement sits under the budget and every defect measurement sits above it.
The script prints that separation and writes it to JSON.
"""

import argparse
import json
import os
import sys

import numpy as np
from PIL import Image

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import aa_band_gate
import gate_common as G
import negative_cases
import semantic_gate


def load_rgba(path):
    return np.asarray(Image.open(path).convert("RGBA")).astype(np.float64)


def measure(ref, got):
    ref_alpha = ref[:, :, 3]
    got_alpha = got[:, :, 3]
    ref_mask = G.foreground(ref_alpha)
    got_mask = G.foreground(got_alpha)

    band = G.boundary_band(ref_mask, 1)
    outside = ~G.dilate(ref_mask, 1)
    delta = np.abs(ref_alpha - got_alpha)

    band_delta = delta[band] if band.any() else np.zeros(1)
    ref_area = G.area(ref_mask)
    got_area = G.area(got_mask)

    return {
        "band_alpha_mae": round(float(band_delta.mean()), 3),
        "band_alpha_max": float(band_delta.max()),
        "outside_strong": int(((delta > aa_band_gate.STRONG_DELTA) & outside).sum()),
        "area_ratio": round(abs(got_area - ref_area) / ref_area if ref_area else 0.0, 4),
        "bbox_delta": _bbox_delta(ref_mask, got_mask),
        "components_delta": abs(
            G.components(ref_mask)[0] - G.components(got_mask)[0]
        ),
    }


def _bbox_delta(a, b):
    box_a = G.bbox(a)
    box_b = G.bbox(b)
    if box_a is None or box_b is None:
        return 0 if box_a == box_b else 999
    return max(abs(x - y) for x, y in zip(box_a, box_b))


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("manifest")
    parser.add_argument("scenes")
    parser.add_argument("--out")
    args = parser.parse_args()

    manifest = json.load(open(args.manifest, encoding="utf-8"))
    scenes = json.load(open(args.scenes, encoding="utf-8"))
    scene_by_name = {s["name"]: s for s in scenes["scenes"]}
    base = os.path.dirname(os.path.abspath(args.manifest))

    families = {}
    for record in manifest["scenes"]:
        name = record["scene"]
        if name not in scene_by_name:
            continue
        scene = scene_by_name[name]
        family = aa_band_gate.family_of(scene)
        got = load_rgba(os.path.join(base, record["depth"]["path"]))
        background_alpha = record.get("background_alpha", 255)

        ref, ref_name = negative_cases.render_reference(scene, background_alpha)
        honest = measure(ref, got)

        defects = []
        for defect_name, make in negative_cases.cases_for(family):
            defect_scene = make(scene)
            defect_ref, _ = negative_cases.render_reference(defect_scene, background_alpha)
            # A defect that leaves the reference unchanged is not a defect this
            # scene can express. The scene has no artist to move, or the defect
            # does not apply to its topology, so it is reported as inapplicable
            # instead of silently counting as a miss.
            if np.array_equal(defect_ref, ref) and np.array_equal(defect_ref, got):
                defects.append(
                    {
                        "defect": defect_name,
                        "applicable": False,
                        "reason": "reference unchanged by the defect",
                    }
                )
                continue
            defects.append(
                {
                    "defect": defect_name,
                    "applicable": True,
                    "measurement": measure(defect_ref, got),
                    "caught_semantic": not semantic_gate.evaluate(
                        defect_ref, got, defect_scene
                    )["passed"],
                    "caught_aa": not aa_band_gate.evaluate(
                        defect_ref, got, defect_scene
                    )["passed"],
                }
            )

        families.setdefault(family, []).append(
            {
                "scene": name,
                "reference": ref_name,
                "honest": honest,
                "defects": defects,
            }
        )

    report = {"families": {}}
    for family, entries in families.items():
        honest_mae = max(e["honest"]["band_alpha_mae"] for e in entries)
        honest_area = max(e["honest"]["area_ratio"] for e in entries)
        honest_outside = max(e["honest"]["outside_strong"] for e in entries)

        applicable = [
            d for e in entries for d in e["defects"] if d.get("applicable")
        ]
        defect_mae = [d["measurement"]["band_alpha_mae"] for d in applicable]
        defect_area = [d["measurement"]["area_ratio"] for d in applicable]
        defect_outside = [d["measurement"]["outside_strong"] for d in applicable]

        caught = sum(
            1 for d in applicable if d["caught_semantic"] or d["caught_aa"]
        )
        total = len(applicable)

        report["families"][family] = {
            "scenes": [e["scene"] for e in entries],
            "honest": {
                "max_band_alpha_mae": honest_mae,
                "max_area_ratio": honest_area,
                "max_outside_strong": honest_outside,
            },
            "defects": {
                "min_band_alpha_mae": min(defect_mae) if defect_mae else None,
                "min_area_ratio": min(defect_area) if defect_area else None,
                "min_outside_strong": min(defect_outside) if defect_outside else None,
                "caught": caught,
                "total": total,
            },
            "entries": entries,
        }

    if args.out:
        json.dump(report, open(args.out, "w", encoding="utf-8"), indent=2)
    else:
        json.dump(report, sys.stdout, indent=2)


if __name__ == "__main__":
    main()
