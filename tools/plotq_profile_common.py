"""Shared runner for the explicitly authorized, local video profiling scenes."""
import csv
import ctypes
from ctypes import wintypes
import hashlib
import json
from pathlib import Path
import platform
import statistics
import subprocess
import time

from build_plotq_video import ROOT, build_video


def create_output(prefix):
    out = ROOT / 'output' / time.strftime(prefix + '-%Y%m%d-%H%M%S')
    out.mkdir(parents=True)
    exe, = build_video(["--offline", "--manifest-path", "tmp/wave-lab/Cargo.toml",
                        "--features", "diagnostics,plotq/bundled-font"], out / "build.json")
    environment = {'platform': platform.platform(), 'exe_sha256': hashlib.sha256(Path(exe).read_bytes()).hexdigest(), 'sources': {}}
    paths = ['tmp/wave-lab/src/main.rs', 'tmp/wave-lab/src/bench.rs',
             'src-core/plotq/src/video.rs', 'src-core/plotq/src/video/pipeline.rs', 'src-core/plotq/src/canvas.rs',
             'src-core/plotq/src/scene.rs', 'src-core/plotq-core/src/render/backends/readback/mod.rs']
    for relative in paths:
        data = (ROOT / relative).read_bytes()
        environment['sources'][relative] = hashlib.sha256(data).hexdigest()
        snapshot = out / 'source' / relative
        snapshot.parent.mkdir(parents=True, exist_ok=True)
        snapshot.write_bytes(data)
    (out / 'environment.json').write_text(json.dumps(environment, indent=2), encoding='utf-8')
    return out


def ensure_idle_builds():
    processes = subprocess.check_output(['tasklist', '/FO', 'CSV', '/NH'], text=True, errors='replace')
    names = {row[0].lower() for row in csv.reader(processes.splitlines()) if row}
    blocked = names & {'cargo.exe', 'rustc.exe', 'maturin.exe', 'gx-waves.exe'}
    if blocked:
        raise RuntimeError(f'Build/demo processes are still running: {sorted(blocked)}')


def process_cpu_seconds(child):
    values = [wintypes.FILETIME() for _ in range(4)]
    read = ctypes.WinDLL('kernel32', use_last_error=True).GetProcessTimes
    read.argtypes = [wintypes.HANDLE] + [ctypes.POINTER(wintypes.FILETIME)] * 4
    read.restype = wintypes.BOOL
    if not read(int(child._handle), *(ctypes.byref(value) for value in values)):
        raise ctypes.WinError(ctypes.get_last_error())
    return sum((v.dwHighDateTime << 32) | v.dwLowDateTime for v in values[2:]) / 1e7


def export(out, name, scene, mode):
    ensure_idle_builds()
    directory = out / name
    directory.mkdir()
    with (directory / 'stdout.log').open('wb') as stdout, (directory / 'stderr.log').open('wb') as stderr:
        started = time.perf_counter()
        exe, = json.loads((out / 'build.json').read_text(encoding='utf-8'))['executables']
        with subprocess.Popen([exe, '--benchmark', str(directory), scene, mode],
                              stdout=stdout, stderr=stderr, creationflags=subprocess.CREATE_NO_WINDOW) as child:
            try:
                child.wait(timeout=180)
            except subprocess.TimeoutExpired:
                child.kill()
                child.wait()
                raise
            wall = time.perf_counter() - started
            cpu = process_cpu_seconds(child)
            if child.returncode:
                raise RuntimeError(f'{name} failed: {(directory / "stderr.log").read_text(errors="replace")}')
    data = json.loads((directory / 'run.json').read_text())
    with (directory / 'frames.csv').open() as source:
        frames = list(csv.DictReader(source))
    assert len(frames) == data['frames'] == 600
    assert [int(row['frame']) for row in frames] == list(range(600))
    data.update(process_seconds=wall, process_cpu_seconds=cpu, name=name,
                video_bytes=(directory / 'video.mp4').stat().st_size, phases={})
    for key in frames[0]:
        if not key.endswith('_ns'):
            continue
        values = [int(row[key]) for row in frames]
        steady = sorted(values[60:])
        data['phases'][key] = {'sum_ms': sum(values) / 1e6,
                              'steady_p50_ms': statistics.median(steady) / 1e6,
                              'steady_p95_ms': steady[int((len(steady)-1) * .95)] / 1e6}
    if mode.startswith('gpu'):
        assert all(row['gpu_valid'] == '1' for row in frames), 'missing GPU timestamp data'
    (directory / 'summary.json').write_text(json.dumps(data, indent=2), encoding='utf-8')
    print(f'{name}: {wall:.3f}s, {600/wall:.1f} fps, CPU {cpu:.3f}s', flush=True)
    return data


def decoded_hashes(video):
    data = json.loads(subprocess.check_output(['ffprobe', '-v', 'error', '-count_frames',
                                               '-show_streams', '-show_format', '-of', 'json', str(video)]))
    assert data['streams'][0]['nb_read_frames'] == '600'
    assert abs(float(data['format']['duration']) - 10) < 1e-6
    return subprocess.check_output(['ffmpeg', '-v', 'error', '-xerror', '-i', str(video), '-f', 'framemd5', '-'])
