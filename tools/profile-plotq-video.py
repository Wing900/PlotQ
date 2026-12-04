"""Run the two actual export scenes sequentially after builds have finished."""
import csv
import hashlib
import json
from pathlib import Path
import platform
import statistics
import subprocess
import sys
import time

ROOT = Path(__file__).resolve().parents[1]
EXE = ROOT / 'output/build/cargo/release/gx-wave-lab.exe'
OUT = ROOT / 'output' / time.strftime('plotq-video-performance-%Y%m%d-%H%M%S')
OUT.mkdir(parents=True)
(ROOT / 'output/plotq-video-performance-latest.txt').write_text(str(OUT), encoding='utf-8')


def ensure_idle_builds():
    processes = subprocess.check_output(['tasklist', '/FO', 'CSV', '/NH'], text=True, errors='replace')
    names = {row[0].lower() for row in csv.reader(processes.splitlines()) if row}
    blocked = names & {'cargo.exe', 'rustc.exe', 'maturin.exe', 'gx-waves.exe'}
    if blocked:
        raise RuntimeError(f'Build or demo processes are still running: {sorted(blocked)}')


def percentile(values, ratio):
    values = sorted(values)
    return values[min(len(values)-1, int((len(values)-1) * ratio))]


def run(name, scene, timed):
    ensure_idle_builds()
    directory = OUT / name
    directory.mkdir()
    with (directory / 'stdout.log').open('wb') as stdout, (directory / 'stderr.log').open('wb') as stderr:
        started = time.perf_counter()
        subprocess.run([str(EXE), '--benchmark', str(directory), scene, 'timed' if timed else 'plain'],
                       check=True, stdout=stdout, stderr=stderr, timeout=180,
                       creationflags=subprocess.CREATE_NO_WINDOW)
        wall = time.perf_counter() - started
    data = json.loads((directory / 'run.json').read_text())
    frames = list(csv.DictReader((directory / 'frames.csv').open()))
    assert len(frames) == data['frames'] == 600
    assert [int(row['frame']) for row in frames] == list(range(600))
    data['process_seconds'] = wall
    data['name'] = name
    data['video_bytes'] = (directory / 'video.mp4').stat().st_size
    data['phases'] = {}
    for key in frames[0]:
        if key == 'frame':
            continue
        values = [int(row[key]) for row in frames]
        steady = values[60:]
        data['phases'][key] = {'sum_ms': sum(values)/1e6,
                              'steady_p50_ms': statistics.median(steady)/1e6,
                              'steady_p95_ms': percentile(steady, .95)/1e6}
    (directory / 'summary.json').write_text(json.dumps(data, indent=2), encoding='utf-8')
    print(f'{name}: {data["total_ns"]/1e9:.3f}s, {600e9/data["total_ns"]:.1f} fps', flush=True)
    return data


environment = {'platform': platform.platform(), 'python': sys.version,
               'exe_sha256': hashlib.sha256(EXE.read_bytes()).hexdigest(), 'source_hashes': {}}
for relative in ['tmp/wave-lab/src/main.rs', 'tmp/wave-lab/src/bench.rs',
                 'src-core/plotq/src/video.rs', 'src-core/plotq/src/canvas.rs']:
    environment['source_hashes'][relative] = hashlib.sha256((ROOT / relative).read_bytes()).hexdigest()
(OUT / 'environment.json').write_text(json.dumps(environment, indent=2), encoding='utf-8')
run('warmup-dot', 'dot', True)
run('warmup-waves', 'waves', True)
results = []
for iteration in range(3):
    for scene in ['dot', 'waves']:
        order = [True, False] if iteration % 2 == 0 else [False, True]
        for timed in order:
            results.append(run(f'{scene}-{iteration+1}-{"timed" if timed else "plain"}', scene, timed))

# Decode only after all timing runs, so verification does not compete with export.
for scene in ['dot', 'waves']:
    hashes = []
    for mode in ['timed', 'plain']:
        path = OUT / f'{scene}-1-{mode}' / 'video.mp4'
        probe = subprocess.check_output(['ffprobe', '-v', 'error', '-count_frames', '-show_streams',
                                         '-show_format', '-of', 'json', str(path)])
        probe = json.loads(probe)
        assert probe['streams'][0]['nb_read_frames'] == '600'
        assert abs(float(probe['format']['duration']) - 10) < 1e-6
        hashes.append(subprocess.check_output(['ffmpeg', '-v', 'error', '-xerror', '-i', str(path),
                                               '-f', 'framemd5', '-']))
    assert hashes[0] == hashes[1], f'{scene}: timing changed decoded output'
    (OUT / f'{scene}-timing-output-identical.txt').write_text('All 600 decoded frame hashes match.\n')
    if scene == 'waves':
        original = ROOT / 'tmp/wave-lab/waves-preview.mp4'
        if original.exists():
            previous = subprocess.check_output(['ffmpeg', '-v', 'error', '-xerror', '-i', str(original),
                                                 '-f', 'framemd5', '-'])
            assert previous == hashes[0], 'Output differs from the original pre-rename wave video'
            (OUT / 'pre-rename-output-identical.txt').write_text('All 600 original/new decoded frame hashes match.\n')

aggregate = {'runs': results, 'decoded_control': 'timed/plain outputs identical for both scenes'}
(OUT / 'results.json').write_text(json.dumps(aggregate, indent=2), encoding='utf-8')
for scene in ['dot', 'waves']:
    subset = [r for r in results if r['scene'] == scene and r['timed']]
    median = statistics.median(r['total_ns']/1e9 for r in subset)
    print(f'{scene} median: {median:.3f}s; {600/median:.1f} fps', flush=True)
print(OUT, flush=True)
