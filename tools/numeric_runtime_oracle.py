"""Freeze NumPy scalar/contiguous/strided libm value and status observations."""
from pathlib import Path
import hashlib,json,platform
import numpy as np
ROOT=Path(__file__).resolve().parents[1]


def runs(values):
    output=[]
    for value in values:
        value=int(value)
        if output and output[-1][1]==value:output[-1]=(output[-1][0]+1,value)
        else:output.append((1,value))
    return output


def main():
    rows=[]
    functions=[np.log,np.log2,np.log10,np.sqrt,np.exp,np.exp2,np.sinh,np.arcsinh,np.expm1,np.log1p,np.power]
    layouts=[('scalar',1),*[(layout,count) for layout in ('contiguous','strided') for count in (1,2,4,8,17,33,257)]]
    for precision,dtype,uint in ((32,np.float32,np.uint32),(64,np.float64,np.uint64)):
        info=np.finfo(dtype)
        values=[0.,-0.,1.,-1.,.5,-.5,2.,10.,-10.,np.inf,-np.inf,np.nan,
                info.tiny,info.smallest_subnormal,info.max,-info.max,
                -float(info.tiny),-float(info.smallest_subnormal),-24.,-149.,-1074.,700.,-700.]
        with np.errstate(all='ignore'):input_bits=np.array(values,dtype=dtype).view(uint).tolist()
        input_bits += [0x7f800001,0xff800001] if precision==32 else [0x7ff0000000000001,0xfff0000000000001]
        for operation,function in enumerate(functions,1):
            for exponent in ((.5,2.,-1.,3.) if operation==11 else (0.,)):
                exponent_bits=int(np.array(exponent,dtype=dtype).view(uint))
                for bits in input_bits:
                    for layout,count in layouts:
                        size=count*2 if layout=='strided' else count
                        array=np.full(size,bits,dtype=uint).view(dtype)
                        operand=np.full(size,exponent_bits,dtype=uint).view(dtype)
                        if layout=='strided':array=array[::2];operand=operand[::2]
                        elif layout=='scalar':array=array.reshape(());operand=operand.reshape(())
                        statuses=[]
                        with np.errstate(all='call'):
                            previous=np.seterrcall(lambda _,flags:statuses.append(flags))
                            try:result=function(array,operand) if operation==11 else function(array)
                            finally:np.seterrcall(previous)
                        flags=0
                        for status in statuses:flags|=status
                        expected=runs(np.asarray(result).reshape(-1).view(uint))
                        rows.append((precision,operation,bits,exponent_bits,count,layout,expected,flags))
    destination=ROOT/'src-core/gx-numeric-runtime/tests/reference_cases.rs'
    destination.parent.mkdir(exist_ok=True)
    text='// Independent NumPy observations; UTF-8/LF, run-length encoded identical values.\n'
    text+='pub(crate) const CASES: &[(u8,u8,u64,u64,usize,&str,&[(usize,u64)],u8)] = &[\n'
    for precision,operation,bits,exponent,count,layout,expected,flags in rows:
        encoded=','.join(f'({count},{value})' for count,value in expected)
        text+=f'    ({precision},{operation},{bits},{exponent},{count},"{layout}",&[{encoded}],{flags}),\n'
    text+='];\n'
    destination.write_text(text,encoding='utf-8',newline='\n')
    header=Path(np.get_include())/'numpy/npy_math.h'
    report=dict(numpy=np.__version__,platform=platform.platform(),cases=len(rows),
        cpu_features=np._core._multiarray_umath.__cpu_features__,
        numpy_math_header_sha256=hashlib.sha256(header.read_bytes()).hexdigest(),
        fixture_sha256=hashlib.sha256(destination.read_bytes()).hexdigest())
    (ROOT/'reports/native-numeric-runtime-oracle.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf-8',newline='\n')
    print('captured',len(rows),'scalar/vector/runtime observations')
if __name__=='__main__':main()
