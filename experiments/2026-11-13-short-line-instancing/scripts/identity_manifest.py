#!/usr/bin/env python3
"""Write an identity manifest for one experiment run.

Records SHA-256 of every source file that can change a pixel, the build inputs
(`Cargo.toml`, `Cargo.lock`), the release binary, and the mirrored product
files. The manifest is what makes a recorded result reproducible: two runs with
the same manifest digest were produced by the same code.

Usage:
    python scripts/identity_manifest.py --out ../../output/2026-11-14/<run>
"""

from __future__ import annotations

import argparse
import hashlib
import json
import subprocess
from pathlib import Path

PACKAGE = Path(__file__).resolve().parent.parent
REPO = PACKAGE.parent.parent

# Files inside the package that can change a pixel or a timing number.
PACKAGE_FILES = [
    "Cargo.toml",
    "Cargo.lock",
    "src/main.rs",
    "src/batch.rs",
    "src/descriptors.rs",
    "src/instanced.wgsl",
    "src/metrics.rs",
    "src/pipeline.rs",
    "src/png.rs",
    "src/renderer.rs",
    "src/workload.rs",
    "scripts/run_matrix.py",
    "scripts/compare_images.py",
    "scripts/plot_results.py",
]

# Product files the experiment mirrors. These are read-only in this experiment
# and frozen; the hashes prove the mirror did not drift.
PRODUCT_FILES = [
    "src-core/plotq-core/src/render/line/prepare.rs",
    "src-core/plotq-core/src/render/line/frame.rs",
    "src-core/plotq-core/src/render/line/types.rs",
    "src-core/plotq-core/src/render/line/dash/mod.rs",
    "src-core/plotq-core/src/model/line/mod.rs",
    "src-core/plotq-core/src/draw/clip/rect.rs",
    "src-core/plotq-core/src/render/depth/select.rs",
]


def digest(path: Path) -> str:
    hasher = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(1 << 20), b""):
            hasher.update(chunk)
    return hasher.hexdigest()


def git_head() -> str | None:
    try:
        return subprocess.run(
            ["git", "rev-parse", "HEAD"],
            cwd=REPO,
            capture_output=True,
            text=True,
            check=True,
        ).stdout.strip()
    except (subprocess.CalledProcessError, FileNotFoundError):
        return None


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--out", required=True)
    parser.add_argument(
        "--binary",
        default=str(
            REPO
            / "output/build/short-line-instancing/release/short-line-instancing.exe"
        ),
    )
    args = parser.parse_args()

    manifest: dict[str, object] = {
        "package": str(PACKAGE.relative_to(REPO)),
        "repo_head": git_head(),
        "files": {},
        "product_files": {},
    }

    for relative in PACKAGE_FILES:
        path = PACKAGE / relative
        if not path.exists():
            manifest["files"][relative] = {"missing": True}
            continue
        manifest["files"][relative] = {
            "bytes": path.stat().st_size,
            "sha256": digest(path),
        }

    for relative in PRODUCT_FILES:
        path = REPO / relative
        if not path.exists():
            manifest["product_files"][relative] = {"missing": True}
            continue
        manifest["product_files"][relative] = {
            "bytes": path.stat().st_size,
            "sha256": digest(path),
        }

    binary = Path(args.binary)
    if binary.exists():
        manifest["binary"] = {
            "path": str(binary.relative_to(REPO)),
            "bytes": binary.stat().st_size,
            "sha256": digest(binary),
        }
    else:
        manifest["binary"] = {"missing": str(binary)}

    # One digest over the whole manifest, so two runs can be compared with a
    # single string. Sorted keys keep it stable across dict ordering.
    canonical = json.dumps(manifest, sort_keys=True, separators=(",", ":"))
    manifest["manifest_sha256"] = hashlib.sha256(canonical.encode()).hexdigest()

    destination = Path(args.out).resolve()
    destination.mkdir(parents=True, exist_ok=True)
    path = destination / "identity_manifest.json"
    path.write_text(json.dumps(manifest, indent=2))
    print(f"wrote {path}")
    print(f"manifest sha256 {manifest['manifest_sha256']}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
