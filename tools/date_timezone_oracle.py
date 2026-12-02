"""Freeze real timezone resources and independent Python UTC conversions."""
import datetime as dt
import hashlib
import inspect
import json
from pathlib import Path
import random
import io
import struct
from types import SimpleNamespace
import dateutil
from dateutil import tz


def micros(delta):
    return (delta.days * 86400 + delta.seconds) * 1_000_000 + delta.microseconds


def rule(value):
    if hasattr(value, 'm'):
        day = f'RuleDay::MonthWeekday {{ month: {value.m}, week: {value.w}, weekday: {value.d} }}'
    else:
        day = f'RuleDay::Day {{ number: {value.d}, julian: {str(value.julian).lower()} }}'
    return 'TransitionRule { day: '+day+f', at_seconds: {value.hour*3600+value.minute*60+value.second}'+' }'


def main():
    root = Path(__file__).resolve().parents[1]
    rng = random.Random(0xDA7E20)
    epoch = dt.datetime(1970, 1, 1, tzinfo=dt.timezone.utc)
    names = ['Etc/UTC', 'America/New_York', 'Europe/London', 'Europe/Dublin',
             'Australia/Lord_Howe', 'Pacific/Apia', 'Asia/Kathmandu',
             'Africa/Casablanca', 'America/St_Johns', 'Antarctica/Troll']
    synthetic = {
        'synthetic:julian': 'STD0DST,J60/2,J300/2',
        'synthetic:ordinal': 'STD0DST,59/2,300/2',
        'synthetic:negative-dst': 'STD-2DST-1,M3.5.0/-2,M10.5.0/26',
        'synthetic:new-year': 'STD0DST,0/-2,J365/26',
        'synthetic:all-year': 'STD0DST,0/0,J365/25',
    }
    names.extend(synthetic)
    fixed = {'fixed:positive-microseconds': 19800000123,
             'fixed:negative-microseconds': -12600000456}
    names.extend(fixed)
    rows = ['&[']
    total = 0
    resources = []
    for name in names:
        if name in fixed:
            synthetic_data = json.dumps(dict(offset_microseconds=fixed[name], name=name)).encode()
            delta = dt.timedelta(microseconds=fixed[name])
            zone = dt.timezone(delta, name)
            info = SimpleNamespace(utcoff=delta, dstoff=dt.timedelta(0), tzname=name)
            resource = SimpleNamespace(_tti_before=info, _trans_utc=[], _ttinfos=[], _tz_after=info, _filename=name)
        elif name in synthetic:
            header = b'TZif2'+b'\0'*15+struct.pack('>6l', 0, 0, 0, 0, 1, 4)
            block = struct.pack('>lBB', 0, 0, 0)+b'UTC\0'
            synthetic_data = header+block+header+block+b'\n'+synthetic[name].encode()+b'\n'
            zone = tz.tzfile(io.BytesIO(synthetic_data), filename=name)
            resource = zone
        else:
            synthetic_data = None
            zone = tz.gettz(name)
            resource = zone
        offsets = []

        def offset(info):
            item = (micros(info.utcoff), micros(info.dstoff), info.tzname)
            if item not in offsets:
                offsets.append(item)
            return offsets.index(item)

        before = offset(resource._tti_before)
        transitions = [(int(second), offset(info)) for second, info in zip(resource._trans_utc, resource._ttinfos)]
        tail = resource._tz_after
        if hasattr(tail, 'std'):
            standard, daylight = offset(tail.std), offset(tail.dst)
            declaration = f'ZoneTail::Annual(AnnualRules {{ standard: {standard}, daylight: {daylight}, start: {rule(tail.start)}, end: {rule(tail.end)} }})'
        else:
            declaration = f'ZoneTail::Offset({offset(tail)})'
        values = set()
        for value in [dt.datetime(1, 1, 1, tzinfo=dt.timezone.utc),
                      dt.datetime(1, 1, 11, tzinfo=dt.timezone.utc),
                      dt.datetime(9999, 12, 21, tzinfo=dt.timezone.utc),
                      dt.datetime(9999, 12, 31, 23, 59, 59, 999999, tzinfo=dt.timezone.utc)]:
            values.add(micros(value-epoch))
        for second, _ in transitions:
            for shift in [-3600_000_000, -1, 0, 1, 999999, 1_000_000, 1800_000_000, 3600_000_000]:
                values.add(second * 1_000_000 + shift)
        for _ in range(150):
            value = dt.datetime(rng.randint(50, 9950), rng.randint(1, 12),
                rng.randint(1, 28), rng.randrange(24), rng.randrange(60),
                rng.randrange(60), rng.randrange(1_000_000), tzinfo=dt.timezone.utc)
            values.add(micros(value-epoch))
        # Future season boundaries must also exercise recurring POSIX rules.
        for year in [2040, 2100, 2400, 9998]:
            for month in [1, 3, 4, 6, 10, 11, 12]:
                value = dt.datetime(year, month, 15, 12, tzinfo=dt.timezone.utc)
                values.add(micros(value-epoch))
            if hasattr(tail, 'std'):
                start, end = tail.transitions(year)
                for second in [start - tail.std.utcoff.total_seconds(),
                               end - tail.dst.utcoff.total_seconds()]:
                    for shift in [-1, 0, 1, 999999, 1_000_000, 1800_000_000, 3600_000_000]:
                        values.add(int(second) * 1_000_000 + shift)
        cases = []
        for value in sorted(values):
            try:
                result = (epoch + dt.timedelta(microseconds=value)).astimezone(zone)
            except OverflowError:
                continue
            fields = [result.year, result.month, result.day, result.hour, result.minute,
                      result.second, result.microsecond, result.fold]
            cases.append((value, fields, micros(result.utcoffset()), micros(result.dst() or dt.timedelta(0)), result.tzname()))
        total += len(cases)
        rows.extend(['ZoneCase {', f'name: {json.dumps(name)}, before: {before}, tail: {declaration}, offsets: &['])
        for a, b, c in offsets:
            rows.append(f'({a}, {b}, {json.dumps(c)}),')
        rows.append('], transitions: &[')
        rows.extend(f'({second}, {index}),' for second, index in transitions)
        rows.append('], cases: &[')
        rows.extend(f'({value}_i128, {fields}, {offset_value}, {dst_value}, {json.dumps(abbreviation)}),' for value, fields, offset_value, dst_value, abbreviation in cases)
        rows.append('] },')
        resource_file = Path(resource._filename)
        if synthetic_data is not None:
            resource_data = synthetic_data
        elif resource_file.is_file():
            resource_data = resource_file.read_bytes()
        else:
            from dateutil.zoneinfo import getzoneinfofile_stream
            with getzoneinfofile_stream() as stream:
                resource_data = stream.read()
        resources.append(dict(name=name, path=str(resource_file), sha256=hashlib.sha256(resource_data).hexdigest(), cases=len(cases)))
    rows.append(']')
    data = ('\n'.join(rows)+'\n').encode()
    (root/'src-core/gx-engine/src/solve/date/timezone_reference.rs').write_bytes(data)
    manifest = dict(dateutil=dateutil.__version__, cases=total, resources=resources,
        source_sha256=hashlib.sha256(Path(inspect.getfile(tz.tzfile)).read_bytes()).hexdigest(),
        fixture_sha256=hashlib.sha256(data).hexdigest(),
        scope='UTC-to-local transition/rule component; date formatter and provider integration pending')
    (root/'reports/native-date-timezone-oracle.json').write_text(json.dumps(manifest,indent=2)+'\n',encoding='utf-8',newline='\n')
    print(f'{total} independent timezone calendar products')


if __name__ == '__main__':
    main()
