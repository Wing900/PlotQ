"""Capture fixed locale pattern metadata and separate calendar query references."""
import datetime as dt
import hashlib
import json
import locale
from pathlib import Path
import random
from date_bytes_oracle import quoted


def parts(value):
    return [value.year, value.month, value.day, value.hour, value.minute,
            value.second, value.microsecond]


def main():
    root = Path(__file__).resolve().parents[1]
    folder = root/'src-core/gx-engine/src/solve/date'
    previous = locale.setlocale(locale.LC_TIME)
    probes, rows = [], []
    patterns = ['%x', '%X', '%c', '%#x', '%#c']
    rng = random.Random(0x10CA1E)
    try:
        for index, name in enumerate(['C', 'en_US.UTF-8', 'zh_CN.UTF-8',
                                      'ja_JP.UTF-8', 'de_DE.UTF-8', 'fr_FR.UTF-8']):
            locale.setlocale(locale.LC_TIME, name)
            for i in range(24):
                value = dt.datetime([1, 1899, 2000, 2024, 9999][i % 5], i % 12 + 1,
                                    i*7 % 27 + 1, i, i*13 % 60, i*17 % 60)
                output = [value.strftime(p).encode('mbcs', 'surrogateescape') for p in patterns]
                probes.append(f'({index}, {parts(value)}, [{",".join(quoted(v) for v in output)}]),')
            values = [dt.datetime(year, month, day, hour, 4, 5, 123456)
                      for year in [1, 1899, 1900, 2024, 9999]
                      for month, day in [(1, 1), (2, 28), (12, 31)]
                      for hour in [0, 12, 13, 23]]
            values += [dt.datetime(rng.randint(1, 9999), rng.randint(1, 12), rng.randint(1, 28),
                                   rng.randrange(24), rng.randrange(60), rng.randrange(60)) for _ in range(60)]
            for value in values:
                for pattern in patterns+['[%x] %Y | %X | %#c %A %B']:
                    expected = value.strftime(pattern).encode('mbcs', 'surrogateescape')
                    rows.append(f'({index}, {parts(value)}, {quoted(pattern.encode("ascii"))}, {quoted(expected)}),')
    finally:
        locale.setlocale(locale.LC_TIME, previous)
    files = {}
    for name, items in [('locale_pattern_probes.rs', probes), ('locale_pattern_reference.rs', rows)]:
        data = ('&[\n'+'\n'.join(items)+'\n]\n').encode()
        (folder/name).write_bytes(data)
        files[name] = hashlib.sha256(data).hexdigest()
    files['format_bytes_locales.rs'] = hashlib.sha256((folder/'format_bytes_locales.rs').read_bytes()).hexdigest()
    report = dict(probes=len(probes), cases=len(rows), fixtures=files,
                  ctype=locale.setlocale(locale.LC_CTYPE), encoding='mbcs',
                  scope='Fixed metadata probes and independent expansion queries; no native code imported')
    (root/'reports/native-date-locale-oracle.json').write_text(json.dumps(report, indent=2)+'\n', encoding='utf-8', newline='\n')
    print(json.dumps(report, indent=2))


if __name__ == '__main__':
    main()
