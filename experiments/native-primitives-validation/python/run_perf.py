#!/usr/bin/env python3
"""Alternate the two performance arms for real and pair them per frame.

The previous round wrote an "AB"/"BA" label without ever running the other arm,
so a ratio compared two different bodies of work. This scheduler runs both arms
itself, in alternating order across rounds:

    round 0: PlotQ then Agg      (AB)
    round 1: Agg then PlotQ      (BA)
    round 2: PlotQ then Agg      (AB)
    ...

Both arms replay the same frozen frame manifest, and every sample carries the
frame's `input_sha`, so a pair is only formed when the two arms ran the same
input. Pairs that disagree on the digest are reported as mismatches instead of
silently averaged.

Usage:

    python run_perf.py --manifest <dir>/frames.json --out <dir> --rounds 5
"""

from __future__ import annotations

import argparse
import json
import os
import statistics
import subprocess
import sys
import time
from datetime import datetime, timezone
from pathlib import Path

REPO = Path(__file__).resolve().parents[3]
DRIVER = REPO / "output" / "build" / "cargo" / "release" / "npv-driver.exe"
PYTHON = REPO / ".venv-baseline" / "Scripts" / "python.exe"
AGG = REPO / "experiments" / "native-primitives-validation" / "python" / "agg_replay.py"
LOCK = REPO / "tmp" / "primitive-spikes" / "gpu.lock"


def percentile(values: list[int], fraction: float) -> int:
    if not values:
        return 0
    ordered = sorted(values)
    index = min(int(round(fraction * (len(ordered) - 1))), len(ordered) - 1)
    return ordered[index]


def run_gx(manifest: Path, round_index: int, order: str, out_dir: Path) -> None:
    arm_dir = out_dir / f"round{round_index}-gx"
    arm_dir.mkdir(parents=True, exist_ok=True)
    command = [
        str(DRIVER),
        "perf-replay",
        "--no-lock",
        "--manifest",
        str(manifest),
        "--round",
        str(round_index),
        "--order",
        order,
        "--output",
        str(arm_dir),
    ]
    print(f"[round {round_index} {order}] gx ...", flush=True)
    subprocess.run(command, check=True)


def run_agg(manifest: Path, round_index: int, order: str, out_dir: Path) -> None:
    arm_dir = out_dir / f"round{round_index}-agg"
    arm_dir.mkdir(parents=True, exist_ok=True)
    target = arm_dir / "agg.jsonl"
    command = [
        str(PYTHON),
        str(AGG),
        "--manifest",
        str(manifest),
        "--round",
        str(round_index),
        "--order",
        order,
        "--out",
        str(target),
    ]
    print(f"[round {round_index} {order}] agg ...", flush=True)
    subprocess.run(command, check=True)


def load(path: Path, value_key: str) -> dict[tuple[str, str, int], dict]:
    rows = {}
    for line in path.read_text(encoding="utf-8").splitlines():
        if not line.strip():
            continue
        row = json.loads(line)
        key = (row["scene"], row["workload"], int(row["frame"]))
        rows[key] = {
            "ns": int(row[value_key]),
            "sha": row["input_sha"],
            "round": int(row["round"]),
            "order": row["order"],
        }
    return rows


def acquire_lock(owner: str, wait_seconds: int = 600):
    """Take the shared GPU lock with an atomic create, then stream it."""
    deadline = time.time() + wait_seconds
    while True:
        try:
            handle = LOCK.open("x", encoding="utf-8")
            handle.write(owner + "\n")
            handle.flush()
            return handle
        except FileExistsError:
            if time.time() > deadline:
                return None
            time.sleep(2)


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--manifest", required=True)
    parser.add_argument("--out", required=True)
    parser.add_argument("--rounds", type=int, default=5)
    args = parser.parse_args()

    manifest = Path(args.manifest).resolve()
    out_dir = Path(args.out).resolve()
    out_dir.mkdir(parents=True, exist_ok=True)

    if not DRIVER.exists():
        print(f"driver missing at {DRIVER}", file=sys.stderr)
        return 2

    owner = f"task=native-primitives-validation/perf pid={os.getpid()} utc={datetime.now(timezone.utc).isoformat()}"
    handle = acquire_lock(owner)
    if handle is None:
        print(f"gpu lock held elsewhere for too long: {LOCK}", file=sys.stderr)
        return 75

    try:
        for round_index in range(args.rounds):
            order = "AB" if round_index % 2 == 0 else "BA"
            if order == "AB":
                run_gx(manifest, round_index, order, out_dir)
                run_agg(manifest, round_index, order, out_dir)
            else:
                run_agg(manifest, round_index, order, out_dir)
                run_gx(manifest, round_index, order, out_dir)
    finally:
        handle.close()
        LOCK.unlink(missing_ok=True)

    rounds = []
    digest_mismatches = 0
    for round_index in range(args.rounds):
        gx = load(out_dir / f"round{round_index}-gx" / "gx.jsonl", "update_to_completion_ns")
        agg = load(out_dir / f"round{round_index}-agg" / "agg.jsonl", "update_to_completion_ns")

        shared = sorted(set(gx) & set(agg))
        paired_gx = []
        paired_agg = []
        mismatched = []
        for key in shared:
            if gx[key]["sha"] != agg[key]["sha"]:
                mismatched.append(key)
                continue
            paired_gx.append(gx[key]["ns"])
            paired_agg.append(agg[key]["ns"])
        digest_mismatches += len(mismatched)

        rounds.append(
            {
                "round": round_index,
                "order": "AB" if round_index % 2 == 0 else "BA",
                "frames_gx": len(gx),
                "frames_agg": len(agg),
                "frames_paired": len(paired_gx),
                "frames_digest_mismatch": len(mismatched),
                "gx_p50_ns": percentile(paired_gx, 0.50),
                "agg_p50_ns": percentile(paired_agg, 0.50),
            }
        )

    summary = {
        "manifest": str(manifest),
        "rounds": rounds,
        "digest_mismatches": digest_mismatches,
        "verdict": "PASS" if digest_mismatches == 0 else "INPUT_MISMATCH",
    }
    (out_dir / "rounds.json").write_text(json.dumps(summary, indent=2), encoding="utf-8")

    print(
        f"scheduler: {len(rounds)} rounds, "
        f"{sum(r['frames_paired'] for r in rounds)} paired frames, "
        f"{digest_mismatches} digest mismatches"
    )
    return 0 if digest_mismatches == 0 else 1


if __name__ == "__main__":
    raise SystemExit(main())
