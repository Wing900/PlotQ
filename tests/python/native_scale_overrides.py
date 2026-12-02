"""User callback dispatch, failure publication, and native builtin guards."""
from contextlib import ExitStack
import unittest
from unittest.mock import patch
import numpy as np
from matplotlib import scale
from matplotlib.figure import Figure
from matplotlib.backends.backend_agg import FigureCanvasAgg
from matplotlib.backend_bases import MouseEvent
from matplotlib_gx.frontend.scale_transforms import apply


class ScaleOverrides(unittest.TestCase):
    def test_builtin_solver_guards_with_explicit_user_composite(self):
        calls=[]
        transform=scale.FuncTransform(lambda x:(calls.append('user') or x),lambda x:x)+scale.AsinhTransform(2)
        value=np.array([.2,2.,7.])
        expected=transform.transform(value)
        classes=[scale.LogTransform,scale.InvertedLogTransform,
                 scale.SymmetricalLogTransform,scale.InvertedSymmetricalLogTransform,
                 scale.AsinhTransform,scale.InvertedAsinhTransform,
                 scale.LogitTransform,scale.LogisticTransform]
        with ExitStack() as guards:
            for cls in classes:
                guards.enter_context(patch.object(cls,'transform_non_affine',side_effect=AssertionError('old builtin solver')))
            np.testing.assert_allclose(apply(transform,value),expected,rtol=2e-14)
            np.testing.assert_allclose(apply(transform,expected,inverse=True),value,rtol=2e-14)
        self.assertEqual(calls,['user','user'])

    def test_camera_callback_failure_preserves_accepted_matrices(self):
        for hook in ('transform_non_affine','get_affine'):
            axes=Figure().add_subplot(projection='3d')
            axes.set_xscale('asinh')
            matrix=axes.get_proj()
            axes.M=matrix
            axes.invM=np.linalg.inv(matrix)
            inverse=axes.invM
            basis=axes._view_u.copy()
            failure=RuntimeError('user transform failed')
            def fail(*args): raise failure
            setattr(axes.xaxis.get_transform(),hook,fail)
            with self.assertRaises(RuntimeError) as caught: axes.get_proj()
            self.assertIs(caught.exception,failure)
            self.assertIs(axes.M,matrix)
            self.assertIs(axes.invM,inverse)
            np.testing.assert_array_equal(axes._view_u,basis)

    def test_event_callback_failure_keeps_original_bbox_dirty_for_retry(self):
        figure=Figure();FigureCanvasAgg(figure)
        axes=figure.add_axes([.1,.1,.8,.8]);axes.set_xscale('asinh')
        transform=axes.xaxis.get_transform()
        def fail(values): raise ValueError('retry')
        transform.transform_non_affine=fail
        event=MouseEvent('motion_notify_event',figure.canvas,200,200)
        self.assertIsNone(event.xdata)
        self.assertTrue(axes.transLimits._boxin._invalid)
        calls=[]
        transform.transform_non_affine=lambda values:(calls.append(values.shape) or values)
        event=MouseEvent('motion_notify_event',figure.canvas,200,200)
        self.assertIsNotNone(event.xdata)
        self.assertFalse(axes.transLimits._boxin._invalid)
        MouseEvent('motion_notify_event',figure.canvas,201,200)
        self.assertEqual(calls,[(4,)])

    def test_existing_affine_composite_domain_is_preserved(self):
        from matplotlib.transforms import Affine2D
        transform=Affine2D().translate(2.,3.)+Affine2D().scale(4.,5.)
        values=np.array([[.2,.5],[2.,7.]])
        np.testing.assert_array_equal(apply(transform,values),transform.transform(values))
        np.testing.assert_array_equal(apply(transform,values,inverse=True),transform.inverted().transform(values))

    def test_masked_scalar_source_assertion(self):
        with self.assertRaises(AssertionError):
            apply(scale.AsinhTransform(1),np.ma.array(1.,mask=True))

if __name__=='__main__':unittest.main()
