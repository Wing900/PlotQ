"""Command-line entry for the official Matplotlib 3.11.2 oracle.

Input validation and identity helpers import only the standard library. The
Matplotlib imports and the extraction module are loaded after the scene file
has passed validation and the Agg backend has been selected.
"""

from __future__ import annotations

import argparse
import json
import os
import sys
from datetime import datetime, timezone
from pathlib import Path
from typing import Any

from . import identity
from . import input as scenes_input


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        description="Official Matplotlib 3.11.2 C05 linear-axis oracle."
    )
    parser.add_argument("--scenes", required=True, help="Path to scenes.json.")
    parser.add_argument("--output", required=True, help="New oracle JSON path.")
    parser.add_argument(
        "--source-commit",
        required=True,
        help="Expected local ../matplotlib commit; verified against HEAD.",
    )
    parser.add_argument(
        "--source-tree",
        default=None,
        help="Official source checkout; defaults to ../../../matplotlib.",
    )
    parser.add_argument(
        "--allow-dirty-source",
        action="store_true",
        help="Record a dirty source tree instead of failing.",
    )
    parser.add_argument(
        "--draw",
        action="store_true",
        help="Call fig.canvas.draw() before reading transforms.",
    )
    parser.add_argument(
        "--overwrite",
        action="store_true",
        help="Allow replacing an existing output file.",
    )
    parser.add_argument(
        "--only",
        nargs="*",
        default=None,
        help="Optional scene ids for an ad-hoc run; a full reference omits this.",
    )
    return parser.parse_args()


