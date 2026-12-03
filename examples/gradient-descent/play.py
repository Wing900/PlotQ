"""GX gradient descent playground. Run this file; close the window to quit."""
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parents[2]
# Use the current validated Python frontend and the verified native extension.
ARTIFACT = ROOT / 'output/layout-revalidation-candidate-v1/artifact'
sys.path.insert(0, str(ARTIFACT))
import matplotlib_gx
matplotlib_gx.__path__.insert(0, str(ROOT / 'python/matplotlib_gx'))
import matplotlib
matplotlib.use('module://matplotlib_gx.frontend.backend')
import numpy as np
from matplotlib import pyplot as plt
from matplotlib.patches import Rectangle


class Playground:
    def __init__(self):
        plt.rcParams.update({'font.family': 'DejaVu Sans', 'font.size': 10})
        self.fig = plt.figure(figsize=(12, 7.5), dpi=100, facecolor='#f6f8fc')
        self.fig.canvas.manager.set_window_title('GX - Gradient descent playground')
        self.map = self.fig.add_axes([.075, .16, .48, .69], facecolor='white')
        self.loss = self.fig.add_axes([.64, .56, .31, .29], facecolor='white')
        self.controls = self.fig.add_axes([.60, .12, .37, .34])
        self.controls.set(xlim=(0, 1), ylim=(0, 1)); self.controls.set_axis_off()
        self.fig.text(.075, .95, 'GRADIENT DESCENT', fontsize=20, color='#18243d')
        self.fig.text(.075, .905, 'Click or drag the point. Watch the same step in both plots.', color='#56647b')
        self.fig.text(.075, .025, 'Space: play/pause    Right: one step    R: reset    Up/Down: learning rate    C: change valley', fontsize=10, color='#56647b')
        self.conditions = [8., 2., 18.]; self.condition = 0
        self.alpha = .12; self.running = False; self.dragging = False
        self.history = []; self.values = []; self.start = np.array([2.6, 1.8])
        self.buttons = {}
        for name, label, x in [('play', 'PLAY', .03), ('step', 'STEP', .35), ('reset', 'RESET', .67)]:
            patch = Rectangle((x, .72), .28, .19, facecolor='#e1e9f8', edgecolor='none')
            self.controls.add_patch(patch)
            text = self.controls.text(x+.14, .815, label, ha='center', va='center', color='#203c68')
            self.buttons[name] = (patch, text)
        self.controls.text(.03, .59, 'Learning rate', color='#56647b')
        self.rate_text = self.controls.text(.97, .59, '', ha='right', color='#203c68')
        self.controls.plot([.06, .94], [.44, .44], color='#b4c3dc', lw=5)
        self.knob, = self.controls.plot([], [], 'o', color='#2764d8', markersize=11)
        self.controls.text(.06, .32, '0.005', fontsize=9, color='#56647b')
        self.controls.text(.94, .32, '0.300', ha='right', fontsize=9, color='#56647b')
        self.valley_text = self.controls.text(.03, .16, '', color='#203c68')
        self.controls.text(.03, .025, 'Click here / press C to change valley', fontsize=9, color='#56647b')
        self.status = self.fig.text(.075, .075, '', fontsize=10, color='#203c68')
        self.timer = self.fig.canvas.new_timer(interval=100)
        self.timer.add_callback(self.tick)
        self.contours = None
        self.setup_landscape()
        self.path, = self.map.plot([], [], '-', color='#ef6a42', lw=2, zorder=4)
        self.point, = self.map.plot([], [], 'o', color='#e8463a', markersize=9, zorder=6)
        self.next_line, = self.map.plot([], [], '--', color='#2867d8', lw=1.5, zorder=5)
        self.next_point, = self.map.plot([], [], 'o', color='#2867d8', markersize=5, zorder=5)
        self.curve, = self.loss.plot([], [], '-', color='#2764d8', lw=2)
        self.loss_point, = self.loss.plot([], [], 'o', color='#e8463a', markersize=6)
        self.loss.set(xlabel='Step', ylabel='Loss', title='Loss history', xlim=(0, 30), ylim=(0, 30))
        for name, callback in [('button_press_event', self.press), ('motion_notify_event', self.move),
                               ('button_release_event', self.release), ('key_press_event', self.key),
                               ('close_event', self.close)]:
            self.fig.canvas.mpl_connect(name, callback)
        self.reset(self.start)

    def setup_landscape(self):
        theta = np.deg2rad(28)
        rotation = np.array([[np.cos(theta), -np.sin(theta)], [np.sin(theta), np.cos(theta)]])
        self.H = rotation @ np.diag([1., self.conditions[self.condition]]) @ rotation.T
        if self.contours is not None: self.contours.remove()
        axis = np.linspace(-3.5, 3.5, 121)
        x, y = np.meshgrid(axis, axis)
        z = .5 * (self.H[0, 0]*x*x + 2*self.H[0, 1]*x*y + self.H[1, 1]*y*y)
        self.contours = self.map.contour(x, y, z, levels=[.08, .25, .6, 1.2, 2.5, 5, 10, 20, 40, 80], colors=['#a7bdd9'], linewidths=1)
        self.map.set(xlim=(-3.5, 3.5), ylim=(-3.5, 3.5), xlabel='x', ylabel='y', title='Landscape and descent path')
        self.map.set_aspect('equal', adjustable='box')
        if not hasattr(self, 'minimum'):
            self.minimum, = self.map.plot([0], [0], 'o', color='#23966d', markersize=12, markeredgewidth=2)
        self.valley_text.set_text(f'Valley steepness: {self.conditions[self.condition]:.0f}   |   stable rate < {2/self.conditions[self.condition]:.3f}')

    def value(self, p): return float(.5 * p @ self.H @ p)

    def pause(self):
        self.running = False; self.timer.stop()
        self.buttons['play'][1].set_text('PLAY')

    def reset(self, point=None):
        self.pause()
        if point is not None: self.start = np.array(point, dtype=float)
        self.history = [self.start.copy()]; self.values = [self.value(self.start)]
        self.refresh()

    def refresh(self, message=None):
        p = self.history[-1]; points = np.array(self.history)
        proposed = p - self.alpha * (self.H @ p)
        preview = np.clip(proposed, -3.5, 3.5)
        self.path.set_data(points[:, 0], points[:, 1]); self.point.set_data([p[0]], [p[1]])
        self.next_line.set_data([p[0], preview[0]], [p[1], preview[1]])
        self.next_point.set_data([preview[0]], [preview[1]])
        steps = np.arange(len(self.values))
        self.curve.set_data(steps, self.values); self.loss_point.set_data([steps[-1]], [self.values[-1]])
        self.loss.set_xlim(0, max(30, len(self.values)))
        self.loss.set_ylim(0, max(1., max(self.values)*1.12))
        self.knob.set_data([.06 + .88*(self.alpha-.005)/.295], [.44])
        self.rate_text.set_text(f'{self.alpha:.3f}')
        stable = self.alpha < 2 / self.conditions[self.condition]
        self.rate_text.set_color('#203c68' if stable else '#d94632')
        detail = message or ('Converged! Drag to try again.' if np.linalg.norm(self.H @ p) < 1e-5 else 'Blue: next step' if stable else 'Rate too large: expect oscillation / divergence')
        self.status.set_text(f'Step {steps[-1]}    loss {self.values[-1]:.5f}    |grad| {np.linalg.norm(self.H @ p):.4f}    |    {detail}')
        self.fig.canvas.draw_idle()

    def step(self):
        p = self.history[-1]
        if np.linalg.norm(self.H @ p) < 1e-5:
            self.pause(); self.refresh(); return
        q = p - self.alpha * (self.H @ p)
        self.history.append(q); self.values.append(self.value(q))
        if np.max(np.abs(q)) > 3.5:
            self.pause(); self.refresh('Left the plot: lower the rate and RESET.'); return
        if len(self.history) >= 501:
            self.pause(); self.refresh('500 steps reached. RESET or choose a new start.'); return
        self.refresh()

    def toggle(self):
        if self.running: self.pause()
        else:
            if np.max(np.abs(self.history[-1])) > 3.5: self.reset()
            self.running = True; self.buttons['play'][1].set_text('PAUSE'); self.timer.start()
        self.refresh()

    def tick(self):
        if self.running: self.step()

    def set_rate(self, x):
        self.alpha = float(np.clip(.005 + .295*(x-.06)/.88, .005, .3)); self.refresh()

    def change_valley(self):
        self.pause(); self.condition = (self.condition+1) % len(self.conditions)
        self.setup_landscape(); self.reset()

    def press(self, event):
        if event.button != 1 or event.xdata is None: return
        if event.inaxes is self.map:
            self.dragging = 'point'; self.reset([event.xdata, event.ydata])
        elif event.inaxes is self.controls:
            x, y = event.xdata, event.ydata
            if .34 <= y <= .53:
                self.dragging = 'slider'; self.set_rate(x)
            elif .72 <= y <= .91:
                for name, (patch, _) in self.buttons.items():
                    if patch.get_x() <= x <= patch.get_x()+patch.get_width():
                        {'play': self.toggle, 'step': self.step, 'reset': self.reset}[name](); break
            elif y < .23: self.change_valley()

    def move(self, event):
        if event.xdata is None: return
        if self.dragging == 'point' and event.inaxes is self.map: self.reset([event.xdata, event.ydata])
        elif self.dragging == 'slider' and event.inaxes is self.controls: self.set_rate(event.xdata)

    def release(self, event): self.dragging = False

    def key(self, event):
        if event.key == ' ': self.toggle()
        elif event.key in ('right', 'enter'): self.pause(); self.step()
        elif event.key == 'r': self.reset()
        elif event.key in ('up', 'down'):
            self.alpha = float(np.clip(self.alpha + (.005 if event.key=='up' else -.005), .005, .3)); self.refresh()
        elif event.key == 'c': self.change_valley()

    def close(self, event): self.timer.stop()


if __name__ == '__main__':
    app = Playground()
    if '--smoke' in sys.argv:
        from PIL import Image
        for _ in range(25): app.step()
        assert app.values[-1] < app.values[0]
        app.change_valley(); app.reset([2., -1.]); app.step()
        app.fig.canvas.draw()
        Image.fromarray(np.asarray(app.fig.canvas.buffer_rgba())).save(Path(__file__).with_name('preview.png'))
        app.fig.show(); app.fig.canvas.start_event_loop(.3)
        plt.close(app.fig)
        print('GX multi-axes gradient descent smoke passed', flush=True)
    else:
        plt.show()
