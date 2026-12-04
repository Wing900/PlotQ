"""Official Matplotlib object construction and transform extraction.

Imported only after the input file has been validated and the Agg backend
has been selected. Every value comes from official objects; no PlotQ module is
used.
"""

from __future__ import annotations

from typing import Any

import matplotlib as mpl
import matplotlib.lines as mlines
import matplotlib.pyplot as plt
import matplotlib.ticker as mticker

from .input import fail


def apply_rcparams(frozen: dict[str, Any]) -> None:
    for key, value in frozen["rcparams"].items():
        mpl.rcParams[key] = value


def use_offset_value(spec: dict[str, Any]) -> bool | float:
    mode = spec["mode"]
    if mode == "auto":
        return True
    if mode == "disabled":
        return False
    if mode == "fixed":
        return float(spec["value"])
    fail(f"unknown use_offset mode {mode}")


def build_figure(scene: dict[str, Any]):
    width = float(scene["canvas"]["width_px"])
    height = float(scene["canvas"]["height_px"])
    dpi = float(scene["canvas"]["dpi"])
    fig = plt.figure(figsize=(width / dpi, height / dpi), dpi=dpi)
    left, bottom, rect_width, rect_height = (
        float(value) for value in scene["axes_rect_px"]
    )
    ax = fig.add_axes(
        [left / width, bottom / height, rect_width / width, rect_height / height]
    )

    figure_bbox = fig.bbox
    if (
        abs(figure_bbox.x0) > 1e-6
        or abs(figure_bbox.y0) > 1e-6
        or abs(figure_bbox.width - width) > 1e-6
        or abs(figure_bbox.height - height) > 1e-6
    ):
        fail(
            "Figure pixel box differs from the requested canvas: "
            f"{figure_bbox.bounds} vs {(width, height)}"
        )
    axes_bbox = ax.bbox
    for actual, requested, name in (
        (axes_bbox.x0, left, "left"),
        (axes_bbox.y0, bottom, "bottom"),
        (axes_bbox.width, rect_width, "width"),
        (axes_bbox.height, rect_height, "height"),
    ):
        if abs(actual - requested) > 1e-6:
            fail(f"Axes {name} differs from the requested rect: {actual} vs {requested}")
    return fig, ax


def configure_axis(ax, axis_name: str, spec: dict[str, Any]) -> None:
    limits = [float(value) for value in spec["limits"]]
    if axis_name == "x":
        ax.set_xlim(limits[0], limits[1])
    else:
        ax.set_ylim(limits[0], limits[1])

    tick = spec["tick"]
    tick_keywords = {
        "direction": tick["direction"],
        "length": float(tick["length_pt"]),
        "width": float(tick["width_pt"]),
        "pad": float(tick["pad_pt"]),
        "labelsize": float(tick["labelsize_pt"]),
    }
    if axis_name == "x":
        ax.tick_params(
            axis="x",
            which="major",
            bottom=True,
            top=False,
            labelbottom=True,
            labeltop=False,
            **tick_keywords,
        )
    else:
        ax.tick_params(
            axis="y",
            which="major",
            left=True,
            right=False,
            labelleft=True,
            labelright=False,
            **tick_keywords,
        )

    locator_spec = spec["locator"]
    prune = None if locator_spec["prune"] == "none" else locator_spec["prune"]
    locator = mticker.MaxNLocator(
        nbins=int(locator_spec["nbins"]),
        steps=locator_spec["steps"],
        integer=bool(locator_spec["integer"]),
        symmetric=bool(locator_spec["symmetric"]),
        prune=prune,
        min_n_ticks=int(locator_spec["min_n_ticks"]),
    )
    axis = ax.xaxis if axis_name == "x" else ax.yaxis
    axis.set_major_locator(locator)
    axis.set_minor_locator(mticker.NullLocator())
    axis.set_minor_formatter(mticker.NullFormatter())

    formatter_spec = spec["formatter"]
    mpl.rcParams["axes.formatter.offset_threshold"] = int(
        formatter_spec["offset_threshold"]
    )
    mpl.rcParams["axes.formatter.limits"] = [
        int(value) for value in formatter_spec["power_limits"]
    ]
    formatter = mticker.ScalarFormatter(
        useOffset=use_offset_value(formatter_spec["use_offset"]),
        useMathText=False,
        useLocale=False,
        usetex=False,
    )
    formatter.set_scientific(bool(formatter_spec["scientific"]))
    formatter.set_powerlimits(tuple(int(value) for value in formatter_spec["power_limits"]))
    axis.set_major_formatter(formatter)
    ax.grid(False)


def configure_spines(ax) -> None:
    for side in ("bottom", "top", "left", "right"):
        spine = ax.spines[side]
        spine.set_position(("outward", 0.0))
        spine.set_visible(True)
    ax.grid(False)


def marker_segment_px(tick, dpi: float) -> list[list[float]] | None:
    line = tick.tick1line
    marker = line.get_marker()
    if marker is None:
        return None
    if not hasattr(marker, "get_path"):
        marker = mlines.MarkerStyle(marker)
    marker_path = marker.get_path()
    if len(marker_path.vertices) != 2:
        fail(f"tick marker path has {len(marker_path.vertices)} vertices")
    marker_transform = marker.get_transform().frozen()
    marker_transform = marker_transform.scale(dpi / 72.0 * float(line.get_markersize()))
    relative = marker_transform.transform(marker_path.vertices)
    data = line.get_xydata()
    if len(data) == 0:
        fail("tick line has no data")
    base = line.get_transform().transform((float(data[0][0]), float(data[0][1])))
    return [
        [float(base[0] + point[0]), float(base[1] + point[1])]
        for point in relative
    ]


