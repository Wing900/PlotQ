"""Private collection ABI contracts; run explicitly against a scatter-feature wheel."""
import os
from pathlib import Path
import unittest

import numpy as np
from matplotlib_gx import _native


class CollectionBoundaryContracts(unittest.TestCase):
    def setUp(self):
        self.session = _native.CollectionSession()
        self.addCleanup(self.session.close)

    def create(self, points=None, **kw):
        if points is None:
            points = np.array([[1., 2.], [3., 4.]])
        return self.session.create_collection(points, **kw)

    def test_module_is_compiled_under_extracted_artifact(self):
        artifact = Path(os.environ['GX_BINDING_ARTIFACT']).resolve()
        native = Path(_native.__file__).resolve()
        self.assertTrue(native.is_relative_to(artifact), (native, artifact))
        self.assertEqual(native.suffix, '.pyd')

    def test_owns_strided_input_and_independent_snapshot(self):
        source = np.arange(24., dtype=np.float64).reshape(6, 4)[::-2, ::2]
        expected = source.copy()
        cid = self.create(source)
        source[:] = -1
        np.testing.assert_array_equal(self.session.snapshot(cid), expected)
        snapshot = self.session.snapshot(cid)
        snapshot[:] = 0
        np.testing.assert_array_equal(self.session.snapshot(cid), expected)
        self.assertEqual(self.session.stats()['accepted_data_bytes'], 48)

    def test_style_geometry_preserve_data_revision(self):
        cid = self.create()
        before = self.session.info(cid)
        style = self.session.set_style(cid, before['revision'], (128, 64, 32, 128),
                                       edge=(0, 0, 0, 255), linewidth=2.)
        self.assertEqual(style['data_revision'], before['data_revision'])
        self.assertNotEqual(style['style_revision'], before['style_revision'])
        geom = self.session.set_geometry(cid, style['revision'], 's', 144., 144.)
        self.assertEqual(geom['data_revision'], before['data_revision'])
        self.assertEqual(geom['style_revision'], style['style_revision'])
        self.assertNotEqual(geom['shape_revision'], style['shape_revision'])
        self.assertEqual((geom['shape'], geom['size'], geom['dpi']), ('s', 144., 144.))
        self.assertEqual(self.session.stats()['accepted_data_bytes'], 32)

    def test_offset_revision_empty_and_restore(self):
        cid = self.create()
        before = self.session.info(cid)
        empty = self.session.set_offsets(cid, before['revision'], np.empty((0, 2)))
        self.assertEqual(empty['point_count'], 0)
        self.assertEqual(empty['style_revision'], before['style_revision'])
        self.assertEqual(empty['shape_revision'], before['shape_revision'])
        restored = self.session.set_offsets(cid, empty['revision'], np.array([[8., 9.]]))
        self.assertEqual(restored['point_count'], 1)
        self.assertEqual(self.session.stats()['live_points'], 1)
        self.assertEqual(self.session.stats()['accepted_data_bytes'], 48)

    def test_bad_arrays_and_nonfinite_leave_successful_state(self):
        cid = self.create()
        before = self.session.info(cid)
        for bad in [np.ones((2, 2), dtype=np.float32), np.ones((2, 3)),
                    np.ones(4), np.ones((2, 2), dtype='>f8'),
                    np.array([[np.nan, 0.]]), np.array([[0., np.inf]])]:
            with self.subTest(dtype=bad.dtype, shape=bad.shape):
                with self.assertRaises((ValueError, TypeError)):
                    self.session.set_offsets(cid, before['revision'], bad)
                self.assertEqual(self.session.info(cid), before)
        self.assertEqual(self.session.stats()['accepted_data_bytes'], 32)

    def test_masked_arrays_are_explicitly_refused(self):
        for mask in [False, [[True, False], [False, False]]]:
            with self.assertRaisesRegex(TypeError, 'masked'):
                self.create(np.ma.array([[1., 2.], [3., 4.]], mask=mask))
        self.assertEqual(self.session.stats()['live_collections'], 0)

    def test_explicit_budgets_rollback_without_default_caps(self):
        session = _native.CollectionSession(max_collections=1, max_points=2)
        self.addCleanup(session.close)
        cid = session.create_collection(np.zeros((2, 2)))
        old = session.info(cid)
        with self.assertRaises(ValueError):
            session.create_collection(np.empty((0, 2)))
        with self.assertRaises(ValueError):
            session.set_offsets(cid, old['revision'], np.zeros((3, 2)))
        self.assertEqual(session.info(cid), old)
        self.assertEqual(session.stats()['accepted_data_bytes'], 32)
        large = self.create(np.zeros((1025, 2)))
        self.assertEqual(self.session.info(large)['point_count'], 1025)

    def test_conflict_checked_before_payload_and_noop_revisions(self):
        cid = self.create()
        old = self.session.info(cid)
        with self.assertRaisesRegex(ValueError, 'revision'):
            self.session.set_offsets(cid, old['revision'] + 1, object())
        same = self.session.set_geometry(cid, old['revision'], 'o', 36., 72.)
        self.assertEqual(same, old)
        same = self.session.set_style(cid, old['revision'], (0, 0, 0, 255))
        self.assertEqual(same, old)

    def test_remove_no_id_reuse_and_unknown(self):
        cid = self.create()
        self.assertTrue(self.session.remove_collection(cid))
        self.assertFalse(self.session.remove_collection(cid))
        for action in [lambda: self.session.info(cid), lambda: self.session.snapshot(cid),
                       lambda: self.session.set_offsets(cid, 0, object())]:
            with self.assertRaises(KeyError):
                action()
        new = self.create()
        self.assertGreater(new, cid)
        self.assertEqual(self.session.stats()['live_points'], 2)

    def test_close_permanent_idempotent(self):
        cid = self.create()
        self.session.close()
        self.session.close()
        for action in [lambda: self.create(object()), lambda: self.session.info(cid),
                       lambda: self.session.snapshot(cid),
                       lambda: self.session.remove_collection(cid),
                       lambda: self.session.set_offsets(cid, 0, object())]:
            with self.assertRaises(RuntimeError):
                action()
        stats = self.session.stats()
        self.assertTrue(stats['closed'])
        self.assertEqual(stats['live_points'], 0)
        self.assertEqual(stats['live_collections'], 0)
        self.assertEqual(stats['accepted_data_bytes'], 32)

    def test_unsupported_shape_bad_geometry_and_style_atomic(self):
        cid = self.create()
        before = self.session.info(cid)
        for shape, size, dpi in [('^', 36., 72.), ('o', -1., 72.),
                                  ('s', np.inf, 72.), ('o', 1., 0.)]:
            with self.assertRaises(ValueError):
                self.session.set_geometry(cid, before['revision'], shape, size, dpi)
            self.assertEqual(self.session.info(cid), before)
        for linewidth in [-1., np.nan, np.inf]:
            with self.assertRaises(ValueError):
                self.session.set_style(cid, before['revision'], (0, 0, 0, 255),
                                       linewidth=linewidth)
            self.assertEqual(self.session.info(cid), before)
        zero = self.session.set_geometry(cid, before['revision'], 's', 0., 72.)
        self.assertEqual(zero['size'], 0.)
    def test_create_failures_preserve_ids_and_all_counters(self):
        original = self.session.stats()
        for kwargs in [dict(geometry=('^', 36., 72.)),
                       dict(geometry=('o', np.nan, 72.)),
                       dict(linewidth=-1.), dict(face=(256, 0, 0, 255))]:
            with self.assertRaises((ValueError, OverflowError)):
                self.create(**kwargs)
            self.assertEqual(self.session.stats(), original)
        self.assertEqual(self.create(), 1)

    def test_fortran_readonly_and_zero_stride_coordinates(self):
        for source in [np.asfortranarray([[1., 2.], [3., 4.]]),
                       np.broadcast_to(np.array([5., 6.]), (4, 2))]:
            source.flags.writeable = False
            cid = self.create(source)
            np.testing.assert_array_equal(self.session.snapshot(cid), source)

    def test_collection_isolation_and_total_budget_reclaimed(self):
        session = _native.CollectionSession(max_points=3)
        self.addCleanup(session.close)
        first = session.create_collection(np.zeros((2, 2)))
        second = session.create_collection(np.ones((1, 2)))
        second_before = session.info(second)
        first_before = session.info(first)
        changed = session.set_geometry(first, first_before['revision'], 's', 100., 96.)
        self.assertEqual(session.info(second), second_before)
        with self.assertRaises(ValueError):
            session.set_offsets(first, changed['revision'], np.zeros((3, 2)))
        session.remove_collection(second)
        session.set_offsets(first, changed['revision'], np.zeros((3, 2)))
        self.assertEqual(session.stats()['live_points'], 3)
        with self.assertRaises(KeyError):
            session.info(second)

    def test_zero_explicit_budgets_and_empty_geometry(self):
        zero = _native.CollectionSession(max_collections=0)
        self.addCleanup(zero.close)
        with self.assertRaises(ValueError):
            zero.create_collection(np.empty((0, 2)))
        empty = _native.CollectionSession(max_points=0)
        self.addCleanup(empty.close)
        cid = empty.create_collection(np.empty((0, 2)), geometry=('s', 0., 96.))
        self.assertEqual(empty.snapshot(cid).shape, (0, 2))
        with self.assertRaises(ValueError):
            empty.set_offsets(cid, 0, np.zeros((1, 2)))
        self.assertEqual(empty.info(cid)['revision'], 0)


if __name__ == '__main__':
    unittest.main()
