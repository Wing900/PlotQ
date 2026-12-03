"""General-base standard query products; inverse event gaps remain explicit."""
import argparse
import json
from pathlib import Path
import numpy as np
from scale_caller_oracle import execute

ROOT = Path(__file__).resolve().parents[1]
FIXTURE = ROOT/'tests/fixtures/scale-log-general-callers.json'


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('mode', choices=['capture', 'check'])
    parser.add_argument('--forward-only', action='store_true')
    parser.add_argument('--report', type=Path)
    args = parser.parse_args()
    if args.mode == 'capture':
        rows = []
        for caller in ['camera', 'aspect', 'event']:
            for base, base_dtype in [(3., None), (np.e, None), (.5, None), (65504., 'float16'),
                                     (3., 'float32'), (3., 'float64'), (2., 'int16')]:
                for reverse in [False, True]:
                    case = dict(caller=caller, scale='log', hook='', reverse=reverse, base=base, base_dtype=base_dtype)
                    rows.append(dict(case=case, expected=execute(case)))
        FIXTURE.write_text(json.dumps(rows, indent=2)+'\n', encoding='utf-8', newline='\n')
        print('captured', len(rows))
        return
    rows = json.loads(FIXTURE.read_text(encoding='utf-8'))
    if args.forward_only:
        rows = [r for r in rows if r['case']['caller'] != 'event']
    bad = []
    for row in rows:
        actual = execute(row['case'])
        expected = row['expected']
        try:
            assert actual['events'] == expected['events']
            assert actual.get('error') == expected.get('error')
            assert actual.get('message') == expected.get('message')
            for key, value in expected.get('result', {}).items():
                np.testing.assert_allclose(actual['result'][key], value, rtol=4e-12, atol=4e-12)
        except (AssertionError, TypeError):
            bad.append(dict(case=row['case'], expected=expected, actual=actual))
    report = dict(cases=len(rows), failures=len(bad), examples=bad)
    (args.report or ROOT/'reports/native-log-general-caller-audit.json').write_text(
        json.dumps(report, indent=2)+'\n', encoding='utf-8', newline='\n')
    print(dict(cases=len(rows), failures=len(bad)))
    if bad:
        raise SystemExit(1)


if __name__ == '__main__':
    main()
