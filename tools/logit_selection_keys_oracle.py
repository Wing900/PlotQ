"""Independent Python tuple ordering oracle for native Logit selection keys."""
import argparse
import hashlib
import json
from pathlib import Path
import random
import subprocess
import sys


def encode(value):
    if value != value:
        return 'nan'
    if value == float('inf'):
        return 'inf'
    if value == -float('inf'):
        return '-inf'
    return value


def capture(path):
    import numpy as np
    rng = random.Random(11519)
    rows = []
    for count in [1, 2, 3, 8, 16, 32, 63, 64, 65, 127, 128, 129, 256, 1000, 2049]:
        for pattern in range(50):
            pool = [-float('inf'), -1., -0., 0., .1, 1., float('inf')]
            if pattern < 5:
                pool = [-1., -0., 0., .1, 1.]
            if pattern % 2:
                pool += [float('nan')]
            differences = [rng.choice(pool) for _ in range(count - 1)]
            if pattern >= 40:
                differences = [float(i % (1 + pattern - 40)) for i in range(count - 1)]
                if pattern % 2:
                    differences.reverse()
                if differences:
                    differences[(pattern * 13) % len(differences)] = float('nan')
            diff = np.asarray(differences)
            with np.errstate(all='ignore'):
                minimum = np.minimum(np.r_[np.inf, diff], np.r_[diff, np.inf])
                total = np.r_[0., diff] + np.r_[diff, 0.]
            order = sorted(range(count), key=lambda i: (minimum[i], total[i]))
            rows.append(dict(diff=list(map(encode, differences)), order=order))
    path.write_text(json.dumps(dict(python=sys.version, numpy=np.__version__, cases=rows), indent=2)+'\n', encoding='utf-8', newline='\n')
    print('captured', len(rows))


def check(path, scratch, report):
    rows = json.loads(path.read_text(encoding='utf-8'))['cases']
    root = Path(__file__).resolve().parents[1]
    source = root/'src-core/gx-engine/src/solve/axis/logit_selection.rs'
    scratch.mkdir(parents=True, exist_ok=True)
    code = ['#[path = '+json.dumps(source.as_posix())+'] mod selection;', '#[test] fn frozen_keys() {']
    def literal(value):
        return {'nan': 'f64::NAN', 'inf': 'f64::INFINITY', '-inf': 'f64::NEG_INFINITY'}.get(value, repr(value))
    for index, row in enumerate(rows):
        vector = ','.join(map(literal, row['diff']))
        code.append('let keys=selection::keys(&['+vector+']);')
        if row['order'] is None:
            raise AssertionError('stale pending oracle row')
        else:
            expected = ','.join(map(str, row['order']))
            code.append(f'let actual=selection::select(&keys,keys.len(),0).unwrap(); let expected=vec![{expected}]; assert!(actual==expected,"case {index}, first mismatch {{:?}}",actual.iter().zip(&expected).position(|(a,b)|a!=b));')
    code.append('}')
    harness = scratch/'selection_keys.rs'
    harness.write_text('\n'.join(code)+'\n', encoding='utf-8', newline='\n')
    binary = scratch/'selection_keys.exe'
    subprocess.run(['rustc', '--edition', '2024', '--test', str(harness), '-o', str(binary)], check=True)
    subprocess.run([str(binary)], check=True)
    result = dict(cases=len(rows), source_comparisons=sum(row['order'] is not None for row in rows),
                  pending_boundary_checks=sum(row['order'] is None for row in rows),
                  oracle_sha256=hashlib.sha256(path.read_bytes()).hexdigest(),
                  source_sha256={str(p.relative_to(root)): hashlib.sha256(p.read_bytes()).hexdigest()
                                 for p in [source, source.with_suffix('')/'sort.rs']}, standalone=True)
    report.write_text(json.dumps(result, indent=2)+'\n', encoding='utf-8', newline='\n')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--fixture', type=Path, required=True)
    parser.add_argument('--scratch', type=Path)
    parser.add_argument('--report', type=Path)
    args = parser.parse_args()
    if args.scratch:
        check(args.fixture, args.scratch, args.report)
    else:
        capture(args.fixture)
