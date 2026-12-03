"""Owned camera inputs, per-view invalidation and snapshot-only render solving."""
import unittest
import numpy as np
import native_frame_input_acceptance as frames


def camera(azim=-60.):
    return dict(limits=[[0., 1.]] * 3, box_aspect=[1., 1., 1.], zoom=1.,
                elev=30., azim=azim, roll=0., distance=10., projection='persp')


class CameraInputs(unittest.TestCase):
    setUp = frames.FrameInputAcceptance.setUp
    tearDown = frames.FrameInputAcceptance.tearDown
    revision = frames.FrameInputAcceptance.revision
    draw = frames.FrameInputAcceptance.draw

    def frame(self, cameras, *, x=0., live=None):
        identity = self.renderer.composition_identity()
        live = list(cameras) if live is None else live
        views = []
        for view, declaration in cameras.items():
            scene = dict(camera=declaration,
                         viewport_input=dict(axes=[0., 0., 128., 64.],
                                             projected=[-.125, -.125, .125, .125]),
                         axes_decorations=dict(enabled=False, dirty=False, labels=[]),
                         active=[], changes=[])
            views.append(dict(id=view, kind='scene3d', viewport=[x, 0., 128., 64.],
                              clip=[0., 0., 128., 64.],
                              items=[dict(kind='scene3d', view_id=view, scene=scene)]))
        return dict(composition=dict(schema_version=1, owner=identity['owner'],
            target_generation=identity['target_generation'],
            revision=identity['accepted_revision'] + 1, background=(255,) * 4, dpi=100.,
            live=[dict(id=view, kind='scene3d') for view in live], views=views,
            order=[dict(view=view) for view in cameras], decorations=[]))

    def update(self, view, declaration):
        return self.session.update_camera_inputs(self.revision(), [dict(view=view, camera=declaration)])

    def test_unchanged_and_independent_camera_domains(self):
        a, b = self.session.allocate_views(['scene3d'] * 2)
        cameras = {a: camera(), b: camera(20.)}
        self.draw(self.frame(cameras))
        first = {v: self.session.input_status(v) for v in cameras}
        revision = self.revision()
        self.draw(self.frame(cameras))
        self.assertEqual(self.revision(), revision)
        cameras[a] = camera(50.)
        self.draw(self.frame(cameras))
        self.assertEqual(self.revision(), revision + 1)
        self.assertEqual(self.session.input_status(b), first[b])
        for name, stamp in first[a]['revisions'].items():
            actual = self.session.input_status(a)['revisions'][name]
            self.assertEqual(actual, revision + 1 if name == 'camera' else stamp)
        for view in cameras:
            pending = self.session.input_status(view)['pending']
            self.assertNotIn('camera', pending)
            self.assertNotIn('structure', pending)
            self.assertNotIn('data', pending)
            self.assertIn('range', pending)

    def test_mutated_python_declaration_cannot_change_captured_camera(self):
        view, = self.session.allocate_views(['scene3d'])
        declaration = camera()
        expected = self.session.query_camera(declaration)['matrix']
        x = frames.CallbackFloat(lambda: declaration.update(azim=73.))
        receipt = self.draw(self.frame({view: declaration}, x=x))
        self.assertEqual(x.calls, 1)
        np.testing.assert_allclose(receipt['scenes3d'][0]['matrix'], expected, rtol=2e-13, atol=2e-13)
        next_receipt = self.draw(self.frame({view: declaration}))
        expected = self.session.query_camera(declaration)['matrix']
        np.testing.assert_allclose(next_receipt['scenes3d'][0]['matrix'], expected, rtol=2e-13, atol=2e-13)
        self.assertGreater(next_receipt['accepted_input_revision'], receipt['accepted_input_revision'])

    def test_newer_native_camera_survives_older_frame_acceptance(self):
        view, = self.session.allocate_views(['scene3d'])
        original, newer = camera(), camera(80.)
        self.update(view, original)
        self.draw(self.frame({view: original}))  # Receive the initial scene layout too.
        captured = self.revision()
        x = frames.CallbackFloat(lambda: self.update(view, newer))
        receipt = self.draw(self.frame({view: original}, x=x))
        self.assertEqual(receipt['accepted_input_revision'], captured)
        self.assertGreater(self.revision(), captured)
        self.assertIn('camera', self.session.input_status(view)['pending'])
        np.testing.assert_allclose(receipt['scenes3d'][0]['matrix'],
                                   self.session.query_camera(original)['matrix'], rtol=2e-13, atol=2e-13)
        self.draw(self.frame({view: newer}))
        self.assertNotIn('camera', self.session.input_status(view)['pending'])

    def test_hidden_camera_and_failed_solve_preserve_pending_input(self):
        a, b = self.session.allocate_views(['scene3d'] * 2)
        self.update(b, camera(40.))
        self.draw(self.frame({a: camera()}, live=[a, b]))
        self.assertIn('camera', self.session.input_status(b)['pending'])
        pixels = self.renderer.readback_rgba()
        accepted = self.session.identity()['accepted_input_revision']
        count = self.renderer.stats()['frame_count']
        invalid = camera(40.)
        invalid['distance'] = -1.
        with self.assertRaises((ValueError, RuntimeError)):
            self.renderer.draw_composition(self.lines, self.frame({a: camera(), b: invalid}))
        self.assertEqual(self.renderer.stats()['frame_count'], count)
        self.assertEqual(self.session.identity()['accepted_input_revision'], accepted)
        self.assertIn('camera', self.session.input_status(b)['pending'])
        np.testing.assert_array_equal(self.renderer.readback_rgba(), pixels)
        self.draw(self.frame({a: camera(), b: camera(40.)}))
        self.assertNotIn('camera', self.session.input_status(b)['pending'])

    def test_batch_identity_errors_are_atomic(self):
        scene, flat = self.session.allocate_views(['scene3d', 'cartesian2d'])
        revision = self.revision()
        before = self.session.input_status(scene)
        for bad in (flat, (scene[0] + 1, scene[1], scene[2]), scene):
            with self.assertRaises(ValueError):
                self.session.update_camera_inputs(revision, [
                    dict(view=scene, camera=camera()), dict(view=bad, camera=camera(20.))])
            self.assertEqual(self.revision(), revision)
            self.assertEqual(self.session.input_status(scene), before)
        self.update(scene, camera())
        with self.assertRaises(ValueError):
            self.session.update_camera_inputs(revision, [])
        current = self.revision()
        self.update(scene, camera())
        self.assertEqual(self.revision(), current)
        replacement, = self.session.transition_views([scene], ['scene3d'])
        with self.assertRaises(ValueError):
            self.update(scene, camera())
        self.update(replacement, camera())


if __name__ == '__main__':
    unittest.main(verbosity=2)
