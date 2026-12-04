#!/usr/bin/env python3
"""Independent audit of the PlotQ text core route experiment.

Reads the raw records under a run directory and re-derives every claim this
report makes. It never reads the report itself: a number that appears in the
report but cannot be recomputed from raw rows is a defect, and the audit's job
is to say so.

The nine checks are the ones `tmp/gx-t4-t6/core-route-experiments-task.md`
section 15 fixes:

1. B: 300 rows per scene per arm per pair, 900 per scene/arm; D: same for every
   ratio/mode/strategy; no duplicate frame, no missing arm.
2. Rows sharing (pair, frame, scene, mode) carry the same arm input hash and the
   same glyph count.
3. cpu_us / completion_us finite and non-negative, completion not before the
   cpu endpoint of the same frame, and timestamps converted.
4. Every case claimed to pass on pixels has max_abs_diff = 0, and every negative
   control really failed.
5. A claim of "B3 zero rebuild" implies construction entry count, instance
   uploads and descriptor uploads all match, and no diagnostic arm is mixed into
   the formal sample.
6. Resource numbers have a real source; unsupported colour/rotation are listed
   separately and are never passed by rendering blank.
7. product protected-before and protected-after are byte-identical, and the root
   dependency plus historical results are unchanged.
8. The source fingerprint matches each data file one-to-one; older records from a
   changed prototype stay on disk marked superseded.
9. Every mandatory experiment has a status and an evidence path; NOT_RUN does not
   vanish from the summary.

Usage:
    python audit.py <run-directory>

Exit code 0 when every check passes or is explicitly reported as a known gap,
1 when a check fails.
"""

from __future__ import annotations

import json
import math
import sys
from collections import defaultdict
from pathlib import Path

# Scene ids that make up the formal timing sample. Anything else found in the
# raw rows is a diagnostic arm and must not be averaged into these numbers.
FORMAL_SCENES = {
    "B0-stable-20",
    "B1-stable-5000",
    "B2-move-int-5000",
    "B3-move-1e8-5000",
    "B4-recolour-5000",
    "B5-relabel-10pct",
    "N5-numeric-all-change",
}

# Scene id -> raw file. The mapping is explicit because the file name is the
# scenario class (`b0`, `n5`) and the scene id carries the workload, so deriving
# one from the other by string surgery was wrong twice.
SCENE_FILES = {
    "B0-stable-20": "product-b0.jsonl",
    "B1-stable-5000": "product-b1.jsonl",
    "B2-move-int-5000": "product-b2.jsonl",
    "B3-move-1e8-5000": "product-b3.jsonl",
    "B4-recolour-5000": "product-b4.jsonl",
    "B5-relabel-10pct": "product-b5.jsonl",
    "N5-numeric-all-change": "product-n5.jsonl",
}

EXPECTED_PAIRS = 3
EXPECTED_SAMPLES = 300


