"""Independent public DateFormatter ordinal queries over frozen locale metadata."""
import argparse
import datetime as dt
import hashlib
import json
import locale
from pathlib import Path
import sys
from date_locale_resource_oracle import observe


def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--fixture',type=Path,required=True)
    p.add_argument('--metadata-fixture',type=Path);p.add_argument('--site',type=Path);p.add_argument('--report',type=Path)
    args=p.parse_args()
    if not args.site:
        from matplotlib import dates
        metadata=json.loads(args.metadata_fixture.read_text(encoding='utf-8'))
        saved=[locale.setlocale(category) for category in (locale.LC_CTYPE,locale.LC_TIME)]
        epoch=dates._epoch;resources=[]
        try:
            dates._epoch='1970-01-01T00:00:00'
            for item in metadata['resources']:
                locale.setlocale(locale.LC_CTYPE,item['ctype']);locale.setlocale(locale.LC_TIME,item['culture'])
                rows=[]
                for index,row in enumerate(item['rows']):
                    if index%4:continue
                    query=row['query'];offset=query['utc_offset'];name=query['zone_name']
                    zone=dt.timezone(dt.timedelta(microseconds=offset),name)
                    ordinal=float(dates.date2num(dt.datetime(*query['fields'],tzinfo=dt.timezone.utc)))
                    for tex in [False,True]:
                        formatter=dates.DateFormatter(query['pattern'],zone,usetex=tex)
                        case=dict(ordinal=ordinal,epoch=dates._epoch,pattern=query['pattern'],usetex=tex)
                        rows.append(dict(offset=offset,name=name,query=case,expected=observe(lambda:formatter(ordinal))))
                resources.append({k:v for k,v in item.items() if k!='rows'}|dict(rows=rows))
        finally:
            for category,name in zip((locale.LC_CTYPE,locale.LC_TIME),saved):locale.setlocale(category,name)
            dates._epoch=epoch
        args.fixture.write_text(json.dumps(dict(resources=resources),indent=2)+'\n',encoding='utf-8',newline='\n')
        print('captured',sum(len(r['rows']) for r in resources));return
    sys.path.insert(0,str(args.site.resolve()));from matplotlib_gx import _native
    data=json.loads(args.fixture.read_text(encoding='utf-8'));bad=[];count=0
    for item in data['resources']:
        resource=_native.NativeDateLocale(item['metadata'],item['ctype'],item['time_code_page'])
        owners={}
        for row in item['rows']:
            key=(row['offset'],row['name'])
            if key not in owners:
                declaration=dict(offsets=[(row['offset'],0,row['name'])],before=0,first_local=row['offset'],transitions=[],tail=dict(kind='fixed',offset=0))
                owners[key]=_native.NativeDateInputs(declaration,resource,[('','')]*3,True)
            count+=1;actual=observe(lambda:owners[key].format(**row['query']))
            if actual!=row['expected']:bad.append(dict(ctype=item['ctype'],culture=item['culture'],query=row,actual=actual))
    report=dict(cases=count,differences=len(bad),accepted=not bad,examples=bad[:40],fixture_sha256=hashlib.sha256(args.fixture.read_bytes()).hexdigest(),native_sha256=hashlib.sha256(next((args.site/'matplotlib_gx').glob('*.pyd')).read_bytes()).hexdigest())
    args.report.write_text(json.dumps(report,indent=2)+'\n',encoding='utf-8',newline='\n');print(dict(cases=count,differences=len(bad)))
    if bad:raise SystemExit(1)


if __name__=='__main__':main()
