"""GX window dispatch follows standard arcball and preserves failed accepted frames."""
import unittest
from types import SimpleNamespace
import numpy as np
from matplotlib import rc_context
from matplotlib.figure import Figure
from matplotlib_gx.frontend.backend import FigureCanvasGX


class NativeNavigationGPU(unittest.TestCase):
    def test_accepted_orthographic_basis_matches_hover_oracle(self):
        import json
        from pathlib import Path
        fixture=json.loads((Path(__file__).resolve().parents[1]/'fixtures/pane-facade.json').read_text())
        reference=next(case['result'] for case in fixture['cases'] if case['inputs']==[2,'linear','ortho',[90.,0.,0.],False])
        figure=Figure(figsize=(6,4),dpi=100);canvas=FigureCanvasGX(figure)
        axes=figure.add_subplot(projection='3d')
        axes.view_init(90.,0.,0.);axes.set_box_aspect((2.,3.,5.));axes.set_proj_type('ortho')
        axes.set(xlim=(-3.,7.),ylim=(-3.,7.),zlim=(-3.,7.))
        try:
            canvas.draw()
            np.testing.assert_allclose(axes._get_camera_loc(),reference['eye'],rtol=3e-11,atol=3e-11)
            for (x,y),(point,pane) in zip([(-.08,.06),(0.,0.),(.09,-.04)],reference['points']):
                actual,index=axes._calc_coord(x,y)
                self.assertEqual(index,pane)
                np.testing.assert_allclose(actual,point,rtol=3e-11,atol=3e-11)
        finally:canvas.close()

    def test_default_arcball_window_dispatch_and_failed_draw(self):
        figure=Figure(figsize=(6,4),dpi=100)
        canvas=FigureCanvasGX(figure)
        axes=figure.add_subplot(projection='3d')
        axes.plot([0.,1.],[0.,1.],[0.,1.])
        axes.set(xlim=(0.,1.),ylim=(0.,1.),zlim=(0.,1.))
        try:
            canvas.draw()
            before=axes.M.copy()
            canvas._gx_pointer=(300.,200.)
            canvas._gx_buttons=set();canvas._gx_modifiers=set()
            with rc_context({'axes3d.mouserotationstyle':'arcball'}):
                canvas._gx_window_event(dict(kind='press',button=1))
                canvas._gx_window_event(dict(kind='motion',x=335.,y=215.))
                canvas._gx_window_event(dict(kind='release',button=1))
            self.assertNotEqual(axes.roll,0.)
            self.assertFalse(np.array_equal(before,axes.M))
            np.testing.assert_allclose(axes.M,axes.get_proj(),rtol=3e-12,atol=3e-12)
            accepted=axes.M.copy();inverse=axes.invM.copy();pixels=canvas.buffer_rgba().copy()
            axes._dist=0.
            with self.assertRaises(ValueError):canvas.draw()
            np.testing.assert_array_equal(axes.M,accepted)
            np.testing.assert_array_equal(axes.invM,inverse)
            np.testing.assert_array_equal(canvas.buffer_rgba(),pixels)
            axes._dist=10.
            canvas.draw()
            limits=axes.get_xlim3d()
            canvas._gx_scroll3d(SimpleNamespace(inaxes=axes,step=float('nan')))
            self.assertEqual(limits,axes.get_xlim3d())
            canvas._gx_scroll3d(SimpleNamespace(inaxes=axes,step=1.))
            self.assertLess(axes.get_xlim3d()[1]-axes.get_xlim3d()[0],limits[1]-limits[0])
        finally:canvas.close()


if __name__=='__main__':unittest.main()
