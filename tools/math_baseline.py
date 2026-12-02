"""Explicit M0 offscreen measurement runner; never run during import.

Run old/new GX in separate environments, with identical arguments. Agg is an
explicit reference backend only. draw() endpoints differ and are labeled below.
"""
import argparse
import hashlib
import json
from pathlib import Path
import platform
import subprocess
import sys
from time import perf_counter_ns


def main():
    parser = argparse.ArgumentParser(__doc__)
    parser.add_argument("--backend", choices=("gx", "agg"), required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--background-points", type=int, choices=(0, 100000), default=0)
    parser.add_argument("--positive-only", action="store_true",
                        help="paired old/new card excluding exact zero unsupported by old HEAD")
    parser.add_argument("--window", action="store_true", help="measure the real GX FIFO Surface endpoint")
    args = parser.parse_args()
    if args.window and args.backend != 'gx':
        parser.error('--window requires GX')
    if args.output.exists():
        parser.error("output already exists; preserve previous raw measurements")
    import matplotlib
    matplotlib.use("module://matplotlib_gx.frontend.backend" if args.backend == "gx" else "Agg")
    import numpy as np
    from matplotlib import pyplot as plt
    root = Path(__file__).resolve().parents[1]
    sys.path.insert(0, str(root / "examples"))
    from interactive_math.baseline import create_scene, input_sequence

    report = {
        "schema": 1, "card": "math-m0-positive-v1" if args.positive_only else "math-m0-v1", "backend": args.backend,
        "endpoint": "setter-through-queue-submit" if args.backend == "gx" else "setter-through-cpu-raster",
        "present": "NOT_MEASURED", "gpu_completion": "NOT_MEASURED",
        "python": sys.version, "platform": platform.platform(),
        "matplotlib": matplotlib.__version__, "numpy": np.__version__,
        "background_points": args.background_points,
        "head": subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=root, text=True).strip(),
        "dirty": subprocess.check_output(["git", "status", "--porcelain"], cwd=root, text=True),
        "scene_sha256": hashlib.sha256((root / "examples/interactive_math/baseline.py").read_bytes()).hexdigest(),
        "rows": [], "status": "MEASURED_NOT_ACCEPTED",
    }
    if args.backend == "gx":
        from matplotlib_gx import _native
        report["native_binary"] = str(Path(_native.__file__).resolve())
        report["native_sha256"] = hashlib.sha256(Path(_native.__file__).read_bytes()).hexdigest()
    if args.window:
        report.update(card='math-m1-window-v1', endpoint='setter-through-surface-present-call',
                      present='FIFO_CALL_ONLY_SCANOUT_NOT_MEASURED')
    trajectory = input_sequence()
    if args.positive_only:
        trajectory = trajectory[trajectory > 0]
    try:
        for round_index in range(3):
            scene = create_scene(background_points=args.background_points)
            canvas = scene.figure.canvas
            start = perf_counter_ns()
            if args.window:
                scene.figure.show()
                canvas.start_event_loop(.2)
                report['window'] = dict(physical_size=canvas.get_width_height(physical=True),
                                       dpi=scene.figure.dpi, device_pixel_ratio=canvas.device_pixel_ratio)
            else:
                canvas.draw()
            report["rows"].append(dict(round=round_index, phase="cold", total_ns=perf_counter_ns()-start))
            for index, upper in enumerate(trajectory):
                start = perf_counter_ns()
                scene.update(upper)
                evaluated = perf_counter_ns()
                canvas.draw()
                end = perf_counter_ns()
                report["rows"].append(dict(
                    round=round_index, phase="update", index=index, upper=float(upper),
                    evaluate_ns=evaluated-start, draw_ns=end-evaluated, total_ns=end-start,
                    receipt=getattr(canvas, "_gx_receipt", None)))
                if args.window:
                    canvas.flush_events()
            for index in range(60):
                start = perf_counter_ns()
                canvas.draw()
                report["rows"].append(dict(round=round_index, phase="stable", index=index,
                    total_ns=perf_counter_ns()-start, receipt=getattr(canvas, "_gx_receipt", None)))
                if args.window:
                    canvas.flush_events()
            if args.backend == "gx":
                report["native"] = dict(canvas._gx_renderer.stats())
            plt.close(scene.figure)
        report["summary"] = {}
        for phase in ("cold", "update", "stable"):
            values = np.array([r["total_ns"] / 1e6 for r in report["rows"] if r["phase"] == phase])
            report["summary"][phase] = dict(count=len(values),
                p50_ms=float(np.percentile(values, 50)), p95_ms=float(np.percentile(values, 95)),
                p99_ms=float(np.percentile(values, 99)), over_budget=int(np.sum(values > 1000/60)))
    except BaseException as error:
        report["status"] = "FAILED"
        report["error"] = repr(error)
        raise
    finally:
        plt.close("all")
        args.output.parent.mkdir(parents=True, exist_ok=True)
        with args.output.open("x", encoding="utf-8") as output:
            json.dump(report, output, indent=2, allow_nan=False)


if __name__ == "__main__":
    main()
