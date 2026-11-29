"""Validate/extract an owned Windows wheel and test it without installation."""
import argparse
import hashlib
import importlib.metadata
import json
import os
from pathlib import Path, PurePosixPath
import platform
import re
import shutil
import stat
import subprocess
import sys
import zipfile

ROOT = Path(__file__).resolve().parents[1]
TAG = "cp312-cp312-win_amd64"


def unpack_wheel(wheel: Path, output: Path) -> dict:
    """Validate the full archive before writing into a fresh output directory."""
    wheel, output = Path(wheel).resolve(), Path(output).resolve()
    if output.exists():
        raise FileExistsError(f"refusing existing output: {output}")
    if not wheel.name.endswith(f"-{TAG}.whl"):
        raise ValueError(f"wheel must target {TAG}")
    with zipfile.ZipFile(wheel) as archive:
        members = archive.infolist()
        seen = set()
        for info in members:
            name = info.filename
            path = PurePosixPath(name)
            if (not name or not path.parts or "\\" in name or ":" in name or path.is_absolute()
                    or ".." in path.parts or stat.S_ISLNK(info.external_attr >> 16)):
                raise ValueError(f"unsafe archive entry: {name!r}")
            key = str(path).casefold()
            if key in seen:
                raise ValueError(f"duplicate archive entry: {name!r}")
            seen.add(key)
        names = [info.filename for info in members]
        native = [name for name in names if name.startswith("matplotlib_gx/_native") and name.endswith(".pyd")]
        wheel_records = [name for name in names if name.endswith(".dist-info/WHEEL")]
        if len(native) != 1 or "matplotlib_gx/__init__.py" not in names or len(wheel_records) != 1:
            raise ValueError("wheel must contain one native extension, package init and WHEEL record")
        tags = archive.read(wheel_records[0]).decode("utf-8").splitlines()
        if f"Tag: {TAG}" not in tags:
            raise ValueError("wheel contents do not match filename tag")
        artifact = output / "artifact"
        artifact.mkdir(parents=True, exist_ok=False)
        # Explicit validated paths; never use extractall on unchecked member names.
        for info in members:
            target = artifact.joinpath(*PurePosixPath(info.filename).parts)
            if info.is_dir():
                target.mkdir(parents=True, exist_ok=True)
            else:
                target.parent.mkdir(parents=True, exist_ok=True)
                with archive.open(info) as source, target.open("xb") as destination:
                    shutil.copyfileobj(source, destination)
    return {
        "wheel": str(wheel),
        "wheel_sha256": hashlib.sha256(wheel.read_bytes()).hexdigest(),
        "tag": TAG,
        "artifact": str(artifact),
        "native": native[0],
        "native_sha256": hashlib.sha256((artifact / native[0]).read_bytes()).hexdigest(),
    }


def run_check(wheel: Path, output: Path, *, collections: bool = False) -> int:
    """Run one required binding catalog in a separate baseline process, no skips."""
    versions = {"python": platform.python_version(),
                "matplotlib": importlib.metadata.version("matplotlib"),
                "numpy": importlib.metadata.version("numpy")}
    if versions != {"python": "3.12.1", "matplotlib": "3.11.2", "numpy": "2.5.4"}:
        raise RuntimeError(f"incorrect reference runtime: {versions}")
    expected_python = ROOT / ".venv-baseline/Scripts/python.exe"
    if Path(sys.executable).resolve() != expected_python.resolve():
        raise RuntimeError("run checker using .venv-baseline/Scripts/python.exe")
    metadata = unpack_wheel(wheel, output)
    output = Path(output).resolve()
    env = os.environ.copy()
    env.update(PYTHONPATH=metadata["artifact"], GX_BINDING_ARTIFACT=metadata["artifact"],
               PYTHONNOUSERSITE="1", MPLBACKEND="Agg", MPLCONFIGDIR=str(output / "mpl-config"))
    pattern = "test_collection_c07_*.py" if collections else "test_binding_c07_*.py"
    command = [str(expected_python), "-m", "unittest", "discover", "-s", "tests/python",
               "-p", pattern, "-v"]
    result = subprocess.run(command, cwd=ROOT, env=env, capture_output=True, text=True, timeout=180)
    log = result.stdout + result.stderr
    (output / "binding-tests.txt").write_text(log, encoding="utf-8")
    # Exit0, empty discovery, skipped tests or omitted native essentials cannot
    # pass the required-artifact gate. Check unittest's own stderr transcript.
    skipped = "... skipped " in log or "(skipped=" in log or ", skipped=" in log
    count = re.search(r"^Ran ([0-9]+) tests? in ", result.stderr, re.MULTILINE)
    test_count = int(count.group(1)) if count else 0
    required = ("test_module_is_compiled_under_extracted_artifact",
                "test_roundtrip_and_both_sides_are_owned",
                "test_missing_numpy_returns_import_error_without_native_panic")
    prefix = "test_binding_c07_session.NativeSessionTests"
    if collections:
        prefix = "test_collection_c07_boundary.CollectionBoundaryContracts"
        required = (
            "test_module_is_compiled_under_extracted_artifact",
            "test_owns_strided_input_and_independent_snapshot",
            "test_style_geometry_preserve_data_revision",
            "test_offset_revision_empty_and_restore",
            "test_bad_arrays_and_nonfinite_leave_successful_state",
            "test_masked_arrays_are_explicitly_refused",
            "test_explicit_budgets_rollback_without_default_caps",
            "test_conflict_checked_before_payload_and_noop_revisions",
            "test_remove_no_id_reuse_and_unknown",
            "test_close_permanent_idempotent",
            "test_unsupported_shape_bad_geometry_and_style_atomic",
            "test_create_failures_preserve_ids_and_all_counters",
            "test_fortran_readonly_and_zero_stride_coordinates",
            "test_collection_isolation_and_total_budget_reclaimed",
            "test_zero_explicit_budgets_and_empty_geometry",
        )
    essentials = all(f"({prefix}.{name}) ... ok" in result.stderr for name in required)
    code = result.returncode or (1 if skipped or not test_count or not essentials else 0)
    metadata.update(environment=versions, command=command, returncode=code,
                    catalog="collections" if collections else "lines",
                    required_tests=list(required),
                    skipped=skipped, test_count=test_count, native_essentials_complete=essentials,
                    matplotlib_backend="NOT_TESTED_BY_BINDING_GATE",
                    source_commit=subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip(),
                    tracked_source_status=subprocess.check_output(["git", "status", "--porcelain", "--untracked-files=no"], cwd=ROOT, text=True).splitlines())
    (output / "evidence.json").write_text(json.dumps(metadata, ensure_ascii=False, indent=2, allow_nan=False) + "\n", encoding="utf-8")
    print(log, end="")
    print(f"Evidence: {output / 'evidence.json'}")
    return code


def main(argv=None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--wheel", required=True, type=Path)
    parser.add_argument("--output", required=True, type=Path)
    parser.add_argument("--collections", action="store_true",
                        help="require the optional scatter-feature collection ABI catalog")
    args = parser.parse_args(argv)
    return run_check(args.wheel, args.output, collections=args.collections)


if __name__ == "__main__":
    raise SystemExit(main())
