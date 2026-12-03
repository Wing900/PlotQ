"""Scene viewport/labels are owned before callbacks and acknowledged after submit."""
import unittest
import numpy as np
import native_camera_inputs as cameras
import native_frame_input_acceptance as frames


class SceneLayoutInputs(unittest.TestCase):
    setUp = cameras.CameraInputs.setUp
    tearDown = cameras.CameraInputs.tearDown
    revision = cameras.CameraInputs.revision
    draw = cameras.CameraInputs.draw
    frame = cameras.CameraInputs.frame

    def description(self, view):
        frame = self.frame({view: cameras.camera()})
        scene = frame['composition']['views'][0]['items'][0]['scene']
        scene['axes_decorations'] = dict(enabled=True, dirty=True,
            labels=[dict(axis=0, text='X', size=12., color=[0., 0., 0., 1.])])
        return frame, scene

    def fresh_revision(self, frame):
        frame['composition']['revision'] = self.renderer.composition_identity()['accepted_revision'] + 1

    def test_color_font_text_and_viewport_have_separate_stamps(self):
        view, = self.session.allocate_views(['scene3d'])
        frame, scene = self.description(view)
        self.draw(frame)
        first = self.session.input_status(view)
        self.assertNotIn('layout', first['pending'])
        self.assertNotIn('font', first['pending'])
        self.assertNotIn('style', first['pending'])
        scene['axes_decorations']['dirty'] = False
        self.fresh_revision(frame)
        revision = self.revision()
        self.draw(frame)
        self.assertEqual(self.revision(), revision)  # Transient dirty hint is not an input version.
        label = scene['axes_decorations']['labels'][0]
        for field, value, changed in [('color', [1., 0., 0., 1.], {'style'}),
                                      ('size', 15., {'font', 'layout'}),
                                      ('text', 'Long label', {'layout'})]:
            before = self.session.input_status(view)['revisions']
            label[field] = value
            self.fresh_revision(frame)
            self.draw(frame)
            after = self.session.input_status(view)['revisions']
            self.assertEqual({k for k in before if before[k] != after[k]}, changed)
        before = self.session.input_status(view)['revisions']
        scene['viewport_input']['axes'] = [10., 5., 120., 60.]
        self.fresh_revision(frame)
        self.draw(frame)
        after = self.session.input_status(view)['revisions']
        self.assertEqual({k for k in before if before[k] != after[k]}, {'layout'})

    def test_python_mutations_after_capture_do_not_change_current_pixels(self):
        view, = self.session.allocate_views(['scene3d'])
        frame, scene = self.description(view)
        self.draw(frame)
        pixels = self.renderer.readback_rgba()
        scene['axes_decorations']['dirty'] = False
        def mutate():
            scene['viewport_input']['axes'] = [0., 0., 64., 32.]
            scene['axes_decorations']['labels'][0].update(text='Changed', size=18., color=[1., 0., 0., 1.])
            scene['axes_decorations']['dirty'] = True
        callback = frames.CallbackFloat(mutate)
        frame['composition']['views'][0]['viewport'][0] = callback
        self.fresh_revision(frame)
        revision = self.revision()
        self.draw(frame)
        self.assertEqual(callback.calls, 1)
        self.assertEqual(self.revision(), revision)
        np.testing.assert_array_equal(self.renderer.readback_rgba(), pixels)
        frame['composition']['views'][0]['viewport'][0] = 0.
        self.fresh_revision(frame)
        self.draw(frame)
        self.assertGreater(self.revision(), revision)
        self.assertFalse(np.array_equal(self.renderer.readback_rgba(), pixels))

    def test_failed_intake_is_atomic_and_failed_solve_preserves_pending(self):
        view, = self.session.allocate_views(['scene3d'])
        frame, scene = self.description(view)
        self.draw(frame)
        pixels = self.renderer.readback_rgba()
        identity = self.session.identity()
        scene['camera']['azim'] = 45.
        label = scene['axes_decorations']['labels'][0]
        label['color'] = [2., 0., 0., 1.]
        self.fresh_revision(frame)
        with self.assertRaises(ValueError):
            self.renderer.draw_composition(self.lines, frame)
        self.assertEqual(self.session.identity(), identity)
        label['color'] = [0., 0., 0., 1.]
        label['size'] = float('nan')
        with self.assertRaises((ValueError, RuntimeError)):
            self.renderer.draw_composition(self.lines, frame)
        self.assertGreater(self.revision(), identity['input_revision'])
        self.assertEqual(self.session.identity()['accepted_input_revision'], identity['accepted_input_revision'])
        self.assertTrue({'camera', 'layout', 'font'} <= set(self.session.input_status(view)['pending']))
        np.testing.assert_array_equal(self.renderer.readback_rgba(), pixels)
        label['size'] = 12.
        self.draw(frame)
        self.assertFalse({'camera', 'layout', 'font'} & set(self.session.input_status(view)['pending']))

    def test_off_target_labels_are_unobserved_and_remain_pending(self):
        view, = self.session.allocate_views(['scene3d'])
        frame, scene = self.description(view)
        frame['composition']['views'][0]['viewport'] = [256., 0., 128., 64.]
        scene['viewport_input']['axes'] = [256., 0., 384., 64.]
        scene['axes_decorations']['labels'] = [object()]
        self.draw(frame)
        self.assertTrue({'camera', 'layout', 'style', 'font'} <= set(self.session.input_status(view)['pending']))
        frame['composition']['views'][0]['viewport'] = [0., 0., 128., 64.]
        scene['viewport_input']['axes'] = [0., 0., 128., 64.]
        self.fresh_revision(frame)
        before = self.session.identity()
        with self.assertRaises((ValueError, TypeError)):
            self.renderer.draw_composition(self.lines, frame)
        self.assertEqual(self.session.identity(), before)
        scene['axes_decorations']['labels'] = [dict(axis=0, text='X', size=12., color=[0., 0., 0., 1.])]
        self.draw(frame)
        self.assertFalse({'camera', 'layout', 'style', 'font'} & set(self.session.input_status(view)['pending']))


if __name__ == '__main__':
    unittest.main(verbosity=2)
