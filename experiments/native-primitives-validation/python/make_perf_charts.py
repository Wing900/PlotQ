import io
import json
import os
import sys

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt
import numpy as np
from matplotlib import font_manager
from matplotlib.ticker import FuncFormatter

for candidate in ("C:/Windows/Fonts/msyh.ttc", "C:/Windows/Fonts/simhei.ttf"):
    if os.path.exists(candidate):
        font_manager.fontManager.addfont(candidate)
        CJK = font_manager.FontProperties(fname=candidate).get_name()
        break
else:
    raise SystemExit("no CJK font found")

plt.rcParams["font.family"] = "sans-serif"
plt.rcParams["font.sans-serif"] = [CJK, "DejaVu Sans"]
plt.rcParams["axes.unicode_minus"] = False

sys.stdout.reconfigure(encoding="utf-8")

BASE = "output/2026-11-18/native-primitives-validation-r02/perf/scheduled"
OUT = "output/2026-11-18/native-primitives-validation-r02/perf"

SCENE_LABEL = {
    "marker-100k": "10 万个散点",
    "marker-1k": "1 千个散点",
}
WORKLOAD_LABEL = {
    "static": "不动（同一帧反复画）",
    "view": "只移动视野",
    "color": "只换颜色",
    "positions": "只挪动点的位置",
    "size": "只改点的大小",
}

PAPER = "#fbfaf7"
INK = "#2f3336"
INK_SOFT = "#6b7378"
INK_FAINT = "#9aa1a5"
LINE = "#e8e5df"
PlotQ = "#7ba7a0"
AGG = "#d9a08f"


def load_arm(arm, dirname):
    out = {}
    path = os.path.join(BASE, dirname, f"{arm}.jsonl")
    with io.open(path, encoding="utf-8") as fh:
        for line in fh:
            if not line.strip():
                continue
            r = json.loads(line)
            key = (r["scene"], r["workload"], r["frame"])
            out[key] = r["update_to_completion_ns"] / 1e6
    return out


gx = load_arm("gx", "round0-gx")
agg = load_arm("agg", "round0-agg")

pairs = {}
for key, value in gx.items():
    if key in agg:
        pairs.setdefault((key[0], key[1]), []).append((value, agg[key]))

order = ["status", "static", "view", "color", "positions", "size"]
groups = sorted(
    pairs.items(),
    key=lambda kv: (
        kv[0][0],
        order.index(kv[0][1]) if kv[0][1] in order else 99,
    ),
)


def style_axes(ax):
    ax.set_facecolor(PAPER)
    for side in ("top", "right"):
        ax.spines[side].set_visible(False)
    for side in ("left", "bottom"):
        ax.spines[side].set_color(LINE)
        ax.spines[side].set_linewidth(1.0)
    ax.tick_params(colors=INK_FAINT, labelsize=9, length=3, width=0.8)
    ax.grid(False)


def save(fig, name):
    path = os.path.join(OUT, name)
    fig.savefig(path, dpi=200, facecolor=PAPER, bbox_inches="tight", pad_inches=0.35)
    plt.close(fig)
    print("saved", path, os.path.getsize(path))


# ---------- chart 1: distribution curves (log x) ----------
fig, axes = plt.subplots(2, 3, figsize=(13.5, 7.6), facecolor=PAPER)
axes = axes.ravel()
chosen = [
    ("marker-1k", "static"),
    ("marker-1k", "view"),
    ("marker-1k", "color"),
    ("marker-1k", "positions"),
    ("marker-100k", "static"),
    ("marker-100k", "view"),
]

