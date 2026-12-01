"""Real-wheel standard QuadMesh/PolyQuadMesh acceptance, no fallback renderer."""
import unittest
import numpy as np
import matplotlib
matplotlib.use('module://matplotlib_gx.frontend.backend',force=True)
from matplotlib import pyplot as plt
from matplotlib.colors import ListedColormap
from matplotlib.collections import QuadMesh,PolyQuadMesh

class GridContracts(unittest.TestCase):
    def tearDown(self):plt.close('all')
    def figure(self):
        fig,ax=plt.subplots(figsize=(4,4),dpi=96);ax.set(xlim=(0,2),ylim=(0,2));return fig,ax
    def color(self,fig,ax,p,rgb):
        x,y=np.rint(ax.transData.transform(p)).astype(int)
        np.testing.assert_allclose(fig.canvas.buffer_rgba()[-1-y,x,:3],rgb,atol=3)

    def test_flat_official_quadmesh_mapping_and_updates(self):
        fig,ax=self.figure();mesh=ax.pcolormesh([0,1,2],[0,1,2],[[0,1],[1,0]],cmap=ListedColormap(['red','blue']),vmin=0,vmax=1)
        self.assertIs(type(mesh),QuadMesh);fig.canvas.draw();self.color(fig,ax,(.5,.5),[255,0,0]);self.color(fig,ax,(1.5,.5),[0,0,255])
        before=fig.canvas._gx_fills.stats()['accepted_data_bytes'];fig.canvas.draw()
        self.assertEqual(before,fig.canvas._gx_fills.stats()['accepted_data_bytes']);self.assertEqual(fig.canvas._gx_receipt['fill_geometry_bytes'],0)
        mesh.set_array(np.array([[1.,0.],[0.,1.]]));fig.canvas.draw();self.color(fig,ax,(.5,.5),[0,0,255])
        self.assertEqual(before,fig.canvas._gx_fills.stats()['accepted_data_bytes']);self.assertEqual(fig.canvas._gx_receipt['fill_geometry_bytes'],0)
        mesh.set_cmap(ListedColormap(['lime','gold']));mesh.set_clim(-1,1);fig.canvas.draw();self.color(fig,ax,(.5,.5),[255,215,0])
        mesh.remove();fig.canvas.draw();self.assertEqual(fig.canvas._gx_fills.stats()['live_collections'],0)

    def test_nearest_auto_rgba_and_masked_faces(self):
        fig,ax=self.figure();rgba=np.array([[[1.,0,0,1],[0,0,1,.5]],[[0,1,0,1],[1,0,0,0]]])
        mesh=ax.pcolormesh([.5,1.5],[.5,1.5],rgba,shading='nearest')
        self.assertEqual(mesh.get_coordinates().shape,(3,3,2));fig.canvas.draw()
        self.color(fig,ax,(.5,.5),[255,0,0]);self.color(fig,ax,(1.5,.5),[187,187,255]);self.color(fig,ax,(1.5,1.5),[255]*3)
        mesh.remove();masked=np.ma.array([[0.,1.],[1.,0.]],mask=[[1,0],[0,0]])
        mesh=ax.pcolormesh(masked,shading='auto',cmap=ListedColormap(['red','blue']),vmin=0,vmax=1)
        fig.canvas.draw();self.color(fig,ax,(.5,.5),[255]*3);self.color(fig,ax,(1.5,.5),[0,0,255])
        mesh.set_array(np.zeros((2,2)));fig.canvas.draw();self.color(fig,ax,(.5,.5),[255,0,0])

    def test_pcolor_official_masks_paths_and_edges(self):
        fig,ax=self.figure();masked=np.ma.array([[0.,1.],[1.,0.]],mask=[[1,0],[0,0]])
        mesh=ax.pcolor([0,1,2],[0,1,2],masked,cmap=ListedColormap(['red','blue']),vmin=0,vmax=1,edgecolors='black',linewidth=2)
        self.assertIs(type(mesh),PolyQuadMesh);self.assertEqual(len(mesh.get_paths()),3)
        fig.canvas.draw();self.color(fig,ax,(.5,.5),[255]*3);self.color(fig,ax,(1.5,.5),[0,0,255])
        mesh.set_array(np.zeros((2,2)));self.assertEqual(len(mesh.get_paths()),4)
        fig.canvas.draw();self.color(fig,ax,(.5,.5),[255,0,0]);self.color(fig,ax,(1,.5),[0,0,0])
        ax.clear();fig.canvas.draw();self.assertEqual(fig.canvas._gx_fills.stats()['live_collections'],0)

    def test_snap_view_reverse_dpi_and_close_retain_source(self):
        fig,ax=self.figure();mesh=ax.pcolormesh([[0.,1.],[1.,0.]],cmap=ListedColormap(['red','blue']))
        ax.set_position([48.5/384,49.5/384,288/384,288/384]);ax.set_axis_off()
        self.assertTrue(mesh.get_snap());fig.canvas.draw();before=fig.canvas._gx_fills.stats()['accepted_data_bytes']
        pixels=fig.canvas.buffer_rgba()
        # Official floor(v+.5), after the display-Y flip: left48.5 ->49,
        # bottom49.5 ->49. Ties-to-even and bottom-up rounding fail this pair.
        np.testing.assert_array_equal(pixels[-1-100,48,:3],[255]*3)
        np.testing.assert_array_equal(pixels[-1-49,60,:3],[255,0,0])
        np.testing.assert_array_equal(pixels[-1-48,60,:3],[255]*3)
        ax.set_xlim(2,0);ax.set_ylim(2,0);fig.set_dpi(144);fig.canvas.draw();self.color(fig,ax,(.5,.5),[255,0,0])
        self.assertEqual(before,fig.canvas._gx_fills.stats()['accepted_data_bytes'])
        mesh.set_snap(False);fig.canvas.draw();before_geometry=fig.canvas._gx_receipt['fill_geometry_bytes']
        self.assertGreater(before_geometry,0);ax.set_xlim(2.1,-.1);fig.canvas.draw()
        self.assertEqual(fig.canvas._gx_receipt['fill_geometry_bytes'],0)
        plt.close(fig);self.assertTrue(fig.canvas._gx_fills.stats()['closed'])

    def test_order_clip_and_rejection_preserve_pixels(self):
        fig,ax=self.figure();mesh=ax.pcolormesh([[0.,0.],[0.,0.]],cmap=ListedColormap(['red']),zorder=1)
        line,=ax.plot([0,2],[1,1],color='blue',linewidth=8,zorder=2)
        fig.canvas.draw();self.color(fig,ax,(.5,1),[0,0,255]);old=fig.canvas.buffer_rgba()
        mesh.set_edgecolor('black')
        with self.assertRaises(ValueError):fig.canvas.draw()
        np.testing.assert_array_equal(fig.canvas.buffer_rgba(),old)
        mesh.set_edgecolor('none');fig.canvas.draw();np.testing.assert_array_equal(fig.canvas.buffer_rgba(),old)
        mesh.set_snap(None)
        with self.assertRaises(ValueError):fig.canvas.draw()
        np.testing.assert_array_equal(fig.canvas.buffer_rgba(),old)
        mesh.set_snap(True);fig.canvas.draw();np.testing.assert_array_equal(fig.canvas.buffer_rgba(),old)
        from matplotlib.transforms import Bbox
        bounds=ax.bbox;mesh.set_clip_box(Bbox.from_extents(bounds.x0,bounds.y0,(bounds.x0+bounds.x1)/2,bounds.y1))
        line.remove();fig.canvas.draw();self.color(fig,ax,(.5,.5),[255,0,0]);self.color(fig,ax,(1.5,.5),[255]*3)
        mesh.remove();bad=ax.pcolormesh([[0.,1.],[1.,0.]],shading='gouraud')
        old=fig.canvas.buffer_rgba()
        with self.assertRaises(ValueError):fig.canvas.draw()
        np.testing.assert_array_equal(fig.canvas.buffer_rgba(),old);bad.remove();fig.canvas.draw()

    def test_concave_unstructured_cells_and_coordinate_masks(self):
        fig,ax=self.figure();x=np.array([[0.,2.],[0.,.4]]);y=np.array([[0.,0.],[2.,.4]])
        mesh=ax.pcolormesh(x,y,[[1.]],cmap=ListedColormap(['red']),snap=False)
        fig.canvas.draw();self.color(fig,ax,(.1,.1),[255,0,0]);self.color(fig,ax,(1.5,1.5),[255]*3)
        mesh.remove();x,y=np.meshgrid([0.,1.,2.],[0.,1.,2.]);x=np.ma.array(x,mask=False);x.mask[0,0]=True
        mesh=ax.pcolor(x,y,[[0.,1.],[1.,0.]],cmap=ListedColormap(['red','blue']),vmin=0,vmax=1)
        self.assertEqual(len(mesh.get_paths()),3);fig.canvas.draw();self.color(fig,ax,(.5,.5),[255]*3);self.color(fig,ax,(1.5,.5),[0,0,255])
