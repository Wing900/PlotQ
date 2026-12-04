"""Explicitly requested CPU/thread, canvas-size and GPU timestamp diagnostics.

Window completion and stamped offscreen draws are separate sample groups.
Uses Windows cumulative process/thread CPU times, without installing a monitor.
"""
import argparse
import ctypes
from ctypes import wintypes
import json
import os
from pathlib import Path
import statistics
import time

from interactive_agg_compare import Worker, dpi_aware, sha256, view


class ThreadEntry(ctypes.Structure):
    _fields_ = [('size', wintypes.DWORD), ('usage', wintypes.DWORD),
                ('tid', wintypes.DWORD), ('pid', wintypes.DWORD),
                ('base', wintypes.LONG), ('delta', wintypes.LONG), ('flags', wintypes.DWORD)]


def cpu_times(pid):
    kernel = ctypes.WinDLL('kernel32', use_last_error=True)
    kernel.CreateToolhelp32Snapshot.restype = wintypes.HANDLE
    kernel.OpenProcess.restype = wintypes.HANDLE
    kernel.OpenThread.restype = wintypes.HANDLE
    kernel.CloseHandle.argtypes = [wintypes.HANDLE]
    kernel.GetProcessTimes.argtypes = [wintypes.HANDLE] + [ctypes.POINTER(wintypes.FILETIME)] * 4
    kernel.GetThreadTimes.argtypes = kernel.GetProcessTimes.argtypes
    kernel.Thread32First.argtypes = [wintypes.HANDLE, ctypes.POINTER(ThreadEntry)]
    kernel.Thread32Next.argtypes = kernel.Thread32First.argtypes

    def read(handle, function):
        if not handle:
            raise ctypes.WinError(ctypes.get_last_error())
        fields = [wintypes.FILETIME() for _ in range(4)]
        try:
            if not function(handle, *[ctypes.byref(f) for f in fields]):
                raise ctypes.WinError(ctypes.get_last_error())
            return sum((f.dwHighDateTime << 32) + f.dwLowDateTime for f in fields[2:]) / 1e7
        finally:
            kernel.CloseHandle(handle)

    process = read(kernel.OpenProcess(0x1000, False, pid), kernel.GetProcessTimes)
    threads = {}
    snapshot = kernel.CreateToolhelp32Snapshot(4, 0)
    if snapshot == wintypes.HANDLE(-1).value:
        raise ctypes.WinError(ctypes.get_last_error())
    entry = ThreadEntry()
    entry.size = ctypes.sizeof(entry)
    try:
        valid = kernel.Thread32First(snapshot, ctypes.byref(entry))
        while valid:
            if entry.pid == pid:
                threads[entry.tid] = read(kernel.OpenThread(0x0800, False, entry.tid), kernel.GetThreadTimes)
            valid = kernel.Thread32Next(snapshot, ctypes.byref(entry))
    finally:
        kernel.CloseHandle(snapshot)
    return process, threads


def main(args):
    dpi_aware()
    args.output.mkdir(parents=True, exist_ok=False)
    report = dict(status='RUNNING', points=args.points, msaa=args.msaa, samples=args.samples,
                  native_sha256=sha256(args.gx), data_sha256=sha256(args.data), runs=[])
    worker = None
    try:
        sizes = [(1200, 800), (400, 300), (1920, 1080)] if args.width is None else [(args.width, args.height)]
        for batch in range(args.batches):
            for width, height in sizes if batch == 0 else reversed(sizes):
                tag = f'{width}x{height}-b{batch}'
                os.environ.update(GX_BENCH_WIDTH=str(width), GX_BENCH_HEIGHT=str(height), GX_BENCH_MSAA=str(args.msaa))
                worker = Worker([str(args.gx), str(args.data), str(args.points)], args.output / f'{tag}.log')
                if worker.response() != f'READY,{width},{height}':
                    raise RuntimeError('unexpected canvas size')
                for index in range(-12, 0):
                    worker.request(f'VIEW {index} ' + ' '.join(map(str, view(index, args.samples))))
                cpu0, threads0 = cpu_times(worker.process.pid)
                started = time.perf_counter()
                frames = []
                for index in range(args.samples):
                    frame_started = time.perf_counter_ns()
                    reply = worker.request(f'VIEW {index} ' + ' '.join(map(str, view(index, args.samples)))).split(',')
                    frames.append(dict(roundtrip_ns=time.perf_counter_ns()-frame_started,
                                       native_ns=list(map(int, reply[2:]))))
                elapsed = time.perf_counter() - started
                cpu1, threads1 = cpu_times(worker.process.pid)
                thread_deltas = {str(tid): value-threads0[tid] for tid, value in threads1.items() if tid in threads0}
                profiles = []
                for index in range(24):
                    reply = worker.request(f'PROFILE {index} ' + ' '.join(map(str, view(index, 24)))).split(',')
                    if reply[0] != 'PROFILE' or len(reply) != 6:
                        raise RuntimeError(f'bad diagnostic: {reply}')
                    profiles.append(list(map(int, reply[2:])))
                run = dict(tag=tag, size=[width,height], wall_seconds=elapsed,
                           cpu_seconds=cpu1-cpu0, cpu_one_core_percent=100*(cpu1-cpu0)/elapsed,
                           busiest_thread_one_core_percent=100*max(thread_deltas.values())/elapsed,
                           thread_cpu_seconds=thread_deltas, frames=frames,
                           offscreen_profile_columns=['cpu_submit_ns','completion_wait_ns','gpu_frame_ns','query_read_ns'],
                           offscreen_profiles=profiles,
                           fps=args.samples/elapsed,
                           offscreen_gpu_mean_ms=statistics.mean(p[2] for p in profiles[4:])/1e6)
                report['runs'].append(run)
                print(f'{tag}: {run["fps"]:.2f} FPS; CPU total={run["cpu_one_core_percent"]:.1f}% of one core; busiest={run["busiest_thread_one_core_percent"]:.1f}%; offscreen GPU={run["offscreen_gpu_mean_ms"]:.3f}ms', flush=True)
                worker.close()
                worker = None
        report['status'] = 'COMPLETE'
    finally:
        if worker:
            worker.close()
        (args.output / 'diagnostics.json').write_text(json.dumps(report, indent=2), encoding='utf-8')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(__doc__)
    parser.add_argument('--gx', type=Path, required=True)
    parser.add_argument('--data', type=Path, required=True)
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--samples', type=int, default=120)
    parser.add_argument('--points', type=int, default=1000000)
    parser.add_argument('--msaa', type=int, choices=[1,4], default=4)
    parser.add_argument('--batches', type=int, default=2)
    parser.add_argument('--width', type=int)
    parser.add_argument('--height', type=int, default=800)
    main(parser.parse_args())
