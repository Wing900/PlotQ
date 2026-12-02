"""Real OS picking/inverse-transform acceptance on positive log axes."""
import argparse
import ctypes
from ctypes import wintypes
import json
from pathlib import Path
import sys


def main():
    parser = argparse.ArgumentParser(__doc__)
    parser.add_argument('--output', type=Path, required=True)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=False)
    sys.path.insert(0, str(Path(__file__).resolve().parents[1]/'examples'))
    import matplotlib
    matplotlib.use('module://matplotlib_gx.frontend.backend')
    import numpy as np
    from matplotlib import pyplot as plt
    from PIL import Image, ImageGrab
    from math_log_window import create_window
    scene, controller = create_window()
    canvas = scene.figure.canvas
    user = ctypes.windll.user32
    user.FindWindowW.argtypes = [wintypes.LPCWSTR, wintypes.LPCWSTR]
    user.FindWindowW.restype = wintypes.HWND
    user.ClientToScreen.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.POINT)]
    user.SetForegroundWindow.argtypes = [wintypes.HWND]
    user.SetWindowPos.argtypes = [wintypes.HWND, wintypes.HWND, ctypes.c_int, ctypes.c_int,
                                 ctypes.c_int, ctypes.c_int, ctypes.c_uint]
    report = {'events': [], 'checks': {}}
    canvas.mpl_connect('button_release_event', lambda e: report['events'].append(
        dict(name=e.name, xdata=e.xdata, ydata=e.ydata)))
    canvas.mpl_connect('close_event', lambda e: report['events'].append(dict(name=e.name)))
    title = 'GX M5 log inverse OS acceptance'
    canvas.manager.set_window_title(title)

    def pump(seconds=.15):
        canvas.start_event_loop(seconds)

    def move(x):
        px, py = scene.axes.transData.transform((x, x**scene.exponent))
        point = wintypes.POINT(round(px), round(scene.figure.bbox.height-py))
        assert user.ClientToScreen(hwnd, ctypes.byref(point))
        assert user.SetCursorPos(point.x, point.y)
        pump()
        return scene.axes.transData.inverted().transform((round(px), round(py)))[0]

    def drag(target):
        move(scene.upper)
        user.mouse_event(2, 0, 0, 0, 0); pump()
        assert controller.active
        expected = move(target)
        user.mouse_event(4, 0, 0, 0, 0); pump()
        assert not controller.active
        # Win32 cursor coordinates are integral physical pixels; compare to
        # the official inverse at the actual injected pixel, including linear x.
        np.testing.assert_allclose(scene.upper, expected, rtol=1e-12, atol=1e-12)
        np.testing.assert_allclose(scene.point.get_xydata()[0], scene.position())

    try:
        scene.figure.show()
        hwnd = user.FindWindowW(None, title)
        assert hwnd
        user.SetWindowPos(hwnd, wintypes.HWND(-1), 0, 0, 0, 0, 0x0001|0x0002|0x0040)
        user.SetForegroundWindow(hwnd); pump(.4)
        drag(100.)
        report['checks']['log_release'] = scene.upper
        original = scene.upper
        move(scene.upper); user.mouse_event(2, 0, 0, 0, 0); pump()
        move(300.)
        user.keybd_event(0x1B, 0, 0, 0); user.keybd_event(0x1B, 0, 2, 0); pump()
        user.mouse_event(4, 0, 0, 0, 0); pump()
        assert scene.upper == original and not controller.active
        report['checks']['escape_late_release'] = True
        scene.axes.invert_xaxis(); scene.figure.set_size_inches(8, 6); canvas.draw_idle(); pump(.3)
        drag(25.)
        report['checks']['reverse_resize_release'] = scene.upper
        for key, scales in ((0x58, ('log', 'linear')), (0x59, ('linear', 'log')), (0x4C, ('log', 'log'))):
            user.keybd_event(key, 0, 0, 0); user.keybd_event(key, 0, 2, 0); pump()
            assert (scene.axes.get_xscale(), scene.axes.get_yscale()) == scales
            drag(50. if scene.upper < 40 else 20.)
        report['checks']['all_scale_modes_inverse'] = True
        report['checks']['example_os_keys_x_y_l'] = True
        count = canvas._gx_renderer.stats()['frame_count']
        for _ in range(100): canvas.draw_idle()
        pump(); assert canvas._gx_renderer.stats()['frame_count'] == count+1
        pump(.25); assert canvas._gx_renderer.stats()['frame_count'] == count+1
        assert canvas._gx_renderer.stats()['readback_count'] == 0
        report['checks']['coalesced_idle'] = True
        point = wintypes.POINT(0, 0); assert user.ClientToScreen(hwnd, ctypes.byref(point))
        width, height = canvas.get_width_height(physical=True)
        screen = ImageGrab.grab((point.x, point.y, point.x+width, point.y+height), all_screens=True)
        screen.save(args.output/'surface.png')
        pixels = canvas.buffer_rgba(); Image.fromarray(pixels).save(args.output/'readback.png')
        difference = np.abs(np.asarray(screen)[..., :3].astype(float)-pixels[..., :3])
        report['surface_difference'] = dict(mean=float(difference.mean()),p99=float(np.percentile(difference,99)))
        report['native'] = canvas._gx_renderer.stats()
        plt.close(scene.figure)
        assert canvas._gx_renderer.stats()['closed']
        assert sum(e['name']=='close_event' for e in report['events']) == 1
        assert 'matplotlib.backends.backend_agg' not in sys.modules
        report['status'] = 'PASS'
    except BaseException as error:
        report.update(status='FAILED', error=repr(error)); raise
    finally:
        user.mouse_event(4, 0, 0, 0, 0)
        controller.close(); plt.close('all')
        (args.output/'results.json').write_text(json.dumps(report,indent=2),encoding='utf-8')


if __name__ == '__main__':
    main()
