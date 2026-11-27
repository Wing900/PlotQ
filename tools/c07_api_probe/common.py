"""Shared facts and identity checks for the C07 official-reference probes."""
from contextlib import contextmanager
from dataclasses import dataclass, field
import hashlib
import json
from pathlib import Path
import platform
import subprocess

SOURCE_COMMIT = "d3ca9172e392048ec242b90e8423e88d1a3000b2"
ROOT = Path(__file__).resolve().parents[2]


@dataclass(frozen=True)
class CaseResult:
    case_id: str
    expected: dict[str, object]
    observed: dict[str, object]
    measurements: dict[str, object] = field(default_factory=dict)

    @property
    def passed(self) -> bool:
        return self.expected == self.observed

    def as_dict(self) -> dict[str, object]:
        return {"case_id": self.case_id, "expected": self.expected,
                "observed": self.observed, "measurements": self.measurements,
                "passed": self.passed}


def validate_environment() -> dict[str, object]:
    import sys
    import matplotlib
    import numpy as np

    if matplotlib.__version__ != "3.11.2":
        raise RuntimeError(f"Expected Matplotlib 3.11.2, got {matplotlib.__version__}")
    if np.__version__ != "2.5.4":
        raise RuntimeError(f"Expected NumPy 2.5.4, got {np.__version__}")
    if platform.python_version() != "3.12.1":
        raise RuntimeError(f"Expected Python 3.12.1, got {platform.python_version()}")
    if matplotlib.get_backend().lower() != "agg":
        raise RuntimeError("Expected Agg backend before importing probe collectors")
    source = ROOT.parent / "matplotlib"
    commit = subprocess.check_output(["git", "-C", str(source), "rev-parse", "HEAD"], text=True).strip()
    if commit != SOURCE_COMMIT:
        raise RuntimeError(f"Unexpected reference checkout: {commit}")
    dirty = subprocess.check_output(["git", "-C", str(source), "status", "--porcelain", "--untracked-files=no"], text=True).strip()
    if dirty:
        raise RuntimeError("Reference checkout has tracked modifications")
    package = Path(matplotlib.__file__).resolve().parent
    hashes = {name: hashlib.sha256((package / name).read_bytes()).hexdigest()
              for name in ("artist.py", "lines.py", "figure.py", "backend_bases.py", "axes/_base.py")}
    return {"python_version": platform.python_version(), "executable": sys.executable,
            "matplotlib_version": matplotlib.__version__, "matplotlib_file": matplotlib.__file__,
            "numpy_version": np.__version__, "numpy_file": np.__file__, "backend": matplotlib.get_backend(),
            "reference_commit": commit, "reference_tracked_clean": True,
            "runtime_source_sha256": hashes,
            "identity_note": "Installed wheel and reference checkout are separate identities."}


@contextmanager
def agg_figure(**kwargs):
    """Own one non-Gcf figure with deterministic rc defaults and scoped cleanup."""
    import matplotlib as mpl
    from matplotlib.backends.backend_agg import FigureCanvasAgg
    from matplotlib.figure import Figure

    defaults = {key: value for key, value in mpl.rcParamsDefault.items() if key != "backend"}
    with mpl.rc_context(rc=defaults):
        figure = Figure(**kwargs)
        canvas = FigureCanvasAgg(figure)
        try:
            yield figure, canvas
        finally:
            figure.clear()


def write_evidence(output: Path, environment: dict[str, object], cases: list[CaseResult]) -> None:
    if output.exists():
        raise FileExistsError(f"Refusing to reuse evidence directory: {output}")
    ids = [case.case_id for case in cases]
    if not ids or len(set(ids)) != len(ids):
        raise ValueError("Evidence requires nonempty unique case IDs")
    passed = sum(case.passed for case in cases)
    payload = {"schema_version": 1, "status": "PASS" if passed == len(cases) else "FAIL",
               "evidence_kind": "official_semantics_only", "gx_binding_status": "NOT_IMPLEMENTED",
               "environment": environment,
               "counts": {"total": len(cases), "passed": passed, "failed": len(cases) - passed, "skipped": 0},
               "cases": [case.as_dict() for case in cases]}
    text = json.dumps(payload, indent=2, ensure_ascii=False, allow_nan=False) + "\n"
    output.mkdir(parents=True, exist_ok=False)
    (output / "evidence.json").write_text(text, encoding="utf-8")
