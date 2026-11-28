"""Official Line2D synchronization against the real compiled CPU session."""
import gc
import unittest
import weakref

from matplotlib.colors import to_rgba
from matplotlib.lines import Line2D
import numpy as np

from matplotlib_gx import _native
from matplotlib_gx.frontend.artists.line2d import _LineAdapter


class LineAdapterTests(unittest.TestCase):
    def setUp(self):
        self.session = _native.LineSession()
        self.addCleanup(self.session.close)

    def adapter(self, line=None):
        line = Line2D([0, 1], [1, 2]) if line is None else line
        adapter = _LineAdapter(line, self.session)
        self.addCleanup(adapter.close)
        return line, adapter

    def test_standard_getters_and_original_objects_remain_unchanged(self):
        line, adapter = self.adapter()
        original = line.get_xdata()
        original_type = type(original)
        line_id = adapter.sync()
        self.assertIs(line.get_xdata(), original)
        self.assertIs(type(line.get_xdata()), original_type)
        np.testing.assert_array_equal(self.session.snapshot(line_id), [[0, 1], [1, 2]])

    def test_set_data_changes_path_but_preserves_native_identity(self):
        line, adapter = self.adapter()
        line_id = adapter.sync()
        old_path = line.get_path()
        line.set_data([2, 3, 4], [5, 6, 7])
        self.assertIsNot(line.get_path(), old_path)
        self.assertEqual(adapter.sync(), line_id)
        info = self.session.info(line_id)
        self.assertEqual((info["revision"], info["data_revision"], info["style_revision"]), (1, 1, 0))
        np.testing.assert_array_equal(self.session.snapshot(line_id), [[2, 5], [3, 6], [4, 7]])

    def test_style_updates_keep_path_and_do_not_recopy_points(self):
        line, adapter = self.adapter()
        line_id = adapter.sync()
        path = line.get_path()
        accepted = self.session.stats()["accepted_data_bytes"]
        for setter, value in ((line.set_color, "red"), (line.set_linewidth, 4.),
                              (line.set_visible, False), (line.set_alpha, .25)):
            setter(value)
            adapter.sync()
            self.assertIs(line.get_path(), path)
            self.assertEqual(self.session.info(line_id)["data_revision"], 0)
            self.assertEqual(self.session.stats()["accepted_data_bytes"], accepted)
        info = self.session.info(line_id)
        np.testing.assert_allclose(info["color"], to_rgba("red", alpha=.25))
        self.assertFalse(info["visible"])
        self.assertEqual(info["width_points"], 4.)

    def test_repeated_sync_is_noop(self):
        _, adapter = self.adapter()
        line_id = adapter.sync()
        info, stats = self.session.info(line_id), self.session.stats()
        for _ in range(4):
            self.assertEqual(adapter.sync(), line_id)
        self.assertEqual(self.session.info(line_id), info)
        self.assertEqual(self.session.stats(), stats)

    def test_old_path_is_strongly_retained_until_successful_sync(self):
        line, adapter = self.adapter()
        adapter.sync()
        previous = weakref.ref(line.get_path())
        line.set_data([2, 3], [4, 5])
        line.get_path()
        gc.collect()
        self.assertIsNotNone(previous())
        adapter.sync()
        gc.collect()
        self.assertIsNone(previous())

    def test_input_and_getter_mutation_follow_official_recache(self):
        x = np.array([0., 1.])
        line, adapter = self.adapter(Line2D(x, [1, 2]))
        line_id = adapter.sync()
        x[0] = 99
        adapter.sync()
        self.assertEqual(self.session.snapshot(line_id)[0, 0], 0)
        original = line.get_xdata()
        original[0] = 9
        adapter.sync()
        self.assertIs(line.get_xdata(), original)
        self.assertEqual(self.session.snapshot(line_id)[0, 0], 0)
        line.recache_always()
        adapter.sync()
        self.assertEqual(self.session.snapshot(line_id)[0, 0], 9)
        self.assertEqual(self.session.info(line_id)["data_revision"], 1)

    def test_mismatched_setter_succeeds_then_sync_refuses_without_native_mutation(self):
        line, adapter = self.adapter()
        line_id = adapter.sync()
        before, stats = self.session.info(line_id), self.session.stats()
        line.set_data([0, 1], [2, 3, 4])
        with self.assertRaises(ValueError):
            adapter.sync()
        self.assertEqual(self.session.info(line_id), before)
        self.assertEqual(self.session.stats(), stats)
        line.set_data([0, 1, 2], [2, 3, 4])
        adapter.sync()
        self.assertEqual(self.session.info(line_id)["point_count"], 3)

    def test_bad_style_plus_changed_data_keeps_previous_native_state_until_fixed(self):
        line, adapter = self.adapter()
        line_id = adapter.sync()
        before, stats = self.session.info(line_id), self.session.stats()
        line.set_data([2, 3, 4], [5, 6, 7])
        line.set_linewidth(-1)
        with self.assertRaises(ValueError):
            adapter.sync()
        self.assertEqual(self.session.info(line_id), before)
        self.assertEqual(self.session.stats(), stats)
        line.set_linewidth(2)
        adapter.sync()
        self.assertEqual(self.session.info(line_id)["point_count"], 3)
        self.assertEqual(self.session.stats()["accepted_data_bytes"], 32 + 48)

    def test_unsupported_profiles_fail_before_native_creation(self):
        for kwargs in ({"linestyle": "--"}, {"marker": "o"}, {"drawstyle": "steps-pre"}):
            with self.subTest(kwargs=kwargs):
                _, adapter = self.adapter(Line2D([0, 1], [1, 2], **kwargs))
                with self.assertRaises(ValueError):
                    adapter.sync()
                self.assertEqual(self.session.stats()["live_lines"], 0)
        class CustomLine(Line2D):
            pass
        with self.assertRaises(TypeError):
            _LineAdapter(CustomLine([0, 1], [1, 2]), self.session)
        with self.assertRaises(TypeError):
            _LineAdapter(object(), self.session)

    def test_no_line_style_is_hidden_without_changing_public_visibility(self):
        line, adapter = self.adapter(Line2D([0, 1], [1, 2], linestyle="None"))
        line_id = adapter.sync()
        self.assertTrue(line.get_visible())
        self.assertFalse(self.session.info(line_id)["visible"])
        line.set_linestyle("-")
        adapter.sync()
        self.assertTrue(self.session.info(line_id)["visible"])
        self.assertEqual(self.session.info(line_id)["data_revision"], 0)

    def test_multiple_adapters_and_sessions_remain_isolated(self):
        _, a = self.adapter()
        _, b = self.adapter(Line2D([3, 4], [5, 6]))
        old, retained = a.sync(), b.sync()
        self.assertNotEqual(old, retained)
        a.close()
        _, new = self.adapter()
        self.assertNotEqual(new.sync(), old)
        np.testing.assert_array_equal(self.session.snapshot(retained), [[3, 5], [4, 6]])
        other = _native.LineSession()
        self.addCleanup(other.close)
        other_adapter = _LineAdapter(Line2D([7, 8], [9, 10]), other)
        self.addCleanup(other_adapter.close)
        other_id = other_adapter.sync()
        self.session.close()
        np.testing.assert_array_equal(other.snapshot(other_id), [[7, 9], [8, 10]])

    def test_close_drops_artist_and_does_not_recreate_native_data(self):
        line, adapter = self.adapter()
        line_id = adapter.sync()
        reference = weakref.ref(line)
        del line
        self.assertIsNotNone(reference())
        adapter.close()
        adapter.close()
        gc.collect()
        self.assertIsNone(reference())
        self.assertEqual(self.session.stats()["live_lines"], 0)
        with self.assertRaises(RuntimeError):
            adapter.sync()
        with self.assertRaises(KeyError):
            self.session.info(line_id)

    def test_closed_session_and_external_remove_do_not_silently_recreate(self):
        _, adapter = self.adapter()
        line_id = adapter.sync()
        self.session.remove_line(line_id)
        with self.assertRaises(KeyError):
            adapter.sync()
        self.assertEqual(self.session.stats()["live_lines"], 0)
        self.session.close()
        with self.assertRaises(RuntimeError):
            adapter.sync()
        adapter.close()

    def test_external_commit_is_a_conflict_even_when_sync_would_be_noop(self):
        _, adapter = self.adapter()
        line_id = adapter.sync()
        self.session.update_line(line_id, 0, width_points=8)
        with self.assertRaises(ValueError):
            adapter.sync()
        self.assertEqual(self.session.info(line_id)["width_points"], 8)


if __name__ == "__main__":
    unittest.main()
