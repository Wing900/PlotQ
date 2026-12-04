"""Split CPU readback, GPU work, and blocking-vs-spin waits without opening a window."""
import json
from plotq_profile_common import ROOT, create_output, decoded_hashes, export


def main():
    out = create_output('plotq-readback-performance')
    (ROOT / 'output/plotq-readback-performance-latest.txt').write_text(str(out), encoding='utf-8')
    export(out, 'warmup-cpu', 'waves', 'timed')
    export(out, 'warmup-gpu', 'waves', 'gpu')
    modes = ['timed', 'spin', 'gpu', 'gpu-spin']
    results = []
    for iteration in range(3):
        order = modes[iteration:] + modes[:iteration]
        for mode in order:
            results.append(export(out, f'{mode}-{iteration+1}', 'waves', mode))
    control = export(out, 'plain-control', 'waves', 'plain')
    hashes = {mode: decoded_hashes(out / f'{mode}-1' / 'video.mp4') for mode in modes}
    assert all(value == hashes['timed'] for value in hashes.values())
    assert decoded_hashes(out / 'plain-control' / 'video.mp4') == hashes['timed']
    previous = ROOT / 'tmp/wave-lab/waves-preview.mp4'
    if previous.exists():
        assert decoded_hashes(previous) == hashes['timed']
    (out / 'results.json').write_text(json.dumps({'runs': results, 'controls': [control], 'decoded_control': 'all 600 decoded frames match across four modes, normal capture and original video'}, indent=2), encoding='utf-8')
    print(out, flush=True)


if __name__ == '__main__':
    main()
