"""Input acknowledgement follows actual GPU submission, including reentrant decode."""
import hashlib
from pathlib import Path
import unittest

import numpy as np
from matplotlib import font_manager
from matplotlib_gx import _native


class CallbackFloat:
    def __init__(self, callback, value=0.):
        self.callback = callback
        self.value = value
        self.calls = 0

    def __float__(self):
        self.calls += 1
        self.callback()
        return self.value


class FrameInputAcceptance(unittest.TestCase):
    def setUp(self):
        self.session = _native.NativeFigureSession()
        self.lines = _native.LineSession()
        self.renderer = _native.FigureRenderer(self.lines, self.session)
        font = font_manager.findfont(font_manager.FontProperties(family='DejaVu Sans'))
        self.renderer.configure_target(128, 64, 100., (255,) * 4, font,
                                       hashlib.sha256(Path(font).read_bytes()).hexdigest())

    def tearDown(self):
        self.renderer.close()
        self.lines.close()
        self.session.close()

    def revision(self):
        return self.session.identity()['input_revision']

    def frame(self, live, visible, *, x=0., items=None, empty=()):
        identity = self.renderer.composition_identity()
        return dict(composition=dict(
            schema_version=1, owner=identity['owner'],
            target_generation=identity['target_generation'],
            revision=identity['accepted_revision'] + 1,
            background=(255,) * 4, dpi=100.,
            live=[dict(id=v, kind='cartesian2d') for v in live],
            views=[dict(id=v, kind='cartesian2d',
                        viewport=(x, 0., 0. if v in empty else 128., 64.),
                        clip=(0., 0., 128., 64.), items=[] if items is None else items)
                   for v in visible],
            order=[dict(view=v) for v in visible], decorations=[]))

    def draw(self, description):
        receipt = self.renderer.draw_composition(self.lines, description)
        self.assertTrue(receipt['submitted'])
        self.assertEqual(receipt['submissions'], 1)
        self.assertEqual(receipt['accepted_input_revision'],
                         self.session.identity()['accepted_input_revision'])
        return receipt

    def test_visible_hidden_empty_and_reappearance(self):
        a, b, c = self.session.allocate_views(['cartesian2d'] * 3)
        before = self.session.input_status(a)
        receipt = self.draw(self.frame([a, b, c], [a, c], empty=[c]))
        self.assertEqual(receipt['accepted_input_revision'], self.revision())
        self.assertEqual(self.session.input_status(a)['pending'],
                         [d for d in before['pending'] if d != 'structure'])
        self.assertEqual(self.session.input_status(b), before)
        self.assertEqual(self.session.input_status(c), before)
        self.draw(self.frame([a, b, c], [a, b, c]))
        for view in (a, b, c):
            pending = self.session.input_status(view)['pending']
            self.assertNotIn('structure', pending)
            # No solver has consumed these declarations; do not acknowledge them.
            self.assertEqual(set(pending), set(before['pending']) - {'structure'})

    def test_reentrant_data_update_remains_pending(self):
        view, = self.session.allocate_views(['cartesian2d'])
        captured = self.revision()
        def update():
            self.session.update_range_data(self.revision(), [dict(
                view=view, coordinate='x', values=np.array([-3., 7.]), sticky=[])])
        x = CallbackFloat(update)
        receipt = self.draw(self.frame([view], [view], x=x))
        self.assertEqual(x.calls, 1)
        self.assertEqual(receipt['accepted_input_revision'], captured)
        self.assertEqual(self.revision(), captured + 1)
        status = self.session.input_status(view)
        self.assertEqual(status['revisions']['data'], captured + 1)
        self.assertIn('data', status['pending'])
        self.assertNotIn('structure', status['pending'])

    def test_retired_visible_or_hidden_identity_refuses_before_submit(self):
        for retire_visible in (True, False):
            with self.subTest(retire_visible=retire_visible):
                visible, hidden = self.session.allocate_views(['cartesian2d'] * 2)
                self.draw(self.frame([visible, hidden], [visible]))
                pixels = self.renderer.readback_rgba()
                accepted = self.session.identity()['accepted_input_revision']
                count = self.renderer.stats()['frame_count']
                retired = visible if retire_visible else hidden
                replacement = []
                def replace():
                    replacement.extend(self.session.transition_views([retired], ['cartesian2d']))
                x = CallbackFloat(replace)
                with self.assertRaises(ValueError):
                    self.renderer.draw_composition(self.lines,
                        self.frame([visible, hidden], [visible], x=x))
                self.assertEqual(x.calls, 1)
                self.assertEqual(self.renderer.stats()['frame_count'], count)
                self.assertEqual(self.session.identity()['accepted_input_revision'], accepted)
                np.testing.assert_array_equal(self.renderer.readback_rgba(), pixels)
                new, = replacement
                self.assertEqual(new[1], retired[1])
                self.assertGreater(new[2], retired[2])
                self.assertIn('structure', self.session.input_status(new)['pending'])
                with self.assertRaises(ValueError):
                    self.session.input_status(retired)
                remaining = hidden if retire_visible else visible
                self.draw(self.frame([remaining, new], [remaining, new]))
                self.assertNotIn('structure', self.session.input_status(new)['pending'])

    def test_bad_frame_retains_pixels_and_pending_state_then_recovers(self):
        old, = self.session.allocate_views(['cartesian2d'])
        self.draw(self.frame([old], [old]))
        view, = self.session.allocate_views(['cartesian2d'])
        pending = self.session.input_status(view)
        identity = self.session.identity()
        count = self.renderer.stats()['frame_count']
        pixels = self.renderer.readback_rgba()
        with self.assertRaises((ValueError, RuntimeError)):
            self.renderer.draw_composition(self.lines, self.frame([old, view], [view], items=[
                dict(kind='rect', bounds=[0., 0., float('nan'), 64.], color=[1., 0., 0., 1.])]))
        self.assertEqual(self.session.identity(), identity)
        self.assertEqual(self.session.input_status(view), pending)
        self.assertEqual(self.renderer.stats()['frame_count'], count)
        np.testing.assert_array_equal(self.renderer.readback_rgba(), pixels)
        self.draw(self.frame([old, view], [view], items=[
            dict(kind='rect', bounds=[0., 0., 128., 64.], color=[1., 0., 0., 1.])]))
        self.assertNotIn('structure', self.session.input_status(view)['pending'])
        np.testing.assert_array_equal(self.renderer.readback_rgba()[32, 64], [255, 0, 0, 255])


if __name__ == '__main__':
    unittest.main(verbosity=2)