for ax, (scene, workload) in zip(axes, chosen):
    style_axes(ax)
    data = pairs.get((scene, workload))
    if not data:
        ax.set_axis_off()
        continue
    gx_vals = np.array([a for a, _ in data])
    agg_vals = np.array([b for _, b in data])

    lo = max(min(gx_vals.min(), agg_vals.min()) * 0.8, 1e-2)
    hi = max(gx_vals.max(), agg_vals.max()) * 1.25
    bins = np.logspace(np.log10(lo), np.log10(hi), 36)

    ax.hist(gx_vals, bins=bins, color=PlotQ, alpha=0.85, label="我们的引擎", edgecolor="none")
    ax.hist(agg_vals, bins=bins, color=AGG, alpha=0.55, label="Matplotlib", edgecolor="none")
    ax.set_xscale("log")
    ax.axvline(np.median(gx_vals), color=PlotQ, lw=1.2, ls=(0, (4, 3)))
    ax.axvline(np.median(agg_vals), color=AGG, lw=1.2, ls=(0, (4, 3)))

    ax.set_title(
        f"{SCENE_LABEL.get(scene, scene)} · {WORKLOAD_LABEL.get(workload, workload)}",
        fontsize=10.5, color=INK, pad=10, loc="left",
    )
    ax.set_xlabel("单帧耗时（毫秒，对数刻度）", fontsize=9, color=INK_SOFT, labelpad=8)
    ax.set_ylabel("帧数", fontsize=9, color=INK_SOFT, labelpad=8)
    ax.xaxis.set_major_formatter(FuncFormatter(lambda v, _: f"{v:g}"))

fig.suptitle(
    "每帧耗时的分布：同一批帧，两台引擎各画一遍",
    fontsize=15, color=INK, x=0.012, ha="left", y=1.005, weight="normal",
)
axes[0].legend(frameon=False, fontsize=9, labelcolor=INK_SOFT, loc="upper right")
fig.tight_layout(h_pad=2.4, w_pad=2.0)
save(fig, "chart-distribution.png")

# ---------- chart 2: p50 / p95 grouped bars ----------
labels = []
gx_p50, gx_p95, agg_p50, agg_p95 = [], [], [], []
for (scene, workload), data in groups:
    gx_vals = np.array([a for a, _ in data])
    agg_vals = np.array([b for _, b in data])
    labels.append(f"{SCENE_LABEL.get(scene, scene)}\n{WORKLOAD_LABEL.get(workload, workload)}")
    gx_p50.append(np.percentile(gx_vals, 50))
    gx_p95.append(np.percentile(gx_vals, 95))
    agg_p50.append(np.percentile(agg_vals, 50))
    agg_p95.append(np.percentile(agg_vals, 95))

fig, ax = plt.subplots(figsize=(13.5, 6.2), facecolor=PAPER)
style_axes(ax)
x = np.arange(len(labels))
w = 0.19
ax.bar(x - 1.5 * w, gx_p50, w, color=PlotQ, label="我们的引擎 · 中位")
ax.bar(x - 0.5 * w, gx_p95, w, color=PlotQ, alpha=0.45, hatch="///",
       edgecolor=PAPER, linewidth=0, label="我们的引擎 · 95%")
ax.bar(x + 0.5 * w, agg_p50, w, color=AGG, label="Matplotlib · 中位")
ax.bar(x + 1.5 * w, agg_p95, w, color=AGG, alpha=0.45, hatch="///",
       edgecolor=PAPER, linewidth=0, label="Matplotlib · 95%")
ax.set_yscale("log")
ax.set_xticks(x)
ax.set_xticklabels(labels, fontsize=8.2, color=INK_SOFT)
ax.set_ylabel("单帧耗时（毫秒，对数刻度）", fontsize=9.5, color=INK_SOFT, labelpad=10)
ax.set_title(
    "典型值与尾部：中位数与 95% 分位的对比",
    fontsize=15, color=INK, loc="left", pad=16, weight="normal",
)
ax.legend(frameon=False, fontsize=9, labelcolor=INK_SOFT, ncol=4, loc="upper left",
          bbox_to_anchor=(0, 1.0))
fig.tight_layout()
save(fig, "chart-percentiles.png")

