"""Archive the isolated paired font-height run and its exact package identity."""
import argparse
import hashlib
import json
from pathlib import Path
import shutil

import numpy as np


def identity(root):
    return {str(path.relative_to(root)).replace('\\', '/'):
            hashlib.sha256(path.read_bytes()).hexdigest()
            for path in sorted(root.rglob('*'))
            if path.is_file() and path.suffix in ('.py', '.pyd', '.dll')}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--run', type=Path, required=True)
    parser.add_argument('--archive', type=Path, required=True)
    args = parser.parse_args()
    paired_path = args.run/'isolated-paired/paired.json'
    paired = json.loads(paired_path.read_text(encoding='utf-8'))
    assert paired['pixels'] == 'identical' and len(paired['runs']) == 6
    packages = {key: identity(args.run/key) for key in ('A', 'B')}
    assert packages['A'].keys() == packages['B'].keys()
    changed = [name for name in packages['A'] if packages['A'][name] != packages['B'][name]]
    assert changed == ['matplotlib_gx/frontend/metrics.py'], changed
    summary = []
    for run in paired['runs']:
        assert run['exit_code'] == 0
        for row in run['rows']:
            samples = np.asarray(row['samples_ns']) / 1e6
            summary.append(dict(variant=run['variant'], round=run['round'], case=row['case'],
                                samples=len(samples), p50_ms=float(np.quantile(samples, .5)),
                                p95_ms=float(np.quantile(samples, .95)), max_ms=float(max(samples)),
                                over_5_ms=int(sum(samples > 5))))
    args.archive.mkdir(parents=True, exist_ok=True)
    artifacts = {
        'font-height-paired-raw.json': paired_path,
        'font-height-paired.log': args.run/'isolated-paired.log',
        'font-height-pixel-guards.log': args.run/'font-height-guards.log',
    }
    guard = json.loads(artifacts['font-height-pixel-guards.log'].read_text(encoding='utf-8'))
    assert guard == dict(font_height_pixels='identical', checks=108)
    for name, source in artifacts.items():
        shutil.copyfile(source, args.archive/name)
    (args.archive/'font-height-summary.json').write_text(
        json.dumps(summary, indent=2), encoding='utf-8')
    manifest = dict(packages=packages, changed=changed, pixel_checks=guard,
                    timing_gate='incomplete; report all observed >5 ms frames',
                    excluded='Initial paired run overlapped a diagnostic workload; excluded from timing evidence.',
                    artifacts={name: hashlib.sha256((args.archive/name).read_bytes()).hexdigest()
                               for name in artifacts})
    (args.archive/'font-height-manifest.json').write_text(
        json.dumps(manifest, indent=2), encoding='utf-8')
    print(json.dumps(summary, indent=2))


if __name__ == '__main__':
    main()
