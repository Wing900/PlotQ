"""Freeze NumPy complex log value bits/status independently of the native runtime."""
import argparse
import hashlib
import itertools
import json
import math
from pathlib import Path
import random
import subprocess


def capture(path,extended=False):
    import numpy as np
    assert np.__version__=='2.5.4'
    rows=[]
    rng=random.Random(771604)
    for width in [32,64]:
        unsigned=np.uint32 if width==32 else np.uint64
        complex_type=np.complex64 if width==32 else np.complex128
        exponent=0x7f800000 if width==32 else 0x7ff0000000000000
        quiet=0x00400000 if width==32 else 0x0008000000000000
        one=0x3f800000 if width==32 else 0x3ff0000000000000
        minimum=0x00800000 if width==32 else 0x0010000000000000
        positive=[0,1,minimum-1,minimum,one-1,one,one+1,exponent-1,exponent,exponent|quiet|0x123,exponent|0x123]
        special=positive+[value|(1<<(width-1)) for value in positive]
        pairs=list(itertools.product(special,special))+[(rng.getrandbits(width),rng.getrandbits(width)) for _ in range(8192 if extended else 1024)]
        if extended:
            real_type=np.float32 if width==32 else np.float64
            for radius in [1.,float(np.nextafter(real_type(1),real_type(2))),float(np.nextafter(real_type(1),real_type(0))),.71,1.73]:
                for index in range(64):
                    angle=2*math.pi*index/64
                    raw=np.array([radius*math.cos(angle),radius*math.sin(angle)],dtype=real_type).view(unsigned)
                    pairs.append(tuple(map(int,raw)))
        for real,imaginary in pairs:
            data=np.array([real,imaginary],dtype=unsigned).view(complex_type)
            flags=[]
            old=np.seterr(all='call');oldcall=np.seterrcall(lambda _message,status:flags.append(status))
            output=np.log(data)
            np.seterr(**old);np.seterrcall(oldcall)
            raw=list(map(int,output.view(unsigned)))
            rows.append(dict(width=width,input=[f'{real:x}',f'{imaginary:x}'],output=[f'{raw[0]:x}',f'{raw[1]:x}'],flags=flags[0] if flags else 0))
    path.write_text(json.dumps(dict(numpy=np.__version__,cases=rows),indent=2)+'\n',encoding='utf-8',newline='\n')
    print('captured',len(rows))


def check(path,probe,report,implementation):
    rows=json.loads(path.read_text(encoding='utf-8'))['cases']
    text=''.join(f"{row['width']} {row['input'][0]} {row['input'][1]}\n" for row in rows)
    output=subprocess.run([str(probe),implementation],input=text,text=True,capture_output=True,check=True).stdout.splitlines()
    assert len(output)==len(rows),(len(output),len(rows))
    differences=[]
    for row,line in zip(rows,output):
        a,b,flags=line.split()
        actual=dict(output=[f'{int(a,16):x}',f'{int(b,16):x}'],flags=int(flags))
        if actual!={key:row[key] for key in actual}:differences.append(dict(expected=row,actual=actual))
    report.write_text(json.dumps(dict(implementation=implementation,cases=len(rows),differences=len(differences),examples=differences[:30],accepted=not differences,
        oracle_sha256=hashlib.sha256(path.read_bytes()).hexdigest(),probe_sha256=hashlib.sha256(probe.read_bytes()).hexdigest()),indent=2)+'\n',encoding='utf-8',newline='\n')
    print(dict(cases=len(rows),differences=len(differences)))


if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('--fixture',type=Path,required=True);p.add_argument('--probe',type=Path);p.add_argument('--report',type=Path)
    p.add_argument("--implementation",choices=["system","source"],default="system")
    p.add_argument('--extended',action='store_true')
    args=p.parse_args()
    if args.probe:check(args.fixture,args.probe,args.report,args.implementation)
    else:capture(args.fixture,args.extended)
