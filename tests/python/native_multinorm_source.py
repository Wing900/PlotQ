"""MultiNorm retains declaration orchestration while components execute natively."""
import unittest
from unittest.mock import patch
import numpy as np
import matplotlib
from matplotlib import colors, scale


class MultiNormSource(unittest.TestCase):
    def test_component_numeric_guards(self):
        self.assertIn('+gx.',matplotlib.__version__)
        def forbidden(*args,**kwargs):raise AssertionError('upstream component numerical path reached')
        norm=colors.MultiNorm([colors.Normalize(0,2),colors.LogNorm(1,100)])
        data=np.array([(0.,1.),(1.,10.),(2.,100.)],dtype=[('linear','f4'),('log','f8')])
        with patch.object(np,'clip',forbidden),patch.object(scale.LogTransform,'transform_non_affine',forbidden):
            result=norm(data,clip=[True,False])
            inverse=norm.inverse(result)
        for component in result:np.testing.assert_allclose(component,[0,.5,1])
        np.testing.assert_allclose(inverse[0],data['linear'])
        np.testing.assert_allclose(inverse[1],data['log'])

    def test_autoscale_notifications(self):
        norm=colors.MultiNorm([colors.Normalize(),colors.LogNorm()])
        changed=[]
        norm.callbacks.connect('changed',lambda:changed.append((norm.vmin,norm.vmax)))
        norm.autoscale_None(([0.,2.],[1.,100.]))
        self.assertEqual(norm.vmin,(0.,1.))
        self.assertEqual(norm.vmax,(2.,100.))
        self.assertEqual(changed,[((0.,1.),(2.,100.))])

    def test_structured_domain_errors_retained(self):
        norm=colors.MultiNorm([colors.Normalize(),colors.Normalize()])
        with self.assertRaises(ValueError):norm(np.zeros(3,dtype=[('one','f4')]))
        with self.assertRaises(ValueError):norm(np.zeros((3,2)))
        with self.assertRaises(ValueError):norm([np.zeros(2),np.zeros(2)],clip=True)


if __name__ == '__main__':unittest.main()
