"""Three-way image comparison for the ordered route gate (R1.2).

Reads the manifest written by `ordered-depth-compare`, renders the same neutral
scene in Matplotlib 3.11.2 (Agg), and reports per-scene metrics between the
three images:

    depth     vs agg
    composite vs agg
    depth     vs composite

Metrics: MAE, RMSE, changed-pixel ratio, changed BBox, SSIM, alpha difference
(over the union of non-background pixels) and a hard-failure verdict.

Usage:
    python tools/compare_three_way.py <manifest.json> <scenes.json> [--out report.json]
"""

import argparse
import json
import sys

import numpy as np
from PIL import Image

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt  # noqa: E402
from matplotlib.lines import Line2D  # noqa: E402
from matplotlib.path import Path  # noqa: E402
from matplotlib.patches import PathPatch  # noqa: E402


def parse_hex(color):
    color = color.lstrip("#")
    if len(color) == 6:
        return tuple(int(color[i : i + 2], 16) / 255.0 for i in (0, 2, 4))
    if len(color) == 8:
        return tuple(int(color[i : i + 2], 16) / 255.0 for i in (0, 2, 4, 6))
    raise ValueError(f"bad color {color}")


CAP = {"butt": "butt", "round": "round", "square": "projecting"}
JOIN = {"miter": "miter", "bevel": "bevel", "round": "round"}


def _new_axes(scene):
    spec = scene["frame"]
    w, h = spec["width"], spec["height"]
    dpi = spec["dpi"]
    fig = plt.figure(figsize=(w / dpi, h / dpi), dpi=dpi)
    ax = fig.add_axes([0, 0, 1, 1])
    x_range = scene.get("x_range") or [0.0, float(w)]
    y_range = scene.get("y_range") or [0.0, float(h)]
    ax.set_xlim(x_range[0], x_range[1])
    ax.set_ylim(y_range[0], y_range[1])
    ax.axis("off")
    return fig, ax


def _add_artist(ax, artist):
    style = artist["style"]
    color = parse_hex(style["color"])
    alpha = style.get("alpha")
    if alpha is not None:
        color = (*color[:3], alpha)
    lw = style["linewidth_pt"]
    if artist["kind"] == "line":
        pts = np.asarray(artist["points"], dtype=float)
        line = Line2D(
            pts[:, 0],
            pts[:, 1],
            linewidth=lw,
            color=color,
            solid_capstyle=CAP[style["solid_capstyle"]],
            solid_joinstyle=JOIN[style["solid_joinstyle"]],
            dash_capstyle=CAP[style["solid_capstyle"]],
            dash_joinstyle=JOIN[style["solid_joinstyle"]],
        )
        dash = style.get("dash")
        if dash:
            # Matplotlib scales a dash pattern by the line width, the same way
            # the PlotQ dash does (points * width_points * dpi / 72). Pass the raw
            # pattern; pre-multiplying by lw here would double-scale it.
            line.set_linestyle((dash["offset_points"], tuple(dash["pattern"])))
            line.set_dash_capstyle(CAP[dash["cap"]])
            line.set_dash_joinstyle(JOIN[dash["join"]])
        ax.add_line(line)
    else:
        verts, codes = build_path(artist["commands"])
        patch = PathPatch(
            Path(verts, codes),
            fill=False,
            edgecolor=color,
            linewidth=lw,
            capstyle=CAP[style["solid_capstyle"]],
            joinstyle=JOIN[style["solid_joinstyle"]],
        )
        ax.add_patch(patch)


def render_agg(scene):
    """Render one scene's first frame in Matplotlib/Agg at the same pixel size.

    Each artist is rendered on its own transparent layer so a per-artist clip
    rectangle can be applied as an exact pixel mask, then the layers are
    alpha-composited in painter order over the background. Matplotlib's own
    clip path does not reliably clip a line to a display-pixel box, so the mask
    is applied in pixel space, which is what the PlotQ clip does.
    """
    spec = scene["frame"]
    w, h = spec["width"], spec["height"]
    background = np.array(parse_hex(spec["background"])) * 255.0
    canvas = np.tile(background, (h, w, 1))

    block = scene["frames"][0]
    artists = sorted(
        block["artists"], key=lambda a: (a["zorder"], a["insertion_index"])
    )
    for artist in artists:
        if not artist.get("visible", True):
            continue
        fig, ax = _new_axes(scene)
        fig.patch.set_alpha(0.0)
        ax.set_facecolor((0, 0, 0, 0))
        _add_artist(ax, artist)
        fig.canvas.draw()
        layer = np.asarray(fig.canvas.buffer_rgba()).astype(np.float64)
        plt.close(fig)
        rgb = layer[:, :, :3]
        coverage = layer[:, :, 3] / 255.0
        clip = artist.get("clip")
        mask = np.ones((h, w), dtype=bool)
        if clip is not None:
            # Display y is bottom-left; numpy row 0 is the top.
            x0 = int(np.floor(clip["x0"]))
            x1 = int(np.ceil(clip["x1"]))
            y0 = int(np.floor(clip["y0"]))
            y1 = int(np.ceil(clip["y1"]))
            mask[:] = False
            r0 = max(0, h - y1)
            r1 = min(h, h - y0)
            c0 = max(0, x0)
            c1 = min(w, x1)
            if r1 > r0 and c1 > c0:
                mask[r0:r1, c0:c1] = True
        # Alpha-composite only where the artist drew and the clip allows it.
        cov = (coverage * mask)[:, :, None]
        canvas = rgb * cov + canvas * (1.0 - cov)

    return canvas.astype(np.uint8)


