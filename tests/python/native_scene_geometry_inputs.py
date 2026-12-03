"""Owned scene geometry survives host mutation, failed frames and GPU reattachment."""
import hashlib
from pathlib import Path
import unittest

import numpy as np
from matplotlib import font_manager
from matplotlib_gx import _native
import native_camera_inputs as cameras
import native_frame_input_acceptance as frames


def primitive(kind='line', points=None):
    points = np.array([[0., 0., 0.], [1., 1., 1.]]) if points is None else points
    result = dict(id=1, kind=kind, xyz=points, color=[1., 0., 0., 1.])
    if kind == 'line':
        result.update(width=3., cap='round', join='round')
    elif kind == 'scatter':
        result.update(diameter=7.)
    else:
        result.update(indices=np.array([0, 1, 2], dtype=np.uint32))
    return result


class SceneGeometryInputs(unittest.TestCase):
    setUp = cameras.CameraInputs.setUp
    tearDown = cameras.CameraInputs.tearDown
    revision = cameras.CameraInputs.revision
    frame = cameras.CameraInputs.frame
    draw = cameras.CameraInputs.draw

    def description(self, view, update):
        frame = self.frame({view: cameras.camera()})
        scene = frame['composition']['views'][0]['items'][0]['scene']
        scene.update(active=[1], changes=[update])
        return frame, scene

    def submit(self, frame):
        identity = self.renderer.composition_identity()
        frame['composition']['revision'] = identity['accepted_revision'] + 1
        frame['composition']['target_generation'] = identity['target_generation']
        return self.draw(frame)

    def test_data_style_membership_and_stable_identity(self):
        view, = self.session.allocate_views(['scene3d'])
        update = primitive()
        frame, scene = self.description(view, update)
        self.assertEqual(self.submit(frame)['geometry_upload_bytes'], 32)
        scene['changes'] = []
        revision = self.revision()
        steady = self.submit(frame)
        self.assertEqual(self.revision(), revision)
        self.assertEqual(steady['geometry_upload_bytes'], 0)
        before = self.session.input_status(view)['revisions']
        update = dict(update, xyz=None, color=[0., 0., 1., 1.])
        scene['changes'] = [update]
        self.assertEqual(self.submit(frame)['geometry_upload_bytes'], 0)
        after = self.session.input_status(view)['revisions']
        self.assertEqual({k for k in before if before[k] != after[k]}, {'style'})
        update['xyz'] = np.array([[0., 1., 0.], [1., 0., 1.]])
        self.assertEqual(self.submit(frame)['geometry_upload_bytes'], 32)
        current = self.session.input_status(view)['revisions']
        self.assertEqual({k for k in after if after[k] != current[k]}, {'data'})
        scene.update(active=[], changes=[])
        self.assertEqual(self.submit(frame)['scene_object_count'], 0)
        after = self.session.input_status(view)['revisions']
        self.assertEqual({k for k in current if current[k] != after[k]}, {'structure'})
        self.assertTrue(np.all(self.renderer.readback_rgba() == 255))

    def test_host_coordinate_style_and_topology_mutations_are_next_frame(self):
        view, = self.session.allocate_views(['scene3d'])
        xyz = np.array([[0., 0., 0.], [1., 0., 0.], [0., 1., 1.]])
        for kind in ('line', 'scatter', 'mesh'):
            with self.subTest(kind=kind):
                update = primitive(kind, xyz.copy())
                frame, scene = self.description(view, update)
                self.submit(frame)
                baseline = self.renderer.readback_rgba()
                def mutate():
                    update['xyz'][:] = [[0., 0., 1.], [1., 1., 0.], [1., 0., 1.]]
                    update['color'][:] = [0., 0., 1., 1.]
                    if kind == 'mesh':
                        update['indices'][:] = [2, 1, 0]
                    scene['active'].clear()
                    scene['changes'].clear()
                frame['composition']['views'][0]['viewport'][0] = frames.CallbackFloat(mutate)
                self.submit(frame)
                np.testing.assert_array_equal(self.renderer.readback_rgba(), baseline)
                frame['composition']['views'][0]['viewport'][0] = 0.
                self.submit(frame)
                self.assertTrue(np.all(self.renderer.readback_rgba() == 255))
                scene.update(active=[1], changes=[update])
                self.submit(frame)
                self.assertFalse(np.array_equal(self.renderer.readback_rgba(), baseline))

    def test_intake_is_atomic_and_gpu_failure_keeps_received_input_pending(self):
        first, last = self.session.allocate_views(['scene3d'] * 2)
        frame = self.frame({first: cameras.camera(), last: cameras.camera()})
        a, b = [v['items'][0]['scene'] for v in frame['composition']['views']]
        a.update(active=[1], changes=[primitive()])
        self.submit(frame)
        pixels = self.renderer.readback_rgba()
        identity = self.session.identity()
        a['camera']['azim'] = 50.
        b.update(active=[1], changes=[dict(primitive(), color=[2., 0., 0., 1.])])
        with self.assertRaises(ValueError):
            self.submit(frame)
        self.assertEqual(self.session.identity(), identity)
        b['changes'] = [primitive(points=np.array([[1e100, 0., 0.], [2e100, 1., 1.]]))]
        with self.assertRaisesRegex(RuntimeError, 'Precision'):
            self.submit(frame)
        received = self.revision()
        self.assertGreater(received, identity['input_revision'])
        self.assertEqual(self.session.identity()['accepted_input_revision'], identity['accepted_input_revision'])
        self.assertIn('data', self.session.input_status(last)['pending'])
        np.testing.assert_array_equal(self.renderer.readback_rgba(), pixels)
        a['changes'] = []
        b['changes'] = []
        # The failed input remains owned even when the host does not repeat it.
        with self.assertRaisesRegex(RuntimeError, 'Precision'):
            self.submit(frame)
        self.assertEqual(self.revision(), received)
        b['changes'] = [primitive()]
        self.submit(frame)
        self.assertNotIn('data', self.session.input_status(last)['pending'])

    def test_replacement_renderer_uses_owned_geometry_without_resending_data(self):
        view, = self.session.allocate_views(['scene3d'])
        frame, scene = self.description(view, primitive())
        self.submit(frame)
        pixels = self.renderer.readback_rgba()
        scene['changes'] = []
        self.renderer.close()
        self.renderer = _native.FigureRenderer(self.lines, self.session)
        font = font_manager.findfont(font_manager.FontProperties(family='DejaVu Sans'))
        self.renderer.configure_target(128, 64, 100., (255,) * 4, font,
            hashlib.sha256(Path(font).read_bytes()).hexdigest())
        self.assertEqual(self.submit(frame)['geometry_upload_bytes'], 32)
        np.testing.assert_array_equal(self.renderer.readback_rgba(), pixels)
        self.assertEqual(self.submit(frame)['geometry_upload_bytes'], 0)

    def test_scene_reference_cannot_be_redirected_after_capture(self):
        view, other = self.session.allocate_views(['scene3d'] * 2)
        frame, scene = self.description(view, primitive())
        frame['composition']['live'].append(dict(id=other, kind='scene3d'))
        self.submit(frame)
        pixels = self.renderer.readback_rgba()
        scene['changes'] = []
        entry = frame['composition']['views'][0]['items'][0]
        def redirect():
            entry.update(view_id=other, scene={})
        frame['composition']['views'][0]['viewport'][0] = frames.CallbackFloat(redirect)
        receipt = self.submit(frame)
        self.assertEqual(tuple(receipt['scenes3d'][0]['view_id']), tuple(view))
        np.testing.assert_array_equal(self.renderer.readback_rgba(), pixels)

    def test_hidden_input_and_invalid_membership(self):
        view, = self.session.allocate_views(['scene3d'])
        frame, scene = self.description(view, primitive())
        outer = frame['composition']['views'][0]
        outer['viewport'] = outer['clip'] = [256., 0., 128., 64.]
        scene['viewport_input']['axes'] = [256., 0., 384., 64.]
        self.submit(frame)
        self.assertIn('data', self.session.input_status(view)['pending'])
        scene['changes'] = []
        identity = self.session.identity()
        for active in ([1, 1], [2]):
            scene['active'] = active
            with self.assertRaises(ValueError):
                self.submit(frame)
            self.assertEqual(self.session.identity(), identity)
        scene['active'] = [1]
        outer['viewport'] = outer['clip'] = [0., 0., 128., 64.]
        scene['viewport_input']['axes'] = [0., 0., 128., 64.]
        self.assertEqual(self.submit(frame)['geometry_upload_bytes'], 0)
        self.assertNotIn('data', self.session.input_status(view)['pending'])
        self.assertFalse(np.all(self.renderer.readback_rgba() == 255))


if __name__ == '__main__':
    unittest.main(verbosity=2)
