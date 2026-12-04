#!/usr/bin/env python3
"""Run the C04 composite paired benchmark and write one evidence directory.

Each round runs the official Agg baseline and the PlotQ candidate as separate
processes, alternating which side goes first, so a warming clock or a background
task cannot favour one side consistently. Both sides read the same frozen
workload file, stop at render-target completion, and record zero pixel readback.

Usage:
    .venv-baseline/Scripts/python.exe \\
        experiments/2026-11-12-c04-order-clip/benchmark/run_paired.py \\
        --run output/2026-11-12/<stamp>-c04-composite-paired \\
        --rounds 5

The run directory must not exist. Every file is created new.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import math
import os
import platform
import statistics
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
EXPERIMENT = ROOT / "experiments/2026-11-12-c04-order-clip"
SCENES = EXPERIMENT / "scenes"
REFERENCE = EXPERIMENT / "reference" / "paired_agg_composite.py"
CANDIDATE = ROOT / "output/build/cargo/release" / (
    "c04-composite-paired.exe" if os.name == "nt" else "c04-composite-paired"
)
BASELINE = ROOT / (
    ".venv-baseline/Scripts/python.exe" if os.name == "nt" else ".venv-baseline/bin/python"
)
ENDPOINT = "update_and_draw_to_render_target_completion"
SCHEMA = "gx.c04.composite_timing/1"
PAIRED_SCHEMA = "gx.c04.composite_paired/1"

sys.path.insert(0, str(EXPERIMENT / "compare"))


def sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for block in iter(lambda: stream.read(1 << 20), b""):
            digest.update(block)
    return digest.hexdigest()


def write_new_json(path: Path, value: object) -> None:
    with path.open("x", encoding="utf-8", newline="\n") as stream:
        json.dump(value, stream, indent=2)
        stream.write("\n")


def stats(samples: list[int]) -> dict:
    ordered = sorted(samples)
    n = len(ordered)
    return {
        "n": n,
        "min_ns": ordered[0],
        "median_ns": ordered[n // 2],
        "p95_ns": ordered[math.ceil(0.95 * n) - 1],
        "max_ns": ordered[-1],
        "mean_ns": int(sum(ordered) / n),
    }


def run_side(
    side: str,
    workload: Path,
    output: Path,
    log: Path,
    verify_png: Path | None,
) -> dict:
    if side == "candidate":
        command = [str(CANDIDATE), str(workload), str(output)]
    else:
        command = [str(BASELINE), str(REFERENCE), str(workload), str(output)]
    if verify_png is not None:
        command += ["--verify-png", str(verify_png)]
    with log.open("x", encoding="utf-8", newline="\n") as stream:
        completed = subprocess.run(
            command,
            cwd=ROOT,
            stdout=stream,
            stderr=subprocess.STDOUT,
            text=True,
            timeout=1800,
        )
    if completed.returncode != 0:
        raise SystemExit(f"{side} failed with exit {completed.returncode}; see {log}")
    if not output.exists():
        raise SystemExit(f"{side} did not write {output}")
    return json.loads(output.read_text(encoding="utf-8"))


def check_side(side: str, record: dict, workload: dict, input_sha256: str) -> None:
    if record.get("endpoint") != ENDPOINT:
        raise SystemExit(f"{side}: unexpected endpoint {record.get('endpoint')}")
    if record.get("input_sha256") != input_sha256:
        raise SystemExit(f"{side}: workload hash mismatch")
    if record.get("pixel_readback_bytes") != 0 or record.get("readback_calls") != 0:
        raise SystemExit(f"{side}: the endpoint performed pixel readback")
    if len(record.get("samples_ns", [])) != workload["measured_frames"]:
        raise SystemExit(f"{side}: sample count differs from measured frames")
    mask = record.get("change_mask", [])
    if not isinstance(mask, list) or len(mask) != len(workload["artists"]):
        raise SystemExit(f"{side}: change mask does not cover every artist")
    for entry in mask:
        if set(entry) != {
            "slot",
            "kind",
            "data_changed",
            "path_changed",
            "alpha_changed",
        }:
            raise SystemExit(f"{side}: malformed change-mask entry")
        if any(
            not isinstance(entry[key], bool)
            for key in ("data_changed", "path_changed", "alpha_changed")
        ):
            raise SystemExit(f"{side}: change mask is not boolean")
    counts = record.get("update_counts", [])
    if not isinstance(counts, list) or len(counts) != workload["measured_frames"]:
        raise SystemExit(f"{side}: update counts do not cover every measured frame")
    for entry in counts:
        if set(entry) != {"data_updates", "path_updates", "alpha_updates"}:
            raise SystemExit(f"{side}: malformed update-count entry")
        if any(
            not isinstance(entry[key], int) or isinstance(entry[key], bool)
            for key in ("data_updates", "path_updates", "alpha_updates")
        ):
            raise SystemExit(f"{side}: update count is not an integer")
    if record.get("workload") != workload["id"]:
        raise SystemExit(f"{side}: workload id mismatch")
    if side == "candidate":
        identity = record.get("source_identity", {})
        if identity.get("verified") != "unchanged":
            raise SystemExit("candidate: source identity changed during the run")
        if record.get("identity", {}).get("release") is not True:
            raise SystemExit("candidate: not a release build")
        if not record.get("work", []) or any(
            frame["pixel_readback_bytes"] != 0 or frame["readback_calls"] != 0
            for frame in record["work"]
        ):
            raise SystemExit("candidate: per-frame work reports readback")
        if record.get("order") != [4, 0, 1, 2, 3]:
            raise SystemExit(f"candidate: unexpected paint order {record.get('order')}")


def check_update_symmetry(
    baseline: dict, candidate: dict, workload: dict
) -> dict:
    """Both sides must derive the same mask and perform the same updates."""
    masks = baseline["change_mask"]
    slots = [entry["slot"] for entry in workload["artists"]]
    if [entry["slot"] for entry in masks] != slots:
        raise SystemExit("baseline: change mask slots differ from the workload order")
    if any(
        entry["kind"] != artist["kind"]
        for entry, artist in zip(masks, workload["artists"])
    ):
        raise SystemExit("baseline: change mask kinds differ from the workload")
    if candidate["change_mask"] != masks:
        raise SystemExit("candidate: change mask differs from the baseline")
    counts = baseline["update_counts"]
    if candidate["update_counts"] != counts:
        raise SystemExit("candidate: per-frame update counts differ from the baseline")

    expected = (
        sum(1 for entry in masks if entry["data_changed"]),
        sum(1 for entry in masks if entry["path_changed"]),
        sum(1 for entry in masks if entry["alpha_changed"]),
    )
    # The loop starts on `artists`, and warmup is at least one frame, so every
    # measured frame commits one of the two states and applies the full mask.
    for frame, entry in enumerate(counts):
        actual = (
            entry.get("data_updates"),
            entry.get("path_updates"),
            entry.get("alpha_updates"),
        )
        if actual != expected:
            raise SystemExit(
                f"update counts at frame {frame} are {actual}, expected {expected}"
            )

    data_total = sum(entry["data_updates"] for entry in counts)
    path_total = sum(entry["path_updates"] for entry in counts)
    alpha_total = sum(entry["alpha_updates"] for entry in counts)
    if workload["id"].endswith("-alpha"):
        if data_total or path_total:
            raise SystemExit("alpha workload replaced data or path geometry")
        if not alpha_total:
            raise SystemExit("alpha workload performed no alpha update")
    else:
        if alpha_total:
            raise SystemExit("geometry workload performed an alpha update")
        if not data_total and not path_total:
            raise SystemExit("geometry workload performed no geometry update")
    return {
        "artists": len(masks),
        "frames_checked": len(counts),
        "data_updates": data_total,
        "path_updates": path_total,
        "alpha_updates": alpha_total,
    }


def scene_agreement(baseline_png: Path, candidate_png: Path) -> dict:
    import numpy as np
    from PIL import Image
    from compare_c04_images import metrics, ssim

    reference = np.asarray(Image.open(baseline_png).convert("RGBA")).astype(np.int16)
    candidate = np.asarray(Image.open(candidate_png).convert("RGBA")).astype(np.int16)
    if reference.shape != candidate.shape:
        raise SystemExit(
            f"verify images differ in shape: {reference.shape} vs {candidate.shape}"
        )
    height, width = reference.shape[:2]
    value = metrics(reference, candidate, [0, 0, width, height])
    value["ssim"] = ssim(reference, candidate)
    return value


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--run", required=True)
    parser.add_argument("--rounds", type=int, default=5)
    parser.add_argument(
        "--workloads",
        nargs="+",
        default=["timing-alpha.json", "timing-geometry.json"],
    )
    arguments = parser.parse_args()
    if arguments.rounds < 5:
        raise SystemExit("paired acceptance requires at least five rounds")
    run = Path(arguments.run)
    if run.exists():
        raise SystemExit(f"{run} already exists; paired evidence is never overwritten")
    if not CANDIDATE.exists():
        raise SystemExit(f"missing candidate binary {CANDIDATE}; build it first")
    if not BASELINE.exists():
        raise SystemExit(f"missing baseline interpreter {BASELINE}")
    newest_source = max(
        path.stat().st_mtime
        for base in (ROOT / "src-core", EXPERIMENT / "gx-driver" / "src")
        for path in base.rglob("*")
        if path.is_file() and "target" not in path.parts
    )
    if CANDIDATE.stat().st_mtime < newest_source:
        raise SystemExit(
            "the candidate binary is older than the newest source file; rebuild it"
        )

    (run / "paired").mkdir(parents=True)
    (run / "logs").mkdir()
    (run / "verify").mkdir()

    workloads = []
    for name in arguments.workloads:
        path = SCENES / name
        if not path.exists():
            raise SystemExit(f"missing workload {path}")
        raw = path.read_bytes()
        workload = json.loads(raw)
        if workload.get("schema") != SCHEMA:
            raise SystemExit(f"{path}: unexpected schema")
        workloads.append(
            (path, workload, hashlib.sha256(raw).hexdigest())
        )

    records: list[dict] = []
    for path, workload, input_sha256 in workloads:
        identifier = workload["id"]
        rounds = []
        verify_images: dict[str, Path] = {}
        for round_index in range(arguments.rounds):
            order = (
                ["baseline", "candidate"]
                if round_index % 2 == 0
                else ["candidate", "baseline"]
            )
            round_record = {"round": round_index, "order": order}
            records_this_round: dict[str, dict] = {}
            for side in order:
                output = run / "paired" / f"{identifier}-r{round_index}-{side}.json"
                log = run / "logs" / f"{identifier}-r{round_index}-{side}.log"
                verify = None
                if round_index == 0:
                    verify = run / "verify" / f"{identifier}-{side}.png"
                record = run_side(side, path, output, log, verify)
                check_side(side, record, workload, input_sha256)
                records_this_round[side] = record
                if verify is not None:
                    if not verify.exists():
                        raise SystemExit(f"{side}: missing verify image {verify}")
                    verify_images[side] = verify
                round_record[side] = {
                    "file": str(output.relative_to(run)).replace(os.sep, "/"),
                    "samples": stats(record["samples_ns"]),
                    "peak_rss_bytes": record.get("peak_rss_bytes"),
                    "identity": record.get("identity"),
                }
            round_record["update_symmetry"] = check_update_symmetry(
                records_this_round["baseline"],
                records_this_round["candidate"],
                workload,
            )
            if round_index == 0:
                round_record["scene_agreement"] = scene_agreement(
                    verify_images["baseline"], verify_images["candidate"]
                )
            ratio_median = (
                round_record["baseline"]["samples"]["median_ns"]
                / round_record["candidate"]["samples"]["median_ns"]
            )
            ratio_p95 = (
                round_record["baseline"]["samples"]["p95_ns"]
                / round_record["candidate"]["samples"]["p95_ns"]
            )
            round_record["speedup_median"] = ratio_median
            round_record["speedup_p95"] = ratio_p95
            rounds.append(round_record)
        medians = [entry["speedup_median"] for entry in rounds]
        p95s = [entry["speedup_p95"] for entry in rounds]
        records.append(
            {
                "id": identifier,
                "input_path": str(path.relative_to(ROOT)).replace(os.sep, "/"),
                "input_sha256": input_sha256,
                "frame": workload["frame"],
                "warmup_frames": workload["warmup_frames"],
                "measured_frames": workload["measured_frames"],
                "rounds": rounds,
                "aggregate": {
                    "rounds": len(rounds),
                    "speedup_median": statistics.median(medians),
                    "speedup_median_min": min(medians),
                    "speedup_median_max": max(medians),
                    "speedup_p95": statistics.median(p95s),
                    "speedup_p95_min": min(p95s),
                    "speedup_p95_max": max(p95s),
                    "candidate_median_ns": statistics.median(
                        entry["candidate"]["samples"]["median_ns"] for entry in rounds
                    ),
                    "baseline_median_ns": statistics.median(
                        entry["baseline"]["samples"]["median_ns"] for entry in rounds
                    ),
                },
            }
        )

    environment = {
        "platform": platform.platform(),
        "machine": platform.machine(),
        "processor": platform.processor(),
        "python": sys.version.split()[0],
        "cpu_count": os.cpu_count(),
        "candidate": str(CANDIDATE.relative_to(ROOT)).replace(os.sep, "/"),
        "candidate_sha256": sha256_file(CANDIDATE),
        "baseline": str(BASELINE.relative_to(ROOT)).replace(os.sep, "/"),
        "baseline_sha256": sha256_file(BASELINE),
        "reference_script": str(REFERENCE.relative_to(ROOT)).replace(os.sep, "/"),
        "reference_sha256": sha256_file(REFERENCE),
    }
    result = {
        "schema": PAIRED_SCHEMA,
        "endpoint": ENDPOINT,
        "rounds": arguments.rounds,
        "workloads": records,
        "environment": environment,
        "note": (
            "Both sides stop at render-target completion and record zero pixel "
            "readback. Each side derives its per-artist change mask from the same "
            "frozen workload; the runner rejects a round unless both sides report "
            "the same mask and the same per-frame data/path/alpha update counts. "
            "Speedup is baseline_median / candidate_median, so a value above 1 "
            "means the candidate frame finished sooner. No threshold is assigned "
            "here."
        ),
    }
    write_new_json(run / "performance.json", result)
    (run / "performance.md").write_text(markdown(result), encoding="utf-8", newline="\n")
    print(f"wrote {run / 'performance.json'}")
    for workload in records:
        print(
            f"{workload['id']}: speedup median {workload['aggregate']['speedup_median']:.3f} "
            f"({workload['aggregate']['speedup_median_min']:.3f}"
            f"..{workload['aggregate']['speedup_median_max']:.3f})"
        )
    return 0


def markdown(result: dict) -> str:
    lines = [
        "# C04 composite paired benchmark",
        "",
        f"- endpoint: `{result['endpoint']}`",
        f"- rounds per workload: {result['rounds']} (order alternates each round)",
        "- speedup = baseline median / candidate median; above 1 means PlotQ finished sooner",
        "",
    ]
    for workload in result["workloads"]:
        lines += [
            f"## {workload['id']}",
            "",
            f"Input `{workload['input_path']}` sha256 `{workload['input_sha256'][:16]}...`, "
            f"{workload['frame']['width']}x{workload['frame']['height']} "
            f"@ {workload['frame']['dpi']} dpi, MSAA{workload['frame']['sample_count']}, "
            f"{workload['warmup_frames']} warmup + {workload['measured_frames']} measured frames.",
            "",
            "| round | order | baseline median ms | candidate median ms | speedup median | speedup p95 |",
            "|---|---|---|---|---|---|",
        ]
        for entry in workload["rounds"]:
            lines.append(
                "| {round} | {order} | {baseline:.3f} | {candidate:.3f} | {median:.3f} | {p95:.3f} |".format(
                    round=entry["round"],
                    order=" -> ".join(entry["order"]),
                    baseline=entry["baseline"]["samples"]["median_ns"] / 1e6,
                    candidate=entry["candidate"]["samples"]["median_ns"] / 1e6,
                    median=entry["speedup_median"],
                    p95=entry["speedup_p95"],
                )
            )
        aggregate = workload["aggregate"]
        lines += [
            "",
            f"Aggregate speedup median {aggregate['speedup_median']:.3f} "
            f"(range {aggregate['speedup_median_min']:.3f}..{aggregate['speedup_median_max']:.3f}), "
            f"p95 {aggregate['speedup_p95']:.3f}.",
            "",
        ]
        symmetry = workload["rounds"][0]["update_symmetry"]
        lines += [
            f"Update symmetry: {symmetry['artists']} artists, "
            f"{symmetry['frames_checked']} measured frames, identical on both sides; "
            f"totals data {symmetry['data_updates']} / path {symmetry['path_updates']} "
            f"/ alpha {symmetry['alpha_updates']}.",
            "",
        ]
        agreement = workload["rounds"][0].get("scene_agreement")
        if agreement:
            lines += [
                "Scene agreement of the last frame (both sides exported once after the loop): "
                f"MAE {agreement['rgb_mae']:.4f}, max {agreement['maximum_rgb_difference']}, "
                f"changed {100 * agreement['changed_pixel_fraction']:.2f}%, "
                f"SSIM {agreement['ssim']:.4f}.",
                "",
            ]
    lines += ["## Environment", ""]
    for key, value in result["environment"].items():
        lines.append(f"- {key}: `{value}`")
    lines += ["", result["note"], ""]
    return "\n".join(lines)


if __name__ == "__main__":
    raise SystemExit(main())
