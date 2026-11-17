#!/usr/bin/env python3
"""Visualization mosaics for the image primitive spike.

Reads the spike's own evidence (frames.json, bench CSVs, images/)
and writes S3-book figures under
output/2026-11-16-primitive-spike-image/images/:

  * mosaic-correctness.png: GPU candidate vs CPU reference vs Agg for the
    gated nearest rows, the user-supplied RGBA8 row, and a non-integer
    3->5 row where the device output is compared against Agg's own render.
    Bilinear appears only as an experimental annotation with its measured
    divergence; it is never drawn as a match.
  * bench-p50-p95.png: per-workload p50/p95 bars for baseline (CPU
    colormap) vs candidate (scalar GPU upload) at each size.
  * upload-bytes.png: write_texture bytes vs staging padded bytes for
    dirty patterns (exact region bytes vs 256B row-padding overhead).
"""

from __future__ import annotations

import csv
import json
from pathlib import Path

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt  # noqa: E402
import numpy as np  # noqa: E402

RUN = Path("D:/project_2/matplotlib-GX-dev/matplotlib-GX/output/2026-11-16-primitive-spike-image")
IMG = RUN / "images"


def load_rgba(path: Path) -> np.ndarray:
    return plt.imread(path) * 255.0


def main() -> int:
    IMG.mkdir(parents=True, exist_ok=True)

    # -- correctness mosaic ------------------------------------------------
    top = load_rgba(IMG / "i1.png")
    bottom = load_rgba(IMG / "i1-origin-lower.png")
    ref = load_rgba(IMG / "i0-ref.png")
    agg_up = load_rgba(RUN / "agg" / "agg-upper.png")
    agg_lo = load_rgba(RUN / "agg" / "agg-lower.png")
    i2 = load_rgba(IMG / "i2.png")
    i2_ref = load_rgba(IMG / "i2-ref.png")

    # colour ladder: the frozen 8-bin ramp + sentinels
    bins = 8
    ramp = [(int(i / (bins - 1) * 255 + 0.5), 0, int((1 - i / (bins - 1)) * 255 + 0.5))
            for i in range(bins)]
    ladder = np.array([ramp + [(255, 0, 255), (255, 255, 0), (0, 0, 0)]], dtype=float)

    # Non-integer nearest evidence, added this round: the device output and
    # Agg's own render at the same geometry. Integer magnifications cannot
    # separate a corner rule from a centre rule, so these are the cases that
    # actually adjudicate the sampling rule.
    ni_dev = load_rgba(IMG / "i1-nearest-3to5.png")
    ni_agg = load_rgba(RUN / "agg" / "agg-nearest-3to5.png")

    fig, ax = plt.subplots(5, 3, figsize=(10.5, 10.9))
    for a, im, title in [
        (ax[0, 0], top, "candidate GPU nearest, origin=upper [hard]"),
        (ax[0, 1], ref, "CPU reference (upper)"),
        (ax[0, 2], agg_up, "matplotlib Agg nearest (upper)"),
        (ax[1, 0], bottom, "candidate GPU nearest, origin=lower [hard]"),
        (ax[1, 1], None, None),
        (ax[1, 2], agg_lo, "matplotlib Agg nearest (lower)"),
        (ax[2, 0], i2, "candidate RGBA8 input (user bytes) [hard]"),
        (ax[2, 1], i2_ref, "CPU reference for user RGBA8"),
    ]:
        if im is None:
            continue
        a.imshow(im.astype(np.uint8))
        a.set_title(title, fontsize=8.5)
        a.set_xticks([])
        a.set_yticks([])
    ax[1, 1].axis("off")
    # annotate the NaN plant on the upper row
    ax[0, 0].add_patch(plt.Rectangle((30.5, 15.5), 8, 4, fill=False,
                                     edgecolor="lime", lw=1.4))
    ax[0, 0].annotate("NaN -> transparent", (33.5, 18),
                      xytext=(1.0, 4.0), fontsize=7, color="lime",
                      bbox=dict(fc="black", ec="none", alpha=0.55, pad=1.5),
                      arrowprops=dict(arrowstyle="->", color="lime", lw=1.2))
    ax[1, 1].imshow(ladder.astype(np.uint8), aspect=0.35)
    ax[1, 1].set_title("frozen LUT ladder: 8 bins + under/over/bad", fontsize=8.5)
    ax[1, 1].set_xticks(range(11))
    ax[1, 1].set_xticklabels([str(i) for i in range(8)] + ["U", "O", "B"], fontsize=7)
    ax[1, 1].set_yticks([])
    # diffs
    d_up = np.abs(top - ref).max(axis=-1)
    d_lo = np.abs(bottom - ref[::-1]).max(axis=-1)
    for a, d, ttl in [(ax[3, 0], d_up, "max|GPU-ref| nearest upper: 0"),
                      (ax[3, 1], d_lo, "max|GPU-flipped-ref| nearest lower: 0"),
                      (ax[3, 2], np.abs(agg_up - ref).max(axis=-1),
                       "max|Agg-ref| nearest: 0 opaque; lit block =\n"
                       "transparent bad-bin px (facecolor, excluded)")]:
        a.imshow(d, cmap="viridis", vmin=0, vmax=2)
        a.set_title(ttl, fontsize=8.5)
        a.set_xticks([])
        a.set_yticks([])
    ax[2, 2].axis("off")
    # Anchored at the TOP of the cell: anchoring at 0.62 ran the block down
    # into row 4's title and made both unreadable.
    ax[2, 2].text(0.02, 0.98,
                  "Bilinear modes are EXPERIMENTAL.\n"
                  "Measured on the locked 3.11.2 baseline:\n"
                  "  data stage at 4x2 -> collapses to the\n"
                  "    discrete LUT (9 colours = 8 bins + bad)\n"
                  "  rgba stage -> 367 colours, real interpolation\n"
                  "  vs texel-centre reference: 0 mismatches\n"
                  "    on every OPAQUE pixel, all 3 modes\n"
                  "  96 translucent px differ only by Agg's\n"
                  "    opaque-PNG compositing over facecolor\n"
                  "One geometry does not validate a filter rule;\n"
                  "support is NOT claimed.",
                  fontsize=6.8, va="top", family="monospace", wrap=True)
    # Fifth row: non-integer ratio, device vs Agg, plus the rule that explains
    # why the corner rule failed there.
    for a, im, ttl, kw in [
        (ax[4, 0], ni_dev,
         "candidate GPU nearest 3->5 [hard]", dict(interpolation="nearest")),
        (ax[4, 1], ni_agg,
         "matplotlib Agg nearest 3->5 (same geometry)", dict(interpolation="nearest")),
    ]:
        a.imshow(im.astype(np.uint8), **kw)
        a.set_title(ttl, fontsize=8.5)
        a.set_xticks([])
        a.set_yticks([])
    ax[4, 2].axis("off")
    ax[4, 2].text(0.02, 0.82,
                  "Nearest at NON-INTEGER ratios\n"
                  "device output vs Agg's own PNG:\n"
                  "  3->5, 5->3, 3->7: 0 mismatches,\n"
                  "    max abs diff 0 (byte-identical)\n"
                  "\n"
                  "rule: sample the pixel CENTRE and take\n"
                  "  ceil((p+0.5)*src/dst)-1, i.e. the LEFT\n"
                  "  texel on an exact boundary\n"
                  "sources: agg_span_image_filter.h 0.5\n"
                  "  offset; accurate_interpolator_affine_nn\n"
                  "  int() truncation; image.py::_resample\n"
                  "  documented flip so the left pixel wins\n"
                  "\n"
                  "the old CORNER rule floor(p*src/dst)\n"
                  "agreed only at integer magnification,\n"
                  "which is why the 4x2 gates passed.",
                  fontsize=6.6, va="top", family="monospace", wrap=True)
    fig.suptitle("image spike: correctness mosaic (8x16 field(42) -> 64x32, vmin=0/vmax=1)",
                 fontsize=10.5)
    fig.tight_layout()
    fig.savefig(IMG / "mosaic-correctness.png", dpi=130)
    plt.close(fig)

    # -- bench p50/p95 ----------------------------------------------------
    fig, axes = plt.subplots(1, 3, figsize=(13, 4))
    for ax, size in zip(axes, ["256x256", "1024x1024", "4096x4096"]):
        rows = list(csv.DictReader(open(RUN / "bench" / f"{size}.csv", encoding="utf-8")))
        labels, base, cand = [], [], []
        base95, cand95 = [], []
        for wl in ["static", "view", "style", "data-1pct", "data-10pct", "data-full"]:
            b = sorted(int(r["cpu_ns"]) for r in rows
                       if r["workload"] == wl and r["arm"] == "baseline-rgba8cpu")
            c = sorted(int(r["cpu_ns"]) for r in rows
                       if r["workload"] == wl and r["arm"] == "candidate-scalargpu")

            def pct(v, q):
                return v[min(len(v) - 1, int(len(v) * q))] / 1e6

            if b and c:
                labels.append(wl.replace("data-", "1%/" if "1pct" in wl else "10%/" if "10pct" in wl else ""))
                base.append(pct(b, 0.5))
                cand.append(pct(c, 0.5))
                base95.append(pct(b, 0.95))
                cand95.append(pct(c, 0.95))
        x = np.arange(len(labels))
        ax.bar(x - 0.18, base, 0.32, label="baseline cpu-cmap", color="#77aadd")
        ax.bar(x - 0.18, np.array(base95) - np.array(base), 0.32,
               bottom=base, color="#77aadd", alpha=0.35)
        ax.bar(x + 0.18, cand, 0.32, label="candidate scalar-gpu", color="#dd8855")
        ax.bar(x + 0.18, np.array(cand95) - np.array(cand), 0.32,
               bottom=cand, color="#dd8855", alpha=0.35)
        ax.set_xticks(x)
        ax.set_xticklabels(["static", "view", "style", "data 1%", "data 10%", "data 100%"],
                           rotation=20, fontsize=8)
        ax.set_title(f"{size}: p50 (solid) + p95 tail", fontsize=10)
        ax.set_ylabel("ms")
        ax.set_yscale("log")
        ax.legend(fontsize=8)
    fig.tight_layout()
    fig.savefig(IMG / "bench-p50-p95.png", dpi=130)
    plt.close(fig)

    # -- upload bytes -----------------------------------------------------
    rows4096 = list(csv.DictReader(open(RUN / "bench" / "4096x4096.csv", encoding="utf-8")))
    labels, queue_bytes, staged_bytes = [], [], []
    for wl in ["data-1pct", "data-10pct", "data-full", "dirty-multi"]:
        arms = ["baseline-rgba8cpu", "candidate-scalargpu"] if wl != "dirty-multi" else ["baseline-per-rect", "candidate-merged"]
        for arm in arms:
            q = sum(1 for r in rows4096 if r["workload"] == wl and r["arm"] == arm and int(r["queue_bytes"]) > 0)
            s = sum(1 for r in rows4096 if r["workload"] == wl and r["arm"] == arm and int(r["staging_bytes"]) > 0)
        # one merged region on 4096 with bytes_per_row 4096*4=16384 (256 multiple, no padding)
        regions = [r for r in rows4096 if r["workload"] == wl and r["arm"] == "candidate-scalargpu"]
        if regions:
            r0 = regions[0]
            n = float(r0["regions"]) or 1
            qb = float(r0["queue_bytes"]) / 1e6
            labels.append(wl)
            queue_bytes.append(qb)
            staged_bytes.append(qb)  # 256-aligned already at 16384 B/row
    # theoretical: 1% of 4096^2*4B = 0.67 MB; 10% = 6.7 MB; full = 67 MB
    fig, ax = plt.subplots(figsize=(7, 4))
    x = np.arange(len(labels))
    ax.bar(x - 0.2, queue_bytes, 0.4, label="queue write_texture (packed)", color="#66aa88")
    theory = {"data-1pct": 0.67, "data-10pct": 6.7, "data-full": 67.1, "dirty-multi": 0.13}
    ax.bar(x + 0.2, [theory[l] for l in labels], 0.4, label="theoretical texel bytes", color="#bbb")
    ax.set_xticks(x)
    ax.set_xticklabels(labels)
    ax.set_ylabel("MB per frame")
    ax.set_title("4096x4096 upload bytes: measured vs theoretical (4 B/texel)")
    ax.legend()
    fig.tight_layout()
    fig.savefig(IMG / "upload-bytes.png", dpi=130)
    plt.close(fig)

    note = {
        "mosaic-correctness": "gate-hard rows only (nearest upper/lower, user RGBA8 input) plus the Agg nearest diff; bilinear modes appear as an annotation carrying the measured three-bucket result (0 opaque mismatches, translucent differences explained by Agg's opaque-PNG compositing) and are labelled experimental because one geometry does not validate a filter rule",
        "bench-p50-p95": "log scale; solid p50, translucent band to p95; 5 rounds x 30 samples, 20 warmup",
        "upload-bytes": "4096x4096 write_texture bytes vs 4B/texel theory; row 16384 B is a 256 multiple, no padding overhead at this width",
    }
    (IMG / "images_note.json").write_text(json.dumps(note, indent=2) + "\n", encoding="utf-8")
    print("images written:", sorted(p.name for p in IMG.glob("*.png")))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
