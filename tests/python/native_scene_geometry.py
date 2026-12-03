"""Independent source parity, ownership and old-geometry deletion guards."""
from pathlib import Path
import importlib.util,json,unittest
from types import SimpleNamespace
from unittest.mock import patch
import numpy as np
from matplotlib_gx import _native
from matplotlib_gx.frontend.scene3d.lines import _coordinates
from matplotlib_gx.frontend.scene3d.collections import prepare_surface
ROOT=Path(__file__).resolve().parents[2]
spec=importlib.util.spec_from_file_location('oracle',ROOT/'tools/scene_geometry_oracle.py');oracle=importlib.util.module_from_spec(spec);spec.loader.exec_module(oracle)

class SceneGeometry(unittest.TestCase):
    def test_independent_reference(self):
        failures=[]
        for row in json.loads((ROOT/'tests/fixtures/scene-geometry.json').read_text(encoding='utf-8'))['cases']:
            if row['kind']=='coordinates':actual=oracle.outcome(lambda:_coordinates(oracle.coordinate_inputs(row['spec'])))
            else:actual=oracle.outcome(lambda:prepare_surface(oracle.surface_inputs(row['spec'])),True)
            if actual!=row['expected']:failures.append(dict(**row,actual=actual))
        self.assertEqual(len(failures),0,repr(failures[:6])+f' ({len(failures)} differences)')
    def test_owned_input_and_previous_identity(self):
        sources=tuple(np.arange(8,dtype=float)+i for i in range(3))
        xyz=_coordinates(sources);expected=xyz.copy();sources[0][0]=50.
        np.testing.assert_array_equal(xyz,expected)
        self.assertIs(_coordinates(tuple(expected[:,i] for i in range(3)),xyz),xyz)
        self.assertIsNot(_coordinates(sources,xyz),xyz)
        zero=_coordinates(([0.], [0.], [0.]))
        self.assertIs(_coordinates(([-0.],[0.],[-0.]),zero),zero)
        artist=oracle.surface_inputs(dict(dtype='float64',n=2,k=4,case='padding'))
        first=prepare_surface(artist);second=prepare_surface(artist,first)
        self.assertIs(second.xyz,first.xyz);self.assertIs(second.indices,first.indices)
    def test_later_conversion_observes_live_prior_column(self):
        def execute(function):
            x=np.arange(3,dtype=float)
            class Later:
                def __array__(self,dtype=None,copy=None):
                    x[0]=42.
                    return np.array([2.,3.,4.],dtype=dtype)
            result=function((x,Later(),np.array([5.,6.,7.])))
            self.assertEqual(result[0,0],42.)
            x[0]=99.;self.assertEqual(result[0,0],42.)
            return result
        reference,_=oracle.reference()
        np.testing.assert_array_equal(execute(_coordinates),execute(reference['_coordinates']))
    def test_old_geometry_entrypoints_are_unused(self):
        sources=tuple(np.arange(8,dtype=float)+i for i in range(3))
        artist=oracle.surface_inputs(dict(dtype='float64',n=2,k=4,case='padding'))
        from contextlib import ExitStack
        with ExitStack() as stack:
            for name in ['column_stack','broadcast_to','arange','stack','array_equal']:
                stack.enter_context(patch.object(np,name,side_effect=AssertionError('old geometry '+name)))
            self.assertEqual(_coordinates(sources).shape,(8,3))
            self.assertEqual(prepare_surface(artist).indices.shape,(6,))

if __name__=='__main__':unittest.main()