def main() -> int:
    args = parse_args()
    scenes_path = Path(args.scenes).resolve()
    output_path = Path(args.output).resolve()
    if output_path.exists() and not args.overwrite:
        scenes_input.fail(f"output already exists: {output_path} (pass --overwrite)")
    output_path.parent.mkdir(parents=True, exist_ok=True)
    os.environ["MPLCONFIGDIR"] = str(output_path.parent / ".mplconfig")

    scenes_bytes = scenes_path.read_bytes()
    payload = json.loads(scenes_bytes.decode("utf-8"))
    if payload.get("schema_version") != scenes_input.SCHEMA_VERSION:
        scenes_input.fail(
            f"scenes schema_version must be {scenes_input.SCHEMA_VERSION}"
        )
    if payload.get("suite_id") != scenes_input.SUITE_ID:
        scenes_input.fail(f"scenes suite_id must be {scenes_input.SUITE_ID}")
    frozen = payload.get("frozen")
    if not isinstance(frozen, dict):
        scenes_input.fail("scenes.frozen is missing")
    scenes_input.validate_frozen(frozen)

    scenes = payload.get("scenes")
    rejects = payload.get("rejects")
    if not isinstance(scenes, list) or not isinstance(rejects, list):
        scenes_input.fail("scenes and rejects must be arrays")
    scenes_by_id: dict[str, dict[str, Any]] = {}
    for scene in scenes:
        scenes_input.validate_solved_scene(scene, frozen)
        if scene["id"] in scenes_by_id:
            scenes_input.fail(f"duplicate scene id {scene['id']}")
        scenes_by_id[scene["id"]] = scene
    reject_ids = []
    for case in rejects:
        scenes_input.require_keys(
            case,
            ("id", "reject", "base_scene_id", "overrides", "description"),
            "reject",
        )
        if not isinstance(case["overrides"], list) or not case["overrides"]:
            scenes_input.fail(f"reject {case['id']} has no overrides")
        scenes_input.resolve_reject(case, scenes_by_id, frozen)
        reject_ids.append(case["id"])

    if args.only is None:
        selected_ids = [scene["id"] for scene in scenes]
    else:
        known = set(scenes_by_id) | set(reject_ids)
        unknown = set(args.only) - known
        if unknown:
            scenes_input.fail(f"unknown scene ids: {sorted(unknown)}")
        selected_ids = [scene_id for scene_id in args.only if scene_id in scenes_by_id]

    import matplotlib

    matplotlib.use("Agg", force=True)
    import matplotlib as mpl
    import matplotlib.ft2font as ft2font
    import matplotlib.pyplot as plt
    import numpy as np
    from matplotlib.font_manager import FontProperties, findfont

    from . import extract

    if mpl.__version__ != identity.LOCKED_MATPLOTLIB:
        scenes_input.fail(
            f"expected Matplotlib {identity.LOCKED_MATPLOTLIB}, "
            f"got {mpl.__version__}"
        )
    if mpl.get_backend().lower() != "agg":
        scenes_input.fail(f"expected Agg backend, got {mpl.get_backend()}")

    extract.apply_rcparams(frozen)
    actual_rcparams = identity.rc_snapshot(mpl, list(frozen["rcparams"]))
    scenes_input.check_mapping(
        actual_rcparams, frozen["rcparams"], "matplotlib.rcParams"
    )

    source_tree = (
        Path(args.source_tree).resolve()
        if args.source_tree
        else Path(__file__).resolve().parents[4].parent / "matplotlib"
    )
    source = identity.source_identity(
        source_tree, args.source_commit, args.allow_dirty_source
    )
    font = identity.font_identity(FontProperties, findfont, mpl.rcParams)

    reference = {
        "python": sys.version.replace("\n", " "),
        "python_executable": sys.executable,
        "matplotlib_version": mpl.__version__,
        "matplotlib_file": str(Path(mpl.__file__).resolve()),
        "backend": "Agg",
        "numpy_version": np.__version__,
        "freetype_version": str(
            getattr(ft2font, "__freetype_version__", "unknown")
        ),
        "freetype_build_type": str(
            getattr(ft2font, "__freetype_build_type__", "unknown")
        ),
    }

    outputs = []
    for scene in scenes:
        if scene["id"] not in selected_ids:
            continue
        fig = None
        try:
            fig, ax = extract.build_figure(scene)
            extract.configure_spines(ax)
            extract.configure_axis(ax, "x", scene["x"])
            extract.configure_axis(ax, "y", scene["y"])
            if args.draw:
                fig.canvas.draw()
            outputs.append(extract.scene_output(fig, ax, scene, args.draw))
        finally:
            if fig is not None:
                plt.close(fig)

    extract.apply_rcparams(frozen)
    recorded_rcparams = identity.rc_snapshot(mpl, list(frozen["rcparams"]))
    scenes_input.check_mapping(
        recorded_rcparams, frozen["rcparams"], "recorded rcParams"
    )

    entry = Path(__file__).resolve().parents[1] / "official_axes_oracle.py"
    oracle_hashes = identity.oracle_source_hashes(entry)
    result = {
        "schema_version": scenes_input.SCHEMA_VERSION,
        "suite_id": scenes_input.SUITE_ID,
        "generated_by": "official-axes-oracle",
        "generated_at": datetime.now(timezone.utc).isoformat(),
        "identity": {
            "suite_id": scenes_input.SUITE_ID,
            "scenes_sha256": identity.sha256_bytes(scenes_bytes),
            "scenes_path": str(scenes_path),
            "reference": reference,
            "font": font,
            "rcparams": recorded_rcparams,
            "source_reference": source,
            "installed_sources_sha256": identity.installed_source_hashes(
                mpl.__file__
            ),
            "oracle_source_sha256": identity.oracle_source_digest(
                entry, oracle_hashes
            ),
            "oracle_sources_sha256": oracle_hashes,
            "units": dict(identity.UNIT_DECLARATION),
        },
        "selected_ids": selected_ids,
        "skipped_rejects": reject_ids,
        "scenes": outputs,
    }

    output_path.write_text(
        json.dumps(result, indent=2, ensure_ascii=False, allow_nan=False) + "\n",
        encoding="utf-8",
    )
    print(
        f"wrote {len(outputs)} scenes and {len(reject_ids)} skipped rejects "
        f"to {output_path}"
    )
    return 0
