"""E1/E2 standard Canvas, real Win32 input; no alternate GUI or C10 substitution."""
import argparse
import csv
import ctypes
from ctypes import wintypes
import json
import hashlib
from pathlib import Path
import sys
from time import perf_counter_ns

def main():
    p=argparse.ArgumentParser(__doc__)
    p.add_argument('--artifact',type=Path,required=True)
    p.add_argument('--output',type=Path,required=True)
    p.add_argument('--frames',type=int,default=240)
    p.add_argument('--batches',type=int,default=3)
    p.add_argument('--counts',type=int,nargs='+',default=[0,1000,10000,100000])
    p.add_argument('--styles',nargs='+',choices=('uniform','vector'),default=['uniform','vector'])
    args=p.parse_args(); args.output.mkdir(parents=True,exist_ok=False)
    sys.path.insert(0,str(args.artifact.resolve()))
    import matplotlib
    matplotlib.use('module://matplotlib_gx.frontend.backend')
    import numpy as np
    from matplotlib import pyplot as plt
    from scene import create_scene,trajectory
    user=ctypes.windll.user32
    user.FindWindowW.argtypes=[wintypes.LPCWSTR,wintypes.LPCWSTR]; user.FindWindowW.restype=wintypes.HWND
    user.ClientToScreen.argtypes=[wintypes.HWND,ctypes.POINTER(wintypes.POINT)]
    user.GetClientRect.argtypes=[wintypes.HWND,ctypes.POINTER(wintypes.RECT)]
    user.GetWindowRect.argtypes=[wintypes.HWND,ctypes.POINTER(wintypes.RECT)]
    user.SetWindowPos.argtypes=[wintypes.HWND,wintypes.HWND,ctypes.c_int,ctypes.c_int,ctypes.c_int,ctypes.c_int,ctypes.c_uint]
    user.SetForegroundWindow.argtypes=[wintypes.HWND]
    report=dict(endpoint='Python handler entry to draw callback after submit',present='NOT_MEASURED',scanout='NOT_MEASURED',rows=[],checks=[],c10='NOT_ON_STANDARD_2D_PATH')
    scene=None
    try:
        for batch in range(args.batches):
            for style in args.styles:
                for n in args.counts:
                    scene=create_scene(n,style); canvas=scene.figure.canvas
                    active=False; seq=-1; handler=None; phase='warmup'; last_submit=None; pick_count=0
                    def press(event):
                        nonlocal active,pick_count
                        if event.button!=1 or event.inaxes is not scene.axes: return
                        start=perf_counter_ns()
                        pixel=scene.axes.transData.transform(scene.control.get_offsets()[0]); pick_count+=1
                        active=bool(np.linalg.norm(pixel-[event.x,event.y])<=12)
                        report['rows'].append(dict(batch=batch,style=style,N=n,phase='pick',input_seq=seq,pick_ns=perf_counter_ns()-start,projected_points=1,selected_id='control' if active else None))
                    def move(event):
                        nonlocal handler
                        if not active: return
                        handler=perf_counter_ns()
                        point=scene.axes.transData.inverted().transform([event.x,event.y])
                        scene.control.set_offsets([point]); canvas.draw_idle()
                    def release(event):
                        nonlocal active
                        if active: move(event); active=False
                    def drawn(event):
                        nonlocal last_submit,handler
                        now=perf_counter_ns()
                        if handler is not None:
                            report['rows'].append(dict(batch=batch,style=style,N=n,phase=phase,input_seq=seq,handler_start_ns=handler,submit_ns=now,handler_to_submit_ns=now-handler,adjacent_submit_ns=None if last_submit is None else now-last_submit,receipt=dict(canvas._gx_receipt)))
                            handler=None
                        last_submit=now
                    for name,callback in (('button_press_event',press),('motion_notify_event',move),('button_release_event',release),('draw_event',drawn)):
                        canvas.mpl_connect(name,callback)
                    title=f'GX E1 E2 {batch} {style} {n}'
                    canvas.manager.set_window_title(title); scene.figure.show()
                    hwnd=user.FindWindowW(None,title); assert hwnd
                    outer=wintypes.RECT(); client=wintypes.RECT()
                    assert user.GetWindowRect(hwnd,ctypes.byref(outer)) and user.GetClientRect(hwnd,ctypes.byref(client))
                    user.SetWindowPos(hwnd,wintypes.HWND(-1),0,0,960+outer.right-outer.left-client.right,720+outer.bottom-outer.top-client.bottom,0x0040)
                    user.SetForegroundWindow(hwnd); canvas.start_event_loop(.2)
                    assert canvas.get_width_height(physical=True)==(960,720)
                    # Keep physical target and font DPI identical to offscreen;
                    # monitor device-pixel ratio remains separately observable.
                    scene.figure._set_dpi(100,forward=False)
                    scene.figure.set_size_inches(9.6,7.2,forward=False)
                    canvas.draw()
                    assert canvas.get_width_height(physical=True)==(960,720)
                    def inject(point):
                        pixel=scene.axes.transData.transform(point)
                        pos=wintypes.POINT(round(pixel[0]),round(720-pixel[1]))
                        actual=(pos.x,720-pos.y)
                        assert user.ClientToScreen(hwnd,ctypes.byref(pos))
                        assert user.SetCursorPos(pos.x,pos.y)
                        canvas.start_event_loop(.02)
                        return scene.axes.transData.inverted().transform(actual)
                    inject(scene.control.get_offsets()[0]); user.mouse_event(2,0,0,0,0); canvas.start_event_loop(.05)
                    assert active
                    points=trajectory()
                    for seq in range(20+args.frames):
                        phase='warmup' if seq<20 else 'move'
                        expected=inject(points[seq%len(points)])
                    phase='release'; user.mouse_event(4,0,0,0,0); canvas.start_event_loop(.1)
                    assert not active
                    np.testing.assert_allclose(scene.control.get_offsets()[0],expected,atol=1e-12)
                    assert pick_count==1
                    before=canvas._gx_renderer.stats()['frame_count']; canvas.start_event_loop(.25)
                    assert canvas._gx_renderer.stats()['frame_count']==before
                    scene.axes.set_xlim(-.05,1.05); canvas.draw_idle(); canvas.start_event_loop(.1)
                    inject(scene.control.get_offsets()[0]); user.mouse_event(2,0,0,0,0); canvas.start_event_loop(.05)
                    assert active and pick_count==2
                    user.mouse_event(4,0,0,0,0); canvas.start_event_loop(.1)
                    assert canvas._gx_renderer.stats()['readback_count']==0
                    report['checks'].append(dict(batch=batch,style=style,N=n,release=True,post_view_pick=True,capture_moves_no_repick=True,idle_zero=True,renderer=canvas._gx_renderer.stats()))
                    plt.close(scene.figure)
        report['status']='PASS'
    except BaseException as exc:
        report.update(status='FAILED',error=repr(exc)); raise
    finally:
        user.mouse_event(4,0,0,0,0); plt.close('all')
        (args.output/'results.json').write_text(json.dumps(report,indent=2),encoding='utf-8')
        keys=sorted({k for row in report['rows'] for k in row})
        with (args.output/'frames.csv').open('w',newline='',encoding='utf-8') as stream:
            writer=csv.DictWriter(stream,fieldnames=keys); writer.writeheader()
            for row in report['rows']: writer.writerow({k:json.dumps(v) if isinstance(v,dict) else v for k,v in row.items()})
        from matplotlib_gx import _native
        (args.output/'manifest.json').write_text(json.dumps(dict(command=sys.argv,status=report.get('status'),endpoint=report['endpoint'],native_sha256=hashlib.sha256(Path(_native.__file__).read_bytes()).hexdigest(),dpi=100,physical_size=[960,720],present='NOT_MEASURED',scanout='NOT_MEASURED'),indent=2),encoding='utf-8')

if __name__=='__main__': main()
