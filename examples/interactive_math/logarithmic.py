"""Positive-domain power law with standard log axes and callback-owned data."""
from dataclasses import dataclass
import numpy as np


@dataclass
class LogScene:
    figure: object
    axes: object
    curve: object
    point: object
    label: object
    x: np.ndarray
    upper: float = 10.
    exponent: float = .5

    def position(self):
        return np.array([self.upper, self.upper**self.exponent])

    def update(self, upper):
        self.upper = float(np.clip(upper, 1., 1000.))
        x, y = self.position()
        self.point.set_data([x], [y])
        self.label.set_text(f'x={x:.3f}; y={y:.3f}')

    def set_exponent(self, exponent):
        self.exponent = float(exponent)
        self.curve.set_ydata(self.x**self.exponent)
        self.update(self.upper)

    def set_scales(self, xscale, yscale):
        self.axes.set_xscale(xscale)
        self.axes.set_yscale(yscale)


def create_scene():
    from matplotlib import pyplot as plt
    x = np.geomspace(1., 1000., 1024)
    fig, ax = plt.subplots(figsize=(9.6, 7.2), dpi=100)
    curve, = ax.loglog(x, np.sqrt(x), color='#2457a7')
    point, = ax.plot([10.], [np.sqrt(10.)], 'o', color='#c84b31', markersize=8)
    ax.set(xlim=(.8, 1250), ylim=(.8, 40), xlabel='x', ylabel='y',
           title='Positive power law: drag the red point')
    ax.grid(True)
    label = ax.text(.03, .93, '', transform=ax.transAxes)
    ax.text(.03, .04, 'X: log x   Y: log y   L: log both   Esc: cancel drag', transform=ax.transAxes)
    scene = LogScene(fig, ax, curve, point, label, x)
    scene.update(10.)
    return scene
