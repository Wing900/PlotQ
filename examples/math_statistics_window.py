"""M3: press R to resample, V to change only view limits. Requires window wheel."""
import matplotlib
matplotlib.use("module://matplotlib_gx.frontend.backend")
from matplotlib import pyplot as plt
import numpy as np
from interactive_math.statistics import create_scene


def main():
    scene = create_scene()
    rng = np.random.default_rng(705)
    zoomed = False

    def key(event):
        nonlocal zoomed
        if event.key == "r":
            solve_ns = scene.set_samples(rng.normal(size=512))
            print(f"official statistics recompute: {solve_ns / 1e6:.3f} ms (draw excluded)")
        elif event.key == "v":
            zoomed = not zoomed
            scene.set_view(-2 if zoomed else -4, 2 if zoomed else 4)
        else:
            return
        scene.figure.canvas.draw_idle()

    scene.figure.canvas.mpl_connect("key_press_event", key)
    plt.show()


if __name__ == "__main__":
    main()
