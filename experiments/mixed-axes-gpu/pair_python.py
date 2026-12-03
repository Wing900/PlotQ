"""Alternating process-level A/B of the frozen and current wheel artifacts."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import sys
from PIL import Image

ROOT = Path(__file__).resolve().parents[2]


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--baseline', type=Path, required=True)
    parser.add_argument('--candidate', type=Path, required=True)
    parser.add_argument('--output', type=Path, default=ROOT/'output/mixed-axes-paired')
    args = parser.parse_args()
    directories = dict(A=args.baseline.resolve(), B=args.candidate.resolve())
    args.output.mkdir(parents=True, exist_ok=True)
    runs = []
    for round_ in range(3):
        for variant in ('AB' if round_ % 2 == 0 else 'BA'):
            output = args.output/f'{variant}{round_}'
            output.mkdir(exist_ok=True)
            environment = os.environ.copy()
            environment['PYTHONPATH'] = str(directories[variant])
            command = [sys.executable, str(ROOT/'experiments/mixed-axes-gpu/python_profile.py'),
                       '--frames', '10', '--rounds', '1', '--output', str(output)]
            with (output/'stdout.jsonl').open('w') as stdout, (output/'stderr.log').open('w') as stderr:
                result = subprocess.run(command, cwd=ROOT, env=environment, stdout=stdout, stderr=stderr, timeout=180)
            if result.returncode:
                raise RuntimeError(f'{variant}{round_}: performance process exit {result.returncode}')
            rows = json.loads((output/'profile.json').read_text())
            if len(rows) != 5:
                raise RuntimeError('incomplete case matrix')
            run = dict(variant=variant, round=round_, exit_code=result.returncode,
                       command=command, pythonpath=str(directories[variant]), rows=rows)
            runs.append(run)
            print(json.dumps(dict(variant=variant, round=round_, exit_code=0)), flush=True)
    # Compare complete pixels, after the same public setters and order changes.
    for round_ in range(3):
        for case in ('2d4', '3d2', '2d3d', '3d2d3d', '3d4'):
            a = Image.open(args.output/f'A{round_}/{case}.png')
            b = Image.open(args.output/f'B{round_}/{case}.png')
            if a.size != b.size or a.tobytes() != b.tobytes():
                raise RuntimeError(f'{case}: A/B pixel mismatch in round {round_}')
    (args.output/'paired.json').write_text(json.dumps(dict(runs=runs, pixels='identical'), indent=2))
    print('All six processes completed; all five images match in every round', flush=True)


if __name__ == '__main__':
    main()
