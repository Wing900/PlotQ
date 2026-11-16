"""Validate structured Spike handoffs; exit 0 means ready for human review."""
import argparse
import hashlib
import json
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parents[2]
COMMON = {
    "source_review", "algorithm_sources", "support_matrix", "ownership_abi",
    "cpu_contracts", "gpu_correctness", "agg_comparison", "negative_controls",
    "lifecycle", "performance", "visualization", "integration_patch", "handoff",
}
SPECIFIC = {
    "fill": {"convex", "concave", "band_crossing_nan", "topology_invalidation", "ordered_alpha"},
    "marker": {"sdf_mesh_ab", "size_dpi", "collection_alpha", "attribute_updates", "million_pan"},
    "image": {"rgba_scalar_ab", "origin_extent", "normalize_mask", "interpolation", "dirty_upload"},
}

def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--task", choices=SPECIFIC, required=True)
    parser.add_argument("--manifest", required=True)
    args = parser.parse_args()
    failures = []

    def require(ok, reason):
        if not ok:
            failures.append(reason)

    def file_record(record, label):
        if not isinstance(record, dict):
            require(False, f"{label}: expected path/sha256 record")
            return None
        try:
            path = (ROOT / record["path"]).resolve()
            path.relative_to(ROOT)
            require(path.is_file(), f"{label}: missing {path}")
            if not path.is_file():
                return None
            require(path.stat().st_size > 0, f"{label}: empty file")
            require(digest(path) == record.get("sha256"), f"{label}: hash mismatch")
            return path
        except (KeyError, ValueError, OSError) as error:
            require(False, f"{label}: {error}")
            return None

    try:
        data = json.loads(Path(args.manifest).read_text(encoding="utf-8"))
        require(data.get("schema") == "gx-spike-handoff-v1", "schema mismatch")
        require(data.get("task") == args.task, "task mismatch")
        for key in ("base_commit", "environment", "algorithm_versions", "limitations"):
            require(bool(data.get(key)), f"missing {key}")
        sources = data.get("source_manifest", [])
        require(bool(sources), "source manifest empty")
        paths = []
        for record in sources:
            file_record(record, "source")
            paths.append(record.get("path"))
        require(len(paths) == len(set(paths)), "duplicate source path")
        fingerprint = hashlib.sha256(json.dumps(sources, sort_keys=True, separators=(",", ":")).encode()).hexdigest()

        todo = data.get("todo", {})
        for key in sorted(COMMON | SPECIFIC[args.task]):
            item = todo.get(key, {})
            require(item.get("state") == "DONE", f"TODO {key} incomplete")
            require(bool(item.get("evidence")), f"TODO {key} missing evidence")
            for record in item.get("evidence", []):
                file_record(record, key)

        commands = data.get("commands", [])
        required_stages = {"fmt", "check", "clippy", "cpu-tests", "gpu-tests", "images", "bench"}
        for stage in required_stages:
            runs = [run for run in commands if run.get("stage") == stage]
            require(bool(runs), f"missing command stage {stage}")
        for run in commands:
            stage = run.get("stage", "unknown")
            require(bool(run.get("argv")) and bool(run.get("cwd")), f"{stage}: missing command")
            require(type(run.get("exit_code")) is int and run["exit_code"] == 0, f"{stage}: command failed/not run")
            require(run.get("source_fingerprint") == fingerprint, f"{stage}: evidence belongs to another source")
            require(bool(run.get("started_utc")) and bool(run.get("finished_utc")), f"{stage}: missing timestamps")
            file_record(run.get("log"), f"{stage} log")
            if stage in {"cpu-tests", "gpu-tests"}:
                require(run.get("passed", 0) > 0 and run.get("failed") == 0, f"{stage}: no passing executed tests")

        for name in ("image_summary", "benchmark_summary"):
            path = file_record(data.get(name), name)
            if path is None:
                continue
            summary = json.loads(path.read_text(encoding="utf-8"))
            require(summary.get("source_fingerprint") == fingerprint, f"{name}: stale source")
            if name == "image_summary":
                require(summary.get("frames", 0) > 0, "no rendered image frames")
                require(summary.get("semantic_failures") == [], "image semantic failures")
                require(summary.get("negative_controls_detected", 0) > 0, "no detected image negative controls")
                require(summary.get("comparison_status") in {"PASS", "REVIEW_REQUIRED"}, "image comparison failed")
            else:
                require(summary.get("rounds", 0) >= 5, "need >=5 paired benchmark rounds")
                require(summary.get("samples_per_arm_per_round", 0) >= 30, "need >=30 samples per arm/round")
                require(summary.get("gpu_exclusive") is True, "GPU benchmark not exclusive")
                for workload in ("static", "view", "style", "data"):
                    values = summary.get("workloads", {}).get(workload, {})
                    for arm in ("baseline", "candidate"):
                        timing = values.get(arm, {})
                        require(0 < timing.get("p50_ns", 0) <= timing.get("p95_ns", 0), f"invalid {workload}/{arm} timing")
                raw = summary.get("raw_samples", [])
                require(bool(raw), "raw benchmark samples absent")
                for record in raw:
                    file_record(record, "raw samples")
        print(json.dumps({"status": "INCOMPLETE" if failures else "READY_FOR_REVIEW", "failures": failures, "source_fingerprint": fingerprint}, ensure_ascii=False, indent=2))
        return 1 if failures else 0
    except (OSError, ValueError, TypeError, KeyError) as error:
        print(json.dumps({"status": "INVALID_MANIFEST", "error": str(error)}, ensure_ascii=False))
        return 2

if __name__ == "__main__":
    sys.exit(main())
