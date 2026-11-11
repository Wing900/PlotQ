#!/usr/bin/env python3
"""Generate deterministic official Matplotlib linear-tick fixtures.

This script is a comparison harness, not a product dependency. It uses the
locked official environment and Matplotlib's private `_DummyAxis` so that the
view interval and tick capacity are explicit and no font layout is involved.

Run only after the user authorizes the official comparison.
"""

from __future__ import annotations

import argparse
import json
import os
import sys
from datetime import datetime, timezone
from pathlib import Path


BASE_RC = {
    "axes.unicode_minus": False,
    "axes.formatter.useoffset": True,
    "axes.formatter.limits": [-5, 6],
    "axes.formatter.offset_threshold": 4,
    "axes.autolimit_mode": "data",
    "text.usetex": False,
}


def offset_auto() -> dict:
    return {"kind": "auto"}


def offset_fixed(value: float) -> dict:
    return {"kind": "fixed", "value": value}


def max_n(**kwargs) -> dict:
    return {
        "kind": "max_n",
        "nbins": kwargs.get("nbins", 10),
        "steps": kwargs.get("steps"),
        "integer": kwargs.get("integer", False),
        "symmetric": kwargs.get("symmetric", False),
        "prune": kwargs.get("prune", "none"),
        "min_n_ticks": kwargs.get("min_n_ticks", 2),
    }


def formatter(
    *,
    offset: dict | None = None,
    scientific: bool = True,
    power_limits: tuple[int, int] = (-5, 6),
    offset_threshold: int = 4,
) -> dict:
    return {
        "offset": offset or offset_auto(),
        "scientific": scientific,
        "power_limits": list(power_limits),
        "offset_threshold": offset_threshold,
        "unicode_minus": False,
    }


CASES = [
    {
        "id": "auto-0-10",
        "view": [0.0, 10.0],
        "locator": {"kind": "auto"},
        "formatter": formatter(),
    },
    {
        "id": "auto-negative",
        "view": [-5.0, 5.0],
        "locator": {"kind": "auto"},
        "formatter": formatter(),
    },
    {
        "id": "auto-cross-zero",
        "view": [-0.3, 0.7],
        "locator": {"kind": "auto"},
        "formatter": formatter(),
    },
    {
        "id": "auto-reversed",
        "view": [10.0, 0.0],
        "locator": {"kind": "auto"},
        "formatter": formatter(),
    },
    {
        "id": "maxn-4",
        "view": [0.0, 10.0],
        "locator": max_n(nbins=4),
        "formatter": formatter(),
    },
    {
        "id": "maxn-custom-steps",
        "view": [0.0, 10.0],
        "locator": max_n(nbins=5, steps=[1.0, 2.0, 5.0, 10.0]),
        "formatter": formatter(),
    },
    {
        "id": "maxn-integer",
        "view": [0.2, 9.7],
        "locator": max_n(nbins=4, integer=True),
        "formatter": formatter(),
    },
    {
        "id": "maxn-symmetric",
        "view": [-3.0, 7.0],
        "locator": max_n(nbins=5, symmetric=True),
        "formatter": formatter(),
    },
    {
        "id": "maxn-prune-both",
        "view": [0.0, 10.0],
        "locator": max_n(nbins=5, prune="both"),
        "formatter": formatter(),
    },
    {
        "id": "auto-degenerate",
        "view": [2.0, 2.0],
        "locator": {"kind": "auto"},
        "formatter": formatter(),
    },
    {
        "id": "offset-large",
        "view": [1_000_000.0, 1_000_010.0],
        "locator": max_n(nbins=5),
        "formatter": formatter(),
    },
    {
        "id": "negative-offset",
        "view": [-1_000_010.0, -1_000_000.0],
        "locator": max_n(nbins=5),
        "formatter": formatter(),
    },
    {
        "id": "scientific-small",
        "view": [1e-9, 5e-9],
        "locator": max_n(nbins=4),
        "formatter": formatter(),
    },
    {
        "id": "tiny-span-large-offset",
        "view": [1e9, 1e9 + 1e-4],
        "locator": {"kind": "auto"},
        "formatter": formatter(),
    },
    {
        "id": "fixed-offset",
        "view": [0.0, 10.0],
        "locator": {"kind": "auto"},
        "formatter": formatter(
            offset=offset_fixed(1000.0),
            scientific=False,
        ),
    },
]


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", required=True, help="New JSON output path.")
    parser.add_argument(
        "--source-commit",
        default=None,
        help="Official Matplotlib source commit for provenance.",
    )
    parser.add_argument(
        "--only",
        nargs="*",
        default=None,
        help="Optional case ids to run.",
    )
    return parser.parse_args()


