"""Retained coded-path boundary and standard mapped contour acceptance."""
import unittest
import numpy as np
import matplotlib
matplotlib.use('module://matplotlib_gx.frontend.backend',force=True)
from matplotlib import pyplot as plt
from matplotlib.patches import Circle, PathPatch
from matplotlib.path import Path
from matplotlib_gx import _native

class CurveBoundary(unittest.TestCase):
    def tearDown(self): plt.close('all')

    def test_native_strides_ownership_scale_and_revision(self):
        fills,lines=_native.FillSession(),_native.LineSession()
        xy=np.array([[0.,0.],[0.,1.],[1.,1.],[1.,0.],[0.,0.]])[::-1]
        codes=np.array([79,2,2,2,1],np.uint8)[::-1]
        xy.flags.writeable=False;codes.flags.writeable=False
        path=_native.RenderPath(fills,lines,xy,codes,(100.,100.),(255,0,0,255),(0.,0.,1.,1.),2.)
        before=fills.stats()['accepted_data_bytes'];self.assertEqual(before,85)
        args=(fills,lines,(100.,100.),(0,255,0,255),(0.,0.,1.,1.),3.)
        path.sync(*args);self.assertEqual(path.info()['rebuilds'],1)
        path.sync(fills,lines,(-50.,-50.),(0,255,0,255),(0.,0.,1.,1.),3.)
        self.assertEqual(path.info()['rebuilds'],1)
        path.sync(fills,lines,(200.,200.),(0,255,0,255),(0.,0.,1.,1.),3.)
        self.assertEqual(path.info()['rebuilds'],2);self.assertEqual(fills.stats()['accepted_data_bytes'],before)
        old=path.info();stats=fills.stats()
        with self.assertRaises(ValueError):path.sync(*args,vertices=np.zeros((3,2)),codes=np.array([1,4,4],np.uint8))
        self.assertEqual(path.info(),old);self.assertEqual(fills.stats(),stats)
        with self.assertRaises(ValueError):path.sync(_native.FillSession(),*args[1:])
        with self.assertRaises(ValueError):path.sync(fills,_native.LineSession(),*args[2:])
        line_id=old['line_id'];line=lines.info(line_id)
        lines.update_line(line_id,line['revision'],width_points=4)
        with self.assertRaises(ValueError):path.sync(*args)
        path.close(fills,lines);path.close(fills,lines)
        self.assertEqual(fills.stats()['live_collections'],0);self.assertEqual(lines.stats()['live_lines'],0)
        with self.assertRaises(RuntimeError):path.sync(*args)

    def test_native_invalid_types_and_failed_create_are_atomic(self):
        fills,lines=_native.FillSession(),_native.LineSession()
        base=np.array([[0.,0.],[1.,0.],[0.,1.],[0.,0.]])
        args=((100.,100.),(255,0,0,255),(0.,0.,1.,1.),2.)
        bad=[(base.astype(np.float32),None),(base,np.array([1,2,2],np.uint8)),(np.ma.array(base),None),
             (base,np.array([1,2,2,79],np.int32)),(base,np.ma.array([1,2,2,79],dtype=np.uint8))]
        for vertices,codes in bad:
            with self.assertRaises((TypeError,ValueError)):_native.RenderPath(fills,lines,vertices,codes,*args)
            self.assertEqual(fills.stats()['accepted_data_bytes'],0);self.assertEqual(lines.stats()['live_lines'],0)
        with self.assertRaises(ValueError):_native.RenderPath(fills,lines,base,None,*args[:-2],(0.,0.,1.,1.5),2.)
        self.assertEqual(fills.stats()['live_collections'],0)
        lines.close()
        with self.assertRaises(RuntimeError):_native.RenderPath(fills,lines,base,None,*args)

    def test_contour_official_cmap_clim_update_clear(self):
        fig,ax=plt.subplots(figsize=(4,4),dpi=96);v=np.linspace(-1,1,51);x,y=np.meshgrid(v,v)
        cs=ax.contourf(x,y,x*x+y*y,levels=[.2,.6,1.1],cmap='viridis')
        fig.canvas.draw();old=fig.canvas.buffer_rgba();before=fig.canvas._gx_fills.stats()['accepted_data_bytes']
        cs.set_cmap('plasma');cs.set_clim(0,2);fig.canvas.draw()
        self.assertGreater(np.count_nonzero(fig.canvas.buffer_rgba()!=old),100)
        self.assertEqual(fig.canvas._gx_fills.stats()['accepted_data_bytes'],before)
        self.assertEqual(fig.canvas._gx_receipt['fill_geometry_bytes'],0)
        pixel=np.rint(ax.transData.transform((.6,0))).astype(int)
        np.testing.assert_allclose(fig.canvas.buffer_rgba()[-1-pixel[1],pixel[0],:3],np.rint(cs.get_facecolors()[0,:3]*255),atol=3)
        ax.clear();fig.canvas.draw();self.assertEqual(fig.canvas._gx_fills.stats()['live_collections'],0)

    def test_circle_zoom_retains_source_and_hidden_outline_refresh(self):
        fig,ax=plt.subplots(figsize=(4,4),dpi=96);ax.set(xlim=(-2,2),ylim=(-2,2))
        circle=Circle((0,0),1,facecolor='red',edgecolor='blue',linewidth=5);ax.add_patch(circle);fig.canvas.draw()
        source=fig.canvas._gx_fills.stats()['accepted_data_bytes']
        record=fig.canvas._gx_path_adapters[circle].records[0];rebuilds=record.native.info()['rebuilds']
        circle.set_edgecolor('none');ax.set(xlim=(-1.3,1.3),ylim=(-1.3,1.3));fig.canvas.draw()
        self.assertGreater(record.native.info()['rebuilds'],rebuilds)
        self.assertEqual(fig.canvas._gx_fills.stats()['accepted_data_bytes'],source)
        circle.set_edgecolor('blue');fig.canvas.draw();warm=fig.canvas.buffer_rgba()
        # Rebuild identical official geometry cold; the restored border must match.
        circle.remove();circle=Circle((0,0),1,facecolor='red',edgecolor='blue',linewidth=5);ax.add_patch(circle)
        fig.canvas.draw();np.testing.assert_array_equal(fig.canvas.buffer_rgba(),warm)
