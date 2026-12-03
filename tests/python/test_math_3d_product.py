"""M6 fresh-wheel product gates: actual GPU frames, public setters and errors."""
import sys
import unittest
import numpy as np
import matplotlib
matplotlib.use('module://matplotlib_gx.frontend.backend', force=True)
from matplotlib import pyplot as plt
from mpl_toolkits.mplot3d import proj3d
from mpl_toolkits.mplot3d.art3d import Line3D, Path3DCollection, Poly3DCollection
from matplotlib_gx.frontend.errors import UnsupportedProfileError


class Standard3D(unittest.TestCase):
    def tearDown(self):
        plt.close('all')
        self.assertNotIn('matplotlib.backends.backend_agg', sys.modules)

    def scene(self):
        fig = plt.figure(figsize=(6, 4), dpi=100)
        ax = fig.add_subplot(projection='3d')
        ax.set(xlim=(-2,2), ylim=(-2,2), zlim=(-2,2))
        ax.set_axis_off()
        return fig, ax

    def pixels(self, fig):
        fig.canvas.draw()
        return fig.canvas.buffer_rgba().copy()

    def native_scene(self, fig, ax):
        return fig.canvas._gx_composition.registry.records[ax].scene

    def test_line_lifecycle_and_camera_residency(self):
        fig, ax = self.scene()
        t = np.linspace(0, 4*np.pi, 200)
        result = ax.plot(np.cos(t), np.sin(t), t/8-1, color='red')
        self.assertIsInstance(result, list)
        line, = result
        self.assertIs(type(line), Line3D)
        first = self.pixels(fig)
        self.assertGreater(np.count_nonzero(first[:,:,1] < 120), 50)
        reads = fig.canvas._gx_renderer.stats()['readback_count']
        ax.view_init(15, 40)
        fig.canvas.draw()
        self.assertEqual(fig.canvas._gx_receipt['geometry_upload_bytes'], 0)
        self.assertEqual(fig.canvas._gx_renderer.stats()['readback_count'], reads)
        self.assertFalse(np.array_equal(first, fig.canvas.buffer_rgba()))
        line.set_data_3d(np.cos(t)*.5, np.sin(t)*.5, t/8-1)
        fig.canvas.draw()
        self.assertGreater(fig.canvas._gx_receipt['geometry_upload_bytes'], 0)
        line.set_color('blue')
        changed = self.pixels(fig)
        self.assertEqual(fig.canvas._gx_receipt['geometry_upload_bytes'], 0)
        self.assertGreater(np.count_nonzero(changed[:,:,0] < 120), 50)
        line.set_visible(False)
        self.assertTrue(np.all(self.pixels(fig) == 255))
        line.set_visible(True)
        self.assertFalse(np.all(self.pixels(fig) == 255))
        line.remove()
        self.assertTrue(np.all(self.pixels(fig) == 255))
        self.assertEqual(fig.canvas._gx_receipt['scene_object_count'], 0)
        native_scene = self.native_scene(fig, ax)
        plt.close(fig)
        self.assertTrue(fig.canvas._gx_renderer.stats()['closed'])
        self.assertFalse(native_scene.snapshots)
        self.assertFalse(fig.canvas._gx_composition.registry.records)

    def test_multiple_lines_and_failure_retry(self):
        fig, ax = self.scene()
        a, = ax.plot([-1,1], [-1,-1], [0,0], color='red')
        b, = ax.plot([-1,1], [1,1], [0,0], color='blue')
        original = self.pixels(fig)
        self.assertEqual(fig.canvas._gx_receipt['scene_object_count'], 2)
        a.set_color('green')
        b.set_data_3d([0,np.nan], [1,1], [0,0])
        with self.assertRaises(UnsupportedProfileError): fig.canvas.draw()
        np.testing.assert_array_equal(original, fig.canvas.buffer_rgba())
        b.set_data_3d([-1,1], [1,1], [0,0])
        self.assertFalse(np.array_equal(original, self.pixels(fig)))
        a.remove()
        self.pixels(fig)
        self.assertEqual(fig.canvas._gx_receipt['scene_object_count'], 1)

    def test_scatter_public_updates_and_projection_landmarks(self):
        for projection in ('ortho','persp'):
            fig, ax = self.scene()
            ax.set_proj_type(projection)
            xyz = np.array([[.8,-.7,.6]])
            points = ax.scatter(*xyz.T, s=100, color='red', depthshade=False, edgecolors='none')
            self.assertIs(type(points), Path3DCollection)
            for elev, azim in [(30,-60), (12,35), (-25,120)]:
                ax.view_init(elev,azim)
                image = self.pixels(fig)
                y,x = np.where((image[:,:,0]>160)&(image[:,:,1]<100)&(image[:,:,2]<100))
                self.assertGreater(len(x), 10)
                projected = proj3d.proj_transform(*xyz[0], ax.get_proj())
                expected = ax.transData.transform(projected[:2])
                np.testing.assert_allclose([x.mean()+.5, image.shape[0]-y.mean()-.5], expected, atol=1.1)
            before = image
            points.set_offsets([[-.6,.4]])
            points.set_3d_properties([-.8], zdir='z')
            self.assertFalse(np.array_equal(before, self.pixels(fig)))
            self.assertGreater(fig.canvas._gx_receipt['geometry_upload_bytes'], 0)
            points.set_depthshade(True)
            with self.assertRaises(UnsupportedProfileError): fig.canvas.draw()
            points.set_depthshade(False)
            self.pixels(fig)
            points.remove()
            self.assertTrue(np.all(self.pixels(fig)==255))
            plt.close(fig)

    def test_surface_sampling_rebuild_and_mixed_contract(self):
        fig, ax = self.scene()
        x,y = np.meshgrid(np.linspace(-1.5,1.5,19), np.linspace(-1.5,1.5,17))
        z = np.sin(x)*np.cos(y)
        surface = ax.plot_surface(x,y,z, color='cyan', shade=False, rstride=4,cstride=5)
        self.assertIs(type(surface), Poly3DCollection)
        image = self.pixels(fig)
        self.assertGreater(np.count_nonzero(image[:,:,0]<100), 100)
        snap = self.native_scene(fig, ax).snapshots[surface]
        valid = ~np.broadcast_to(surface._invalid_vertices, surface._faces.shape[:2])
        np.testing.assert_array_equal(snap.xyz.reshape(surface._faces.shape)[valid], surface._faces[valid])
        self.assertEqual(len(snap.indices)//3, int((valid.sum(axis=1)-2).sum()))
        ax.view_init(40,50)
        self.pixels(fig)
        self.assertEqual(fig.canvas._gx_receipt['geometry_upload_bytes'], 0)
        for phase in range(5):
            surface.remove()
            surface = ax.plot_surface(x,y,np.sin(x+phase*.3)*np.cos(y), color='cyan',shade=False)
            self.pixels(fig)
            self.assertEqual(fig.canvas._gx_receipt['scene_object_count'], 1)
        points = ax.scatter([0],[0],[-1.8],s=150,color='red',edgecolors='none',depthshade=False)
        mixed = self.pixels(fig)
        self.assertGreater(np.count_nonzero((mixed[:,:,0]>180)&(mixed[:,:,1]<100)), 20)
        surface.remove(); points.remove()
        self.assertTrue(np.all(self.pixels(fig)==255))

    def test_resize_labels_and_reversed_limits(self):
        fig, ax = self.scene()
        ax.set_axis_on()
        ax.set(xlabel='X position', ylabel='Y position', zlabel='Height')
        ax.plot([0,1], [0,1], [0,1])
        first = self.pixels(fig)
        self.assertGreater(np.count_nonzero(first[:,:,:3]<100), 100)
        fig.set_size_inches(7,5)
        resized = self.pixels(fig)
        self.assertEqual(resized.shape, (500,700,4))
        self.assertEqual(fig.canvas._gx_receipt['geometry_upload_bytes'], 0)
        ax.invert_xaxis(); ax.invert_zaxis()
        self.assertFalse(np.array_equal(resized, self.pixels(fig)))
        fig.set_dpi(120)
        self.assertEqual(self.pixels(fig).shape, (600,840,4))

    def test_flat_and_inclined_plane_projection(self):
        for slope in (0., .7):
            fig, ax = self.scene()
            ax.set_proj_type('ortho')
            x,y = np.meshgrid([-1.,0.,1.],[-1.,0.,1.])
            ax.plot_surface(x,y,slope*x+.2*y,color='red',shade=False)
            image = self.pixels(fig)
            for px,py in [(-.5,-.5),(.5,.5),(-.5,.5)]:
                p = proj3d.proj_transform(px,py,slope*px+.2*py,ax.get_proj())
                sx,sy = ax.transData.transform(p[:2])
                pixel = image[image.shape[0]-1-int(sy),int(sx)]
                np.testing.assert_array_equal(pixel,[255,0,0,255])
            plt.close(fig)

    def test_empty_singleton_and_2d_transition(self):
        fig,ax = self.scene()
        ax.plot([],[],[])
        ax.plot([0],[0],[0])
        self.assertTrue(np.all(self.pixels(fig)==255))
        line, = ax.plot([-1,1],[-1,1],[-1,1])
        self.pixels(fig)
        native_scene = self.native_scene(fig, ax)
        ax.remove()
        two = fig.add_subplot()
        two.plot([0,1],[0,1])
        self.pixels(fig)
        self.assertFalse(native_scene.snapshots)
        self.assertNotIn(ax, fig.canvas._gx_composition.registry.records)
        two.remove()
        ax = fig.add_subplot(projection='3d')
        ax.plot([0,1],[0,1],[0,1])
        self.pixels(fig)

    def test_source_ownership_and_native_rejection_retry(self):
        fig,ax = self.scene()
        values = np.array([0.,1.])
        line, = ax.plot(values,values,values)
        original = self.pixels(fig)
        line.set_data_3d(values,values,values)
        self.pixels(fig)
        snapshot = self.native_scene(fig, ax).snapshots[line]
        values[1] = 1.5
        np.testing.assert_array_equal(snapshot.xyz[:,0],[0.,1.])
        line.set_data_3d(values,values,values)
        self.assertFalse(np.array_equal(original,self.pixels(fig)))
        original=self.pixels(fig)
        # Finite f64 values can exceed the anchored f32 primitive domain.
        line.set_data_3d([0.,1e100],[0.,1.],[0.,1.])
        with self.assertRaisesRegex(RuntimeError, 'GPU Figure: Precision'):fig.canvas.draw()
        np.testing.assert_array_equal(original,fig.canvas.buffer_rgba())
        line.set_data_3d(values,values,values)
        np.testing.assert_array_equal(original,self.pixels(fig))

    def test_received_input_undo_survives_later_view_failures(self):
        fig = plt.figure(figsize=(6, 4), dpi=100)
        first = fig.add_subplot(121, projection='3d')
        last = fig.add_subplot(122, projection='3d')
        lines = []
        for ax in (first, last):
            ax.set(xlim=(-2, 2), ylim=(-2, 2), zlim=(-2, 2))
            ax.set_axis_off()
            lines.append(ax.plot([0., 1.], [0., 1.], [0., 1.], color='red')[0])
        a, b = lines
        baseline = self.pixels(fig)
        a.set_data_3d([0., 1e100], [0., 1.], [0., 1.])
        with self.assertRaisesRegex(RuntimeError, 'Precision'):
            fig.canvas.draw()
        a.set_data_3d([0., 1.], [0., 1.], [0., 1.])
        b.set_linestyle('--')  # Failure before input receipt must not lose the undo.
        with self.assertRaises(UnsupportedProfileError):
            fig.canvas.draw()
        b.set_linestyle('-')
        np.testing.assert_array_equal(self.pixels(fig), baseline)
        a.set_visible(False)
        b.set_data_3d([0., 1e100], [0., 1.], [0., 1.])
        with self.assertRaisesRegex(RuntimeError, 'Precision'):
            fig.canvas.draw()
        np.testing.assert_array_equal(fig.canvas.buffer_rgba(), baseline)
        a.set_visible(True)
        b.set_data_3d([0., 1.], [0., 1.], [0., 1.])
        np.testing.assert_array_equal(self.pixels(fig), baseline)
        first.view_init(elev=20, azim=35)
        fig.canvas.draw()
        self.assertEqual(fig.canvas._gx_receipt['geometry_upload_bytes'], 0)

    def test_unsupported_styles_restore_last_frame(self):
        fig, ax = self.scene()
        line, = ax.plot([0,1],[0,1],[0,1])
        original = self.pixels(fig)
        ax.view_init(roll=5)
        expected_matrix = ax.get_proj().copy()
        rolled = self.pixels(fig)
        np.testing.assert_allclose(ax.M, expected_matrix, rtol=2e-13, atol=2e-13)
        self.assertFalse(np.array_equal(original, rolled))
        ax.view_init(roll=0)
        original = self.pixels(fig)
        for bad, repair in [(lambda: line.set_linestyle('--'), lambda:line.set_linestyle('-')),
                            (lambda:line.set_alpha(.5), lambda:line.set_alpha(1)),
                            (lambda:ax.set_proj_type('persp',focal_length=2), lambda:ax.set_proj_type('persp'))]:
            bad()
            with self.assertRaises(UnsupportedProfileError):fig.canvas.draw()
            np.testing.assert_array_equal(original, fig.canvas.buffer_rgba())
            repair(); original=self.pixels(fig)
        ax.scatter([0],[0],[0],s=10,color='red',depthshade=False,marker='s')
        with self.assertRaises(UnsupportedProfileError):fig.canvas.draw()


if __name__ == '__main__': unittest.main()
