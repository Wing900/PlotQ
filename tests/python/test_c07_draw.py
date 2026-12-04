"""Draw contracts and evidence/CLI safety, without a PlotQ binding or GUI."""
import contextlib
import hashlib
import io
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

import matplotlib as mpl

from tools.c07_api_probe.common import CaseResult, ROOT, validate_environment, write_evidence
from tools.c07_api_probe.draw import collect_draw
from tools.c07_api_probe.__main__ import expected_case_ids, run_probe

EXPECTED_DRAW = {
    "draw.lazy_limits": {"pending_before": True, "resolved_after": True, "range_contains_data": True, "range_changed": True},
    "draw.processed_data": {"processed_matches": True, "stale_before": True, "stale_after": False},
    "draw.event": {"first_count": 1, "second_increment": 1, "correct_canvas": True, "correct_renderer": True, "disconnect_stops_notifications": True},
    "draw.stale": {"initially_clean": True, "style_marks_stale": True, "draw_clears": True},
    "draw.rgba": {"pixels_changed": True, "shape": [200, 200, 4], "dtype": "uint8"},
    "draw.idle_agg": {"sequential_calls": 2, "events": 2, "canvas_matches": True},
    "draw.metrics": {"points_match": True, "finite_nonzero_metrics": True, "larger_dpi_wider": True, "font_identity_recorded": True},
}


class DrawTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        validate_environment()
        cls.cases = collect_draw()

    def test_exact_observations(self):
        self.assertEqual(len(self.cases), 7)
        self.assertEqual({c.case_id for c in self.cases}, set(EXPECTED_DRAW))
        for case in self.cases:
            with self.subTest(case=case.case_id):
                self.assertEqual(case.expected, EXPECTED_DRAW[case.case_id])
                self.assertEqual(case.observed, EXPECTED_DRAW[case.case_id])
                self.assertTrue(case.passed)
        records = [case.as_dict() for case in self.cases]
        self.assertEqual(json.loads(json.dumps(records, allow_nan=False)), records)

    def test_font_identity(self):
        metrics = next(c.measurements for c in self.cases if c.case_id == "draw.metrics")
        font = Path(mpl.get_data_path()) / "fonts/ttf/DejaVuSans.ttf"
        self.assertEqual(metrics["font_sha256"], hashlib.sha256(font.read_bytes()).hexdigest())
        self.assertEqual(metrics["points_px"], [10.0, 20.0])


class EvidenceTests(unittest.TestCase):
    def test_expected_catalog(self):
        from tools.c07_api_probe.updates import collect_updates
        from tools.c07_api_probe.axes import collect_axes
        cases = collect_updates() + collect_axes() + collect_draw()
        self.assertEqual(len(cases), 56)
        self.assertEqual({c.case_id for c in cases}, expected_case_ids())

    def test_counts_are_computed(self):
        with tempfile.TemporaryDirectory() as tmp:
            output = Path(tmp) / "result"
            write_evidence(output, {}, [CaseResult("yes", {"a": 1}, {"a": 1}), CaseResult("no", {"a": 1}, {"a": 2})])
            data = json.loads((output / "evidence.json").read_text(encoding="utf-8"))
            self.assertEqual(data["counts"], {"total": 2, "passed": 1, "failed": 1, "skipped": 0})
            self.assertEqual(data["status"], "FAIL")
            self.assertEqual(data["gx_binding_status"], "NOT_IMPLEMENTED")
            self.assertEqual(data["evidence_kind"], "official_semantics_only")

    def test_invalid_evidence_rejected(self):
        for cases in ([], [CaseResult("same", {}, {}), CaseResult("same", {}, {})], [CaseResult("nan", {}, {}, {"bad": float("nan")})]):
            with self.subTest(cases=cases), tempfile.TemporaryDirectory() as tmp:
                path = Path(tmp) / "result"
                with self.assertRaises(ValueError):
                    write_evidence(path, {}, cases)
                self.assertFalse(path.exists())

    def test_existing_directory_untouched(self):
        with tempfile.TemporaryDirectory() as tmp:
            output = Path(tmp) / "result"
            output.mkdir()
            sentinel = output / "evidence.json"
            sentinel.write_bytes(b"original\x00evidence")
            calls = []
            def preflight():
                calls.append(True)
                return {}
            with contextlib.redirect_stderr(io.StringIO()):
                code = run_probe(output, environment_check=preflight)
            self.assertEqual(code, 1)
            self.assertEqual(calls, [])
            self.assertEqual(sentinel.read_bytes(), b"original\x00evidence")
            self.assertEqual(list(output.iterdir()), [sentinel])

    def test_preflight_failure_skips_collectors(self):
        called = []
        def reject():
            raise RuntimeError("mismatched baseline")
        with tempfile.TemporaryDirectory() as tmp, contextlib.redirect_stderr(io.StringIO()):
            path = Path(tmp) / "result"
            code = run_probe(path, collectors=(lambda: called.append(True),), environment_check=reject)
            self.assertEqual(code, 1)
            self.assertEqual(called, [])
            self.assertFalse(path.exists())

    def test_case_failure_and_exception_exit_one(self):
        bad = CaseResult("failed", {"a": 1}, {"a": 2})
        def crash():
            raise RuntimeError("collector crashed")
        for collector, expected_file in ((lambda: [bad], True), (crash, False)):
            with self.subTest(collector=collector), tempfile.TemporaryDirectory() as tmp, contextlib.redirect_stderr(io.StringIO()):
                path = Path(tmp) / "result"
                self.assertEqual(run_probe(path, collectors=(collector,), environment_check=lambda: {}), 1)
                self.assertEqual((path / "evidence.json").exists(), expected_file)

    def test_runner_restores_environment(self):
        before = dict(os.environ)
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "result"
            self.assertEqual(run_probe(path, collectors=(lambda: [CaseResult("ok", {}, {})],), environment_check=lambda: {}), 0)
        self.assertEqual(dict(os.environ), before)

    def test_fresh_process_cli_and_reuse(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "result"
            args = [sys.executable, "-m", "tools.c07_api_probe", "--output", str(path)]
            first = subprocess.run(args, cwd=ROOT, capture_output=True, text=True)
            self.assertEqual(first.returncode, 0, first.stdout + first.stderr)
            original = (path / "evidence.json").read_bytes()
            data = json.loads(original)
            self.assertEqual(data["counts"], {"total": 56, "passed": 56, "failed": 0, "skipped": 0})
            self.assertEqual({r["case_id"] for r in data["cases"]}, expected_case_ids())
            self.assertEqual(data["gx_binding_status"], "NOT_IMPLEMENTED")
            self.assertEqual(data["evidence_kind"], "official_semantics_only")
            self.assertEqual(data["environment"]["backend"].lower(), "agg")
            self.assertEqual(Path(data["environment"]["matplotlib_configdir"]).parent, path.parent)
            second = subprocess.run(args, cwd=ROOT, capture_output=True, text=True)
            self.assertEqual(second.returncode, 1)
            self.assertEqual((path / "evidence.json").read_bytes(), original)


if __name__ == "__main__":
    unittest.main()
