"""Native bulk grid ownership, style/geometry isolation and guarded failures."""
import unittest
import numpy as np
from matplotlib_gx import _native

class GridBoundary(unittest.TestCase):
    def coordinates(self):
        x,y=np.meshgrid(np.arange(3,dtype=float),np.arange(3,dtype=float))
        return np.stack([x,y],axis=-1)

    def test_owned_strides_style_view_revision_and_close(self):
        fills=_native.FillSession();xy=np.asfortranarray(self.coordinates())[::-1]
        rgba=np.array([[1.,0,0,1],[0,0,1,1],[0,1,0,1],[1,1,0,1]])[::-1]
        xy.flags.writeable=False;rgba.flags.writeable=False
        grid=_native.RenderGrid(fills,xy,rgba)
        self.assertEqual(grid.info()['cells'],4);self.assertEqual(fills.stats()['accepted_data_bytes'],144)
        grid.sync(fills);self.assertEqual(grid.info()['rebuilds'],1)
        grid.sync(fills,facecolors=np.array([[0.,0.,1.,1.]]));self.assertEqual(grid.info()['rebuilds'],1)
        grid.sync(fills,snap_transform=(100.,-100.,.5,200.5));self.assertEqual(grid.info()['rebuilds'],2)
        self.assertEqual(fills.stats()['accepted_data_bytes'],144)
        before=grid.info();stats=fills.stats()
        with self.assertRaises(ValueError):grid.sync(_native.FillSession())
        self.assertEqual(grid.info(),before);self.assertEqual(fills.stats(),stats)
        for color in [(0,255,0,255),(255,255,255,255)]:
            with self.assertRaises(ValueError):fills.set_color(before['id'],before['revision'],color)
        with self.assertRaises(ValueError):fills.set_paths(before['id'],before['revision'],[])
        with self.assertRaises(ValueError):fills.set_color(before['id'],before['revision']+1,(0,255,0,255))
        self.assertEqual(grid.info(),before);self.assertEqual(fills.stats(),stats)
        grid.sync(fills,snap_transform=(100.,-100.,.5,200.5));self.assertEqual(grid.info(),before)
        grid.close(fills);grid.close(fills);self.assertEqual(fills.stats()['live_collections'],0)
        with self.assertRaises(RuntimeError):grid.sync(fills)
        fills.close()

    def test_dtype_shape_mask_nonfinite_and_atomic_replacement(self):
        fills=_native.FillSession();xy=self.coordinates();rgba=np.array([[1.,0,0,1]])
        bad=[(xy.astype(np.float32),rgba),(xy.reshape(-1,2),rgba),(np.ma.array(xy),rgba),
             (xy,rgba.astype(np.float32)),(xy,np.ma.array(rgba)),(xy,np.ones((3,4))),
             (xy,np.ones((1,3))),(xy,np.array([[1.,0,0,np.nan]]))]
        for coords,colors in bad:
            with self.assertRaises((TypeError,ValueError)):_native.RenderGrid(fills,coords,colors)
            self.assertEqual(fills.stats()['accepted_data_bytes'],0);self.assertEqual(fills.stats()['live_collections'],0)
        grid=_native.RenderGrid(fills,xy,rgba);before=grid.info();stats=fills.stats()
        nonfinite=xy.copy();nonfinite[0,0,0]=np.nan
        for changes in [dict(coordinates=nonfinite),dict(facecolors=np.ones((3,4))),dict(snap_transform=(0.,1.,0.,0.))]:
            with self.assertRaises(ValueError):grid.sync(fills,**changes)
            self.assertEqual(grid.info(),before);self.assertEqual(fills.stats(),stats)
        bowtie=np.array([[[0.,0.],[1.,1.]],[[1.,0.],[0.,1.]]])
        with self.assertRaises(ValueError):grid.sync(fills,coordinates=bowtie)
        self.assertEqual(grid.info(),before);self.assertEqual(fills.stats(),stats)
        grid.sync(fills,coordinates=xy+1);self.assertEqual(fills.stats()['accepted_data_bytes'],288)
        grid.close(fills);fills.close()

    def test_snap_collapse_empty_colors_and_closed_authority(self):
        fills=_native.FillSession();xy=self.coordinates();rgba=np.empty((0,4))
        grid=_native.RenderGrid(fills,xy,rgba,(.001,.001,0.,0.))
        self.assertEqual(grid.info()['cells'],4);self.assertTrue(grid.info()['snap'])
        grid.sync(fills,facecolors=np.array([[1.,0.,0.,1.]]),snap_transform=(.001,.001,0.,0.))
        self.assertEqual(grid.info()['rebuilds'],1)
        grid.sync(fills);self.assertEqual(grid.info()['rebuilds'],2);self.assertFalse(grid.info()['snap'])
        self.assertEqual(fills.stats()['accepted_data_bytes'],144)
        fills.close()
        with self.assertRaises(RuntimeError):grid.sync(fills)
        grid.close(fills);self.assertTrue(grid.info()['closed'])
        with self.assertRaises(RuntimeError):_native.RenderGrid(fills,xy,rgba)
