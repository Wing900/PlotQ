"""Standard mplot3d helix + circles. Space changes source data; drag or scroll.

GX M6: opaque surfaces depth-test internally; lines/circles remain foreground.
Axes use a fixed-corner teaching triad with horizontal, readable axis titles.
"""
import numpy as np
import matplotlib
matplotlib.use('module://matplotlib_gx.frontend.backend')
from matplotlib import pyplot as plt


def create_scene():
    fig = plt.figure(figsize=(9.6,7.2), dpi=100)
    ax = fig.add_subplot(projection='3d')
    t = np.linspace(0,6*np.pi,1024)
    line, = ax.plot(np.cos(t),np.sin(t),t/(3*np.pi)-1,color='royalblue',linewidth=2)
    points = ax.scatter([1,0,-1],[0,1,0],[-1,0,1],s=80,color='orangered',depthshade=False)
    ax.set(xlim=(-1.5,1.5),ylim=(-1.5,1.5),zlim=(-1.5,1.5),xlabel='X',ylabel='Y',zlabel='Height')
    state = [0.]
    def update(phase):
        line.set_data_3d(np.cos(t+phase),np.sin(t+phase),t/(3*np.pi)-1)
        angles = np.array([0,np.pi/2,np.pi])+phase
        points.set_offsets(np.column_stack([np.cos(angles),np.sin(angles)]))
        points.set_3d_properties([-1,0,1],zdir='z')
    def key(event):
        if event.key == ' ':
            state[0] += .3
            update(state[0]); fig.canvas.draw_idle()
    fig.canvas.mpl_connect('key_press_event',key)
    fig.canvas.manager.set_window_title('GX M6 helix | Space: update | Drag: orbit | Wheel: zoom')
    return fig,ax,update


if __name__ == '__main__':
    create_scene()
    plt.show()
