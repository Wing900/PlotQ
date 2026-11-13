"""Identity capture for the official Matplotlib oracle.

Standard library only. The caller passes Matplotlib objects in, so importing
this module never imports Matplotlib or changes a backend.
"""

from __future__ import annotations

import hashlib
import subprocess
from pathlib import Path
from typing import Any

from .input import fail

LOCKED_MATPLOTLIB = "3.11.2"
LOCKED_COMMIT = "d3ca9172e392048ec242b90e8423e88d1a3000b2"

SOURCE_FILES = (
    "lib/matplotlib/axis.py",
    "lib/matplotlib/spines.py",
    "lib/matplotlib/axes/_base.py",
    "lib/matplotlib/ticker.py",
)
INSTALLED_FILES = (
    "axis.py",
    "spines.py",
    "axes/_base.py",
    "ticker.py",
)


UNIT_DECLARATION = {
    "display": "physical_pixels_bottom_left_y_up",
    "data": "f64_axis_units",
    "points": "pt*dpi/72",
}


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def sha256_file(path: Path) -> str:
    return sha256_bytes(path.read_bytes())


def git(tree: Path, *args: str) -> str:
    result = subprocess.run(
        ["git", "-C", str(tree), *args],
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
        check=False,
    )
    if result.returncode != 0:
        fail(f"git {' '.join(args)} failed in {tree}: {result.stderr.strip()}")
    return result.stdout.strip()


def source_identity(tree: Path, expected_commit: str, allow_dirty: bool) -> dict[str, Any]:
    if not tree.is_dir():
        fail(f"official source tree is missing: {tree}")
    head = git(tree, "rev-parse", "HEAD")
    if head != expected_commit:
        fail(f"source HEAD {head} does not match --source-commit {expected_commit}")
    describe = git(tree, "describe", "--tags", "--always", "--dirty")
    porcelain = git(tree, "status", "--porcelain", "--untracked-files=no")
    dirty = bool(porcelain.strip())
    if dirty and not allow_dirty:
        fail("official source tree is dirty; pass --allow-dirty-source only for diagnosis")
    files = {}
    for relative in SOURCE_FILES:
        path = tree / relative
        if not path.is_file():
            fail(f"official source file is missing: {path}")
        files[relative] = sha256_file(path)
    return {
        "tree": str(tree),
        "commit": head,
        "describe": describe,
        "head_matches_arg": True,
        "dirty": dirty,
        "files_sha256": files,
    }


def installed_source_hashes(matplotlib_file: str) -> dict[str, str]:
    root = Path(matplotlib_file).resolve().parent
    hashes = {}
    for relative in INSTALLED_FILES:
        path = root / relative
        if not path.is_file():
            fail(f"installed official source file is missing: {path}")
        hashes[relative] = sha256_file(path)
    return hashes


def rc_snapshot(mpl: Any, keys: list[str]) -> dict[str, Any]:
    snapshot = {}
    for key in keys:
        value = mpl.rcParams[key]
        if isinstance(value, (list, tuple)):
            snapshot[key] = list(value)
        else:
            snapshot[key] = value
    return snapshot


def font_identity(font_properties: Any, findfont: Any, rcparams: Any) -> dict[str, Any]:
    prop = font_properties(family=list(rcparams["font.family"]))
    path = Path(findfont(prop, fallback_to_default=False)).resolve()
    return {
        "family": list(rcparams["font.family"]),
        "sans_serif": list(rcparams["font.sans-serif"]),
        "resolved_file": str(path),
        "resolved_file_sha256": sha256_file(path),
        "default_size_pt": float(rcparams["font.size"]),
    }


ORACLE_ENTRY = "official_axes_oracle.py"
ORACLE_MODULES = ("__init__.py", "input.py", "identity.py", "extract.py", "cli.py")


def oracle_source_hashes(entry: Path) -> dict[str, str]:
    root = entry.resolve().parent
    files = {ORACLE_ENTRY: entry.resolve()}
    for name in ORACLE_MODULES:
        files[f"c05_oracle/{name}"] = root / "c05_oracle" / name
    hashes = {}
    for name, path in files.items():
        if not path.is_file():
            fail(f"oracle source is missing: {path}")
        hashes[name] = sha256_file(path)
    return hashes


def oracle_source_digest(entry: Path, hashes: dict[str, str]) -> str:
    root = entry.resolve().parent
    parts: list[bytes] = []
    for name in sorted(hashes):
        path = root / name
        parts.append(name.encode("utf-8"))
        parts.append(b"\0")
        parts.append(path.read_bytes())
        parts.append(b"\0")
    return sha256_bytes(b"".join(parts))
