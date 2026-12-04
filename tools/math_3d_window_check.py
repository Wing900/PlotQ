"""Real OS interaction and surface/readback pairing for both M6 lessons."""
import argparse
import ctypes
from ctypes import wintypes
import json
from pathlib import Path
import sys


def main():
    parser = argparse.ArgumentParser(__doc__)
    parser.add_argument('--output',type=Path,required=True)
    args = parser.parse_args()
    args.output.mkdir(parents=True,exist_ok=False)
    sys.path.insert(0,str(Path(__file__).resolve().parents[1]/'examples'))
    from math_3d_helix_window import create_scene as helix
    from math_3d_surface_window import create_scene as surface
    import numpy as np
    from matplotlib import pyplot as plt
    from PIL import Image, ImageGrab
    user = ctypes.windll.user32
    user.FindWindowW.argtypes = [wintypes.LPCWSTR,wintypes.LPCWSTR]
    user.FindWindowW.restype = wintypes.HWND
    user.ClientToScreen.argtypes = [wintypes.HWND,ctypes.POINTER(wintypes.POINT)]
    user.SetForegroundWindow.argtypes = [wintypes.HWND]
    user.SetWindowPos.argtypes = [wintypes.HWND,wintypes.HWND,ctypes.c_int,ctypes.c_int,ctypes.c_int,ctypes.c_int,ctypes.c_uint]
    user.PostMessageW.argtypes = [wintypes.HWND,wintypes.UINT,wintypes.WPARAM,wintypes.LPARAM]
    report = {'scenes':{}}
    try:
        for name,create in [('helix',helix),('surface',surface)]:
            fig,ax,update = create()
            canvas = fig.canvas
            events = []
            receipts = []
            canvas.mpl_connect('close_event',lambda e:events.append('close'))
            canvas.mpl_connect('button_release_event',lambda e:events.append('release'))
            canvas.mpl_connect('draw_event',lambda e:receipts.append(dict(canvas._gx_receipt)))
            title = 'PlotQ M6 OS acceptance '+name
            canvas.manager.set_window_title(title)
            plt.show(block=False)
            hwnd = user.FindWindowW(None,title)
            assert hwnd
            user.SetWindowPos(hwnd,wintypes.HWND(-1),20,20,0,0,0x0001|0x0040)
            user.SetForegroundWindow(hwnd)
            def pump(seconds=.2): canvas.start_event_loop(seconds)
            def move(dx=0,dy=0):
                point = wintypes.POINT(round(ax.bbox.x0+ax.bbox.width*.5+dx),round(fig.bbox.height-(ax.bbox.y0+ax.bbox.height*.5)+dy))
                assert user.ClientToScreen(hwnd,ctypes.byref(point))
                assert user.SetCursorPos(point.x,point.y)
                pump()
            pump(.4)
            initial = (float(ax.elev),float(ax.azim))
            move(); user.mouse_event(2,0,0,0,0); pump()
            receipts.clear()
            for i in range(1,6): move(i*12,i*5)
            user.mouse_event(4,0,0,0,0); pump()
            assert initial != (ax.elev,ax.azim) and ax.roll == 0
            assert 'release' in events and ax.button_pressed is None
            assert receipts and all(r['geometry_upload_bytes']==0 for r in receipts)
            before = np.ptp(ax.get_xlim())
            move(); user.mouse_event(0x0800,0,0,120,0); pump()
            assert np.ptp(ax.get_xlim()) < before
            # Trigger the actual example key callback, including source setters.
            receipts.clear()
            user.keybd_event(0x20,0,0,0); user.keybd_event(0x20,0,2,0); pump()
            assert any(r['geometry_upload_bytes']>0 for r in receipts)
            if name == 'surface':
                user.keybd_event(0x50,0,0,0); user.keybd_event(0x50,0,2,0); pump()
                assert np.isinf(ax._focal_length)
            fig.set_size_inches(8,6,forward=True); pump(.4)
            assert canvas.get_width_height(physical=True) == (round(8*fig.dpi),round(6*fig.dpi))
            assert canvas.get_width_height(physical=True) == canvas.manager._window.size()[:2]
            count = canvas._gx_renderer.stats()['frame_count']
            for _ in range(100): canvas.draw_idle()
            pump(); assert canvas._gx_renderer.stats()['frame_count']==count+1
            pump(.3); assert canvas._gx_renderer.stats()['frame_count']==count+1
            assert canvas._gx_renderer.stats()['readback_count']==0
            point = wintypes.POINT(0,0); assert user.ClientToScreen(hwnd,ctypes.byref(point))
            w,h = canvas.get_width_height(physical=True)
            screen = ImageGrab.grab((point.x,point.y,point.x+w,point.y+h),all_screens=True)
            screen.save(args.output/f'{name}-surface.png')
            image = canvas.buffer_rgba().copy()
            Image.fromarray(image).save(args.output/f'{name}-readback.png')
            difference = np.abs(np.asarray(screen)[...,:3].astype(float)-image[...,:3])
            assert difference.mean() < 1, float(difference.mean())
            entry = dict(initial_view=initial,final_view=[float(ax.elev),float(ax.azim)],native=canvas._gx_renderer.stats(),
                         surface_difference=dict(mean=float(difference.mean()),p99=float(np.percentile(difference,99))))
            assert user.PostMessageW(hwnd,0x0010,0,0)  # actual WM_CLOSE
            pump()
            assert canvas._gx_closed and canvas._gx_renderer.stats()['closed']
            assert events.count('close')==1 and not canvas._gx_scene3d.snapshots
            entry.update(status='PASS',events=events)
            report['scenes'][name] = entry
        assert 'matplotlib.backends.backend_agg' not in sys.modules
        report['status']='PASS'
    except BaseException as error:
        report.update(status='FAILED',error=repr(error)); raise
    finally:
        user.mouse_event(4,0,0,0,0)
        plt.close('all')
        (args.output/'results.json').write_text(json.dumps(report,indent=2),encoding='utf-8')


if __name__ == '__main__': main()
