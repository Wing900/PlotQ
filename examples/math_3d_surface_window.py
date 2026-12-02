"""Standard plot_surface parameter updates by remove + rebuild.

Space updates sin(X + phase) cos(Y); P toggles perspective/orthographic.
Opaque surfaces depth-test internally; mixed lines/circles are foreground.
"""
import numpy as np
import matplotlib
matplotlib.use('module://matplotlib_gx.frontend.backend')
from matplotlib import pyplot as plt


def create_scene():
    fig = plt.figure(figsize=(9.6,7.2),dpi=100)
    ax = fig.add_subplot(projection='3d')
    x,y = np.meshgrid(np.linspace(-3,3,49),np.linspace(-3,3,49))
    holder = [ax.plot_surface(x,y,np.sin(x)*np.cos(y),color='mediumseagreen',shade=False)]
    ax.set(xlim=(-3,3),ylim=(-3,3),zlim=(-1.3,1.3),xlabel='X',ylabel='Y',zlabel='sin(X + phase) cos(Y)')
    state = [0.,False]
    def update(phase):
        holder[0].remove()
        holder[0] = ax.plot_surface(x,y,np.sin(x+phase)*np.cos(y),color='mediumseagreen',shade=False)
    def key(event):
        if event.key == ' ':
            state[0] += .3; update(state[0]); fig.canvas.draw_idle()
        elif event.key == 'p':
            state[1] = not state[1]
            ax.set_proj_type('ortho' if state[1] else 'persp'); fig.canvas.draw_idle()
    fig.canvas.mpl_connect('key_press_event',key)
    fig.canvas.manager.set_window_title('GX M6 surface | Space: parameter | P: projection | Drag / Wheel')
    return fig,ax,update


if __name__ == '__main__':
    create_scene()
    plt.show()
