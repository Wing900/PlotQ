"""Native Figure identity and range input boundary contracts (no performance run)."""
import unittest
import numpy as np
from matplotlib_gx import _native


class NativeFigureInputs(unittest.TestCase):
    def setUp(self):
        self.lines = _native.LineSession()
        self.renderer = _native.FigureRenderer(self.lines)

    def tearDown(self):
        self.renderer.close()
        self.lines.close()

    def revision(self):
        return self.renderer.composition_identity()['input_revision']

    def group(self, views):
        return self.renderer.create_range_input(self.revision(), dict(
            members=[dict(view=view, coordinate='x') for view in views],
            current=[0., 1.], autoscale=True, explicit_view=False,
            scale='linear', margin=0.))

    def test_atomic_membership_and_slot_reuse(self):
        a, b = self.renderer.allocate_views(['cartesian2d', 'scene3d'])
        revision = self.revision()
        with self.assertRaises(ValueError):
            self.renderer.transition_views([a], ['unsupported'])
        self.assertEqual(revision, self.revision())
        self.group([a])  # Failed batch retained a.
        replacement, = self.renderer.transition_views([a], ['scene3d'])
        self.assertEqual(a[1], replacement[1])
        self.assertGreater(replacement[2], a[2])
        with self.assertRaises(ValueError):
            self.group([a])
        self.group([replacement, b])

    def test_data_batch_query_and_stale_revision(self):
        a, b = self.renderer.allocate_views(['cartesian2d'] * 2)
        group = self.group([a, b])
        before = self.revision()
        # Strided ndarray is reduced by Rust; no frontend projection or scan.
        self.renderer.update_range_data(before, [
            dict(view=a, coordinate='x', values=np.array([1., 90., 2., 90.])[::2], sticky=[]),
            dict(view=b, coordinate='x', values=np.array([-3., np.nan, 4.]), sticky=[])])
        query = self.renderer.query_range_input(group)
        self.assertEqual(query['view'], [-3., 4.])
        self.assertEqual(query['input_revision'], before + 1)
        self.assertEqual(self.renderer.composition_identity()['accepted_revision'], 0)
        with self.assertRaises(ValueError):
            self.renderer.update_range_data(before, [])
        revision = self.revision()
        with self.assertRaises(ValueError):
            self.renderer.update_range_data(revision, [
                dict(view=a, coordinate='x', values=np.array([50., 60.]), sticky=[]),
                dict(view=b, coordinate='z', values=np.array([1.]), sticky=[])])
        self.assertEqual(self.revision(), revision)
        self.assertEqual(self.renderer.query_range_input(group)['view'], [-3., 4.])
        self.renderer.release_views([b])
        with self.assertRaises(ValueError):
            self.renderer.query_range_input(group)
        self.renderer.update_range_input(self.revision(), group, dict(
            members=[dict(view=a, coordinate='x')], current=[10., 1.],
            autoscale=False, explicit_view=True, scale='log', base=10., margin=.05))
        self.assertEqual(self.renderer.query_range_input(group)['view'], [10., 1.])

    def test_cross_figure_and_closed_authority(self):
        a, = self.renderer.allocate_views(['cartesian2d'])
        other_lines = _native.LineSession()
        other = _native.FigureRenderer(other_lines)
        try:
            with self.assertRaises(ValueError):
                other.release_views([a])
        finally:
            other.close()
            other_lines.close()
        self.renderer.close()
        with self.assertRaises(RuntimeError):
            self.renderer.allocate_views(['cartesian2d'])


if __name__ == '__main__':
    unittest.main()
