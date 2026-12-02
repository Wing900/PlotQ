"""Exact baseline/candidate pixel and public-state oracle, outside timing."""
import argparse
import hashlib
import json
from pathlib import Path
import sys

def main():
    p=argparse.ArgumentParser(__doc__); p.add_argument('--artifact',type=Path,required=True); p.add_argument('--output',type=Path,required=True)
    args=p.parse_args(); args.output.mkdir(parents=True,exist_ok=False); sys.path.insert(0,str(args.artifact.resolve()))
    import matplotlib
    matplotlib.use('module://matplotlib_gx.frontend.backend')
    import numpy as np
    from PIL import Image
    from matplotlib import pyplot as plt
    from matplotlib.ticker import AutoLocator,ScalarFormatter
    from scene import create_scene
    results=[]
    try:
        for style in ('uniform','vector'):
            scene=create_scene(101,style); canvas=scene.figure.canvas
            label=scene.axes.text(.5,.5,'x=0.500')
            def capture(name):
                canvas.draw(); pixels=np.asarray(canvas.buffer_rgba())
                Image.fromarray(pixels).save(args.output/f'{style}-{name}.png')
                results.append(dict(style=style,case=name,pixel_sha256=hashlib.sha256(pixels.tobytes()).hexdigest(),shape=list(pixels.shape),xticks=scene.axes.get_xticks().tolist(),yticks=scene.axes.get_yticks().tolist(),xlabels=[t.get_text() for t in scene.axes.get_xticklabels()],ylabels=[t.get_text() for t in scene.axes.get_yticklabels()],control=np.asarray(scene.control.get_offsets()).tolist()))
            capture('initial')
            for action in ('control','background','color'):
                scene.update(action,83); capture(action)
            label.set_position((.4,.7)); capture('label-position')
            label.set_text('x=0.123'); capture('label-text')
            scene.axes.set_xlim(-.05,1.1); capture('view')
            scene.axes.invert_xaxis(); capture('reverse')
            scene.figure.set_size_inches(8,6); capture('resize')
            scene.figure.set_dpi(120); capture('dpi')
            label.set_fontsize(18); scene.axes.tick_params(labelsize=14); capture('font-size')
            scene.background.set_array(np.linspace(0,1,101)); scene.background.set_cmap('viridis'); scene.background.set_clim(.1,.8); capture('cmap-clim')
            masked=np.ma.array(scene.points,mask=False); masked.mask[3]=True
            scene.background.set_offsets(masked); capture('masked')
            scene.background.remove(); capture('remove')
            scene.background=scene.axes.scatter(scene.points[:,0],scene.points[:,1],s=9,c='blue',edgecolors='none'); capture('recreate')
            calls={'locator':0,'formatter':0}
            class CountingLocator(AutoLocator):
                def __call__(self): calls['locator']+=1; return super().__call__()
            class CountingFormatter(ScalarFormatter):
                def format_ticks(self,values): calls['formatter']+=1; return super().format_ticks(values)
            scene.axes.xaxis.set_major_locator(CountingLocator())
            scene.axes.yaxis.set_major_formatter(CountingFormatter())
            capture('custom')
            results[-1]['custom_calls']=dict(calls)
            # Failure inside the transaction must restore all temporary methods.
            scene.axes.xaxis.set_major_locator(AutoLocator())
            scene.axes.yaxis.set_major_formatter(ScalarFormatter())
            import matplotlib_gx.frontend.axis_layout as layout
            original=scene.axes.xaxis._update_ticks
            class Sentinel(Exception): pass
            try:
                with layout.log_layout_frame(scene.axes): raise Sentinel()
            except Sentinel: pass
            assert '_update_ticks' not in vars(scene.axes.xaxis)
            assert scene.axes.xaxis._update_ticks==original
            capture('error-recovery')
            plt.close(scene.figure)
        assert 'matplotlib.backends.backend_agg' not in sys.modules
        status='PASS'
    finally:
        plt.close('all')
        (args.output/'results.json').write_text(json.dumps(dict(status=locals().get('status','FAILED'),rows=results),indent=2),encoding='utf-8')

if __name__=='__main__': main()
