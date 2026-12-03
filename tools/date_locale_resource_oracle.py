"""Independent datetime references for an immutable native locale resource."""
import argparse
import datetime as dt
import hashlib
import importlib.util
import json
import locale
from pathlib import Path
import random
import sys


def fields(day):
    return [day.year,day.month,day.day,day.hour,day.minute,day.second,day.microsecond]


def observe(call):
    try:return dict(text=call())
    except Exception as error:
        result=dict(error=type(error).__name__,message=str(error))
        if isinstance(error,UnicodeEncodeError):result.update(object=error.object,start=error.start,end=error.end,encoding=error.encoding,reason=error.reason)
        return result


def capture():
    saved=[locale.setlocale(category) for category in (locale.LC_CTYPE,locale.LC_TIME)]
    resources=[]
    try:
        for ctype in ['C','en_US.UTF-8','Chinese (Simplified)_China.936','Japanese_Japan.932','German_Germany.1252']:
            locale.setlocale(locale.LC_CTYPE,ctype)
            for culture in ['C','en_US.UTF-8','zh_CN.UTF-8','ja_JP.UTF-8','de_DE.UTF-8','fr_FR.UTF-8']:
                locale.setlocale(locale.LC_TIME,culture)
                # Fixed input observations are captured without importing GX code.
                days=[dt.datetime(2000,1,3)+dt.timedelta(days=i) for i in range(7)]
                months=[dt.datetime(2000,m,1) for m in range(1,13)]
                probes=[dt.datetime([1,1899,2000,2024,9999][i%5],i%12+1,i*7%27+1,i,i*13%60,i*17%60) for i in range(24)]
                metadata=dict(abbreviated_weekdays=[d.strftime('%a') for d in days],weekdays=[d.strftime('%A') for d in days],
                    abbreviated_months=[d.strftime('%b') for d in months],months=[d.strftime('%B') for d in months],
                    periods=[dt.datetime(2000,1,1,h).strftime('%p') for h in [0,12]],probe_parts=[fields(d) for d in probes],
                    probe_outputs=[[d.strftime(p) for p in ['%x','%X','%c','%#x','%#c']] for d in probes])
                rows=[]
                patterns=['%a %A %b %B %p','%x | %X | %c | %#x | %#c','%Y-%m-%d %H:%M:%S.%f','%G-%V-%u %U %W %j',
                          '%f %z %:z [%Z]','%%Z %Z%y','%Z%Q','%Q%Z','%Z\0%y','A\0%Z','%y','%#y',
                          '%Q','%','漢字 %Y','😀 %Y','\ud800 %Y','A\0\udfff','%Z%Z','%%f|%%z|%%:z']
                for i in range(40):
                    day=dt.datetime([1,1899,1900,2024,9999][i%5],i%12+1,i*7%27+1,i%24,i*13%60,i*17%60,i*7919%1000000)
                    name=['UTC','A%B','A\0B','漢字','😀','\ud800','A%\udfff',''][i%8]
                    offset=[0,1,-1,1234567,-86399999999,86399999999][i%6]
                    aware=day.replace(tzinfo=dt.timezone(dt.timedelta(microseconds=offset),name))
                    for pattern in patterns:
                        query=dict(fields=fields(day),pattern=pattern,utc_offset=offset,zone_name=name)
                        rows.append(dict(query=query,expected=observe(lambda:aware.strftime(pattern))))
                suffix=locale.setlocale(locale.LC_TIME).rsplit('.',1)[-1].lower()
                page=0 if culture=='C' else (65001 if suffix in ['utf8','utf-8'] else int(suffix))
                resources.append(dict(ctype=locale.setlocale(locale.LC_CTYPE),culture=culture,time_code_page=page,metadata=metadata,rows=rows))
    finally:
        for category,name in zip((locale.LC_CTYPE,locale.LC_TIME),saved):locale.setlocale(category,name)
    return dict(resources=resources)


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--fixture',type=Path,required=True);parser.add_argument('--site',type=Path);parser.add_argument('--report',type=Path)
    args=parser.parse_args()
    if not args.site:
        data=capture();args.fixture.write_text(json.dumps(data,indent=2)+'\n',encoding='utf-8',newline='\n');print('captured',sum(len(r['rows']) for r in data['resources']));return
    sys.path.insert(0,str(args.site.resolve()));from matplotlib_gx import _native
    data=json.loads(args.fixture.read_text(encoding='utf-8'));bad=[];count=0
    for record in data['resources']:
        try:resource=_native.NativeDateLocale(record['metadata'],record['ctype'],record['time_code_page'])
        except Exception as error:
            bad.append(dict(ctype=record['ctype'],culture=record['culture'],constructor=repr(error)));continue
        for row in record['rows']:
            count+=1;actual=observe(lambda:resource.format(**row['query']))
            if actual!=row['expected']:bad.append(dict(ctype=record['ctype'],culture=record['culture'],query=row['query'],expected=row['expected'],actual=actual))
    report=dict(cases=count,differences=len(bad),accepted=not bad,examples=bad[:50],fixture_sha256=hashlib.sha256(args.fixture.read_bytes()).hexdigest(),native_sha256=hashlib.sha256(next((args.site/'matplotlib_gx').glob('*.pyd')).read_bytes()).hexdigest())
    args.report.write_text(json.dumps(report,indent=2)+'\n',encoding='utf-8',newline='\n');print(dict(cases=count,differences=len(bad)))
    if bad:raise SystemExit(1)


if __name__=='__main__':main()
