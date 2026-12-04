"""Real-window pan/zoom comparison: native PlotQ FigureSurface versus official TkAgg.

The controller times the SAME pipe command -> worker completion endpoint.
Optional --dwm-sync adds desktop synchronization; the default has no DwmFlush.
Neither endpoint measures physical scanout or mouse latency.
PlotQ explicitly waits for GPU completion; Agg completes rasterization, Tk blit and repaint.
"""
import argparse
import csv
import ctypes
from ctypes import wintypes
import hashlib
import json
import math
import os
from pathlib import Path
import platform
import queue
import subprocess
import sys
import threading
import time

WIDTH, HEIGHT = 1200, 800
COLORS = [[36, 87, 167], [221, 111, 97], [83, 153, 136], [155, 126, 187], [196, 150, 72]]


def dpi_aware():
    ctypes.windll.user32.SetProcessDpiAwarenessContext(ctypes.c_void_p(-4))


def view(index, samples):
    t = index * 2 * math.pi / samples
    center = 50 + 9 * math.sin(t)
    span = 65 + 15 * math.cos(t)
    dy = .3 * math.sin(2 * t)
    return center - span / 2, center + span / 2, -5.5 + dy, 5.5 + dy


def agg_worker(args):
    dpi_aware()
    import tkinter as tk
    import numpy as np
    import matplotlib
    matplotlib.use('TkAgg', force=True)
    matplotlib.rcdefaults()
    from matplotlib.figure import Figure
    from matplotlib.backends.backend_tkagg import FigureCanvasTkAgg
    data = np.fromfile(args.data, dtype='<f8').reshape(5, args.points // 5, 2)
    root = tk.Tk()
    root.title('Agg interactive performance - five waveforms')
    root.geometry(f'{WIDTH}x{HEIGHT}+40+40')
    root.resizable(False, False)
    figure = Figure(figsize=(WIDTH / 100, HEIGHT / 100), dpi=100, facecolor='white')
    axes = figure.add_axes([0, 0, 1, 1], frameon=False)
    axes.set_axis_off()
    for points, color in zip(data, COLORS):
        axes.plot(points[:, 0], points[:, 1], color=np.array(color) / 255,
                  linewidth=1.08, solid_capstyle='butt', solid_joinstyle='miter')
    canvas = FigureCanvasTkAgg(figure, master=root)
    widget = canvas.get_tk_widget()
    # Explicit physical-pixel experiment; do not let monitor DPI change the target.
    widget.unbind('<Map>')
    widget.pack(fill=tk.BOTH, expand=True)
    root.update()
    figure._set_dpi(100, forward=False)
    figure.set_size_inches(WIDTH / 100, HEIGHT / 100, forward=False)
    axes.set(xlim=(10, 90), ylim=(-5.5, 5.5), autoscale_on=False)
    canvas.draw()
    root.update()
    print(json.dumps(dict(matplotlib=matplotlib.__version__, module=matplotlib.__file__,
        simplify=matplotlib.rcParams['path.simplify'],
        simplify_threshold=matplotlib.rcParams['path.simplify_threshold'],
        chunksize=matplotlib.rcParams['agg.path.chunksize'], dpi=figure.dpi,
        backend=matplotlib.get_backend())), file=sys.stderr, flush=True)
    print(f'READY,{canvas.get_width_height(physical=True)[0]},{canvas.get_width_height(physical=True)[1]}', flush=True)
    commands = queue.Queue()

    def read_commands():
        for command in sys.stdin:
            commands.put(command.strip())
        commands.put('QUIT')

    threading.Thread(target=read_commands, daemon=True).start()

    def handle():
        try:
            command = commands.get_nowait()
        except queue.Empty:
            root.after(1, handle)
            return
        if command == 'QUIT':
            root.destroy()
            return
        fields = command.split()
        try:
            if fields[0] == 'SNAPSHOT':
                np.asarray(canvas.buffer_rgba()).tofile(fields[1])
                print('SNAPSHOT', flush=True)
            else:
                started = time.perf_counter_ns()
                x0, x1, y0, y1 = map(float, fields[2:])
                axes.set_xlim(x0, x1)
                axes.set_ylim(y0, y1)
                prepared = time.perf_counter_ns() - started
                draw_started = time.perf_counter_ns()
                canvas.draw()
                root.update_idletasks()
                draw = time.perf_counter_ns() - draw_started
                total = time.perf_counter_ns() - started
                print(f'FRAME,{fields[1]},{prepared},{draw},0,{total},0,0,0', flush=True)
        except BaseException:
            import traceback
            traceback.print_exc(file=sys.stderr)
            root.destroy()
            return
        root.after(1, handle)

    root.after(1, handle)
    root.mainloop()


def sha256(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


class Worker:
    def __init__(self, command, logfile):
        self.log = open(logfile, 'w', encoding='utf-8')
        self.process = subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
            stderr=self.log, text=True, encoding='utf-8', bufsize=1,
            env={**os.environ, 'PYTHONUNBUFFERED': '1', 'PYTHONIOENCODING': 'utf-8'})
        self.lines = queue.Queue()
        threading.Thread(target=self.read, daemon=True).start()

    def read(self):
        for line in self.process.stdout:
            self.lines.put(line.strip())
        self.lines.put(None)

    def response(self):
        line = self.lines.get(timeout=90)
        if line is None:
            raise RuntimeError(f'worker exited {self.process.poll()}; inspect worker log')
        return line

    def request(self, command):
        self.process.stdin.write(command + '\n')
        self.process.stdin.flush()
        return self.response()

    def close(self):
        if self.process.poll() is None:
            self.process.stdin.write('QUIT\n')
            self.process.stdin.flush()
            try:
                self.process.wait(timeout=10)
            except subprocess.TimeoutExpired:
                self.process.terminate()
                self.process.wait(timeout=10)
        self.log.close()


def window_info(title):
    user = ctypes.windll.user32
    user.FindWindowW.argtypes = [wintypes.LPCWSTR, wintypes.LPCWSTR]
    user.FindWindowW.restype = wintypes.HWND
    user.GetClientRect.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.RECT)]
    user.GetWindowRect.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.RECT)]
    user.SetWindowPos.argtypes = [wintypes.HWND, wintypes.HWND, ctypes.c_int, ctypes.c_int, ctypes.c_int, ctypes.c_int, ctypes.c_uint]
    user.SetForegroundWindow.argtypes = [wintypes.HWND]
    hwnd = user.FindWindowW(None, title)
    if not hwnd:
        raise RuntimeError(f'window missing: {title}')
    client, outer = wintypes.RECT(), wintypes.RECT()
    user.GetClientRect(hwnd, ctypes.byref(client))
    user.GetWindowRect(hwnd, ctypes.byref(outer))
    if (client.right, client.bottom) != (WIDTH, HEIGHT):
        raise RuntimeError(f'client size mismatch: {client.right}x{client.bottom}')
    user.SetWindowPos(hwnd, wintypes.HWND(-1), 40, 40, 0, 0, 0x0001 | 0x0040)
    user.SetForegroundWindow(hwnd)
    return dict(hwnd=int(hwnd), client=[client.right, client.bottom],
                outer=[outer.left, outer.top, outer.right, outer.bottom])


