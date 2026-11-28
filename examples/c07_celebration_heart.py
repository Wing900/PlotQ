"""Celebrate the first GX closure with GPU-rendered heart curves."""
from pathlib import Path
import matplotlib
matplotlib.use("module://matplotlib_gx.frontend.backend")
from matplotlib import pyplot as plt
import numpy as np
from PIL import Image


def main():
    output = Path("output/c07-closure/celebration-heart")
    output.mkdir(parents=True, exist_ok=True)
    t = np.linspace(0, 2 * np.pi, 1600)
    x = 16 * np.sin(t) ** 3
    y = 13 * np.cos(t) - 5 * np.cos(2*t) - 2 * np.cos(3*t) - np.cos(4*t)
    fig, ax = plt.subplots(figsize=(8, 7), dpi=120)
    fig.patch.set_facecolor("#101629")
    ax.set_facecolor("#101629")
    for scale, color in [(1.0, "#ff527e"), (.84, "#ff995e"), (.68, "#ffd76a"),
                         (.52, "#74e6c4"), (.36, "#78bbff")]:
        ax.plot(x * scale, y * scale, color=color, linewidth=3)
    ax.set_xlim(-20, 20)
    ax.set_ylim(-21, 18)
    ax.set_axis_off()
    ax.set_title("GX!", color="#ffffff", fontsize=26, pad=16)
    ax.text(0, -19.4, "GPU",
            color="#b9c9eb", ha="center", fontsize=11)
    try:
        fig.canvas.draw()
        pixels = fig.canvas.buffer_rgba()
        Image.fromarray(pixels).save(output / "heart.png")
        print("Saved:", (output / "heart.png").resolve())
        print("Pixels:", pixels.shape)
        print("Native:", fig.canvas._gx_renderer.stats())
    finally:
        plt.close(fig)


if __name__ == "__main__":
    main()
