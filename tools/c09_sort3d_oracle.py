"""Freeze official mplot3d collection ordering and f32 collision witnesses."""
import argparse
import json
from pathlib import Path

import matplotlib

matplotlib.use("Agg")
from matplotlib.backends.backend_agg import FigureCanvasAgg
from matplotlib.figure import Figure
from mpl_toolkits.mplot3d.art3d import Poly3DCollection
import numpy as np


def scene(azim, projection="ortho"):
    fig = Figure(figsize=(2, 2))
    canvas = FigureCanvasAgg(fig)
    ax = fig.add_subplot(projection="3d")
    ax.set(xlim=(-1, 1), ylim=(-1, 1), zlim=(-1, 1))
    ax.set_axis_off()
    ax.set_proj_type(projection)
    ax.view_init(elev=0, azim=azim)
    return canvas, ax


def has_f32_collision(a, b):
    return bool(a != b and np.float32(a) == np.float32(b))


def scatter(azim, projection="ortho", center=0.):
    canvas, ax = scene(azim, projection)
    x = [center, center, center + 1e-9, -0.5, 0.5, 1.5]
    y = [-0.5, 0.1, 0.0, -0.3, 0.3, 0.0]
    sizes = [10, 20, 30, 40, 50, 60]
    artist = ax.scatter(x, y, [0] * len(x), s=sizes, axlim_clip=True, depthshade=False)
    canvas.draw()
    depth = artist._vzs
    mask = np.ma.getmaskarray(depth)
    order = artist._z_markers_idx.tolist()
    assert mask[-1]
    if not mask[:3].any():
        assert depth[0] == depth[1] and has_f32_collision(depth[0], depth[2])
    assert artist._sizes.tolist() == [sizes[i] for i in order]
    return dict(azim=azim, projection=projection, center=center, points=list(zip(x, y, [0] * len(x))),
                depths=[None if m else float(d) for d, m in zip(depth.data, mask)],
                raw_order=order, visible_order=[i for i in order if not mask[i]],
                sizes=sizes, ordered_sizes=artist._sizes.tolist(),
                f32_collision_pair=[0, 2])


def faces(azim, mode, projection="ortho", center=0.):
    canvas, ax = scene(azim, projection)
    x = [[-0.5, 0.55, 0.55], [-0.2, -0.2, 0.7], [center] * 3,
         [center] * 3, [center + 1e-9] * 3]
    yz = [[-0.4, -0.4], [0.4, -0.4], [0, 0.4]]
    verts = np.array([[([u, *p]) for u, p in zip(row, yz)] for row in x])
    # Exact binary fractions encode original face IDs without color rounding.
    colors = [(i / 8, 0, 0, 1) for i in range(len(verts))]
    artist = Poly3DCollection(verts, zsort=mode, facecolors=colors)
    ax.add_collection3d(artist)
    canvas.draw()
    order = [int(c[0] * 8) for c in artist.get_facecolor()]
    assert sorted(order) == list(range(len(verts)))
    xyz1 = np.concatenate([verts, np.ones((*verts.shape[:2], 1))], axis=-1)
    clip = xyz1 @ ax.M.T
    depths = getattr(np, mode)(clip[..., 2] / clip[..., 3], axis=-1)
    assert depths[2] == depths[3] and has_f32_collision(depths[2], depths[4])
    return dict(azim=azim, projection=projection, center=center, mode=mode, vertices=verts.tolist(), depths=depths.tolist(),
                order=order, f32_collision_pair=[2, 4])


def ties(n):
    canvas, ax = scene(0)
    y = np.linspace(-0.75, 0.75, n)
    x = np.zeros(n)
    # Two interleaved depth classes, each with many exact ties.
    x[1::2] = 0.5
    z = np.zeros(n)
    markers = ax.scatter(x, y, z, depthshade=False)
    tri = np.stack([np.stack([x, y + dy, z + dz], axis=-1)
                    for dy, dz in ((0, -0.01), (0.01, 0.01), (-0.01, 0.01))], axis=1)
    colors = [(i / n, 0., 0., 1.) for i in range(n)]
    mesh = Poly3DCollection(tri, zsort="min", facecolors=colors)
    ax.add_collection3d(mesh)
    canvas.draw()
    scatter_order = markers._z_markers_idx.tolist()
    face_order = [int(c[0] * n) for c in mesh.get_facecolor()]
    assert np.unique(markers._vzs).size == 2
    for order in (scatter_order, face_order):
        assert sorted(order) == list(range(n))
        assert [i % 2 for i in order] == [0] * (n // 2) + [1] * (n // 2)
    return dict(n=n, scatter_order=scatter_order, face_order=face_order)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    assert matplotlib.__version__ == "3.11.2" and np.__version__ == "2.5.4"
    azimuths = [0, 180]
    result = dict(matplotlib=matplotlib.__version__, numpy=np.__version__, backend="Agg",
                  scatter=[scatter(a) for a in azimuths],
                  faces=[faces(a, m) for a in azimuths for m in ("average", "min", "max")])
    assert len({tuple(f["order"]) for f in result["faces"][:3]}) == 3
    result["scatter"] += [scatter(0, "persp", -0.5), scatter(0, "ortho", 0.375)]
    result["faces"] += [faces(a, m, p, c) for a, p, c in [(0, "persp", 0.), (180, "persp", 0.), (0, "ortho", 0.375)] for m in ("average", "min", "max")]
    result["ties"] = [ties(n) for n in (32, 128, 1024)]
    args.output.write_text(json.dumps(result, indent=2, allow_nan=False) + "\n",
                           encoding="utf-8", newline="\n")


if __name__ == "__main__":
    main()
