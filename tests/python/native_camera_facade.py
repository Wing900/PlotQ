"""Standard Artist source-facade verification against frozen official queries."""
import inspect
import json
from pathlib import Path
import unittest
import numpy as np
import matplotlib
from matplotlib.figure import Figure
from mpl_toolkits.mplot3d import Axes3D

ROOT=Path(__file__).resolve().parents[2]


class StandardCameraFacade(unittest.TestCase):
    def test_mapped_scale_failure_preserves_accepted_state(self):
        axes = Figure().add_subplot(projection='3d')
        axes.set_xscale('log', base=2)
        axes.set_xlim(.2, .8)
        axes.get_proj()  # Establish the view identity before the failed query.
        matrix, inverse = np.eye(4), np.eye(4) * 2
        axes.M, axes.invM = matrix, inverse
        axes.stale = True
        previous_box = axes._position.get_points().copy()
        session = axes.get_figure()._gx_figure_session
        previous_identity = session.identity()
        transform = axes.xaxis.get_transform()
        original = transform._log_funcs[2]
        failure = RuntimeError('mapped query failed')
        def fail(values):
            raise failure
        transform._log_funcs[2] = fail
        with self.assertRaises(RuntimeError) as caught:
            axes.get_proj()
        self.assertIs(caught.exception, failure)
        self.assertIs(axes.M, matrix)
        self.assertIs(axes.invM, inverse)
        self.assertTrue(axes.stale)
        np.testing.assert_array_equal(axes._position.get_points(), previous_box)
        self.assertEqual(session.identity(), previous_identity)
        transform._log_funcs[2] = original
        self.assertEqual(axes.get_proj().shape, (4, 4))
        self.assertIs(axes.M, matrix)
        self.assertIs(axes.invM, inverse)

    def test_static_bodies_and_standard_identity(self):
        self.assertTrue(matplotlib.__version__.startswith('3.11.2+gx.'))
        for method in [Axes3D.get_proj, Axes3D.set_box_aspect]:
            body=inspect.getsource(method)
            self.assertIn('from matplotlib_gx.facade import', body)
            self.assertNotIn('np.linalg.norm', body)
            self.assertNotIn('proj3d.', body)
        figure=Figure()
        axes=figure.add_subplot(projection='3d')
        self.assertIs(type(axes), Axes3D)
        self.assertIsNone(axes.M)
        identity=figure._gx_figure_session.identity()
        axes.get_proj()
        first=figure._gx_figure_session.identity()
        axes.get_proj()
        self.assertEqual(first, figure._gx_figure_session.identity())
        self.assertEqual(first['owner'], identity['owner'])
        self.assertIsNone(axes.M)

    def test_aspect_float_array_writeback(self):
        axes=Figure().add_subplot(projection='3d')
        axes.view_init(vertical_axis='x')
        aspect=np.array([2.,3.,5.])
        axes.set_box_aspect(aspect,zoom=1.3)
        expected=np.array([2.,3.,5.]) * (1.8294640721620434*25/24*1.3/np.linalg.norm([2.,3.,5.]))
        np.testing.assert_allclose(aspect,expected,rtol=3e-12,atol=3e-12)
        previous=axes._box_aspect.copy()
        readonly=np.array([1.,2.,3.]);readonly.flags.writeable=False
        with self.assertRaises(ValueError):
            axes.set_box_aspect(readonly)
        np.testing.assert_array_equal(axes._box_aspect,previous)

    def test_custom_class_uses_its_user_transform(self):
        from matplotlib import scale as mscale
        calls=[]
        class CustomLinear(mscale.LinearScale):
            name='linear'
            def get_transform(self):
                def transform(values):
                    calls.append('user')
                    return np.asarray(values)*2.+3.
                return mscale.FuncTransform(transform,lambda values:(np.asarray(values)-3.)/2.)
        axes=Figure().add_subplot(projection='3d')
        previous=axes.get_proj()
        axes.xaxis._scale=CustomLinear(axes.xaxis)
        actual=axes.get_proj()
        self.assertTrue(calls)
        self.assertFalse(np.array_equal(actual,previous))
        self.assertIsNone(axes.M)

    def test_official_oracle(self):
        fixture=json.loads((ROOT/'tests/fixtures/standard_camera3d.json').read_text())
        options={'linear':{}, 'log':{'base':2.},
                 'symlog':{'base':10.,'linthresh':2.,'linscale':1.4},
                 'asinh':{'linear_width':3.}, 'logit':{}}
        for case in fixture['cases']:
            with self.subTest(vertical=case['vertical'],scale=case['name'],projection=case['projection']):
                axes=Figure().add_subplot(projection='3d')
                axes.view_init(*case['angles'],vertical_axis='xyz'[case['vertical']])
                axes.set_box_aspect((2.,3.,5.),zoom=1.3)
                axes.set_proj_type(case['projection'], **({'focal_length':.7} if case['projection']=='persp' else {}))
                for axis, limits in zip('xyz',case['limits']):
                    getattr(axes,'set_'+axis+'scale')(case['name'],**options[case['name']])
                    getattr(axes,'set_'+axis+'lim')(limits)
                np.testing.assert_allclose(axes._box_aspect,case['aspect'],rtol=3e-12,atol=3e-12)
                np.testing.assert_allclose(axes.get_proj(),case['matrix'],rtol=3e-12,atol=3e-12)
                np.testing.assert_allclose([axes._view_u,axes._view_v,axes._view_w],case['basis'],rtol=3e-12,atol=3e-12)


if __name__=='__main__':
    unittest.main()
