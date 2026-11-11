"""Thin official Agg caller. Geometry and image metrics live in Rust."""

from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path
import sys

import matplotlib

matplotlib.use("Agg")

from matplotlib.backends.backend_agg import FigureCanvasAgg
from matplotlib.figure import Figure
from matplotlib.lines import Line2D


def write_new(path: Path, value: object) -> None:
    with path.open("x", encoding="utf-8") as stream:
        json.dump(value, stream, ensure_ascii=False, indent=2)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("run_directory", type=Path)
    args = parser.parse_args()
    if matplotlib.__version__ != "3.11.2":
        raise RuntimeError(f"expected official Matplotlib 3.11.2, got {matplotlib.__version__}")
    run = args.run_directory.resolve(strict=True)
    manifest = json.loads((run / "manifest.json").read_text(encoding="utf-8"))
    names = manifest["cases"]
    # Preflight all targets before writing any reference evidence.
    for name in names:
        if Path(name).name != name or name in {".", ".."}:
            raise ValueError("unsafe case name")
        directory = run / name
        if (directory / "reference.png").exists() or (directory / "baseline-identity.json").exists():
            raise FileExistsError(f"reference already exists: {directory}")
    with matplotlib.rc_context({
        "path.simplify": False,
        "path.snap": False,
        "agg.path.chunksize": 0,
        "figure.autolayout": False,
        "figure.constrained_layout.use": False,
    }):
        for name in names:
            directory = run / name
            input_bytes = (directory / "input.json").read_bytes()
            case = json.loads(input_bytes)
            figure = Figure(
                figsize=(case["width"] / case["dpi"], case["height"] / case["dpi"]),
                dpi=case["dpi"], facecolor="white", layout="none",
            )
            canvas = FigureCanvasAgg(figure)
            axes = figure.add_axes([0.0, 0.0, 1.0, 1.0], facecolor="white")
            axes.set_axis_off()
            axes.set_xlim(case["x_range"])
            axes.set_ylim(case["y_range"])
            axes.set_autoscale_on(False)
            x = [float("nan") if point is None else point[0] for point in case["points"]]
            y = [float("nan") if point is None else point[1] for point in case["points"]]
            line = Line2D(
                x, y, color=(0.0, 0.0, 0.0, 1.0), linewidth=case["width_points"],
                linestyle="-", marker="None", antialiased=True, snap=False,
                solid_capstyle=case["cap"], solid_joinstyle=case["join"], clip_on=True,
            )
            axes.add_line(line)
            canvas.draw()
            reference = directory / "reference.png"
            with reference.open("xb") as stream:
                canvas.print_png(stream)
            write_new(directory / "baseline-identity.json", {
                "python": sys.version,
                "executable": sys.executable,
                "matplotlib_version": matplotlib.__version__,
                "matplotlib_file": matplotlib.__file__,
                "backend": matplotlib.get_backend(),
                "input_sha256": hashlib.sha256(input_bytes).hexdigest(),
                "reference_sha256": hashlib.sha256(reference.read_bytes()).hexdigest(),
                "width": case["width"], "height": case["height"], "dpi": case["dpi"],
                "rc_params": {
                    "path.simplify": False, "path.snap": False, "agg.path.chunksize": 0,
                },
                "scope": "opaque stroke-only diagnostic; no text/font or full-chart baseline",
            })
            figure.clear()
            print(f"reference={name} backend=Agg version={matplotlib.__version__}")


if __name__ == "__main__":
    main()
