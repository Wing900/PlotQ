"""Regression checks for the handoff gate, using synthetic evidence only."""
import hashlib
import importlib.util
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
spec = importlib.util.spec_from_file_location("audit", HERE / "audit.py")
audit = importlib.util.module_from_spec(spec)
spec.loader.exec_module(audit)


class AuditGate(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory(dir=ROOT / "tmp", prefix="audit-fixture-")
        self.addCleanup(self.temp.cleanup)
        self.folder = Path(self.temp.name)

    def record(self, name, content):
        path = self.folder / name
        path.write_text(content, encoding="utf-8")
        return {"path": path.relative_to(ROOT).as_posix(), "sha256": hashlib.sha256(path.read_bytes()).hexdigest()}

    def valid(self):
        sources = [self.record("source.rs", "// synthetic source\n")]
        fp = hashlib.sha256(json.dumps(sources, sort_keys=True, separators=(",", ":")).encode()).hexdigest()
        evidence = self.record("log.txt", "synthetic evidence for gate regression only\n")
        images = self.record("images.json", json.dumps({"source_fingerprint": fp, "frames": 1, "semantic_failures": [], "negative_controls_detected": 1, "comparison_status": "REVIEW_REQUIRED"}))
        bench = self.record("bench.json", json.dumps({"source_fingerprint": fp, "rounds": 5, "samples_per_arm_per_round": 30, "gpu_exclusive": True, "raw_samples": [evidence], "workloads": {key: {arm: {"p50_ns": 100, "p95_ns": 200} for arm in ("baseline", "candidate")} for key in ("static", "view", "style", "data")}}))
        return {"schema": "gx-spike-handoff-v1", "task": "fill", "base_commit": "synthetic", "environment": {"fixture": True}, "algorithm_versions": ["fixture"], "limitations": ["synthetic, not a product result"], "source_manifest": sources,
                "todo": {key: {"state": "DONE", "evidence": [evidence]} for key in audit.COMMON | audit.SPECIFIC["fill"]},
                "commands": [{"stage": stage, "argv": ["fixture"], "cwd": ".", "exit_code": 0, "passed": 1, "failed": 0, "source_fingerprint": fp, "started_utc": "fixture-start", "finished_utc": "fixture-end", "log": evidence} for stage in ("fmt", "check", "clippy", "cpu-tests", "gpu-tests", "images", "bench")],
                "image_summary": images, "benchmark_summary": bench}

    def run_gate(self, manifest):
        path = self.folder / "handoff.json"
        path.write_text(json.dumps(manifest), encoding="utf-8")
        run = subprocess.run([sys.executable, str(HERE / "audit.py"), "--task", "fill", "--manifest", str(path)], capture_output=True, text=True)
        return run.returncode, json.loads(run.stdout)

    def test_complete_fixture_ready(self):
        code, result = self.run_gate(self.valid())
        self.assertEqual(code, 0, result)
        self.assertEqual(result["status"], "READY_FOR_REVIEW")

    def test_missing_todo_rejected(self):
        data = self.valid()
        del data["todo"]["concave"]
        code, result = self.run_gate(data)
        self.assertEqual(code, 1)
        self.assertIn("TODO concave incomplete", result["failures"])

    def test_source_edit_rejected(self):
        data = self.valid()
        (self.folder / "source.rs").write_text("// changed\n", encoding="utf-8")
        code, result = self.run_gate(data)
        self.assertEqual(code, 1)
        self.assertIn("source: hash mismatch", result["failures"])

    def test_failed_test_command_rejected(self):
        data = self.valid()
        data["commands"][3]["exit_code"] = 1
        code, result = self.run_gate(data)
        self.assertEqual(code, 1)
        self.assertTrue(any("command failed" in reason for reason in result["failures"]))

    def test_old_binary_source_rejected(self):
        data = self.valid()
        data["commands"][0]["source_fingerprint"] = "old"
        code, result = self.run_gate(data)
        self.assertEqual(code, 1)
        self.assertTrue(any("another source" in reason for reason in result["failures"]))


if __name__ == "__main__":
    unittest.main()
