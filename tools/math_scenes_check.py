"""Replay shared M0–M4 classroom scenes on one explicitly selected backend."""
import argparse
import json
from pathlib import Path
import sys
from time import perf_counter_ns


def main():
    parser = argparse.ArgumentParser(__doc__)
    parser.add_argument("--backend", choices=("gx", "agg"), required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=False)
    root = Path(__file__).resolve().parents[1]
    sys.path.insert(0, str(root / "examples"))
    import matplotlib
    matplotlib.use("module://matplotlib_gx.frontend.backend" if args.backend == "gx" else "Agg")
    import numpy as np
    from matplotlib import pyplot as plt
    from PIL import Image
    from interactive_math.baseline import create_scene as integral
    from interactive_math.statistics import create_scene as statistics
    from interactive_math.fields import create_scene as fields
    results = []

    def draw(scene, name):
        started = perf_counter_ns()
        scene.figure.canvas.draw()
        elapsed = perf_counter_ns()-started
        pixels = np.asarray(scene.figure.canvas.buffer_rgba())
        Image.fromarray(pixels).save(args.output / f"{name}.png")
        results.append(dict(name=name, draw_ns=elapsed,
                            receipt=getattr(scene.figure.canvas, "_gx_receipt", None)))

    try:
        scene = integral()
        for upper in (0., 1., 2.):
            scene.update(upper)
            np.testing.assert_allclose(scene.point.get_offsets(), [[upper, upper**2]])
            draw(scene, f"integral-{upper:.0f}")
        scene.axes.set_xlim(2.6, -0.2)
        scene.axes.set_ylim(5, -0.3)
        scene.figure.set_size_inches(8, 6)
        draw(scene, "integral-reverse-resize")
        plt.close(scene.figure)
        scene = statistics()
        np.testing.assert_array_equal(scene.histogram[0], np.histogram(scene.samples, bins=scene.histogram[1])[0])
        draw(scene, "statistics")
        scene.set_view(-2, 2)
        draw(scene, "statistics-view")
        scene.set_samples(np.array([-4., -1., -1., 0., 1., 2., 4.]))
        np.testing.assert_array_equal(scene.histogram[0], np.histogram(scene.samples, bins=scene.histogram[1])[0])
        draw(scene, "statistics-update")
        plt.close(scene.figure)
        scene = fields()
        draw(scene, "fields")
        draw(scene, "fields-stable")
        results.append(dict(name="fields-solve", timings=scene.update(.2)))
        draw(scene, "fields-update")
        scene.axes[1, 0].invert_xaxis()
        scene.figure.set_size_inches(10, 6)
        draw(scene, "fields-reverse-resize")
        if args.backend == "gx":
            assert "matplotlib.backends.backend_agg" not in sys.modules
            results.append(dict(native=scene.figure.canvas._gx_renderer.stats()))
    except BaseException as error:
        results.append(dict(error=repr(error)))
        raise
    finally:
        plt.close("all")
        (args.output / "results.json").write_text(json.dumps(results, indent=2), encoding="utf-8")
    print(f"{args.backend}: completed {len(results)} records in {args.output}")


if __name__ == "__main__":
    main()
