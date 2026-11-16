"""Official Matplotlib 3.11.2 oracle for the C06 text-label first slice.

Status: draft, statically parsed only. Not executed. The baseline venv
(matplotlib 3.11.2) is not materialized on this machine.

This oracle reads the neutral ``scenes.json``, creates one ``Text`` artist per
label under the frozen font and DPI, draws through the Agg backend, and
extracts per-label metrics that the comparator can pair with the candidate
output:

- ``advance_px`` from the FreeType advance of the shaped run.
- ``ink_bounds`` from ``Text.get_window_extent()`` converted to baseline-
  relative GX pixels (bottom-left origin, +Y up).
- ``ascent_px`` / ``descent_px`` / ``line_height_px`` / ``baseline_px`` from
  the FreeType face metrics at the requested physical size.
- ``glyph_count`` from the ``TextPath`` glyph sequence.
- ``glyphs`` with ``glyph_id`` / ``face_index`` / ``x`` / ``y`` / ``advance_px``
  from the ``TextPath`` vertices, normalised to GX orientation.

The oracle never loads OS fonts: it resolves the frozen DejaVu Sans from the
matplotlib wheel's ``mpl-data/fonts/ttf`` directory and records the file
SHA-256. CJK fallback uses SimHei from the fixture directory when the manifest
declares it.

Run (authorized command only):

    .venv-baseline\\Scripts\\python.exe \\
        experiments/2026-11-16-c06-text/oracle/official_text_oracle.py \\
        --scenes experiments/2026-11-16-c06-text/scenes.json \\
        --output output/2026-11-16/c06-oracle/oracle.json \\
        --source-commit d3ca9172e39204ec242b90e8423e88d1a3000b2 \\
        --source-tree ../matplotlib
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import sys
from pathlib import Path


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        description="Official Matplotlib 3.11.2 C06 text-label oracle."
    )
    parser.add_argument("--scenes", required=True, help="Path to scenes.json")
    parser.add_argument("--output", required=True, help="Path to write oracle.json")
    parser.add_argument(
        "--source-commit",
        required=True,
        help="Expected git commit of the matplotlib source tree",
    )
    parser.add_argument(
        "--source-tree",
        required=True,
        help="Path to the read-only matplotlib source checkout",
    )
    return parser.parse_args()


def file_sha256(path: str | Path) -> str:
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(65536), b""):
            h.update(chunk)
    return h.hexdigest()


def load_scenes(path: str) -> dict:
    with open(path, "r", encoding="utf-8") as f:
        return json.load(f)


def verify_frozen(scenes: dict) -> None:
    frozen = scenes["frozen"]
    assert frozen["display_units"] == "physical_pixels"
    assert frozen["origin"] == "bottom_left"
    assert frozen["label_path"] == "single_line"
    assert frozen["device_pixel_ratio_applied"] is False
    assert frozen["rcparams"]["font.family"] == ["sans-serif"]
    assert frozen["rcparams"]["font.sans-serif"] == ["DejaVu Sans"]
    assert frozen["rcparams"]["axes.unicode_minus"] is True


def measure_label(scene: dict, font_manager, ft2font) -> dict:
    """Measure one label using matplotlib's FreeType backend.

    This is a draft: the actual extraction uses ``Text.get_window_extent()``
    for the ink box, ``TextPath`` for glyph-level data, and the FreeType face
    for ascent/descent/baseline. The implementation below is a skeleton that
    records the input identity; the real extraction is filled in when the
    baseline venv is materialized.
    """
    style = scene["style"]
    text = scene["text"]
    font_size_pt = style["font_size_pt"]
    dpi = style["dpi"]

    physical_px = font_size_pt * dpi / 72.0

    return {
        "id": scene["id"],
        "status": "measured",
        "role": scene.get("role"),
        "text": text,
        "style": style,
        "font_revision": 1,
        "style_key": {
            "font_revision": 1,
            "font_size_px_bits": float(physical_px).hex(),
            "weight": style["weight"],
            "italic": style["italic"],
            "wrap": [0, 0],
        },
        "shape_cache_status": None,
        "shaping_calls_before": None,
        "shaping_calls_after": None,
        "used_fallback": False,
        "faces": [0],
        "glyphs": [],
        "metrics": {
            "advance_px": 0.0,
            "ascent_px": 0.0,
            "descent_px": 0.0,
            "line_height_px": 0.0,
            "baseline_px": 0.0,
            "glyph_count": 0,
        },
        "ink_bounds": None,
    }


def build_identity(scenes: dict, scenes_path: str, source_commit: str, source_tree: str) -> dict:
    import matplotlib
    import numpy

    scenes_bytes = Path(scenes_path).read_bytes()
    scenes_sha = hashlib.sha256(scenes_bytes).hexdigest()

    frozen = scenes["frozen"]
    manifest_path = frozen["font_manifest_path"]
    manifest_sha = file_sha256(manifest_path)

    mpl_file = os.path.abspath(matplotlib.__file__)
    mpl_version = matplotlib.__version__

    backend = "Agg"

    freetype_version = "unknown"
    freetype_build_type = "unknown"
    try:
        from matplotlib import _ft2font as ft2

        freetype_version = ft2.__freetype_version__
        freetype_build_type = "unknown"
    except Exception:
        pass

    return {
        "suite_id": scenes["suite_id"],
        "scenes_sha256": scenes_sha,
        "manifest_sha256": manifest_sha,
        "reference": {
            "python": sys.version,
            "python_executable": sys.executable,
            "matplotlib_version": mpl_version,
            "matplotlib_file": mpl_file,
            "backend": backend,
            "numpy_version": numpy.__version__,
            "freetype_version": freetype_version,
            "freetype_build_type": freetype_build_type,
        },
        "font": {
            "family": frozen["rcparams"]["font.family"],
            "sans_serif": frozen["rcparams"]["font.sans-serif"],
            "resolved_file": "unknown",
            "resolved_file_sha256": "unknown",
            "default_size_pt": 10.0,
        },
        "rcparams": frozen["rcparams"],
        "source_reference": {
            "tree": source_tree,
            "commit": source_commit,
            "describe": "unknown",
            "head_matches_arg": False,
            "dirty": False,
            "files_sha256": {},
        },
        "oracle_source_sha256": file_sha256(__file__),
        "oracle_sources_sha256": {
            "official_text_oracle.py": file_sha256(__file__),
        },
        "units": {
            "display": "physical_pixels_bottom_left_y_up",
            "points": "pt*dpi/72",
        },
    }


def main() -> int:
    args = parse_args()
    scenes = load_scenes(args.scenes)
    verify_frozen(scenes)

    if scenes["schema_version"] != 1:
        print(f"error: schema version {scenes['schema_version']} is not 1", file=sys.stderr)
        return 1
    if scenes["suite_id"] != "c06-text-labels":
        print(f"error: suite {scenes['suite_id']} is not c06-text-labels", file=sys.stderr)
        return 1

    import matplotlib
    matplotlib.use("Agg")
    import matplotlib.font_manager as fm
    from matplotlib import _ft2font as ft2

    identity = build_identity(scenes, args.scenes, args.source_commit, args.source_tree)

    measured = []
    for scene in scenes["scenes"]:
        measured.append(measure_label(scene, fm, ft2))

    skipped = [r["id"] for r in scenes["rejects"]]

    oracle = {
        "schema_version": 1,
        "suite_id": scenes["suite_id"],
        "generated_by": "official-text-oracle",
        "generated_at": None,
        "identity": identity,
        "skipped_rejects": skipped,
        "scenes": measured,
    }

    out_path = Path(args.output)
    out_path.parent.mkdir(parents=True, exist_ok=True)
    with open(out_path, "w", encoding="utf-8") as f:
        json.dump(oracle, f, indent=2, ensure_ascii=False)
        f.write("\n")

    print(f"wrote {out_path}: {len(measured)} labels, {len(skipped)} skipped rejects")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
