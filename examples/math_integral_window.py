"""Drag the red point; Escape cancels. Requires a GX `window` wheel.

Ordinary Python owns the setters. No sync/commit and no renderer-specific input
callbacks are needed. Closing the window ends plt.show().
"""
import matplotlib

matplotlib.use("module://matplotlib_gx.frontend.backend")
from matplotlib import pyplot as plt
from interactive_math.baseline import create_scene
from interactive_math.drag import DragUpperLimit


def main():
    scene = create_scene()
    controller = DragUpperLimit(scene)
    try:
        plt.show()
    finally:
        controller.close()
        plt.close(scene.figure)


if __name__ == "__main__":
    main()
