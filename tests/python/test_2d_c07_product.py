"""Mandatory standard 2D family contracts, executed against an extracted wheel."""
import unittest
import sys
import numpy as np
import matplotlib
matplotlib.use('module://matplotlib_gx.frontend.backend', force=True)
from matplotlib import pyplot as plt
from matplotlib.lines import Line2D
from matplotlib.collections import LineCollection
from matplotlib.patches import Polygon, PathPatch
from matplotlib.path import Path


class TwoDContracts(unittest.TestCase):
    def tearDown(self):
        plt.close('all')

    def figure(self):
        fig, ax = plt.subplots(figsize=(4, 3), dpi=96)
        ax.set(xlim=(0, 1), ylim=(0, 1))
        return fig, ax

    def color(self, fig, ax, point, rgb):
        p = fig.canvas.buffer_rgba()
        x, y = np.rint(ax.transData.transform(point)).astype(int)
        np.testing.assert_allclose(p[-1-y, x, :3], rgb, atol=3)

    def test_line_markers_official_returns_updates_and_residency(self):
        fig, ax = self.figure()
        line, = ax.plot([.2,.5,.8], [.5,.5,.5], '-o', color='red',
                        markerfacecolor='blue', markeredgecolor='none', markersize=16)
        self.assertIs(type(line), Line2D)
        fig.canvas.draw()
        self.color(fig, ax, (.5,.5), [0,0,255])
        before = fig.canvas._gx_collections.stats()['accepted_data_bytes']
        fig.canvas.draw()
        self.assertEqual(fig.canvas._gx_receipt['marker_upload_bytes'], 0)
        line.set_markerfacecolor('lime'); line.set_markersize(20)
        fig.canvas.draw()
        self.color(fig, ax, (.5,.5), [0,255,0])
        self.assertEqual(fig.canvas._gx_collections.stats()['accepted_data_bytes'], before)
        line.set_data([.3,.7],[.7,.7]); fig.canvas.draw()
        self.color(fig, ax, (.3,.7), [0,255,0])
        line.remove(); fig.canvas.draw()
        self.assertEqual(fig.canvas._gx_collections.stats()['live_collections'], 0)
        self.assertNotIn('matplotlib.backends.backend_agg', sys.modules)

    def test_step_markers_original_vertices_markevery_and_gaps(self):
        fig, ax = self.figure()
        line, = ax.step([.2,.5,.8],[.2,.8,.2], where='post', marker='s',
                        color='red', linewidth=5, markerfacecolor='blue', markeredgecolor='none', markersize=14)
        fig.canvas.draw()
        self.color(fig, ax, (.5,.8), [0,0,255])
        self.color(fig, ax, (.5,.2), [255,0,0])
        line.set_markevery(2); fig.canvas.draw()
        self.color(fig, ax, (.5,.8), [255,0,0])
        line.set_drawstyle('default'); line.set_linestyle('None')
        line.set_marker('^'); line.set_markevery(None)
        line.set_data([.2,np.nan,.8],[.5,.5,.5]); fig.canvas.draw()
        self.color(fig, ax, (.2,.5), [0,0,255])
        self.color(fig, ax, (.5,.5), [255,255,255])
        self.assertEqual(fig.canvas._gx_collections.stats()['live_points'], 2)
        from matplotlib.lines import _mark_every_path
        line.set_data([.2,.5,.8],[.2,.8,.2]);line.set_markevery(.2)
        for reverse in [False,True]:
            if reverse: ax.invert_xaxis()
            fig.canvas.draw()
            expected=_mark_every_path(.2,Path(line.get_xydata()),line.get_transform(),ax).vertices
            adapter=fig.canvas._gx_line_marker_adapters[line]
            np.testing.assert_array_equal(fig.canvas._gx_collections.snapshot(adapter._collection_id),expected)
        accepted=fig.canvas._gx_collections.stats()['accepted_data_bytes'];fig.canvas.draw()
        self.assertEqual(fig.canvas._gx_collections.stats()['accepted_data_bytes'],accepted)

    def test_marker_sampling_reverse_resize_hidden_and_rollback(self):
        fig, ax = self.figure()
        line, = ax.plot([.2,.5,.8],[.5]*3, 'o', markersize=18, color='red', markevery=[0,2])
        fig.canvas.draw(); self.color(fig, ax, (.5,.5), [255]*3)
        before = fig.canvas.buffer_rgba()
        line.set_marker('+')
        with self.assertRaises(ValueError): fig.canvas.draw()
        np.testing.assert_array_equal(fig.canvas.buffer_rgba(), before)
        line.set_visible(False); fig.canvas.draw()
        line.set_marker('s'); line.set_visible(True)
        ax.invert_xaxis(); fig.set_dpi(120); fig.canvas.draw()
        self.color(fig, ax, (.8,.5), [255,0,0])
        ax.clear(); fig.canvas.draw()
        self.assertEqual(fig.canvas._gx_collections.stats()['live_points'], 0)

    def test_polygon_fill_boundary_update_and_pathpatch(self):
        fig, ax = self.figure()
        polygon, = ax.fill([.1,.45,.45,.1],[.1,.1,.8,.8], facecolor='red', edgecolor='blue', linewidth=5)
        self.assertIs(type(polygon), Polygon)
        path = Path([[.6,.2],[.9,.2],[.75,.8],[0,0]], [1,2,2,79])
        patch = PathPatch(path, facecolor='lime', edgecolor='none')
        ax.add_patch(patch)
        fig.canvas.draw()
        self.color(fig, ax, (.25,.5), [255,0,0])
        self.color(fig, ax, (.75,.4), [0,255,0])
        self.color(fig, ax, (.1,.5), [0,0,255])
        before = fig.canvas._gx_fills.stats()['accepted_data_bytes']
        polygon.set_facecolor('blue'); fig.canvas.draw()
        self.assertEqual(fig.canvas._gx_fills.stats()['accepted_data_bytes'], before)
        polygon.set_xy([[.1,.1],[.4,.1],[.25,.6]])
        patch.set_path(Path([[.6,.2],[.9,.2],[.9,.8],[.6,.2]]))
        fig.canvas.draw(); self.color(fig, ax, (.25,.25), [0,0,255])
        polygon.remove(); patch.remove(); fig.canvas.draw()
        self.assertEqual(fig.canvas._gx_fills.stats()['live_collections'], 0)

    def test_linecollection_errorbar_and_set_segments(self):
        fig, ax = self.figure()
        errors = ax.errorbar([.25,.75],[.5,.5], xerr=.1, yerr=.2, fmt='o', color='red', capsize=8, capthick=4, markersize=12)
        self.assertIsInstance(errors.lines[2][0], LineCollection)
        fig.canvas.draw(); self.color(fig, ax, (.25,.65), [255,0,0])
        self.color(fig,ax,(.27,.7),[255,0,0]);self.color(fig,ax,(.15,.52),[255,0,0])
        bars = errors.lines[2][0]
        bars.set_segments([[[.5,.1],[.5,.9]]]); bars.set_color('blue'); bars.set_linewidth(5)
        fig.canvas.draw(); self.color(fig, ax, (.5,.7), [0,0,255])
        errors.remove(); fig.canvas.draw()
        self.assertEqual(fig.canvas._gx_collections.stats()['live_collections'], 0)

    def test_hist_stem_and_stackplot_standard_containers(self):
        fig, axs = plt.subplots(1,3, figsize=(9,3), dpi=80)
        n, bins, patches = axs[0].hist([.1,.2,.2,.6,.7,.8], bins=[0,.5,1], color='red', edgecolor='none')
        np.testing.assert_array_equal(n,[3,3])
        stem = axs[1].stem([.2,.5,.8],[.3,.8,.4], linefmt='r-', markerfmt='ro', basefmt='k-')
        layers = axs[2].stackplot([0,.5,1],[.2,.3,.2],[.4,.2,.3], colors=['red','blue'])
        fig.canvas.draw()
        self.assertEqual(len(layers),2); self.assertEqual(len(patches),2)
        self.color(fig, axs[0], (.25,1), [255,0,0])
        self.color(fig, axs[2], (.5,.1), [255,0,0])
        stem.markerline.set_ydata([.5,.4,.7]); fig.canvas.draw()
        self.assertEqual(fig.canvas._gx_receipt['submissions'],1)
        self.assertEqual(fig.canvas._gx_receipt['command_buffers'],1)

    def test_boxplot_and_mixed_gallery_clear_close(self):
        fig, ax = self.figure()
        box = ax.boxplot([[.15,.2,.3,.4,.7]], positions=[.5], widths=.25, patch_artist=False,
                         flierprops={'marker':'o'}, boxprops={'linestyle':'-'}, whiskerprops={'linestyle':'-'})
        ax.imshow(np.array([[0.,1.],[1.,0.]],np.float32), extent=(.7,.9,.1,.3), interpolation='nearest', aspect='auto')
        ax.fill_between([.05,.2],[.1,.1],[.2,.2], color='blue')
        ax.scatter([.85],[.8], marker='s',color='red')
        ax.set(xlim=(0,1),ylim=(0,1)); fig.canvas.draw()
        self.assertEqual(len(box['medians']),1)
        self.color(fig,ax,(.85,.8),[255,0,0])
        ax.clear(); fig.canvas.draw()
        self.assertEqual(fig.canvas._gx_collections.stats()['live_points'],0)
        self.assertEqual(fig.canvas._gx_fills.stats()['live_collections'],0)
        session = fig.canvas._gx_collections
        plt.close(fig); self.assertTrue(session.stats()['closed'])

    def test_line_alpha_and_markerstyle_transform_refusal(self):
        from matplotlib.markers import MarkerStyle
        from matplotlib.transforms import Affine2D
        fig,ax=self.figure()
        line,=ax.plot([.1,.9],[.5,.5],color='red',linewidth=10)
        fig.canvas.draw();self.color(fig,ax,(.5,.5),[255,0,0])
        old=fig.canvas.buffer_rgba()
        # Legacy method identity retained; alpha has its positive catalog now.
        line.set_gapcolor('gold')
        with self.assertRaises(ValueError):fig.canvas.draw()
        np.testing.assert_array_equal(fig.canvas.buffer_rgba(),old)
        line.set_gapcolor(None)
        line.set_marker(MarkerStyle('s',transform=Affine2D().rotate_deg(30)))
        with self.assertRaises(ValueError):fig.canvas.draw()
        np.testing.assert_array_equal(fig.canvas.buffer_rgba(),old)
        line.set_marker('s');line.set_linestyle('None');line.set_alpha(.5)
        line.set_markerfacecolor('blue');line.set_markeredgecolor('none');line.set_markersize(16)
        fig.canvas.draw();self.color(fig,ax,(.1,.5),[187,187,255])
        self.assertEqual(fig.canvas._gx_receipt['submissions'],1)

    def test_standard_dashes_scaling_updates_and_no_coordinate_recopy(self):
        fig, ax = self.figure(); ax.set_axis_off()
        line, = ax.plot([.1,.9],[.5,.5],color='red',linewidth=4,linestyle=(0,(8,5)))
        fig.canvas.draw()
        p=fig.canvas.buffer_rgba(); x0,y=np.rint(ax.transData.transform((.15,.5))).astype(int);x1=int(ax.transData.transform((.85,.5))[0])
        row=p[-1-y,x0:x1,:3]
        self.assertGreater(np.count_nonzero((row[:,0]>240)&(row[:,1]<20)),20)
        self.assertGreater(np.count_nonzero(np.all(row>250,axis=1)),20)
        before=fig.canvas._gx_session.stats()['accepted_data_bytes']
        for style in ['--',':','-.','-']:
            line.set_linestyle(style);fig.canvas.draw()
        self.assertEqual(fig.canvas._gx_session.stats()['accepted_data_bytes'],before)
        with matplotlib.rc_context({'lines.scale_dashes':False}):
            line.set_linestyle('--');line.set_linewidth(6);fig.set_dpi(144);fig.canvas.draw()
        self.assertEqual(fig.canvas._gx_receipt['submissions'],1)

    def test_vector_scatter_colors_sizes_cmap_and_residency(self):
        fig, ax = self.figure()
        scatter = ax.scatter([.2,.5,.8],[.5]*3, s=[100,400,900], c=['red','lime','blue'], linewidths=[0,2,4], edgecolors='black')
        fig.canvas.draw()
        for x,rgb in zip([.2,.5,.8],[[255,0,0],[0,255,0],[0,0,255]]): self.color(fig,ax,(x,.5),rgb)
        before = fig.canvas._gx_collections.stats()['accepted_data_bytes']
        fig.canvas.draw(); self.assertEqual(fig.canvas._gx_receipt['marker_upload_bytes'],0)
        scatter.set_sizes([900,400,100]); scatter.set_facecolors(['blue','red','lime']); fig.canvas.draw()
        self.assertEqual(fig.canvas._gx_receipt['marker_point_bytes'],0)
        self.assertEqual(fig.canvas._gx_collections.stats()['accepted_data_bytes'],before)
        self.color(fig,ax,(.2,.5),[0,0,255])
        from matplotlib.colors import ListedColormap
        scatter.set_cmap(ListedColormap(['red','blue'])); scatter.set_array(np.array([0.,.5,1.])); scatter.set_clim(0,1)
        fig.canvas.draw(); self.color(fig,ax,(.2,.5),[255,0,0]); self.color(fig,ax,(.8,.5),[0,0,255])
        scatter.set_clim(-1,0); fig.canvas.draw(); self.color(fig,ax,(.2,.5),[0,0,255])
        before = fig.canvas._gx_collections.stats()['accepted_data_bytes']
        ax.invert_xaxis(); fig.set_dpi(120); fig.canvas.draw()
        self.assertEqual(fig.canvas._gx_receipt['marker_point_bytes'],0)
        self.assertEqual(fig.canvas._gx_collections.stats()['accepted_data_bytes'],before)

    def test_vector_scatter_order_mask_and_invalid_style_retry(self):
        fig, ax = self.figure()
        scatter = ax.scatter([.5,.5,.8],[.5,.5,.8],s=[900,400,100], c=[(1,0,0,1),(0,0,1,.5),(0,1,0,1)],edgecolors='none')
        fig.canvas.draw(); self.color(fig,ax,(.5,.5),[187,0,188])
        old=fig.canvas.buffer_rgba()
        scatter.set_sizes([100,float('nan'),100])
        with self.assertRaises(ValueError): fig.canvas.draw()
        np.testing.assert_array_equal(fig.canvas.buffer_rgba(),old)
        scatter.set_sizes([900,400,100]); fig.canvas.draw()
        np.testing.assert_array_equal(fig.canvas.buffer_rgba(),old)
        scatter.set_offsets(np.ma.array([[.2,.5],[.5,.5],[.8,.5]], mask=[[False,False],[True,True],[False,False]]))
        # set_offsets in pinned Matplotlib converts its input; use the actual
        # official retained offsets/mask semantics, not a new input contract.
        fig.canvas.draw()
        self.assertEqual(fig.canvas._gx_receipt['marker_draw_calls'],1)
        plt.close(fig)

    def test_stairs_and_polycollection_updates(self):
        from matplotlib.collections import PolyCollection
        fig, ax = self.figure()
        stairs=ax.stairs([.3,.7,.4],[.1,.3,.6,.9],baseline=.1,fill=True,facecolor='red',edgecolor='none')
        polygons=PolyCollection([[[.2,.75],[.4,.75],[.3,.95]],[[.6,.75],[.8,.75],[.7,.95]]],facecolors=['blue','lime'],edgecolors='none')
        ax.add_collection(polygons);fig.canvas.draw()
        self.color(fig,ax,(.45,.4),[255,0,0]);self.color(fig,ax,(.3,.8),[0,0,255]);self.color(fig,ax,(.7,.8),[0,255,0])
        before=fig.canvas._gx_fills.stats()['accepted_data_bytes'];fig.canvas.draw()
        self.assertEqual(fig.canvas._gx_fills.stats()['accepted_data_bytes'],before)
        stairs.set_data(values=[.6,.5,.4]);polygons.set_facecolors(['lime','blue']);fig.canvas.draw()
        self.color(fig,ax,(.7,.8),[0,0,255])
        polygons.set_verts([[[.6,.75],[.8,.75],[.7,.95]]]);fig.canvas.draw()
        stairs.remove();polygons.remove();fig.canvas.draw()
        self.assertEqual(fig.canvas._gx_fills.stats()['live_collections'],0)

    def test_initial_masked_scatter_omits_matching_sizes_and_colors(self):
        fig,ax=self.figure()
        points=np.ma.array([.2,.5,.8],mask=[False,True,False])
        scatter=ax.scatter(points,[.5]*3,s=[100,400,900],c=['red','lime','blue'],edgecolors='none')
        fig.canvas.draw()
        self.assertEqual(fig.canvas._gx_collections.stats()['live_points'],2)
        self.color(fig,ax,(.2,.5),[255,0,0]);self.color(fig,ax,(.5,.5),[255]*3);self.color(fig,ax,(.8,.5),[0,0,255])
        scatter.set_offsets([[.3,.5],[.5,.5],[.7,.5]]);fig.canvas.draw()
        self.assertEqual(fig.canvas._gx_collections.stats()['live_points'],3)
        self.color(fig,ax,(.5,.5),[0,255,0])

    def test_owned_point_styles_dtype_strides_atomic_and_budget(self):
        from matplotlib_gx import _native
        session=_native.CollectionSession(max_points=3);self.addCleanup(session.close)
        xy=np.array([[0.,0.],[1.,1.]],dtype=np.float64)
        sizes=np.array([100.,400.])[::-1];faces=np.asfortranarray([[1.,0.,0.,1.],[0.,0.,1.,1.]])
        faces.flags.writeable=False
        styles=(sizes,faces,np.zeros((0,4)),np.array([0.]))
        i=session.create_collection(xy,point_styles=styles);before=session.stats();info=session.info(i)
        sizes[:]=900
        bad=[(np.array([-1.]),faces,np.zeros((0,4)),np.array([0.])),
             (np.array([1.,2.,3.]),faces,np.zeros((0,4)),np.array([0.])),
             (np.array([1.],dtype=np.float32),faces,np.zeros((0,4)),np.array([0.])),
             (np.ma.array([1.],mask=[True]),faces,np.zeros((0,4)),np.array([0.]))]
        for payload in bad:
            with self.assertRaises((ValueError,TypeError)):session.set_point_styles(i,0,payload)
            self.assertEqual(session.stats(),before);self.assertEqual(session.info(i),info)
        with self.assertRaises(ValueError):session.set_point_styles(i,99,styles)
        with self.assertRaises(ValueError):session.set_point_styles(i,0,styles,xy=np.zeros((4,2)))
        session.set_point_styles(i,0,styles)
        self.assertEqual(session.stats()['accepted_data_bytes'],before['accepted_data_bytes'])
        session.close()
        with self.assertRaises(RuntimeError):session.set_point_styles(i,1,styles)

    def test_closed_polygon_first_corner_miter_and_hollow(self):
        fig,ax=self.figure();ax.set_axis_off()
        corners=np.array([[.2,.2],[.8,.2],[.8,.8],[.2,.8]])
        polygon=Polygon(corners,facecolor='none',edgecolor='blue',linewidth=12)
        ax.add_patch(polygon);fig.canvas.draw()
        pixels=fig.canvas.buffer_rgba();center=ax.transData.transform((.5,.5))
        for point in corners:
            screen=ax.transData.transform(point)
            x,y=np.rint(screen+5*np.sign(screen-center)).astype(int)
            np.testing.assert_allclose(pixels[-1-y,x,:3],[0,0,255],atol=3)
        self.color(fig,ax,(.5,.5),[255]*3)
        old=fig.canvas.buffer_rgba();polygon.set_hatch('/')
        with self.assertRaises(ValueError):fig.canvas.draw()
        np.testing.assert_array_equal(fig.canvas.buffer_rgba(),old)
        polygon.set_hatch(None);ax.invert_xaxis();fig.canvas.draw()
        self.color(fig,ax,(.2,.5),[0,0,255])

    def test_path_rejection_preserves_pixels_and_recovers(self):
        fig, ax = self.figure()
        patch = PathPatch(Path([[.2,.2],[.8,.2],[.5,.8],[.2,.2]]),facecolor='red',edgecolor='none')
        ax.add_patch(patch); fig.canvas.draw(); old = fig.canvas.buffer_rgba()
        # Curved official Paths are now supported; retain a genuine rejected
        # self-crossing fill as the failure/old-pixels fixture.
        patch.set_path(Path([[.2,.2],[.8,.8],[.2,.8],[.8,.2],[.2,.2]]))
        with self.assertRaises(ValueError): fig.canvas.draw()
        np.testing.assert_array_equal(fig.canvas.buffer_rgba(),old)
        patch.set_path(Path([[.2,.2],[.8,.2],[.5,.8],[.2,.2]])); fig.canvas.draw()
        np.testing.assert_array_equal(fig.canvas.buffer_rgba(),old)