def main() -> int:
    args = parse_args()
    output = Path(args.output).resolve()
    output.parent.mkdir(parents=True, exist_ok=True)
    os.environ.setdefault("MPLCONFIGDIR", str(output.parent / ".mplconfig"))

    import matplotlib

    matplotlib.use("Agg")
    import matplotlib as mpl
    import matplotlib.ticker as mticker

    mpl.rcParams.update(BASE_RC)
    selected = set(args.only or [])
    if selected:
        known = {case["id"] for case in CASES}
        unknown = selected - known
        if unknown:
            raise SystemExit(f"unknown case ids: {sorted(unknown)}")

    results = []
    for case in CASES:
        if selected and case["id"] not in selected:
            continue

        view = tuple(float(value) for value in case["view"])
        dummy = mticker._DummyAxis()
        dummy.set_view_interval(*view)
        dummy.set_data_interval(*view)
        tick_space = int(dummy.get_tick_space())

        locator_config = case["locator"]
        if locator_config["kind"] == "auto":
            locator = mticker.AutoLocator()
        elif locator_config["kind"] == "max_n":
            prune = locator_config["prune"]
            locator = mticker.MaxNLocator(
                nbins=locator_config["nbins"],
                steps=locator_config["steps"],
                integer=locator_config["integer"],
                symmetric=locator_config["symmetric"],
                prune=None if prune == "none" else prune,
                min_n_ticks=locator_config["min_n_ticks"],
            )
        else:
            raise SystemExit(f"unsupported locator: {locator_config}")
        locator.set_axis(dummy)

        formatter_config = case["formatter"]
        offset_spec = formatter_config["offset"]
        if offset_spec["kind"] == "auto":
            use_offset = True
        elif offset_spec["kind"] == "disabled":
            use_offset = False
        elif offset_spec["kind"] == "fixed":
            use_offset = float(offset_spec["value"])
        else:
            raise SystemExit(f"unsupported offset mode: {offset_spec}")

        mpl.rcParams["axes.formatter.offset_threshold"] = int(
            formatter_config["offset_threshold"]
        )
        scalar = mticker.ScalarFormatter(
            useOffset=use_offset,
            useMathText=False,
            useLocale=False,
            usetex=False,
        )
        scalar.set_scientific(bool(formatter_config["scientific"]))
        scalar.set_powerlimits(tuple(int(v) for v in formatter_config["power_limits"]))
        scalar.set_axis(dummy)

        locs = [float(value) for value in locator.tick_values(view[0], view[1])]
        labels = [str(label) for label in scalar.format_ticks(locs)]
        offset = str(scalar.get_offset())
        order = int(getattr(scalar, "_orderOfMagnitude", 0))
        fmt = str(getattr(scalar, "_format", ""))

        results.append(
            {
                "id": case["id"],
                "view": [view[0], view[1]],
                "tick_space": tick_space,
                "locator": locator_config,
                "formatter": formatter_config,
                "locs": locs,
                "locs_hex": [float(value).hex() for value in locs],
                "labels": labels,
                "offset": offset,
                "offset_value": float(getattr(scalar, "offset", 0.0)),
                "order_of_magnitude": order,
                "format": fmt,
            }
        )

    payload = {
        "schema_version": 1,
        "generated_at": datetime.now(timezone.utc).isoformat(),
        "reference": {
            "python": sys.version,
            "matplotlib_version": mpl.__version__,
            "matplotlib_file": mpl.__file__,
            "backend": mpl.get_backend(),
            "source_commit": args.source_commit,
            "tick_space_source": (
                "matplotlib.ticker._DummyAxis.get_tick_space() -> 9; "
                "explicit, no font/layout estimate"
            ),
            "rcparams": {
                key: mpl.rcParams[key]
                for key in (
                    "axes.unicode_minus",
                    "axes.formatter.useoffset",
                    "axes.formatter.limits",
                    "axes.formatter.offset_threshold",
                    "axes.autolimit_mode",
                    "text.usetex",
                )
            },
        },
        "cases": results,
    }
    output.write_text(
        json.dumps(payload, indent=2, ensure_ascii=False) + "\n",
        encoding="utf-8",
    )
    print(f"wrote {len(results)} cases to {output}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