def build_path(commands):
    verts = []
    codes = []
    for cmd in commands:
        code = cmd["code"]
        pts = cmd["points"]
        if code == "move":
            verts.append(pts[0])
            codes.append(Path.MOVETO)
        elif code == "line":
            verts.append(pts[0])
            codes.append(Path.LINETO)
        elif code == "quad":
            verts.extend([pts[0], pts[1]])
            codes.extend([Path.CURVE3, Path.CURVE3])
        elif code == "cubic":
            verts.extend([pts[0], pts[1], pts[2]])
            codes.extend([Path.CURVE4, Path.CURVE4, Path.CURVE4])
        elif code == "close":
            verts.append(verts[-1] if verts else [0, 0])
            codes.append(Path.CLOSEPOLY)
    return verts, codes


def load_rgb(path):
    return np.asarray(Image.open(path).convert("RGB")).astype(np.float64)


def ssim(a, b):
    """Global SSIM on the luminance channel (gaussian-free, uniform windows)."""
    a = a.mean(axis=2)
    b = b.mean(axis=2)
    mu_a, mu_b = a.mean(), b.mean()
    var_a, var_b = a.var(), b.var()
    cov = ((a - mu_a) * (b - mu_b)).mean()
    c1 = (0.01 * 255) ** 2
    c2 = (0.03 * 255) ** 2
    return float(
        ((2 * mu_a * mu_b + c1) * (2 * cov + c2))
        / ((mu_a**2 + mu_b**2 + c1) * (var_a + var_b + c2))
    )


def compare(a, b, threshold=8):
    diff = np.abs(a - b)
    mae = float(diff.mean())
    rmse = float(np.sqrt((diff**2).mean()))
    changed = (diff.max(axis=2) > threshold)
    changed_ratio = float(changed.mean())
    bbox = None
    if changed.any():
        ys, xs = np.where(changed)
        bbox = [int(xs.min()), int(ys.min()), int(xs.max()), int(ys.max())]
    return {
        "mae": mae,
        "rmse": rmse,
        "changed_ratio": changed_ratio,
        "changed_bbox": bbox,
        "ssim": ssim(a, b),
    }


def alpha_diff(a, b):
    """Mean absolute difference over pixels either image marks non-background."""
    aa = a.mean(axis=2)
    bb = b.mean(axis=2)
    union = (aa < 250) | (bb < 250)
    if not union.any():
        return 0.0
    return float(np.abs(aa - bb)[union].mean())


def hard_failure(metrics, changed_limit=0.04, ssim_floor=0.95):
    """Structural divergence, tolerant of antialiasing edges.

    PlotQ renders with MSAA and Agg with coverage AA, so every stroke edge differs
    by a sub-pixel amount. A real regression moves whole regions: it changes
    far more than a few percent of pixels, or drops global SSIM. The verdict
    keys on those two signals; MAE and RMSE stay reported for reference but do
    not decide the verdict, because a sharp cap tip can inflate RMSE while the
    geometry is correct.
    """
    return metrics["changed_ratio"] > changed_limit or metrics["ssim"] < ssim_floor


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("manifest")
    parser.add_argument("scenes")
    parser.add_argument("--out")
    args = parser.parse_args()

    manifest = json.load(open(args.manifest, encoding="utf-8"))
    scenes = json.load(open(args.scenes, encoding="utf-8"))
    scene_by_name = {s["name"]: s for s in scenes["scenes"]}

    import os

    base = os.path.dirname(os.path.abspath(args.manifest))

    results = []
    for record in manifest["scenes"]:
        name = record["scene"]
        if name not in scene_by_name:
            continue
        if record.get("status") == "rejected":
            # The depth route rejects this scene by design (for example a
            # dashed curve); no route produces a comparable image.
            results.append(
                {
                    "scene": name,
                    "status": "rejected",
                    "rejection": record.get("rejection"),
                    "composite_vs_agg": None,
                    "depth_vs_agg": None,
                    "depth_vs_composite": None,
                }
            )
            continue
        composite = load_rgb(os.path.join(base, record["composite"]["path"]))
        agg = render_agg(scene_by_name[name]).astype(np.float64)
        composite_vs_agg = compare(composite, agg)
        depth = load_rgb(os.path.join(base, record["depth"]["path"]))
        depth_vs_agg = compare(depth, agg)
        depth_vs_composite = compare(depth, composite)

        results.append(
            {
                "scene": name,
                "status": "drawn",
                "composite_vs_agg": {
                    **composite_vs_agg,
                    "alpha_diff": alpha_diff(composite, agg),
                    "hard_failure": hard_failure(composite_vs_agg),
                },
                "depth_vs_agg": {
                    **depth_vs_agg,
                    "alpha_diff": alpha_diff(depth, agg),
                    "hard_failure": hard_failure(depth_vs_agg),
                },
                "depth_vs_composite": {
                    **depth_vs_composite,
                    "alpha_diff": alpha_diff(depth, composite),
                    "hard_failure": hard_failure(depth_vs_composite),
                },
            }
        )

    report = {"manifest": args.manifest, "results": results}
    if args.out:
        json.dump(report, open(args.out, "w", encoding="utf-8"), indent=2)
    else:
        json.dump(report, sys.stdout, indent=2)


if __name__ == "__main__":
    main()
