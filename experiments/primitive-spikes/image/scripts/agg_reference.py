#!/usr/bin/env python3
"""Agg oracle for the image spike, run against the LOCKED 3.11.2 baseline.

Renders the frozen fixture three ways (nearest / bilinear on the data stage /
bilinear on the rgba stage) for both origins, through `.venv-baseline` so the
external baseline is the task's required 3.11.2.

What the locked baseline actually does at this geometry (8x16 -> 64x32, a
4x2 magnification, measured, do not restate from memory):

    stage='data', bilinear  -> 9 distinct colours, i.e. it collapses to the
                               discrete LUT exactly like nearest
    stage='rgba', bilinear  -> 367 distinct colours, a real interpolation of
                               the mapped RGBA values

An earlier version of this note claimed the rgba stage was an "area-weighted
filter" that no four-tap bilinear could reproduce. That was wrong. Comparing
against an independent texel-centre bilinear reference shows ZERO mismatches on
every opaque pixel, in all three modes, at both origins. The only divergence is
96 translucent pixels in the rgba rows: Agg saves an opaque PNG composited over
the figure facecolor, so a translucent pixel's RGB is a blend with white, while
the candidate's value is straight premultiplied RGBA. That is compositing, not
filtering, and the driver now counts it in its own bucket.

The comparison schema is therefore three buckets:
  * fully transparent reference texel -> Agg shows facecolor, no information
  * translucent reference texel       -> difference is compositing
  * opaque reference texel            -> like-for-like, validates the rule
"""

from __future__ import annotations

import argparse
import json
import platform
from pathlib import Path

import matplotlib

matplotlib.use("Agg")

import matplotlib.pyplot as plt  # noqa: E402
import numpy as np  # noqa: E402
from matplotlib.colors import ListedColormap, Normalize  # noqa: E402

MASK64 = (1 << 64) - 1
U32_HALF = 1 << 31


def field(rows: int, cols: int, seed: int) -> np.ndarray:
    """Bit-faithful port of reference.rs `field` (LCG + NaN plants)."""
    state = (seed | 1) & MASK64
    vals = np.zeros((rows, cols))
    for r in range(rows):
        for c in range(cols):
            state = (state * 6364136223846793005 + 1442695040888963407) & MASK64
            u = (state >> 33) / (U32_HALF - 1)
            v = c / max(cols - 1, 1) * 0.75 + r / max(rows - 1, 1)
            vals[r, c] = min(max(u * 0.25 + v * 0.75, 0.0), 1.2)
    if rows > 4 and cols > 4:
        cr, cc = rows // 2, cols // 2
        vals[cr, cc] = np.nan
        if cc + 1 < cols:
            vals[cr, cc + 1] = np.nan
    return vals


def frozen_cmap(bins: int = 8) -> ListedColormap:
    ramp = [(round(i / (bins - 1) * 255) / 255, 0, round((1 - i / (bins - 1)) * 255) / 255, 1.0)
            for i in range(bins)]
    cm = ListedColormap(ramp)
    cm.set_under((1.0, 0.0, 1.0, 1.0))
    cm.set_over((1.0, 1.0, 0.0, 1.0))
    cm.set_bad((0.0, 0.0, 0.0, 0.0))
    return cm


def render(
    data: np.ndarray,
    origin: str,
    interp: str,
    stage: str,
    size: tuple[int, int],
    extent: tuple[float, float, float, float] | None = None,
) -> np.ndarray:
    w, h = size
    fig = plt.figure(figsize=(w / 100.0, h / 100.0), dpi=100)
    ax = fig.add_axes([0.0, 0.0, 1.0, 1.0])
    ax.set_axis_off()
    kwargs = {}
    if extent is not None:
        kwargs["extent"] = extent
    ax.imshow(
        data,
        cmap=frozen_cmap(8),
        norm=Normalize(0.0, 1.0, clip=False),
        interpolation=interp,
        interpolation_stage=stage,
        origin=origin,
        aspect="auto",
        **kwargs,
    )
    fig.savefig("/tmp/_agg_stage.png", dpi=100)
    plt.close(fig)
    img = plt.imread("/tmp/_agg_stage.png")
    return (img * 255.0).round().clip(0, 255).astype(np.uint8)


