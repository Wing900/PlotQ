"""Standard transparent stroke acceptance on the extracted real wheel."""
import unittest
import numpy as np
import matplotlib
matplotlib.use('module://matplotlib_gx.frontend.backend',force=True)
from matplotlib import pyplot as plt
from matplotlib.patches import Polygon
from matplotlib.collections import LineCollection


def blend(fg,alpha,bg=(1.,1.,1.)):
    fg,bg=np.asarray(fg),np.asarray(bg)
    linear=lambda c:np.where(c<=.04045,c/12.92,((c+.055)/1.055)**2.4)
    c=linear(fg)*alpha+linear(bg)*(1-alpha)
    return np.rint(255*np.where(c<=.0031308,c*12.92,1.055*c**(1/2.4)-.055))

class AlphaContracts(unittest.TestCase):
    def tearDown(self):plt.close('all')
    def figure(self):
        fig,ax=plt.subplots(figsize=(4,4),dpi=96);ax.set(xlim=(0,1),ylim=(0,1));ax.set_axis_off();return fig,ax
    def color(self,fig,ax,p,rgb):
        x,y=np.rint(ax.transData.transform(p)).astype(int)
        np.testing.assert_allclose(fig.canvas.buffer_rgba()[-1-y,x,:3],rgb,atol=3)

    def test_curved_outline_alpha_retention_and_native_atomic_style(self):
        from matplotlib.patches import Circle
        from matplotlib_gx import _native
        fig,ax=self.figure();circle=Circle((.5,.5),.3,facecolor='none',edgecolor=(1,0,0,.5),linewidth=10)
        ax.add_patch(circle);fig.canvas.draw();self.color(fig,ax,(.5,.8),blend((1,0,0),.5))
        before=[s.stats()['accepted_data_bytes']for s in(fig.canvas._gx_session,fig.canvas._gx_fills)]
        circle.set_edgecolor((0,0,1,.25));fig.canvas.draw();self.color(fig,ax,(.5,.8),blend((0,0,1),.25))
        circle.set_alpha(.75);fig.canvas.draw();self.color(fig,ax,(.5,.8),blend((0,0,1),.75))
        self.assertEqual(before,[s.stats()['accepted_data_bytes']for s in(fig.canvas._gx_session,fig.canvas._gx_fills)])
        fills,lines=_native.FillSession(),_native.LineSession();xy=np.array([[0.,0.],[1.,0.],[0.,1.],[0.,0.]])
        path=_native.RenderPath(fills,lines,xy,None,(100.,100.),(0,0,0,0),(1.,0.,0.,.5),2.)
        old=(path.info(),fills.stats(),lines.stats())
        with self.assertRaises(ValueError):path.sync(fills,lines,(100.,100.),(0,0,0,0),(0.,0.,1.,float('nan')),2.)
        self.assertEqual((path.info(),fills.stats(),lines.stats()),old)
        path.close(fills,lines);self.assertEqual(lines.stats()['live_lines'],0)

    def test_self_retrace_once_and_distinct_artists_source_over(self):
        fig,ax=self.figure();line,=ax.plot([.15,.85,.15],[.5,.5,.5],color='red',alpha=.5,linewidth=16,solid_capstyle='round')
        fig.canvas.draw();self.color(fig,ax,(.5,.5),blend((1,0,0),.5))
        self.assertEqual(fig.canvas._gx_receipt['submissions'],1);self.assertGreater(fig.canvas._gx_receipt['render_passes'],1)
        second,=ax.plot([.15,.85],[.5,.5],color='red',alpha=.5,linewidth=16)
        fig.canvas.draw();self.color(fig,ax,(.5,.5),blend((1,0,0),.75))
        second.set_alpha(1);fig.canvas.draw();self.color(fig,ax,(.5,.5),[255,0,0])
        second.set_alpha(0);fig.canvas.draw();self.color(fig,ax,(.5,.5),blend((1,0,0),.5))
        line.set_alpha(0);fig.canvas.draw();self.color(fig,ax,(.5,.5),[255]*3)

    def test_style_rgba_override_residency_and_opaque_fast_path(self):
        fig,ax=self.figure();line,=ax.plot([.15,.85],[.5,.5],color=(.2,.4,.8,.35),linewidth=14)
        fig.canvas.draw();self.color(fig,ax,(.5,.5),blend((.2,.4,.8),.35))
        before=fig.canvas._gx_session.stats()['accepted_data_bytes'];fig.canvas.draw()
        self.assertEqual(fig.canvas._gx_session.stats()['accepted_data_bytes'],before)
        line.set_alpha(.6);fig.canvas.draw();self.color(fig,ax,(.5,.5),blend((.2,.4,.8),.6))
        self.assertEqual(fig.canvas._gx_session.stats()['accepted_data_bytes'],before)
        line.set_alpha(1);fig.canvas.draw();self.color(fig,ax,(.5,.5),[51,102,204]);self.assertEqual(fig.canvas._gx_receipt['render_passes'],1)
        line.set_alpha(None);fig.canvas.draw();self.color(fig,ax,(.5,.5),blend((.2,.4,.8),.35))
        ax.invert_xaxis();fig.set_dpi(144);fig.canvas.draw();self.color(fig,ax,(.5,.5),blend((.2,.4,.8),.35))
        self.assertEqual(fig.canvas._gx_session.stats()['accepted_data_bytes'],before)
        line.remove();fig.canvas.draw();self.assertEqual(fig.canvas._gx_session.stats()['live_lines'],0)
        plt.close(fig);self.assertTrue(fig.canvas._gx_session.stats()['closed'])

    def test_dash_overlap_never_accumulates_within_one_path(self):
        fig,ax=self.figure();ax.plot([.1,.9,.1],[.5,.5,.5],'--',color='red',alpha=.5,linewidth=10,dash_capstyle='round')
        fig.canvas.draw();pixels=fig.canvas.buffer_rgba();a,b=np.rint(ax.transData.transform([[.2,.5],[.8,.5]])).astype(int)
        row=pixels[-1-a[1],a[0]:b[0],:3];green=row[:,1]
        self.assertGreater(np.count_nonzero(np.abs(green.astype(float)-blend((1,0,0),.5)[1])<=3),8)
        self.assertGreaterEqual(int(green.min()),int(blend((1,0,0),.5)[1])-3)
        np.testing.assert_array_equal(row[:,0],np.full(len(row),255))

    def test_transparent_path_collection_and_fill_between_borders(self):
        fig,ax=self.figure();patch=Polygon([[.2,.2],[.8,.2],[.8,.8],[.2,.8]],facecolor='lime',edgecolor=(0,0,1,.5),linewidth=12)
        ax.add_patch(patch);fig.canvas.draw();self.color(fig,ax,(.205,.5),blend((0,0,1),.5,(0,1,0)))
        patch.remove();lines=LineCollection([[[.2,.3],[.8,.3]],[[.2,.7],[.8,.7]]],colors=[(1,0,0,.5),(0,0,1,.25)],linewidths=12)
        ax.add_collection(lines);fig.canvas.draw();self.color(fig,ax,(.5,.3),blend((1,0,0),.5));self.color(fig,ax,(.5,.7),blend((0,0,1),.25))
        lines.remove();band=ax.fill_between([.2,.8],.3,.7,facecolor='none',edgecolor=(1,0,0,.5),linewidth=10)
        fig.canvas.draw();self.color(fig,ax,(.5,.3),blend((1,0,0),.5));band.remove();fig.canvas.draw()
        self.assertEqual(fig.canvas._gx_fills.stats()['live_collections'],0)

    def test_mixed_order_clip_marker_and_failed_draw_preserves_pixels(self):
        fig,ax=self.figure();image=ax.imshow(np.full((2,2,3),(0,255,0),np.uint8),extent=(0,1,0,1),origin='lower',interpolation='nearest',zorder=0)
        line,=ax.plot([.1,.9],[.5,.5],color='red',alpha=.5,linewidth=18,zorder=2)
        fig.canvas.draw();self.color(fig,ax,(.5,.5),blend((1,0,0),.5,(0,1,0)))
        marker=ax.scatter([.5],[.5],s=500,color='blue',zorder=3)
        fig.canvas.draw();self.color(fig,ax,(.5,.5),[0,0,255]);old=fig.canvas.buffer_rgba()
        line.set_gapcolor('gold')
        with self.assertRaises(ValueError):fig.canvas.draw()
        np.testing.assert_array_equal(fig.canvas.buffer_rgba(),old)
        line.set_gapcolor(None);fig.canvas.draw();np.testing.assert_array_equal(fig.canvas.buffer_rgba(),old)
        marker.remove();image.set_zorder(4);fig.canvas.draw();self.color(fig,ax,(.5,.5),[0,255,0])
        image.remove()
        from matplotlib.transforms import Bbox
        bounds=ax.bbox;line.set_clip_box(Bbox.from_extents(bounds.x0,bounds.y0,(bounds.x0+bounds.x1)/2,bounds.y1))
        fig.canvas.draw();self.color(fig,ax,(.3,.5),blend((1,0,0),.5));self.color(fig,ax,(.7,.5),[255]*3)
        ax.clear();fig.canvas.draw();self.assertEqual(fig.canvas._gx_session.stats()['live_lines'],0)
