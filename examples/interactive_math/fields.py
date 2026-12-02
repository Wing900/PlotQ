"""M4 shared scalar/vector workloads; all numerical plotting uses official APIs."""
from dataclasses import dataclass
from time import perf_counter_ns
import numpy as np


def sample_field(phase):
    x = np.linspace(-2, 2, 33)
    y = np.linspace(-1.5, 1.5, 25)
    xx, yy = np.meshgrid(x, y)
    mask = (xx - 0.6)**2 + (yy + 0.3)**2 < 0.12
    z = np.ma.array(np.sin(2*xx + phase) * np.cos(2*yy), mask=mask)
    u = np.ma.array(-yy + 0.3*np.cos(phase), mask=mask)
    v = np.ma.array(xx + 0.3*np.sin(phase), mask=mask)
    return x, y, z, u, v


def stream_field(axes, x, y, u, v):
    before = set(axes.patches)
    result = axes.streamplot(x, y, u, v, density=0.7, color="#2457a7", linewidth=1)
    return result, tuple(patch for patch in axes.patches if patch not in before)


@dataclass
class FieldScene:
    figure: object
    axes: object
    image: object
    mesh: object
    contours: object
    vectors: object
    streams: object
    stream_arrows: tuple
    levels: np.ndarray
    label: object

    def update(self, phase):
        begin = perf_counter_ns()
        x, y, z, u, v = sample_field(phase)
        sampled = perf_counter_ns()
        self.image.set_data(z)
        self.mesh.set_array(z)
        self.vectors.set_UVC(u[::3, ::3], v[::3, ::3], z[::3, ::3])
        staged = perf_counter_ns()
        contours = self.axes[0, 2].contourf(x, y, z, levels=self.levels, cmap="viridis")
        self.contours.remove()
        self.contours = contours
        contoured = perf_counter_ns()
        streams, arrows = stream_field(self.axes[1, 1], x, y, u, v)
        self.streams.lines.remove()
        for arrow in self.stream_arrows:
            arrow.remove()
        self.streams, self.stream_arrows = streams, arrows
        integrated = perf_counter_ns()
        self.label.set_text(f"phase={phase:.2f}\nMask: circular obstacle\nPress Space to update")
        return dict(sample_ns=sampled-begin, setter_ns=staged-sampled,
                    contour_ns=contoured-staged, stream_integrate_ns=integrated-contoured)


def create_scene():
    from matplotlib import pyplot as plt
    x, y, z, u, v = sample_field(0)
    figure, axes = plt.subplots(2, 3, figsize=(12, 7.2), dpi=100)
    figure.subplots_adjust(wspace=0.35, hspace=0.35)
    cmap = plt.get_cmap("viridis").with_extremes(bad=(0, 0, 0, 0))
    dx, dy = x[1]-x[0], y[1]-y[0]
    image = axes[0, 0].imshow(z, origin="lower", interpolation="nearest", aspect="auto",
        extent=(x[0]-dx/2, x[-1]+dx/2, y[0]-dy/2, y[-1]+dy/2), vmin=-1, vmax=1, cmap=cmap)
    edges_x = np.linspace(x[0]-dx/2, x[-1]+dx/2, len(x)+1)
    edges_y = np.linspace(y[0]-dy/2, y[-1]+dy/2, len(y)+1)
    mesh = axes[0, 1].pcolormesh(edges_x, edges_y, z, shading="flat", snap=False,
                               vmin=-1, vmax=1, cmap=cmap)
    levels = np.linspace(-1, 1, 9)
    contours = axes[0, 2].contourf(x, y, z, levels=levels, cmap="viridis")
    vectors = axes[1, 0].quiver(x[::3], y[::3], u[::3, ::3], v[::3, ::3], z[::3, ::3],
        angles="xy", scale_units="xy", scale=5, cmap=cmap, clim=(-1, 1))
    axes[1, 0].arrow(-1.8, -1.2, 0.5, 0.3, width=0.03, color="#c84b31")
    streams, arrows = stream_field(axes[1, 1], x, y, u, v)
    axes[1, 2].set_axis_off()
    label = axes[1, 2].text(0.05, 0.75, "phase=0.00\nMask: circular obstacle\nPress Space to update",
                           transform=axes[1, 2].transAxes)
    for axis, title in zip(axes.flat, ("Scalar image", "Scalar mesh", "Contours", "Direction field", "Streamlines", "")):
        axis.set_title(title)
        if axis is not axes[1, 2]:
            axis.set(xlim=(-2, 2), ylim=(-1.5, 1.5))
    figure.colorbar(image, ax=axes[0, 0], label="Scalar value")
    return FieldScene(figure, axes, image, mesh, contours, vectors, streams, arrows, levels, label)