def controller(args):
    dpi_aware()
    import numpy as np
    from PIL import Image
    output = args.output.resolve()
    output.mkdir(parents=True, exist_ok=False)
    (output / 'mpl-config').mkdir()
    os.environ['MPLCONFIGDIR'] = str(output / 'mpl-config')
    ctypes.windll.dwmapi.DwmFlush.restype = ctypes.c_long
    report = dict(status='RUNNING', endpoint='pipe view command -> completed worker draw' + (' -> DwmFlush' if args.dwm_sync else ''),
        dwm_sync=args.dwm_sync, gx_requested_vsync=False,
        physical_scanout='NOT_MEASURED', mouse_hardware_latency='NOT_MEASURED',
        python=sys.executable, platform=platform.platform(), physical_size=[WIDTH, HEIGHT],
        samples=args.samples, warmup=args.warmup, batches=args.batches, seed=20261203,
        gx_route='native Rust FigureFrame + FigureSurface, same engine route used by plotq',
        agg_route='official Matplotlib FigureCanvasTkAgg, full redraw, default simplification',
        native_sha256=sha256(args.gx), controller_sha256=sha256(__file__),
        native_source_sha256=sha256(Path(__file__).resolve().parents[1] / 'playground/examples/interactive_perf.rs'),
        colors=COLORS, linewidth_points=1.08, dpi=100, gx_msaa=4, runs=[], data=[])
    rows = []
    worker = None
    try:
        data_files = {}
        for count in args.counts:
            if count % 5:
                raise ValueError('point count must be divisible by five')
            rng = np.random.default_rng(20261203)
            x = np.linspace(0, 100, count // 5)
            data = np.empty((5, count // 5, 2), dtype='<f8')
            for channel in range(5):
                data[channel, :, 0] = x
                data[channel, :, 1] = (channel - 2) * 2 + .55 * np.sin(.45 * x + channel * .9) + .18 * np.cos(2.1 * x + channel) + rng.normal(0, .015, len(x))
            path = output / f'waveforms-{count}.bin'
            data.tofile(path)
            data_files[count] = path
            report['data'].append(dict(points=count, path=path.name, sha256=sha256(path)))
        for batch in range(args.batches):
            for count in args.counts:
                for backend in (['gx', 'agg'] if batch % 2 == 0 else ['agg', 'gx']):
                    print(f'START batch={batch} points={count} backend={backend}', flush=True)
                    tag = f'{backend}-{count}-b{batch}'
                    command = [str(args.gx), str(data_files[count]), str(count)] if backend == 'gx' else [
                        sys.executable, str(Path(__file__).resolve()), '--worker', '--data', str(data_files[count]), '--points', str(count)]
                    startup = time.perf_counter_ns()
                    worker = Worker(command, output / f'{tag}.log')
                    ready = worker.response()
                    if ready != f'READY,{WIDTH},{HEIGHT}':
                        raise RuntimeError(f'bad ready: {ready}')
                    window = window_info(f'{"PlotQ" if backend == "gx" else "Agg"} interactive performance - five waveforms')
                    report['runs'].append(dict(tag=tag, window=window, startup_ms=(time.perf_counter_ns()-startup)/1e6))
                    for index in range(-args.warmup, args.samples):
                        bounds = view(index, args.samples)
                        command = f'VIEW {index} ' + ' '.join(format(value, '.17g') for value in bounds)
                        started = time.perf_counter_ns()
                        response = worker.request(command).split(',')
                        returned = time.perf_counter_ns()
                        if len(response) != 9 or response[:2] != ['FRAME', str(index)]:
                            raise RuntimeError(f'bad frame response: {response}')
                        result = ctypes.windll.dwmapi.DwmFlush() if args.dwm_sync else 0
                        finished = time.perf_counter_ns()
                        if result != 0:
                            raise RuntimeError(f'DwmFlush HRESULT={result}')
                        values = list(map(int, response[2:]))
                        rows.append(dict(backend=backend, points=count, batch=batch, frame=index,
                            phase='warmup' if index < 0 else 'measured',
                            prepare_ns=values[0], draw_submit_ns=values[1], gpu_wait_ns=values[2],
                            worker_complete_ns=values[3], point_upload_bytes=values[4],
                            data_point_scans=values[5], buffer_creations=values[6],
                            roundtrip_ns=returned-started, dwm_ns=finished-returned,
                            interactive_ns=finished-started, bounds=json.dumps(bounds)))
                    if batch == 0:
                        bounds = view(0, args.samples)
                        worker.request('VIEW 9999 ' + ' '.join(map(str, bounds)))
                        raw = output / f'{backend}-{count}.rgba'
                        if worker.request(f'SNAPSHOT {raw}') != 'SNAPSHOT':
                            raise RuntimeError('snapshot failed')
                        Image.fromarray(np.fromfile(raw, dtype=np.uint8).reshape(HEIGHT, WIDTH, 4)).save(output / f'{backend}-{count}.png')
                    worker.close()
                    worker = None
                    measured = [row['interactive_ns']/1e6 for row in rows if row['backend']==backend and row['points']==count and row['batch']==batch and row['phase']=='measured']
                    print(f'DONE {tag} p50={np.percentile(measured,50):.3f}ms p95={np.percentile(measured,95):.3f}ms fps={1000/np.mean(measured):.2f}', flush=True)
        report['status'] = 'COMPLETE'
    except BaseException as error:
        report.update(status='FAILED', error=repr(error))
        raise
    finally:
        if worker is not None:
            worker.close()
        if rows:
            with open(output / 'frames.csv', 'w', newline='', encoding='utf-8') as stream:
                writer = csv.DictWriter(stream, fieldnames=list(rows[0]))
                writer.writeheader()
                writer.writerows(rows)
        report['summary'] = []
        for count in args.counts:
            for backend in ('gx','agg'):
                group = [row for row in rows if row['phase']=='measured' and row['points']==count and row['backend']==backend]
                if not group:
                    continue
                times = np.array([row['interactive_ns']/1e6 for row in group])
                complete = np.array([row['worker_complete_ns']/1e6 for row in group])
                report['summary'].append(dict(backend=backend, points=count, frames=len(group),
                    mean_ms=float(times.mean()), p50_ms=float(np.percentile(times,50)), p95_ms=float(np.percentile(times,95)),
                    p99_ms=float(np.percentile(times,99)), fps=float(1000/times.mean()),
                    over_16_67_percent=float(100*np.mean(times>1000/60)),
                    worker_p50_ms=float(np.percentile(complete,50)), worker_p95_ms=float(np.percentile(complete,95)),
                    measured_point_upload_bytes=sum(row['point_upload_bytes'] for row in group),
                    measured_data_scans=sum(row['data_point_scans'] for row in group),
                    measured_buffer_creations=sum(row['buffer_creations'] for row in group)))
        (output / 'results.json').write_text(json.dumps(report, indent=2), encoding='utf-8')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(__doc__)
    parser.add_argument('--worker', action='store_true')
    parser.add_argument('--data', type=Path)
    parser.add_argument('--points', type=int)
    parser.add_argument('--gx', type=Path)
    parser.add_argument('--output', type=Path)
    parser.add_argument('--counts', type=int, nargs='+', default=[100000,1000000])
    parser.add_argument('--batches', type=int, default=3)
    parser.add_argument('--warmup', type=int, default=12)
    parser.add_argument('--samples', type=int, default=90)
    parser.add_argument('--dwm-sync', action='store_true', help='Explicitly include desktop synchronization (off by default)')
    args = parser.parse_args()
    if args.worker:
        agg_worker(args)
    else:
        if args.gx is None or args.output is None:
            parser.error('--gx and --output are required')
        controller(args)
