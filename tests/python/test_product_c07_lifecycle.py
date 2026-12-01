"""First-profile boundaries on a real GPU wheel; no hidden fallback."""
import gc
import weakref
import unittest
import numpy as np
import matplotlib
matplotlib.use('module://matplotlib_gx.frontend.backend', force=True)
from matplotlib import pyplot as plt


class LineBackendBoundaries(unittest.TestCase):
    def tearDown(self):
        plt.close('all')

    def test_few_labels_long_text_and_changed_content_do_not_hit_fixed_capacity(self):
        fig, ax = plt.subplots(figsize=(6, 3))
        ax.set_axis_off()
        title = ax.set_title('Python -> Rust -> GPU | First drawing closure')
        for text in ('Python -> Rust -> GPU | First drawing closure',
                     'abcdefghijklmnopqrstuvwxyz 0123456789',
                     'ABCDEFGHIJKLMNOPQRSTUVWXYZ !?+-', 'short',
                     'More glyphs: ' + 'wide text ' * 12):
            title.set_text(text)
            fig.canvas.draw()
            image = fig.canvas.buffer_rgba()
            self.assertGreater(np.count_nonzero(image[:, :, :3] < 220), 20)
        self.assertEqual(fig.canvas._gx_renderer.stats()['frame_count'], 5)

    def test_hidden_bad_line_and_unsupported_content_are_not_validated(self):
        fig, ax = plt.subplots()
        line, = ax.plot([0, 1], [0, 1])
        fig.canvas.draw()
        line.set_visible(False)
        line.set_data([0, 1, 2], [0, 1])
        line.set_marker('+')
        annotation = ax.annotate('hidden annotation', (.5, .5))
        annotation.set_visible(False)
        fig.canvas.draw()
        line.set_visible(True)
        with self.assertRaises((ValueError, NotImplementedError)):
            fig.canvas.draw()

    def test_hide_show_preserves_native_identity_without_another_coordinate_copy(self):
        fig, ax = plt.subplots()
        line, = ax.plot([0, 1], [0, 1])
        fig.canvas.draw()
        adapter = fig.canvas._gx_adapters[line]
        before = fig.canvas._gx_session.stats()['accepted_data_bytes']
        line.set_visible(False)
        fig.canvas.draw()
        self.assertIs(fig.canvas._gx_adapters.get(line), adapter)
        line.set_visible(True)
        fig.canvas.draw()
        self.assertIs(fig.canvas._gx_adapters[line], adapter)
        self.assertEqual(fig.canvas._gx_session.stats()['accepted_data_bytes'], before)

    def test_animated_line_omitted_and_invisible_figure_submits_nothing(self):
        fig, ax = plt.subplots()
        line, = ax.plot([0, 1], [0, 1], color='red')
        line.set_animated(True)
        line.set_marker('+')
        events = []
        fig.canvas.mpl_connect('draw_event', events.append)
        fig.canvas.draw()
        self.assertEqual(fig.canvas._gx_session.stats()['live_lines'], 0)
        frames = fig.canvas._gx_renderer.stats()['frame_count']
        fig.set_visible(False)
        fig.canvas.draw()
        self.assertEqual(fig.canvas._gx_renderer.stats()['frame_count'], frames)
        self.assertEqual(len(events), 1)

    def test_bad_data_preserves_pixels_and_resize_error_invalidates_old_target(self):
        fig, ax = plt.subplots(figsize=(3, 2), dpi=100)
        line, = ax.plot([0, 1], [0, 1])
        fig.canvas.draw()
        old = fig.canvas.buffer_rgba()
        line.set_data([0, 1, 2], [0, 1])
        with self.assertRaises(ValueError):
            fig.canvas.draw()
        np.testing.assert_array_equal(old, fig.canvas.buffer_rgba())
        fig.set_size_inches(4, 2)
        with self.assertRaises(ValueError):
            fig.canvas.draw()
        with self.assertRaises(RuntimeError):
            fig.canvas.buffer_rgba()
        line.set_data([0, 1], [1, 0])
        fig.canvas.draw()
        self.assertEqual(fig.canvas.buffer_rgba().shape, (200, 400, 4))

    def test_remove_clear_close_drop_runtime_references_and_emit_close_once(self):
        fig, ax = plt.subplots()
        line, = ax.plot([0, 1], [0, 1])
        fig.canvas.draw()
        ref = weakref.ref(line)
        line.remove()
        del line
        fig.canvas.draw()
        gc.collect()
        self.assertIsNone(ref())
        self.assertEqual(fig.canvas._gx_session.stats()['live_lines'], 0)
        ax.plot([0, 1], [1, 0])
        fig.canvas.draw()
        ax.clear()
        fig.canvas.draw()
        self.assertEqual(fig.canvas._gx_session.stats()['live_lines'], 0)
        ax.plot([0, 1], [0, 1])
        fig.canvas.draw()
        fig.clear()
        fig.canvas.draw()
        self.assertEqual(fig.canvas._gx_session.stats()['live_lines'], 0)
        events = []
        fig.canvas.mpl_connect('close_event', events.append)
        fig.canvas.close()
        fig.canvas.close()
        self.assertEqual(len(events), 1)
        self.assertTrue(fig.canvas._gx_renderer.stats()['closed'])
        self.assertEqual(fig.canvas._gx_adapters, {})
        with self.assertRaises(RuntimeError):
            fig.canvas.draw()

    def test_close_callback_exception_still_releases_resources(self):
        fig, ax = plt.subplots()
        ax.plot([0, 1], [0, 1])
        fig.canvas.draw()
        fig.canvas.callbacks.exception_handler = None
        def fail(event):
            raise RuntimeError('close callback failed')
        fig.canvas.mpl_connect('close_event', fail)
        with self.assertRaisesRegex(RuntimeError, 'close callback failed'):
            fig.canvas.close()
        self.assertTrue(fig.canvas._gx_renderer.stats()['closed'])
        self.assertTrue(fig.canvas._gx_session.stats()['closed'])
        fig.canvas.close()

    def test_repeated_draws_do_not_read_back_and_idle_callback_does_not_reenter(self):
        fig, ax = plt.subplots()
        line, = ax.plot([0, 1], [0, 1])
        for _ in range(40):
            fig.canvas.draw()
        self.assertEqual(fig.canvas._gx_renderer.stats()['frame_count'], 40)
        self.assertEqual(fig.canvas._gx_renderer.stats()['readback_count'], 0)
        events = []
        def mutate(event):
            events.append(event)
            line.set_ydata([1, 0])
            fig.canvas.draw_idle()
        token = fig.canvas.mpl_connect('draw_event', mutate)
        fig.canvas.draw_idle()
        self.assertEqual(len(events), 1)
        self.assertTrue(fig.stale)
        self.assertEqual(fig.canvas._gx_renderer.stats()['frame_count'], 41)
        fig.canvas.mpl_disconnect(token)
        fig.canvas.draw_idle()
        self.assertEqual(fig.canvas._gx_renderer.stats()['frame_count'], 42)
        self.assertFalse(fig.stale)

    def test_draw_callback_exception_commits_pixels_but_does_not_poison_guard(self):
        fig, ax = plt.subplots()
        ax.plot([0, 1], [0, 1])
        fig.canvas.callbacks.exception_handler = None
        def fail(event):
            raise RuntimeError('draw callback failed')
        token = fig.canvas.mpl_connect('draw_event', fail)
        with self.assertRaisesRegex(RuntimeError, 'draw callback failed'):
            fig.canvas.draw()
        self.assertTrue(fig.canvas._gx_renderer.stats()['has_valid_frame'])
        self.assertEqual(fig.canvas._gx_renderer.stats()['frame_count'], 1)
        fig.canvas.buffer_rgba()
        fig.canvas.mpl_disconnect(token)
        fig.canvas.draw_idle()
        self.assertEqual(fig.canvas._gx_renderer.stats()['frame_count'], 2)


if __name__ == '__main__':
    unittest.main(verbosity=2)
