"""Private owned marker paths: admission, revision and lifetime boundaries."""
import os
from pathlib import Path
import unittest
import numpy as np
from matplotlib_gx import _native

class MarkerPathBoundary(unittest.TestCase):
    def test_owned_strides_invalid_atomic_budget_and_close(self):
        self.assertTrue(Path(_native.__file__).resolve().is_relative_to(Path(os.environ['GX_BINDING_ARTIFACT']).resolve()))
        session=_native.CollectionSession();xy=np.array([[.2,.5],[.8,.5]],np.float64)
        backing=np.array([[0.,0.],[0.,1.],[1.,1.],[1.,0.]])[::-1];backing.flags.writeable=False
        primary=(backing,None,np.eye(3));geometry=(24.,96.,False)
        paint=((255,0,0,255),(0,0,255,255),(0,255,0,255),2.,'butt','miter',False,True)
        cid=session.create_path_collection(xy,primary=primary,geometry=geometry,paint=paint)
        self.assertEqual(session.stats()['live_points'],2);self.assertGreater(session.stats()['accepted_glyph_bytes'],0)
        before=(session.info(cid),session.stats());xy[:]=99
        np.testing.assert_array_equal(session.snapshot(cid),[[.2,.5],[.8,.5]])
        for bad in [(backing.astype(np.float32),None,np.eye(3)),(backing,np.array([1,2],np.uint8),np.eye(3)),
                    (backing,None,np.full((3,3),np.nan)),(np.ma.array(backing),None,np.eye(3))]:
            with self.assertRaises((ValueError,TypeError)):session.sync_path_collection(cid,0,primary=bad)
            self.assertEqual((session.info(cid),session.stats()),before)
        with self.assertRaises(ValueError):session.sync_path_collection(cid,1,paint=paint)
        self.assertEqual((session.info(cid),session.stats()),before)
        limited=_native.CollectionSession(max_glyph_bytes=1)
        with self.assertRaises((ValueError,MemoryError)):limited.create_path_collection(np.zeros((1,2)),primary=primary,geometry=geometry,paint=paint)
        self.assertEqual(limited.stats()['live_collections'],0);self.assertEqual(limited.stats()['accepted_data_bytes'],0)
        session.remove_collection(cid);self.assertEqual(session.stats()['live_collections'],0)
        session.close();session.close();self.assertTrue(session.stats()['closed'])
        with self.assertRaises(RuntimeError):session.sync_path_collection(cid,0,paint=paint)
