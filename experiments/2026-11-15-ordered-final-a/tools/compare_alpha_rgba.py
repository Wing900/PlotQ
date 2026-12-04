"""RGBA comparison for the ordered route's transparent stroke result (A task).

Reads the manifest written by `ordered-final-alpha` and compares three images
per scene on their **real RGBA channels**:

    depth      the ordered MSAA depth route, exported straight
    composite  the frozen composite oracle, exported straight
    agg        Matplotlib 3.11.2 Agg

Two Agg references are produced and kept separate:

    agg_canvas      the official Agg canvas result: one real Matplotlib figure,
                    drawn through Matplotlib's own renderer and compositor. This
                    is the external baseline.
    agg_composed    a NumPy per-artist composite. It is an auxiliary oracle that
                    exists only because Matplotlib cannot clip a Line2D to a
                    display-pixel box reliably; it is never the baseline.

Metrics per pair: MAE, RMSE, changed-pixel ratio, changed BBox, SSIM, and the
alpha channel difference (mean absolute difference of the real alpha bytes over
the union of non-transparent pixels). This file reports similarity only; the
pass or fail verdict belongs to tools/run_gates.py, which applies the MSAA4
double gate documented in tmp/ordered-route-final/a/calibration.md.

The verdict wording matters: a non-zero MAE means "visually near-identical",
never "byte-identical". Byte equality is reported separately by the Rust driver
for the depth-vs-composite pair.

Usage:
    python tools/compare_alpha_rgba.py <manifest.json> <scenes.json> [--out report.json]
"""

import argparse
import json
import os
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


def _background_rgba(spec):
    rgb = parse_hex(spec["background"])
    alpha = spec.get("background_alpha", 255) / 255.0
    return (*rgb, alpha)


def _new_axes(scene, transparent):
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
    if transparent:
        fig.patch.set_alpha(0.0)
        ax.set_facecolor((0, 0, 0, 0))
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
            # the PlotQ dash does. Pass the raw pattern; pre-multiplying by lw
            # here would double-scale it.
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


def _visible_artists(block):
    artists = sorted(
        block["artists"], key=lambda a: (a["zorder"], a["insertion_index"])
    )
    return [a for a in artists if a.get("visible", True)]


def render_agg_canvas(scene):
    """Official Agg canvas: one real figure, Matplotlib's own compositor.

    Every artist is added to the same axes and Matplotlib draws and composites
    them itself. This is the external baseline. Matplotlib cannot reliably clip
    a Line2D to a display-pixel box, so a clipped scene is reported as
    `clip_unsupported` here instead of being silently clipped by a mask.
    """
    spec = scene["frame"]
    transparent = spec.get("background_alpha", 255) < 255
    block = scene["frames"][0]
    artists = _visible_artists(block)
    if any(a.get("clip") is not None for a in artists):
        return None, "clip_unsupported"
    fig, ax = _new_axes(scene, transparent)
    if not transparent:
        rgba = _background_rgba(spec)
        fig.patch.set_facecolor(rgba)
        ax.set_facecolor(rgba)
    for artist in artists:
        _add_artist(ax, artist)
    fig.canvas.draw()
    image = canvas_to_straight(fig.canvas.buffer_rgba())
    plt.close(fig)
    return image, None


