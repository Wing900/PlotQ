"""Mandatory official AxesImage wheel/GPU contracts. No Agg product fallback."""
import sys
import unittest
import numpy as np
import matplotlib
matplotlib.use('module://matplotlib_gx.frontend.backend', force=True)
from matplotlib import pyplot as plt
from matplotlib.colors import ListedColormap, LogNorm
from matplotlib.image import AxesImage
from matplotlib_gx.frontend.errors import UnsupportedProfileError


class ImshowContracts(unittest.TestCase):
    def tearDown(self):
        plt.close('all')

    def figure(self):
        fig, ax = plt.subplots(figsize=(4, 3), dpi=80)
        return fig, ax

    def color(self, fig, ax, point, rgb):
        rgba = fig.canvas.buffer_rgba()
        x, y = np.rint(ax.transData.transform(point)).astype(int)
        np.testing.assert_allclose(rgba[-1-y, x, :3], rgb, atol=3)

    def test_official_rgb_stable_and_set_data(self):
        fig, ax = self.figure()
        image = ax.imshow(np.full((3, 5, 3), [255, 0, 0], dtype=np.uint8), interpolation='nearest')
        self.assertIs(type(image), AxesImage)
        fig.canvas.draw()
        self.color(fig, ax, (2, 1), [255, 0, 0])
        session = fig.canvas._gx_images
        before = session.stats()['accepted_data_bytes']
        fig.canvas.draw()
        self.assertEqual(fig.canvas._gx_receipt['image_upload_bytes'], 0)
        image.set_data(np.full((3, 5, 4), [0, 0, 255, 255], dtype=np.uint8))
        fig.canvas.draw()
        self.color(fig, ax, (2, 1), [0, 0, 255])
        self.assertEqual(session.stats()['accepted_data_bytes'], before+60)
        self.assertEqual(fig.canvas._gx_receipt['submissions'], 1)
        self.assertEqual(fig.canvas._gx_renderer.stats()['sample_count'], 4)
        self.assertNotIn('matplotlib.backends.backend_agg', sys.modules)

    def test_scalar_colormap_clim_and_no_matrix_recopy(self):
        fig, ax = self.figure()
        cmap = ListedColormap(['red', 'blue'])
        image = ax.imshow([[0., 1.]], cmap=cmap, vmin=0, vmax=1, interpolation='nearest', origin='lower')
        fig.canvas.draw()
        self.color(fig, ax, (0, 0), [255, 0, 0])
        self.color(fig, ax, (1, 0), [0, 0, 255])
        before = fig.canvas._gx_images.stats()['accepted_data_bytes']
        image.set_clim(0, 3)
        fig.canvas.draw()
        self.color(fig, ax, (1, 0), [255, 0, 0])
        self.assertEqual(fig.canvas._gx_receipt['image_matrix_bytes'], 0)
        image.set_cmap(ListedColormap(['green', 'yellow']))
        fig.canvas.draw()
        self.color(fig, ax, (1, 0), [0, 128, 0])
        self.assertEqual(fig.canvas._gx_images.stats()['accepted_data_bytes'], before)
        self.assertGreater(fig.canvas._gx_receipt['image_lut_bytes'], 0)

    def test_origin_extent_reversed_axes_and_nearest_centers(self):
        data = np.array([[[255,0,0],[0,255,0]], [[0,0,255],[128,128,128]]], dtype=np.uint8)
        for origin in ['upper', 'lower']:
            fig, ax = self.figure()
            image = ax.imshow(data, interpolation='nearest', origin=origin, extent=(0, 4, 0, 2))
            ax.set_xlim(4, 0)
            ax.set_ylim(2, 0)
            fig.canvas.draw()
            self.color(fig, ax, (1, .5 if origin == 'lower' else 1.5), [255,0,0])
            image.set_extent((4, 0, 2, 0))
            fig.canvas.draw()
            self.color(fig, ax, (3, 1.5 if origin == 'lower' else .5), [255,0,0])
            plt.close(fig)

    def test_mixed_order_rgba_and_artist_alpha(self):
        fig, ax = self.figure()
        ax.plot([0, 1], [.5, .5], color='red', linewidth=20, zorder=2)
        image = ax.imshow(np.full((2,2,4), [128,128,128,128], dtype=np.uint8), interpolation='nearest', extent=(0,1,0,1), zorder=3)
        fig.canvas.draw()
        self.color(fig, ax, (.5,.5), [205,93,93])
        self.color(fig, ax, (.5,.25), [205]*3)
        image.set_zorder(1)
        fig.canvas.draw()
        self.color(fig, ax, (.5,.5), [255,0,0])
        image.set_alpha(0)
        fig.canvas.draw()
        self.color(fig, ax, (.5,.25), [255]*3)

    def test_shared_axes_resize_and_view_only_upload(self):
        fig, axs = plt.subplots(1,2,sharey=True,figsize=(6,3),dpi=80)
        for ax in axs:
            ax.imshow(np.full((2,2,3), [255,0,0], dtype=np.uint8), interpolation='nearest', extent=(0,1,0,1))
        axs[1].invert_xaxis()
        fig.canvas.draw()
        before = fig.canvas._gx_images.stats()['accepted_data_bytes']
        fig.set_dpi(120)
        fig.canvas.draw()
        for ax in axs:
            self.color(fig,ax,(.5,.5),[255,0,0])
        self.assertEqual(fig.canvas._gx_images.stats()['accepted_data_bytes'], before)
        self.assertEqual(fig.canvas._gx_receipt['image_matrix_bytes'],0)

    def test_hidden_remove_clear_close(self):
        fig, ax = self.figure()
        image = ax.imshow([[0.,1.]],interpolation='nearest')
        fig.canvas.draw()
        session = fig.canvas._gx_images
        image.set_visible(False)
        image.set_interpolation('bilinear')
        fig.canvas.draw()
        self.assertEqual(session.stats()['live_images'],1)
        image.remove()
        fig.canvas.draw()
        self.assertEqual(session.stats()['live_images'],0)
        ax.imshow([[0.,1.]],interpolation='nearest')
        fig.canvas.draw()
        ax.clear()
        fig.canvas.draw()
        self.assertEqual(session.stats()['live_images'],0)
        fig.canvas.close()
        self.assertTrue(session.stats()['closed'])

    def test_refusal_preserves_pixels_and_correction_matches_cold(self):
        fig, ax = self.figure()
        image = ax.imshow([[0.,1.]],interpolation='nearest')
        fig.canvas.draw()
        old = fig.canvas.buffer_rgba()
        for action in [lambda: image.set_interpolation('bilinear'), lambda: image.set_norm(LogNorm(vmin=.1,vmax=1)), lambda: image.set_alpha(np.ones((1,2)))]:
            action()
            with self.assertRaises(UnsupportedProfileError):
                fig.canvas.draw()
            np.testing.assert_array_equal(old,fig.canvas.buffer_rgba())
            image.set_interpolation('nearest')
            image.set_norm(matplotlib.colors.Normalize(0,1))
            # Official 3.11.2 array-to-scalar setter compares ndarray truth.
            # A one-element official array resets it without private mutation.
            image.set_alpha(np.ones((1,1)))
            image.set_alpha(None)
        image.set_data([[1.,0.]])
        fig.canvas.draw()
        retry = fig.canvas.buffer_rgba()
        cold, cold_ax = self.figure()
        cold_ax.imshow([[1.,0.]],vmin=0,vmax=1,interpolation='nearest')
        cold.canvas.draw()
        np.testing.assert_array_equal(retry,cold.canvas.buffer_rgba())

    def test_float_rgb_and_masked_rgb_rejected(self):
        for data in [np.full((2,2,3),.5), np.ma.array(np.ones((2,2,3), dtype=np.uint8), mask=True)]:
            fig,ax = self.figure()
            ax.imshow(data,interpolation='nearest')
            with self.assertRaises(UnsupportedProfileError):
                fig.canvas.draw()
            plt.close(fig)

    def test_scalar_mask_uses_bad_color_and_stable_frame_reuses_matrix(self):
        fig, ax = self.figure()
        cmap = ListedColormap(['red', 'blue']).with_extremes(bad='lime')
        image = ax.imshow(np.ma.array([[0., .5, 1.]], mask=[[0, 1, 0]]),
                          vmin=0, vmax=1, cmap=cmap, interpolation='nearest')
        fig.canvas.draw()
        self.color(fig, ax, (1, 0), [0, 255, 0])
        fig.canvas.draw()
        self.assertEqual(fig.canvas._gx_receipt['image_matrix_bytes'], 0)
        image.set_data([[0., np.nan, 1.]])
        image.norm.clip = True
        fig.canvas.draw()
        self.color(fig, ax, (1, 0), [0, 255, 0])

    def test_missing_foreign_closed_and_duplicate_image_authority(self):
        from matplotlib_gx import _native
        fig, ax = self.figure()
        artist = ax.imshow([[0.,1.]],interpolation='nearest')
        fig.canvas.draw()
        canvas = fig.canvas
        old = canvas.buffer_rgba()
        image_id = canvas._gx_image_adapters[artist]._id
        item = dict(kind='image',id=image_id,ranges=(0,1,0,1),extent=(0,1,0,1),alpha=1.,clip=None)
        foreign = _native.ImageSession()
        with self.assertRaises(RuntimeError):
            canvas._gx_renderer.bind_images(foreign)
        for description in [dict(items=[item]), dict(items=[item],images=foreign), dict(items=[item,item],images=canvas._gx_images)]:
            with self.assertRaises((ValueError,RuntimeError)):
                canvas._gx_renderer.draw_frame(canvas._gx_session,description)
            np.testing.assert_array_equal(old,canvas.buffer_rgba())
        canvas._gx_images.close()
        with self.assertRaises(RuntimeError):
            canvas._gx_renderer.draw_frame(canvas._gx_session,dict(items=[item],images=canvas._gx_images))
        np.testing.assert_array_equal(old,canvas.buffer_rgba())

    def test_noninteger_texel_centers_and_rectangular_clip(self):
        from matplotlib.transforms import Bbox
        fig, ax = self.figure()
        ax.set_position([.123,.22,.713,.51])
        ax.set_axis_off()
        colors = np.array([[255,0,0],[0,255,0],[0,0,255],[128,128,128],[255,255,0]],np.uint8)
        artist = ax.imshow(colors[None,:,:],interpolation='nearest',aspect='auto',origin='lower',extent=(0,5,0,1))
        fig.canvas.draw()
        left,bottom = ax.transData.transform((0,0))
        right,top = ax.transData.transform((5,1))
        columns = np.arange(int(np.ceil(left))+2,int(np.floor(right))-2)
        source = np.clip(np.ceil((columns+.5-left)*5/(right-left))-1,0,4).astype(int)
        y = int((bottom+top)/2)
        rgba = fig.canvas.buffer_rgba()
        np.testing.assert_array_equal(rgba[-1-y,columns,:3],colors[source])
        artist.set_clip_box(Bbox.from_extents(left+(right-left)*.4,bottom,right,top))
        fig.canvas.draw()
        self.color(fig,ax,(.5,.5),[255]*3)
        self.color(fig,ax,(3.5,.5),[128]*3)
        self.assertEqual(fig.canvas._gx_receipt['image_matrix_bytes'],0)

    def test_lut_under_over_clip_and_resize_failure(self):
        fig,ax = self.figure()
        cmap = ListedColormap(['red','blue']).with_extremes(under='lime', over='yellow')
        image = ax.imshow([[-1.,0.,.5,1.,2.]],vmin=0,vmax=1,cmap=cmap,interpolation='nearest')
        fig.canvas.draw()
        self.color(fig,ax,(0,0),[0,255,0]);self.color(fig,ax,(4,0),[255,255,0])
        image.norm.clip=True
        fig.canvas.draw()
        self.color(fig,ax,(0,0),[255,0,0]);self.color(fig,ax,(4,0),[0,0,255])
        self.assertEqual(fig.canvas._gx_receipt['image_matrix_bytes'],0)
        fig.set_dpi(100)
        image.set_data([[0.,1e100]])
        with self.assertRaises(UnsupportedProfileError):
            fig.canvas.draw()
        with self.assertRaises(RuntimeError):
            fig.canvas.buffer_rgba()
        image.set_data([[0.,1.]])
        fig.canvas.draw()
        self.assertEqual(fig.canvas.buffer_rgba().shape,(300,400,4))

    def test_custom_color_mapping_rejected(self):
        from matplotlib.colorizer import Colorizer
        class CustomColorizer(Colorizer):
            pass
        class CustomColormap(ListedColormap):
            pass
        fig, ax = self.figure()
        image = ax.imshow([[0.,1.]],interpolation='nearest')
        fig.canvas.draw()
        previous = fig.canvas.buffer_rgba()
        image.colorizer = CustomColorizer(cmap='viridis',norm=matplotlib.colors.Normalize(0,1))
        with self.assertRaises(UnsupportedProfileError):
            fig.canvas.draw()
        np.testing.assert_array_equal(previous,fig.canvas.buffer_rgba())
        image.colorizer = Colorizer(cmap=CustomColormap(['red','blue']),norm=matplotlib.colors.Normalize(0,1))
        with self.assertRaises(UnsupportedProfileError):
            fig.canvas.draw()
        np.testing.assert_array_equal(previous,fig.canvas.buffer_rgba())
