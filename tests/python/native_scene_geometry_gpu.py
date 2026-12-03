"""Same-renderer before/after pixels for 3D geometry reception and updates."""
import argparse
from pathlib import Path
import numpy as np
from matplotlib.figure import Figure
from matplotlib_gx.frontend.backend import FigureCanvasGX
from matplotlib_gx.frontend.errors import UnsupportedProfileError


def run(directory,capture):
    directory.mkdir(parents=True,exist_ok=True);frames=pixels=0
    for projection in ['persp','ortho']:
        for dpi in [100,144]:
            figure=Figure(figsize=(6,4),dpi=dpi);canvas=FigureCanvasGX(figure)
            ax=figure.add_subplot(projection='3d');ax.set_proj_type(projection)
            ax.set(xlim=(-2,2),ylim=(-2,2),zlim=(-2,2),xlabel='X',ylabel='Y',zlabel='Z')
            line,=ax.plot([-1.,0.,1.],[-1.,0.,1.],[-1.,.5,1.],color='darkred')
            points=ax.scatter([-1.,1.],[1.,-1.],[.4,.6],color='royalblue',depthshade=False,edgecolors='none',s=24)
            grid=np.linspace(-1.,1.,4);x,y=np.meshgrid(grid,grid)
            surface=ax.plot_surface(x,y,(x*x+y*y)/3-1,color='seagreen',shade=False,edgecolors='none')
            try:
                for frame in range(5):
                    ax.view_init(20+frame*9,-60+frame*13)
                    if frame==1:
                        line.set_data_3d([-1.,0.,1.],[1.,0.,-1.],[-1.,.2,1.])
                        points.set_offsets([[-1.,-1.],[1.,1.]]);points.set_3d_properties([.2,.8],zdir='z')
                    if frame==2:
                        line.set_color('purple');surface.set_alpha(1.)
                    if frame==3:
                        surface.remove();surface=ax.plot_surface(x,y,np.sin(x)*np.cos(y),color='seagreen',shade=False,edgecolors='none')
                    if frame==4:
                        figure.set_size_inches(7,4.5);line.set_data_3d([0.],[0.],[0.])
                    canvas.draw();image=canvas.buffer_rgba().copy();target=directory/f'{projection}-{dpi}-{frame}.npy'
                    if capture:np.save(target,image)
                    else:np.testing.assert_array_equal(image,np.load(target));pixels+=image.shape[0]*image.shape[1]
                    frames+=1
                previous=canvas.buffer_rgba().copy();matrix=ax.M.copy()
                line.set_data_3d([0.,np.nan],[0.,1.],[0.,1.])
                try:canvas.draw()
                except UnsupportedProfileError:pass
                else:raise AssertionError('nonfinite update was accepted')
                np.testing.assert_array_equal(canvas.buffer_rgba(),previous);np.testing.assert_array_equal(ax.M,matrix)
                line.set_data_3d([0.,1.],[0.,1.],[0.,1.]);canvas.draw()
            finally:canvas.close()
    return dict(frames=frames,compared_pixels=pixels,capture=capture)

if __name__=='__main__':
    parser=argparse.ArgumentParser();parser.add_argument('directory',type=Path);parser.add_argument('--capture',action='store_true');args=parser.parse_args();print(run(args.directory,args.capture))