def tick_output(tick, drawn: bool, dpi: float) -> dict[str, Any]:
    output: dict[str, Any] = {
        "loc": float(tick.get_loc()),
        "loc_hex": float(tick.get_loc()).hex(),
        "drawn": bool(drawn),
        "tick1_visible": bool(tick.tick1line.get_visible()),
        "label1_visible": bool(tick.label1.get_visible()),
        "anchor_px": None,
        "segment_px": None,
        "label_text": None,
        "label_anchor_px": None,
        "label_ha": None,
        "label_va": None,
    }
    if not drawn:
        return output

    data = tick.tick1line.get_xydata()
    if len(data) == 0:
        fail("drawn tick line has no data")
    anchor = tick.tick1line.get_transform().transform(
        (float(data[0][0]), float(data[0][1]))
    )
    label = tick.label1
    label_position = label.get_transform().transform(label.get_position())
    output.update(
        {
            "anchor_px": [float(anchor[0]), float(anchor[1])],
            "segment_px": marker_segment_px(tick, dpi),
            "label_text": str(label.get_text()),
            "label_anchor_px": [
                float(label_position[0]),
                float(label_position[1]),
            ],
            "label_ha": str(label.get_horizontalalignment()),
            "label_va": str(label.get_verticalalignment()),
        }
    )
    return output


def spine_output(ax, side: str) -> dict[str, Any]:
    spine = ax.spines[side]
    spine._adjust_location()
    vertices = spine.get_path().vertices
    if len(vertices) != 2:
        fail(f"{side} spine path has {len(vertices)} vertices")
    points = spine.get_transform().transform(vertices)
    position = spine.get_position()
    if isinstance(position, str):
        kind = position
        amount = 0.0
    else:
        kind, amount = position
    return {
        "visible": bool(spine.get_visible()),
        "position": {"kind": str(kind), "amount_pt": float(amount)},
        "endpoints_px": [
            [float(point[0]), float(point[1])] for point in points
        ],
    }


def axis_output(ax, axis_name: str, spec: dict[str, Any], dpi: float) -> dict[str, Any]:
    axis = ax.xaxis if axis_name == "x" else ax.yaxis
    ticks_to_draw = list(axis._update_ticks())
    drawn_ids = {id(tick) for tick in ticks_to_draw}

    locations = [float(value) for value in axis.get_majorticklocs()]
    ticks = list(axis.get_major_ticks(len(locations)))
    if len(ticks) != len(locations):
        fail(f"{axis_name} axis produced {len(ticks)} ticks for {len(locations)} locations")
    for tick, location in zip(ticks, locations):
        if float(tick.get_loc()) != location:
            fail(f"{axis_name} tick location mismatch: {tick.get_loc()} vs {location}")

    formatter = axis.major.formatter
    return {
        "axis": axis_name,
        "requested_limits": [float(value) for value in spec["limits"]],
        "effective_limits": [
            float(value) for value in axis.get_view_interval()
        ],
        "locator": copy.deepcopy(spec["locator"]),
        "tick_style": copy.deepcopy(spec["tick"]),
        "formatter": {
            "use_offset": copy.deepcopy(spec["formatter"]["use_offset"]),
            "scientific": bool(spec["formatter"]["scientific"]),
            "power_limits": [int(value) for value in spec["formatter"]["power_limits"]],
            "offset_threshold": int(spec["formatter"]["offset_threshold"]),
            "offset": str(formatter.get_offset()),
            "offset_value": float(getattr(formatter, "offset", 0.0)),
            "order_of_magnitude": int(getattr(formatter, "_orderOfMagnitude", 0)),
        },
        "ticks": [
            tick_output(tick, id(tick) in drawn_ids, dpi)
            for tick in ticks
        ],
    }


def scene_output(fig, ax, scene: dict[str, Any], canvas_draw: bool) -> dict[str, Any]:
    dpi = float(fig.dpi)
    figure_bbox = fig.bbox
    axes_bbox = ax.bbox
    requested = [float(value) for value in scene["axes_rect_px"]]
    return {
        "id": scene["id"],
        "status": "solved",
        "canvas_px": [
            float(scene["canvas"]["width_px"]),
            float(scene["canvas"]["height_px"]),
        ],
        "dpi": dpi,
        "figure_bbox_px": [
            float(figure_bbox.x0),
            float(figure_bbox.y0),
            float(figure_bbox.x1),
            float(figure_bbox.y1),
        ],
        "axes_rect_requested_px": requested,
        "axes_rect_actual_px": [
            float(axes_bbox.x0),
            float(axes_bbox.y0),
            float(axes_bbox.width),
            float(axes_bbox.height),
        ],
        "axes_bbox_px": [
            float(axes_bbox.x0),
            float(axes_bbox.y0),
            float(axes_bbox.x1),
            float(axes_bbox.y1),
        ],
        "spines": {
            side: spine_output(ax, side)
            for side in ("bottom", "top", "left", "right")
        },
        "x": axis_output(ax, "x", scene["x"], dpi),
        "y": axis_output(ax, "y", scene["y"], dpi),
        "canvas_draw": bool(canvas_draw),
    }
