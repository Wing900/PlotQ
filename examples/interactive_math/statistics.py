"""M3 sample owners and official Matplotlib statistics, shared by all backends."""
from dataclasses import dataclass
from time import perf_counter_ns
import numpy as np


@dataclass
class StatisticsScene:
    figure: object
    axes: object
    samples: np.ndarray
    histogram: tuple
    distribution: object
    box: dict
    errors: object
    probabilities: object

    def set_view(self, left, right):
        """Pure view operation: reuse statistics and all returned Artists."""
        for axis in self.axes.flat[:2]:
            axis.set_xlim(left, right)

    def set_samples(self, samples):
        """Recompute with official APIs; solver time excludes canvas.draw().

        Hist/boxplot/ecdf have no universal set_samples method. Remove their
        returned Artists and call their official constructors on existing Axes.
        The caller retains its array; this example owns a detached sample copy.
        """
        values = np.array(samples, dtype=float, copy=True)
        if values.ndim != 1 or not len(values) or not np.isfinite(values).all():
            raise ValueError("statistics example needs a nonempty finite sample vector")
        started = perf_counter_ns()
        histogram = self.axes[0, 0].hist(values, bins=np.linspace(-4, 4, 25), color="#2457a7")
        distribution = self.axes[0, 1].ecdf(values, color="#2457a7", compress=True)
        box = self.axes[1, 0].boxplot(values, orientation="horizontal", patch_artist=True,
            flierprops={"marker": "o", "markersize": 3}, medianprops={"color": "#c84b31"})
        self.histogram[2].remove()
        self.distribution.remove()
        for artists in self.box.values():
            for artist in artists:
                artist.remove()
        self.histogram, self.distribution, self.box = histogram, distribution, box
        self.samples = values
        return perf_counter_ns() - started


def create_scene(seed=704):
    from matplotlib import pyplot as plt
    samples = np.random.default_rng(seed).normal(size=512)
    figure, axes = plt.subplots(2, 3, figsize=(12, 7.2), dpi=100)
    histogram = axes[0, 0].hist(samples, bins=np.linspace(-4, 4, 25), color="#2457a7")
    distribution = axes[0, 1].ecdf(samples, color="#2457a7", compress=True)
    box = axes[1, 0].boxplot(samples, orientation="horizontal", patch_artist=True,
        flierprops={"marker": "o", "markersize": 3}, medianprops={"color": "#c84b31"})
    probabilities = axes[0, 2].bar([0, 1, 2, 3], [0.125, 0.375, 0.375, 0.125], color="#2457a7")
    errors = axes[1, 1].errorbar([1, 2, 3], [1, 1.5, 2], yerr=[0.2, 0.3, 0.2],
        fmt="o-", color="#c84b31", capsize=4)
    axes[1, 2].set_axis_off()
    axes[1, 2].text(0.05, 0.7, "Same samples\nOfficial histogram + ECDF + boxplot\nView updates reuse statistics",
        transform=axes[1, 2].transAxes)
    for axis, title in zip(axes.flat, ("Histogram", "Empirical CDF", "Binomial probability",
                                       "Boxplot", "Errors", "")):
        axis.set_title(title)
    return StatisticsScene(figure, axes, samples, histogram, distribution, box, errors, probabilities)
