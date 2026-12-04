"""Visual comparison using PlotQ's final plot rect and shared fixed input."""
import json
import sys
import time
from pathlib import Path

import matplotlib
matplotlib.use("Agg")
from matplotlib.figure import Figure
from matplotlib.backends.backend_agg import FigureCanvasAgg
from matplotlib.font_manager import FontProperties
from matplotlib.ticker import MaxNLocator, ScalarFormatter
import numpy as np
from PIL import Image, ImageDraw

root = Path(__file__).resolve().parents[2]
folder = Path(sys.argv[1])
scene = json.loads((folder / "gx.json").read_text(encoding="utf-8"))
if matplotlib.__version__ != "3.11.2":
    raise RuntimeError(f"Expected Matplotlib 3.11.2, got {matplotlib.__version__}")
font = FontProperties(fname=str(root / "tests/fixtures/gx-t1-text/DejaVuSans.ttf"), size=10)
fig = Figure(figsize=(8, 6), dpi=100, facecolor="white")
canvas = FigureCanvasAgg(fig)
l, b, w, h = scene["plot_rect"]
ax = fig.add_axes([l/800, b/600, w/800, h/600])
base = scene["base_x"]
t = np.linspace(0, 1, 1024)
ax.plot(base + t * 10, 0.8 * np.sin(t * 10), color=(0.1, 0.3, 0.8), linewidth=1, solid_capstyle="butt", solid_joinstyle="miter")
ax.set_xlim(base, base + 10)
ax.set_ylim(-1, 1)
for axis in [ax.xaxis, ax.yaxis]:
    axis.set_major_locator(MaxNLocator(nbins=5))
    formatter = ScalarFormatter(useOffset=True)
    formatter.set_powerlimits((-5, 6))
    axis.set_major_formatter(formatter)
ax.tick_params(direction="out", length=3.5, width=1, pad=3.5, colors="black")
for spine in ax.spines.values():
    spine.set_color((0.1, 0.3, 0.8))
    spine.set_linewidth(1)
for tick in ax.get_xticklabels() + ax.get_yticklabels():
    tick.set_fontproperties(font)
ax.set_xlabel("Time", fontproperties=font)
ax.set_ylabel("Amplitude", fontproperties=font)
ax.set_title("PlotQ product chart", fontproperties=font)
canvas.draw()
if "--bench" in sys.argv:
    samples = []
    for i in range(120):
        start = time.perf_counter_ns()
        canvas.draw()
        elapsed = time.perf_counter_ns() - start
        if i >= 20:
            samples.append(elapsed)
    (folder / "agg.bench.json").write_text(json.dumps(samples))
canvas.print_png(str(folder / "agg.png"))
gx = Image.open(folder / "gx.png").convert("RGB")
agg = Image.open(folder / "agg.png").convert("RGB")
panel = Image.new("RGB", (1600, 640), "#e8e8e8")
panel.paste(gx, (0, 40))
panel.paste(agg, (800, 40))
draw = ImageDraw.Draw(panel)
draw.text((20, 12), "PlotQ / wgpu / MSAA4", fill="black")
draw.text((820, 12), "Matplotlib 3.11.2 / Agg", fill="black")
panel.save(folder / "comparison.png")
(folder / "comparison-notes.json").write_text(json.dumps({
    "reference": matplotlib.__version__, "plot_rect": scene["plot_rect"],
    "scope": "Shared font, data, DPI, canvas and PlotQ final plot rect; each engine computes its own label placement. Visual preview, no acceptance verdict.",
}, indent=2))
print(folder / "comparison.png")