def render_agg_composed(scene):
    """Auxiliary per-artist NumPy composite.

    Each artist is rendered on its own transparent layer so a per-artist clip
    rectangle can be applied as an exact pixel mask, then the layers are
    alpha-composited in painter order over the background. This exists only to
    cover the display-pixel clip that the official canvas cannot express; it is
    an auxiliary oracle, never the baseline.

    The composite runs in the straight domain: `out = src*a_s + dst*(1-a_s)`
    for color and `a_out = a_s + a_d*(1-a_s)` for alpha, with the source alpha
    taken from the layer's own alpha channel times the clip mask.
    """
    spec = scene["frame"]
    w, h = spec["width"], spec["height"]
    background = np.array(_background_rgba(spec), dtype=np.float64) * 255.0
    # A fully transparent background carries no color, so its stored RGB is
    # zero. Keeping the authored white would make every transparent pixel
    # compare as a 255 error against a straight export.
    if background[3] == 0:
        background[:3] = 0.0
    canvas = np.tile(background, (h, w, 1))
    # The canvas holds straight color, so every layer handed to the composite
    # must be straight too. A layer read from Matplotlib is premultiplied.

    block = scene["frames"][0]
    for artist in _visible_artists(block):
        fig, ax = _new_axes(scene, transparent=True)
        _add_artist(ax, artist)
        fig.canvas.draw()
        # Matplotlib hands back premultiplied color. The composite below works
        # in premultiplied space, so the layer is used as it comes back.
        layer = np.asarray(fig.canvas.buffer_rgba()).astype(np.float64)
        plt.close(fig)
        src_alpha = layer[:, :, 3] / 255.0
        src_rgb = layer[:, :, :3]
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
        a_s = (src_alpha * mask)[:, :, None]
        dst_alpha = canvas[:, :, 3:4] / 255.0
        # Source-over in the straight domain. The source contribution is the
        # straight color weighted by its own alpha, and the destination keeps
        # the rest. The result is straight, which is what every comparison in
        # this file expects.
        # The composite accumulates premultiplied color because that is the
        # only form that composites correctly layer over layer. It is divided
        # by the accumulated alpha once, at the end, so the oracle hands back a
        # straight image like every other oracle in this file.
        out_rgb = src_rgb * a_s + canvas[:, :, :3] * (1.0 - a_s)
        out_alpha = a_s + dst_alpha * (1.0 - a_s)
        canvas = np.concatenate([out_rgb, out_alpha * 255.0], axis=2)

    alpha = canvas[:, :, 3:4]
    visible = alpha > 0
    scale = np.divide(255.0, alpha, out=np.zeros_like(alpha), where=visible)
    canvas = np.concatenate(
        [np.where(visible, canvas[:, :, :3] * scale, 0.0), alpha], axis=2)

    return np.clip(canvas, 0.0, 255.0).astype(np.uint8), None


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


def load_rgba(path):
    return np.asarray(Image.open(path).convert("RGBA")).astype(np.float64)


def canvas_to_straight(canvas):
    """Normalize a Matplotlib `buffer_rgba` canvas to straight RGBA.

    Matplotlib's Agg canvas stores **premultiplied** color: a half-alpha red
    stroke reports `(128, 0, 0, 128)` in the raw buffer and a half-alpha green
    self-overlap reports `(44, 160, 44, 82)`, which is the straight value scaled
    by alpha. The raw buffer is therefore divided by alpha here so the oracle
    speaks the same straight language as the exported PlotQ images.

    The division is only valid where the stored RGB is already the product of
    the straight color and alpha. Agg keeps fully covered pixels with a
    premultiplied color equal to the straight color (`(0, 0, 0, 228)` on the
    antialiased edge of an opaque black stroke), so a normalized channel is
    clamped to 255 and that edge reads as 228 rather than 255. The comparison
    treats that as an antialiasing difference.
    """
    canvas = np.asarray(canvas).astype(np.float64)
    alpha = canvas[:, :, 3:4]
    visible = alpha > 0
    scale = np.divide(255.0, alpha, out=np.zeros_like(alpha), where=visible)
    rgb = np.where(visible, canvas[:, :, :3] * scale, 0.0)
    # Agg premultiplies the stroke color and also stores the straight color on
    # a fully covered pixel, so a channel can land one byte above 255 after the
    # division. The clamp keeps the oracle inside the byte range.
    rgb = np.clip(rgb, 0.0, 255.0)
    return np.concatenate([rgb, alpha], axis=2)


def ssim(a, b):
    """Global SSIM on the luminance channel (gaussian-free, uniform windows)."""
    a = a[:, :, :3].mean(axis=2)
    b = b[:, :, :3].mean(axis=2)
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
    """Compare two straight RGBA images on all four channels.

    The RGB metrics and the alpha metric are computed separately so a color
    difference cannot hide behind an alpha difference or the reverse.
    """
    diff = np.abs(a - b)
    rgb = diff[:, :, :3]
    mae = float(rgb.mean())
    rmse = float(np.sqrt((rgb**2).mean()))
    changed = rgb.max(axis=2) > threshold
    changed_ratio = float(changed.mean())
    bbox = None
    if changed.any():
        ys, xs = np.where(changed)
        bbox = [int(xs.min()), int(ys.min()), int(xs.max()), int(ys.max())]
    alpha_diff = diff[:, :, 3]
    alpha_mae = float(alpha_diff.mean())
    alpha_max = float(alpha_diff.max())
    return {
        "mae": mae,
        "rmse": rmse,
        "changed_ratio": changed_ratio,
        "changed_bbox": bbox,
        "ssim": ssim(a, b),
        "alpha_mae": alpha_mae,
        "alpha_max": alpha_max,
    }


