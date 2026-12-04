"""Archive an already completed native performance run; launches no workload."""
import datetime
import argparse
import hashlib
import json
import platform
import shutil
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
OUTPUT = ROOT / "output"
DESTINATION = ROOT / "reports/mixed-axes-data"


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def record(path):
    return {"path": path.relative_to(ROOT).as_posix(), "sha256": digest(path)}


def command(*arguments):
    return subprocess.check_output(arguments, cwd=ROOT, text=True).strip()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--performance-exit-code", type=int, required=True)
    parser.add_argument("--refusal-exit-code", type=int, required=True)
    arguments = parser.parse_args()
    if arguments.performance_exit_code != 0 or arguments.refusal_exit_code != 0:
        raise RuntimeError("a workload did not complete successfully")
    raw = OUTPUT / "mixed-axes-native-perf-final.jsonl"
    rows = [json.loads(line) for line in raw.read_text().splitlines() if line]
    expected = {(sample, case, round_, mode)
                for sample in (1, 4) for case in range(5)
                for round_ in range(3) for mode in ("static", "camera", "line")}
    actual = {(r["samples"], r["case"], r["round"], r["mode"]) for r in rows}
    if len(rows) != 90 or actual != expected:
        raise RuntimeError("incomplete or duplicate performance matrix")
    for row in rows:
        if len(row["cpu_ns"]) != 100 or len(row["completion_ns"]) != 100 or len(row["gpu_ns"]) != 20:
            raise RuntimeError("incomplete sample series")
        if any(value <= 0 for key in ("cpu_ns", "completion_ns", "gpu_ns") for value in row[key]):
            raise RuntimeError("invalid measured duration")
    hooks = (OUTPUT / "mixed-axes-native-hooks.log").read_text()
    for sample in (1, 4):
        for refusal in ("AfterView(1)", "UploadPressure"):
            if f"sample{sample}: {refusal} preserved pixels and recovered to cold result" not in hooks:
                raise RuntimeError("missing explicit refusal evidence")
    DESTINATION.mkdir(exist_ok=True)
    artifacts = []
    for source, name in (
        (raw, "native-frame-raw.jsonl"),
        (OUTPUT / "mixed-axes-native-perf-final.log", "native-frame-run.log"),
        (OUTPUT / "mixed-axes-native-hooks.log", "native-frame-refusals.log"),
        (OUTPUT / "mixed-axes-native-clippy-final.log", "native-core-clippy.log"),
    ):
        target = DESTINATION / name
        shutil.copyfile(source, target)
        artifacts.append(record(target))
    for sample in (1, 4):
        image = OUTPUT / f"mixed-axes-native/sample{sample}-3d-2d-3d.ppm"
        target = DESTINATION / image.name
        shutil.copyfile(image, target)
        artifacts.append(record(target))
    sources = [path for path in (ROOT / "src-core/plotq-core/src").rglob("*")
               if path.suffix in (".rs", ".wgsl")]
    sources.extend((ROOT / "experiments/mixed-axes-gpu/src").glob("*.rs"))
    sources.extend(ROOT / path for path in (
        "Cargo.lock", "src-core/plotq-core/Cargo.toml",
        "experiments/mixed-axes-gpu/Cargo.toml", "experiments/mixed-axes-gpu/Cargo.lock",
        "tests/fixtures/gx-t1-text/manifest.rs", "tests/fixtures/gx-t1-text/DejaVuSans.ttf",
        "experiments/mixed-axes-gpu/collect_evidence.py",
    ))
    manifest = {
        "schema_version": 1,
        "stage": "native candidate screening; full-product acceptance pending",
        "captured_at": datetime.datetime.now(datetime.timezone.utc).isoformat(),
        "git_head": command("git", "rev-parse", "HEAD"),
        "rustc": command("rustc", "--version"),
        "cargo": command("cargo", "--version"),
        "os": platform.platform(),
        "performance_command": "cargo run --release --offline --locked --manifest-path experiments/mixed-axes-gpu/Cargo.toml",
        "refusal_command": "cargo run --release --offline --locked --manifest-path experiments/mixed-axes-gpu/Cargo.toml --features hooks -- --guards-only",
        "performance_exit_code": arguments.performance_exit_code,
        "refusal_exit_code": arguments.refusal_exit_code,
        "exit_code_source": "operator supplied from completed exec sessions, not inferred from output-file presence",
        "adapter": "Intel(R) Iris(R) Xe Graphics / DX12 / driver 31.0.101.4502",
        "case_order": ["2D x 4", "3D x 2", "2D + 3D", "3D + 2D + 3D", "3D x 4"],
        "profile": {"size": [256, 256], "samples": [1, 4], "rounds": 3,
                    "warmup": 10, "measured_frames": 100, "separate_gpu_samples": 20,
                    "cases": 90, "text": "one globally identified PlotQ label per view",
                    "source_per_3d_view": "32x32-cell mesh, 1024-point line, 128 circles"},
        "cpu_endpoint": "borrowed request construction plus native prepare/encode/submit; caller mutation and completion wait excluded",
        "completion_endpoint": "same CPU start to exact frame completion; includes GPU work and scheduler/wake latency",
        "gpu_endpoint": "separate stamped upload/compute/graphics/resolve range; query resolve/map excluded",
        "guards": ["view centers", "independent camera/depth epochs", "overlap reorder",
                   "static 3D zero source/camera/sort uploads", "camera A leaves B alone",
                   "last-view prepare failure", "last-view encode refusal", "staging admission refusal",
                   "cold recovery equality", "single-3D wrapper byte equality", "empty Figure", "duplicate view rejection"],
        "limits": ["single device", "fixed small native workload", "no previous-path paired baseline",
                   "admission refusal is injected, not natural resource exhaustion",
                   "Python bridge/window/cone application unverified", "general suites not launched",
                   "stable release, independent review and full-product performance gates pending"],
        "executables": [record(OUTPUT / "build/cargo/release/gx-mixed-axes-gpu.exe"),
                        record(OUTPUT / "mixed-axes-native-hooks.exe")],
        "sources": [record(path) for path in sorted(set(sources))],
        "artifacts": artifacts,
    }
    (DESTINATION / "native-frame-manifest.json").write_text(json.dumps(manifest, indent=2) + "\n")
    (DESTINATION / "native-frame-summary.json").write_text(json.dumps([
        {key: value for key, value in row.items() if key not in ("cpu_ns", "completion_ns", "gpu_ns")}
        for row in rows], indent=2) + "\n")
    print(f"Archived {len(rows)} native cases; full-product acceptance remains pending")


if __name__ == "__main__":
    main()
