"""Lazy native window host and event-loop timers; no GPU or window at import."""
import time
import weakref

from matplotlib.backend_bases import TimerBase
from matplotlib_gx import _native

_host = None


def host():
    global _host
    if _host is None:
        if not hasattr(_native, "WindowHost"):
            raise RuntimeError("GX show requires a wheel built with the 'window' feature")
        _host = WindowLoop()
    return _host


class WindowLoop:
    def __init__(self):
        self.native = _native.WindowHost()
        self.managers = weakref.WeakValueDictionary()
        self.timers = weakref.WeakSet()
        self.pumping = False
        self.pending = []

    def show(self, manager):
        if self.pumping:
            if manager not in self.pending:
                self.pending.append(manager)
            return
        canvas = manager.canvas
        if canvas._gx_closed:
            return
        if manager._window is None:
            width, height = canvas.get_width_height()
            self.pumping = True
            try:
                window = self.native.create_window(manager.get_window_title(), width, height, self.dispatch)
            finally:
                self.pumping = False
            try:
                canvas._configure()
                canvas._gx_renderer.attach_window(window)
            except BaseException:
                window.set_visible(False)
                raise
            manager._window = window
            self.managers[window.id()] = manager
            canvas._gx_window_size(*window.size())
        manager._window.set_visible(True)
        canvas.draw_idle()

    def dispatch(self, identity, event):
        manager = self.managers.get(identity)
        if manager is not None and not manager.canvas._gx_closed:
            manager.canvas._gx_window_event(event)

    def flush(self, timeout_ms=0):
        if self.pumping:
            return
        now = time.monotonic()
        active = [timer for timer in self.timers if timer.deadline is not None]
        if active:
            timeout_ms = min(timeout_ms, max(0, int((min(t.deadline for t in active)-now)*1000)))
        self.pumping = True
        try:
            self.native.pump(self.dispatch, timeout_ms)
        finally:
            self.pumping = False
        pending, self.pending = self.pending, []
        for manager in pending:
            self.show(manager)
        now = time.monotonic()
        for timer in list(self.timers):
            if timer.deadline is not None and timer.deadline <= now:
                timer.fire()


class TimerGX(TimerBase):
    def __init__(self, *args, **kwargs):
        self.deadline = None
        super().__init__(*args, **kwargs)

    def _timer_start(self):
        self.deadline = time.monotonic() + self.interval / 1000
        host().timers.add(self)

    def _timer_stop(self):
        self.deadline = None

    def _timer_set_interval(self):
        if self.deadline is not None:
            self.deadline = time.monotonic() + self.interval / 1000

    def fire(self):
        self.deadline = None if self.single_shot else time.monotonic() + self.interval / 1000
        self._on_timer()
