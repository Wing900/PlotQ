"""Capture Windows datetime.strftime outputs independently of the native kernel."""
import datetime as dt
import hashlib
import json
import platform
from pathlib import Path
import random
import sys
import time
import locale


def quoted(value):
    return json.dumps(value, ensure_ascii=False).replace('\\u0000', '\\0')


def main():
    if sys.platform != 'win32':
        raise RuntimeError('This corpus freezes Windows CPython semantics')
    previous = locale.setlocale(locale.LC_TIME)
    locale.setlocale(locale.LC_TIME, 'C')
    rng = random.Random(0xDA7EF0)
    dates = []
    for year in [1, 4, 99, 1899, 1900, 1999, 2000, 2015, 2016, 2020, 2024, 9999]:
        for month, day in [(1, 1), (1, 2), (2, 28), (12, 28), (12, 31)]:
            dates.append(dt.datetime(year, month, day, rng.randrange(24), rng.randrange(60), rng.randrange(60), rng.randrange(1_000_000)))
    for _ in range(40):
        dates.append(dt.datetime(rng.randint(1, 9999), rng.randint(1, 12), rng.randint(1, 28), rng.randrange(24), rng.randrange(60), rng.randrange(60), rng.randrange(1_000_000)))
    codes = 'aAbBcCdDeFgGhHIjmMnprRStTuUVwWxXyYzZ%fqQs'
    patterns = ['日期 %Y-%m-%d %H:%M:%S.%f %z (%Z)', '%G-W%V-%u', '%q%y', '%%y', '%%%y', '%Y\0%y', '%\0y', '%', '%#', '%E', '%O', '%:z', '%::z', '%#%y']
    patterns += ['%' + modifier + code for code in codes for modifier in ['', '#', 'E', 'O', '#E', '#O', 'E#', ':', '-', '0']]
    rows = ['&[']
    count = 0
    try:
        for index, value in enumerate(dates):
            offset = [None, 0, 19_800_000_123, -12_600_000_456][index % 4]
            name = ['UTC', '名%称', '%y%%x', 'A\0B'][index % 4]
            if offset is not None:
                value = value.replace(tzinfo=dt.timezone(dt.timedelta(microseconds=offset), name))
            parts = [value.year, value.month, value.day, value.hour, value.minute, value.second, value.microsecond]
            process_offset = time.strftime('%z', value.timetuple())
            process_name = time.strftime('%Z', value.timetuple())
            for pattern in patterns:
                try:
                    expected = f'Ok({quoted(value.strftime(pattern))})'
                except ValueError as error:
                    kind = 'EarlyYear' if str(error).startswith('format %y requires') else 'InvalidFormat'
                    expected = f'Err(DateFormatError::{kind})'
                raw_offset = 'None' if offset is None else f'Some({offset})'
                raw_name = 'None' if offset is None else f'Some({quoted(name)})'
                rows.append(f'({parts}, {raw_offset}, {raw_name}, {quoted(process_offset)}, {quoted(process_name)}, {quoted(pattern)}, {expected}),')
                count += 1
    finally:
        locale.setlocale(locale.LC_TIME, previous)
    rows.append(']')
    root = Path(__file__).resolve().parents[1]
    data = ('\n'.join(rows) + '\n').encode()
    (root/'src-core/gx-engine/src/solve/date/format_reference.rs').write_bytes(data)
    report = dict(python=platform.python_version(), platform=sys.platform, locale='C', cases=count,
                  fixture_sha256=hashlib.sha256(data).hexdigest(),
                  scope='Windows datetime formatting component with explicit locale/zone inputs; public DateFormatter integration pending')
    (root/'reports/native-date-format-oracle.json').write_text(json.dumps(report, indent=2)+'\n', encoding='utf-8', newline='\n')
    print(f'{count} independent Windows datetime formatting products')


if __name__ == '__main__':
    main()
