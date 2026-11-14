#!/usr/bin/env python3
"""Drive the short-line instancing measurement matrix.

One process per (scene, arm, round), arm order rotated per round so a slow
warm-up on one arm cannot bias a whole round.

Usage:
    python scripts/run_matrix.py --out ../../output/2026-11-13/<run>
    python scripts/run_matrix.py --out <run> --targeted
"""

from __future__ import annotations

import argparse
import itertools
import json
import subprocess
import sys
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
EXPERIMENT = HERE.parent
BINARY = EXPERIMENT.parent.parent / "output" / "build" / "short-line-instancing" / "release" / "short-line-instancing.exe"

ARMS = ["c0", "c0-opaque", "e1", "e2"]

MAIN_SCENES = [
    "short-n500-opaque-static",
    "short-n500-opaque-update",
    "short-n500-transparent-static",
    "short-n500-transparent-update",
    "short-n2000-opaque-static",
    "short-n2000-opaque-update",
    "short-n2000-transparent-static",
    "short-n2000-transparent-update",
    "short-n5000-opaque-static",
    "short-n5000-opaque-update",
    "short-n5000-transparent-static",
    "short-n5000-transparent-update",
]

TARGETED_SCENES = [
    "pan-scale",
    "single-artist-color",
    "single-artist-alpha",
    "single-artist-width",
    "single-artist-data",
    "reorder",
    "overlap",
    "subpixel",
    "clip-change",
    "degenerate",
    "dash-reject",
    "lifecycle",
    "cross-n16-transparent-static",
    "denseoverlap-n32-transparent-static",
    "self-n1-transparent-static",
]

SCREENING_ROUNDS = 3
CONFIRMATION_ROUNDS = 5


def run_one(scene: str, arm: str, out: Path, round_index: int, verify: bool) -> dict:
    command = [
        str(BINARY),
        "--scene", scene,
        "--arm", arm,
        "--out", str(out),
        "--warmup", "3",
        "--frames", "20",
        "--round", str(round_index),
    ]
    if verify:
        command.append("--verify")
    started = time.perf_counter()
    completed = subprocess.run(command, capture_output=True, text=True)
    elapsed = time.perf_counter() - started
    if completed.returncode != 0:
        return {
            "scene": scene,
            "arm": arm,
            "round": round_index,
            "ok": False,
            "elapsed_s": round(elapsed, 3),
            "stderr": completed.stderr.strip()[-2000:],
        }
    path = out / "runs" / f"{scene}.{arm}.r{round_index}.json"
    status = "missing"
    if path.exists():
        status = json.loads(path.read_text())["status"]
    return {
        "scene": scene,
        "arm": arm,
        "round": round_index,
        "ok": True,
        "status": status,
        "elapsed_s": round(elapsed, 3),
    }


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--out", required=True)
    parser.add_argument("--targeted", action="store_true", help="run the targeted scenes instead of the main matrix")
    parser.add_argument("--rounds", type=int, default=SCREENING_ROUNDS + CONFIRMATION_ROUNDS)
    parser.add_argument("--verify-first-round", action="store_true", default=True)
    parser.add_argument("--no-verify", action="store_true")
    args = parser.parse_args()

    out = Path(args.out).resolve()
    (out / "runs").mkdir(parents=True, exist_ok=True)

    if not BINARY.exists():
        print(f"binary missing: {BINARY}", file=sys.stderr)
        return 1

    scenes = TARGETED_SCENES if args.targeted else MAIN_SCENES
    rounds = 1 if args.targeted else args.rounds
    verify = (not args.no_verify) and (args.targeted or args.verify_first_round)

    total = len(scenes) * len(ARMS) * rounds
    done = 0
    failures: list[dict] = []
    started = time.perf_counter()

    for round_index in range(rounds):
        rotated = [ARMS[(i + round_index) % len(ARMS)] for i in range(len(ARMS))]
        for scene in scenes:
            for arm in rotated:
                result = run_one(scene, arm, out, round_index, verify and round_index == 0)
                done += 1
                if not result["ok"]:
                    failures.append(result)
                    print(f"[{done}/{total}] {scene} {arm} r{round_index} FAILED", flush=True)
                else:
                    print(
                        f"[{done}/{total}] {scene} {arm} r{round_index} "
                        f"status={result['status']} {result['elapsed_s']:.2f}s",
                        flush=True,
                    )

    elapsed = time.perf_counter() - started
    print(f"\ndone in {elapsed / 60:.1f} min, {len(failures)} failures")
    if failures:
        (out / "failures.json").write_text(json.dumps(failures, indent=2))
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
