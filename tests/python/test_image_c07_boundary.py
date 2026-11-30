"""Private Rust-owned image session boundary, real extension required."""
import unittest
import numpy as np
from matplotlib_gx import _native


def config():
    return dict(origin='lower', norm=(0.,1.,False), lut=np.array([[255,0,0,255]]*5,dtype=np.uint8))


class ImageBoundary(unittest.TestCase):
    def test_owned_strides_and_detached_snapshot(self):
        for data in [np.arange(12,dtype=np.float32).reshape(3,4)[:,::-1], np.asfortranarray(np.arange(12,dtype=np.float32).reshape(3,4)), np.broadcast_to(np.float32(.5),(2,3))]:
            session = _native.ImageSession()
            i = session.create_image(data,config())
            snap = session.snapshot(i)
            np.testing.assert_array_equal(snap,data)
            snap[:] = 9
            np.testing.assert_array_equal(session.snapshot(i),data)
            session.close()

    def test_revision_budget_and_permanent_close(self):
        session = _native.ImageSession(max_images=1,max_bytes=16)
        i = session.create_image(np.zeros((2,2),np.float32),config())
        with self.assertRaises(ValueError):
            session.create_image(np.zeros((1,1),np.float32),config())
        with self.assertRaises(ValueError):
            session.set_data(i,99,np.ones((2,2),np.float32))
        self.assertEqual(session.info(i)['revision'],0)
        session.set_data(i,0,np.ones((2,2),np.float32))
        self.assertEqual(session.info(i)['revision'],1)
        with self.assertRaises(ValueError):
            session.set_data(i,1,np.zeros((3,3),np.float32))
        self.assertEqual(session.info(i)['revision'],1)
        self.assertTrue(session.remove_image(i))
        j = session.create_image(np.zeros((1,1),np.float32),config())
        self.assertGreater(j,i)
        session.close();session.close()
        self.assertTrue(session.stats()['closed'])
        with self.assertRaises(RuntimeError):
            session.create_image(np.zeros((1,1),np.float32),config())

    def test_dtype_mask_shape_and_nonfinite_refused(self):
        session = _native.ImageSession()
        for data in [np.ones((2,2),np.float64), np.ones((2,2,2),np.uint8), np.zeros((0,2),np.float32), np.array([[np.inf]],np.float32), np.ma.array([[1]],dtype=np.float32)]:
            with self.assertRaises((TypeError,ValueError)):
                session.create_image(data,config())
        self.assertEqual(session.stats()['live_images'],0)

    def test_straight_rgba_is_owned_and_premultiplied_once(self):
        session = _native.ImageSession()
        data = np.array([[[128,128,128,128],[255,0,255,0]]],np.uint8)
        i = session.create_image(data,config())
        np.testing.assert_array_equal(session.snapshot(i), [[[64,64,64,128],[0,0,0,0]]])
        data[:] = 255
        np.testing.assert_array_equal(session.snapshot(i), [[[64,64,64,128],[0,0,0,0]]])
        self.assertEqual(session.stats()['accepted_data_bytes'],8)

    def test_style_noop_and_lut_changes_do_not_accept_matrix(self):
        session = _native.ImageSession()
        i = session.create_image(np.zeros((1,2),np.float32),config())
        before = session.stats()['accepted_data_bytes']
        self.assertEqual(session.set_style(i,0,config())['revision'],0)
        changed=config();changed['origin']='upper'
        self.assertEqual(session.set_style(i,0,changed)['revision'],1)
        self.assertEqual(session.stats()['accepted_data_bytes'],before)

    def test_invalid_style_and_resize_are_atomic(self):
        session = _native.ImageSession()
        i = session.create_image(np.ones((1,2),np.float32),config())
        for bounds in [(1.,0.,False),(-3e38,3e38,False),(0.,float('nan'),False),(0.,1e-50,False)]:
            bad = config();bad['norm'] = bounds
            with self.assertRaises(ValueError):
                session.set_style(i,0,bad)
            self.assertEqual(session.info(i)['revision'],0)
        session.set_data(i,0,np.full((3,4,3),128,np.uint8))
        self.assertEqual(session.info(i)['dims'],(3,4))
        np.testing.assert_array_equal(session.snapshot(i),np.full((3,4,4),[128,128,128,255],np.uint8))

    def test_image_native_module_is_extracted_binary(self):
        import os
        from pathlib import Path
        artifact = os.environ.get('GX_BINDING_ARTIFACT')
        self.assertIsNotNone(artifact,'boundary gate must supply extracted artifact root')
        module = Path(_native.__file__).resolve()
        self.assertEqual(module.suffix,'.pyd')
        self.assertTrue(module.is_relative_to(Path(artifact).resolve()))
