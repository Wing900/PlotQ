"""Pixel guards for the font-height optimization, outside timed samples."""
import json
from unittest.mock import patch

import numpy as np
from matplotlib.figure import Figure
from matplotlib_gx.frontend.backend import FigureCanvasGX
from matplotlib_gx.frontend.metrics import MetricsRenderer


def main():
    figure = Figure(figsize=(6, 4), dpi=100)
    canvas = FigureCanvasGX(figure)
    checks = 0
    try:
        ax = figure.add_subplot()
        ax.plot([0, 1], [0, 1])
        ax.set(xlabel='horizontal', ylabel='vertical', title='Font heights')
        text = ax.text(.5, .5, 'First line\nSecond line', ha='center', va='center')
        # Reuse the same Text/FontProperties and renderer; exercise mutation.
        for dpi in (100, 150, 72):
            figure.set_dpi(dpi)
            for size in (8, 17, 32):
                text.set_fontsize(size)
                for spacing in ('normal', 1., 1.8):
                    text.set_linespacing(spacing)
                    for angle in (0, 90, 180, 270):
                        text.set_rotation(angle)
                        canvas.draw()
                        actual = canvas.buffer_rgba().copy()
                        # Return None to execute Text._get_layout's official
                        # SFNT lookup, including its missing-table fallback.
                        with patch.object(MetricsRenderer, '_get_font_height_metrics',
                                          lambda self, prop: (None, None, None)):
                            canvas.draw()
                            expected = canvas.buffer_rgba()
                        assert np.array_equal(actual, expected), (dpi, size, spacing, angle)
                        checks += 1
        print(json.dumps(dict(font_height_pixels='identical', checks=checks)), flush=True)
    finally:
        canvas.close()


if __name__ == '__main__':
    main()
