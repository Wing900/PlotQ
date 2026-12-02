"""Pair unchanged M5 frame workloads in fresh processes; retain every sample."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import sys


def main():
    parser = argparse.ArgumentParser(__doc__)
    parser.add_argument('--old', type=Path, required=True)
    parser.add_argument('--new', type=Path, required=True)
    parser.add_argument('--output', type=Path, required=True)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=False)
    import numpy as np
    root = Path(__file__).resolve().parents[1]
    report = dict(protocol='M5 unchanged workload; one round per fresh process',
                  reason='Pure M5 also slows in round three within one process; retain prior evidence',
                  order=[], samples={'old': [], 'new': []}, summary={})
    try:
        for trial, order in enumerate((('old', 'new'), ('new', 'old'), ('old', 'new'))):
            for variant in order:
                env = os.environ.copy()
                env.update(PYTHONPATH=str(getattr(args, variant).resolve()), PYTHONNOUSERSITE='1')
                output = args.output / f'{trial}-{variant}.json'
                report['order'].append(dict(trial=trial, variant=variant))
                with output.with_suffix('.log').open('w', encoding='utf-8') as log:
                    subprocess.run([sys.executable, str(root/'tools/math_log_benchmark.py'),
                                    '--backend', 'gx', '--rounds', '1', '--output', str(output.resolve())],
                                   cwd=root, env=env, stdout=log, stderr=subprocess.STDOUT, check=True)
                result = json.loads(output.read_text(encoding='utf-8'))
                report['samples'][variant].append(result)
                print(f'{trial} {variant}: {result["summary"]}', flush=True)
        for phase in ('cold', 'stable', 'view', 'data'):
            summary = {}
            for variant in ('old', 'new'):
                rows = [r for sample in report['samples'][variant] for r in sample['rows'] if r['phase'] == phase]
                values = [r['total_ns']/1e6 for r in rows]
                summary[variant] = dict(count=len(rows), **{f'p{p}_ms': float(np.percentile(values, p)) for p in (50, 95, 99)})
            summary['p95_change_percent'] = 100*(summary['new']['p95_ms']/summary['old']['p95_ms']-1)
            report['summary'][phase] = summary
        report['status'] = 'MEASURED_REQUIRES_REVIEW'
    except BaseException as error:
        report.update(status='FAILED', error=repr(error))
        raise
    finally:
        (args.output/'paired.json').write_text(json.dumps(report, indent=2), encoding='utf-8')


if __name__ == '__main__':
    main()
