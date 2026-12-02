"""M5: positive log axes using official setters and data inverse picking."""
import matplotlib
matplotlib.use('module://matplotlib_gx.frontend.backend')
from matplotlib import pyplot as plt
from interactive_math.logarithmic import create_scene
from interactive_math.drag import DragUpperLimit


def create_window():
    scene = create_scene()
    controller = DragUpperLimit(scene, point_position=scene.position)

    def key(event):
        modes = {'x': ('log', 'linear'), 'y': ('linear', 'log'), 'l': ('log', 'log')}
        if event.key in modes:
            scene.set_scales(*modes[event.key])
            scene.figure.canvas.draw_idle()

    scene.figure.canvas.mpl_connect('key_press_event', key)
    return scene, controller


def main():
    scene, controller = create_window()
    # Keep the callback owner alive for the whole blocking window lifetime.
    plt.show()
    controller.close()


if __name__ == '__main__':
    main()
