"""Archive security/anti-overwrite contracts, not native execution evidence."""
from contextlib import redirect_stdout
import io
from pathlib import Path
import stat
import tempfile
import unittest
from unittest.mock import patch
import zipfile

from tools.c07_binding_check import TAG, run_check, unpack_wheel


class WheelRunnerTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.wheel = self.root / f"matplotlib_gx-0.1.0-{TAG}.whl"
        self.output = self.root / "fresh"

    def make_wheel(self, extra=None, tag=TAG):
        with zipfile.ZipFile(self.wheel, "w") as archive:
            archive.writestr("matplotlib_gx/__init__.py", "")
            # A fixture only for unpack validation; native tests import a real wheel.
            archive.writestr("matplotlib_gx/_native.cp312-win_amd64.pyd", b"fixture")
            archive.writestr("matplotlib_gx-0.1.0.dist-info/WHEEL", f"Wheel-Version: 1.0\nTag: {tag}\n")
            if extra:
                archive.writestr(*extra)

    def test_extracts_into_new_directory_and_records_hashes(self):
        self.make_wheel()
        evidence = unpack_wheel(self.wheel, self.output)
        self.assertEqual(evidence["tag"], TAG)
        self.assertEqual(len(evidence["wheel_sha256"]), 64)
        self.assertEqual(len(evidence["native_sha256"]), 64)
        self.assertTrue((Path(evidence["artifact"]) / evidence["native"]).is_file())
        with self.assertRaises(FileExistsError):
            unpack_wheel(self.wheel, self.output)

    def test_rejects_traversal_windows_paths_and_case_duplicates_before_writing(self):
        for name in ("../escape.py", "/absolute.py", "C:/drive.py", "x\\..\\bad.py",
                     "matplotlib_gx/__INIT__.py"):
            with self.subTest(name=name):
                self.make_wheel((name, b"bad"))
                with self.assertRaises(ValueError):
                    unpack_wheel(self.wheel, self.output)
                self.assertFalse(self.output.exists())
        self.assertFalse((self.root / "escape.py").exists())

    def test_rejects_symlinks_before_writing(self):
        link = zipfile.ZipInfo("matplotlib_gx/link")
        link.create_system = 3
        link.external_attr = (stat.S_IFLNK | 0o777) << 16
        self.make_wheel((link, "../../outside"))
        with self.assertRaises(ValueError):
            unpack_wheel(self.wheel, self.output)
        self.assertFalse(self.output.exists())

    def test_rejects_bad_platform_metadata(self):
        self.make_wheel(tag="cp311-cp311-win_amd64")
        with self.assertRaises(ValueError):
            unpack_wheel(self.wheel, self.output)
        self.assertFalse(self.output.exists())

    def test_child_test_failure_is_recorded_and_returned(self):
        self.make_wheel()
        result = type("Result", (), {"stdout": "", "stderr": "FAILED (errors=1)\n", "returncode": 1})()
        with patch("tools.c07_binding_check.subprocess.run", return_value=result), \
             patch("tools.c07_binding_check.subprocess.check_output", return_value="fixture\n"), \
             redirect_stdout(io.StringIO()):
            self.assertEqual(run_check(self.wheel, self.output), 1)
        self.assertIn('"returncode": 1', (self.output / "evidence.json").read_text(encoding="utf-8"))

    def test_child_skips_are_not_accepted_as_success(self):
        self.make_wheel()
        result = type("Result", (), {"stdout": "", "stderr": "OK (skipped=1)\n", "returncode": 0})()
        with patch("tools.c07_binding_check.subprocess.run", return_value=result), \
             patch("tools.c07_binding_check.subprocess.check_output", return_value="fixture\n"), \
             redirect_stdout(io.StringIO()):
            self.assertEqual(run_check(self.wheel, self.output), 1)

    def test_zero_tests_cannot_pass_required_extension_gate(self):
        self.make_wheel()
        result = type("Result", (), {"stdout": "", "stderr": "Ran 0 tests in 0.000s\n\nOK\n", "returncode": 0})()
        with patch("tools.c07_binding_check.subprocess.run", return_value=result), \
             patch("tools.c07_binding_check.subprocess.check_output", return_value="fixture\n"), \
             redirect_stdout(io.StringIO()):
            self.assertEqual(run_check(self.wheel, self.output), 1)
    def test_collection_gate_rejects_omitted_catalog_despite_success_count(self):
        self.make_wheel()
        log = ('test (test_collection_c07_boundary.CollectionBoundaryContracts.'
               'test_module_is_compiled_under_extracted_artifact) ... ok\n'
               'Ran 15 tests in 0.001s\n\nOK\n')
        result = type('Result', (), {'stdout': '', 'stderr': log, 'returncode': 0})()
        with patch('tools.c07_binding_check.subprocess.run', return_value=result) as child, \
             patch('tools.c07_binding_check.subprocess.check_output', return_value='fixture\n'), \
             redirect_stdout(io.StringIO()):
            self.assertEqual(run_check(self.wheel, self.output, collections=True), 1)
        self.assertIn('test_collection_c07_*.py', child.call_args.args[0])
        self.assertIn('"catalog": "collections"',
                      (self.output / 'evidence.json').read_text(encoding='utf-8'))


if __name__ == "__main__":
    unittest.main()
