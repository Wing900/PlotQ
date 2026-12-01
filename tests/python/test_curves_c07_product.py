"""Real-wheel standard curved/compound Path product acceptance."""
import unittest
import numpy as np
import matplotlib
matplotlib.use('module://matplotlib_gx.frontend.backend',force=True)
from matplotlib import pyplot as plt
from matplotlib.path import Path
from matplotlib.patches import PathPatch, Wedge, Ellipse


class CurveContracts(unittest.TestCase):
    def tearDown(self): plt.close('all')

    def figure(self):
        fig,ax=plt.subplots(figsize=(4,4),dpi=96)
        ax.set(xlim=(-1.2,1.2),ylim=(-1.2,1.2))
        return fig,ax

    def color(self,fig,ax,point,rgb):
        p=fig.canvas.buffer_rgba();x,y=np.rint(ax.transData.transform(point)).astype(int)
        np.testing.assert_allclose(p[-1-y,x,:3],rgb,atol=3)

    def test_pie_official_wedges_labels_and_updates(self):
        fig,ax=self.figure()
        wedges,texts=ax.pie([1,1],colors=['red','blue'],labels=['A','B'],wedgeprops={'edgecolor':'none'})
        self.assertTrue(all(type(w)is Wedge for w in wedges));self.assertEqual(len(texts),2)
        fig.canvas.draw();self.color(fig,ax,(0,.5),[255,0,0]);self.color(fig,ax,(0,-.5),[0,0,255])
        before=fig.canvas._gx_fills.stats()['accepted_data_bytes'];fig.canvas.draw()
        self.assertEqual(fig.canvas._gx_fills.stats()['accepted_data_bytes'],before)
        wedges[0].set_facecolor('lime');fig.canvas.draw();self.color(fig,ax,(0,.5),[0,255,0])
        wedges[0].set_radius(.6);fig.canvas.draw();self.color(fig,ax,(0,.8),[255]*3)
        plt.close(fig);self.assertTrue(fig.canvas._gx_fills.stats()['closed'])

    def test_wedge_annulus_and_ellipse_curves(self):
        fig,ax=self.figure()
        ring=Wedge((0,0),1,0,360,width=.3,facecolor='red',edgecolor='none');ax.add_patch(ring)
        ellipse=Ellipse((0,0),.6,.4,facecolor='blue',edgecolor='none');ax.add_patch(ellipse)
        fig.canvas.draw();self.color(fig,ax,(.85,0),[255,0,0]);self.color(fig,ax,(.5,0),[255]*3);self.color(fig,ax,(0,0),[0,0,255])
        ring.set_width(.5);fig.canvas.draw();self.color(fig,ax,(.6,0),[255,0,0])
        ax.invert_xaxis();fig.set_dpi(144);fig.canvas.draw();self.color(fig,ax,(.85,0),[255,0,0])
        ring.remove();ellipse.remove();fig.canvas.draw()
        self.assertEqual(fig.canvas._gx_fills.stats()['live_collections'],0)

    def test_compound_winding_holes_islands_and_dummy(self):
        fig,ax=self.figure()
        outer=np.array([[-1,-1],[1,-1],[1,1],[-1,1],[99,99]],float)
        inner=np.array([[-.6,-.6],[-.6,.6],[.6,.6],[.6,-.6],[99,99]],float)
        island=np.array([[-.2,-.2],[.2,-.2],[.2,.2],[-.2,.2],[99,99]],float)
        codes=np.tile(np.array([1,2,2,2,79],np.uint8),3)
        patch=PathPatch(Path(np.concatenate([outer,inner,island]),codes),facecolor='red',edgecolor='none');ax.add_patch(patch)
        fig.canvas.draw();self.color(fig,ax,(.8,0),[255,0,0]);self.color(fig,ax,(.4,0),[255]*3);self.color(fig,ax,(0,0),[255,0,0])
        patch.set_path(Path(np.concatenate([island,inner,outer]),codes));fig.canvas.draw()
        self.color(fig,ax,(.4,0),[255]*3);self.color(fig,ax,(0,0),[255,0,0])

    def test_contour_lines_and_filled_hole_cmap(self):
        fig,ax=self.figure();v=np.linspace(-1,1,41);x,y=np.meshgrid(v,v);z=x*x+y*y
        contour=ax.contourf(x,y,z,levels=[.2,.6,1.1],colors=['red','blue'])
        self.assertEqual(type(contour).__name__,'QuadContourSet')
        fig.canvas.draw();self.color(fig,ax,(0,0),[255]*3);self.color(fig,ax,(.6,0),[255,0,0]);self.color(fig,ax,(.9,0),[0,0,255])
        contour.remove()
        lines=ax.contour(x,y,z,levels=[.36],colors=['red'],linewidths=6)
        fig.canvas.draw();self.color(fig,ax,(.6,0),[255,0,0]);self.color(fig,ax,(0,0),[255]*3)
        lines.set_edgecolor('blue');fig.canvas.draw();self.color(fig,ax,(.6,0),[0,0,255])

    def test_quadratic_cubic_boundary_and_failed_replacement(self):
        fig,ax=self.figure()
        path=Path([[-.9,-.5],[-.5,1],[.5,1],[.9,-.5],[0,-.9],[-.9,-.5],[9,9]],
                  [1,4,4,4,3,3,79])
        patch=PathPatch(path,facecolor='red',edgecolor='blue',linewidth=3);ax.add_patch(patch)
        fig.canvas.draw();self.color(fig,ax,(0,0),[255,0,0]);old=fig.canvas.buffer_rgba()
        patch.set_path(Path([[-1,-1],[1,1],[-1,1],[1,-1],[-1,-1]]))
        with self.assertRaises(ValueError):fig.canvas.draw()
        np.testing.assert_array_equal(fig.canvas.buffer_rgba(),old)
        patch.set_path(path);fig.canvas.draw();np.testing.assert_array_equal(fig.canvas.buffer_rgba(),old)
