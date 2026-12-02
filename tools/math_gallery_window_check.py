"""Run the delivered examples with real OS keys through their actual callbacks."""
import argparse
import ctypes
from ctypes import wintypes
import importlib
import json
from pathlib import Path
import sys


def main():
    parser = argparse.ArgumentParser(__doc__)
    parser.add_argument('--output', type=Path, required=True)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=False)
    sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'examples'))
    import matplotlib
    matplotlib.use('module://matplotlib_gx.frontend.backend')
    from matplotlib import pyplot as plt
    import numpy as np
    from PIL import ImageGrab
    user = ctypes.windll.user32
    user.FindWindowW.argtypes = [wintypes.LPCWSTR, wintypes.LPCWSTR]
    user.FindWindowW.restype = wintypes.HWND
    user.SetForegroundWindow.argtypes = [wintypes.HWND]
    user.ClientToScreen.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.POINT)]
    user.SetWindowPos.argtypes = [wintypes.HWND, wintypes.HWND, ctypes.c_int,
                                 ctypes.c_int, ctypes.c_int, ctypes.c_int, ctypes.c_uint]
    report = {}
    show = plt.show
    try:
        for name in ('statistics', 'fields'):
            # Only control blocking: callbacks and all Artist work are the
            # delivered example's own implementation.
            plt.show = lambda: show(block=False)
            importlib.import_module('math_' + name + '_window').main()
            plt.show = show
            figure = plt.gcf()
            canvas = figure.canvas
            # The original 12 x 7.2 inch Figure must survive the first show.
            # An initial physical/logical size mixup enlarges text relative to
            # panels and clips the example's instructions on scaled monitors.
            np.testing.assert_allclose(figure.get_size_inches(), (12, 7.2), atol=.01)
            title = 'GX M4 gallery acceptance ' + name
            canvas.manager.set_window_title(title)
            hwnd = user.FindWindowW(None, title)
            assert hwnd
            user.SetWindowPos(hwnd, wintypes.HWND(-1), 0, 0, 0, 0, 0x0001 | 0x0002 | 0x0040)
            user.SetForegroundWindow(hwnd)
            canvas.start_event_loop(.4)
            focus = wintypes.POINT(20, 20)
            assert user.ClientToScreen(hwnd, ctypes.byref(focus))
            assert user.SetCursorPos(focus.x, focus.y)
            user.mouse_event(2, 0, 0, 0, 0)
            user.mouse_event(4, 0, 0, 0, 0)
            canvas.start_event_loop(.15)
            keys = []
            report[name] = dict(keys=keys)
            canvas.mpl_connect('key_press_event', lambda event: keys.append(event.key))

            def press(code):
                user.keybd_event(code, 0, 0, 0)
                user.keybd_event(code, 0, 2, 0)
                canvas.start_event_loop(.4)

            if name == 'statistics':
                original = figure.axes[1].lines[0].get_xdata().copy()
                press(ord('R'))
                assert not np.array_equal(original, figure.axes[1].lines[0].get_xdata())
                press(ord('V'))
                assert tuple(figure.axes[0].get_xlim()) == (-2., 2.)
                assert keys == ['r', 'v'], keys
            else:
                original = figure.axes[0].images[0].get_array().copy()
                press(0x20)
                assert not np.ma.allequal(original, figure.axes[0].images[0].get_array())
                assert figure.axes[5].texts[0].get_text().startswith('phase=0.20')
                assert keys == [' '], keys
            stats = canvas._gx_renderer.stats()
            assert stats['readback_count'] == 0
            count = stats['frame_count']
            canvas.start_event_loop(.25)
            assert canvas._gx_renderer.stats()['frame_count'] == count
            point = wintypes.POINT(0, 0)
            assert user.ClientToScreen(hwnd, ctypes.byref(point))
            width, height = canvas.get_width_height(physical=True)
            ImageGrab.grab((point.x, point.y, point.x+width, point.y+height), all_screens=True).save(args.output / (name+'.png'))
            report[name] = dict(keys=keys, idle_frames=0, native=stats)
            plt.close(figure)
            assert canvas._gx_renderer.stats()['closed']
        assert 'matplotlib.backends.backend_agg' not in sys.modules
        report['status'] = 'PASS'
    except BaseException as error:
        report.update(status='FAILED', error=repr(error))
        raise
    finally:
        plt.show = show
        plt.close('all')
        (args.output / 'results.json').write_text(json.dumps(report, indent=2), encoding='utf-8')


if __name__ == '__main__':
    main()
