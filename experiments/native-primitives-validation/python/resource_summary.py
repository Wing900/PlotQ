"""Assert the V5 lifecycle invariants from resources/raw.jsonl.

Writes resources/summary.json as a validation report: every stage of every
family with its counters, plus a list of failed assertions. Exits 1 when any
assertion fails, so the step log carries the verdict.
"""

import argparse
import json
from pathlib import Path

FAMILIES = ("marker", "fill", "image", "mixed")

REQUIRED_STAGES = (
    "create",
    "stable-200",
    "grow",
    "delete-half",
    "cancel-frame",
    "recovery",
    "resize-small",
    "resize-large",
    "resize-original",
    "release",
)

OPTIONAL_STAGES = ("reuse-slot", "second-renderer")

STAGE_ALIASES = {
    "resize-small": ("resize-small", "resize-400x300", "resize_400x300"),
    "resize-large": ("resize-large", "resize-1200x900", "resize_1200x900"),
    "resize-original": ("resize-original", "resize-800x600", "resize_800x600"),
    "second-renderer": ("second-renderer", "second_renderer", "isolation"),
}


def load(path):
    records = []
    with path.open("r", encoding="utf-8") as handle:
        for line in handle:
            line = line.strip()
            if line:
                records.append(json.loads(line))
    return records


def stage_key(name):
    for canonical, aliases in STAGE_ALIASES.items():
        if name in aliases:
            return canonical
    return name


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--raw", required=True)
    parser.add_argument("--out", required=True)
    args = parser.parse_args()

    raw_path = Path(args.raw)
    records = load(raw_path)

    by_family = {}
    for record in records:
        family = record.get("family", "unknown")
        by_family.setdefault(family, {})[stage_key(record.get("stage", "unknown"))] = record

    failures = []
    checks = []

    def check(name, ok, detail):
        checks.append({"check": name, "ok": bool(ok), "detail": detail})
        if not ok:
            failures.append(f"{name}: {detail}")

    for family in FAMILIES:
        stages = by_family.get(family)
        if stages is None:
            check(f"{family}/present", False, "family missing from raw records")
            continue

        missing = [s for s in REQUIRED_STAGES if s not in stages]
        check(f"{family}/stages", not missing, f"missing stages {missing}" if missing else "all stages present")

        stable = stages.get("stable-200")
        if stable:
            check(
                f"{family}/stable-200-no-upload",
                stable.get("marker_point_bytes", 0) == 0
                and stable.get("marker_points_scanned", 0) == 0
                and stable.get("fill_geometry_bytes", 0) == 0
                and stable.get("image_matrix_bytes", 0) == 0,
                f"point_bytes={stable.get('marker_point_bytes')} "
                f"scanned={stable.get('marker_points_scanned')} "
                f"fill_geom={stable.get('fill_geometry_bytes')} "
                f"image_matrix={stable.get('image_matrix_bytes')}",
            )
            check(
                f"{family}/stable-200-no-realloc",
                stable.get("marker_buffer_creations", 0) == 0
                and stable.get("fill_buffer_creations", 0) == 0
                and stable.get("image_textures_created", 0) == 0,
                f"marker_buffers={stable.get('marker_buffer_creations')} "
                f"fill_buffers={stable.get('fill_buffer_creations')} "
                f"image_textures={stable.get('image_textures_created')}",
            )

        reuse = stages.get("reuse-slot")
        if reuse:
            check(
                f"{family}/reuse-slot-stale-rejected",
                reuse.get("stale_handle_rejected") is True,
                f"stale_handle_rejected={reuse.get('stale_handle_rejected')}",
            )
            check(
                f"{family}/reuse-slot-new-generation",
                reuse.get("new_generation") is True,
                f"new_generation={reuse.get('new_generation')}",
            )
        else:
            checks.append(
                {
                    "check": f"{family}/reuse-slot",
                    "ok": None,
                    "detail": "stage absent for this family; reported NOT_RUN",
                }
            )

        cancel = stages.get("cancel-frame")
        if cancel:
            check(
                f"{family}/cancel-frame-rejected",
                cancel.get("rejected") is True,
                f"rejected={cancel.get('rejected')}",
            )

        release = stages.get("release")
        if release:
            check(
                f"{family}/release",
                release.get("released") is True,
                f"released={release.get('released')}",
            )

        second = stages.get("second-renderer")
        if second:
            created = (
                second.get("marker_buffer_creations", 0)
                + second.get("fill_buffer_creations", 0)
                + second.get("image_textures_created", 0)
            )
            check(
                f"{family}/second-renderer-isolated",
                created > 0,
                f"fresh resources created={created}",
            )
        else:
            checks.append(
                {
                    "check": f"{family}/second-renderer",
                    "ok": None,
                    "detail": "stage absent from the lifecycle driver; reported NOT_RUN",
                }
            )

    for family, stages in by_family.items():
        for stage, record in stages.items():
            if record.get("process_memory_bytes") is not None:
                continue
            record["process_memory_bytes"] = None

    summary = {
        "raw_records": len(records),
        "families": sorted(by_family),
        "stages": {family: sorted(stages) for family, stages in by_family.items()},
        "process_memory_bytes": None,
        "process_memory_note": "not wired in the driver; recorded as null rather than estimated",
        "checks": checks,
        "failed_checks": failures,
        "verdict": "PASS" if not failures else "FAIL",
        "records": records,
    }

    out_path = Path(args.out)
    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_text(json.dumps(summary, indent=2, sort_keys=True), encoding="utf-8")

    print(f"resources: {len(records)} records, {len(checks)} checks, {len(failures)} failed")
    for item in failures:
        print(f"FAIL {item}")
    return 0 if not failures else 1


if __name__ == "__main__":
    raise SystemExit(main())
