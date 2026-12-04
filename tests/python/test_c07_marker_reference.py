"""Official-only Marker facts, independent of PlotQ renderer and support claims."""
import unittest

import numpy as np
from matplotlib.figure import Figure
from matplotlib.backends.backend_agg import FigureCanvasAgg
from matplotlib.markers import MarkerStyle


class OfficialMarkerFacts(unittest.TestCase):
    def test_official_square_face_edge_overlap_follows_point_order(self):
        for points, expected in (([48, 64], [0, 0, 255, 255]),
                                 ([64, 48], [255, 0, 0, 255])):
            with self.subTest(points=points):
                fig = Figure(figsize=(128/72, 128/72), dpi=72)
                canvas = FigureCanvasAgg(fig)
                ax = fig.add_axes([0, 0, 1, 1], xlim=(0, 128), ylim=(0, 128))
                ax.set_axis_off()
                ax.scatter(points, [64, 64], s=1024, marker="s",
                           facecolors="red", edgecolors="blue", linewidths=6)
                canvas.draw()
                np.testing.assert_array_equal(np.asarray(canvas.buffer_rgba())[127-64, 50], expected)

    def test_official_marker_normalized_extents(self):
        for code in ("o", "s", "^"):
            with self.subTest(marker=code):
                marker = MarkerStyle(code)
                box = marker.get_path().transformed(marker.get_transform()).get_extents()
                np.testing.assert_allclose(box.bounds, (-0.5, -0.5, 1, 1), atol=1e-12)

    def test_official_half_fill_primary_all_then_alternate_all(self):
        from matplotlib.backend_bases import RendererBase
        class Recorder(RendererBase):
            def __init__(self):super().__init__();self.calls=[]
            def draw_markers(self,gc,path,transform,positions,affine,face=None):
                self.calls.append((path,transform.get_matrix().copy(),positions.vertices.copy(),face))
        fig=Figure(figsize=(2,2),dpi=72);ax=fig.add_axes([0,0,1,1])
        line,=ax.plot([.45,.55],[.5,.5],linestyle='None',marker=MarkerStyle('s',fillstyle='left'),
                      markersize=40,markerfacecolor='red',markerfacecoloralt='blue')
        renderer=Recorder();line.draw(renderer);self.assertEqual(len(renderer.calls),2)
        first,second=renderer.calls
        self.assertIs(first[0],line._marker.get_path());self.assertIs(second[0],line._marker.get_alt_path())
        np.testing.assert_array_equal(first[2],second[2]);self.assertEqual(len(first[2]),2)
        self.assertEqual(first[3],(1.,0.,0.,1.));self.assertEqual(second[3],(0.,0.,1.,1.))

    def test_official_scatter_halfstyle_has_only_primary_path(self):
        fig=Figure();ax=fig.add_axes([0,0,1,1]);marker=MarkerStyle('s',fillstyle='left')
        collection=ax.scatter([.5],[.5],marker=marker)
        self.assertEqual(len(collection.get_paths()),1)
        expected=marker.get_path().transformed(marker.get_transform())
        np.testing.assert_array_equal(collection.get_paths()[0].vertices,expected.vertices)
        np.testing.assert_array_equal(collection.get_paths()[0].codes,expected.codes)

    def test_official_pixel_marker_ignores_size_and_disables_stroke(self):
        from matplotlib.backend_bases import RendererBase
        class Recorder(RendererBase):
            def __init__(self):super().__init__();self.calls=[]
            def draw_markers(self,gc,path,transform,positions,affine,face=None):
                self.calls.append((transform.get_matrix().copy(),gc.get_linewidth()))
        fig=Figure(dpi=72);ax=fig.add_axes([0,0,1,1]);renderer=Recorder()
        for size in (2,80):
            line,=ax.plot([.5],[.5],linestyle='None',marker=',',markersize=size,markeredgewidth=10)
            line.draw(renderer)
        self.assertEqual(len(renderer.calls),2)
        np.testing.assert_array_equal(renderer.calls[0][0],renderer.calls[1][0])
        self.assertEqual([v[1]for v in renderer.calls],[0.,0.])

    def test_official_local_snap_rounding_and_unsnapped_source(self):
        from matplotlib.path import Path
        from matplotlib.transforms import Affine2D
        path=Path([[-.3,-.3],[.3,-.3],[.3,.3],[-.3,.3],[-.3,-.3]],[1,2,2,2,79])
        transform=Affine2D().scale(10)
        snapped=path.cleaned(transform=transform,snap=True,stroke_width=1.)
        np.testing.assert_array_equal(snapped.vertices[:4],[[-2.5,-2.5],[3.5,-2.5],[3.5,3.5],[-2.5,3.5]])
        plain=path.cleaned(transform=transform,snap=False)
        np.testing.assert_array_equal(plain.vertices[:4],[[-3,-3],[3,-3],[3,3],[-3,3]])


if __name__ == "__main__":
    unittest.main(verbosity=2)
