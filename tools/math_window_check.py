"""Real Windows Surface / OS input / release / cancel / idle acceptance."""
import argparse
import ctypes
from ctypes import wintypes
import json
from pathlib import Path
import sys


def main():
    parser = argparse.ArgumentParser(__doc__)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=False)
    sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "examples"))
    import matplotlib
    matplotlib.use("module://matplotlib_gx.frontend.backend")
    from matplotlib import pyplot as plt
    import numpy as np
    from PIL import Image, ImageGrab
    from interactive_math.baseline import create_scene
    from interactive_math.drag import DragUpperLimit
    user32 = ctypes.windll.user32
    user32.FindWindowW.argtypes = [wintypes.LPCWSTR, wintypes.LPCWSTR]
    user32.FindWindowW.restype = wintypes.HWND
    user32.ClientToScreen.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.POINT)]
    user32.SetForegroundWindow.argtypes = [wintypes.HWND]
    user32.GetForegroundWindow.restype = wintypes.HWND
    user32.SetWindowPos.argtypes = [wintypes.HWND, wintypes.HWND, ctypes.c_int, ctypes.c_int, ctypes.c_int, ctypes.c_int, ctypes.c_uint]
    report = {"events": [], "checks": {}}
    scene = create_scene()
    scene.update(1)
    canvas = scene.figure.canvas
    controller = DragUpperLimit(scene)
    for name in ("button_press_event", "motion_notify_event", "button_release_event", "resize_event", "close_event"):
        canvas.mpl_connect(name, lambda event: report["events"].append(dict(name=event.name,
            x=getattr(event, "x", None), y=getattr(event, "y", None))))
    title = "GX M1 automated Surface acceptance"
    canvas.manager.set_window_title(title)

    def pump(seconds=.15):
        canvas.start_event_loop(seconds)

    def move(upper):
        xy = scene.axes.transData.transform([upper, upper**2])
        point = wintypes.POINT(round(xy[0]), round(scene.figure.bbox.height-xy[1]))
        if not user32.ClientToScreen(hwnd, ctypes.byref(point)):
            raise ctypes.WinError()
        if not user32.SetCursorPos(point.x, point.y):
            raise ctypes.WinError()
        pump()

    try:
        plt.show(block=False)
        hwnd = user32.FindWindowW(None, title)
        assert hwnd, "real native window missing"
        user32.SetWindowPos(hwnd, wintypes.HWND(-1), 0, 0, 0, 0, 0x0001 | 0x0002 | 0x0040)
        report['foreground_result'] = bool(user32.SetForegroundWindow(hwnd))
        pump(.4)
        report['window'] = dict(hwnd=int(hwnd), foreground=int(user32.GetForegroundWindow() or 0),
                                size=canvas.manager._window.size(), native=canvas._gx_renderer.stats())
        initial = wintypes.POINT(0, 0)
        user32.ClientToScreen(hwnd, ctypes.byref(initial))
        report['window']['origin'] = (initial.x, initial.y)
        w, h = canvas.get_width_height(physical=True)
        ImageGrab.grab((initial.x, initial.y, initial.x+w, initial.y+h), all_screens=True).save(args.output/'initial-surface.png')
        move(1)
        user32.mouse_event(2, 0, 0, 0, 0)
        pump()
        move(1.5)
        user32.mouse_event(4, 0, 0, 0, 0)
        pump()
        actual = float(scene.point.get_offsets()[0, 0])
        assert abs(actual-1.5) < .015, ("release", actual)
        assert not controller.active
        report["checks"]["release"] = actual
        move(actual)
        user32.mouse_event(2, 0, 0, 0, 0)
        pump()
        move(1.8)
        user32.keybd_event(0x1B, 0, 0, 0)
        user32.keybd_event(0x1B, 0, 2, 0)
        pump()
        user32.mouse_event(4, 0, 0, 0, 0)
        pump()
        assert abs(float(scene.point.get_offsets()[0, 0])-actual) < 1e-12
        assert not controller.active
        report["checks"]["cancel_late_release"] = True
        scene.figure.set_size_inches(8, 6)
        pump(.3)
        report["checks"]["size"] = canvas.get_width_height(physical=True)
        before = canvas._gx_renderer.stats()["frame_count"]
        for _ in range(100):
            canvas.draw_idle()
        pump()
        after = canvas._gx_renderer.stats()["frame_count"]
        assert after-before == 1, ("idle coalescing", after-before)
        pump(.25)
        assert canvas._gx_renderer.stats()["frame_count"] == after
        report["checks"]["idle_coalescing"] = after-before
        assert canvas._gx_renderer.stats()["readback_count"] == 0
        point = wintypes.POINT(0, 0)
        user32.ClientToScreen(hwnd, ctypes.byref(point))
        width, height = canvas.get_width_height(physical=True)
        screen = ImageGrab.grab((point.x, point.y, point.x+width, point.y+height), all_screens=True)
        screen.save(args.output / "surface.png")
        pixels = canvas.buffer_rgba()
        Image.fromarray(pixels).save(args.output / "readback.png")
        difference = np.abs(np.asarray(screen).astype(float)[..., :3] - pixels[..., :3])
        report["surface_difference"] = dict(mean=float(difference.mean()), p99=float(np.percentile(difference,99)))
        report["native"] = canvas._gx_renderer.stats()
        plt.close(scene.figure)
        assert canvas._gx_renderer.stats()["closed"]
        assert sum(e["name"] == "close_event" for e in report["events"]) == 1
        report["checks"]["close"] = True
        # Reuse the main-thread host after closing the first native window.
        second, third = plt.figure(figsize=(3, 2)), plt.figure(figsize=(3, 2))
        second.add_subplot().plot([0, 1], [0, 1])
        third.add_subplot().plot([0, 1], [1, 0])
        second.show()
        third.show()
        third.canvas.start_event_loop(.25)
        assert second.canvas._gx_renderer.stats()['frame_count'] > 0
        assert third.canvas._gx_renderer.stats()['frame_count'] > 0
        assert second.canvas.manager._window.id() != third.canvas.manager._window.id()
        plt.close(second)
        count = third.canvas._gx_renderer.stats()['frame_count']
        third.canvas.draw_idle()
        third.canvas.start_event_loop(.15)
        assert third.canvas._gx_renderer.stats()['frame_count'] == count + 1
        plt.close(third)
        report['checks']['reopen_independent_windows'] = True
    except BaseException as error:
        report["error"] = repr(error)
        raise
    finally:
        user32.mouse_event(4, 0, 0, 0, 0)
        controller.close()
        plt.close("all")
        (args.output / "results.json").write_text(json.dumps(report, indent=2), encoding="utf-8")
    print(json.dumps(report["checks"]))


if __name__ == "__main__":
    main()