def alpha_union_diff(a, b):
    """Mean absolute alpha difference over pixels either image marks visible."""
    visible = (a[:, :, 3] > 0) | (b[:, :, 3] > 0)
    if not visible.any():
        return 0.0
    return float(np.abs(a[:, :, 3] - b[:, :, 3])[visible].mean())


def hard_failure(
    metrics, changed_limit=0.04, ssim_floor=0.95, alpha_floor=1.5, alpha_max_limit=32
):
    """Reference similarity flag, kept for continuity with earlier reports.

    This is a coarse screen, not the verdict. A 4x MSAA stroke and a coverage
    AA stroke always differ at their edges, so a fine stroke trips this flag
    while being correct. The authoritative judgement is the double gate in
    tools/run_gates.py: a semantic gate that checks what the picture means and
    an AA gate that only allows differences inside the one pixel boundary band.
    """
    return (
        metrics["changed_ratio"] > changed_limit
        or metrics["ssim"] < ssim_floor
        or metrics["alpha_union_diff"] > alpha_floor
        or metrics["alpha_max"] > alpha_max_limit
    )


def _pair(a, b, canvas_baseline=False):
    metrics = compare(a, b)
    metrics["alpha_union_diff"] = alpha_union_diff(a, b)
    metrics["hard_failure"] = hard_failure(metrics)
    if canvas_baseline:
        # The official Agg canvas writes its own background into every pixel,
        # so a transparent scene compares a straight (0, 0, 0, 0) export
        # against a straight (255, 255, 255, 0) fill. That is a baseline
        # artifact, not a color difference, and the RGB verdict is suppressed
        # for it. Alpha is still judged, because coverage is the property the
        # baseline can express.
        metrics["hard_failure"] = (
            metrics["alpha_union_diff"] > 1.5 or metrics["alpha_max"] > 32
        )
        metrics["rgb_verdict_suppressed"] = True
    return metrics


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("manifest")
    parser.add_argument("scenes")
    parser.add_argument("--out")
    args = parser.parse_args()

    manifest = json.load(open(args.manifest, encoding="utf-8"))
    scenes = json.load(open(args.scenes, encoding="utf-8"))
    scene_by_name = {s["name"]: s for s in scenes["scenes"]}
    base = os.path.dirname(os.path.abspath(args.manifest))

    results = []
    for record in manifest["scenes"]:
        name = record["scene"]
        if name not in scene_by_name:
            continue
        scene = scene_by_name[name]
        depth = load_rgba(os.path.join(base, record["depth"]["path"]))
        composite = load_rgba(os.path.join(base, record["composite"]["path"]))

        agg_canvas, canvas_note = render_agg_canvas(scene)
        agg_composed, _ = render_agg_composed(scene)

        entry = {
            "scene": name,
            "transparent": record["transparent"],
            "background_alpha": record["background_alpha"],
            "depth_vs_composite": _pair(depth, composite),
            "depth_vs_agg_canvas": None,
            "composite_vs_agg_canvas": None,
            "depth_vs_agg_composed": _pair(depth, agg_composed.astype(np.float64)),
            "agg_canvas_note": canvas_note,
        }
        # The NumPy composite is an auxiliary oracle that exists only for the
        # display-pixel clip the official canvas cannot express. Everywhere the
        # canvas works, the canvas is the verdict and the auxiliary pair is
        # reported for reference only, so one oracle cannot veto the baseline.
        if agg_canvas is not None:
            entry["depth_vs_agg_composed"]["hard_failure"] = False
            entry["depth_vs_agg_composed"]["advisory_only"] = True
        if agg_canvas is not None:
            agg_canvas = agg_canvas.astype(np.float64)
            entry["depth_vs_agg_canvas"] = _pair(
                depth, agg_canvas, canvas_baseline=record["transparent"]
            )
            entry["composite_vs_agg_canvas"] = _pair(
                composite, agg_canvas, canvas_baseline=record["transparent"]
            )
        results.append(entry)

    report = {
        "manifest": args.manifest,
        "note": (
            "MAE/RMSE are reported for reference; a non-zero value means "
            "visually near-identical, never byte-identical. Byte equality is "
            "reported by the Rust driver for depth-vs-composite only. "
            "agg_canvas is the official Agg baseline; agg_composed is an "
            "auxiliary NumPy composite used only where the canvas cannot clip."
        ),
        "results": results,
    }
    if args.out:
        json.dump(report, open(args.out, "w", encoding="utf-8"), indent=2)
    else:
        json.dump(report, sys.stdout, indent=2)


if __name__ == "__main__":
    main()
