"""Reusable Matplotlib callback owner for a one-dimensional control point.

No native edit proposal also mutates this Artist: the Python callback is the
single owner. Picking uses physical display coordinates supplied by the Canvas.
"""
import numpy as np


class DragUpperLimit:
    def __init__(self, scene, *, radius_pixels=12, point_position=None):
        self.scene = scene
        self.canvas = scene.figure.canvas
        self.radius_pixels = float(radius_pixels)
        self.point_position = point_position or (lambda: self.scene.point.get_offsets()[0])
        self.active = False
        self.original = None
        self.connections = [self.canvas.mpl_connect(name, callback) for name, callback in (
            ("button_press_event", self.press), ("motion_notify_event", self.move),
            ("button_release_event", self.release), ("key_press_event", self.key),
            ("close_event", self.close))]

    def press(self, event):
        if event.button != 1 or event.inaxes is not self.scene.axes or self.active:
            return
        point = self.point_position()
        pixel = self.scene.axes.transData.transform(point)
        if np.hypot(event.x - pixel[0], event.y - pixel[1]) > self.radius_pixels:
            return
        if not self.canvas.widgetlock.available(self):
            return
        self.canvas.widgetlock(self)
        try:
            self.canvas.grab_mouse(self.scene.axes)
        except BaseException:
            self.canvas.widgetlock.release(self)
            raise
        self.original = float(point[0])
        self.active = True

    def _update(self, event):
        # Invert the CURRENT transform after resize or reversed axes. A release
        # outside the axes still commits its clamped final coordinate.
        if event.x is None or event.y is None:
            return
        upper = self.scene.axes.transData.inverted().transform((event.x, event.y))[0]
        if np.isfinite(upper):
            self.scene.update(upper)
            self.canvas.draw_idle()

    def move(self, event):
        if self.active:
            self._update(event)

    def release(self, event):
        if self.active and event.button == 1:
            try:
                self._update(event)
            finally:
                self._finish()

    def key(self, event):
        if self.active and event.key == "escape":
            try:
                self.scene.update(self.original)
                self.canvas.draw_idle()
            finally:
                self._finish()

    def _finish(self):
        self.active = False
        self.original = None
        self.canvas.release_mouse(self.scene.axes)
        if self.canvas.widgetlock.isowner(self):
            self.canvas.widgetlock.release(self)

    def close(self, event=None):
        self._finish()
        for connection in self.connections:
            self.canvas.mpl_disconnect(connection)
        self.connections.clear()
