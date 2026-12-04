"""Measure the two real export scenes, then compare normal and timed decoded output."""
import json
import statistics
from plotq_profile_common import ROOT, create_output, decoded_hashes, export


def main():
    out = create_output('plotq-video-performance')
    (ROOT / 'output/plotq-video-performance-latest.txt').write_text(str(out), encoding='utf-8')
    export(out, 'warmup-dot', 'dot', 'timed')
    export(out, 'warmup-waves', 'waves', 'timed')
    results = []
    for iteration in range(3):
        for scene in ['dot', 'waves']:
            order = ['timed', 'plain'] if iteration % 2 == 0 else ['plain', 'timed']
            for mode in order:
                results.append(export(out, f'{scene}-{iteration+1}-{mode}', scene, mode))
    for scene in ['dot', 'waves']:
        hashes = [decoded_hashes(out / f'{scene}-1-{mode}' / 'video.mp4') for mode in ['timed', 'plain']]
        assert hashes[0] == hashes[1], f'{scene}: timing changed decoded output'
        if scene == 'waves':
            previous = ROOT / 'tmp/wave-lab/waves-preview.mp4'
            if previous.exists():
                assert decoded_hashes(previous) == hashes[0]
    (out / 'results.json').write_text(json.dumps({'runs': results, 'decoded_control': 'normal/timed outputs identical'}, indent=2), encoding='utf-8')
    for scene in ['dot', 'waves']:
        seconds = [r['process_seconds'] for r in results if r['scene'] == scene and not r['timed']]
        median = statistics.median(seconds)
        print(f'{scene} median: {median:.3f}s; {600/median:.1f} fps', flush=True)
    print(out, flush=True)


if __name__ == '__main__':
    main()
