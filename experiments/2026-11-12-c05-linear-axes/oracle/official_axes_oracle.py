#!/usr/bin/env python3
"""Official Matplotlib 3.11.2 oracle for the first C05 linear-axis slice.

This is the entry point. The implementation is split under ``c05_oracle/``:

- ``input.py`` validates the neutral scene file before Matplotlib is imported.
- ``identity.py`` records source, wheel, font and runtime identity.
- ``extract.py`` builds real Figure/Axes objects and reads official transforms.
- ``cli.py`` owns argument parsing, the run loop and the JSON writer.

Running the oracle requires explicit user authorization and the independent
``.venv-baseline`` environment. Reference source is read from ``../matplotlib/``
(v3.11.2, commit d3ca9172e392048ec242b90e8423e88d1a3000b2).
"""

from __future__ import annotations

import sys
from pathlib import Path

if __package__ in (None, ""):
    sys.path.insert(0, str(Path(__file__).resolve().parent))

from c05_oracle.cli import main

if __name__ == "__main__":
    raise SystemExit(main())
