"""Compare Cargo JSON diagnostics by code, source and message, ignoring moved lines."""
import argparse
from collections import Counter
import json
from pathlib import Path


def diagnostics(path):
    result = Counter()
    for line in path.read_text(encoding='utf-8-sig').splitlines():
        if not line.startswith('{"reason":"compiler-message"'):
            continue
        entry = json.loads(line)
        if entry.get('reason') != 'compiler-message':
            continue
        message = entry['message']
        if message['level'] != 'warning':
            continue
        spans = []
        for span in message['spans']:
            if span['is_primary']:
                name = span['file_name'].replace('\\', '/')
                if '/src-core/' in name:
                    name = 'src-core/' + name.split('/src-core/', 1)[1]
                spans.append((name, tuple(t['text'].strip() for t in span['text'])))
        result[json.dumps(dict(code=message.get('code'), message=message['message'], spans=spans), sort_keys=True)] += 1
    return result


def main():
    parser = argparse.ArgumentParser(__doc__)
    parser.add_argument('--baseline', type=Path, required=True)
    parser.add_argument('--candidate', type=Path, required=True)
    parser.add_argument('--output', type=Path, required=True)
    args = parser.parse_args()
    old, new = diagnostics(args.baseline), diagnostics(args.candidate)
    def unpack(counter):
        return [dict(diagnostic=json.loads(key), count=value) for key, value in sorted(counter.items())]
    report = dict(baseline_count=old.total(), candidate_count=new.total(),
                  added=unpack(new-old), removed=unpack(old-new), unchanged=unpack(old & new))
    report['status'] = 'PASS_NO_NEW_DIAGNOSTICS' if not report['added'] else 'NEW_DIAGNOSTICS'
    with args.output.open('x', encoding='utf-8') as output:
        json.dump(report, output, indent=2)
    print(report['status'], old.total(), new.total())
    if report['added']:
        raise SystemExit(1)


if __name__ == '__main__':
    main()
