"""Freeze scalar datetime64 boundary/NaT/error behavior for native date inputs."""
import argparse
import datetime as dt
import hashlib
import json
import math
from pathlib import Path
import sys
from date_inputs_oracle import result


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--fixture',type=Path,required=True)
    parser.add_argument('--site',type=Path)
    parser.add_argument('--report',type=Path)
    args=parser.parse_args()
    root=Path(__file__).resolve().parents[1]
    resource_file=root/'tests/fixtures/date-inputs.json'
    resources=json.loads(resource_file.read_text(encoding='utf-8'))
    if args.site is None:
        import matplotlib
        from matplotlib import dates
        from dateutil import tz
        zones={name:tz.gettz(name) for name in ['Etc/UTC','America/New_York','Europe/Dublin']}
        zones.update({'fixed:positive':dt.timezone(dt.timedelta(microseconds=19_800_000_123),'名%称'),
                      'fixed:negative':dt.timezone(dt.timedelta(microseconds=-12_600_000_456),'A\0B')})
        rows=[]
        for epoch in ['1970-01-01T00:00:00','0000-12-31T00:00:00','0001-01-01T00:00:00','1900-01-01T00:00:00','2000-02-29T12:34:56.123456']:
            dates._epoch=epoch
            values=[float('nan'),float('inf'),-float('inf'),1e308,-1e308,1e10,-1e10,-719164.,2932897.,0.,-0.]
            boundaries=[-float(1<<63)/86_400_000_000,float(1<<63)/86_400_000_000]
            for date in [dt.datetime(1,1,1,tzinfo=dt.timezone.utc),dt.datetime(9999,12,31,23,59,59,999999,tzinfo=dt.timezone.utc)]:
                boundaries.append(float(dates.date2num(date)))
            for boundary in boundaries:
                values += [math.nextafter(boundary,-math.inf),boundary,math.nextafter(boundary,math.inf)]
            for name,zone in zones.items():
                formatter=dates.DateFormatter('%Y-%m-%d %H:%M:%S.%f %z %Z',zone,usetex=False)
                for ordinal in values:
                    rows.append(dict(zone=name,epoch=epoch,ordinal=ordinal,expected=result(lambda:formatter(ordinal))))
        fixture=dict(matplotlib=matplotlib.__version__,resource_sha256=hashlib.sha256(resource_file.read_bytes()).hexdigest(),cases=rows)
        args.fixture.write_text(json.dumps(fixture,indent=2)+'\n',encoding='utf-8',newline='\n')
        print('captured',len(rows),'scalar datetime64 boundary cases');return
    sys.path.insert(0,str(args.site.resolve()))
    from matplotlib_gx import _native
    fixture=json.loads(args.fixture.read_text(encoding='utf-8'))
    assert fixture['resource_sha256']==hashlib.sha256(resource_file.read_bytes()).hexdigest()
    owners={}
    for name,resource in resources['resources'].items():
        zone=resource['zone']
        for key in ('offsets','transitions'):zone[key]=list(map(tuple,zone[key]))
        owners[name]=_native.NativeDateInputs(zone,resources['locale'],list(map(tuple,resources['process_zones'])),resource['unknown_dst'])
    for index,case in enumerate(fixture['cases']):
        actual=result(lambda:owners[case['zone']].format(case['ordinal'],case['epoch'],'%Y-%m-%d %H:%M:%S.%f %z %Z'))
        assert actual==case['expected'],(index,case,actual)
    report=dict(cases=len(fixture['cases']),oracle_sha256=hashlib.sha256(args.fixture.read_bytes()).hexdigest(),
                native_sha256=hashlib.sha256(Path(_native.__file__).read_bytes()).hexdigest())
    if args.report:args.report.write_text(json.dumps(report,indent=2)+'\n',encoding='utf-8',newline='\n')
    print(report)


if __name__=='__main__':main()
