"""Same-renderer comparison covering linear/coded dispatch and updates."""
import argparse
from pathlib import Path
import numpy as np
from matplotlib.figure import Figure
from matplotlib.patches import Polygon, PathPatch
from matplotlib.path import Path as MplPath
from matplotlib.collections import PolyCollection, LineCollection
from matplotlib_gx.frontend.backend import FigureCanvasGX


def run(directory, capture):
    directory.mkdir(parents=True, exist_ok=True)
    figure = Figure(figsize=(6, 4), dpi=100)
    canvas = FigureCanvasGX(figure)
    ax = figure.add_subplot()
    ax.set(xlim=(-2, 2), ylim=(-2, 2))
    polygon = Polygon([[-1, -1], [0, 1], [1, -1]], facecolor='skyblue', edgecolor='black')
    ax.add_patch(polygon)
    path = MplPath([[-1, 0], [0, 1.5], [1, 0]], [1, 3, 3])
    curve = PathPatch(path, facecolor='none', edgecolor='red')
    ax.add_patch(curve)
    ax.add_collection(PolyCollection([[[-1.5, -1], [-1.2, 0], [-.8, -.5]]], facecolors='green'))
    ax.add_collection(LineCollection([[[.5, 1], [1.5, 1.5]]], colors='purple'))
    pixels = 0
    try:
        for frame in range(5):
            if frame == 1: polygon.set_xy([[-1, -1], [0, .5], [1, -1]])
            if frame == 2: polygon.set_facecolor('orange'); curve.set_linewidth(2.)
            if frame == 3: ax.set_xlim(-3, 3)
            if frame == 4: figure.set_size_inches(7, 4.5)
            canvas.draw()
            image = canvas.buffer_rgba().copy()
            target = directory / f'{frame}.npy'
            if capture: np.save(target, image)
            else: np.testing.assert_array_equal(image, np.load(target)); pixels += image.shape[0] * image.shape[1]
    finally:
        canvas.close()
    print(dict(frames=5, compared_pixels=pixels, capture=capture))


if __name__ == '__main__':
    parser = argparse.ArgumentParser()
    parser.add_argument('directory', type=Path)
    parser.add_argument('--capture', action='store_true')
    args = parser.parse_args()
    run(args.directory, args.capture)
