"""Freeze the official date TeX wrapper, including lone Unicode surrogates."""
import hashlib
import json
from pathlib import Path
import random
from matplotlib.dates import _wrap_in_tex


def points(text):
    return '&['+','.join(str(ord(c)) for c in text)+']'


def main():
    rng = random.Random(0x7EAD)
    values = ['', 'Jan-01 12:34', '2024年2月', '$\\mathdefault{}$', '\0é😀\ud800\udcff']
    values += [chr(i) for i in range(256)]
    alphabet = 'abcXYZ0129-: $\\{}\n\t\0é€中😀\ud800\udcff'
    values += [''.join(rng.choice(alphabet) for _ in range(rng.randrange(128))) for _ in range(500)]
    data = ('&[\n'+'\n'.join(f'({points(v)}, {points(_wrap_in_tex(v))}),' for v in values)+'\n]\n').encode()
    root = Path(__file__).resolve().parents[1]
    (root/'src-core/gx-engine/src/solve/date/tex_reference.rs').write_bytes(data)
    report = dict(cases=len(values), fixture_sha256=hashlib.sha256(data).hexdigest(),
                  scope='Official ASCII-boundary date TeX wrapping including arbitrary Unicode code points')
    (root/'reports/native-date-tex-oracle.json').write_text(json.dumps(report, indent=2)+'\n', encoding='utf-8', newline='\n')
    print(report)


if __name__ == '__main__':
    main()
