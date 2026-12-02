"""Frozen M0 workload. Importing this module never opens a window or draws."""
from dataclasses import dataclass

import numpy as np


@dataclass
class BaselineScene:
    figure: object
    axes: object
    line: object
    point: object
    area: object
    label: object
    samples: np.ndarray

    def update(self, upper):
        """Official setters own all mutations; callers decide when to draw."""
        upper = float(np.clip(upper, 0, 2))
        x = self.samples * upper / 2
        self.line.set_data(x, x * x)
        self.point.set_offsets([[upper, upper * upper]])
        self.area.set_data(x, np.zeros_like(x), x * x)
        self.label.set_position((upper, upper * upper))
        self.label.set_text(f"a={upper:.3f}; integral={upper ** 3 / 3:.6f}")


def create_scene(*, background_points=0):
    """960×720 physical pixels at 100 DPI, 1024 samples, fixed view."""
    from matplotlib import pyplot as plt

    figure, axes = plt.subplots(figsize=(9.6, 7.2), dpi=100)
    axes.set(xlim=(-0.2, 2.6), ylim=(-0.3, 5), xlabel="x", ylabel="y")
    axes.grid(True)
    samples = np.linspace(0, 2, 1024)
    line, = axes.plot(samples, samples ** 2, color="#2457a7")
    point = axes.scatter([2.0], [4.0], s=64, color="#c84b31")
    area = axes.fill_between(samples, 0, samples ** 2, color="#8bb5df", alpha=0.5)
    label = axes.text(2, 4, "a=2.000; integral=2.666667", fontsize=10)
    if background_points:
        rng = np.random.default_rng(704)
        xy = rng.uniform([0, 0], [2, 4], size=(background_points, 2))
        axes.scatter(xy[:, 0], xy[:, 1], s=2, color="#b8c0cc", zorder=0)
    return BaselineScene(figure, axes, line, point, area, label, samples)


def input_sequence():
    """Frozen forward/reverse trajectory, including exact endpoints."""
    return np.concatenate((np.linspace(0, 2, 121), np.linspace(2, 0, 121)))
