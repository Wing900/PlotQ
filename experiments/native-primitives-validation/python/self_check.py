"""Mechanical self-check for the native-primitives validation run.

Verifies the run's own artifacts against the claims in the report: exit codes,
required files, hashes of the frozen sources, scene counts, control detection,
per-round sample counts, and non-negative timings with completion >= frame_cpu.
Exits 1 when any check fails.
"""

import argparse
import hashlib
import json
from pathlib import Path

REQUIRED_FILES = [
    "identity.json",
    "authorization.md",
    "commands.md",
    "tests/results.json",
    "checklist.json",
    "handoff.json",
    "summary.md",
    "correctness-summary.json",
    "negative-controls/results.json",
    "performance/summary.json",
    "performance/raw.jsonl",
    "resources/raw.jsonl",
    "resources/summary.json",
]

REQUIRED_FIGURES = [
    "performance-ratios.png",
    "performance-absolute.png",
    "correctness-mismatch.png",
    "correctness-mosaic.png",
    "resource-uploads.png",
    "resource-stage-times.png",
    "negative-controls.png",
]

EXPECTED_SCENES = 26
EXPECTED_ROUNDS = 5
EXPECTED_FRAMES_PER_ROUND = 200
EXPECTED_CONTROLS_PER_SCENE = 4


