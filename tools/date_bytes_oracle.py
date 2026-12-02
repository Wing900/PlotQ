"""Freeze raw Windows calendar locale bytes from independent datetime results."""
import datetime as dt
import hashlib
import json
import locale
from pathlib import Path
import platform
import sys


def quoted(value):
    return 'b"' + ''.join(chr(b) if 32 <= b < 127 and b not in (34, 92)
                           else f'\\x{b:02x}' for b in value) + '"'


def main():
    if sys.platform != 'win32':
        raise RuntimeError('Windows calendar locale bytes are required')
    root = Path(__file__).resolve().parents[1]
    previous = locale.setlocale(locale.LC_TIME)
    ctype = locale.setlocale(locale.LC_CTYPE)
    codec = 'mbcs'  # Windows ACP round-trip includes the single-byte euro mapping.
    resources, cases, accepted = [], [], []
    patterns = ['%a', '%A', '%b', '%B', '%p', '%a %A|%b %B|%p|%Y-%m-%d',
                '%A%B', '%B%A', '%p%A%p', '%#a/%#A/%#b/%#B/%#p',
                '%Ea|%OA|%Eb|%OB|%Op', '%Y\0%A']
    try:
        for name in ['C', 'en_US.UTF-8', 'zh_CN.UTF-8', 'ja_JP.UTF-8',
                     'de_DE.UTF-8', 'fr_FR.UTF-8']:
            locale.setlocale(locale.LC_TIME, name)
            accepted.append(locale.setlocale(locale.LC_TIME))
            raw = lambda text: text.encode(codec, 'surrogateescape')
            fields = []
            for directive in ['%a', '%A']:
                fields.extend(raw((dt.datetime(2024, 1, 1) + dt.timedelta(days=i)).strftime(directive))
                              for i in range(7))
            for directive in ['%b', '%B']:
                fields.extend(raw(dt.datetime(2024, i, 1).strftime(directive)) for i in range(1, 13))
            fields.extend(raw(dt.datetime(2024, 1, 1, hour).strftime('%p')) for hour in [0, 13])
            # Expansion patterns are unused by this names/whole-output corpus.
            resources.append('&[' + ','.join(quoted(v) for v in fields) + '],')
            for month in range(1, 13):
                year = [1, 1899, 2024, 9999][month % 4]
                for day in range(1, 8):
                    for hour in [0, 13]:
                        value = dt.datetime(year, month, day, hour, 4, 5, 123456)
                        parts = [year, month, day, hour, 4, 5, 123456]
                        for pattern in patterns:
                            try:
                                expected = 'Ok(' + quoted(raw(value.strftime(pattern))) + ')'
                            except ValueError as error:
                                kind = 'EarlyYear' if str(error).startswith('format %y requires') else 'InvalidFormat'
                                expected = f'Err(DateFormatError::{kind})'
                            cases.append(f'({len(resources)-1}, {parts}, {quoted(pattern.encode("ascii"))}, {expected}),')
    finally:
        locale.setlocale(locale.LC_TIME, previous)
    records = {}
    for name, rows in [('format_bytes_locales.rs', resources), ('format_bytes_reference.rs', cases)]:
        data = ('&[\n' + '\n'.join(rows) + '\n]\n').encode()
        (root/'src-core/gx-engine/src/solve/date'/name).write_bytes(data)
        records[name] = hashlib.sha256(data).hexdigest()
    report = dict(python=platform.python_version(), platform=sys.platform,
                  encoding=codec, ctype=ctype, locales=accepted, cases=len(cases), fixtures=records,
                  scope='Raw name/period directives and whole-output bytes; locale pattern ingestion and public date activation remain pending')
    (root/'reports/native-date-bytes-oracle.json').write_text(json.dumps(report, indent=2)+'\n', encoding='utf-8', newline='\n')
    print(json.dumps(report, indent=2))


if __name__ == '__main__':
    main()
