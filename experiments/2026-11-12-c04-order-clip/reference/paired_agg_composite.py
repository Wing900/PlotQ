#!/usr/bin/env python3
"""Official Matplotlib 3.11.2 / Agg side of the C04 composite paired benchmark.

The endpoint is `update_and_draw_to_render_target_completion`: the timer spans
the artist state update and `canvas.draw()`. Nothing is read back: no
`buffer_rgba()`, no `print_png`, no copy. The PlotQ candidate stops at
`wait_for_last_draw`, so both sides end when the render target is complete.

Before timing starts this side derives a per-artist change mask from the two
states in the frozen workload and, inside the timed region, updates only the
fields that actually differ (`data`, `path`, `alpha`). The per-frame update
counts are recorded for the runner's symmetry check.

The scene builder is imported from `agg_image_reference.py`, the same approved
entry that produced the C04 image evidence, so the baseline does not grow a
second interpretation of the scene.

Usage:
    .venv-baseline/Scripts/python.exe reference/paired_agg_composite.py \
        scenes/timing-alpha.json <new-output.json> [--verify-png <path>]
"""

from __future__ import annotations

import ctypes
import hashlib
import json
import sys
from pathlib import Path
from time import perf_counter_ns

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import matplotlib

matplotlib.use("Agg", force=True)

import numpy as np  # noqa: E402
from matplotlib.backends import _backend_agg  # noqa: E402
from matplotlib.backends.backend_agg import FigureCanvasAgg  # noqa: E402
from matplotlib.figure import Figure  # noqa: E402

from agg_image_reference import (  # noqa: E402
    RC_PARAMS,
    build_artist,
    build_path,
    clip_bbox,
)

SCHEMA = "gx.c04.composite_timing/1"
ENDPOINT = "update_and_draw_to_render_target_completion"


class ProcessMemoryCounters(ctypes.Structure):
    _fields_ = [
        ("cb", ctypes.c_ulong),
        ("PageFaultCount", ctypes.c_ulong),
        ("PeakWorkingSetSize", ctypes.c_size_t),
        ("WorkingSetSize", ctypes.c_size_t),
        ("QuotaPeakPagedPoolUsage", ctypes.c_size_t),
        ("QuotaPagedPoolUsage", ctypes.c_size_t),
        ("QuotaPeakNonPagedPoolUsage", ctypes.c_size_t),
        ("QuotaNonPagedPoolUsage", ctypes.c_size_t),
        ("PagefileUsage", ctypes.c_size_t),
        ("PeakPagefileUsage", ctypes.c_size_t),
    ]


def peak_rss_bytes() -> int | None:
    if sys.platform != "win32":
        return None
    counters = ProcessMemoryCounters()
    counters.cb = ctypes.sizeof(counters)
    kernel32 = ctypes.windll.kernel32
    psapi = ctypes.windll.psapi
    kernel32.GetCurrentProcess.restype = ctypes.c_void_p
    psapi.GetProcessMemoryInfo.argtypes = [
        ctypes.c_void_p,
        ctypes.POINTER(ProcessMemoryCounters),
        ctypes.c_ulong,
    ]
    handle = kernel32.GetCurrentProcess()
    if not psapi.GetProcessMemoryInfo(handle, ctypes.byref(counters), counters.cb):
        raise OSError("GetProcessMemoryInfo failed")
    return int(counters.PeakWorkingSetSize)


def validate(workload: dict) -> None:
    if workload.get("schema") != SCHEMA:
        raise ValueError("unexpected workload schema")
    if workload.get("endpoint") != ENDPOINT:
        raise ValueError("unexpected endpoint")
    if workload.get("mode") != "update":
        raise ValueError("only the update mode is defined")
    warmup = workload["warmup_frames"]
    measured = workload["measured_frames"]
    if warmup < 1 or measured < 20:
        raise ValueError("invalid frame inventory")
    artists = workload["artists"]
    alt = workload["artists_alt"]
    if not artists or len(artists) != len(alt):
        raise ValueError("artist inventories differ")
    for left, right in zip(artists, alt):
        if (left["slot"], left["kind"], left["zorder"], left["insertion_index"],
                left["clip"], left["style"]) != (
                right["slot"], right["kind"], right["zorder"],
                right["insertion_index"], right["clip"], right["style"]):
            raise ValueError(f"slot {left['slot']} changes artist identity")
        if left["alpha"] is None or right["alpha"] is None:
            raise ValueError("timing artists must declare an explicit alpha")


