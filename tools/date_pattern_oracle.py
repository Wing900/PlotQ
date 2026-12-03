"""Freeze CPython datetime pattern preprocessing, independently of GX code."""
import datetime as dt
import hashlib
import json
from pathlib import Path
import random
import time


def units(text):
    return '['+','.join(str(ord(c)) for c in text)+']'


def main():
    root=Path(__file__).resolve().parents[1]
    original=time.strftime
    rows=[]
    patterns=['', '%f', '%z', '%:z', '%Z', '%%Z', '%%%Z', '%#Z', '%EZ', '%OZ',
              '%f|%z|%:z|%Z|%y', '%Z%y', '%y%Z', '%Z%Q', '%Q%Z', '%Z%Z',
              '%Z\0%y', 'A\0%Z', '%', '%:', '%:q', '%\0%Z',
              '漢字%Z', '😀%Z', '\udc80%Z', '%Z\0\udfff', '%%f|%%z|%%:z']
    rng=random.Random(0xDA7E)
    patterns += [''.join(rng.choice(['%','f','z','Z',':','#','E','O','y','Q','漢','\0','😀'])
                         for _ in range(rng.randrange(1,35))) for _ in range(160)]
    names=['UTC', 'A%B', 'A\0B', '漢字', '😀', '\ud800', '\udc80', 'A\0\udfff', 'A%\ud800', '%\udc80', '']
    offsets=[None, 0, 1, -1, 1234567, -86399999999, 86399999999]
    try:
        time.strftime=lambda pattern, fields:pattern
        for i,pattern in enumerate(patterns):
            for j,name in enumerate(names):
                for k,offset in enumerate(offsets):
                    microsecond=(i*7919+j*100003+k)%1000000
                    zone=None if offset is None else dt.timezone(dt.timedelta(microseconds=offset), name)
                    value=dt.datetime([1,1899,1900,2024,9999][(i+j+k)%5],2,3,4,5,6,microsecond,zone)
                    try:
                        expected='Ok(&'+units(value.strftime(pattern))+')'
                    except UnicodeEncodeError as error:
                        field='Pattern' if error.object==pattern else 'ZoneName'
                        expected=f'Err(PrepareError::Unicode {{ field: Field::{field}, start: {error.start}, end: {error.end} }})'
                    rows.append(f'(&{units(pattern)}, {microsecond}, '+('None' if offset is None else f'Some({offset})')+', '+('None' if zone is None else 'Some(&'+units(name)+')')+', '+expected+'),')
    finally:time.strftime=original
    data=('&[\n'+'\n'.join(rows)+'\n]\n').encode()
    path=root/'src-core/gx-engine/src/solve/date/format/prepare_reference.rs'
    path.parent.mkdir(parents=True,exist_ok=True);path.write_bytes(data)
    report=dict(cases=len(rows),sha256=hashlib.sha256(data).hexdigest(),python=__import__('sys').version,
                source='https://github.com/python/cpython/blob/v3.12.1/Modules/_datetimemodule.c#L1462',
                method='Capture only the original datetime wrapper result at its time.strftime call; no GX imports')
    (root/'reports/native-date-pattern-oracle.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf-8',newline='\n')
    print(json.dumps(report))


if __name__=='__main__':main()
