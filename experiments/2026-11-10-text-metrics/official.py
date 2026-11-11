"""Official Agg/FreeType text-metric capture for one locked font."""

from __future__ import annotations

import hashlib
import json
import sys
from pathlib import Path

import matplotlib

matplotlib.use("Agg")
from matplotlib import rcParams
from matplotlib.backends.backend_agg import RendererAgg
from matplotlib.font_manager import FontProperties
from matplotlib.ft2font import FT2Font, LoadFlags

TEXTS = ["Hello", "AV", "The quick", "gyp", "MW"]


def main(font_path: Path, output: Path) -> None:
    if matplotlib.__version__ != "3.11.2":
        raise RuntimeError(matplotlib.__version__)
    output.mkdir(parents=True, exist_ok=False)
    renderer = RendererAgg(640, 480, 100)
    prop = FontProperties(fname=str(font_path), size=12)
    font = FT2Font(str(font_path))
    font.set_size(12, 100)
    results = {}
    for text in TEXTS:
        agg_width, agg_height, agg_descent = renderer.get_text_width_height_descent(
            text, prop, ismath=False
        )
        hinted = {}
        for name, flag in (
            ("default", LoadFlags.DEFAULT),
            ("force_autohint", LoadFlags.FORCE_AUTOHINT),
            ("no_hinting", LoadFlags.NO_HINTING),
        ):
            font.set_text(text, 0.0, flags=flag)
            width, height = font.get_width_height()
            hinted[name] = {
                "width_px": width / 64.0,
                "height_px": height / 64.0,
                "descent_px": font.get_descent() / 64.0,
            }
        results[text] = {
            "agg": {
                "width_px": agg_width,
                "height_px": agg_height,
                "descent_px": agg_descent,
            },
            "ft2font": hinted,
        }
    payload = {
        "matplotlib_version": matplotlib.__version__,
        "python": sys.version,
        "executable": sys.executable,
        "backend": matplotlib.get_backend(),
        "freetype_version": matplotlib.ft2font.__freetype_version__,
        "font_path": str(font_path),
        "font_sha256": hashlib.sha256(font_path.read_bytes()).hexdigest(),
        "font_size_points": 12,
        "dpi": 100,
        "size_px": 12 / 72 * 100,
        "text_hinting_rcparam": rcParams["text.hinting"],
        "texts": results,
    }
    (output / "official.json").write_text(
        json.dumps(payload, indent=2, ensure_ascii=False), encoding="utf-8"
    )
    print(json.dumps({k: payload[k] for k in ("freetype_version", "font_sha256", "text_hinting_rcparam")}, indent=2))


if __name__ == "__main__":
    main(Path(sys.argv[1]), Path(sys.argv[2]))