def change_mask(artists: list[dict], alt: list[dict]) -> list[dict]:
    """Per-artist fields that differ between the two declared states."""
    mask = []
    for left, right in zip(artists, alt):
        data_changed = left["kind"] == "line" and left["points"] != right["points"]
        path_changed = (
            left["kind"] == "path" and left["commands"] != right["commands"]
        )
        mask.append(
            {
                "slot": left["slot"],
                "kind": left["kind"],
                "data_changed": data_changed,
                "path_changed": path_changed,
                "alpha_changed": left["alpha"] != right["alpha"],
            }
        )
    return mask


def main() -> int:
    arguments = sys.argv[1:]
    verify_png = None
    if len(arguments) == 4 and arguments[2] == "--verify-png":
        verify_png = Path(arguments[3])
        arguments = arguments[:2]
    if len(arguments) != 2:
        raise ValueError(
            "usage: paired_agg_composite.py <workload.json> <output.json> [--verify-png <path>]"
        )
    input_path = Path(arguments[0])
    output_path = Path(arguments[1])
    raw = input_path.read_bytes()
    workload = json.loads(raw)
    validate(workload)
    frame = workload["frame"]
    width = int(frame["width"])
    height = int(frame["height"])
    dpi = float(frame["dpi"])
    if int(frame["sample_count"]) != 4:
        raise ValueError("the Agg baseline is fixed at MSAA4")
    background = frame["background"]
    artists = workload["artists"]
    alt = workload["artists_alt"]
    masks = change_mask(artists, alt)
    warmup = int(workload["warmup_frames"])
    measured = int(workload["measured_frames"])

    samples: list[int] = []
    update_counts: list[dict] = []
    with matplotlib.rc_context(RC_PARAMS):
        figure = Figure(
            figsize=(width / dpi, height / dpi),
            dpi=dpi,
            facecolor=background,
            layout="none",
        )
        figure.patch.set_facecolor(background)
        figure.patch.set_edgecolor(background)
        figure.patch.set_linewidth(0.0)
        canvas = FigureCanvasAgg(figure)
        drawn, _ = canvas.get_width_height()
        if drawn != width:
            raise RuntimeError(f"canvas width {drawn} != {width}")

        handles = []
        for entry in artists:
            artist = build_artist(entry)
            artist.set_clip_box(clip_bbox(entry["clip"]))
            figure.add_artist(artist)
            handles.append(artist)

        state = False
        for index in range(warmup + measured):
            alternate = index % 2 == 1
            counts = {
                "data_updates": 0,
                "path_updates": 0,
                "alpha_updates": 0,
            }
            started = perf_counter_ns()
            if alternate != state:
                source = alt if alternate else artists
                for artist, entry, changes in zip(handles, source, masks):
                    if changes["data_changed"]:
                        points = np.asarray(entry["points"], dtype=np.float64)
                        artist.set_data(points[:, 0], points[:, 1])
                        counts["data_updates"] += 1
                    if changes["path_changed"]:
                        artist.set_path(build_path(entry["commands"]))
                        counts["path_updates"] += 1
                    if changes["alpha_changed"]:
                        artist.set_alpha(float(entry["alpha"]))
                        counts["alpha_updates"] += 1
                state = alternate
            canvas.draw()
            elapsed = perf_counter_ns() - started
            if index >= warmup:
                samples.append(elapsed)
                update_counts.append(counts)
        if verify_png is not None:
            # Post-loop scene agreement check. It runs outside the timed region
            # and is the only PNG encode on this side.
            with verify_png.open("xb") as stream:
                canvas.print_png(stream)

    record = {
        "schema_version": 1,
        "endpoint": ENDPOINT,
        "workload": workload["id"],
        "mode": workload["mode"],
        "input_sha256": hashlib.sha256(raw).hexdigest(),
        "warmup_frames": warmup,
        "measured_frames": measured,
        "frame": {
            "width": width,
            "height": height,
            "dpi": dpi,
            "sample_count": int(frame["sample_count"]),
        },
        "samples_ns": samples,
        "change_mask": masks,
        "update_counts": update_counts,
        "pixel_readback_bytes": 0,
        "readback_calls": 0,
        "peak_rss_bytes": peak_rss_bytes(),
        "identity": {
            "matplotlib": matplotlib.__version__,
            "backend": matplotlib.get_backend(),
            "python": sys.version,
            "executable": sys.executable,
            "numpy": np.__version__,
            "agg_sha256": hashlib.sha256(Path(_backend_agg.__file__).read_bytes()).hexdigest(),
        },
    }
    with output_path.open("x", encoding="utf-8", newline="\n") as stream:
        json.dump(record, stream, indent=2)
        stream.write("\n")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
