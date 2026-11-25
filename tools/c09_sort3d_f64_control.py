"""Recompute f64 depths from source coordinates without calling Artist projection."""
import json
from pathlib import Path

import numpy as np

from c09_sort3d_oracle import scene


def project(points, azim, projection):
    _, ax = scene(azim, projection)
    xyz = np.asarray(points, dtype=np.float64)
    xyzw = np.concatenate((xyz, np.ones((*xyz.shape[:-1], 1))), axis=-1)
    matrix = ax.get_proj()
    clip = np.dot(matrix, xyzw.T).T if xyz.ndim == 2 else xyzw @ matrix.T
    return xyz, clip[..., :3] / clip[..., 3:]


def main():
    path = Path(__file__).resolve().parents[1] / "tests/fixtures/c09-sort3d/oracle.json"
    fixture = json.loads(path.read_text(encoding="utf-8"))
    if np.__version__ != fixture["numpy"]:
        raise SystemExit(f"Expected NumPy {fixture['numpy']}, got {np.__version__}")
    for case in fixture["scatter"]:
        xyz, projected = project(case["points"], case["azim"], case["projection"])
        masked = (np.abs(xyz) > 1).any(axis=1)
        if case["projection"] == "persp":
            masked |= (np.abs(projected[:, :2]) > 1).any(axis=1) | (projected[:, 2] > 0)
        data = np.ma.array(projected[:, 2], mask=masked)
        assert masked.tolist() == [d is None for d in case["depths"]], case
        np.testing.assert_allclose(data.compressed(), [d for d in case["depths"] if d is not None], rtol=0, atol=2e-15)
        order = np.ma.argsort(data)[::-1].tolist()
        assert order == case["raw_order"], case
        assert [i for i in order if not masked[i]] == case["visible_order"], case
        assert [case["sizes"][i] for i in order] == case["ordered_sizes"], case
    for case in fixture["faces"]:
        _, projected = project(case["vertices"], case["azim"], case["projection"])
        depth = getattr(np, case["mode"])(projected[..., 2], axis=-1)
        np.testing.assert_allclose(depth, case["depths"], rtol=0, atol=2e-15)
        assert np.argsort(depth)[::-1].tolist() == case["order"], case
    for case in fixture["ties"]:
        n = case["n"]
        xyz = np.column_stack(((np.arange(n) % 2) * 0.5, np.linspace(-0.75, 0.75, n), np.zeros(n)))
        tri = xyz[:, None, :] + [[0, 0, -0.01], [0, 0.01, 0.01], [0, -0.01, 0.01]]
        _, points = project(xyz, 0, "ortho")
        _, faces = project(tri, 0, "ortho")
        assert np.ma.argsort(np.ma.array(points[:, 2]))[::-1].tolist() == case["scatter_order"], n
        assert np.argsort(faces[..., 2].min(axis=1))[::-1].tolist() == case["face_order"], n
    print(f"NumPy {np.__version__}: {len(fixture['scatter'])} scatter, "
          f"{len(fixture['faces'])} face, {2 * len(fixture['ties'])} large-tie permutations matched")


if __name__ == "__main__":
    main()