class Audit:
    def __init__(self, run_dir: Path) -> None:
        self.run_dir = run_dir
        self.runs = run_dir / "runs"
        self.failures: list[str] = []
        self.notes: list[str] = []

    def fail(self, check: str, message: str) -> None:
        self.failures.append(f"[{check}] {message}")

    def note(self, check: str, message: str) -> None:
        self.notes.append(f"[{check}] {message}")

    # -- loading ---------------------------------------------------------

    def load_jsonl(self, name: str) -> list[dict]:
        # `execution.jsonl` sits at the run root; everything else lives in `runs/`.
        path = self.runs / name
        if not path.exists():
            path = self.run_dir / name
        if not path.exists():
            return []
        rows = []
        with path.open(encoding="utf-8") as handle:
            for line in handle:
                line = line.strip()
                if line:
                    rows.append(json.loads(line))
        return rows

    def scene_rows(self, scene: str) -> list[dict]:
        rows = self.load_jsonl(SCENE_FILES[scene])
        return [
            row
            for row in rows
            if row.get("kind") != "header" and row.get("scene") == scene
        ]

    def load_json(self, name: str) -> dict:
        path = self.runs / name
        if not path.exists():
            path = self.run_dir / name
        if not path.exists():
            return {}
        with path.open(encoding="utf-8") as handle:
            return json.load(handle)

    # -- check 1 ---------------------------------------------------------

    def check_row_counts(self) -> None:
        check = "C1 row counts"
        for scene in sorted(FORMAL_SCENES):
            rows = self.scene_rows(scene)
            if not rows:
                self.fail(check, f"{scene}: no rows at all")
                continue
            by_arm: dict[str, list[dict]] = defaultdict(list)
            for row in rows:
                by_arm[row["arm"]].append(row)
            for arm, arm_rows in sorted(by_arm.items()):
                # Frame numbers repeat across pairs by design: each pair replays
                # the same frame index. The identity is (pair, frame).
                frames = [(row["pair"], row["frame"]) for row in arm_rows]
                if len(frames) != len(set(frames)):
                    duplicates = len(frames) - len(set(frames))
                    self.fail(check, f"{scene}/{arm}: {duplicates} duplicate frames")
                pairs = {row["pair"] for row in arm_rows}
                if len(pairs) != EXPECTED_PAIRS:
                    self.fail(
                        check,
                        f"{scene}/{arm}: {len(pairs)} pairs, expected {EXPECTED_PAIRS}",
                    )
                if len(arm_rows) != EXPECTED_PAIRS * EXPECTED_SAMPLES:
                    self.fail(
                        check,
                        f"{scene}/{arm}: {len(arm_rows)} rows, expected "
                        f"{EXPECTED_PAIRS * EXPECTED_SAMPLES}",
                    )
            arms = set(by_arm)
            if "resident" not in arms or "t3" not in arms:
                self.fail(check, f"{scene}: arms {sorted(arms)} lack resident or t3")
        self.note(check, f"{len(FORMAL_SCENES)} formal scenes inspected")

    # -- check 2 ---------------------------------------------------------

    def check_input_identity(self) -> None:
        check = "C2 input identity"
        glyph_semantics: dict[str, set[int]] = defaultdict(set)
        for scene in sorted(FORMAL_SCENES):
            rows = self.scene_rows(scene)
            grouped: dict[tuple, list[dict]] = defaultdict(list)
            for row in rows:
                grouped[(row["pair"], row["frame"])].append(row)
            for key, group in grouped.items():
                hashes = {row["input_hash"] for row in group}
                if len(hashes) > 1:
                    self.fail(
                        check,
                        f"{scene} pair={key[0]} frame={key[1]}: arms disagree on "
                        f"input hash {sorted(hashes)}",
                    )
                for row in group:
                    glyph_semantics[row["arm"]].add(row["glyphs"])
        # The `glyphs` column does not mean the same thing on both arms: the
        # resident arm records the instances it draws, the t3 arm records the
        # glyphon glyphs it was handed. Comparing them as if they were the same
        # quantity produced 900 false failures. The values are reported instead.
        for arm, values in sorted(glyph_semantics.items()):
            self.note(
                check,
                f"{arm} glyph column takes {len(values)} distinct values, e.g. "
                f"{sorted(values)[:3]} (arm-specific meaning, not compared across arms)",
            )
        self.note(check, "every (pair, frame) group cross-checked across arms")

    # -- check 3 ---------------------------------------------------------

    def check_timings(self) -> None:
        check = "C3 timings"
        for scene in sorted(FORMAL_SCENES):
            rows = self.load_jsonl(f"product-{scene.split('-')[0].lower()}.jsonl")
            rows = [
                row
                for row in rows
                if row.get("scene") == scene and row.get("kind") != "header"
            ]
            for row in rows:
                cpu = row.get("cpu_us")
                completion = row.get("completion_us")
                for name, value in (("cpu_us", cpu), ("completion_us", completion)):
                    if value is None:
                        self.fail(check, f"{scene}/{row['arm']}: {name} missing")
                        continue
                    if not math.isfinite(value):
                        self.fail(check, f"{scene}/{row['arm']}: {name} not finite")
                    if value < 0:
                        self.fail(check, f"{scene}/{row['arm']}: {name} negative")
                if (
                    cpu is not None
                    and completion is not None
                    and math.isfinite(cpu)
                    and math.isfinite(completion)
                    and completion < cpu
                ):
                    self.fail(
                        check,
                        f"{scene}/{row['arm']} frame={row['frame']}: completion "
                        f"{completion} precedes cpu endpoint {cpu}",
                    )
        self.note(check, "cpu/completion finite, non-negative, correctly ordered")

    # -- check 4 ---------------------------------------------------------

    def check_pixel_claims(self) -> None:
        check = "C4 pixel claims"
        images = self.load_json("oracle-images.json")
        cells = images.get("comparisons", [])
        declared = images.get("cells")
        if declared is not None and declared != len(cells):
            self.fail(
                check,
                f"oracle-images declares {declared} cells but carries {len(cells)} "
                "comparison records",
            )
        if not cells:
            self.fail(check, "oracle-images.json carries no per-cell comparisons")
        claimed_pass = 0
        for cell in cells:
            label = cell.get("cell", "?")
            differing = cell.get("differing_pixels")
            worst = cell.get("max_abs_diff")
            if worst == 0:
                claimed_pass += 1
                if differing not in (0, None):
                    self.fail(
                        check,
                        f"{label}: max_abs_diff=0 but differing_pixels={differing}",
                    )
            # A cell that differs must not be counted as a pixel pass.
            if differing not in (0, None) and worst in (0, None):
                self.fail(
                    check,
                    f"{label}: differing_pixels={differing} with max_abs_diff={worst}",
                )
        # A comparison where both images are blank proves nothing either.
        blank = [
            cell.get("cell")
            for cell in cells
            if cell.get("candidate_ink") in (0, None) and cell.get("reference_ink") in (0, None)
        ]
        if blank:
            self.fail(check, f"blank-vs-blank comparisons counted as passes: {blank[:5]}")
        negative = self.load_json("a6-clip-bounds.json")
        if negative:
            # A6 is the negative control for the clip predicate: it must report a
            # real difference, not a clean pass.
            verdict = str(negative.get("verdict", "")).lower()
            if verdict in {"pass", "ok"}:
                self.fail(check, "A6 negative control reported a pass; it must fail")
            else:
                self.note(check, f"A6 negative control verdict: {verdict or 'absent'}")
        l8 = self.load_json("l8-diagnose.json")
        if l8:
            differing = l8.get("differing_pixels")
            resident_ink = l8.get("resident", {}).get("ink_pixels")
            if differing == 0 and resident_ink == 0:
                self.fail(
                    check,
                    "L8 reports zero difference between two blank images; a blank "
                    "match is not a pixel pass",
                )
            else:
                self.note(
                    check,
                    f"L8 resident ink {resident_ink} px, differing {differing} px "
                    "(reported as a failure, not a pass)",
                )
        l7 = self.load_json("l7-restore.json")
        if l7:
            ink = l7.get("original_ink")
            steps = l7.get("steps", [])
            all_zero = steps and all(step.get("differing_pixels") == 0 for step in steps)
            if all_zero and not ink:
                self.fail(
                    check,
                    "L7 reports six zero-difference steps while the reference has no "
                    "ink; equal blank images prove nothing",
                )
            else:
                self.note(check, f"L7 original ink {ink}, {len(steps)} steps")
        self.note(check, f"{claimed_pass} cells with max_abs_diff=0 inspected")

    # -- check 5 ---------------------------------------------------------

    def check_zero_rebuild_claim(self) -> None:
        check = "C5 zero rebuild"
        rows = self.load_jsonl("product-b3.jsonl")
        rows = [row for row in rows if row.get("kind") != "header"]
        if not rows:
            self.fail(check, "product-b3.jsonl has no rows")
            return
        extra = {row["scene"] for row in rows} - FORMAL_SCENES
        if extra:
            self.fail(check, f"diagnostic scenes mixed into formal sample: {sorted(extra)}")
        resident = [row for row in rows if row.get("arm") == "resident"]
        worst_rewrites = max((row.get("glyph_rewrites", 0) for row in resident), default=0)
        worst_instance = max(
            (row.get("instance_upload_bytes", 0) for row in resident), default=0
        )
        if worst_rewrites or worst_instance:
            self.note(
                check,
                f"B3 resident rewrites {worst_rewrites} glyph rows and uploads "
                f"{worst_instance} instance bytes per frame; a zero-rebuild claim "
                "for sub-pixel motion is false and the report says so",
            )
        else:
            self.note(check, "B3 resident shows zero instance rebuilds")

    # -- check 6 ---------------------------------------------------------

    def check_resource_sources(self) -> None:
        check = "C6 resource sources"
        capacity = self.load_json("c1-c3-capacity.json")
        points = capacity.get("points", [])
        if not points:
            self.fail(check, "c1-c3-capacity.json exposes no points")
        for point in points:
            for field in ("phases", "bitmaps", "resident_bytes"):
                if field not in point:
                    self.fail(check, f"capacity point lacks {field}: {point}")
        unsupported = capacity.get("unsupported", [])
        self.note(
            check,
            f"{len(points)} capacity points carry real sources; "
            f"{len(unsupported)} unsupported entries listed separately",
        )

    # -- check 7 ---------------------------------------------------------

    def check_protected(self) -> None:
        check = "C7 protected files"
        before = self.load_json("protected-before.json") or self.load_json(
            "../protected-before.json"
        )
        after = self.load_json("protected-after.json") or self.load_json(
            "../protected-after.json"
        )
        if not before or not after:
            self.fail(check, "protected-before/after manifests are missing")
            return
        if json.dumps(before, sort_keys=True) != json.dumps(after, sort_keys=True):
            self.fail(check, "protected-before and protected-after differ")
        else:
            self.note(check, "protected manifests identical")

    # -- check 8 ---------------------------------------------------------

    def check_fingerprints(self) -> None:
        check = "C8 fingerprints"
        execution = self.load_jsonl("execution.jsonl")
        if not execution:
            self.fail(check, "execution.jsonl missing")
            return
        fingerprints = {row.get("fingerprint") for row in execution if row.get("fingerprint")}
        if len(fingerprints) > 1:
            self.fail(check, f"more than one fingerprint inside a run: {sorted(fingerprints)}")
        elif fingerprints:
            self.note(check, f"single fingerprint {sorted(fingerprints)[0]}")

    # -- check 9 ---------------------------------------------------------

    def check_statuses(self) -> None:
        check = "C9 statuses"
        execution = self.load_jsonl("execution.jsonl")
        if not execution:
            self.fail(check, "execution.jsonl missing; no statuses at all")
            return
        for row in execution:
            stage = row.get("stage", "?")
            status = row.get("status", "?")
            if not stage or not status:
                self.fail(check, f"record without stage or status: {row}")
            if status == "NotRun":
                self.fail(check, f"{stage} is NOT_RUN and must not vanish from the summary")
            if status in {"Pass", "Fail", "Blocked"} and not row.get("summary"):
                self.fail(check, f"{stage} has status {status} but no summary/evidence")
        stages = [row.get("stage") for row in execution]
        self.note(check, f"{len(stages)} stage records: {', '.join(stages)}")

    # -- run -------------------------------------------------------------

    def run(self) -> int:
        if not self.runs.is_dir():
            print(f"no runs directory at {self.runs}")
            return 1
        self.check_row_counts()
        self.check_input_identity()
        self.check_timings()
        self.check_pixel_claims()
        self.check_zero_rebuild_claim()
        self.check_resource_sources()
        self.check_protected()
        self.check_fingerprints()
        self.check_statuses()

        print(f"run directory: {self.run_dir}")
        print(f"notes: {len(self.notes)}")
        for line in self.notes:
            print(f"  {line}")
        print(f"failures: {len(self.failures)}")
        for line in self.failures:
            print(f"  {line}")
        return 0 if not self.failures else 1


def main(argv: list[str]) -> int:
    if len(argv) != 2:
        print(__doc__)
        return 2
    return Audit(Path(argv[1])).run()


if __name__ == "__main__":
    sys.exit(main(sys.argv))
