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


def run_check(wheel: Path, output: Path) -> int:
    """Run the full binding catalog in a separate baseline process, no skips."""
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
    command = [str(expected_python), "-m", "unittest", "discover", "-s", "tests/python",
               "-p", "test_binding_c07_*.py", "-v"]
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
    essentials = all(f"(test_binding_c07_session.NativeSessionTests.{name}) ... ok" in result.stderr
                     for name in required)
    code = result.returncode or (1 if skipped or not test_count or not essentials else 0)
    metadata.update(environment=versions, command=command, returncode=code,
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
    args = parser.parse_args(argv)
    return run_check(args.wheel, args.output)


if __name__ == "__main__":
    raise SystemExit(main())
