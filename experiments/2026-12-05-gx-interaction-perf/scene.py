"""Frozen E0 scene: independent background/control arrays and deterministic inputs."""
from dataclasses import dataclass
import numpy as np
from matplotlib import pyplot as plt

SEED = 20261205

def trajectory(count=260):
    t = np.arange(count) * (2*np.pi/240)
    return np.column_stack((.5+.32*np.cos(t), .5+.32*np.sin(2*t)))

@dataclass
class Scene:
    figure: object
    axes: object
    background: object
    control: object
    points: np.ndarray
    colors: np.ndarray

    def update(self, action, index):
        if action == 'control':
            self.control.set_offsets(trajectory()[index % 260:index % 260+1])
        elif action == 'background':
            self.background.set_offsets((self.points + .002*np.sin(index)) % 1)
        elif action == 'color':
            colors = self.colors.copy()
            colors[..., 0] = .3+.1*np.sin(index)
            self.background.set_facecolors(colors)

def create_scene(n, style):
    rng = np.random.default_rng(SEED)
    points = rng.uniform(.02, .98, (n, 2))
    colors = np.array([[.2,.4,.7,1.]])
    sizes = 9.
    if style == 'vector':
        colors = np.column_stack((rng.uniform(.1,.5,n),rng.uniform(.3,.7,n),rng.uniform(.5,.9,n),np.ones(n)))
        sizes = rng.uniform(4,16,n)
    fig, ax = plt.subplots(figsize=(9.6,7.2),dpi=100)
    ax.set(xlim=(0,1),ylim=(0,1),title='PlotQ interaction performance: static background')
    ax.set_autoscale_on(False)
    bg = ax.scatter(points[:,0],points[:,1],s=sizes,c=colors,edgecolors='none')
    control = ax.scatter([.82],[.5],s=64,c='red',edgecolors='none',zorder=5)
    return Scene(fig,ax,bg,control,points,colors)
