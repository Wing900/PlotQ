"""Standard pyplot2x2 shared-axis update; detached GPU readback only.

Run from repo root with the extracted render wheel on PYTHONPATH:
    python examples/c07_multiaxes.py --output output/my-multiaxes
"""
import argparse
import json
from pathlib import Path
import sys

import matplotlib
matplotlib.use("module://matplotlib_gx.frontend.backend", force=True)
from matplotlib import pyplot as plt
import numpy as np
from PIL import Image


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=False)
    fig, axs = plt.subplots(2, 2, sharex="col", sharey="row", figsize=(9, 6), dpi=120)
    fig.subplots_adjust(left=0.09, right=0.96, bottom=0.11, top=0.89, hspace=0.28, wspace=0.24)
    fig.suptitle("GX shared columns / shared rows")
    x = np.linspace(0, 2*np.pi, 400)
    lines = []
    for i, (ax, color) in enumerate(zip(axs.flat, ("#e54b4b", "#2877cc", "#15976c", "#ae48b9"))):
        line, = ax.plot(x, np.sin(x+i*0.4), color=color, linewidth=2.5)
        lines.append(line)
        ax.set_title(f"Panel {i+1}")
        ax.grid(True, color="#dddddd", linewidth=0.6)
    for ax in axs[-1]:
        ax.set_xlabel("phase")
    for ax in axs[:, 0]:
        ax.set_ylabel("amplitude")
    fig.canvas.draw()
    first = fig.canvas.buffer_rgba()
    Image.fromarray(first).save(args.output/"first.png")
    before = fig.canvas._gx_session.stats()["accepted_data_bytes"]
    lines[0].set_ydata(0.65*np.cos(x))
    # Standard public setters propagate only along the indicated shared groups.
    axs[0, 0].set_xlim(2*np.pi, 0)
    axs[1, 1].set_ylim(-1.4, 1.4)
    lines[3].set_color("#ed9b19")
    fig.canvas.draw()
    updated = fig.canvas.buffer_rgba()
    Image.fromarray(updated).save(args.output/"updated.png")
    assert not np.array_equal(first, updated)
    assert axs[0, 0].get_xlim() == axs[1, 0].get_xlim()
    assert axs[0, 1].get_xlim() != axs[0, 0].get_xlim()
    assert axs[1, 0].get_ylim() == axs[1, 1].get_ylim()
    assert fig.canvas._gx_session.stats()["accepted_data_bytes"]-before == 400*16
    assert "matplotlib.backends.backend_agg" not in sys.modules
    metadata = dict(stats=fig.canvas._gx_renderer.stats(), receipt=fig.canvas._gx_receipt,
                    changed_channel_bytes=int(np.count_nonzero(first != updated)),
                    xlimits=[list(ax.get_xlim()) for ax in axs.flat],
                    ylimits=[list(ax.get_ylim()) for ax in axs.flat])
    plt.close(fig)
    metadata["closed"] = fig.canvas._gx_renderer.stats()["closed"]
    (args.output/"evidence.json").write_text(json.dumps(metadata, indent=2, allow_nan=False)+"\n", encoding="utf-8")
    print(json.dumps(metadata, indent=2))


if __name__ == "__main__":
    main()
