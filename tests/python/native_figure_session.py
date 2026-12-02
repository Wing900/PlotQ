"""CPU Figure lifetime and shared renderer authority contracts."""
import unittest
import numpy as np
from matplotlib_gx import _native


class NativeFigureSession(unittest.TestCase):
    def test_cpu_range_and_renderer_lifetime(self):
        session = _native.NativeFigureSession()
        view, = session.allocate_views(['scene3d'])
        group = session.create_range_input(session.identity()['input_revision'], dict(
            members=[dict(view=view, coordinate='x')], current=[0., 1.],
            autoscale=True, explicit_view=False, scale='linear', margin=0.))
        session.update_range_data(session.identity()['input_revision'], [
            dict(view=view, coordinate='x', values=np.array([-3., 7.]), sticky=[])])
        self.assertEqual(session.query_range_input(group)['view'], [-3., 7.])
        if hasattr(_native, 'FigureRenderer'):
            lines = _native.LineSession()
            renderer = _native.FigureRenderer(lines, session)
            self.assertEqual(renderer.composition_identity()['owner'], session.identity()['owner'])
            self.assertEqual(renderer.query_range_input(group), session.query_range_input(group))
            self.assertEqual(renderer.composition_identity()['accepted_revision'], 0)
            renderer.close()
            self.assertEqual(session.query_range_input(group)['view'], [-3., 7.])
            replacement = _native.FigureRenderer(lines, session)
            replacement.release_views([view])
            with self.assertRaises(ValueError):
                session.query_range_input(group)
            session.close()
            with self.assertRaises(ValueError):
                replacement.composition_identity()
            replacement.close()
            lines.close()
        else:
            session.close()
        with self.assertRaises(ValueError):
            session.identity()

    @unittest.skipUnless(hasattr(_native, 'FigureRenderer'), 'optional renderer')
    def test_canvas_reattach_preserves_figure_view_identity(self):
        from matplotlib.figure import Figure
        from matplotlib_gx.frontend.backend import FigureCanvasGX
        figure = Figure()
        ax = figure.add_subplot(projection='3d')
        ax.plot([0., 1.], [0., 1.], [0., 1.])
        first = FigureCanvasGX(figure)
        first.draw()
        original = figure._gx_figure_authority.views[ax][0]
        first.close()
        second = FigureCanvasGX(figure)
        try:
            second.draw()
            self.assertEqual(figure._gx_figure_authority.views[ax][0], original)
            ax.remove()
            replacement = figure.add_subplot(projection='3d')
            second.draw()
            new_id = figure._gx_figure_authority.views[replacement][0]
            self.assertEqual(new_id[0], original[0])
            self.assertNotEqual(new_id, original)
        finally:
            second.close()

    def test_camera_query_has_no_input_or_accept_side_effect(self):
        from matplotlib.figure import Figure
        ax = Figure().add_subplot(projection='3d')
        ax.set(xlim=(5, -2), ylim=(-3, 8), zlim=(-1, 2))
        session = _native.NativeFigureSession()
        identity = session.identity()
        for projection in ['persp', 'ortho']:
            ax.set_proj_type(projection)
            for roll in [-33., 0., 47.]:
                ax.view_init(elev=24., azim=-73., roll=roll)
                expected = ax.get_proj()
                query = session.query_camera(dict(
                    limits=[ax.get_xlim(), ax.get_ylim(), ax.get_zlim()],
                    normalized_box_aspect=ax._box_aspect,
                    elev=ax.elev, azim=ax.azim, roll=ax.roll,
                    distance=ax._dist, projection=projection))
                np.testing.assert_allclose(query['matrix'], expected, rtol=2e-13, atol=2e-13)
                np.testing.assert_allclose(query['inverse_matrix'], np.linalg.inv(expected), rtol=2e-13, atol=2e-13)
                self.assertEqual(session.identity(), identity)

    def test_reentrant_mutation_refuses_without_panic(self):
        session = _native.NativeFigureSession()
        view, = session.allocate_views(['cartesian2d'])
        group = dict(members=[dict(view=view, coordinate='x')], current=[0., 1.],
                     autoscale=True, explicit_view=False, scale='linear', margin=0.)
        class Reentrant:
            def __float__(self):
                session.allocate_views(['scene3d'])
                return 0.
        group['margin'] = Reentrant()
        before = session.identity()
        with self.assertRaises((ValueError, RuntimeError)):
            session.create_range_input(before['input_revision'], group)
        self.assertEqual(session.identity(), before)


if __name__ == '__main__':
    unittest.main()
