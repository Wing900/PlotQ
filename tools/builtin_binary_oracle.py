"""Compare object-held builtin arithmetic independently of NumPy promotion."""
import argparse
import json
import operator
import random
import struct
from pathlib import Path


def capture(native):
    if native:
        from matplotlib_gx import _native
        apply = _native.numeric_builtin_binary
    else:
        def apply(a,b,name):
            return {'add':operator.add,'multiply':operator.mul}[name](a,b)
    rng = random.Random(430466)
    values = [False, True, 0, 1, -1, 127, -128, 2**64, -2**64,
              10**1000, -10**1000, 0., -0., 1., -1., 1e308, 5e-324,
              float('inf'), -float('inf'), float('nan'),
              1+2j, complex(float('inf'),float('nan'))]
    values += [rng.getrandbits(rng.randrange(1,4096))*rng.choice([-1,1]) for _ in range(20)]
    records=[]
    for i,a in enumerate(values):
        for j,b in enumerate(values):
            for name in ('add','multiply'):
                try:
                    result=apply(a,b,name)
                    record=dict(type=type(result).__name__)
                    if type(result) is int:
                        record['integer']=str(result)
                    elif type(result) is float:
                        record['bytes']=struct.pack('>d',result).hex()
                    else:
                        record['bytes']=struct.pack('>dd',result.real,result.imag).hex()
                except Exception as error:
                    record=dict(error=type(error).__name__,message=str(error))
                records.append(dict(name=f'{i}/{j}/{name}',result=record))
    return records


if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--write',type=Path)
    parser.add_argument('--check',type=Path)
    parser.add_argument('--report',type=Path)
    args=parser.parse_args()
    actual=capture(args.check is not None)
    if args.write:
        args.write.write_text(json.dumps(actual,indent=2)+'\n',encoding='utf-8')
    if args.check:
        expected=json.loads(args.check.read_text(encoding='utf-8'))
        assert len(expected)==len(actual)
        differences=[dict(expected=e,actual=a) for e,a in zip(expected,actual) if e!=a]
        args.report.write_text(json.dumps(dict(cases=len(actual),differences=differences),indent=2)+'\n',encoding='utf-8')
        print(dict(cases=len(actual),differences=len(differences)))
        raise SystemExit(bool(differences))
