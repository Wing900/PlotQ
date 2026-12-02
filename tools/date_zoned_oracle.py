"""Freeze local datetime queries and ordinal rounding across timezone transitions."""
import datetime as dt
import hashlib
import io
import inspect
import json
from pathlib import Path
import random
import struct
import dateutil
import matplotlib
from dateutil import tz
from matplotlib import dates
from date_timezone_oracle import micros, rule


def quoted(value):
    return json.dumps(value, ensure_ascii=False)


def main():
    rng = random.Random(0xCA1E2D)
    root = Path(__file__).resolve().parents[1]
    unix = dt.datetime(1970, 1, 1, tzinfo=dt.timezone.utc)
    names = ['Etc/UTC', 'America/New_York', 'Europe/London', 'Europe/Dublin',
             'Australia/Lord_Howe', 'Pacific/Apia', 'Asia/Kathmandu',
             'Africa/Casablanca', 'America/St_Johns', 'Antarctica/Troll']
    synthetic = {'synthetic:julian': 'STD0DST,J60/2,J300/2',
                 'synthetic:negative-dst': 'STD-2DST-1,M3.5.0/-2,M10.5.0/26',
                 'synthetic:new-year': 'STD0DST,0/-2,J365/26',
                 'synthetic:all-year': 'STD0DST,0/0,J365/25',
                 'synthetic:first-local': 'NEW-1'}
    fixed = {'fixed:positive': 19_800_000_123, 'fixed:negative': -12_600_000_456}
    rows = ['&[']
    count_wall = count_ordinal = 0
    for name in names + list(synthetic) + list(fixed):
        if name in fixed:
            zone = dt.timezone(dt.timedelta(microseconds=fixed[name]), name)
            offsets = [(fixed[name], 0, name)]
            before = 0
            transitions = []
            tail = 'ZoneTail::Offset(0)'
            first_local = fixed[name]
        else:
            if name == 'synthetic:first-local':
                header = b'TZif2'+b'\0'*15+struct.pack('>6l', 0, 0, 0, 1, 3, 12)
                info = struct.pack('>lBB', 7200, 1, 0)+struct.pack('>lBB', 0, 0, 4)+struct.pack('>lBB', 3600, 1, 8)+b'OLD\0STD\0NEW\0'
                data = header+struct.pack('>l', 0)+b'\x02'+info+header+struct.pack('>q', 0)+b'\x02'+info+b'\nNEW-1\n'
                zone = tz.tzfile(io.BytesIO(data), filename=name)
            elif name in synthetic:
                header = b'TZif2'+b'\0'*15+struct.pack('>6l', 0, 0, 0, 0, 1, 4)
                block = struct.pack('>lBB', 0, 0, 0)+b'UTC\0'
                zone = tz.tzfile(io.BytesIO(header+block+header+block+b'\n'+synthetic[name].encode()+b'\n'), filename=name)
            else:
                zone = tz.gettz(name)
            offsets = []
            def offset(info):
                item = (micros(info.utcoff), micros(info.dstoff), info.tzname)
                if item not in offsets:
                    offsets.append(item)
                return offsets.index(item)
            before = offset(zone._tti_before)
            transitions = [(int(second), offset(info)) for second, info in zip(zone._trans_utc, zone._ttinfos)]
            future = zone._tz_after
            if hasattr(future, 'std'):
                standard, daylight = offset(future.std), offset(future.dst)
                tail = f'ZoneTail::Annual(AnnualRules {{ standard: {standard}, daylight: {daylight}, start: {rule(future.start)}, end: {rule(future.end)} }})'
            else:
                tail = f'ZoneTail::Offset({offset(future)})'
            first_local = micros(zone._ttinfo_list[0].utcoff)
        raw_utc = set()
        wall = set()
        for year in [1, 50, 1899, 1969, 1970, 2000, 2038, 2100, 2200, 2400, 9998]:
            for month, day in [(1, 1), (3, 15), (6, 15), (11, 15), (12, 31)]:
                value = dt.datetime(year, month, day, 23, 59, 59, 999991, tzinfo=dt.timezone.utc)
                raw_utc.add(micros(value-unix))
        for _ in range(100):
            value = dt.datetime(rng.randint(1, 9998), rng.randint(1, 12), rng.randint(1, 28), rng.randrange(24), rng.randrange(60), rng.randrange(60), rng.randrange(1_000_000), tzinfo=dt.timezone.utc)
            raw_utc.add(micros(value-unix))
        for second, index in transitions:
            for delta in [-1_000_009, -11, -9, -1, 0, 1, 9, 11, 999_991]:
                raw_utc.add(second*1_000_000+delta)
            for shift in [-86400, -3600, -1, 0, 1, 3600, 86400]:
                for offset in {item[0] for item in offsets}:
                    local = second*1_000_000+offset+shift*1_000_000
                    try:
                        value = unix + dt.timedelta(microseconds=local)
                    except OverflowError:
                        continue
                    wall.add((value.year, value.month, value.day, value.hour, value.minute, value.second, value.microsecond))
        # Future rules exercise local gaps/folds after explicit TZif history.
        if name not in fixed and hasattr(zone._tz_after, 'std'):
            future = zone._tz_after
            for year in [2040, 2100, 2400, 9998]:
                start, end = future.transitions(year)
                for second in [start-micros(future.std.utcoff)/1_000_000, end-micros(future.dst.utcoff)/1_000_000]:
                    for delta in [-1_000_009, -11, -9, -1, 0, 1, 9, 11, 999_991]:
                        raw_utc.add(int(second)*1_000_000+delta)
                for second in [start, end]:
                    for shift in [-86400, -3600, -1, 0, 1, 3600, 86400]:
                        value = unix + dt.timedelta(seconds=second+shift)
                        wall.add((value.year, value.month, value.day, value.hour, value.minute, value.second, value.microsecond))
        rows += ['ZoneCase {', f'name: {quoted(name)}, before: {before}, first_local: {first_local}, tail: {tail}, offsets: &[']
        rows += [f'({a}, {b}, {quoted(c)}),' for a, b, c in offsets]
        rows += ['], transitions: &[']+[f'({second}, {index}),' for second, index in transitions]+['], wall: &[']
        for p in sorted(wall):
            for fold in [False, True]:
                value = dt.datetime(*p, tzinfo=zone, fold=int(fold))
                rows.append(f'({list(p)}, {str(fold).lower()}, {micros(value.utcoffset())}, {quoted(value.tzname())}),')
                count_wall += 1
        rows += ['], ordinals: &[']
        for epoch in ['1970-01-01T00:00:00', '0001-01-01T00:00:00', '2000-02-29T12:34:56.123456']:
            dates._epoch = epoch
            for raw in sorted(raw_utc):
                value = unix + dt.timedelta(microseconds=raw)
                ordinal = float(dates.date2num(value))
                try:
                    result = dates.num2date(ordinal, tz=zone)
                except (ValueError, OverflowError):
                    continue
                p = [result.year, result.month, result.day, result.hour, result.minute, result.second, result.microsecond]
                rows.append(f'({quoted(epoch)}, {ordinal!r}, {p}, {str(bool(result.fold)).lower()}, {micros(result.utcoffset())}, {quoted(result.tzname())}),')
                count_ordinal += 1
        rows += ['] },']
    rows += [']']
    data = ('\n'.join(rows)+'\n').encode()
    (root/'src-core/gx-engine/src/solve/date/zoned_reference.rs').write_bytes(data)
    manifest = dict(dateutil=dateutil.__version__, matplotlib=matplotlib.__version__, wall_cases=count_wall, ordinal_cases=count_ordinal,
                    timezone_source_sha256=hashlib.sha256(Path(inspect.getfile(tz.tzfile)).read_bytes()).hexdigest(),
                    date_source_sha256=hashlib.sha256(Path(dates.__file__).read_bytes()).hexdigest(),
                    fixture_sha256=hashlib.sha256(data).hexdigest(),
                    scope='Native wall offset/fold and local ordinal rounding; facade and locale resource integration pending')
    (root/'reports/native-date-zoned-oracle.json').write_text(json.dumps(manifest, indent=2)+'\n', encoding='utf-8', newline='\n')
    print(count_wall, 'wall queries,', count_ordinal, 'zoned ordinal products')


if __name__ == '__main__':
    main()
