"""Mandatory standard fill_between real-wheel GPU contracts."""
import unittest
import numpy as np
import matplotlib
matplotlib.use('module://matplotlib_gx.frontend.backend',force=True)
from matplotlib import pyplot as plt
from matplotlib.collections import FillBetweenPolyCollection
from matplotlib_gx.frontend.errors import UnsupportedProfileError

class FillBetweenContracts(unittest.TestCase):
    def tearDown(self): plt.close('all')
    def figure(self):
        fig,ax=plt.subplots(figsize=(4,3),dpi=80)
        ax.set(xlim=(0,4),ylim=(0,2))
        return fig,ax
    def color(self,fig,ax,point,rgb):
        pixels=fig.canvas.buffer_rgba();x,y=np.rint(ax.transData.transform(point)).astype(int)
        np.testing.assert_allclose(pixels[-1-y,x,:3],rgb,atol=3)
    def test_standard_return_pixels_stable_data_and_style(self):
        fig,ax=self.figure();artist=ax.fill_between([0,1,2,3,4],.5,1.5,color='red',edgecolor='none')
        self.assertIs(type(artist),FillBetweenPolyCollection)
        fig.canvas.draw();self.color(fig,ax,(2,1),[255,0,0])
        session=fig.canvas._gx_fills;before=session.stats()['accepted_data_bytes']
        fig.canvas.draw();self.assertEqual(fig.canvas._gx_receipt['fill_geometry_bytes'],0);self.assertEqual(fig.canvas._gx_receipt['fill_parameter_bytes'],0)
        artist.set_facecolor('blue');fig.canvas.draw();self.color(fig,ax,(2,1),[0,0,255]);self.assertEqual(session.stats()['accepted_data_bytes'],before);self.assertEqual(fig.canvas._gx_receipt['fill_geometry_bytes'],0)
        artist.set_data([0,1,2,3,4],.25,.75);fig.canvas.draw();self.color(fig,ax,(2,.5),[0,0,255]);self.color(fig,ax,(2,1.25),[255]*3);self.assertGreater(session.stats()['accepted_data_bytes'],before)
        self.assertEqual(fig.canvas._gx_receipt['submissions'],1);self.assertEqual(fig.canvas._gx_renderer.stats()['sample_count'],4)
    def test_where_regions_step_and_fill_betweenx(self):
        fig,ax=self.figure();artist=ax.fill_between(np.arange(5),.5,1.5,where=[1,1,0,1,1],step='post',facecolor='lime',edgecolor='none')
        fig.canvas.draw();self.color(fig,ax,(.5,1),[0,255,0]);self.color(fig,ax,(2,1),[255]*3);self.color(fig,ax,(3.5,1),[0,255,0])
        artist.remove();ax.fill_betweenx([0,.5,1,1.5,2],1,3,color='blue',edgecolor='none');fig.canvas.draw();self.color(fig,ax,(2,1),[0,0,255])
    def test_order_alpha_shared_reverse_and_resize(self):
        fig,axs=plt.subplots(1,2,sharey=True,figsize=(6,3),dpi=80)
        artists=[]
        for ax in axs:
            artists.append(ax.fill_between([0,1,2],.25,.75,facecolor=(.5,.5,.5,.5),edgecolor='none',zorder=3))
            ax.plot([0,2],[.5,.5],color='red',linewidth=15,zorder=2);ax.set(xlim=(0,2),ylim=(0,1))
        axs[1].invert_xaxis();fig.canvas.draw()
        for ax in axs:self.color(fig,ax,(1,.5),[205,93,93])
        before=fig.canvas._gx_fills.stats()['accepted_data_bytes'];artists[0].set_zorder(1);fig.set_dpi(120);fig.canvas.draw();self.color(fig,axs[0],(1,.5),[255,0,0]);self.assertEqual(before,fig.canvas._gx_fills.stats()['accepted_data_bytes']);self.assertEqual(fig.canvas._gx_receipt['fill_geometry_bytes'],0)
    def test_hidden_remove_empty_clear_and_close(self):
        fig,ax=self.figure();artist=ax.fill_between([0,1,2],.5,1.5,color='red',edgecolor='none');fig.canvas.draw();session=fig.canvas._gx_fills
        artist.set_visible(False);artist.set_hatch('/');fig.canvas.draw();self.assertEqual(session.stats()['live_collections'],1)
        artist.remove();fig.canvas.draw();self.assertEqual(session.stats()['live_collections'],0)
        artist=ax.fill_between([0,1,2],.5,1.5,where=[0,0,0],color='red',edgecolor='none');fig.canvas.draw();self.assertEqual(session.stats()['live_paths'],0)
        ax.clear();fig.canvas.draw();self.assertEqual(session.stats()['live_collections'],0);fig.canvas.close();self.assertTrue(session.stats()['closed'])
    def test_refusal_rollback_and_corrected_retry(self):
        fig,ax=self.figure();artist=ax.fill_between([0,1,2],.5,1.5,color='red',edgecolor='none');fig.canvas.draw();old=fig.canvas.buffer_rgba()
        artist.set_edgecolor('blue')
        with self.assertRaises(UnsupportedProfileError):fig.canvas.draw()
        np.testing.assert_array_equal(old,fig.canvas.buffer_rgba());artist.set_edgecolor('none')
        artist.set_data([0,1,2],[0,2,0],[1,1,1])
        with self.assertRaises((UnsupportedProfileError,ValueError)):fig.canvas.draw()
        np.testing.assert_array_equal(old,fig.canvas.buffer_rgba());artist.set_data([0,1,2],.5,1.5);fig.canvas.draw();np.testing.assert_array_equal(old,fig.canvas.buffer_rgba())
    def test_owned_boundary_conflict_bad_paths_and_authority(self):
        from matplotlib_gx import _native
        session=_native.FillSession();path=np.array([[0.,0.],[1.,0.],[1.,1.],[0.,1.]],dtype=np.float64)[::-1]
        i=session.create_collection([path],(255,0,0,255));before=session.stats()['accepted_data_bytes'];path[:]=9
        with self.assertRaises(ValueError):session.set_paths(i,99,[])
        with self.assertRaises(ValueError):session.set_paths(i,0,[np.array([[0.,0.],[1.,1.],[0.,1.],[1.,0.]])])
        self.assertEqual(session.info(i)['revision'],0);self.assertEqual(session.stats()['accepted_data_bytes'],before)
        session.set_color(i,0,(0,0,255,255));self.assertEqual(session.info(i)['revision'],1);session.remove_collection(i);j=session.create_collection([],(0,0,0,255));self.assertGreater(j,i);session.close()
        with self.assertRaises(RuntimeError):session.create_collection([],(0,0,0,255))
        fig,ax=self.figure();artist=ax.fill_between([0,1],.5,1.5,color='red',edgecolor='none');fig.canvas.draw();c=fig.canvas;old=c.buffer_rgba();id_=c._gx_fill_adapters[artist]._id;item=dict(kind='fill',id=id_,ranges=(0,1,0,1),clip=None)
        for description in [dict(items=[item]),dict(items=[item],fills=_native.FillSession()),dict(items=[item,item],fills=c._gx_fills)]:
            with self.assertRaises((ValueError,RuntimeError)):c._gx_renderer.draw_frame(c._gx_session,description)
            np.testing.assert_array_equal(old,c.buffer_rgba())

    def test_image_scatter_text_interleave_and_clip(self):
        from matplotlib.transforms import Bbox
        fig,ax=self.figure()
        ax.imshow(np.full((2,4,3),[0,0,255],np.uint8),extent=(0,4,0,2),interpolation='nearest',aspect='auto',zorder=1)
        fill=ax.fill_between([0,1,2,3,4],.5,1.5,color='red',edgecolor='none',zorder=2)
        from matplotlib_gx import _native
        has_scatter = hasattr(_native,'CollectionSession')
        if has_scatter:
            ax.scatter([2],[1],s=400,color='lime',edgecolors='none',zorder=3)
        ax.text(.25,1,'GX',color='white',zorder=4)
        fig.canvas.draw();self.color(fig,ax,(2,1),[0,255,0] if has_scatter else [255,0,0]);self.color(fig,ax,(3,1),[255,0,0]);self.color(fig,ax,(3,.25),[0,0,255])
        left,bottom=ax.transData.transform((2,0));right,top=ax.transData.transform((4,2));fill.set_clip_box(Bbox.from_extents(left,bottom,right,top))
        fig.canvas.draw();self.color(fig,ax,(1,1),[0,0,255]);self.color(fig,ax,(3,1),[255,0,0]);self.assertEqual(fig.canvas._gx_receipt['fill_geometry_bytes'],0)
        fill.set_zorder(5);fig.canvas.draw();self.color(fig,ax,(2.1,1),[255,0,0])

    def test_interpolated_where_and_data_shape_boundaries(self):
        fig,ax=self.figure();artist=ax.fill_between([0,1,2],[0,2,0],1,where=[0,1,0],interpolate=True,color='red',edgecolor='none')
        fig.canvas.draw();self.color(fig,ax,(1,1.5),[255,0,0]);self.color(fig,ax,(.25,1.1),[255]*3)
        from matplotlib_gx import _native
        session=_native.FillSession()
        for path in [np.ones((2,3),np.float64),np.ones((3,2),np.float32),np.array([[0.,0.],[1.,0.],[0.,np.nan]]),np.array([[0.,0.],[1.,0.],[2.,0.]])]:
            with self.assertRaises((TypeError,ValueError)):
                session.create_collection([path],(255,0,0,255))
        self.assertEqual(session.stats()['live_collections'],0)
        valid=np.asfortranarray(np.array([[0.,0.],[1.,0.],[0.,1.]],np.float64));valid.flags.writeable=False
        i=session.create_collection([valid],(255,0,0,255));self.assertEqual(session.info(i)['path_count'],1)
        session.set_paths(i,0,[]);self.assertEqual(session.stats()['live_paths'],0)
        artist.set_hatch('/')
        with self.assertRaises(UnsupportedProfileError):fig.canvas.draw()
