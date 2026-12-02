"""Dynamic scalar / direction / streamline fields. Requires a GX window wheel."""
import matplotlib
matplotlib.use("module://matplotlib_gx.frontend.backend")
from matplotlib import pyplot as plt
from interactive_math.fields import create_scene


def main():
    scene = create_scene()
    phase = 0.

    def update(event):
        nonlocal phase
        if event.key == " ":
            phase += 0.2
            print("official field work (draw excluded):", scene.update(phase))
            scene.figure.canvas.draw_idle()

    def drawn(event):
        print("draw receipt (GPU completion not measured):", scene.figure.canvas._gx_receipt)

    scene.figure.canvas.mpl_connect("key_press_event", update)
    scene.figure.canvas.mpl_connect("draw_event", drawn)
    plt.show()


if __name__ == "__main__":
    main()
