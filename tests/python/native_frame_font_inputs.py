"""A frame retains one Figure font generation across arbitrary decode callbacks."""
import hashlib
from pathlib import Path
import unittest

import numpy as np
from matplotlib import font_manager
from matplotlib_gx import _native
from native_frame_input_acceptance import CallbackFloat
from native_camera_inputs import camera


class FrameFontInputs(unittest.TestCase):
    def setUp(self):
        self.fonts = {}
        for variant in ('normal', 'oblique'):
            path = font_manager.findfont(font_manager.FontProperties(family='DejaVu Sans', style=variant))
            self.fonts[variant] = (path, hashlib.sha256(Path(path).read_bytes()).hexdigest())
        self.session = _native.NativeFigureSession()
        self.lines = _native.LineSession()
        self.renderer = _native.FigureRenderer(self.lines, self.session)
        self.renderer.configure_target(256, 96, 100., (255,)*4, *self.fonts['normal'])
        self.view, = self.session.allocate_views(['cartesian2d'])

    def tearDown(self):
        self.renderer.close()
        self.lines.close()
        self.session.close()

    def font(self, variant='oblique'):
        self.session.configure_fonts(*self.fonts[variant])

    def labels(self, x=135.):
        return [dict(kind='text', text='Wide W ffi', size=16., position=[left, y],
                     color=[0., 0., 0., 1.], ha='left', va='baseline', angle=0.)
                for left, y in [(5., 20.), (x, 65.)]]

    def frame(self, items, *, x=0., renderer=None, kind='cartesian2d', view=None):
        renderer = self.renderer if renderer is None else renderer
        view = self.view if view is None else view
        identity = renderer.composition_identity()
        return dict(composition=dict(schema_version=1, owner=identity['owner'],
            target_generation=identity['target_generation'], revision=identity['accepted_revision']+1,
            background=(255,)*4, dpi=100., live=[dict(id=view, kind=kind)],
            views=[dict(id=view, kind=kind, viewport=[x, 0., 256., 96.],
                        clip=[0., 0., 256., 96.], items=items)],
            order=[dict(view=view)], decorations=[]))

    def draw(self, frame, renderer=None):
        renderer = self.renderer if renderer is None else renderer
        result = renderer.draw_composition(self.lines, frame)
        self.assertTrue(result['submitted'])
        return result, renderer.readback_rgba().copy()

    def test_plain_labels_retain_generation_before_and_during_parsing(self):
        for boundary in ('viewport', 'second_label'):
            with self.subTest(boundary=boundary):
                self.font('normal')
                generation = self.session.text_stats()['font_generation']
                _, baseline = self.draw(self.frame(self.labels()))
                trigger = CallbackFloat(self.font, 0. if boundary == 'viewport' else 135.)
                frame = (self.frame(self.labels(), x=trigger) if boundary == 'viewport'
                         else self.frame(self.labels(trigger)))
                receipt, actual = self.draw(frame)
                np.testing.assert_array_equal(actual, baseline)
                self.assertEqual(trigger.calls, 1)
                self.assertEqual(receipt['accepted_font_generation'], generation)
                self.assertGreater(self.session.text_stats()['font_generation'], generation)
                receipt, newer = self.draw(self.frame(self.labels()))
                self.assertEqual(receipt['accepted_font_generation'], self.session.text_stats()['font_generation'])
                self.assertFalse(np.array_equal(newer, baseline))
                stats = self.session.text_stats()
                _, stable = self.draw(self.frame(self.labels()))
                np.testing.assert_array_equal(stable, newer)
                self.assertEqual(self.session.text_stats(), stats)

    def test_scientific_glyphs_keep_the_captured_generation(self):
        path, digest = self.fonts['oblique']
        self.session.configure_scientific_fonts([('DejaVu Sans', path, digest, 0, 400)])
        product = self.session.measure_scientific(r'$\mathdefault{123}$', 16., 100., 'dejavusans', [(1, ord('M'))])
        item = dict(kind='scientific_text', glyphs=product[3], rules=product[4],
                    font_generation=product[5], position=[10., 30.], color=[0., 0., 0., 1.], angle=0.)
        _, baseline = self.draw(self.frame([item]))
        receipt, actual = self.draw(self.frame([item], x=CallbackFloat(self.font)))
        np.testing.assert_array_equal(actual, baseline)
        self.assertEqual(receipt['accepted_font_generation'], product[5])
        with self.assertRaisesRegex(ValueError, 'stale font generation'):
            self.renderer.draw_composition(self.lines, self.frame([item]))
        np.testing.assert_array_equal(self.renderer.readback_rgba(), baseline)

    def test_lookup_callback_before_capture_uses_the_new_generation(self):
        self.font()
        _, expected = self.draw(self.frame(self.labels()))
        self.font('normal')
        self.draw(self.frame(self.labels()))
        session = self

        class LookupCallback:
            armed = False

            def __hash__(self):
                return hash('composition')

            def __eq__(self, other):
                if self.armed:
                    self.armed = False
                    session.font()
                return False

        key = LookupCallback()
        frame = {key: None, **self.frame(self.labels())}
        key.armed = True
        receipt, actual = self.draw(frame)
        self.assertFalse(key.armed)
        self.assertEqual(receipt['accepted_font_generation'], self.session.text_stats()['font_generation'])
        np.testing.assert_array_equal(actual, expected)

    def test_scene_decoration_uses_the_same_font_snapshot(self):
        view, = self.session.allocate_views(['scene3d'])
        scene = dict(camera=camera(), viewport_input=dict(axes=[0., 0., 256., 96.],
            projected=[-.125, -.125, .125, .125]), axes_decorations=dict(enabled=True,
            labels=[dict(axis=i, text=f'Wide {"XYZ"[i]}', size=14., color=[0., 0., 0., 1.]) for i in range(3)]),
            active=[], changes=[])
        items = [dict(kind='scene3d', view_id=view, scene=scene)]
        _, baseline = self.draw(self.frame(items, kind='scene3d', view=view))
        generation = self.session.text_stats()['font_generation']
        receipt, actual = self.draw(self.frame(items, kind='scene3d', view=view, x=CallbackFloat(self.font)))
        np.testing.assert_array_equal(actual, baseline)
        self.assertEqual(receipt['accepted_font_generation'], generation)
        _, newer = self.draw(self.frame(items, kind='scene3d', view=view))
        self.assertFalse(np.array_equal(newer, baseline))

    def test_failed_new_generation_keeps_the_accepted_image(self):
        accepted, baseline = self.draw(self.frame(self.labels()))
        identity = self.renderer.composition_identity()
        self.font()
        bad = self.labels()
        bad[1]['size'] = float('nan')
        with self.assertRaises((ValueError, RuntimeError)):
            self.renderer.draw_composition(self.lines, self.frame(bad))
        self.assertEqual(self.renderer.composition_identity(), identity)
        np.testing.assert_array_equal(self.renderer.readback_rgba(), baseline)
        receipt, newer = self.draw(self.frame(self.labels()))
        self.assertGreater(receipt['accepted_font_generation'], accepted['accepted_font_generation'])
        self.assertFalse(np.array_equal(newer, baseline))

    def test_nested_second_target_can_accept_the_new_font_generation(self):
        _, baseline = self.draw(self.frame(self.labels()))
        generation = self.session.text_stats()['font_generation']
        other = _native.FigureRenderer(self.lines, self.session)
        other.configure_target(256, 96, 100., (255,)*4, *self.fonts['normal'])
        nested = []
        try:
            def replace_and_draw():
                self.font()
                nested.append(self.draw(self.frame(self.labels(), renderer=other), renderer=other))
            receipt, actual = self.draw(self.frame(self.labels(CallbackFloat(replace_and_draw, 135.))))
            np.testing.assert_array_equal(actual, baseline)
            self.assertEqual(receipt['accepted_font_generation'], generation)
            other_receipt, other_pixels = nested[0]
            self.assertGreater(other_receipt['accepted_font_generation'], generation)
            self.assertFalse(np.array_equal(other_pixels, baseline))
            other.close()
            _, updated = self.draw(self.frame(self.labels()))
            np.testing.assert_array_equal(updated, other_pixels)
        finally:
            other.close()


if __name__ == '__main__':
    unittest.main(verbosity=2)
