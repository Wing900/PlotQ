"""Run C07 reference probes: python -m tools.c07_api_probe --output <new-dir>."""
import argparse
import hashlib
import os
from pathlib import Path
import sys
import tempfile

from .common import validate_environment, write_evidence


def expected_case_ids() -> set[str]:
    updates = {"updates." + name for name in (
        "copy_input", "getter_identity", "cached_original_mutation", "strided_input", "empty_nonfinite",
        "style_preserves_data", "callbacks", "animated", "deferred_shape_error")}
    shapes = {f"axes.shape.{r}x{c}.squeeze_{str(s).lower()}"
              for r, c in ((1, 1), (1, 3), (3, 1), (2, 2)) for s in (True, False)}
    shares = {f"axes.share.{x}.{y}" for x in ("none", "all", "row", "col", "true")
              for y in ("none", "all", "row", "col", "true")}
    lifecycle = {"axes." + name for name in ("ratios", "overlap", "resize", "delete_recreate", "clear", "two_figures", "outside")}
    draw = {"draw." + name for name in ("lazy_limits", "processed_data", "event", "stale", "rgba", "idle_agg", "metrics")}
    return updates | shapes | shares | lifecycle | draw


def run_probe(output: Path, *, collectors=None, environment_check=None) -> int:
    """Collect and persist facts; injectable callables serve negative-path tests."""
    try:
        if output.exists():
            raise FileExistsError(f"Refusing to reuse evidence directory: {output}")
        output.parent.mkdir(parents=True, exist_ok=True)
        with tempfile.TemporaryDirectory(prefix="c07-mpl-", dir=output.parent.resolve()) as config:
            old = {key: os.environ.get(key) for key in ("MPLBACKEND", "MPLCONFIGDIR")}
            os.environ.update(MPLBACKEND="Agg", MPLCONFIGDIR=config)
            try:
                environment = (environment_check or validate_environment)()
                # In a fresh CLI process the private config is in force before
                # importing Matplotlib, pyplot or any collector.
                if environment_check is None:
                    import matplotlib
                    environment["matplotlib_configdir"] = matplotlib.get_configdir()
                default_collectors = collectors is None
                if default_collectors:
                    from .updates import collect_updates
                    from .axes import collect_axes
                    from .draw import collect_draw
                    collectors = (collect_updates, collect_axes, collect_draw)
                cases = [case for collect in collectors for case in collect()]
                if default_collectors and (len(cases) != 56 or {case.case_id for case in cases} != expected_case_ids()):
                    raise ValueError("Official-reference catalog must contain exactly the 56 frozen case IDs")
                environment["probe_source_sha256"] = {
                    path.name: hashlib.sha256(path.read_bytes()).hexdigest()
                    for path in sorted(Path(__file__).parent.glob("*.py"))}
                write_evidence(output, environment, cases)
                failed = sum(not case.passed for case in cases)
                if failed:
                    print(f"FAIL: {failed}/{len(cases)} official-reference cases", file=sys.stderr)
                    return 1
                print(f"PASS: {len(cases)} official-reference cases; PlotQ binding NOT_IMPLEMENTED; {output / 'evidence.json'}")
                return 0
            finally:
                for key, value in old.items():
                    if value is None:
                        os.environ.pop(key, None)
                    else:
                        os.environ[key] = value
    except Exception as exc:
        print(f"C07 probe failed: {type(exc).__name__}: {exc}", file=sys.stderr)
        return 1


def main(argv=None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, required=True)
    return run_probe(parser.parse_args(argv).output)


if __name__ == "__main__":
    raise SystemExit(main())