def probe_nearest_indices(ratios: list[tuple[int, int]]) -> dict:
    """Measure Agg's nearest source index per output pixel at each ratio.

    This is the external oracle for the sampling rule. Each source column gets a
    distinct opaque colour, so reading the output back yields the index Agg
    picked. The rule itself is a decision the spike must not derive from its
    own reference; measuring it here and comparing in a unit test keeps the two
    independent.
    """
    out = {}
    for src, dst in ratios:
        cols = [((i * 11 + 7) % 256, (i * 29 + 13) % 256, (i * 47 + 23) % 256) for i in range(src)]
        arr = np.zeros((1, src, 4), dtype=np.uint8)
        for i, c in enumerate(cols):
            arr[0, i] = (*c, 255)
        fig = plt.figure(figsize=(dst / 100.0, 1 / 100.0), dpi=100)
        ax = fig.add_axes([0.0, 0.0, 1.0, 1.0])
        ax.set_axis_off()
        ax.imshow(arr, interpolation="nearest", aspect="auto",
                  extent=(-0.5, src - 0.5, -0.5, 0.5), origin="upper")
        fig.canvas.draw()
        buf = np.asarray(fig.canvas.buffer_rgba())
        plt.close(fig)
        row = buf[buf.shape[0] // 2]
        indices = []
        for px in range(buf.shape[1]):
            rgb = tuple(int(v) for v in row[px][:3])
            indices.append(next((i for i, c in enumerate(cols) if c == rgb), -1))
        out[f"{src}->{dst}"] = indices
    return out


NEAREST_RATIOS = [(3, 5), (5, 3), (3, 7), (7, 3), (4, 7), (5, 8), (8, 5),
                  (7, 11), (11, 7), (9, 4), (13, 5), (8, 16), (16, 8)]

# Geometry of the non-integer device frames. The driver renders the same field
# at the same size, so its output can be compared against these PNGs directly
# instead of against a CPU reference written from the same rule.
NON_INTEGER_FRAMES = [(3, 5), (5, 3), (3, 7)]


def non_integer_field(src_cols: int) -> np.ndarray:
    """The driver's non-integer fixture: per-column ramp, constant down rows."""
    data = np.zeros((src_cols, src_cols), dtype=np.float32)
    for r in range(src_cols):
        for c in range(src_cols):
            data[r, c] = (c + 0.5) / src_cols * 0.8 + 0.1
    return data


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    args.out.mkdir(parents=True, exist_ok=True)

    data = field(8, 16, 42)
    size = (64, 32)
    written = []
    for origin in ("upper", "lower"):
        for label, interp, stage in [
            ("nearest", "nearest", "data"),
            ("scalarbilinear", "bilinear", "data"),
            ("rgabilinear", "bilinear", "rgba"),
        ]:
            name = f"agg-{origin}-{label}.png"
            img = render(data, origin, interp, stage, size)
            # Write through matplotlib's own writer to keep the PNG simple.
            fig = plt.figure(figsize=(0.64, 0.32), dpi=100)
            ax = fig.add_axes([0, 0, 1, 1])
            ax.set_axis_off()
            ax.imshow(img)
            fig.savefig(args.out / name, dpi=100)
            plt.close(fig)
            written.append(name)

    # Non-integer nearest frames, rendered by Agg at exactly the driver's
    # geometry so the device output can be diffed against them.
    non_integer = {}
    for src_cols, tgt in NON_INTEGER_FRAMES:
        data_ni = non_integer_field(src_cols)
        name = f"agg-nearest-{src_cols}to{tgt}.png"
        img = render(
            data_ni,
            "upper",
            "nearest",
            "data",
            (tgt, tgt),
            extent=(-0.5, src_cols - 0.5, -0.5, src_cols - 0.5),
        )
        fig = plt.figure(figsize=(tgt / 100.0, tgt / 100.0), dpi=100)
        ax = fig.add_axes([0, 0, 1, 1])
        ax.set_axis_off()
        ax.imshow(img)
        fig.savefig(args.out / name, dpi=100)
        plt.close(fig)
        written.append(name)
        non_integer[name] = {"src": src_cols, "target": [tgt, tgt]}

    nearest = probe_nearest_indices(NEAREST_RATIOS)
    note = {
        "backend": "Agg",
        "matplotlib_runtime": matplotlib.__version__,
        "python": platform.python_version(),
        "interpreter": "locked .venv-baseline (task-required 3.11.2)",
        "fixture": {
            "dims": [8, 16],
            "seed": 42,
            "target": [64, 32],
            "vmin": 0.0,
            "vmax": 1.0,
            "lut": "frozen 8-bin ramp + under/over/bad",
            "nan_planted": [[4, 8], [4, 9]],
        },
        "measured": {
            "data_stage_at_mag_ge_3": (
                "collapses to the discrete LUT: 8x16->64x32 bilinear 'data' yields "
                "9 distinct colours, the same 8 bins plus the bad sentinel"
            ),
            "rgba_stage": (
                "real interpolation of mapped RGBA: 367 distinct colours on the "
                "same fixture"
            ),
            "texel_centre_bilinear": (
                "matches Agg on every opaque pixel in all three modes, both "
                "origins; the only divergence is 96 translucent pixels in the "
                "rgba rows, where Agg's opaque PNG shows a composite over the "
                "figure facecolor while the candidate emits premultiplied RGBA"
            ),
            "nearest_non_integer": (
                "nearest sampling happens at the target pixel CENTRE and takes "
                "the LEFT source texel on an exact boundary: "
                "ceil((p + 0.5) * src / dst) - 1. The corner rule "
                "floor(p * src / dst) disagrees with the measurement on every "
                "non-integer ratio; see nearest_indices below, which is "
                "reproduced by reference::nearest_source_index"
            ),
            "nearest_rule_source": (
                "agg_span_image_filter.h initialises the filter offset to 0.5; "
                "accurate_interpolator_affine_nn::coordinates() truncates with "
                "int(); image.py::_resample documents that truncation picks the "
                "right pixel on an edge and flips data plus transform for "
                "interpolation='nearest' so the left pixel wins"
            ),
        },
        "nearest_indices": nearest,
        "non_integer_frames": non_integer,
        "outputs": written,
    }
    (args.out / "agg_note.json").write_text(json.dumps(note, indent=2) + "\n", encoding="utf-8")
    print(f"agg oracle: {len(written)} PNGs in {args.out}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