# ---------- chart 3: ratio ranking ----------
ratios = []
for (scene, workload), data in groups:
    gx_med = np.median([a for a, _ in data])
    agg_med = np.median([b for _, b in data])
    ratios.append((agg_med / gx_med, scene, workload, len(data)))
ratios.sort()

fig, ax = plt.subplots(figsize=(11, 5.6), facecolor=PAPER)
style_axes(ax)
names = [f"{SCENE_LABEL.get(s, s)} · {WORKLOAD_LABEL.get(w, w)}" for _, s, w, _ in ratios]
vals = [r for r, _, _, _ in ratios]
colors = [AGG if (s, w) == ("marker-1k", "size") else PlotQ for _, s, w, _ in ratios]
bars = ax.barh(range(len(vals)), vals, color=colors, height=0.58)
ax.set_yticks(range(len(vals)))
ax.set_yticklabels(names, fontsize=9.5, color=INK_SOFT)
ax.set_xlabel("Matplotlib 耗时 ÷ 我们的耗时（按中位数）", fontsize=9.5, color=INK_SOFT, labelpad=10)
for bar, v in zip(bars, vals):
    ax.text(v + max(vals) * 0.012, bar.get_y() + bar.get_height() / 2,
            f"{v:.1f}×", va="center", fontsize=9.5, color=INK)
ax.set_title("同一帧，两边各画一遍，差多少倍",
             fontsize=15, color=INK, loc="left", pad=16, weight="normal")
ax.text(0.0, -0.16,
        "橙色那条改的是点的大小：Matplotlib 每次会重建整条标记路径，所以它的差距来自接口行为，不能当成纯渲染速度。",
        transform=ax.transAxes, fontsize=8.6, color=INK_FAINT)
ax.set_xlim(0, max(vals) * 1.14)
fig.tight_layout()
save(fig, "chart-ratio.png")

# ---------- chart 4: per-frame scatter, gx vs agg ----------
fig, axes = plt.subplots(1, 2, figsize=(13.0, 6.6), facecolor=PAPER)
for ax, scene in zip(axes, ("marker-1k", "marker-100k")):
    style_axes(ax)
    xs, ys = [], []
    for (s, workload), data in groups:
        if s != scene or workload == "size":
            continue
        xs.extend([a for a, _ in data])
        ys.extend([b for _, b in data])
    if not xs:
        ax.set_axis_off()
        continue
    ax.scatter(xs, ys, s=9, color=PlotQ, alpha=0.30, edgecolors="none")
    lo = min(min(xs), min(ys)) * 0.8
    hi = max(max(xs), max(ys)) * 1.25
    ax.plot([lo, hi], [lo, hi], color=INK_FAINT, lw=1.0, ls=(0, (4, 4)))
    ax.set_xscale("log")
    ax.set_yscale("log")
    ax.set_xlim(lo, hi)
    ax.set_ylim(lo, hi)
    ax.set_xlabel("我们的引擎 · 单帧耗时（毫秒）", fontsize=10, color=INK_SOFT, labelpad=10)
    ax.set_ylabel("Matplotlib · 单帧耗时（毫秒）", fontsize=10, color=INK_SOFT, labelpad=10)
    ax.set_title(f"{SCENE_LABEL.get(scene, scene)}  共 {len(xs)} 对帧",
                 fontsize=11.5, color=INK, loc="left", pad=12, weight="normal")
    ax.text(0.97, 0.04, "斜线 = 两边一样快\n点都在斜线上方：每一帧 Matplotlib 都更慢",
            transform=ax.transAxes, fontsize=8.6, color=INK_FAINT,
            ha="right", va="bottom")

fig.suptitle("逐帧对照：每个点是一帧，两台引擎画的同一份输入",
             fontsize=15, color=INK, x=0.012, ha="left", y=1.005, weight="normal")
fig.tight_layout(w_pad=3.0)
save(fig, "chart-scatter.png")

print("groups:", [(f"{s}/{w}", len(d)) for (s, w), d in groups])
