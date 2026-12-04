"""Native top-left physical pixels to standard Matplotlib Canvas events."""
from matplotlib.backend_bases import KeyEvent, LocationEvent, MouseEvent, ResizeEvent


class WindowEvents:
    """Canvas mixin. Artist ownership and callback dispatch remain in Python."""

    def _gx_window_size(self, width, height, ratio):
        self._gx_suspended = width == 0 or height == 0
        if self._gx_suspended:
            return
        self._set_device_pixel_ratio(ratio)
        self.figure.set_size_inches(width / self.figure.dpi, height / self.figure.dpi, forward=False)
        ResizeEvent("resize_event", self)._process()
        self.draw_idle()

    def _gx_window_event(self, event):
        kind = event["kind"]
        if kind == "close":
            from matplotlib._pylab_helpers import Gcf
            Gcf.destroy(self.manager)
            return
        if kind in ("resize", "scale"):
            self._gx_window_size(*self.manager._window.size())
            return
        if kind == "draw":
            if not self._gx_suspended:
                self._gx_idle_pending = False
                self.draw()
            return
        if kind == "motion":
            self._gx_pointer = (event["x"], event["y"])
        x, top = self._gx_pointer
        y = None if top is None else self.figure.bbox.height - top
        if kind == "modifiers":
            self._gx_modifiers = set(event["modifiers"])
            return
        if kind in ("motion", "press", "release", "scroll"):
            button = event.get("button")
            if kind == "press":
                self._gx_buttons.add(button)
            elif kind == "release":
                self._gx_buttons.discard(button)
            name = {"motion": "motion_notify_event", "press": "button_press_event",
                    "release": "button_release_event", "scroll": "scroll_event"}[kind]
            mouse = MouseEvent(name, self, x, y, button=button, step=event.get("step", 0),
                       key=self._key, modifiers=self._gx_modifiers,
                       buttons=self._gx_buttons if kind == "motion" else None,
                       guiEvent=event)
            if kind == 'motion' and mouse.inaxes is not None and mouse.inaxes.name == '3d':
                # The M6 camera contract fixes roll=0. Reuse official azel
                # interaction locally without changing global user rcParams.
                from matplotlib import rc_context
                with rc_context({'axes3d.mouserotationstyle': 'azel'}):
                    mouse._process()
            else:
                mouse._process()
        elif kind in ("key_press", "key_release"):
            key = event["key"]
            prefixes = [modifier for modifier in ("ctrl", "alt", "super", "shift")
                        if modifier in self._gx_modifiers and modifier != key
                        and not (modifier == "shift" and len(key) == 1)
                        and not (modifier == "ctrl" and key == "control")]
            KeyEvent(kind + "_event", self, "+".join([*prefixes, key]), x, y, guiEvent=event)._process()
        elif kind in ("enter", "leave"):
            LocationEvent("figure_" + kind + "_event", self, x, y, guiEvent=event)._process()
        elif kind == "focus" and not event["focused"]:
            # Cancel in-progress callback-owned drags before a late release.
            KeyEvent("key_press_event", self, "escape", x, y, guiEvent=event)._process()
            self._gx_buttons.clear()
            self._gx_modifiers.clear()