def sha256(path):
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for block in iter(lambda: handle.read(1 << 20), b""):
            digest.update(block)
    return digest.hexdigest()


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--run-dir", required=True)
    parser.add_argument("--repo-root", required=True)
    parser.add_argument("--out", required=True)
    args = parser.parse_args()

    run_dir = Path(args.run_dir)
    repo_root = Path(args.repo_root)
    checks = []

    def check(name, ok, detail):
        checks.append({"check": name, "ok": bool(ok), "detail": detail})

    for relative in REQUIRED_FILES:
        path = run_dir / relative
        check(f"file/{relative}", path.exists(), "present" if path.exists() else "missing")

    for relative in REQUIRED_FIGURES:
        path = run_dir / "figures" / relative
        size = path.stat().st_size if path.exists() else 0
        check(f"figure/{relative}", path.exists() and size > 2000, f"{size} bytes")

    identity_path = run_dir / "identity.json"
    identity = json.loads(identity_path.read_text(encoding="utf-8")) if identity_path.exists() else {}
    hashes = identity.get("hashes_at_freeze") or identity.get("hashes") or {}
    after = identity.get("hashes_after_run") or {}
    mismatched = []
    for relative, expected in hashes.items():
        candidate = repo_root / relative
        if not candidate.exists():
            mismatched.append(f"{relative}: missing")
            continue
        actual = sha256(candidate)
        if actual != expected:
            mismatched.append(f"{relative}: {actual[:12]} != {expected[:12]}")
    declared_drift = sorted(identity.get("hash_drift") or [])
    undeclared = [item for item in mismatched if item.split(":")[0] not in declared_drift]
    check(
        "identity/source-hashes",
        not undeclared,
        f"{len(hashes)} hashed, {len(mismatched)} drifted, {len(declared_drift)} declared, "
        f"{len(undeclared)} undeclared {undeclared[:4]}",
    )
    check(
        "identity/drift-declared",
        sorted(item.split(":")[0] for item in mismatched) == declared_drift,
        f"declared {declared_drift}, observed {[item.split(':')[0] for item in mismatched]}",
    )

    compare_path = run_dir / "negative-controls" / "results.json"
    compare = json.loads(compare_path.read_text(encoding="utf-8")) if compare_path.exists() else {}
    scenes = compare.get("scenes", [])
    check("compare/scene-count", len(scenes) == EXPECTED_SCENES, f"{len(scenes)} scenes")

    controls = compare.get("negative_controls", [])
    expected_controls = len(scenes) * EXPECTED_CONTROLS_PER_SCENE
    check(
        "compare/control-count",
        len(controls) == expected_controls,
        f"{len(controls)} controls, expected {expected_controls}",
    )
    detected = sum(1 for item in controls if item.get("detected"))
    summary = compare.get("summary", {})
    check(
        "compare/control-detection-matches-summary",
        detected == summary.get("controls_detected"),
        f"recount {detected} vs summary {summary.get('controls_detected')}",
    )

    perf_path = run_dir / "performance" / "summary.json"
    perf = json.loads(perf_path.read_text(encoding="utf-8")) if perf_path.exists() else {}
    perf_problems = []
    for item in perf.get("scenes", []):
        label = f"{item.get('scene')}/{item.get('workload')}"
        rounds = item.get("per_round", [])
        if len(rounds) != EXPECTED_ROUNDS:
            perf_problems.append(f"{label}: {len(rounds)} rounds")
        for entry in rounds:
            if entry.get("frames") != EXPECTED_FRAMES_PER_ROUND:
                perf_problems.append(f"{label} r{entry.get('round')}: {entry.get('frames')} frames")
            completion = entry.get("gx_completion_p50_ns")
            cpu = entry.get("gx_cpu_p50_ns")
            agg = entry.get("agg_draw_p50_ns")
            for key, value in (("completion", completion), ("cpu", cpu), ("agg", agg)):
                if value is None or value < 0:
                    perf_problems.append(f"{label} r{entry.get('round')}: {key}={value}")
            if completion is not None and cpu is not None and completion < cpu:
                perf_problems.append(f"{label} r{entry.get('round')}: completion < cpu")
    check("performance/round-shape", not perf_problems, f"{len(perf_problems)} problems {perf_problems[:4]}")

    raw_path = run_dir / "performance" / "raw.jsonl"
    raw_lines = 0
    if raw_path.exists():
        with raw_path.open("r", encoding="utf-8") as handle:
            raw_lines = sum(1 for line in handle if line.strip())
    expected_raw = len(perf.get("scenes", [])) * EXPECTED_ROUNDS * EXPECTED_FRAMES_PER_ROUND
    check("performance/raw-sample-count", raw_lines == expected_raw, f"{raw_lines} raw lines, expected {expected_raw}")

    results_path = run_dir / "tests" / "results.json"
    results = json.loads(results_path.read_text(encoding="utf-8")) if results_path.exists() else {}
    steps = results.get("steps", [])
    bad_exit = [
        step["step"]
        for step in steps
        if step.get("verdict") == "PASS"
        and step.get("exit_code") not in (0, step.get("expected_exit_code"))
    ]
    check("tests/pass-implies-expected-exit", not bad_exit, f"{len(bad_exit)} steps {bad_exit[:4]}")
    not_run_with_tests = [
        step["step"] for step in steps if step.get("verdict") == "NOT_RUN" and step.get("passed", 0) > 0
    ]
    check("tests/not-run-has-no-passes", not not_run_with_tests, f"{not_run_with_tests[:4]}")

    checklist_path = run_dir / "checklist.json"
    checklist = json.loads(checklist_path.read_text(encoding="utf-8")) if checklist_path.exists() else {}
    missing_evidence = []
    for row in checklist.get("rows", []):
        for relative in row.get("evidence", []):
            if not (repo_root / relative).exists():
                missing_evidence.append(f"{row['id']} -> {relative}")
    check("checklist/evidence-resolves", not missing_evidence, f"{len(missing_evidence)} missing {missing_evidence[:3]}")
    allowed = {"PASS", "FAIL", "NOT_RUN", "REVIEW_REQUIRED"}
    bad_verdicts = [row["id"] for row in checklist.get("rows", []) if row.get("verdict") not in allowed]
    check("checklist/verdict-vocabulary", not bad_verdicts, f"{bad_verdicts[:4]}")

    resources_path = run_dir / "resources" / "summary.json"
    resources = json.loads(resources_path.read_text(encoding="utf-8")) if resources_path.exists() else {}
    check(
        "resources/no-failed-checks",
        not resources.get("failed_checks"),
        f"{len(resources.get('failed_checks', []))} failed",
    )

    failures = [item for item in checks if not item["ok"]]
    payload = {
        "checks": checks,
        "total": len(checks),
        "failed": len(failures),
        "verdict": "PASS" if not failures else "FAIL",
    }
    out_path = Path(args.out)
    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_text(json.dumps(payload, indent=2), encoding="utf-8")

    print(f"self-check: {len(checks)} checks, {len(failures)} failed")
    for item in failures:
        print(f"FAIL {item['check']}: {item['detail']}")
    return 0 if not failures else 1


if __name__ == "__main__":
    raise SystemExit(main())
