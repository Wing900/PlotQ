"""General official MarkerStyle paths on the extracted real GX wheel."""
import unittest
import numpy as np
import matplotlib
matplotlib.use('module://matplotlib_gx.frontend.backend',force=True)
from matplotlib import pyplot as plt
from matplotlib.markers import MarkerStyle
from matplotlib.path import Path
from matplotlib.transforms import Affine2D

class MarkerPaths(unittest.TestCase):
    def tearDown(self):plt.close('all')
    def figure(self):
        fig,ax=plt.subplots(figsize=(4,4),dpi=96);ax.set(xlim=(0,1),ylim=(0,1));ax.set_axis_off();return fig,ax
    def color(self,fig,ax,point,rgb):
        x,y=np.rint(ax.transData.transform(point)).astype(int)
        np.testing.assert_allclose(fig.canvas.buffer_rgba()[-1-y,x,:3],rgb,atol=3)
    def source(self,fig):
        s=fig.canvas._gx_collections.stats();return s['accepted_data_bytes'],s['accepted_glyph_bytes']

    def test_builtin_glyph_catalog_and_fixed_pixel_marker(self):
        fig,ax=self.figure()
        for code in ('v','<','>','1','2','3','4','p','P','*','h','H','+','x','X','D','d','8','.'):
            with self.subTest(marker=code):
                line,=ax.plot([.5],[.5],linestyle='None',marker=code,markersize=30,color='red')
                fig.canvas.draw();self.assertGreater(np.count_nonzero(fig.canvas.buffer_rgba()[:,:,:3]!=255),10)
                line.remove()
        pixel,=ax.plot([.5],[.5],linestyle='None',marker=',',markersize=2,color='red',markeredgewidth=8)
        fig.canvas.draw();first=fig.canvas.buffer_rgba();pixel.set_markersize(80);fig.canvas.draw()
        np.testing.assert_array_equal(first,fig.canvas.buffer_rgba())
        self.assertGreater(np.count_nonzero(first[:,:,:3]!=255),0)

    def test_custom_path_affine_marker_transform(self):
        fig,ax=self.figure();path=Path.unit_regular_polygon(3)
        marker=MarkerStyle(path,transform=Affine2D().rotate_deg(33).skew_deg(15,0).translate(.1,0))
        line,=ax.plot([.3,.7],[.5,.5],linestyle='None',marker=marker,markersize=35,markerfacecolor='red',markeredgecolor='none')
        fig.canvas.draw();old=fig.canvas.buffer_rgba();self.color(fig,ax,(.3,.5),[255,0,0])
        line.set_marker(MarkerStyle(path,transform=Affine2D().scale(-1,1).rotate_deg(20)))
        fig.canvas.draw();self.assertGreater(np.count_nonzero(old!=fig.canvas.buffer_rgba()),100)
        self.assertEqual(fig.canvas._gx_collections.stats()['live_points'],2)

    def test_compound_nonzero_self_crossing_and_mathtext_path(self):
        fig,ax=self.figure()
        xy=[[-.5,-.5],[.5,-.5],[.5,.5],[-.5,.5],[0,0],[.2,.2],[.2,-.2],[-.2,-.2],[-.2,.2],[0,0]]
        codes=[1,2,2,2,79,1,2,2,2,79]
        line,=ax.plot([.5],[.5],linestyle='None',marker=Path(xy,codes),markersize=80,markerfacecolor='red',markeredgecolor='none')
        fig.canvas.draw();self.color(fig,ax,(.5,.5),[255]*3);self.color(fig,ax,(.6,.5),[255,0,0])
        line.set_marker(Path([[0,.5],[.3,-.5],[-.5,.1],[.5,.1],[-.3,-.5],[0,.5]]))
        fig.canvas.draw();self.assertGreater(np.count_nonzero(fig.canvas.buffer_rgba()[:,:,:3]!=255),100)
        line.set_marker('$A$');fig.canvas.draw();self.assertGreater(np.count_nonzero(fig.canvas.buffer_rgba()[:,:,:3]!=255),100)

    def test_half_fill_direction_alpha_and_global_point_order(self):
        fig,ax=self.figure();line,=ax.plot([.45,.55],[.5,.5],linestyle='None',marker='s',fillstyle='left',markersize=40,
            markerfacecolor='red',markerfacecoloralt='blue',markeredgecolor='none')
        fig.canvas.draw();self.color(fig,ax,(.5,.5),[0,0,255])
        self.assertEqual(fig.canvas._gx_receipt['marker_draw_calls'],2)
        self.assertEqual(fig.canvas._gx_collections.stats()['live_points'],2)
        line.set_markerfacecoloralt((0,0,1,.5));fig.canvas.draw();self.color(fig,ax,(.5,.5),[188,0,188])
        line.set_data([.5],[.5]);line.set_markersize(80);line.set_markerfacecoloralt('blue')
        for fill,red,blue in [('left',(.4,.5),(.6,.5)),('right',(.6,.5),(.4,.5)),('top',(.5,.6),(.5,.4)),('bottom',(.5,.4),(.5,.6))]:
            line.set_fillstyle(fill);fig.canvas.draw();self.color(fig,ax,red,[255,0,0]);self.color(fig,ax,blue,[0,0,255])

    def test_scatter_half_markerstyle_uses_official_primary_only(self):
        fig,ax=self.figure();ax.scatter([.5],[.5],s=6400,marker=MarkerStyle('s',fillstyle='left'),c='red',edgecolors='none')
        fig.canvas.draw();self.color(fig,ax,(.4,.5),[255,0,0]);self.color(fig,ax,(.6,.5),[255]*3)
        self.assertEqual(fig.canvas._gx_receipt['marker_draw_calls'],1)

    def test_set_marker_fillstyle_original_vertices_and_markevery(self):
        fig,ax=self.figure();line,=ax.plot([.2,.4,.6,.8],[.5]*4,linestyle='None',marker='D',markersize=20,markevery=[0,2],color='red')
        fig.canvas.draw();self.color(fig,ax,(.2,.5),[255,0,0]);self.color(fig,ax,(.4,.5),[255]*3)
        self.assertEqual(fig.canvas._gx_collections.stats()['live_points'],2)
        line.set_drawstyle('steps-post');line.set_marker(MarkerStyle('^',fillstyle='bottom'));line.set_markerfacecoloralt('blue')
        fig.canvas.draw();self.assertEqual(fig.canvas._gx_collections.stats()['live_points'],2)
        line.set_markevery(slice(None));fig.canvas.draw();self.assertEqual(fig.canvas._gx_collections.stats()['live_points'],4)
        line.set_markevery(.15);fig.canvas.draw();self.assertGreater(fig.canvas._gx_collections.stats()['live_points'],0)

    def test_vector_scatter_masks_colors_size_and_updates(self):
        fig,ax=self.figure();x=np.ma.array([.2,.5,.8],mask=[False,True,False])
        artist=ax.scatter(x,[.5]*3,s=[300,600,900],c=[0,.5,1],cmap='viridis',marker='D',edgecolors='none')
        fig.canvas.draw();self.assertEqual(fig.canvas._gx_collections.stats()['live_points'],2)
        self.color(fig,ax,(.2,.5),np.rint(artist.get_facecolors()[0,:3]*255))
        before=self.source(fig);artist.set_cmap('plasma');artist.set_clim(-1,2);fig.canvas.draw();self.assertEqual(before,self.source(fig))
        artist.set_sizes([900,300,600]);fig.canvas.draw();self.assertEqual(before,self.source(fig))
        artist.set_offsets([[.3,.3],[.7,.7]]);artist.set_sizes([400]);artist.set_array(np.array([0.,1.]));fig.canvas.draw()
        self.assertEqual(fig.canvas._gx_collections.stats()['live_points'],2)

    def test_style_view_dpi_residency_and_lifecycle(self):
        fig,ax=self.figure();line,=ax.plot([.3,.7],[.5,.5],linestyle='None',marker='h',markersize=25,color='red')
        fig.canvas.draw();before=self.source(fig);session=fig.canvas._gx_collections
        fig.canvas.draw();self.assertEqual(before,self.source(fig));self.assertEqual(fig.canvas._gx_receipt['marker_point_bytes'],0)
        line.set_markerfacecolor('blue');line.set_markeredgewidth(3);fig.canvas.draw();self.assertEqual(before,self.source(fig))
        ax.invert_xaxis();fig.set_dpi(144);fig.canvas.draw();self.assertEqual(before,self.source(fig))
        line.set_visible(False);fig.canvas.draw();line.set_visible(True);fig.canvas.draw();self.assertEqual(before,self.source(fig))
        line.remove();fig.canvas.draw();self.assertEqual(session.stats()['live_collections'],0)
        plt.close(fig);self.assertTrue(session.stats()['closed'])

    def test_mixed_order_clip_and_failed_draw_preserves_pixels(self):
        fig,ax=self.figure();image=ax.imshow(np.full((2,2,3),(0,255,0),np.uint8),origin='lower',extent=(0,1,0,1),interpolation='nearest',zorder=0)
        line,=ax.plot([.5],[.5],linestyle='None',marker='D',markersize=40,color='red',alpha=.5,zorder=2)
        fig.canvas.draw();self.color(fig,ax,(.5,.5),[188,188,0]);old=fig.canvas.buffer_rgba()
        line.set_marker(MarkerStyle('D',transform=Affine2D().scale(np.nan)))
        with self.assertRaises(ValueError):fig.canvas.draw()
        np.testing.assert_array_equal(fig.canvas.buffer_rgba(),old)
        line.set_marker('D');fig.canvas.draw();np.testing.assert_array_equal(fig.canvas.buffer_rgba(),old)
        image.set_zorder(4);fig.canvas.draw();self.color(fig,ax,(.5,.5),[0,255,0])
        from matplotlib.transforms import Bbox
        image.remove();box=ax.bbox;line.set_clip_box(Bbox.from_extents(box.x0,box.y0,(box.x0+box.x1)/2,box.y1))
        fig.canvas.draw();self.color(fig,ax,(.55,.5),[255]*3)
