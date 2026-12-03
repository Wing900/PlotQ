"""Native axes reuse and rollback without a Python dirty command or cache key."""
import hashlib
from pathlib import Path
import unittest

import numpy as np
from matplotlib import font_manager
import native_camera_inputs as cameras
import native_scene_layout_inputs as layouts


class SceneAxesResidency(unittest.TestCase):
    setUp = layouts.SceneLayoutInputs.setUp
    tearDown = layouts.SceneLayoutInputs.tearDown
    frame = layouts.SceneLayoutInputs.frame
    draw = layouts.SceneLayoutInputs.draw
    fresh_revision = layouts.SceneLayoutInputs.fresh_revision

    def description(self, view):
        frame, scene = layouts.SceneLayoutInputs.description(self, view)
        del scene['axes_decorations']['dirty']
        return frame, scene

    def submit(self, frame):
        self.fresh_revision(frame)
        return self.draw(frame)

    def test_native_geometry_dependencies_and_visibility(self):
        view, = self.session.allocate_views(['scene3d'])
        frame, scene = self.description(view)
        self.assertEqual(self.submit(frame)['geometry_upload_bytes'], 128)
        pixels = self.renderer.readback_rgba()
        steady = self.submit(frame)
        self.assertEqual(steady['geometry_upload_bytes'], 0)
        self.assertEqual(steady['camera_upload_bytes'], 0)
        np.testing.assert_array_equal(self.renderer.readback_rgba(), pixels)
        scene['camera']['azim'] = 20.
        rotated = self.submit(frame)
        self.assertEqual(rotated['geometry_upload_bytes'], 0)
        self.assertGreater(rotated['camera_upload_bytes'], 0)
        self.assertFalse(np.array_equal(self.renderer.readback_rgba(), pixels))
        scene['axes_decorations']['labels'][0]['color'] = [1., 0., 0., 1.]
        self.assertEqual(self.submit(frame)['geometry_upload_bytes'], 0)
        scene['camera']['limits'] = [[-1., 2.], [0., 1.], [0., 1.]]
        self.assertEqual(self.submit(frame)['geometry_upload_bytes'], 128)
        self.assertEqual(self.submit(frame)['geometry_upload_bytes'], 0)
        scene['axes_decorations']['enabled'] = False
        hidden = self.submit(frame)
        self.assertEqual(hidden['scene_object_count'], 0)
        self.assertTrue(np.all(self.renderer.readback_rgba() == 255))
        scene['axes_decorations']['enabled'] = True
        self.assertEqual(self.submit(frame)['geometry_upload_bytes'], 128)

    def test_dpi_and_resize_preserve_native_dependency_key(self):
        view, = self.session.allocate_views(['scene3d'])
        frame, scene = self.description(view)
        self.submit(frame)
        font = font_manager.findfont(font_manager.FontProperties(family='DejaVu Sans'))
        digest = hashlib.sha256(Path(font).read_bytes()).hexdigest()
        for width, dpi, expected_bytes in [(128, 150., 128), (192, 150., 0), (192, 150., 0)]:
            self.renderer.configure_target(width, 64, dpi, (255,) * 4, font, digest)
            frame['composition']['dpi'] = dpi
            frame['composition']['target_generation'] = self.renderer.composition_identity()['target_generation']
            self.assertEqual(self.submit(frame)['geometry_upload_bytes'], expected_bytes)

    def test_late_scene_failure_rolls_back_axes_key_and_pixels(self):
        first, last = self.session.allocate_views(['scene3d'] * 2)
        frame = self.frame({first: cameras.camera(), last: cameras.camera()})
        scene = frame['composition']['views'][0]['items'][0]['scene']
        scene['axes_decorations'] = dict(enabled=True, labels=[])
        later = frame['composition']['views'][1]['items'][0]['scene']
        self.submit(frame)
        pixels = self.renderer.readback_rgba()
        accepted = self.session.identity()['accepted_input_revision']
        scene['camera']['limits'] = [[-1., 2.], [0., 1.], [0., 1.]]
        later['active'] = [1]
        later['changes'] = [dict(kind='line', id=1, xyz=np.array([[1e100, 0., 0.], [2e100, 1., 1.]]),
            color=[0., 0., 0., 1.], width=1., cap='butt', join='miter')]
        self.fresh_revision(frame)
        with self.assertRaisesRegex(RuntimeError, 'Precision'):
            self.renderer.draw_composition(self.lines, frame)
        self.assertEqual(self.session.identity()['accepted_input_revision'], accepted)
        np.testing.assert_array_equal(self.renderer.readback_rgba(), pixels)
        later['active'] = []
        later['changes'] = []
        self.assertEqual(self.submit(frame)['geometry_upload_bytes'], 128)
        self.assertEqual(self.submit(frame)['geometry_upload_bytes'], 0)


if __name__ == '__main__':
    unittest.main(verbosity=2)
