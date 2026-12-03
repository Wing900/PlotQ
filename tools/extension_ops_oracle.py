"""Independent exact-storage and IEEE-status oracle for real expression leaves."""
import argparse
import hashlib
import itertools
import json
from pathlib import Path
import subprocess


def capture():
    import numpy as np
    rows = []
    specs = [
        ('float16', 'uint16', [0,0x8000,1,0x3ff,0x400,0x7bff,0x7c00,0xfc00,0x7e23,0x7c23,0xfc23,0xbc00,0x3c00]),
        ('float32', 'uint32', [0,0x80000000,1,0x7fffff,0x800000,0x7f7fffff,0x7f800000,0xff800000,0x7fc00123,0x7f800123,0xff800123,0xbf800000,0x3f800000]),
        ('float64', 'uint64', [0,0x8000000000000000,1,0xfffffffffffff,0x10000000000000,0x7fefffffffffffff,0x7ff0000000000000,0xfff0000000000000,0x7ff8000000000123,0x7ff0000000000123,0xfff0000000000123,0xbff0000000000000,0x3ff0000000000000]),
    ]
    for dtype in ['int8','int16','int32','int64','uint8','uint16','uint32','uint64']:
        info = np.iinfo(dtype)
        specs.append((dtype, None, [0,1,10,100,int(info.min),int(info.max)]))
    for dtype, bits_dtype, values in specs:
        arrays = [(np.array([v], bits_dtype).view(dtype) if bits_dtype else np.array([v],dtype)) for v in values]
        for name in ['isfinite','absolute','rint','log','add','subtract','multiply','divide','equal','less_equal']:
            unary = name in ['isfinite','absolute','rint','log']
            pairs = ((i,None) for i in range(len(values))) if unary else itertools.product(range(len(values)),repeat=2)
            for i,j in pairs:
                flags = []
                previous = np.seterr(all='call'); previous_call = np.seterrcall(lambda _,mask: flags.append(mask))
                try:
                    result = getattr(np,name)(arrays[i]) if unary else getattr(np,name)(arrays[i],arrays[j])
                finally:
                    np.seterr(**previous); np.seterrcall(previous_call)
                if result.dtype.kind == 'f':
                    uint = np.dtype(f'uint{result.dtype.itemsize*8}')
                    stored = f'{int(result.view(uint)[0]):0{result.dtype.itemsize*2}x}'
                else:
                    stored = str(int(result[0]))
                status = 0
                for flag in flags: status |= flag
                target = np.result_type(arrays[i], arrays[j]).name if j is not None else result.dtype.name
                if name == 'divide' and np.dtype(target).kind in 'iub': target='float64'
                mode = 'fma' if name=='log' and result.dtype.name=='float32' and np._core._multiarray_umath.__cpu_targets_info__['log']['ff']['current']=='X86_V3' else 'system'
                encode = (lambda v: f'{v:x}') if bits_dtype else str
                line = f'{name} {dtype} {target} {encode(values[i])} {"-" if j is None else encode(values[j])} {mode}'
                rows.append(dict(input=line, output=f'{result.dtype.name} {stored} {status}'))
    return rows


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('--fixture',type=Path,required=True)
    p.add_argument('--probe',type=Path);p.add_argument('--report',type=Path)
    args=p.parse_args()
    if not args.probe:
        import numpy as np
        assert np.__version__=='2.5.4'
        rows=capture()
        args.fixture.write_text(json.dumps(rows,indent=2)+'\n',encoding='utf-8',newline='\n')
        print('captured',len(rows));return
    rows=json.loads(args.fixture.read_text(encoding='utf-8'))
    completed=subprocess.run([str(args.probe.resolve())],input=''.join(r['input']+'\n' for r in rows),text=True,capture_output=True,check=True)
    actual=completed.stdout.splitlines();assert len(actual)==len(rows)
    differences=[dict(**row,actual=value) for row,value in zip(rows,actual) if row['output']!=value]
    args.report.write_text(json.dumps(dict(cases=len(rows),accepted=not differences,differences=differences,
        fixture_sha256=hashlib.sha256(args.fixture.read_bytes()).hexdigest(),probe_sha256=hashlib.sha256(args.probe.read_bytes()).hexdigest()),indent=2)+'\n',encoding='utf-8',newline='\n')
    print(dict(cases=len(rows),differences=len(differences)))
    if differences:raise SystemExit(1)


if __name__=='__main__':main()
