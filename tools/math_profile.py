"""CPU attribution only; profiler timings are never acceptance frame timings."""
import argparse
import cProfile
from pathlib import Path
import pstats
import sys


def main():
    parser = argparse.ArgumentParser(__doc__)
    parser.add_argument("--scene", choices=("integral", "fields"), required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=False)
    sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "examples"))
    import matplotlib
    matplotlib.use("module://matplotlib_gx.frontend.backend")
    from matplotlib import pyplot as plt
    if args.scene == "integral":
        from interactive_math.baseline import create_scene
    else:
        from interactive_math.fields import create_scene
    scene = create_scene()
    try:
        scene.figure.canvas.draw()
        profile = cProfile.Profile()
        profile.enable()
        for frame in range(20):
            if args.scene == "integral":
                scene.update(1 + frame / 40)
            scene.figure.canvas.draw()
        profile.disable()
        profile.dump_stats(args.output / "cpu.pstats")
        with (args.output / "cpu.txt").open("w", encoding="utf-8") as stream:
            stats = pstats.Stats(profile, stream=stream)
            stats.sort_stats("cumulative").print_stats(40)
            stats.sort_stats("tottime").print_stats(30)
    finally:
        plt.close("all")


if __name__ == "__main__":
    main()
