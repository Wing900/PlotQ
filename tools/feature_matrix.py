#!/usr/bin/env python3
"""Feature-matrix gate for matplotlib-gx-core.

Every combination below must check, lint and test clean. The matrix exists
because feature-gated code hides breakage: a `pub fn` that names a type from an
absent feature compiles fine in the full build and fails the moment that
feature is off. That is exactly how `draw_frame_depth_with_text` shipped
without a `gpu-text` gate.

Usage:
    python tools/feature_matrix.py [check|clippy|test|all]

Run from the repository root. Exits non-zero if any cell fails.
"""

from __future__ import annotations

import subprocess
import sys

PACKAGE = "matplotlib-gx-core"

# Default build, then each feature on the way to the full text + depth build.
COMBINATIONS: list[tuple[str, list[str]]] = [
    ("default", []),
    ("gpu", ["gpu"]),
    ("gpu+depth", ["gpu", "experimental-depth"]),
    ("gpu-text", ["gpu-text"]),
    ("gpu-text+depth", ["gpu-text", "experimental-depth"]),
]

STEPS = {
    "check": lambda features: [
        "cargo",
        "check",
        "-p",
        PACKAGE,
        *(["--features", ",".join(features)] if features else []),
    ],
    "clippy": lambda features: [
        "cargo",
        "clippy",
        "-p",
        PACKAGE,
        *(["--features", ",".join(features)] if features else []),
        "--lib",
        "--",
        "-D",
        "warnings",
    ],
    "test": lambda features: [
        "cargo",
        "test",
        "-p",
        PACKAGE,
        *(["--features", ",".join(features)] if features else []),
        "--lib",
    ],
}


def main(argv: list[str]) -> int:
    mode = argv[1] if len(argv) > 1 else "all"
    if mode not in {"all", *STEPS}:
        print(f"unknown mode {mode!r}; use one of all, {', '.join(STEPS)}", file=sys.stderr)
        return 2

    steps = list(STEPS) if mode == "all" else [mode]
    failures: list[str] = []

    for label, features in COMBINATIONS:
        for step in steps:
            command = STEPS[step](features)
            print(f"=== {label:<26} {step}", flush=True)
            result = subprocess.run(command, text=True, capture_output=True)
            if result.returncode != 0:
                failures.append(f"{label} / {step}")
                sys.stdout.write(result.stdout)
                sys.stderr.write(result.stderr)

    if failures:
        print("\nfeature matrix FAILED", file=sys.stderr)
        for failure in failures:
            print(f"  {failure}", file=sys.stderr)
        return 1

    print("\nfeature matrix PASSED")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv))
