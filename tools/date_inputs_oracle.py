"""Compare immutable native date inputs with independent DateFormatter products."""
import argparse
import datetime as dt
import hashlib
import importlib.util
import json
import locale
from pathlib import Path
import random
import sys


def result(call):
    try:
        return dict(value=call())
    except Exception as error:
        return dict(error=[type(error).__name__, str(error)])


def capture(root):
    import matplotlib
    from matplotlib import dates
    from dateutil import tz
    spec = importlib.util.spec_from_file_location('date_declarations', root/'python/matplotlib_gx/facade_dates.py')
    metadata = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(metadata)
    locale.setlocale(locale.LC_TIME, 'C')
    zones = {name: tz.gettz(name) for name in ['Etc/UTC', 'America/New_York', 'Europe/London', 'Europe/Dublin',
             'Australia/Lord_Howe', 'Pacific/Apia', 'Asia/Kathmandu', 'Africa/Casablanca', 'America/St_Johns', 'Antarctica/Troll']}
    zones.update({'fixed:positive':dt.timezone(dt.timedelta(microseconds=19_800_000_123),'名%称'),
                  'fixed:negative':dt.timezone(dt.timedelta(microseconds=-12_600_000_456),'A\0B')})
    resources = {}
    rows = []
    rng = random.Random(0xDA7E20)
    patterns = ['%Y-%m-%d %H:%M:%S.%f %z %:z %Z', '%a, %d %b %Y', '%x %X / %#x',
                '%G-W%V-%u /%j %U %W', '日期 %Y %m %d', '%D %F %R %r %T',
                '%#z %#Z %Ez %EZ', '%y', '%q%y', '%Zprefix', '%Y\0%y']
    for name, zone in zones.items():
        declaration, unknown = metadata.zone_declaration(zone)
        resources[name] = dict(zone=declaration, unknown_dst=unknown)
        for epoch in ['1970-01-01T00:00:00', '0001-01-01T00:00:00', '2000-02-29T12:34:56.123456']:
            dates._epoch = epoch
            for year in [1, 1899, 2000, 2024, 2100, 9998]:
                date = dt.datetime(year, rng.randint(1,12), rng.randint(1,28), rng.randrange(24), rng.randrange(60), rng.randrange(60), 999991, tzinfo=dt.timezone.utc)
                ordinal = float(dates.date2num(date))
                for pattern in patterns:
                    for usetex in [False, True]:
                        formatter = dates.DateFormatter(pattern, zone, usetex=usetex)
                        expected = result(lambda: formatter(ordinal))
                        if expected.get('error') == ['OverflowError', 'date value out of range']:
                            continue
                        rows.append(dict(zone=name, epoch=epoch, ordinal=ordinal, pattern=pattern, usetex=usetex, expected=expected))
    return dict(matplotlib=matplotlib.__version__, locale=metadata.c_locale_declaration(),
                process_zones=metadata.process_zone_declaration(), resources=resources, cases=rows)


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--fixture',type=Path,required=True)
    parser.add_argument('--site',type=Path)
    parser.add_argument('--report',type=Path)
    args=parser.parse_args()
    root=Path(__file__).resolve().parents[1]
    if args.site is None:
        fixture=capture(root)
        args.fixture.write_text(json.dumps(fixture,ensure_ascii=True,indent=2)+'\n',encoding='utf-8',newline='\n')
        print('captured',len(fixture['cases']),'DateFormatter products');return
    sys.path.insert(0,str(args.site.resolve()))
    from matplotlib_gx import _native
    fixture=json.loads(args.fixture.read_text(encoding='utf-8'))
    fixture['process_zones']=list(map(tuple,fixture['process_zones']))
    for resource in fixture['resources'].values():
        for key in ('offsets','transitions'):
            resource['zone'][key]=list(map(tuple,resource['zone'][key]))
    owners={name:_native.NativeDateInputs(resource['zone'],fixture['locale'],fixture['process_zones'],resource['unknown_dst'])
            for name,resource in fixture['resources'].items()}
    batches={}
    for index,case in enumerate(fixture['cases']):
        owner=owners[case['zone']]
        actual=result(lambda:owner.format(case['ordinal'],case['epoch'],case['pattern'],case['usetex']))
        assert actual==case['expected'],(index,case,actual)
        if 'value' in actual:
            key=(case['zone'],case['epoch'],case['pattern'],case['usetex'])
            values,expected=batches.setdefault(key,([],[]))
            values.append(case['ordinal']);expected.append(actual['value'])
    for (name,epoch,pattern,usetex),(values,expected) in batches.items():
        assert owners[name].format_many(values,epoch,pattern,usetex)==expected
    # Queries retain copied inputs after the caller discards its declaration.
    first=next(iter(fixture['resources'].values()))
    owner=_native.NativeDateInputs(first['zone'],fixture['locale'],fixture['process_zones'],first['unknown_dst'])
    first['zone']['offsets'].clear();fixture['locale']['months'].clear()
    assert owner.format(0.,'1970-01-01','%Y-%m-%d')=='1970-01-01'
    for value,error in [(float('nan'),['ValueError','cannot convert float NaN to integer']),
                        (float('inf'),['OverflowError','cannot convert float infinity to integer'])]:
        assert result(lambda:owner.format(value,'1970-01-01','%Y'))==dict(error=error)
    report=dict(cases=len(fixture['cases']),batch_queries=len(batches),immutable_declaration=True,
                oracle_sha256=hashlib.sha256(args.fixture.read_bytes()).hexdigest(),
                native_sha256=hashlib.sha256(Path(_native.__file__).read_bytes()).hexdigest())
    if args.report:args.report.write_text(json.dumps(report,indent=2)+'\n',encoding='utf-8',newline='\n')
    print(report)


if __name__=='__main__':main()
