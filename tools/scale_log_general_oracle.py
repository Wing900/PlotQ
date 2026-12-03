"""Independent general-base forward logarithm source dtype and mask products."""
import argparse
import hashlib
import json
from pathlib import Path
import numpy as np
from scale_logarithmic_oracle import execute

ROOT = Path(__file__).resolve().parents[1]
FIXTURE = ROOT/'tests/fixtures/scale-log-general.json'


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('mode', choices=['capture', 'check'])
    parser.add_argument('--fixture', type=Path, default=FIXTURE)
    parser.add_argument('--report', type=Path)
    parser.add_argument('--baseline', action='store_true')
    args = parser.parse_args()
    if args.baseline:
        assert np._core._multiarray_umath.__cpu_targets_info__['log']['ff']['current'] == 'baseline(X86_V2)'
    if args.mode == 'capture':
        rows = []
        for base, base_dtype in [(3., 'python'), (np.e, 'python'), (.5, 'python'),
                                  (65504., 'float16'), (3., 'float32'), (3., 'float64'),
                                  (2., 'int16'), (10., 'python')]:
            for mode in ['clip', 'mask']:
                for dtype in ['float16', 'float32', 'float64', '>f4', '>f8', 'int8', 'int64', 'uint64', 'bool']:
                    for extreme in [False, True]:
                        for shape in ['vector', 'scalar', 'strided', 'empty']:
                            for mask in ['plain', 'none', 'partial', 'hard', 'nomask']:
                                for raw in [False, True]:
                                    case = dict(transform=['log', base, mode], base_dtype=base_dtype,
                                                inverse=False, dtype=dtype, extreme=extreme,
                                                shape=shape, mask=mask, raw=raw)
                                    rows.append(dict(case=case, expected=execute(case)))
        if args.baseline:
            original = json.loads(FIXTURE.read_text(encoding='utf-8'))
            assert len(rows) == len(original)
            changes = []
            for index, (before, after) in enumerate(zip(original, rows)):
                assert before['case'] == after['case']
                if before['expected'] != after['expected']:
                    changes.append(dict(index=index, expected=after['expected']))
            payload = dict(default_sha256=hashlib.sha256(FIXTURE.read_bytes()).hexdigest(), cases=len(rows), changes=changes)
            target = FIXTURE.with_name('scale-log-general-baseline.json')
        else:
            payload, target = rows, args.fixture
        target.write_text(json.dumps(payload, indent=2)+'\n', encoding='utf-8', newline='\n')
        print('captured', len(rows))
        return
    from matplotlib_gx.frontend.scale_transforms import apply, non_affine
    rows = json.loads(args.fixture.read_text(encoding='utf-8'))
    if args.baseline:
        overlay = json.loads(FIXTURE.with_name('scale-log-general-baseline.json').read_text(encoding='utf-8'))
        assert hashlib.sha256(FIXTURE.read_bytes()).hexdigest() == overlay['default_sha256']
        assert len(rows) == overlay['cases']
        for changed in overlay['changes']:
            rows[changed['index']]['expected'] = changed['expected']
    bad = []
    for row in rows:
        actual = execute(row['case'], non_affine if row['case']['raw'] else apply)
        if actual != row['expected']:
            bad.append(dict(case=row['case'], actual=actual, expected=row['expected']))
    report = dict(cases=len(rows), failures=len(bad), examples=bad[:30])
    (args.report or ROOT/'reports/native-log-general-audit.json').write_text(json.dumps(report, indent=2)+'\n', encoding='utf-8', newline='\n')
    print(dict(cases=len(rows), failures=len(bad)))
    if bad:
        raise SystemExit(1)


if __name__ == '__main__':
    main()
