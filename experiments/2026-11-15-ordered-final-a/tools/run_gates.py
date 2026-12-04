"""Run the MSAA4 double gate over an alpha matrix run (A task).

Usage:
    python tools/run_gates.py <manifest.json> <scenes.json> [--out gates.json]

For every scene the gate compares the PlotQ depth export against the reference
the scene family allows:

    the official Agg canvas   when the canvas can express the scene
    the NumPy composite       only for the display-pixel clip

and runs both gates on that pair. The comparator report and this gate report
are separate files on purpose: the comparator reports similarity, the gate
decides pass or fail.
"""

import argparse
import json
import os
import sys

import numpy as np
from PIL import Image

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import aa_band_gate
import compare_alpha_rgba as C
import semantic_gate


def load_rgba(path):
    return np.asarray(Image.open(path).convert("RGBA")).astype(np.float64)


def reference_for(scene, record):
    """The reference image this scene is judged against, plus its name.

    The official canvas is the baseline wherever it can express the scene. Two
    cases fall through to the NumPy per-artist composite: a display-pixel clip,
    which the canvas cannot apply, and a partially transparent background,
    which the canvas paints as a flat fill instead of compositing.
    """
    background_alpha = record.get("background_alpha", 255)
    canvas, note = C.render_agg_canvas(scene)
    if canvas is not None and background_alpha >= 255:
        return canvas.astype(np.float64), "agg_canvas", note
    composed, _ = C.render_agg_composed(scene)
    reason = "partial_background" if background_alpha < 255 else "clip_unsupported"
    return composed.astype(np.float64), "agg_composed", reason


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

    results = []
    for record in manifest["scenes"]:
        name = record["scene"]
        if name not in scene_by_name:
            continue
        scene = scene_by_name[name]
        got = load_rgba(os.path.join(base, record["depth"]["path"]))
        ref, ref_name, ref_note = reference_for(scene, record)

        semantic = semantic_gate.evaluate(ref, got, scene)
        aa = aa_band_gate.evaluate(ref, got, scene)

        results.append(
            {
                "scene": name,
                "family": aa["family"],
                "reference": ref_name,
                "reference_note": ref_note,
                "semantic": semantic,
                "aa": aa,
                "passed": semantic["passed"] and aa["passed"],
            }
        )

    summary = {
        "scenes": len(results),
        "passed": sum(1 for r in results if r["passed"]),
        "failed": sum(1 for r in results if not r["passed"]),
        "semantic_failures": sum(1 for r in results if not r["semantic"]["passed"]),
        "aa_failures": sum(1 for r in results if not r["aa"]["passed"]),
    }

    report = {
        "manifest": args.manifest,
        "scenes_file": args.scenes,
        "summary": summary,
        "results": results,
    }
    if args.out:
        json.dump(report, open(args.out, "w", encoding="utf-8"), indent=2)
    else:
        json.dump(report, sys.stdout, indent=2)


if __name__ == "__main__":
    main()
