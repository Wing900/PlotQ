"""P1 probe: official Line2D data/update boundary facts.

Runs against the locked official Matplotlib 3.11.2 / Agg environment. It only
observes public behavior and object identity; it does not modify Matplotlib and
does not implement a PlotQ binding.
"""

from __future__ import annotations

import hashlib
import json
import sys
from pathlib import Path

import matplotlib

matplotlib.use("Agg")
import numpy as np
from matplotlib.backends.backend_agg import FigureCanvasAgg
from matplotlib.figure import Figure
from matplotlib.lines import Line2D


def png_hash(figure: Figure) -> str:
    stream = Path("/tmp/gx-p1-probe.png")
    figure.savefig(stream, format="png", dpi=figure.dpi, facecolor="white")
    data = stream.read_bytes()
    stream.unlink()
    return hashlib.sha256(data).hexdigest()


def main(output: Path) -> None:
    if matplotlib.__version__ != "3.11.2":
        raise RuntimeError(matplotlib.__version__)
    output.mkdir(parents=True, exist_ok=False)
    facts: dict[str, object] = {
        "matplotlib_version": matplotlib.__version__,
        "python": sys.version,
        "executable": sys.executable,
        "matplotlib_file": matplotlib.__file__,
        "backend": matplotlib.get_backend(),
        "numpy_version": np.__version__,
    }

    x = np.array([1.0, 2.0, 3.0])
    y = np.array([1.0, 3.0, 2.0])
    line = Line2D([], [])
    line.set_data(x, y)
    stored_x = line.get_xdata(orig=True)
    facts["copy_copy_ndarray_shares_memory"] = bool(np.shares_memory(x, stored_x))
    facts["stored_x_is_input_object"] = stored_x is x
    facts["get_xdata_orig_repeat_same_object"] = line.get_xdata(orig=True) is stored_x

    x[0] = 99.0
    facts["mutating_input_after_set_data_changes_stored_orig"] = bool(
        line.get_xdata(orig=True)[0] == 99.0
    )
    facts["orig_and_input_share_memory_after_mutation"] = bool(
        np.shares_memory(x, line.get_xdata(orig=True))
    )

    stored_x[1] = 77.0
    facts["mutating_getter_result_changes_line"] = bool(line.get_xdata(orig=True)[1] == 77.0)

    processed = line.get_xdata(orig=False)
    facts["processed_shares_memory_with_orig"] = bool(
        np.shares_memory(processed, line.get_xdata(orig=True))
    )
    facts["processed_dtype"] = str(processed.dtype)
    before_processed = float(processed[2])
    line.get_xdata(orig=True)[2] = 55.0
    facts["orig_mutation_visible_in_cached_processed"] = bool(
        float(line.get_xdata(orig=False)[2]) == before_processed == 55.0
    )

    # Explicit invalid flag: set_data replaces the original container.
    x2 = np.array([1.0, 2.0, 3.0])
    line.set_data(x2, y)
    facts["set_data_recopies_input"] = bool(not np.shares_memory(x2, line.get_xdata(orig=True)))
    facts["set_data_sets_invalidx"] = bool(line._invalidx)
    facts["set_data_sets_stale"] = bool(line.stale)
    facts["public_revision_attribute"] = [name for name in dir(line) if "revision" in name.lower()]

    # Non-contiguous input: what does set_data own, and what does ravel return?
    base = np.arange(12.0)
    view = base[::2]
    line2 = Line2D([], [])
    line2.set_data(view, np.arange(6.0))
    facts["noncontiguous_input_shared_with_orig"] = bool(
        np.shares_memory(view, line2.get_xdata(orig=True))
    )
    facts["noncontiguous_processed_shares_base"] = bool(
        np.shares_memory(line2.get_xdata(orig=False), base)
    )
    facts["noncontiguous_processed_contiguous"] = bool(line2.get_xdata(orig=False).flags.c_contiguous)

    # Style setters: stale bool only; no data version counter.
    line.set_color("red")
    line.set_linewidth(2.5)
    facts["style_setters_set_stale"] = bool(line.stale)
    facts["has_data_epoch_or_version"] = any(
        name in dir(line) for name in ("get_revision", "_revision", "data_version")
    )

    # Does Agg re-read the stored array at draw time (in-place mutation visible)?
    fig = Figure(figsize=(2, 2), dpi=100, facecolor="white")
    canvas = FigureCanvasAgg(fig)
    axes = fig.add_axes([0, 0, 1, 1])
    axes.set_axis_off()
    axes.set_xlim(0, 4)
    axes.set_ylim(0, 4)
    probe = np.array([0.5, 3.5])
    values = np.array([1.0, 1.0])
    plotted = axes.plot(probe, values, color="black", linewidth=2)[0]
    canvas.draw()
    first = png_hash(fig)
    plotted.get_xdata(orig=True)[0] = 3.0  # same object returned by getter
    canvas.draw()
    second = png_hash(fig)
    facts["draw_reflects_inplace_getter_mutation"] = first != second
    facts["stale_flag_after_direct_mutation"] = bool(plotted.stale)

    # Mutation through the getter before the first draw is picked up by recache.
    fig2 = Figure(figsize=(2, 2), dpi=100, facecolor="white")
    canvas2 = FigureCanvasAgg(fig2)
    axes2 = fig2.add_axes([0, 0, 1, 1])
    axes2.set_axis_off()
    axes2.set_xlim(0, 4)
    axes2.set_ylim(0, 4)
    line3 = axes2.plot(np.array([0.5, 3.5]), np.array([1.0, 1.0]), color="black")[0]
    line3.get_xdata(orig=True)[0] = 3.0  # _invalidx is still True here
    canvas2.draw()
    mutated_before_draw = png_hash(fig2)

    # Same mutation after a draw needs an explicit recache to become visible.
    fig3 = Figure(figsize=(2, 2), dpi=100, facecolor="white")
    canvas3 = FigureCanvasAgg(fig3)
    axes3 = fig3.add_axes([0, 0, 1, 1])
    axes3.set_axis_off()
    axes3.set_xlim(0, 4)
    axes3.set_ylim(0, 4)
    line4 = axes3.plot(np.array([0.5, 3.5]), np.array([1.0, 1.0]), color="black")[0]
    canvas3.draw()
    unmutated = png_hash(fig3)
    line4.get_xdata(orig=True)[0] = 3.0
    canvas3.draw()
    without_recache = png_hash(fig3)
    line4.recache_always()
    canvas3.draw()
    with_recache = png_hash(fig3)
    facts["predraw_getter_mutation_changes_draw_vs_unmutated"] = (
        mutated_before_draw != unmutated
    )
    facts["postdraw_mutation_without_recache_unchanged"] = without_recache == unmutated
    facts["postdraw_mutation_with_recache_changed"] = with_recache != unmutated

    output.joinpath("facts.json").write_text(
        json.dumps(facts, indent=2, ensure_ascii=False), encoding="utf-8"
    )
    print(json.dumps(facts, indent=2, ensure_ascii=False))


if __name__ == "__main__":
    main(Path(sys.argv[1]))
