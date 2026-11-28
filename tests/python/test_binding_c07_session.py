"""Contracts against the actual compiled GX extension, never a Python stub."""
import importlib.machinery
import os
from pathlib import Path
import subprocess
import unittest

import numpy as np
from matplotlib_gx import _native


class NativeSessionTests(unittest.TestCase):
    def setUp(self):
        self.session = _native.LineSession()
        self.addCleanup(self.session.close)

    def test_module_is_compiled_under_extracted_artifact(self):
        artifact = Path(os.environ["GX_BINDING_ARTIFACT"]).resolve()
        module = Path(_native.__file__).resolve()
        self.assertTrue(module.is_relative_to(artifact))
        self.assertTrue(any(str(module).endswith(s) for s in importlib.machinery.EXTENSION_SUFFIXES))
        self.assertEqual(_native.LineSession.__module__, "matplotlib_gx._native")

    def test_roundtrip_and_both_sides_are_owned(self):
        xy = np.array([[1., 2.], [3., 4.]])
        line = self.session.create_line(xy)
        xy[:] = 99
        actual = self.session.snapshot(line)
        np.testing.assert_array_equal(actual, [[1, 2], [3, 4]])
        self.assertEqual(actual.dtype, np.dtype("float64"))
        actual[:] = -1
        np.testing.assert_array_equal(self.session.snapshot(line), [[1, 2], [3, 4]])
        self.assertEqual(self.session.info(line)["revision"], 0)
        self.assertEqual(self.session.stats()["accepted_data_bytes"], 32)

    def test_readonly_and_noncontiguous_views_follow_logical_rows(self):
        base = np.arange(48, dtype=np.float64).reshape(8, 6)
        for xy in (base[:, ::3], base[::-1, ::-3], base[::2, 1:3]):
            with self.subTest(strides=xy.strides):
                xy.setflags(write=False)
                line = self.session.create_line(xy)
                np.testing.assert_array_equal(self.session.snapshot(line), xy)
                self.session.remove_line(line)

    def test_empty_singleton_nan_and_infinity(self):
        for xy in (np.empty((0, 2)), np.array([[1., 2.]]),
                   np.array([[np.nan, 1.], [np.inf, -np.inf]])):
            with self.subTest(shape=xy.shape):
                line = self.session.create_line(xy)
                np.testing.assert_array_equal(self.session.snapshot(line), xy)
                self.assertEqual(self.session.snapshot(line).shape, xy.shape)

    def test_wrong_dtype_rank_endian_and_columns_are_rejected(self):
        for xy, error in (
            (np.zeros((2, 2), dtype=np.int64), TypeError),
            (np.zeros((2, 2), dtype=np.float32), TypeError),
            (np.zeros((2, 2), dtype=object), TypeError),
            (np.zeros((2, 2), dtype=">f8"), TypeError),
            (np.zeros(4), TypeError),
            (np.zeros((2, 2, 1)), TypeError),
            ([[1., 2.]], TypeError),
            (np.zeros((2, 3)), ValueError),
            (np.zeros((2, 0)), ValueError),
        ):
            with self.subTest(dtype=getattr(xy, "dtype", None), shape=getattr(xy, "shape", None)):
                before = self.session.stats()
                with self.assertRaises(error):
                    self.session.create_line(xy)
                self.assertEqual(self.session.stats(), before)

    def test_style_and_noop_do_not_copy_coordinate_payload(self):
        line = self.session.create_line(np.ones((3, 2)))
        info = self.session.update_line(line, 0, color=(.1, .2, .3, .4), width_points=4., visible=False)
        self.assertEqual((info["revision"], info["data_revision"], info["style_revision"]), (1, 0, 1))
        self.assertFalse(info["visible"])
        self.assertEqual(info["width_points"], 4.)
        np.testing.assert_allclose(info["color"], (.1, .2, .3, .4))
        self.assertEqual(self.session.stats()["accepted_data_bytes"], 48)
        self.assertEqual(self.session.update_line(line, 1), info)
        self.assertEqual(self.session.update_line(line, 1, width_points=4.), info)

    def test_replacing_identical_data_is_an_explicit_data_update(self):
        xy = np.ones((2, 2))
        line = self.session.create_line(xy)
        info = self.session.update_line(line, 0, xy=xy)
        self.assertEqual((info["revision"], info["data_revision"], info["style_revision"]), (1, 1, 0))
        self.assertEqual(self.session.stats()["accepted_data_bytes"], 64)

    def test_bad_or_stale_combined_update_leaves_committed_state(self):
        line = self.session.create_line(np.ones((2, 2)))
        before = self.session.info(line)
        counters = self.session.stats()
        for kwargs in ({"width_points": -1.}, {"color": (1.000000001, 0., 0., 1.)},
                       {"color": (np.nan, 0., 0., 1.)}, {"width_points": np.inf}):
            with self.subTest(kwargs=kwargs):
                with self.assertRaises(ValueError):
                    self.session.update_line(line, 0, xy=np.zeros((4, 2)), **kwargs)
                self.assertEqual(self.session.info(line), before)
                self.assertEqual(self.session.stats(), counters)
                np.testing.assert_array_equal(self.session.snapshot(line), np.ones((2, 2)))
        self.session.update_line(line, 0, visible=False)
        with self.assertRaises(ValueError):
            self.session.update_line(line, 0, xy=np.zeros((4, 2)))
        self.assertEqual(self.session.info(line)["revision"], 1)
        self.assertEqual(self.session.stats(), counters)

    def test_opt_in_budgets_and_none_defaults(self):
        limited = _native.LineSession(max_lines=1, max_points=2)
        self.addCleanup(limited.close)
        line = limited.create_line(np.ones((2, 2)))
        before = limited.stats()
        with self.assertRaises(ValueError):
            limited.create_line(np.empty((0, 2)))
        with self.assertRaises(ValueError):
            limited.update_line(line, 0, xy=np.ones((3, 2)))
        self.assertEqual(limited.stats(), before)
        limited.update_line(line, 0, xy=np.zeros((2, 2)))
        for _ in range(1025):
            self.session.create_line(np.empty((0, 2)))
        self.assertEqual(self.session.stats()["live_lines"], 1025)
        zero = _native.LineSession(max_lines=0, max_points=0)
        self.addCleanup(zero.close)
        with self.assertRaises(ValueError):
            zero.create_line(np.empty((0, 2)))

    def test_unknown_id_negative_and_oversized_integers(self):
        for operation in (self.session.info, self.session.snapshot):
            with self.assertRaises(KeyError):
                operation(99)
            for value in (-1, 1 << 64):
                with self.assertRaises(OverflowError):
                    operation(value)
        with self.assertRaises(KeyError):
            self.session.update_line(99, 0)
        for budget in (-1, 1 << 128):
            with self.assertRaises(OverflowError):
                _native.LineSession(max_lines=budget)

    def test_remove_never_reuses_ids_and_repeated_lifecycle_is_bounded(self):
        previous = -1
        for _ in range(40):
            line = self.session.create_line(np.ones((4, 2)))
            self.assertGreater(line, previous)
            previous = line
            self.assertTrue(self.session.remove_line(line))
            self.assertFalse(self.session.remove_line(line))
            self.assertEqual(self.session.stats()["live_lines"], 0)
            self.assertEqual(self.session.stats()["live_points"], 0)
        self.assertEqual(self.session.stats()["accepted_data_bytes"], 40 * 64)

    def test_sessions_are_independent(self):
        other = _native.LineSession()
        self.addCleanup(other.close)
        a = self.session.create_line(np.ones((2, 2)))
        b = other.create_line(np.zeros((2, 2)))
        self.session.remove_line(a)
        np.testing.assert_array_equal(other.snapshot(b), np.zeros((2, 2)))

    def test_closed_session_refuses_everything_except_stats_and_close(self):
        line = self.session.create_line(np.ones((2, 2)))
        self.session.close()
        before = self.session.stats()
        self.assertEqual(before, {"closed": True, "live_lines": 0, "live_points": 0, "accepted_data_bytes": 32})
        self.session.close()
        self.assertEqual(self.session.stats(), before)
        for call in (lambda: self.session.info(line), lambda: self.session.snapshot(line),
                     lambda: self.session.create_line(np.empty((0, 2))),
                     lambda: self.session.update_line(line, 0), lambda: self.session.remove_line(line)):
            with self.assertRaises(RuntimeError):
                call()

    def test_missing_numpy_returns_import_error_without_native_panic(self):
        root = Path(__file__).resolve().parents[2]
        python = root / ".venv-gx-build/Scripts/python.exe"
        env = os.environ.copy()
        env["PYTHONPATH"] = os.environ["GX_BINDING_ARTIFACT"]
        env["PYTHONNOUSERSITE"] = "1"
        code = """
import importlib.util
assert importlib.util.find_spec('numpy') is None
try:
    import matplotlib_gx._native
except ImportError as error:
    assert 'numpy' in str(error), str(error)
    print('EXPECTED_NUMPY_IMPORT_ERROR')
else:
    raise AssertionError('native import unexpectedly succeeded without numpy')
"""
        result = subprocess.run([str(python), "-c", code], cwd=root, env=env,
                                capture_output=True, text=True, timeout=30)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn("EXPECTED_NUMPY_IMPORT_ERROR", result.stdout)
        self.assertNotIn("PanicException", result.stderr)


if __name__ == "__main__":
    unittest.main()
